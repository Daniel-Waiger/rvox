//! The plain reference of the runs over a whole scan, and what the tests of these runs share.
#![allow(dead_code)]

use rayon::prelude::*;
use rvox_core::{BitMask, BlockF32, CancelToken, Dims, FeatureSet, Forest, IntensityWindow, LEAF, Volume, VoxelBox};
use rvox_features_gpu::GpuFeatures;
use rvox_labels::DenseReader;
use rvox_render::{BackendPref, GpuContext};
use rvox_train::Predictor;
use std::path::Path;

pub const DIMS: Dims = Dims { x: 139, y: 75, z: 67 };

pub fn gpu() -> Option<GpuContext> {
    GpuContext::new_headless(BackendPref::Auto).map_err(|e| eprintln!("NOTE: no graphics card, skipping: {e}")).ok()
}

pub fn read(path: &Path, dims: Dims) -> Vec<u8> {
    DenseReader::<u8>::open(path).unwrap().read_box(VoxelBox::of_dims(dims)).unwrap().data
}

pub fn read_texture(g: &GpuContext, t: &wgpu::Texture, dims: Dims) -> Vec<u8> {
    let pitch = dims.x.next_multiple_of(256);
    let buffer = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(pitch) * u64::from(dims.y) * u64::from(dims.z),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = g.device.create_command_encoder(&Default::default());
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(dims.y) };
    encoder.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, t.size());
    g.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(pitch as usize).flat_map(|row| row[..dims.x as usize].to_vec()).collect()
}

pub fn overlay(g: &GpuContext, dims: Dims) -> wgpu::Texture {
    g.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: dims.x, height: dims.y, depth_or_array_layers: dims.z },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

pub fn assert_same(got: &[u8], want: &[u8], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}");
    let differ = got.iter().zip(want).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{what}: {differ} of {} voxels have another class", want.len());
}

/// The vote of each class of each voxel, and the class of the voxel on its own.
pub struct Voted {
    pub own: Vec<usize>,
    pub votes: Vec<[u8; 8]>,
}

/// The walk of the trees for one voxel, as the module `smooth` tells it: stop when the trees
/// that are left cannot change the class; the vote is the mean share of the trees asked.
pub fn walk(f: &Forest, row: &[f32]) -> (usize, [u8; 8]) {
    let classes = f.num_classes as usize;
    let trees = f.tree_roots.len();
    let mut sum = [0.0f32; 8];
    let mut asked = 0;
    let best = |sum: &[f32]| (1..sum.len()).fold(0, |b, c| if sum[c] > sum[b] { c } else { b });
    for (t, &root) in f.tree_roots.iter().enumerate() {
        let mut n = f.nodes[root as usize];
        while n.feature != LEAF {
            n = f.nodes[if row[n.feature as usize] <= n.threshold { n.left } else { n.right } as usize];
        }
        for c in 0..classes {
            sum[c] += f.leaf_probs[n.left as usize * classes + c];
        }
        asked = t + 1;
        if asked % 4 == 0 || asked == trees {
            let b = best(&sum[..classes]);
            let second = (0..classes).filter(|&c| c != b).map(|c| sum[c]).fold(0.0, f32::max);
            if sum[b] - second > (trees - asked) as f32 * 1.002 + 0.05 {
                break;
            }
        }
    }
    let mut votes = [0; 8];
    for c in 0..classes {
        let sixteenths = (sum[c] * 16.0 + 0.5) as u32;
        votes[c] = ((sixteenths * 510 + 16 * asked as u32) / (32 * asked as u32)).min(255) as u8;
    }
    (best(&sum[..classes]), votes)
}

