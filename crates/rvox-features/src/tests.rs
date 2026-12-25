//! Tests of the features as a whole.

use crate::{MAX_SIGMA, compute_features, compute_region};
use rvox_core::{
    BlockF32, CancelToken, Dims, Error, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Neighbourhood, Result,
    Volume, VoxelBox,
};

const BOTH: [Neighbourhood; 2] = [Neighbourhood::Slice2D, Neighbourhood::Volume3D];

fn one(neighbourhood: Neighbourhood, kind: FeatureKind, sigma: f32) -> FeatureSet {
    FeatureSet { neighbourhood, features: vec![FeatureSpec { kind, sigma_vox: sigma }] }
}

/// An input block for `set` with a core of `core` voxels, filled with `f(x, y, z)`;
/// the coordinates are counted from the middle of the block.
fn input(set: &FeatureSet, core: [u32; 3], f: impl Fn(f32, f32, f32) -> f32) -> BlockF32 {
    let h = set.halo();
    let mut b = BlockF32::new([core[0] + 2 * h[0], core[1] + 2 * h[1], core[2] + 2 * h[2]]);
    for z in 0..b.size[2] {
        for y in 0..b.size[1] {
            for x in 0..b.size[0] {
                let c = |i: u32, n: u32| i as f32 - (n / 2) as f32;
                let v = f(c(x, b.size[0]), c(y, b.size[1]), c(z, b.size[2]));
                b.set(x, y, z, v);
            }
        }
    }
    b
}

fn run(input: &BlockF32, set: &FeatureSet) -> Vec<BlockF32> {
    compute_features(input, set, &CancelToken::new()).unwrap()
}

fn assert_all(block: &BlockF32, want: f32, tol: f32) {
    for &v in &block.data {
        assert!((v - want).abs() <= tol, "got {v}, want {want}");
    }
}

#[test]
fn smoothed_constant_stays_and_derivatives_vanish() {
    for n in BOTH {
        let set = FeatureSet {
            neighbourhood: n,
            features: FeatureKind::ALL.iter().map(|&kind| FeatureSpec { kind, sigma_vox: 1.3 }).collect(),
        };
        let out = run(&input(&set, [3, 4, 2], |_, _, _| 0.37), &set);
        assert_eq!(out.len(), set.channels());
        assert!(out.iter().all(|b| b.size == [3, 4, 2]));
        assert_all(&out[0], 0.37, 1e-6);
        for b in &out[1..] {
            assert_all(b, 0.0, 1e-5);
        }
    }
}

#[test]
fn gradient_of_a_ramp() {
    for n in BOTH {
        let set = one(n, FeatureKind::GradientMagnitude, 1.5);
        for axis in 0..n.dimensions() {
            let out = run(&input(&set, [5, 5, 3], |x, y, z| -0.25 * [x, y, z][axis]), &set);
            assert_all(&out[0], 0.25, 1e-5);
        }
        // Slopes 3 and 4 along x and y: length 5.
        let out = run(&input(&set, [4, 4, 2], |x, y, _| 3.0 * x + 4.0 * y), &set);
        assert_all(&out[0], 5.0, 1e-4);
    }
}

#[test]
fn structure_tensor_of_a_ramp() {
    for n in BOTH {
        let set = one(n, FeatureKind::StructureTensorEigenvalues, 2.0);
        for axis in 0..n.dimensions() {
            let out = run(&input(&set, [3, 3, 3], |x, y, z| 0.5 * [x, y, z][axis]), &set);
            assert_eq!(out.len(), n.dimensions());
            assert_all(&out[0], 0.25, 1e-5);
            for b in &out[1..] {
                assert_all(b, 0.0, 1e-5);
            }
        }
        // A slanted ramp: one eigenvalue = squared length of the slope (0.3, 0.4).
        let out = run(&input(&set, [3, 3, 3], |x, y, _| 0.3 * x + 0.4 * y), &set);
        assert_all(&out[0], 0.25, 1e-5);
        assert_all(&out[1], 0.0, 1e-5);
    }
}

#[test]
fn laplacian_of_a_parabola() {
    for n in BOTH {
        let sigma = 1.5;
        let set = one(n, FeatureKind::LaplacianOfGaussian, sigma);
        for axis in 0..n.dimensions() {
            let out = run(&input(&set, [5, 5, 5], |x, y, z| [x, y, z][axis].powi(2)), &set);
            assert_all(&out[0], sigma * sigma * 2.0, 1e-3);
        }
    }
}

