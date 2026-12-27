//! The whole counting chain on the CPU, on a synthetic specimen with a known answer:
//! paint a few training labels, train the classifier, classify every voxel, split touching
//! objects, measure them, apply the rules, count.
//!
//! The specimen: a large dim ball (the carrier) with 12 small bright balls on its surface
//! (single particles), 3 more bright balls that touch each other (a clump) and 2 thin bright
//! rods (long thin objects, which must not be counted). The right count is 15.

use rvox_core::{
    BlockU8, BorderNote, CancelToken, Dims, FeatureKind, FeatureSet, FeatureSpec, IntensityWindow, Neighbourhood,
    ObjectRecord, Volume, VoxelBox,
};
use rvox_features::{compute_region, sample_features};
use rvox_forest::{TrainOptions, TrainingSet, classify_blocks, train};
use rvox_labels::LabelVolume;
use rvox_objects::{
    BlockMask, ObjectRules, SplitOptions, TilingOptions, apply_rules, measure_objects, objects_tiled, split_touching,
};

const N: u32 = 72;
const C: f64 = 36.0;
const BODY_R: f64 = 20.0;
const PARTICLE_R: f64 = 4.0;
const VOXEL_UM: f64 = 2.5;

fn unit(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

/// The 12 corners of an icosahedron: directions that are far from each other.
fn directions() -> Vec<[f64; 3]> {
    let p = (1.0 + 5f64.sqrt()) / 2.0;
    let mut out = Vec::new();
    for a in [-1.0, 1.0] {
        for b in [-p, p] {
            out.extend([unit([0.0, a, b]), unit([a, b, 0.0]), unit([b, 0.0, a])]);
        }
    }
    out
}

fn particle_centres() -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let singles = directions().iter().map(|d| [C + d[0] * 23.5, C + d[1] * 23.5, C + d[2] * 23.5]).collect();
    let d = unit([1.0, 1.0, 1.0]);
    let p = [C + d[0] * 24.0, C + d[1] * 24.0, C + d[2] * 24.0];
    let clump = vec![[p[0] - 3.5, p[1], p[2]], [p[0] + 3.5, p[1], p[2]], [p[0], p[1] + 6.0, p[2]]];
    (singles, clump)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Distance from `p` to the segment a-b.
fn dist_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let t = ((ab[0] * ap[0] + ab[1] * ap[1] + ab[2] * ap[2]) / (ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2])).clamp(0.0, 1.0);
    dist(p, [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]])
}

fn specimen() -> Volume {
    let (singles, clump) = particle_centres();
    let rods: Vec<([f64; 3], [f64; 3])> = [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0]]
        .iter()
        .map(|d| {
            let d = unit(*d);
            ([C + d[0] * 19.0, C + d[1] * 19.0, C + d[2] * 19.0], [C + d[0] * 31.0, C + d[1] * 31.0, C + d[2] * 31.0])
        })
        .collect();
    let mut data = Vec::with_capacity((N * N * N) as usize);
    let mut state = 0x9e3779b97f4a7c15u64;
    for z in 0..N {
        for y in 0..N {
            for x in 0..N {
                let p = [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5];
                let mut v = 12.0;
                if dist(p, [C, C, C]) <= BODY_R {
                    v = 95.0;
                }
                let in_particle = singles.iter().chain(&clump).any(|c| dist(p, *c) <= PARTICLE_R);
                if in_particle || rods.iter().any(|(a, b)| dist_segment(p, *a, *b) <= 1.0) {
                    v = 215.0;
                }
                // Noise of +-6 grey values from a small seeded generator.
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let noise = ((state >> 40) % 13) as f64 - 6.0;
                data.push((v + noise).clamp(0.0, 255.0) as u8);
            }
        }
    }
    Volume::from_u8(Dims::new(N, N, N), [VOXEL_UM; 3], data).unwrap()
}

