//! Feature rows for single voxels, used for training.

use crate::compute::{check_set, compute_region};
use rayon::prelude::*;
use rvox_core::{BlockF32, CancelToken, Error, FeatureSet, IntensityWindow, Result, Volume, VoxelBox};
use std::collections::BTreeMap;

/// Feature rows for single voxels (training). Returns `points.len() * set.channels()` values,
/// row-major: [point][channel]. The values must be bit-identical to what compute_region gives
/// at those voxels (use the same code path: group nearby points into small tiles).
/// Err when a point is outside the volume.
pub fn sample_features(
    volume: &Volume,
    set: &FeatureSet,
    window: IntensityWindow,
    points: &[[u32; 3]],
    cancel: &CancelToken,
) -> Result<Vec<f32>> {
    check_set(set)?;
    cancel.check()?;
    let dims = volume.dims().as_array();
    if let Some(p) = points.iter().find(|p| (0..3).any(|a| p[a] >= dims[a])) {
        return Err(Error::invalid(format!("point {p:?} is outside the volume {dims:?}")));
    }
    let channels = set.channels();
    if channels == 0 || points.is_empty() {
        return Ok(Vec::new());
    }

    // Points that are close together share one tile. The tile side grows with the halo,
    // because a wide halo is better used for more points (16 to 48 voxels).
    let side = (2 * set.halo()[0]).clamp(16, 48);
    let mut groups: BTreeMap<[u32; 3], Vec<usize>> = BTreeMap::new();
    for (i, p) in points.iter().enumerate() {
        groups.entry([p[2] / side, p[1] / side, p[0] / side]).or_default().push(i);
    }
    let groups: Vec<Vec<usize>> = groups.into_values().collect();

    // Value k of point i is at `i * channels + k` (all channels of a point side by side).
    let mut out = vec![0.0f32; points.len() * channels];
    // A few tiles at a time, so that the memory for tiles stays bounded.
    for batch in groups.chunks(rayon::current_num_threads().max(1)) {
        cancel.check()?;
        let results: Vec<(VoxelBox, Vec<BlockF32>)> = batch
            .par_iter()
            .map(|group| {
                // The smallest box around the points of this group.
                let mut low = points[group[0]];
                let mut high = low;
                for &i in group {
                    for a in 0..3 {
                        low[a] = low[a].min(points[i][a]);
                        high[a] = high[a].max(points[i][a]);
                    }
                }
                let core = VoxelBox::new(low, [high[0] - low[0] + 1, high[1] - low[1] + 1, high[2] - low[2] + 1]);
                Ok((core, compute_region(volume, core, set, window, cancel)?))
            })
            .collect::<Result<_>>()?;
        for (group, (core, blocks)) in batch.iter().zip(results) {
            for &i in group {
                let p = points[i];
                let o = core.origin;
                for (k, block) in blocks.iter().enumerate() {
                    out[i * channels + k] = block.get(p[0] - o[0], p[1] - o[1], p[2] - o[2]);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Dims, FeatureKind, FeatureSpec, Neighbourhood};

    fn all_features(neighbourhood: Neighbourhood, sigma: f32) -> FeatureSet {
        FeatureSet {
            version: 0,
            neighbourhood,
            features: FeatureKind::ALL.iter().map(|&kind| FeatureSpec { kind, sigma_vox: sigma }).collect(),
        }
    }

    #[test]
    fn samples_equal_the_region_bit_for_bit() {
        let volume = rvox_core::phantom::cube(24);
        let cancel = CancelToken::new();
        let window = IntensityWindow { lo: 0.05, hi: 0.9 };
        // Corners, borders, a cluster, a duplicate, in mixed order.
        let points = [[23, 23, 23], [0, 0, 0], [12, 12, 12], [13, 12, 12], [12, 12, 12], [0, 23, 5], [20, 3, 17], [17, 12, 12]];
        for n in [Neighbourhood::Volume3D, Neighbourhood::Slice2D] {
            let set = all_features(n, 1.0);
            let whole = compute_region(&volume, VoxelBox::of_dims(volume.dims()), &set, window, &cancel).unwrap();
            let rows = sample_features(&volume, &set, window, &points, &cancel).unwrap();
            assert_eq!(rows.len(), points.len() * set.channels());
            for (i, p) in points.iter().enumerate() {
                for (k, block) in whole.iter().enumerate() {
                    let want = block.get(p[0], p[1], p[2]);
                    assert_eq!(rows[i * set.channels() + k].to_bits(), want.to_bits(), "{n:?} point {p:?} channel {k}");
                }
            }
        }
    }

    #[test]
    fn empty_input_and_errors() {
        let volume = Volume::from_u8(Dims::new(1, 1, 1), [1.0; 3], vec![100]).unwrap();
        let set = all_features(Neighbourhood::Volume3D, 0.7);
        let w = IntensityWindow::default();
        let c = CancelToken::new();
        assert!(sample_features(&volume, &set, w, &[], &c).unwrap().is_empty());
        assert!(sample_features(&volume, &FeatureSet::default(), w, &[[0; 3]], &c).unwrap().is_empty());
        // A volume of one voxel: smoothed = the value, all derivatives = 0.
        let row = sample_features(&volume, &set, w, &[[0; 3]], &c).unwrap();
        assert!((row[0] - 100.0 / 255.0).abs() < 1e-6);
        assert!(row[1..].iter().all(|v| v.abs() < 1e-6), "{row:?}");
        for outside in [[1, 0, 0], [0, 1, 0], [0, 0, u32::MAX]] {
            assert!(matches!(sample_features(&volume, &set, w, &[[0; 3], outside], &c), Err(Error::Invalid(_))));
        }
        let bad = all_features(Neighbourhood::Volume3D, -1.0);
        assert!(matches!(sample_features(&volume, &bad, w, &[[0; 3]], &c), Err(Error::Invalid(_))));
        c.cancel();
        assert!(matches!(sample_features(&volume, &set, w, &[[0; 3]], &c), Err(Error::Cancelled)));
    }
}