/// The votes of a forest for the whole scan, with the image features of the card. `more`: channels
/// after these, one block of the scan each.
pub fn voted(g: &GpuContext, set: &FeatureSet, forest: &Forest, v: &Volume, more: &[BlockF32]) -> Voted {
    let features = GpuFeatures::new(&g.device, &g.queue).unwrap();
    let dims = v.dims();
    let mut out = Voted { own: vec![0; dims.voxels()], votes: vec![[0; 8]; dims.voxels()] };
    let window = IntensityWindow::default();
    for tile in VoxelBox::tiles(dims, [64; 3]) {
        let f = if set.is_reduced() {
            features.compute_levels_to_buffer(&rvox_features::tile_levels(v, tile, set, window).unwrap(), window, set)
        } else {
            features.compute_raw_to_buffer(&rvox_features::tile_input_raw(v, tile, set), window, set)
        }
        .unwrap();
        let (n, channels) = (f.voxels as usize, f.channels as usize);
        let buffer = g.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (n * channels * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = g.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&f.buffer, 0, &buffer, 0, buffer.size());
        g.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        let values: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_ne_bytes(*b)).collect();
        let places: Vec<usize> = (tile.origin[2]..tile.end()[2])
            .flat_map(|z| (tile.origin[1]..tile.end()[1]).flat_map(move |y| (tile.origin[0]..tile.end()[0]).map(move |x| dims.index(x, y, z))))
            .collect();
        let walked: Vec<(usize, [u8; 8])> = places
            .par_iter()
            .enumerate()
            .map_init(
                || vec![0.0; channels + more.len()],
                |row, (i, &here)| {
                    row[..channels].iter_mut().enumerate().for_each(|(k, r)| *r = values[k * n + i]);
                    row[channels..].iter_mut().zip(more).for_each(|(r, m)| *r = m.data[here]);
                    walk(forest, row)
                },
            )
            .collect();
        for (&here, w) in places.iter().zip(walked) {
            (out.own[here], out.votes[here]) = w;
        }
    }
    out
}

/// The plain way: for each voxel, the sum of the votes of its neighbours.
pub fn summed(voted: &Voted, dims: Dims, reach: [u32; 3], mask: Option<&BitMask>) -> Vec<u8> {
    let inside = |x, y, z| mask.is_none_or(|m| m.get(x, y, z));
    let around = |c: u32, reach: u32, len: u32| c.saturating_sub(reach)..(c + reach + 1).min(len);
    let mut out = vec![0; dims.voxels()];
    for z in 0..dims.z {
        for y in 0..dims.y {
            for x in 0..dims.x {
                if !inside(x, y, z) {
                    continue;
                }
                let here = dims.index(x, y, z);
                let own = voted.own[here];
                let mut sums = [0u32; 8];
                for k in around(z, reach[2], dims.z) {
                    for j in around(y, reach[1], dims.y) {
                        for i in around(x, reach[0], dims.x) {
                            if inside(i, j, k) {
                                for (sum, &q) in sums.iter_mut().zip(&voted.votes[dims.index(i, j, k)]) {
                                    *sum += u32::from(q);
                                }
                            }
                        }
                    }
                }
                let most = *sums.iter().max().unwrap();
                let class = if sums[own] == most { own } else { sums.iter().position(|&s| s == most).unwrap() };
                out[here] = class as u8 + 1;
            }
        }
    }
    out
}

/// A tilted slab and single voxels, with a part of the scan left out.
pub fn mask() -> BitMask {
    let mut m = BitMask::new(DIMS);
    for z in 0..DIMS.z {
        for y in 0..DIMS.y {
            for x in 0..120 {
                m.set(x, y, z, (20..60).contains(&((x + y / 2 + z / 3) % 100)) || (x * 7 + y * 13 + z * 31) % 11 == 0);
            }
        }
    }
    m
}

/// The preview of a slice of each plane, at the borders and at the seams of the tiles.
pub fn previews(p: &Predictor, v: &Volume, whole: &[u8], mask: Option<&BitMask>, what: &str) {
    let d = v.dims();
    let slices = [
        VoxelBox::new([0, 0, 0], [d.x, d.y, 1]),
        VoxelBox::new([0, 0, 31], [d.x, d.y, 1]),
        VoxelBox::new([0, 0, d.z - 1], [d.x, d.y, 1]),
        VoxelBox::new([0, 40, 0], [d.x, 1, d.z]),
        VoxelBox::new([40, 0, 0], [1, d.y, d.z]),
    ];
    for slice in slices {
        let mut got = p.classify_inside(v, slice, mask, &CancelToken::new()).unwrap();
        assert!(got.used_gpu && got.uncertainty.is_some());
        if let Some(m) = mask {
            m.clear_outside(slice, &mut got.labels.data).unwrap();
        }
        let [ox, oy, oz] = slice.origin;
        let [sx, sy, sz] = slice.size;
        let want: Vec<u8> = (oz..oz + sz)
            .flat_map(|z| (oy..oy + sy).flat_map(move |y| (ox..ox + sx).map(move |x| d.index(x, y, z))))
            .map(|i| whole[i])
            .collect();
        assert_same(&got.labels.data, &want, &format!("{what}, preview of {slice:?}"));
    }
}
