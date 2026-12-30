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

/// [`classifier`] with a second pass, which is trained on the same voxels of the same small scan.
pub fn two_passes(set: &FeatureSet, noise: i32, samples: u32, wrong: u32) -> PixelClassifier {
    use rvox_core::{NeighbourUse, Neighbours, SecondPass};
    use rvox_train::{Compute, SecondSource, VotesFrom, train_second};
    let mut c = classifier(set, noise, samples, wrong);
    let d = Dims::new(128, 128, 96);
    let volume = scan(d, noise, false);
    let cancel = CancelToken::new();
    let points: Vec<([u32; 3], u8)> = (0..samples)
        .map(|i| {
            // Squares of 8 x 8 voxels: strokes. (Single voxels anywhere would need the votes of the
            // whole scan.)
            let h = |n: u32| hash(u64::from(i / 64) + u64::from(n) * 1_000_003);
            let p = [h(1) % (d.x - 8) + i % 8, h(2) % (d.y - 8) + i / 8 % 8, h(3) % d.z];
            let wrongly = hash(u64::from(i) + 3_000_017);
            (p, if wrongly % 100 < wrong { (wrongly >> 8) as u8 % 3 } else { true_class(d, p[0], p[1], p[2]) })
        })
        .collect();
    let at: Vec<[u32; 3]> = points.iter().map(|p| p.0).collect();
    let source = SecondSource {
        scan: "synthetic".into(),
        volume: volume.clone(),
        mask: None,
        x: rvox_features::sample_features(&volume, set, IntensityWindow::default(), &at, &cancel).unwrap(),
        features: set.clone(),
        context: SecondPass::new_context(set.neighbourhood),
        strokes: (0..samples).map(|i| i / 64).collect(),
        points,
    };
    let compute = match rvox_render::GpuContext::new_headless(rvox_render::BackendPref::Auto) {
        Ok(g) => Compute::gpu(&g.device, &g.queue),
        Err(_) => Compute::cpu(),
    };
    let trained = train_second(&[source], &c.classes, IntensityWindow::default(), &TrainOptions::default(), &compute, VotesFrom::OtherParts, None, &cancel);
    c.second = Some(trained.unwrap().second);
    c.neighbours = Neighbours { mode: NeighbourUse::SecondPass, radius: 1 };
    c
}

/// The classes of [`shells`].
pub const SHELL_CLASSES: [&str; 4] = ["Wanted shell", "Other shell", "Bright core", "Rest"];

/// Side of the cube of voxels that holds one object of [`shells`].
pub const SHELL_CELL: u32 = 40;

/// The middle of the object in a cell of [`shells`], up to 3 voxels off the middle of the cell, and
/// whether its core is bright.
pub fn shell_object(cell: [u32; 3], seed: u64) -> ([f32; 3], bool) {
    let h = hash(u64::from(cell[0]) | u64::from(cell[1]) << 12 | u64::from(cell[2]) << 24 | seed << 36);
    let middle = [0, 1, 2].map(|a| (cell[a] * SHELL_CELL + SHELL_CELL / 2) as f32 + ((h >> (4 * a)) % 7) as f32 - 3.0);
    (middle, (u64::from(cell[0] + cell[1] + cell[2]) + seed).is_multiple_of(2))
}

/// Hollow objects of one kind of shell: half of them around a bright core, half around a dark
/// one, with a gap between core and shell. The two shells have the same grey value and the same
/// texture; what is inside tells them apart, and it is farther away than the features of a new
/// session reach. Gives the scan and the class (index in [`SHELL_CLASSES`]) of every voxel.
/// `seed`: another scan of the same kind.
pub fn shells(d: Dims, noise: i32, seed: u64) -> (Volume, Vec<u8>) {
    let mut grey = vec![0u8; d.voxels()];
    let mut class = vec![0u8; d.voxels()];
    for (i, (g, c)) in grey.iter_mut().zip(&mut class).enumerate() {
        let (x, y, z) = (i as u32 % d.x, i as u32 / d.x % d.y, i as u32 / (d.x * d.y));
        let (middle, bright) = shell_object([x, y, z].map(|v| v / SHELL_CELL), seed);
        let r = ((x as f32 - middle[0]).powi(2) + (y as f32 - middle[1]).powi(2) + (z as f32 - middle[2]).powi(2)).sqrt();
        let (mean, of) = match r {
            r if r < 6.0 && bright => (215, 2),
            r if r < 6.0 => (25, 3),
            r if (13.0..16.0).contains(&r) => (150, if bright { 0 } else { 1 }),
            _ => (105, 3),
        };
        let h = hash(i as u64 + 77 + (seed << 40));
        let n = if noise == 0 { 0 } else { ((h & 0xffff) as i32 % (2 * noise + 1) + (h >> 16) as i32 % (2 * noise + 1)) / 2 - noise };
        *g = (mean + n).clamp(0, 255) as u8;
        *c = of;
    }
    (Volume::from_u8(d, [1.0; 3], grey).unwrap(), class)
}

