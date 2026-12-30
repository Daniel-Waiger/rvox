//! The device part: pipeline, forest buffers, dispatch and read back.

use crate::check::checked_depth;
use crate::plan::{
    MAX_PIECE_VOXELS, Params, check_blocks, check_limits, check_request, max_voxels_for_limits, pieces, plan_dispatches,
};
use bytemuck::Pod;
use rvox_core::{BlockF32, BlockU8, Error, Forest, Result};
use std::num::NonZeroU64;
use std::time::Duration;

/// Longest wait for the GPU before a call gives up.
const GPU_TIMEOUT: Duration = Duration::from_secs(300);

/// A forest that is uploaded to a device, ready to predict.
pub struct GpuForest {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    nodes: wgpu::Buffer,
    leaf_probs: wgpu::Buffer,
    tree_roots: wgpu::Buffer,
    num_classes: u32,
    num_features: u32,
    trees: u32,
    depth: u32,
}

/// Prediction of one tile that stays on the GPU.
///
/// The work has been submitted to the queue; later submissions that read these buffers see
/// the results. For a call with 0 voxels both buffers are 4 unused bytes.
#[derive(Clone, Debug)]
pub struct GpuPrediction {
    /// `f32`, usage `STORAGE | COPY_SRC`, index = `class * voxels + voxel`.
    pub probs: wgpu::Buffer,
    /// One byte per voxel, usage `STORAGE | COPY_SRC`: class index + 1. The size is rounded
    /// up to a multiple of 4; a shader reads byte `v % 4` (lowest first) of word `v / 4`.
    pub labels: wgpu::Buffer,
    pub voxels: u32,
    pub classes: u32,
}

/// Run `work` and turn every GPU error that it causes into an [`Error::Gpu`].
fn scoped<T>(device: &wgpu::Device, what: &str, work: impl FnOnce() -> T) -> Result<T> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let out = work();
    // Scopes must be closed in the opposite order of opening.
    let errors = [validation.pop(), internal.pop(), memory.pop()].map(pollster::block_on);
    match errors.into_iter().flatten().next() {
        Some(e) => Err(Error::Gpu(format!("{what}: {e}"))),
        None => Ok(out),
    }
}

fn new_buffer(device: &wgpu::Device, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
}

impl GpuForest {
    /// Check the forest (see [`check_forest`](crate::check_forest)), upload nodes and leaf
    /// rows and build the pipeline.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, forest: &Forest) -> Result<Self> {
        let depth = checked_depth(forest)?;
        let node_bytes: &[u8] = bytemuck::cast_slice(&forest.nodes);
        let leaf_bytes: &[u8] = bytemuck::cast_slice(&forest.leaf_probs);
        let root_bytes: &[u8] = bytemuck::cast_slice(&forest.tree_roots);
        check_limits(&device.limits(), node_bytes.len() as u64, leaf_bytes.len() as u64, root_bytes.len() as u64)?;

