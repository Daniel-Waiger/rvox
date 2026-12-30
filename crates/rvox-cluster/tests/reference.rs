//! The results of the ORIGINAL e-means code on fixed data, against ours.
//!
//! The numbers were made once with `NumpyEmeans` of faiss, folder `contrib/e_means`, commit
//! ef0b689 (17 December 2026), on the library of faiss-cpu 1.16.1. Only its random numbers were
//! replaced: `numpy.random.RandomState` gave the orders of the rows and the first axes from
//! `rvox_cluster::Rng`, so that both programs see the same rows in the same order. The data comes
//! from the same generator (`data` below).

use rvox_cluster::{EMeans, Rng, emeans, loss};

struct Case {
    name: &'static str,
    rows: usize,
    d: usize,
    blobs: usize,
    k: usize,
    passes: f64,
    seed: u64,
    /// All start centres lie in the first blob: a start that needs the revival.
    start_in_first_blob: bool,
    batch: usize,
    alpha0: f64,
    steps: usize,
    revived: usize,
    relabelled: [usize; 2],
    objective: &'static [f64],
    /// Mean squared distance of all rows to the nearest final centre.
    loss: f64,
    /// Rows of each centre in the last pass.
    counts: &'static [usize],
    centres: &'static [f32],
}

/// Blobs with centres from 0 to 4 on each axis. Blob b has the width 0.05 + 0.1 b and a share of
/// the rows that is proportional to 1 / (b + 1). Also the blob of each row.
fn data(rows: usize, d: usize, blobs: usize, seed: u64) -> (Vec<f32>, Vec<usize>) {
    let mut r = Rng::new(seed);
    let centres: Vec<f64> = (0..blobs * d).map(|_| r.unit() * 4.0).collect();
    let total: f64 = (0..blobs).map(|b| 1.0 / (b + 1) as f64).sum();
    let (mut x, mut of) = (Vec::new(), Vec::new());
    for _ in 0..rows {
        let mut u = r.unit() * total;
        let mut b = 0;
        while b + 1 < blobs && u >= 1.0 / (b + 1) as f64 {
            u -= 1.0 / (b + 1) as f64;
            b += 1;
        }
        of.push(b);
        x.extend((0..d).map(|a| (centres[b * d + a] + (0.05 + 0.1 * b as f64) * r.bell()) as f32));
    }
    (x, of)
}

#[test]
fn equals_the_original_code() {
    for c in CASES {
        let (x, of) = data(c.rows, c.d, c.blobs, c.seed);
        let start: Vec<f32> = (0..c.rows).filter(|&i| of[i] == 0).take(c.k).flat_map(|i| x[i * c.d..(i + 1) * c.d].to_vec()).collect();
        let o = EMeans { k: c.k, passes: c.passes, seed: c.seed, ..Default::default() };
        let got = emeans(&x, c.d, &o, c.start_in_first_blob.then_some(&start[..]), &Default::default()).unwrap();
        let name = c.name;
        assert_eq!((got.recipe.batch, got.recipe.steps), (c.batch, c.steps), "{name}");
        assert!((got.recipe.alpha0 - c.alpha0).abs() < 1e-9, "{name}");
        assert_eq!((got.revived, got.relabelled), (c.revived, c.relabelled), "{name}: the same centres move at the same time");
        let worst = got.centres.iter().zip(c.centres).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        let ours = loss(&x, c.d, &got.centres);
        println!("{name}: loss {ours:.6}, original {:.6}; largest difference of a centre {worst:.1e}", c.loss);
        assert!(worst < 1e-4, "{name}: {worst}");
        assert!((ours / c.loss - 1.0).abs() < 1e-4, "{name}: {ours} for {}", c.loss);
        for (a, b) in got.objective.iter().zip(c.objective) {
            assert!((a / b - 1.0).abs() < 1e-3, "{name}: {:?}", got.objective);
        }
        let mut counts = vec![0usize; c.k];
        got.labels.iter().for_each(|&l| counts[l as usize] += 1);
        for (a, b) in counts.iter().zip(c.counts) {
            assert!(a.abs_diff(*b) <= c.rows / 1000, "{name}: {counts:?}");
        }
    }
}