#[test]
fn hessian_eigenvalues_of_a_paraboloid() {
    let sigma = 1.2f32;
    let s2 = sigma * sigma;
    for n in BOTH {
        let set = one(n, FeatureKind::HessianEigenvalues, sigma);
        let out = run(&input(&set, [5, 5, 5], |x, y, _| x * x + 2.0 * y * y), &set);
        assert_eq!(out.len(), n.dimensions());
        assert_all(&out[0], 4.0 * s2, 1e-3);
        assert_all(&out[1], 2.0 * s2, 1e-3);
        if n == Neighbourhood::Volume3D {
            assert_all(&out[2], 0.0, 1e-3);
        }
        // Mixed derivative: f = x*y has the eigenvalues +1 and -1.
        let out = run(&input(&set, [5, 5, 5], |x, y, _| x * y), &set);
        assert_all(&out[0], s2, 1e-3);
        assert_all(out.last().unwrap(), -s2, 1e-3);
    }
    // The mixed derivatives that involve z.
    let set = one(Neighbourhood::Volume3D, FeatureKind::HessianEigenvalues, sigma);
    for f in [|x: f32, _: f32, z: f32| x * z, |_: f32, y: f32, z: f32| y * z] {
        let out = run(&input(&set, [3, 3, 3], f), &set);
        assert_all(&out[0], s2, 1e-3);
        assert_all(&out[1], 0.0, 1e-3);
        assert_all(&out[2], -s2, 1e-3);
    }
}

#[test]
fn ball_gives_the_strongest_blob_near_r_over_root_3() {
    let (n, c, r) = (31u32, 15i32, 5.0f32);
    let mut data = vec![0u8; (n * n * n) as usize];
    for (i, v) in data.iter_mut().enumerate() {
        let i = i as i32;
        let n = n as i32;
        let d2 = (i % n - c).pow(2) + (i / n % n - c).pow(2) + (i / (n * n) - c).pow(2);
        if (d2 as f32) <= r * r {
            *v = 255;
        }
    }
    let volume = Volume::from_u8(Dims::new(n, n, n), [1.0; 3], data).unwrap();
    let region = VoxelBox::new([12, 12, 12], [7, 7, 7]);
    let sigmas = [1.4, 2.0, r / 3.0f32.sqrt(), 3.9, 5.0];
    let mut at_centre = Vec::new();
    for sigma in sigmas {
        let set = one(Neighbourhood::Volume3D, FeatureKind::LaplacianOfGaussian, sigma);
        let out = compute_region(&volume, region, &set, IntensityWindow::default(), &CancelToken::new()).unwrap();
        let centre = out[0].get(3, 3, 3);
        assert!(centre < 0.0);
        if sigma == sigmas[2] {
            let lowest = out[0].data.iter().copied().fold(f32::MAX, f32::min);
            assert_eq!(lowest, centre);
        }
        at_centre.push(centre);
    }
    let best = (0..sigmas.len()).min_by(|&a, &b| at_centre[a].total_cmp(&at_centre[b])).unwrap();
    assert_eq!(best, 2, "{at_centre:?}");
}

