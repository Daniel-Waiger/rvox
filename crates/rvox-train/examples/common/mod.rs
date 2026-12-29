//! A synthetic scan and classifiers for the measuring examples.
#![allow(dead_code)]

use rvox_core::{
    CancelToken, ClassDef, Dims, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Neighbourhood, PixelClassifier, Volume,
};
use rvox_forest::{TrainOptions, TrainingSet};

/// Class of a voxel: a cylinder along z (class 1) in air (class 0), with balls (class 2).
pub fn true_class(d: Dims, x: u32, y: u32, z: u32) -> u8 {
    let r = |v: u32, n: u32| (v as f32 + 0.5) / n as f32 - 0.5;
    let (u, v) = (r(x, d.x), r(y, d.y));
    // Radius 0.40 of the width: the specimen fills pi * 0.4^2 = 50 % of the volume.
    if u * u + v * v > 0.16 {
        return 0;
    }
    let c = |v: u32| (v % 40) as i32 - 20;
    if c(x).pow(2) + c(y).pow(2) + c(z).pow(2) < 49 { 2 } else { 1 }
}

/// A number that looks random, from the place of the voxel.
fn hash(mut v: u64) -> u32 {
    v = (v ^ (v >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    v = (v ^ (v >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    (v ^ (v >> 33)) as u32
}

/// Grey value 0..=255: 12, 100 and 190 for the classes plus noise. `noise` = its half width;
/// the noise is the mean of two even spreads (a triangle).
fn grey(d: Dims, x: u32, y: u32, z: u32, noise: i32) -> u8 {
    let mean = [12, 100, 190][true_class(d, x, y, z) as usize];
    let h = hash(u64::from(x) + u64::from(d.x) * (u64::from(y) + u64::from(d.y) * u64::from(z)));
    let n = if noise == 0 { 0 } else { ((h & 0xffff) as i32 % (2 * noise + 1) + (h >> 16) as i32 % (2 * noise + 1)) / 2 - noise };
    (mean + n).clamp(0, 255) as u8
}

/// The scan, 8 bit or 16 bit (the low byte of 16-bit data is noise too).
pub fn scan(d: Dims, noise: i32, sixteen: bool) -> Volume {
    let slice = d.slice_len();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let per = (d.z as usize).div_ceil(threads).max(1);
    let fill = |z0: usize, out: &mut [u8]| {
        for (i, v) in out.iter_mut().enumerate() {
            let (z, i) = (z0 + i / slice, i % slice);
            *v = grey(d, (i % d.x as usize) as u32, (i / d.x as usize) as u32, z as u32, noise);
        }
    };
    let mut data = vec![0u8; d.voxels()];
    std::thread::scope(|s| {
        for (t, part) in data.chunks_mut(per * slice).enumerate() {
            s.spawn(move || fill(t * per, part));
        }
    });
    if sixteen {
        let wide = data.iter().enumerate().map(|(i, &v)| u16::from(v) << 8 | (hash(i as u64) & 0xff) as u16).collect();
        Volume::from_u16(d, [1.0; 3], wide).unwrap()
    } else {
        Volume::from_u8(d, [1.0; 3], data).unwrap()
    }
}

/// The features of a new session (4 channels, halo 7), or a heavy set (21 channels, scales up
/// to 8 voxels). `version`: 0 = every scale on the full volume, 1 = large ones on a copy.
pub fn features(heavy: bool, version: u32) -> FeatureSet {
    use FeatureKind::*;
    let f = |kind, sigma_vox| FeatureSpec { kind, sigma_vox };
    let features = if heavy {
        let mut l = Vec::new();
        for s in [1.0, 2.0, 4.0, 8.0] {
            l.extend([f(Smoothed, s), f(GradientMagnitude, s), f(LaplacianOfGaussian, s)]);
        }
        l.extend([f(HessianEigenvalues, 1.0), f(HessianEigenvalues, 2.0), f(StructureTensorEigenvalues, 2.0)]);
        l
    } else {
        vec![f(Smoothed, 1.0), f(Smoothed, 2.0), f(GradientMagnitude, 1.0), f(LaplacianOfGaussian, 2.0)]
    };
    FeatureSet { version, neighbourhood: Neighbourhood::Volume3D, features }
}

/// A classifier of 100 trees trained on `samples` voxels of a small scan of the same kind.
/// `wrong`: this many percent of the voxels have a class drawn at random, as a brush that
/// slips over a border gives. Wrong labels make deep trees with many nodes.
pub fn classifier(set: &FeatureSet, noise: i32, samples: u32, wrong: u32) -> PixelClassifier {
    let d = Dims::new(128, 128, 96);
    let volume = scan(d, noise, false);
    let cancel = CancelToken::new();
    let points: Vec<[u32; 3]> =
        (0..samples).map(|i| [hash(u64::from(i)) % d.x, hash(u64::from(i) + 1_000_003) % d.y, hash(u64::from(i) + 2_000_003) % d.z]).collect();
    let class = |(i, p): (usize, &[u32; 3])| {
        let h = hash(i as u64 + 3_000_017);
        if h % 100 < wrong { (h >> 8) as u8 % 3 } else { true_class(d, p[0], p[1], p[2]) }
    };
    let y = points.iter().enumerate().map(class).collect();
    let x = rvox_features::sample_features(&volume, set, IntensityWindow::default(), &points, &cancel).unwrap();
    let training = TrainingSet { num_features: set.channels(), num_classes: 3, x, y };
    let forest = rvox_forest::train(&training, &TrainOptions::default(), &cancel).unwrap().forest;
    PixelClassifier {
        name: "synthetic".into(),
        version: 1,
        classes: ["Background", "Specimen", "Particle"].map(|n| ClassDef { name: n.into(), color: [200, 100, 50] }).to_vec(),
        features: set.clone(),
        forest,
        trained_voxel_um: 1.0,
        training: Default::default(),
        neighbours: Default::default(),
        second: None,
    }
}