#[test]
fn fifteen_particles_are_counted() {
    let cancel = CancelToken::new();
    let volume = specimen();
    let (singles, clump) = particle_centres();

    // 1. A few brush strokes: label 1 = air, 2 = carrier, 3 = particle.
    let mut labels = LabelVolume::new(volume.dims());
    let f = |p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32];
    for corner in [[5.0, 5.0, 5.0], [66.0, 66.0, 6.0], [6.0, 66.0, 66.0], [66.0, 6.0, 40.0]] {
        labels.paint_ball(corner, 3.0, 1);
    }
    labels.paint_ball([C as f32, C as f32, C as f32], 5.0, 2);
    labels.paint_ball([C as f32 + 14.0, C as f32, C as f32], 3.0, 2);
    labels.paint_ball([C as f32, C as f32 - 15.0, C as f32 + 4.0], 3.0, 2);
    // Only 3 of the 15 particles are labelled.
    for c in &singles[..3] {
        labels.paint_ball(f(*c), 2.5, 3);
    }
    let samples = labels.labelled();
    assert!(samples.len() > 300 && samples.len() < 3000, "{} labelled voxels", samples.len());

    // 2. Train on the labelled voxels.
    let set = FeatureSet {
        version: 0,
        neighbourhood: Neighbourhood::Volume3D,
        features: vec![
            FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 },
            FeatureSpec { kind: FeatureKind::GradientMagnitude, sigma_vox: 1.0 },
            FeatureSpec { kind: FeatureKind::LaplacianOfGaussian, sigma_vox: 2.0 },
        ],
    };
    let window = IntensityWindow::default();
    let points: Vec<[u32; 3]> = samples.iter().map(|s| s.0).collect();
    let y: Vec<u8> = samples.iter().map(|s| s.1).collect();
    let x = sample_features(&volume, &set, window, &points, &cancel).unwrap();
    let training = TrainingSet { num_features: set.channels(), num_classes: 3, x, y };
    let trained = train(&training, &TrainOptions { trees: 30, ..Default::default() }, &cancel).unwrap();
    assert!(trained.oob_accuracy.unwrap() > 0.95);

    // 3. Classify every voxel.
    let features = compute_region(&volume, VoxelBox::of_dims(volume.dims()), &set, window, &cancel).unwrap();
    let (classes, _) = classify_blocks(&trained.forest, &features, &cancel).unwrap();
    let mask = BlockU8 { size: classes.size, data: classes.data.iter().map(|&l| u8::from(l == 3)).collect() };

    // 4. Split touching objects, measure, apply the rules.
    let spacing = [VOXEL_UM; 3];
    // The particles are only about 7 voxels across in the classified mask, so two touching
    // ones are joined by a neck that is about 1 um (less than half a voxel) lower than their
    // middles on the distance map. The depth limit must be below that.
    let split = SplitOptions { min_depth_um: 1.0, smooth_vox: 0.0 };
    let (ids, count) = split_touching(&mask, spacing, &split, &cancel).unwrap();
    let mut objects = measure_objects(&ids, count, &volume, [0; 3], &cancel).unwrap();
    // A particle is 8 voxels = 20 um across.
    let rules = ObjectRules { min_diameter_um: 14.0, max_diameter_um: 28.0, ..Default::default() };
    let outcome = apply_rules(&mut objects, &rules);

    for o in &objects {
        eprintln!(
            "id {:2} {:9} count {} d {:5.1} um sph {:.2} elong {:.2} at {:?}",
            o.id,
            o.class,
            o.count,
            o.equiv_diameter_um,
            o.sphericity,
            o.elongation,
            o.centroid_vox.map(|v| v.round())
        );
    }
    eprintln!(
        "{} particles, {} clumps holding {}, {} rejected",
        outcome.particles, outcome.clumps, outcome.in_clumps, outcome.rejected
    );
    assert_eq!(outcome.particles + outcome.in_clumps, 15, "the count must be 15");
    assert_eq!((outcome.particles, outcome.clumps, outcome.rejected), (15, 0, 0));

    // The same mask block by block, with blocks much smaller than the specimen: the same
    // objects and the same count.
    for (block, margin) in [(24, 12), (24, 4), (17, 9)] {
        let opts = TilingOptions { block: [block; 3], margin, ..Default::default() };
        let mut tiled =
            objects_tiled(&mut BlockMask::new(&mask), &volume, Some(&split), &opts, &cancel, None).unwrap();
        let counted = apply_rules(&mut tiled.objects, &rules);
        eprintln!("block {block} margin {margin}: {}", rvox_objects::tiling_summary(&tiled));
        assert_eq!(counted, outcome, "block {block} margin {margin}");
        assert_eq!(counted.particles + counted.in_clumps, 15);
        let plain: Vec<ObjectRecord> =
            tiled.objects.into_iter().map(|o| ObjectRecord { border: BorderNote::Inside, ..o }).collect();
        assert_eq!(plain, objects, "block {block} margin {margin}");
    }

    // Without the split the three touching particles are one object. The volume check of
    // the rules must still see that it holds three, so the count stays 15.
    let (joined, n) = rvox_objects::label_components(&mask, rvox_objects::Connectivity::TwentySix, &cancel).unwrap();
    let mut unsplit = measure_objects(&joined, n, &volume, [0; 3], &cancel).unwrap();
    let outcome = apply_rules(&mut unsplit, &rules);
    eprintln!("without the split: {} particles, {} clumps holding {}", outcome.particles, outcome.clumps, outcome.in_clumps);
    assert_eq!((outcome.particles, outcome.clumps, outcome.in_clumps), (12, 1, 3));
    // With the check turned off the clump would pass as one particle: the count would be 13.
    let loose = ObjectRules { clump_volume_factor: f64::INFINITY, ..rules };
    let outcome = apply_rules(&mut unsplit, &loose);
    assert_eq!(outcome.particles + outcome.in_clumps, 13);

    // Every true particle centre lies inside a counted object.
    for c in singles.iter().chain(&clump) {
        let id = ids.get(c[0] as u32, c[1] as u32, c[2] as u32);
        assert!(id > 0, "no object at particle {c:?}");
        let class = objects[id as usize - 1].class.as_str();
        assert!(class == "particle" || class == "clump", "particle at {c:?} is {class}");
    }
}