/// Strokes as a user paints them: short arcs and lines on a few slices, in the cells of the front
/// half of the scan (y below the middle). `of(x, y, z)` is the class of a voxel.
pub fn strokes(d: Dims, of: &dyn Fn(u32, u32, u32) -> u8) -> Vec<([u32; 3], u8)> {
    let mut out = Vec::new();
    // Squares of 9 x 9 voxels in a loose order on a few slices: inside one the brush follows one
    // class, that of its middle.
    for (n, z) in [21, 24, 60, 63].into_iter().filter(|&z| z < d.z).enumerate() {
        for y in (6..d.y / 2 - 6).step_by(13) {
            for x in (6..d.x - 6).step_by(13) {
                let h = hash(u64::from(x) * 7919 + u64::from(y) * 31 + n as u64);
                let class = of(x, y, z);
                // The rest is easy to find and gets few strokes.
                if class == 3 && !h.is_multiple_of(6) {
                    continue;
                }
                for v in y - 4..=y + 4 {
                    for u in x - 4..=x + 4 {
                        if of(u, v, z) == class {
                            out.push(([u, v, z], class));
                        }
                    }
                }
            }
        }
    }
    out
}

/// The classes of [`hairs`].
pub const HAIR_CLASSES: [&str; 4] = ["Particle", "Specimen", "Hair", "Background"];

/// Rows of thin hairs on a specimen, with open air on the other side: the hairs lie along x between
/// 60 and 200, 5 voxels across and 9 from middle to middle, so the gaps between them are background.
/// A few bright particles lie in the specimen. The grey value tells all classes apart. A second pass
/// that saw background in the open air only takes the gaps for hair. Gives the scan and the
/// class (index in [`HAIR_CLASSES`]) of every voxel. Made for scans of 240 x 240 voxels.
pub fn hairs(d: Dims, noise: i32) -> (Volume, Vec<u8>) {
    let mut grey = vec![0u8; d.voxels()];
    let mut class = vec![0u8; d.voxels()];
    for (i, (g, c)) in grey.iter_mut().zip(&mut class).enumerate() {
        let (x, y, z) = (i as u32 % d.x, i as u32 / d.x % d.y, i as u32 / (d.x * d.y));
        let (mean, of) = hair_scene(x, y, z);
        let h = hash(i as u64 + 991);
        let n = if noise == 0 { 0 } else { ((h & 0xffff) as i32 % (2 * noise + 1) + (h >> 16) as i32 % (2 * noise + 1)) / 2 - noise };
        *g = (mean + n).clamp(0, 255) as u8;
        *c = of;
    }
    (Volume::from_u8(d, [1.0; 3], grey).unwrap(), class)
}

/// Grey value and class of a voxel of [`hairs`].
fn hair_scene(x: u32, y: u32, z: u32) -> (i32, u8) {
    // Particles of 9 voxels across, one in each cell of 40 of the specimen, the first at z = 39.
    let c = |v: u32| (v % 40) as i32 - 20;
    if x < 56 && c(x).pow(2) + c(y).pow(2) + c(z + 21).pow(2) <= 20 {
        return (225, 0);
    }
    if x < 60 {
        return (150, 1);
    }
    // The hairs, bent a little; each second layer is moved by a third of the way.
    let bend = (3.0 * (x as f32 / 30.0).sin()).round() as i32;
    let (row, layer) = (y as i32 + bend, z as i32 / 9);
    let (a, b) = ((row + if layer % 2 == 0 { 0 } else { 3 }).rem_euclid(9) - 3, z as i32 % 9 - 3);
    if x < 200 && (30..210).contains(&y) && a * a + b * b <= 5 {
        return (110, 2);
    }
    (30, 3)
}

/// A few strokes as a user paints them on slice `z` of [`hairs`]: on particles, in the specimen,
/// along hairs, and two for the background in the open air. `cure`: 1 = some between the
/// hairs too, 2 = also in the specimen near its edge.
/// `z % 9` should be 3, a slice through the middle of a layer of hairs.
pub fn hair_strokes(z: u32, cure: u8) -> Vec<([u32; 3], u8)> {
    let mut out = Vec::new();
    let mut line = |from: [u32; 2], to: [u32; 2], half: u32, class: u8| {
        let steps = from[0].abs_diff(to[0]).max(from[1].abs_diff(to[1])).max(1);
        for s in 0..=steps {
            let at = |a: usize| (from[a] as i64 + (i64::from(to[a]) - i64::from(from[a])) * i64::from(s) / i64::from(steps)) as u32;
            for v in at(1).saturating_sub(half)..=at(1) + half {
                for u in at(0).saturating_sub(half)..=at(0) + half {
                    // The brush follows its class, as a careful user does.
                    if hair_scene(u, v, z).1 == class && !out.contains(&([u, v, z], class)) {
                        out.push(([u, v, z], class));
                    }
                }
            }
        }
    };
    for y in [20, 60, 100, 140] {
        line([19, y], [21, y], 2, 0);
    }
    for y in [38, 78, 118, 158] {
        line([8, y], [48, y], 2, 1);
    }
    for y in [45, 73, 101, 129] {
        line([80, y], [130, y], 2, 2);
    }
    line([228, 40], [228, 90], 3, 3);
    line([228, 130], [228, 190], 3, 3);
    if cure > 0 {
        for y in [52, 80, 108, 136] {
            line([140, y], [180, y], 2, 3);
        }
    }
    if cure > 1 {
        for y in [30, 90, 150] {
            line([57, y], [57, y + 30], 2, 1);
        }
    }
    out
}