const CASES: &[Case] = &[
    Case {
        name: "plain",
        rows: 20000,
        d: 4,
        blobs: 5,
        k: 5,
        passes: 5.0,
        seed: 11,
        start_in_first_blob: false,
        batch: 256,
        alpha0: 1.0,
        steps: 395,
        revived: 4,
        relabelled: [0, 0],
        objective: &[8022.0118995534285, 3776.709766123995, 3725.0025007642907, 3701.288124706054, 3688.4248685633356],
        loss: 0.18398197728719898,
        counts: &[1754, 2059, 4503, 8753, 2931],
        centres: &[2.437594, 3.65848, 2.876656, 3.15441, 3.633577, 3.87489, 3.816858, 0.9765865, 0.6606784, 2.20639, 0.4015367, 3.118493, 1.264719, 1.050055, 2.551957, 2.018359, 1.35817, 3.829639, 0.6559485, 1.018665],
    },
    Case {
        name: "one_pass",
        rows: 20000,
        d: 4,
        blobs: 6,
        k: 8,
        passes: 1.0,
        seed: 12,
        start_in_first_blob: true,
        batch: 64,
        alpha0: 0.2696863303743256,
        steps: 313,
        revived: 8,
        relabelled: [412, 246],
        objective: &[5385.561742086764],
        loss: 0.22664944396756664,
        counts: &[4187, 526, 2646, 2079, 988, 648, 8222, 704],
        centres: &[3.40942, 1.179118, 0.561488, 3.000316, 2.493304, 4.100883, 1.447795, 2.368127, 1.270741, 0.5568643, 3.736878, 2.712135, 2.499937, 0.2673314, 2.399705, 0.7271953, 3.660692, 2.715517, 2.062899, 2.999863, 2.472212, 3.909546, 1.063971, 2.017249, 2.319515, 3.756708, 0.9411613, 3.611011, 3.575309, 2.237502, 2.393647, 2.788019],
    },
    Case {
        name: "poor_start",
        rows: 20000,
        d: 3,
        blobs: 5,
        k: 6,
        passes: 5.0,
        seed: 13,
        start_in_first_blob: true,
        batch: 256,
        alpha0: 0.9660805596181027,
        steps: 395,
        revived: 4,
        relabelled: [0, 0],
        objective: &[3803.856471994188, 2468.1881349190285, 2460.8136305658463, 2433.3562129309294, 2419.994152505588],
        loss: 0.12043578363112663,
        counts: &[4415, 1794, 9108, 889, 2998, 796],
        centres: &[1.165393, 3.26624, 1.399396, 2.788665, 2.213824, 2.499269, 3.070878, 1.325448, 2.53031, 1.816094, 4.00947, 3.555188, 2.902072, 1.569324, 0.8533872, 1.620946, 3.764982, 2.897432],
    },
    Case {
        name: "fraction",
        rows: 6000,
        d: 2,
        blobs: 4,
        k: 4,
        passes: 2.5,
        seed: 14,
        start_in_first_blob: false,
        batch: 32,
        alpha0: 0.30163852167071337,
        steps: 470,
        revived: 2,
        relabelled: [0, 0],
        objective: &[429.87043456200155, 171.95684046995575, 328.75508344575974],
        loss: 0.05434623981758779,
        counts: &[2845, 536, 1652, 967],
        centres: &[1.665785, 0.2860034, 0.01413833, 3.356484, 0.05504049, 2.657369, 3.593544, 1.323939],
    },
    Case {
        name: "wide",
        rows: 5000,
        d: 20,
        blobs: 6,
        k: 6,
        passes: 5.0,
        seed: 15,
        start_in_first_blob: true,
        batch: 512,
        alpha0: 1.0,
        steps: 50,
        revived: 5,
        relabelled: [0, 0],
        objective: &[36462.91737361811, 14169.248932207935, 6341.903198613785, 6297.887046429329, 6278.798358577304],
        loss: 1.2515996894061012,
        counts: &[1012, 2072, 669, 325, 412, 510],
        centres: &[1.690179, 2.568281, 0.6569045, 2.013262, 2.245593, 1.666573, 1.429036, 1.643464, 0.09021562, 0.5089837, 0.7632461, 0.1210645, 2.837089, 3.08818, 2.709807, 3.334409, 2.777457, 0.3941087, 0.5732811, 2.050383, 2.114441, 3.121813, 2.242917, 0.8654549, 0.7184339, 3.644814, 3.149946, 3.066525, 1.387944, 2.024244, 0.6972116, 2.382173, 0.6785373, 0.4751952, 1.422748, 2.298899, 1.570999, 3.08618, 2.783977, 0.9000685, 1.090948, 0.5033787, 2.432209, 2.796167, 1.264331, 2.662711, 0.8643481, 3.330563, 1.706369, 3.155832, 0.8705475, 2.011561, 2.948821, 3.695085, 3.591784, 0.8441673, 0.1944176, 1.673538, 0.1021392, 2.561327, 2.862801, 2.255932, 2.647573, 0.1291018, 1.339171, 2.791702, 3.216164, 0.2432461, 3.907656, 2.265286, 2.250742, 1.695184, 2.006948, 1.619472, 1.206401, 1.569648, 1.115838, 0.5308655, 3.333724, 2.383727, 0.1109587, 3.493778, 2.975741, 0.645033, 0.2484849, 2.416049, 3.768219, 0.4778993, 3.836787, 1.639996, 0.8252723, 3.762071, 3.006636, 1.28708, 3.190121, 3.452337, 0.2808795, 0.9253974, 1.836669, 0.1213473, 2.684291, 1.349219, 1.191514, 1.945224, 2.934707, 1.465558, 3.887093, 3.844911, 3.510182, 2.125786, 1.212235, 1.578151, 1.784732, 3.405911, 3.637419, 3.38913, 0.8285691, 2.417882, 2.058169, 0.9227412],
    },
];
