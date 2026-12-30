//! # rvox-features-gpu - image features on the graphics card
//!
//! A voxel classifier looks at several numbers ("features") around each voxel: the smoothed
//! grey value, edge strength, blob, ridge and plate measures and texture. This crate computes
//! them with wgpu compute shaders. `rvox-features` does the same on the CPU and is the
//! reference; both give the same numbers to about `1e-3`. The exact definitions are in the
//! module documentation of [`rvox_core::analysis`] ("Feature definitions").
//!
//! ## Usage
//! ```no_run
//! # fn demo(device: &wgpu::Device, queue: &wgpu::Queue, input: rvox_core::BlockF32) -> rvox_core::Result<()> {
//! use rvox_core::{FeatureKind, FeatureSet, FeatureSpec, Neighbourhood};
//! let gpu = rvox_features_gpu::GpuFeatures::new(device, queue)?;
//! let set = FeatureSet {
//!     version: rvox_core::FEATURE_VERSION,
//!     neighbourhood: Neighbourhood::Volume3D,
//!     features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 }],
//! };
//! // `input` = core box plus `set.halo()` on each side (see `rvox_features::tile_input`).
//! let channels = gpu.compute(&input, &set)?; // one block of the core size per channel
//! let tile = gpu.compute_to_buffer(&input, &set)?; // or keep the channels on the GPU
//! # let _ = (channels, tile.buffer);
//! # Ok(())
//! # }
//! ```
//!
//! ## Raw upload: the way for scans
//! Use [`GpuFeatures::compute_raw`] / [`GpuFeatures::compute_raw_to_buffer`] for every tile of
//! a scan, with `rvox_features::tile_input_raw` and the intensity window. The tile goes to the
//! card in the bit depth of the scan and is normalised there, so 1 byte per voxel (8-bit
//! scans) or 2 bytes (16-bit scans) cross to the card instead of 4: a quarter or half. For an
//! input block of 256 x 256 x 256 voxels that is 17 MB or 34 MB instead of 67 MB, and the CPU
//! does not make a float copy of the tile. The memory used on the card does not get smaller:
//! the float block is made there, next to the raw buffer. [`upload_bytes`] gives the sizes.
//! The float entry points ([`GpuFeatures::compute`], [`GpuFeatures::compute_to_buffer`]) are
//! for data that is already float.
//!
//! ## Large scales on a reduced copy
//! A feature set of version 1 with scales above 4 voxels is computed with
//! [`GpuFeatures::compute_levels_to_buffer`] from `rvox_features::tile_levels`; the other
//! entry points refuse such a set.
//!
//! ## A volume that is on the card already
//! [`GpuFeatures::compute_texture_to_buffer`] reads a tile from the 3-D texture of the renderer
//! in place of an upload. The features are those of the other ways, bit for bit.
//!
//! ## The votes of a classifier
//! [`GpuFeatures::compute_votes_to_buffer`] computes features of the votes of a first pass, which
//! are in a buffer of the card, for the second pass of a classifier.
//!
//! ## Tile size
//! All buffers of a tile must fit in the limits of the device. Cut the volume into roughly
//! cubic cores of side `cbrt(gpu.max_core_voxels(channels, set.halo()))`. Too large a tile
//! gives an [`Error::Gpu`](rvox_core::Error::Gpu), not a panic. Ask for large limits when the
//! device is created (`max_storage_buffer_binding_size` and `max_buffer_size`): the wgpu
//! default of 128 MiB per binding allows only small tiles.
//!
//! ## Notes
//! * The device must allow compute shaders (WebGPU limits or better).
//! * `GpuFeatureTile::buffer` may be bound as a storage buffer in later passes of the same
//!   device and queue; no wait is needed.
//! * Work buffers are created for each call and freed afterwards.
//! * Values that are not numbers (NaN) in the input give undefined results around them.

mod gpu;
mod levels;
mod plan;
mod raw;
mod texture;
mod votes;

#[cfg(test)]
mod eigen;

pub use gpu::{GpuFeatureTile, GpuFeatures, KeepBuffers};
pub use plan::max_core_voxels_for_limits;
pub use raw::upload_bytes;
pub use texture::TextureVolume;
pub use votes::{VoteImages, mask_row_words, mask_rows};

/// The WGSL sources as `(name, source)`, for validation tests.
pub fn shader_sources() -> Vec<(&'static str, &'static str)> {
    vec![("blur", gpu::BLUR_WGSL), ("derive", gpu::DERIVE_WGSL), ("unpack", gpu::UNPACK_WGSL), ("enlarge", levels::ENLARGE_WGSL), ("texture", texture::TEXTURE_WGSL), ("votes", votes::VOTES_WGSL)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Entry, WORKGROUP_XY};
    use wgpu::naga;

    /// There is no GPU on a build machine, but naga (the shader compiler inside wgpu) can
    /// still parse and type-check the shaders, including all entry points.
    #[test]
    fn shaders_parse_and_validate() {
        let mut found = Vec::new();
        for (name, source) in shader_sources() {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|e| panic!("{name}.wgsl: {}", e.emit_to_string(source)));
            // No optional capabilities: the shaders must run on any compute device.
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}.wgsl: {e:?}"));
            for e in &module.entry_points {
                assert_eq!(e.stage, naga::ShaderStage::Compute, "{}", e.name);
                assert_eq!(e.workgroup_size, [WORKGROUP_XY, WORKGROUP_XY, 1], "{}", e.name);
                found.push(e.name.clone());
            }
        }
        // Every entry point the Rust side asks for exists, and there is no unused one.
        let mut wanted: Vec<String> = Entry::ALL.iter().map(|e| e.name().to_string()).collect();
        // The enlargement has a pipeline of its own (`levels.rs`).
        wanted.push("enlarge".to_string());
        // So has the reading of a volume texture (`texture.rs`).
        wanted.push("texture_input".to_string());
        // And the reading of the votes of a classifier (`votes.rs`).
        wanted.push("votes_input".to_string());
        found.sort();
        wanted.sort();
        assert_eq!(found, wanted);
    }

    /// Every shader declares its uniform block with the size of the Rust struct.
    #[test]
    fn uniform_block_matches_rust() {
        for (name, source) in shader_sources() {
            let module = naga::front::wgsl::parse_str(source).unwrap();
            let (block, size) = if name == "texture" {
                ("Params", std::mem::size_of::<texture::Params>())
            } else if name == "votes" {
                ("Params", std::mem::size_of::<votes::Params>())
            } else if name == "enlarge" {
                ("Params", std::mem::size_of::<levels::Params>())
            } else if name == "unpack" {
                ("Unpack", std::mem::size_of::<raw::UnpackUniform>())
            } else {
                ("Params", std::mem::size_of::<gpu::Params>())
            };
            let span = module.types.iter().find_map(|(_, t)| match (t.name.as_deref(), &t.inner) {
                (Some(n), naga::TypeInner::Struct { span, .. }) if n == block => Some(*span as usize),
                _ => None,
            });
            assert_eq!(span, Some(size), "{name}.wgsl");
        }
    }
}
