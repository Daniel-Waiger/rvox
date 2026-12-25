//! # rvox-forest-gpu: random-forest prediction on the GPU
//!
//! This crate runs a trained [`Forest`](rvox_core::Forest) on a block of feature values with
//! a wgpu compute shader. It only PREDICTS; training happens on the CPU in another crate.
//! The data types and the exact rules are in `rvox_core::analysis`.
//!
//! ## The rule
//! * At a split node go to `left` when `x[feature] <= threshold`, else to `right`.
//! * A feature value that is NaN ("not a number") is never `<=` anything, so it goes right.
//!   The shader tests for NaN itself, because graphics drivers may skip NaN in comparisons.
//! * A leaf (`feature == LEAF`) points with `left` to a row of class probabilities.
//! * The answer for a voxel is the mean of the leaf rows of all trees.
//! * The class is the first class with the largest probability; the label is class + 1.
//!
//! [`reference_predict_row`] is the same rule in plain Rust, for one voxel.
//!
//! ## Use
//! ```no_run
//! # fn demo(device: &wgpu::Device, queue: &wgpu::Queue, forest: &rvox_core::Forest,
//! #         features: &[rvox_core::BlockF32]) -> rvox_core::Result<()> {
//! use rvox_forest_gpu::GpuForest;
//!
//! let gpu = GpuForest::new(device, queue, forest)?;
//! // One block per feature channel in, one probability block per class out.
//! let probabilities = gpu.predict_blocks(features)?;
//! // Or only the labels (class index + 1).
//! let labels = gpu.classify_blocks(features)?;
//! # Ok(()) }
//! ```
//! When the features are already on the GPU, call [`GpuForest::predict`]; the result stays on
//! the GPU as a [`GpuPrediction`].
//!
//! ## Limits
//! * At most [`MAX_CLASSES`] classes and trees of at most [`MAX_DEPTH`] splits.
//! * One `predict` call takes at most [`GpuForest::max_voxels`] voxels. This depends on the
//!   limits of the DEVICE: with the wgpu default of 128 MiB per storage binding and 32
//!   feature channels it is about one million voxels. Whoever creates the device raises
//!   `max_storage_buffer_binding_size` and `max_buffer_size` to allow more.
//!   `predict_blocks` and `classify_blocks` cut larger blocks into pieces by themselves.
//! * The shader uses 6 storage buffers in one stage.
//!
//! ## Errors
//! A broken forest is [`Error::Invalid`](rvox_core::Error::Invalid), too many classes is
//! [`Error::Unsupported`](rvox_core::Error::Unsupported), everything about the device is
//! [`Error::Gpu`](rvox_core::Error::Gpu).

mod check;
mod gpu;
mod plan;

pub use check::{check_forest, reference_predict_row};
pub use gpu::{GpuForest, GpuPrediction};
pub use plan::max_voxels_for_limits;

/// Largest number of split nodes on any path from a root to a leaf.
pub const MAX_DEPTH: u32 = 64;

/// Largest number of classes (the shader keeps one running sum per class).
pub const MAX_CLASSES: u32 = 32;

/// The WGSL source of the prediction shader (entry point `main`).
pub fn shader_source() -> &'static str {
    include_str!("shader.wgsl")
}

#[cfg(test)]
mod shader_tests {
    use super::*;
    use crate::plan::{Params, STORAGE_BUFFERS, WORKGROUP_SIZE};
    use std::mem::{offset_of, size_of};
    use wgpu::naga;

    fn module() -> naga::Module {
        naga::front::wgsl::parse_str(shader_source()).unwrap_or_else(|e| panic!("{}", e.emit_to_string(shader_source())))
    }

    #[test]
    fn shader_parses_and_validates() {
        let m = module();
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&m)
            .expect("shader must be valid without any optional capability");
        assert_eq!(m.entry_points.len(), 1);
        let e = &m.entry_points[0];
        assert_eq!((e.name.as_str(), e.stage), ("main", naga::ShaderStage::Compute));
        assert_eq!(e.workgroup_size, [WORKGROUP_SIZE, 1, 1]);
    }

    #[test]
    fn shader_constants_match_rust() {
        let src = shader_source();
        for line in [
            format!("const MAX_DEPTH: u32 = {MAX_DEPTH}u;"),
            format!("const MAX_CLASSES: u32 = {MAX_CLASSES}u;"),
            format!("const LEAF: u32 = 0x{:08x}u;", rvox_core::LEAF),
            format!("array<f32, {MAX_CLASSES}>"),
        ] {
            assert!(src.contains(&line), "shader lacks `{line}`");
        }
    }

    #[test]
    fn shader_bindings_and_struct_layouts_match_rust() {
        let m = module();
        let mut bindings = Vec::new();
        let mut storage = 0;
        for (_, v) in m.global_variables.iter() {
            let b = v.binding.expect("every global is a binding");
            assert_eq!(b.group, 0);
            bindings.push(b.binding);
            if matches!(v.space, naga::AddressSpace::Storage { .. }) {
                storage += 1;
            }
        }
        bindings.sort_unstable();
        assert_eq!(bindings, (0..7).collect::<Vec<_>>());
        assert_eq!(storage, STORAGE_BUFFERS);

        let find = |name: &str| {
            let (_, t) = m.types.iter().find(|(_, t)| t.name.as_deref() == Some(name)).expect("struct in shader");
            match &t.inner {
                naga::TypeInner::Struct { members, span } => {
                    (members.iter().map(|m| (m.name.clone().unwrap(), m.offset as usize)).collect::<Vec<_>>(), *span as usize)
                }
                other => panic!("{name} is not a struct: {other:?}"),
            }
        };
        let owned = |l: &[(&str, usize)]| l.iter().map(|(n, o)| (n.to_string(), *o)).collect::<Vec<_>>();

        use rvox_core::ForestNode;
        let (members, span) = find("Node");
        assert_eq!(span, size_of::<ForestNode>());
        assert_eq!(
            members,
            owned(&[
                ("feature", offset_of!(ForestNode, feature)),
                ("threshold", offset_of!(ForestNode, threshold)),
                ("left", offset_of!(ForestNode, left)),
                ("right", offset_of!(ForestNode, right)),
            ])
        );

        let (members, span) = find("Params");
        assert_eq!(span, size_of::<Params>());
        assert_eq!(
            members,
            owned(&[
                ("first", offset_of!(Params, first)),
                ("count", offset_of!(Params, count)),
                ("row_width", offset_of!(Params, row_width)),
                ("voxels", offset_of!(Params, voxels)),
                ("classes", offset_of!(Params, classes)),
                ("trees", offset_of!(Params, trees)),
                ("pad0", offset_of!(Params, pad0)),
                ("pad1", offset_of!(Params, pad1)),
            ])
        );
    }

    #[test]
    fn uploaded_node_bytes() {
        use rvox_core::ForestNode;
        let nodes = [ForestNode { feature: 1, threshold: 0.5, left: 2, right: 3 }; 2];
        let bytes: &[u8] = bytemuck::cast_slice(&nodes);
        assert_eq!(bytes.len(), 32);
        let word = |i: usize| <[u8; 4]>::try_from(&bytes[4 * i..4 * i + 4]).unwrap();
        assert_eq!(u32::from_ne_bytes(word(0)), 1);
        assert_eq!(f32::from_ne_bytes(word(1)), 0.5);
        assert_eq!(u32::from_ne_bytes(word(2)), 2);
        assert_eq!(u32::from_ne_bytes(word(3)), 3);
        assert_eq!(u32::from_ne_bytes(word(4)), 1);
    }
}
