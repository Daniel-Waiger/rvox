//! A synthetic scan with a known count, shared by the tests.
//!
//! A large specimen ball (class index 0) carries small particle balls (class index 1) on its
//! surface: 5 single ones and 2 that touch each other. One more particle floats 3 voxels
//! above the surface and one far away. A thin rod of the particle class sticks out; it is
//! long and thin and must not be counted.
//!
//! With no shell rule the count is 9, with a shell of 10 um 8, with a shell of 5 um 7.

use rvox_core::{Block, BlockU8, Dims, Volume, VoxelBox};
use rvox_count::CountSettings;
use rvox_labels::DenseWriter;
use std::path::Path;

pub const N: u32 = 64;
pub const VOXEL_UM: f64 = 2.5;
const C: f64 = 32.0;
pub const SPECIMEN_R: f64 = 18.0;
const PARTICLE_R: f64 = 4.0;
/// Label values in the file: class index + 1.
const SPECIMEN: u8 = 1;
const PARTICLE: u8 = 2;

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Distance from `p` to the segment a-b.
fn dist_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let ap: [f64; 3] = std::array::from_fn(|i| p[i] - a[i]);
    let t = ((0..3).map(|i| ab[i] * ap[i]).sum::<f64>() / (0..3).map(|i| ab[i] * ab[i]).sum::<f64>()).clamp(0.0, 1.0);
    dist(p, std::array::from_fn(|i| a[i] + t * ab[i]))
}

fn particle_centres() -> Vec<[f64; 3]> {
    let r = SPECIMEN_R + 3.5;
    // Five single particles on the axes.
    let mut out = vec![[C + r, C, C], [C - r, C, C], [C, C + r, C], [C, C - r, C], [C, C, C - r]];
    // Two that touch each other.
    out.extend([[C - 3.5, C, C + r], [C + 3.5, C, C + r]]);
    // One whose nearest voxel is about 3 voxels above the surface, and one far away.
    let near = (SPECIMEN_R + PARTICLE_R + 2.5) / 3f64.sqrt();
    out.push([C + near, C + near, C - near]);
    out.push([56.0, 56.0, 56.0]);
    out
}

/// Class index + 1 of every voxel.
pub fn scene_labels() -> BlockU8 {
    let balls = particle_centres();
    let outward = 1.0 / 3f64.sqrt();
    let rod_end = |r: f64| [C - r * outward, C - r * outward, C - r * outward];
    let mut out: BlockU8 = Block::new([N; 3]);
    for z in 0..N {
        for y in 0..N {
            for x in 0..N {
                let p = [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5];
                let v = if balls.iter().any(|&c| dist(p, c) <= PARTICLE_R)
                    || dist_segment(p, rod_end(18.0), rod_end(36.0)) <= 1.5
                {
                    PARTICLE
                } else if dist(p, [C; 3]) <= SPECIMEN_R {
                    SPECIMEN
                } else {
                    0
                };
                out.set(x, y, z, v);
            }
        }
    }
    out
}

/// The scan that belongs to the labels.
pub fn scene_volume(labels: &BlockU8) -> Volume {
    let data = labels.data.iter().map(|&v| [12u8, 95, 215][v as usize]).collect();
    Volume::from_u8(Dims::new(N, N, N), [VOXEL_UM; 3], data).unwrap()
}

/// Write the labels as tiles of 40 voxels.
pub fn write_labels(path: &Path, labels: &BlockU8) {
    let dims = Dims::new(labels.size[0], labels.size[1], labels.size[2]);
    let mut writer = DenseWriter::<u8>::create(path, dims).unwrap();
    for at in VoxelBox::tiles(dims, [40; 3]) {
        let mut block: BlockU8 = Block::new(at.size);
        for z in 0..at.size[2] {
            for y in 0..at.size[1] {
                for x in 0..at.size[0] {
                    block.set(x, y, z, labels.get(at.origin[0] + x, at.origin[1] + y, at.origin[2] + z));
                }
            }
        }
        writer.write_tile(at, &block).unwrap();
    }
    writer.finish().unwrap();
}

/// Settings for the particles of the scene (20 um across).
pub fn settings(shell_um: Option<f64>) -> CountSettings {
    CountSettings { specimen_class: Some(0), shell_um, ..CountSettings::for_object(20.0, VOXEL_UM, 1) }
}
