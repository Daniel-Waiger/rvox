//! The view of a crop region: the voxels outside of a box, a cylinder or a freeform outline are
//! hidden or drawn faintly.
//!
//! The shader finds the place of a sample in the *unit frame* of the region, where the region
//! goes from -1 to 1 on each axis, with one 3 x 4 matrix. A freeform outline is a small picture
//! (a mask), so the cost does not depend on the number of its points. A change of the place, the
//! size or the turn changes only a few numbers.

use rvox_core::glam::{DVec3, Vec3};
use rvox_core::{CropRegion, CropShape};

/// Edge of the mask picture in texels.
pub(crate) const MASK_EDGE: u32 = 1024;

/// What the shader needs to know about a region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropView {
    /// Volume coordinates (0..1) to the unit frame: `dot(row.xyz, p) + row.w`.
    pub(crate) rows: [[f32; 4]; 3],
    /// Bounds in the unit frame (larger than -1..1 when the lines of sight spread).
    pub(crate) lo: Vec3,
    pub(crate) hi: Vec3,
    /// 0 = box, 1 = cylinder, 2 = freeform.
    pub(crate) shape: f32,
    /// The eye across the view, in the unit frame, and how much the outline grows from the middle
    /// to the far end.
    pub(crate) eye: Vec3,
    /// Factor for the opacity outside of the region; 0 = hidden.
    pub(crate) outside: f32,
}

impl CropView {
    /// `size_um`: the edges of the whole volume. `outside`: how much of the opacity stays outside
    /// of the region, 0 to 1. It works in composite mode; the other modes hide the outside.
    /// A freeform region also needs its mask: `VolumeRenderer::set_crop_mask`.
    pub fn new(region: &CropRegion, size_um: [f64; 3], outside: f32) -> Self {
        let solid = region.solid();
        let half = region.half().max(DVec3::splat(1e-9));
        let size = DVec3::from(size_um);
        let zero = solid.to_frame(DVec3::ZERO) / half;
        // Columns of the matrix: where one step along an edge of the volume goes.
        let steps = [DVec3::X, DVec3::Y, DVec3::Z].map(|a| (solid.to_frame(a * size) - solid.to_frame(DVec3::ZERO)) / half);
        let rows = [0, 1, 2].map(|i| [steps[0][i] as f32, steps[1][i] as f32, steps[2][i] as f32, zero[i] as f32]);
        let (lo, hi) = solid.frame_bounds();
        let (shape, eye) = match &region.shape {
            CropShape::Box => (0.0, None),
            CropShape::Cylinder => (1.0, None),
            CropShape::Freeform(o) => (2.0, o.eye),
        };
        let eye = eye.map_or(Vec3::ZERO, |e| DVec3::new(e[0] / half.x, e[1] / half.y, half.z / -e[2]).as_vec3());
        Self { rows, lo: (lo / half).as_vec3(), hi: (hi / half).as_vec3(), shape, eye, outside: outside.clamp(0.0, 1.0) }
    }
}

/// The mask of a region: 255 inside the outline, for `VolumeRenderer::set_crop_mask`. `None` for a
/// region without an outline.
pub fn crop_mask(region: &CropRegion) -> Option<Vec<u8>> {
    let CropShape::Freeform(outline) = &region.shape else { return None };
    let flat = CropRegion {
        name: String::new(),
        shape: CropShape::Freeform(rvox_core::Outline { points: outline.points.clone(), eye: None }),
        centre_um: [0.0; 3],
        size_um: [2.0; 3],
        angles_deg: [0.0; 3],
    };
    let solid = flat.solid();
    let n = MASK_EDGE as usize;
    let at = |i: usize| (i as f64 + 0.5) / n as f64 * 2.0 - 1.0;
    let mut mask = vec![0u8; n * n];
    let mut spans = Vec::new();
    for (j, row) in mask.chunks_exact_mut(n).enumerate() {
        solid.spans(DVec3::new(at(0), at(j), 0.0), DVec3::X * (2.0 / n as f64), n, &mut spans);
        for s in &spans {
            row[s.clone()].fill(255);
        }
    }
    Some(mask)
}

pub(crate) fn mask_texture(device: &wgpu::Device, edge: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rvox crop mask"),
        size: wgpu::Extent3d { width: edge, height: edge, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Outline;

    #[test]
    fn the_unit_frame_and_the_mask() {
        let outline = Outline { points: vec![[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0]], eye: Some([2.0, 0.0, -20.0]) };
        let r = CropRegion {
            name: "r".into(),
            shape: CropShape::Freeform(outline),
            centre_um: [50.0, 20.0, 30.0],
            size_um: [10.0, 8.0, 20.0],
            angles_deg: [0.0, 0.0, 90.0],
        };
        let v = CropView::new(&r, [100.0, 80.0, 60.0], 0.0);
        let q = |p: [f32; 3]| v.rows.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
        let near = |a: [f32; 3], b: [f32; 3]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5), "{a:?} {b:?}");
        near(q([0.5, 0.25, 0.5]), [0.0; 3]);
        // The x edge of the region (half: 5) lies along y of the volume.
        near(q([0.5, 0.3125, 0.5]), [1.0, 0.0, 0.0]);
        near(q([0.46, 0.25, 40.0 / 60.0]), [0.0, 1.0, 1.0]);
        assert_eq!((v.eye, v.shape), (Vec3::new(0.4, 0.0, 0.5), 2.0));
        assert!((v.hi - Vec3::new(1.3, 1.5, 1.0)).length() < 1e-6 && (v.lo - Vec3::new(-1.7, -1.5, -1.0)).length() < 1e-6, "{v:?}");
        let m = crop_mask(&r).unwrap();
        let n = MASK_EDGE as usize;
        assert_eq!((m[0], m[n - 2], m[n * n - 1], m[n * (n - 2)]), (255, 255, 0, 255));
        let share = m.iter().filter(|v| **v > 0).count() as f64 / (n * n) as f64;
        assert!((share - 0.5).abs() < 0.002, "{share}");
        assert!(crop_mask(&CropRegion { shape: CropShape::Box, ..r }).is_none());
    }
}
