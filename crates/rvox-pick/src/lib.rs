//! # rvox-pick — picking and selecting in the 3-D view (CPU)
//!
//! The user looks at a volume rendering of a specimen and works directly on it. This crate
//! does the voxel side of that; it has no GPU code and no UI, and reads memory-mapped
//! volumes as well as volumes in memory.
//!
//! | The user ... | Call |
//! |---|---|
//! | clicks an object on the surface ("3-D magic wand") | [`pick`], then [`grow_region`] |
//! | drags a round brush to select every object under it ("spray") | [`brush_points`], then [`spray`] |
//! | paints labels on the visible surface | [`brush_points`], then [`surface_voxels`] |
//! | asks for all objects that look like the selected ones | [`find_similar`] |
//!
//! ## Usage overview
//! ```
//! use rvox_pick::*;
//! use rvox_core::glam::Vec3;
//! use rvox_core::{CancelToken, ClipBox, VoxelBox, phantom};
//!
//! let volume = phantom::cube(32);
//! // What the renderer shows: window, lookup table, clip box and clip plane.
//! let vis = Visibility { window: [0.9, 1.0], lut: None, min_alpha: 0.1, clip_box: ClipBox::default(), clip_plane: None };
//! // The app makes one ray per screen point with the camera crate and copies origin and dir.
//! let ray = Ray { origin: Vec3::new(-2.0, 0.015, 0.015), dir: Vec3::X };
//! let hit = pick(&volume, &ray, &vis).expect("the dense ball");
//! let opts = WandOptions::default();
//! let cancel = CancelToken::new();
//! let region = grow_region(&volume, hit.voxel, &opts, &cancel)?;
//! assert!(region.contains(hit.voxel));
//!
//! // Brush: screen points -> rays (here all the same ray) -> one region per object hit.
//! let rays: Vec<Ray> = brush_points([100.0, 100.0], 2.0, 1.0).iter().map(|_| ray).collect();
//! assert_eq!(spray(&volume, &rays, &vis, &opts, &cancel)?.len(), 1);
//! assert_eq!(surface_voxels(&volume, &rays, &vis, 2.0).len(), 3);
//!
//! let find = FindOptions::new(VoxelBox::of_dims(volume.dims()));
//! let more = find_similar(&volume, &[region], opts.tolerance, &find, &cancel)?;
//! assert!(more.is_empty()); // the phantom has only one such ball
//! # Ok::<(), rvox_core::Error>(())
//! ```
//!
//! ## Conventions
//! * World space, volume coordinates and clipping are those of `rvox-core` and of the
//!   renderer's ray marcher: `world = (uvw - 0.5) * world_size`, voxel = `floor(uvw * dims)`,
//!   the clip box is in `uvw`, the clip plane removes points with `dot(normal, p) > offset`.
//! * [`pick`] reads the NEAREST voxel. The renderer may interpolate between voxels and it
//!   adds up the opacity of many faint samples, so what is picked can differ from what is
//!   seen by part of a voxel, or when the view shows a faint haze below `min_alpha`.
//! * Picking ignores the render mode and `opacity_scale`: it only looks at the window, the
//!   lookup table, the clip box and the clip plane.
//! * The first visible voxel is on the SURFACE of an object. In blurred data its value is
//!   between background and object, so a wand seeded there with a small tolerance can select
//!   only the rim. Use a larger tolerance, smoothing, or a higher window.

mod find;
mod region;
mod view;

pub use find::{Candidate, FindOptions, find_similar};
pub use region::{MAX_SMOOTH, Region, WandOptions, grow_region, spray};
pub use view::{PickHit, Ray, Visibility, brush_points, pick, pick_peak, surface_voxels, voxel_visible};

#[cfg(test)]
pub(crate) mod testutil {
    use rvox_core::{Dims, Volume};

    /// A volume with 10 um voxels whose value at (x, y, z) is `f(x, y, z)`.
    pub fn volume(d: [u32; 3], f: impl Fn(u32, u32, u32) -> u8) -> Volume {
        let mut data = Vec::new();
        for z in 0..d[2] {
            for y in 0..d[1] {
                for x in 0..d[0] {
                    data.push(f(x, y, z));
                }
            }
        }
        Volume::from_u8(Dims::new(d[0], d[1], d[2]), [10.0; 3], data).unwrap()
    }

    /// True when voxel (x, y, z) is within `r` voxels of the voxel `c`.
    pub fn in_ball(x: u32, y: u32, z: u32, c: [u32; 3], r: f64) -> bool {
        let d = |a: u32, b: u32| (a as f64 - b as f64).powi(2);
        d(x, c[0]) + d(y, c[1]) + d(z, c[2]) <= r * r
    }
}
