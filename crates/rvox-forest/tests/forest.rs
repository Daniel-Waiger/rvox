//! Behaviour of training and prediction through the public API.

use rvox_core::{BlockF32, CancelToken, Error, LEAF};
use rvox_forest::*;

/// A fixed pseudo-random fraction in [0, 1) for the test data.
fn frac(i: usize) -> f32 {
    let z = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 31)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((z ^ (z >> 29)) >> 40) as f32 / (1u64 << 24) as f32
}

/// `n` samples of `nf` random features; the class is given by `class(row)`.
fn random_set(n: usize, nf: usize, nc: usize, salt: usize, class: impl Fn(usize, &[f32]) -> u8) -> TrainingSet {
    let x: Vec<f32> = (0..n * nf).map(|i| frac(salt * 1_000_003 + i)).collect();
    let y = x.chunks_exact(nf).enumerate().map(|(i, row)| class(i, row)).collect();
    TrainingSet { num_features: nf, num_classes: nc, x, y }
}

fn options(trees: u32) -> TrainOptions {
    TrainOptions { trees, ..Default::default() }
}

fn run(set: &TrainingSet, opts: &TrainOptions) -> TrainedForest {
    train(set, opts, &CancelToken::new()).unwrap()
}

fn accuracy(t: &TrainedForest, set: &TrainingSet) -> f64 {
    let correct = set
        .x
        .chunks_exact(set.num_features)
        .zip(&set.y)
        .filter(|&(row, &y)| {
            let p = predict_row(&t.forest, row).unwrap();
            let best = (0..p.len()).fold(0, |b, i| if p[i] > p[b] { i } else { b });
            best == usize::from(y)
        })
        .count();
    correct as f64 / set.y.len() as f64
}

#[test]
fn default_options() {
    let o = TrainOptions::default();
    assert_eq!((o.trees, o.max_depth, o.min_leaf, o.features_per_split, o.seed, o.balance_classes), (100, 24, 1, None, 1, true));
}

#[test]
fn one_feature_threshold_is_the_midpoint_at_the_border() {
    let set = TrainingSet { num_features: 1, num_classes: 2, x: vec![0.0, 1.0, 2.0, 3.0, 5.0, 6.0, 7.0, 8.0], y: vec![0, 0, 0, 0, 1, 1, 1, 1] };
    // A tree cuts in the middle of 3 and 5 only when it drew both border samples; a tree that
    // missed one cuts a little lower or higher. The middle cut of all trees is at 4.
    let t = run(&set, &options(51));
    validate(&t.forest).unwrap();
    assert_eq!(accuracy(&t, &set), 1.0);
    let mut cuts: Vec<f32> = t.forest.nodes.iter().filter(|n| n.feature != LEAF).map(|n| n.threshold).collect();
    cuts.sort_by(f32::total_cmp);
    assert_eq!(cuts[cuts.len() / 2], 4.0);
    assert!(cuts.iter().all(|&c| (0.0..8.0).contains(&c)));

    // With many copies of each value every tree sees both border values: all cuts are at 4.
    let many = TrainingSet {
        num_features: 1,
        num_classes: 2,
        x: set.x.iter().flat_map(|&v| [v; 50]).collect(),
        y: set.y.iter().flat_map(|&v| [v; 50]).collect(),
    };
    let t = run(&many, &options(20));
    assert_eq!(t.forest.nodes.len(), 20 * 3);
    assert!(t.forest.nodes.iter().filter(|n| n.feature != LEAF).all(|n| n.threshold == 4.0));
    assert_eq!(accuracy(&t, &many), 1.0);
    assert_eq!(t.feature_importance, vec![1.0]);
}

#[test]
fn xor_in_two_features_is_learned() {
    let xor = |_: usize, r: &[f32]| u8::from((r[0] > 0.5) != (r[1] > 0.5));
    let t = run(&random_set(800, 2, 2, 1, xor), &options(40));
    let fresh = random_set(500, 2, 2, 2, xor);
    assert!(accuracy(&t, &fresh) > 0.93);
    assert!(t.oob_accuracy.unwrap() > 0.93);
}