        let (pipeline, layout, buffers) = scoped(device, "could not set up GPU prediction", || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("rvox forest"),
                source: wgpu::ShaderSource::Wgsl(crate::shader_source().into()),
            });
            let entry = |binding, ty, has_dynamic_offset| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset, min_binding_size: None },
                count: None,
            };
            let storage = |binding, read_only| entry(binding, wgpu::BufferBindingType::Storage { read_only }, false);
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("rvox forest"),
                entries: &[
                    entry(0, wgpu::BufferBindingType::Uniform, true),
                    storage(1, true),
                    storage(2, true),
                    storage(3, true),
                    storage(4, true),
                    storage(5, false),
                    storage(6, false),
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("rvox forest"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("rvox forest"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
            let upload = |label, bytes: &[u8]| {
                let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
                let buffer = new_buffer(device, label, bytes.len() as u64, usage);
                queue.write_buffer(&buffer, 0, bytes);
                buffer
            };
            let buffers = [
                upload("rvox forest nodes", node_bytes),
                upload("rvox forest leaves", leaf_bytes),
                upload("rvox forest roots", root_bytes),
            ];
            (pipeline, layout, buffers)
        })?;
        let [nodes, leaf_probs, tree_roots] = buffers;
        log::debug!("forest on GPU: {} trees, {} nodes, depth {depth}", forest.tree_roots.len(), forest.nodes.len());
        Ok(Self {
            device: device.clone(),
            queue: queue.clone(),
            pipeline,
            layout,
            nodes,
            leaf_probs,
            tree_roots,
            num_classes: forest.num_classes,
            num_features: forest.num_features,
            // checked_depth has made sure that the number fits.
            trees: forest.tree_roots.len() as u32,
            depth,
        })
    }

    /// Largest number of voxels of one [`predict`](Self::predict) call with this device's
    /// limits (see [`max_voxels_for_limits`]).
    pub fn max_voxels(&self) -> u64 {
        let l = self.device.limits();
        max_voxels_for_limits(l.max_buffer_size, l.max_storage_buffer_binding_size, self.num_features, self.num_classes)
    }

    /// Predict from features that are already on the GPU.
    ///
    /// `features` is an `f32` storage buffer of the same device with the layout
    /// `index = channel * voxels + voxel`. It may be longer than needed. `channels` must
    /// equal the forest's `num_features`.
    pub fn predict(&self, features: &wgpu::Buffer, voxels: u32, channels: u32) -> Result<GpuPrediction> {
        check_request(self.num_features, voxels, channels, self.max_voxels())?;
        // Formula: bytes = values per voxel * voxels * 4, because one f32 or u32 has
        // 4 bytes. Example: 3 channels of 1000 voxels are 12000 bytes.
        let feature_bytes = channels as u64 * voxels as u64 * 4;
        let prob_bytes = self.num_classes as u64 * voxels as u64 * 4;
        // One byte per voxel; bindings and copies need a multiple of 4 bytes.
        let label_bytes = u64::from(voxels).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        if !features.usage().contains(wgpu::BufferUsages::STORAGE) {
            return Err(Error::Gpu("the feature buffer does not have the STORAGE usage".into()));
        }
        if features.size() < feature_bytes {
            return Err(Error::invalid(format!(
                "the feature buffer has {} bytes, {feature_bytes} are needed",
                features.size()
            )));
        }

        let output = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let (probs, labels) = scoped(&self.device, "could not create the prediction buffers", || {
            (
                new_buffer(&self.device, "rvox forest probabilities", prob_bytes.max(4), output),
                new_buffer(&self.device, "rvox forest labels", label_bytes.max(4), output),
            )
        })?;
        let prediction = GpuPrediction { probs, labels, voxels, classes: self.num_classes };
        if voxels == 0 {
            return Ok(prediction);
        }

        let limits = self.device.limits();
        let plan = plan_dispatches(voxels, self.trees, self.depth, limits.max_compute_workgroups_per_dimension);
        // One uniform block per dispatch, each at an offset the device accepts.
        let block = size_of::<Params>();
        // Formula: stride = size of one block rounded up to a multiple of the device's offset
        // alignment, because a block may only start at such a multiple. Example: 32 bytes
        // with alignment 256 give a stride of 256, so block i starts at byte i * 256.
        let stride = block.next_multiple_of(limits.min_uniform_buffer_offset_alignment.max(1) as usize);
        let mut uniforms = vec![0u8; stride * plan.len()];
        for (d, out) in plan.iter().zip(uniforms.chunks_exact_mut(stride)) {
            let params = Params {
                first: d.first,
                count: d.count,
                // Formula: invocations per row = workgroups in x * invocations per
                // workgroup. The shader needs it to number the voxels. Example: 3 * 64 = 192.
                row_width: d.groups_x * crate::plan::WORKGROUP_SIZE,
                voxels,
                classes: self.num_classes,
                trees: self.trees,
                pad0: 0,
                pad1: 0,
            };
            out[..block].copy_from_slice(bytemuck::bytes_of(&params));
        }

        scoped(&self.device, "GPU prediction failed", || {
            let usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
            let uniform = new_buffer(&self.device, "rvox forest params", uniforms.len() as u64, usage);
            self.queue.write_buffer(&uniform, 0, &uniforms);
            let part = |buffer, bytes| {
                wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: NonZeroU64::new(bytes) })
            };
            let entries = [
                part(&uniform, block as u64),
                self.nodes.as_entire_binding(),
                self.leaf_probs.as_entire_binding(),
                self.tree_roots.as_entire_binding(),
                part(features, feature_bytes),
                part(&prediction.probs, prob_bytes),
                part(&prediction.labels, label_bytes),
            ];
            let entries: Vec<_> = (0..).zip(entries).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rvox forest"),
                layout: &self.layout,
                entries: &entries,
            });
            // Each part is its own submission, so that no submission runs for very long.
            for (i, d) in plan.iter().enumerate() {
                let mut encoder =
                    self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox forest") });
                {
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("rvox forest"),
                        timestamp_writes: None,
                    });
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(0, &bind_group, &[(i * stride) as u32]);
                    pass.dispatch_workgroups(d.groups_x, d.groups_y, 1);
                }
                self.queue.submit([encoder.finish()]);
                let _ = self.device.poll(wgpu::PollType::Poll);
            }
        })?;
        Ok(prediction)
    }

    /// Upload feature blocks (one per channel, all of the same size), predict, and read back
    /// one probability block per class. A block larger than one call can take is processed
    /// in pieces.
    pub fn predict_blocks(&self, features: &[BlockF32]) -> Result<Vec<BlockF32>> {
        let size = check_blocks(features, self.num_features)?;
        let voxels = features[0].data.len();
        let mut classes: Vec<Vec<f32>> = (0..self.num_classes).map(|_| Vec::with_capacity(voxels)).collect();
        self.for_each_piece(features, |piece| {
            let n = piece.voxels as usize;
            let all: Vec<f32> = self.read_back(&piece.probs, n * classes.len())?;
            for (class, values) in classes.iter_mut().zip(all.chunks_exact(n)) {
                class.extend_from_slice(values);
            }
            Ok(())
        })?;
        Ok(classes.into_iter().map(|data| BlockF32 { size, data }).collect())
    }

    /// As [`predict_blocks`](Self::predict_blocks), but read back only the labels
    /// (class index + 1).
    pub fn classify_blocks(&self, features: &[BlockF32]) -> Result<BlockU8> {
        let size = check_blocks(features, self.num_features)?;
        let mut data = Vec::with_capacity(features[0].data.len());
        self.for_each_piece(features, |piece| {
            data.extend(self.read_labels(&piece)?);
            Ok(())
        })?;
        Ok(BlockU8 { size, data })
    }

    /// Copy the labels of a prediction to the CPU (class index + 1 per voxel). Use this after
    /// [`predict`](Self::predict) when the features came from a GPU buffer: only one byte per
    /// voxel then crosses back to the CPU.
    pub fn read_labels(&self, prediction: &GpuPrediction) -> Result<Vec<u8>> {
        let voxels = prediction.voxels as usize;
        // A copy takes whole words: read the padding too, then drop it.
        let mut labels: Vec<u8> = self.read_back(&prediction.labels, voxels.next_multiple_of(4))?;
        labels.truncate(voxels);
        Ok(labels)
    }

    /// Copy the probabilities of a prediction to the CPU: index = class * voxels + voxel.
    pub fn read_probs(&self, prediction: &GpuPrediction) -> Result<Vec<f32>> {
        self.read_back(&prediction.probs, prediction.voxels as usize * prediction.classes as usize)
    }

    fn for_each_piece(&self, features: &[BlockF32], mut each: impl FnMut(GpuPrediction) -> Result<()>) -> Result<()> {
        let voxels = features[0].data.len();
        let most = self.max_voxels().min(MAX_PIECE_VOXELS) as usize;
        if most == 0 && voxels > 0 {
            return Err(Error::Gpu("the buffer limits of this device are too small for one voxel".into()));
        }
        for (start, len) in pieces(voxels, most) {
            // Formula: the buffer holds channel after channel: channel c starts at byte
            // c * voxels * 4 (4 bytes per f32). Example: 1000 voxels, channel 2 -> byte 8000.
            let channel_bytes = len as u64 * 4;
            let buffer = scoped(&self.device, "could not upload the features", || {
                let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
                let size = channel_bytes * features.len() as u64;
                let buffer = new_buffer(&self.device, "rvox forest features", size, usage);
                for (c, block) in features.iter().enumerate() {
                    let values = &block.data[start..start + len];
                    self.queue.write_buffer(&buffer, c as u64 * channel_bytes, bytemuck::cast_slice(values));
                }
                buffer
            })?;
            each(self.predict(&buffer, len as u32, self.num_features)?)?;
        }
        Ok(())
    }

    /// Copy the first `len` values of a GPU buffer to the CPU. Blocks until they are there.
    fn read_back<T: Pod>(&self, source: &wgpu::Buffer, len: usize) -> Result<Vec<T>> {
        // Formula: bytes = number of values * bytes of one value (4 for f32, 1 for a label).
        let bytes = self.read_many(&[(source, (len * size_of::<T>()) as u64)])?;
        Ok(bytes.first().map_or_else(Vec::new, |b| bytemuck::pod_collect_to_vec(b)))
    }

    /// Copy the starts of several buffers to the CPU with one wait. `sources`: each buffer (usage
    /// `COPY_SRC`) and the number of its bytes that are wanted, a multiple of 4. Blocks until they
    /// are there.
    ///
    /// Read the results of many tiles with one call: in a program that draws a window with vertical
    /// sync, each wait can last until the next picture is on the screen.
    pub fn read_many(&self, sources: &[(&wgpu::Buffer, u64)]) -> Result<Vec<Vec<u8>>> {
        let total = sources.iter().map(|s| s.1).sum::<u64>();
        if total == 0 {
            return Ok(vec![Vec::new(); sources.len()]);
        }
        let (staging, submission) = scoped(&self.device, "could not copy the result", || {
            let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
            let staging = new_buffer(&self.device, "rvox forest readback", total, usage);
            let mut encoder =
                self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox forest readback") });
            let mut at = 0;
            for &(source, bytes) in sources {
                encoder.copy_buffer_to_buffer(source, 0, &staging, at, bytes);
                at += bytes;
            }
            let submission = self.queue.submit([encoder.finish()]);
            (staging, submission)
        })?;
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(GPU_TIMEOUT) })
            .map_err(|e| Error::Gpu(format!("waiting for the GPU (is the driver hung?): {e}")))?;
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(Error::Gpu(format!("could not read back the result: {e}"))),
            Err(_) => return Err(Error::Gpu("the GPU read back never finished".into())),
        }
        let out = {
            let data = staging
                .slice(..)
                .get_mapped_range()
                .map_err(|e| Error::Gpu(format!("could not map the result: {e}")))?;
            let mut at = 0;
            sources
                .iter()
                .map(|&(_, bytes)| {
                    let part = data[at..at + bytes as usize].to_vec();
                    at += bytes as usize;
                    part
                })
                .collect()
        };
        staging.unmap();
        Ok(out)
    }
}
