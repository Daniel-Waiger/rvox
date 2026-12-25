//! From a point on a shown slice to voxels: the planes of the viewer and of the label volume,
//! the brush and the part of the volume that a slice is.

use rvox_core::{Dims, VoxelBox};
use rvox_labels::{LabelVolume, SliceAxis};
use rvox_measure::SliceRef;
use rvox_proc::Axis;

/// The plane of the label volume for a plane of the viewer. Both name a plane by the axis
/// that is perpendicular to it, and both use (u, v) = (x, y), (x, z), (y, z).
pub(super) fn slice_axis(axis: Axis) -> SliceAxis {
    match axis {
        Axis::X => SliceAxis::X,
        Axis::Y => SliceAxis::Y,
        Axis::Z => SliceAxis::Z,
    }
}

/// The voxel coordinates (x, y, z) of the slice point `(u, v)`.
///
/// Formula: the two coordinates in the plane are `u` and `v`; the third one is the centre of
/// the slice, `index + 0.5`, because voxel `i` covers `[i, i + 1)`. Example: point (10, 20)
/// on XZ slice 7 is x = 10, y = 7.5, z = 20.
pub(super) fn voxel_point(slice: SliceRef, [u, v]: [f32; 2]) -> [f32; 3] {
    let n = slice.index as f32 + 0.5;
    match slice.axis {
        Axis::Z => [u, v, n],
        Axis::Y => [u, n, v],
        Axis::X => [n, u, v],
    }
}

/// The box of the volume that a slice is: one voxel thick.
pub(super) fn slice_region(slice: SliceRef, dims: Dims) -> VoxelBox {
    let d = dims.as_array();
    let across = match slice.axis {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    };
    let mut origin = [0; 3];
    let mut size = d;
    origin[across] = slice.index.min(d[across].saturating_sub(1));
    size[across] = 1;
    VoxelBox::new(origin, size)
}

/// Paint the path `points` on `slice` with `label` (0 erases). `ball`: a 3-D ball at every
/// point of the path (the viewer gives points at most half a radius apart, so there are no
/// gaps); else discs on this slice only. Returns the voxels changed.
pub(super) fn paint(labels: &mut LabelVolume, slice: SliceRef, points: &[[f32; 2]], radius: f32, label: u8, ball: bool) -> u64 {
    if ball {
        points.iter().map(|p| labels.paint_ball(voxel_point(slice, *p), radius, label)).sum()
    } else {
        labels.paint_stroke(slice_axis(slice.axis), slice.index, points, radius, label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voxels(labels: &LabelVolume) -> Vec<[u32; 3]> {
        labels.labelled().into_iter().map(|(p, _)| p).collect()
    }

    #[test]
    fn a_stroke_on_each_plane_paints_the_voxels_of_that_slice() {
        let dims = Dims::new(20, 30, 40);
        // A radius below 0.5 paints exactly the voxel under the point.
        let cases = [
            (Axis::Z, [[2.5, 3.5]], [2, 3, 7]),
            (Axis::Y, [[2.5, 33.5]], [2, 7, 33]),
            (Axis::X, [[25.5, 33.5]], [7, 25, 33]),
        ];
        for (axis, points, expect) in cases {
            for ball in [false, true] {
                let mut labels = LabelVolume::new(dims);
                paint(&mut labels, SliceRef { axis, index: 7 }, &points, 0.2, 1, ball);
                assert_eq!(voxels(&labels), [expect], "{axis:?} ball {ball}");
                // The overlay of that plane shows the voxel at the point that was painted.
                let image = labels.slice(slice_axis(axis), 7);
                let at = points[0][0] as usize + image.size[0] as usize * points[0][1] as usize;
                assert_eq!(image.data[at], 1, "{axis:?} overlay");
            }
        }
    }

    #[test]
    fn a_ball_reaches_other_slices_and_a_disc_does_not() {
        let slice = SliceRef { axis: Axis::Y, index: 10 };
        let count_slices = |ball| {
            let mut labels = LabelVolume::new(Dims::new(32, 32, 32));
            paint(&mut labels, slice, &[[16.5, 16.5], [18.5, 16.5]], 3.0, 2, ball);
            let mut ys: Vec<u32> = voxels(&labels).iter().map(|p| p[1]).collect();
            ys.sort_unstable();
            ys.dedup();
            ys
        };
        assert_eq!(count_slices(false), [10]);
        assert_eq!(count_slices(true), [7, 8, 9, 10, 11, 12, 13]);
    }

    #[test]
    fn regions_are_one_voxel_thick() {
        let dims = Dims::new(20, 30, 40);
        let at = |axis, index| slice_region(SliceRef { axis, index }, dims);
        assert_eq!(at(Axis::Z, 5), VoxelBox::new([0, 0, 5], [20, 30, 1]));
        assert_eq!(at(Axis::Y, 5), VoxelBox::new([0, 5, 0], [20, 1, 40]));
        assert_eq!(at(Axis::X, 99), VoxelBox::new([19, 0, 0], [1, 30, 40]));
    }
}