#[test]
fn seed_and_thread_count() {
    let set = random_set(600, 5, 3, 3, |_, r| (r[0] * 3.0) as u8);
    let a = run(&set, &options(16));
    assert_eq!(a, run(&set, &options(16)));
    let other = run(&set, &TrainOptions { seed: 2, ..options(16) });
    assert_ne!(a.forest, other.forest);
    for threads in [1, 4] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        assert_eq!(pool.install(|| run(&set, &options(16))), a, "{threads} threads");
    }
}

#[test]
fn leaf_rows_sum_to_one_and_limits_hold() {
    let noise = |i: usize, _: &[f32]| (frac(i + 99) * 3.0) as u8;
    let set = random_set(500, 3, 3, 4, noise);
    let depth_of = |t: &TrainedForest| {
        fn deep(f: &rvox_core::Forest, i: u32) -> u32 {
            let n = f.nodes[i as usize];
            if n.feature == LEAF { 0 } else { 1 + deep(f, n.left).max(deep(f, n.right)) }
        }
        t.forest.tree_roots.iter().map(|&r| deep(&t.forest, r)).max().unwrap()
    };
    let full = run(&set, &options(8));
    validate(&full.forest).unwrap();
    assert!(full.forest.leaf_probs.as_chunks::<3>().0.iter().all(|r| (r.iter().sum::<f32>() - 1.0).abs() < 1e-6));
    assert_eq!(full.forest.tree_roots.len(), 8);

    let shallow = run(&set, &TrainOptions { max_depth: 3, ..options(8) });
    assert_eq!(depth_of(&shallow), 3);
    let stumps = run(&set, &TrainOptions { max_depth: 0, ..options(8) });
    assert_eq!(stumps.forest.nodes.len(), 8);
    assert_eq!(stumps.feature_importance, vec![0.0; 3]);
    let coarse = run(&set, &TrainOptions { min_leaf: 50, features_per_split: Some(3), ..options(8) });
    assert!(coarse.forest.nodes.len() < full.forest.nodes.len() / 3);
    validate(&coarse.forest).unwrap();
}

#[test]
fn equal_rows_with_different_classes_make_one_leaf() {
    let set = TrainingSet { num_features: 2, num_classes: 2, x: vec![0.5; 20], y: [0, 1].repeat(5) };
    let t = run(&set, &options(5));
    assert_eq!(t.forest.nodes.len(), 5);
    assert_eq!(predict_row(&t.forest, &[0.5, 0.5]).unwrap(), vec![0.5, 0.5]);
}

#[test]
fn out_of_bag_accuracy_and_confusion() {
    let separable = random_set(600, 3, 2, 5, |_, r| u8::from(r[1] > 0.5));
    let t = run(&separable, &options(40));
    assert!(t.oob_accuracy.unwrap() > 0.97);
    assert_eq!(t.oob_confusion.len(), 4);
    assert_eq!(t.oob_confusion.iter().sum::<u64>(), 600);

    let random = random_set(600, 3, 2, 6, |i, _| u8::from(frac(i + 12345) > 0.5));
    let acc = run(&random, &options(40)).oob_accuracy.unwrap();
    assert!((0.4..0.6).contains(&acc), "{acc}");

    // One tree sees about 63 % of the samples; the confusion table counts only the rest.
    let one = run(&separable, &options(1));
    let asked: u64 = one.oob_confusion.iter().sum();
    assert!((150..300).contains(&asked), "{asked}");
}

#[test]
fn a_small_class_is_balanced_and_still_tested_out_of_bag() {
    // about 3 % of the samples are class 1
    let set = random_set(1000, 2, 2, 7, |_, r| u8::from(r[0] > 0.97));
    let small = set.y.iter().filter(|&&y| y == 1).count() as u64;
    let t = run(&set, &options(60));
    assert_eq!(t.oob_confusion[2] + t.oob_confusion[3], small);
    assert!(t.oob_confusion[3] * 10 >= small * 8, "{:?}", t.oob_confusion);
    let plain = run(&set, &TrainOptions { balance_classes: false, ..options(20) });
    assert!(plain.oob_accuracy.unwrap() > 0.97);
}