/// A volume with irregular values.
fn noise(dims: Dims) -> Volume {
    let data = (0..dims.voxels() as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    Volume::from_u8(dims, [1.0; 3], data).unwrap()
}

fn mixed_set(neighbourhood: Neighbourhood) -> FeatureSet {
    let spec = |kind, sigma_vox| FeatureSpec { kind, sigma_vox };
    FeatureSet {
        neighbourhood,
        features: vec![
            spec(FeatureKind::HessianEigenvalues, 1.6),
            spec(FeatureKind::Smoothed, 0.7),
            spec(FeatureKind::StructureTensorEigenvalues, 1.0),
            spec(FeatureKind::GradientMagnitude, 1.6),
            spec(FeatureKind::LaplacianOfGaussian, 0.7),
            spec(FeatureKind::Smoothed, 1.6),
        ],
    }
}

#[test]
fn channels_match_each_feature_alone_in_list_order() {
    let volume = noise(Dims::new(14, 12, 10));
    let region = VoxelBox::new([0, 2, 1], [9, 8, 7]);
    let (w, c) = (IntensityWindow::default(), CancelToken::new());
    for n in BOTH {
        let set = mixed_set(n);
        let together = compute_region(&volume, region, &set, w, &c).unwrap();
        let alone: Vec<BlockF32> = set
            .features
            .iter()
            .flat_map(|f| compute_region(&volume, region, &one(n, f.kind, f.sigma_vox), w, &c).unwrap())
            .collect();
        assert_eq!(together.len(), set.channels());
        assert_eq!(together, alone);
        // Eigenvalues largest first (channels 0.. are the Hessian).
        let k = n.dimensions();
        for i in 0..region.voxels() {
            assert!((1..k).all(|j| together[j - 1].data[i] >= together[j].data[i]));
        }
    }
}

#[test]
fn tiles_give_the_same_values() {
    let volume = noise(Dims::new(13, 11, 9));
    let (w, c) = (IntensityWindow { lo: 0.1, hi: 0.8 }, CancelToken::new());
    let dims = volume.dims();
    for n in BOTH {
        let set = mixed_set(n);
        let whole = compute_region(&volume, VoxelBox::of_dims(dims), &set, w, &c).unwrap();
        for tile in [[5, 4, 3], [13, 11, 1], [1, 11, 9]] {
            for core in VoxelBox::tiles(dims, tile) {
                let part = compute_region(&volume, core, &set, w, &c).unwrap();
                for (k, block) in part.iter().enumerate() {
                    for z in 0..core.size[2] {
                        for y in 0..core.size[1] {
                            for x in 0..core.size[0] {
                                let want = whole[k].get(core.origin[0] + x, core.origin[1] + y, core.origin[2] + z);
                                assert!((block.get(x, y, z) - want).abs() <= 1e-6, "{n:?} channel {k} tile {core:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn slices_are_independent_in_2d() {
    let volume = noise(Dims::new(10, 9, 4));
    let set = mixed_set(Neighbourhood::Slice2D);
    let (w, c) = (IntensityWindow::default(), CancelToken::new());
    let whole = compute_region(&volume, VoxelBox::of_dims(volume.dims()), &set, w, &c).unwrap();
    for z in 0..4u32 {
        let slice = volume.as_u8().unwrap()[90 * z as usize..][..90].to_vec();
        let flat = Volume::from_u8(Dims::new(10, 9, 1), [1.0; 3], slice).unwrap();
        let part = compute_region(&flat, VoxelBox::of_dims(flat.dims()), &set, w, &c).unwrap();
        for (k, block) in part.iter().enumerate() {
            assert_eq!(block.data, whole[k].data[90 * z as usize..][..90], "slice {z} channel {k}");
        }
    }
}

#[test]
fn thread_count_does_not_change_the_result() {
    let volume = noise(Dims::new(12, 12, 8));
    let set = mixed_set(Neighbourhood::Volume3D);
    let go = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            compute_region(&volume, VoxelBox::of_dims(volume.dims()), &set, IntensityWindow::default(), &CancelToken::new())
                .unwrap()
        })
    };
    assert_eq!(go(1), go(3));
}

#[test]
fn eight_and_sixteen_bit_give_the_same_features() {
    let (a, b) = (rvox_core::phantom::cube(16), rvox_core::phantom::cube_u16(16));
    let set = mixed_set(Neighbourhood::Volume3D);
    let region = VoxelBox::new([3, 3, 3], [10, 10, 10]);
    let (w, c) = (IntensityWindow::default(), CancelToken::new());
    assert_eq!(compute_region(&a, region, &set, w, &c).unwrap(), compute_region(&b, region, &set, w, &c).unwrap());
}

#[test]
fn errors_and_cancel() {
    let set = one(Neighbourhood::Volume3D, FeatureKind::GradientMagnitude, 1.0);
    let c = CancelToken::new();
    let is_invalid = |r: Result<Vec<BlockF32>>| matches!(r, Err(Error::Invalid(_)));
    // halo 4: at least 9 voxels on each axis.
    assert_eq!(run(&BlockF32::new([9, 9, 9]), &set)[0].size, [1, 1, 1]);
    for size in [[8, 9, 9], [9, 8, 9], [9, 9, 8], [0, 0, 0]] {
        assert!(is_invalid(compute_features(&BlockF32::new(size), &set, &c)));
    }
    let wrong_length = BlockF32 { size: [9, 9, 9], data: vec![0.0; 7] };
    assert!(is_invalid(compute_features(&wrong_length, &set, &c)));
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX] {
        let set = one(Neighbourhood::Volume3D, FeatureKind::StructureTensorEigenvalues, bad);
        assert!(is_invalid(compute_features(&BlockF32::new([9, 9, 9]), &set, &c)));
        let volume = rvox_core::phantom::cube(8);
        let region = VoxelBox::of_dims(volume.dims());
        assert!(is_invalid(compute_region(&volume, region, &set, IntensityWindow::default(), &c)));
    }
    // A large but valid sigma on a small block is only "too small".
    let wide = one(Neighbourhood::Volume3D, FeatureKind::Smoothed, MAX_SIGMA);
    assert!(is_invalid(compute_features(&BlockF32::new([9, 9, 9]), &wide, &c)));
    // NaN values do not panic.
    let nan = BlockF32 { size: [9, 9, 9], data: vec![f32::NAN; 729] };
    assert!(run(&nan, &set)[0].data[0].is_nan());
    // No features: no channels.
    assert!(run(&BlockF32::new([2, 2, 2]), &FeatureSet::default()).is_empty());
    // Empty region and a region too large for the memory.
    let volume = rvox_core::phantom::cube(8);
    let w = IntensityWindow::default();
    assert!(is_invalid(compute_region(&volume, VoxelBox::new([0; 3], [0, 1, 1]), &set, w, &c)));
    assert!(is_invalid(compute_region(&volume, VoxelBox::new([0; 3], [u32::MAX; 3]), &set, w, &c)));
    c.cancel();
    assert!(matches!(compute_features(&BlockF32::new([9, 9, 9]), &set, &c), Err(Error::Cancelled)));
    assert!(matches!(compute_region(&volume, VoxelBox::new([0; 3], [2; 3]), &set, w, &c), Err(Error::Cancelled)));
}