#[test]
fn class_without_samples_is_never_predicted() {
    let set = random_set(200, 2, 3, 8, |_, r| if r[0] > 0.5 { 2 } else { 0 });
    let t = run(&set, &options(10));
    assert_eq!(predict_row(&t.forest, &[0.9, 0.5]).unwrap()[1], 0.0);
    validate(&t.forest).unwrap();
}

#[test]
fn importance_is_on_the_informative_feature() {
    let t = run(&random_set(800, 4, 2, 9, |_, r| u8::from(r[2] > 0.5)), &TrainOptions { features_per_split: Some(2), ..options(40) });
    let imp = &t.feature_importance;
    assert!((imp.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    assert!(imp[2] > 0.85, "{imp:?}");
}

#[test]
fn constant_features_do_not_use_up_the_tries() {
    // 8 of 9 features are constant; 3 tries per node still find the useful one.
    let mut set = random_set(300, 9, 2, 10, |_, r| u8::from(r[4] > 0.5));
    for row in set.x.as_chunks_mut::<9>().0 {
        row.iter_mut().enumerate().filter(|(f, _)| *f != 4).for_each(|(_, v)| *v = 0.0);
    }
    let t = run(&set, &options(10));
    assert_eq!(accuracy(&t, &set), 1.0);
    assert!(t.forest.nodes.iter().all(|n| n.feature == LEAF || n.feature == 4));
}

#[test]
fn blocks_equal_rows() {
    let set = random_set(700, 3, 3, 11, |_, r| ((r[0] + r[1] * 0.3) * 2.3).min(2.0) as u8);
    let t = run(&set, &options(15));
    // more voxels than one task handles
    let size = [21, 17, 13];
    let n = 21 * 17 * 13;
    let blocks: Vec<BlockF32> = (0..3).map(|f| BlockF32::from_vec(size, (0..n).map(|i| frac(f * 100_000 + i)).collect()).unwrap()).collect();
    let token = CancelToken::new();
    let probs = predict_blocks(&t.forest, &blocks, &token).unwrap();
    let (labels, unsure) = classify_blocks(&t.forest, &blocks, &token).unwrap();
    assert_eq!(probs.len(), 3);
    assert!(probs.iter().all(|b| b.size == size) && labels.size == size && unsure.size == size);
    for v in 0..n {
        let row: Vec<f32> = blocks.iter().map(|b| b.data[v]).collect();
        let p = predict_row(&t.forest, &row).unwrap();
        for k in 0..3 {
            assert_eq!(probs[k].data[v], p[k]);
        }
        let best = (0..3).fold(0, |b, i| if p[i] > p[b] { i } else { b });
        assert_eq!(labels.data[v] as usize, best + 1);
        let mut sorted = p.clone();
        sorted.sort_by(|a, b| b.total_cmp(a));
        assert!((unsure.data[v] - (1.0 - (sorted[0] - sorted[1]))).abs() < 1e-6);
        assert!((0.0..=1.0).contains(&unsure.data[v]));
    }
}

#[test]
fn trained_classifier_file_round_trip() {
    use rvox_core::{ClassDef, FeatureKind, FeatureSet, FeatureSpec, Neighbourhood, PixelClassifier, TrainingInfo};
    let set = random_set(400, 2, 2, 12, |_, r| u8::from(r[0] + r[1] > 1.0));
    let t = run(&set, &options(10));
    let c = PixelClassifier {
        name: "trained".into(),
        version: 1,
        classes: ["a", "b"].map(|n| ClassDef { name: n.into(), color: [0; 3] }).to_vec(),
        features: FeatureSet {
            version: 0,
            neighbourhood: Neighbourhood::Slice2D,
            features: [1.0, 2.0].map(|s| FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: s }).to_vec(),
        },
        forest: t.forest,
        trained_voxel_um: 2.5,
        training: TrainingInfo { oob_accuracy: t.oob_accuracy, ..Default::default() },
        neighbours: Default::default(),
        second: None,
    };
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("c.json");
    save_classifier(&path, &c).unwrap();
    assert_eq!(load_classifier(&path).unwrap(), c);
}

#[test]
fn input_errors() {
    let good = TrainingSet { num_features: 2, num_classes: 2, x: vec![0.0, 0.0, 1.0, 1.0], y: vec![0, 1] };
    let token = CancelToken::new();
    let message = |set: &TrainingSet, opts: &TrainOptions| train(set, opts, &token).unwrap_err().to_string();
    let o = options(3);
    train(&good, &o, &token).unwrap();

    let with = |change: fn(&mut TrainingSet)| {
        let mut s = good.clone();
        change(&mut s);
        s
    };
    assert!(message(&with(|s| (s.x, s.y) = (Vec::new(), Vec::new())), &o).contains("empty"));
    assert!(message(&with(|s| s.x.truncate(3)), &o).contains("do not fit"));
    assert!(message(&with(|s| s.num_features = 0), &o).contains("features"));
    assert!(message(&with(|s| s.num_classes = 1), &o).contains("classes"));
    assert!(message(&with(|s| s.num_classes = 256), &o).contains("classes"));
    assert!(message(&with(|s| s.y[1] = 2), &o).contains("sample 1"));
    assert!(message(&with(|s| s.y[1] = 0), &o).contains("two classes"));
    assert!(message(&with(|s| s.x[3] = f32::NAN), &o).contains("sample 1: feature 1"));
    assert!(message(&with(|s| s.x[0] = f32::INFINITY), &o).contains("sample 0: feature 0"));
    assert!(message(&good, &options(0)).contains("trees"));
    assert!(message(&good, &TrainOptions { features_per_split: Some(0), ..o.clone() }).contains("features per split"));

    token.cancel();
    assert!(matches!(train(&good, &o, &token), Err(Error::Cancelled)));
}

#[test]
fn cancel_while_training() {
    let set = random_set(4000, 8, 2, 13, |i, _| u8::from(frac(i + 5) > 0.5));
    let token = CancelToken::new();
    let other = token.clone();
    let stop = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(30));
        other.cancel();
    });
    // far more work than 30 ms
    let result = train(&set, &options(2000), &token);
    stop.join().unwrap();
    assert!(matches!(result, Err(Error::Cancelled)));
}

/// Timing of the size named in the task. Run with
/// `cargo test -p rvox-forest --release -- --ignored --nocapture`.
#[test]
#[ignore = "timing, release build only"]
fn timing_20000_samples_12_features_100_trees() {
    let easy = random_set(20_000, 12, 3, 14, |_, r| ((r[0] + r[1] + r[2]) as u8).min(2));
    let noise = random_set(20_000, 12, 3, 15, |i, _| (frac(i + 7) * 3.0) as u8);
    for (name, set) in [("learnable", easy), ("pure noise (worst case)", noise)] {
        let start = std::time::Instant::now();
        let t = run(&set, &options(100));
        println!(
            "{name}: train {:.2} s, {} nodes, oob {:?}",
            start.elapsed().as_secs_f64(),
            t.forest.nodes.len(),
            t.oob_accuracy
        );
        let blocks: Vec<BlockF32> = (0..12).map(|f| BlockF32::from_vec([64, 64, 64], (0..64 * 64 * 64).map(|i| frac(f * 1_000_000 + i)).collect()).unwrap()).collect();
        let start = std::time::Instant::now();
        classify_blocks(&t.forest, &blocks, &CancelToken::new()).unwrap();
        println!("{name}: classify 64^3 voxels {:.2} s", start.elapsed().as_secs_f64());
    }
}
