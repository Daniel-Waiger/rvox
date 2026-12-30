//! `rvox diagnostics --benchmark`: how fast the selected graphics card and the processor do
//! the heavy work. All data are synthetic. Every step calls the library that the program
//! itself uses (`rvox-render`, `rvox-features-gpu`, `rvox-forest-gpu`, `rvox-features`,
//! `rvox-forest`, `rvox-train`), so the numbers are those of the program.

use rvox_core::{
    CancelToken, ClassDef, Dims, Error, FeatureKind, FeatureSet, FeatureSpec, Forest, IntensityWindow, Neighbourhood, PixelClassifier, Result, Volume,
    VoxelBox,
};
use rvox_features_gpu::GpuFeatures;
use rvox_forest::{TrainOptions, TrainingSet};
use rvox_forest_gpu::GpuForest;
use rvox_render::{BackendPref, GpuContext, VolumeRenderer};
use rvox_train::{Compute, Predictor, ScanRequest, classify_scan};
use std::io::Write;
use std::time::{Duration, Instant};

/// Sizes of the test data.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    /// Side of the cube that is sent to the graphics card.
    pub upload_side: u32,
    /// Largest side of the tile for features and forest on the graphics card.
    pub gpu_tile: u32,
    /// Side of the volume of the run over a whole scan.
    pub scan_side: u32,
    /// Side of the tile on the processor.
    pub cpu_tile: u32,
    /// Labelled voxels the test classifier learns from.
    pub samples: usize,
}

impl Sizes {
    /// The sizes of the command. `gpu_tile` is the tile of a run over a whole scan.
    pub const NORMAL: Sizes = Sizes { upload_side: 512, gpu_tile: 128, scan_side: 384, cpu_tile: 96, samples: 6000 };
    /// For a software adapter, which is many times slower.
    pub const SOFTWARE: Sizes = Sizes { upload_side: 256, gpu_tile: 64, scan_side: 96, cpu_tile: 48, samples: 3000 };
}

/// Measured repetitions of a step on the graphics card (after one run that is not counted).
const RUNS: usize = 5;
/// Longest wait for the graphics card.
const WAIT: Duration = Duration::from_secs(120);
const CLASSES: u32 = 3;
const MIB: f64 = 1_048_576.0;

/// Run the benchmark on the best adapter of `backend` and write the results to `out`.
///
/// A step that the adapter cannot do is reported in its line; the other steps still run.
/// The only errors are those of writing to `out`.
pub fn run(backend: BackendPref, sizes: Option<Sizes>, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(out, "Benchmark (synthetic data, less than a minute)")?;
    writeln!(out, "----------------------------------------------")?;
    if cfg!(debug_assertions) {
        writeln!(out, "NOTE: this is a debug build, the processor numbers are too low.")?;
    }
    let started = Instant::now();
    let gpu = GpuContext::new_headless(backend);
    let software = matches!(&gpu, Ok(g) if g.adapter_info.device_type == wgpu::DeviceType::Cpu);
    let sizes = sizes.unwrap_or(if software { Sizes::SOFTWARE } else { Sizes::NORMAL });
    match &gpu {
        Ok(g) => {
            writeln!(out, "Adapter:          {} ({:?})", g.adapter_info.name, g.adapter_info.backend)?;
            if software {
                writeln!(out, "NOTE: this is a software adapter, smaller test data are used.")?;
            }
        }
        Err(e) => writeln!(out, "Graphics card:    not possible: {e}")?,
    }
    out.flush()?;

    if let Ok(g) = &gpu {
        writeln!(out, "\nVolume upload to the graphics card")?;
        for bytes in [1, 2] {
            let line = upload(g, sizes.upload_side, bytes);
            step(out, if bytes == 1 { "8-bit" } else { "16-bit" }, line)?;
        }
    }

    let set = feature_set();
    let cancel = CancelToken::new();
    let forest = match test_forest(&set, sizes.samples, &cancel) {
        Ok(f) => f,
        Err(e) => return writeln!(out, "\nThe test classifier could not be made: {e}"),
    };
    writeln!(
        out,
        "\nTest classifier: {} trees, {} nodes, {CLASSES} classes, {} features (the features of a new session)",
        forest.tree_roots.len(),
        forest.nodes.len(),
        set.channels()
    )?;
    out.flush()?;

    if let Ok(g) = &gpu {
        match gpu_tile(g, &set, &forest, sizes.gpu_tile) {
            Ok(t) => t.write(out)?,
            Err(e) => writeln!(out, "\nClassification on the graphics card: not possible: {e}")?,
        }
        out.flush()?;
        match whole_scan(g, &set, &forest, sizes.scan_side) {
            Ok(lines) => {
                let n = sizes.scan_side;
                writeln!(out, "\nRun over a whole scan, {n} x {n} x {n} (the way of the 3D prediction and the count, median of {RUNS})")?;
                for line in lines {
                    writeln!(out, "  {line}")?;
                }
            }
            Err(e) => writeln!(out, "\nRun over a whole scan: not possible: {e}")?,
        }
        out.flush()?;
    }

    match cpu_tile(&set, &forest, sizes.cpu_tile, &cancel) {
        Ok((features, forest)) => {
            let side = sizes.cpu_tile;
            let voxels = f64::from(side).powi(3);
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
            writeln!(out, "\nClassification on the processor, tile {side} x {side} x {side}, {threads} threads")?;
            for (name, t) in [("features", features), ("forest", forest), ("both", features + forest)] {
                writeln!(out, "  {name:<15} {:>9.1} ms   {:>8.1} million voxels/s", ms(t), voxels / t.as_secs_f64() / 1e6)?;
            }
        }
        Err(e) => writeln!(out, "\nClassification on the processor: not possible: {e}")?,
    }
    writeln!(out, "\nBenchmark time: {:.0} s", started.elapsed().as_secs_f64())
}

fn step(out: &mut dyn Write, name: &str, line: Result<String>) -> std::io::Result<()> {
    match line {
        Ok(l) => writeln!(out, "  {name:<15} {l}")?,
        Err(e) => writeln!(out, "  {name:<15} not possible: {e}")?,
    }
    out.flush()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn wait(device: &wgpu::Device) -> Result<()> {
    device
        .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(WAIT) })
        .map(|_| ())
        .map_err(|e| Error::Gpu(format!("waiting for the GPU: {e}")))
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort_unstable();
    times[times.len() / 2]
}

/// Send a cube of `side` voxels per axis with `bytes` bytes per voxel to a 3-D texture and
/// wait until the card has it. The better of two runs.
fn upload(g: &GpuContext, side: u32, bytes: u32) -> Result<String> {
    let dims = Dims::new(side, side, side);
    let n = dims.voxels();
    let volume = if bytes == 1 {
        Volume::from_u8(dims, [1.0; 3], (0..n).map(|i| i as u8).collect())?
    } else {
        Volume::from_u16(dims, [1.0; 3], (0..n).map(|i| i as u16).collect())?
    };
    let mut renderer = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb)?;
    let mut best = Duration::MAX;
    for _ in 0..2 {
        let start = Instant::now();
        renderer.set_volume(&g.device, &g.queue, &volume)?;
        g.queue.submit(std::iter::empty());
        wait(&g.device)?;
        best = best.min(start.elapsed());
        renderer.clear_volume();
        wait(&g.device)?;
    }
    let mib = volume.byte_len() as f64 / MIB;
    let reduced = if bytes == 2 && !g.device.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM) {
        " (stored as 8-bit on this adapter)"
    } else {
        ""
    };
    Ok(format!("{side} x {side} x {side}, {mib:.0} MB: {:>7.0} MB/s ({:.0} ms){reduced}", mib / best.as_secs_f64(), ms(best)))
}

/// The features of a new training session of the program.
fn feature_set() -> FeatureSet {
    let f = |kind, sigma_vox| FeatureSpec { kind, sigma_vox };
    FeatureSet {
        version: rvox_core::FEATURE_VERSION,
        neighbourhood: Neighbourhood::Volume3D,
        features: vec![
            f(FeatureKind::Smoothed, 1.0),
            f(FeatureKind::Smoothed, 2.0),
            f(FeatureKind::GradientMagnitude, 1.0),
            f(FeatureKind::LaplacianOfGaussian, 2.0),
        ],
    }
}

/// Class of a voxel of the test volume: balls (class 2) with a shell (class 1) in a
/// background (class 0), repeated every 32 voxels.
fn true_class(x: u32, y: u32, z: u32) -> u8 {
    let d = |v: u32| (v % 32) as i32 - 16;
    match d(x).pow(2) + d(y).pow(2) + d(z).pow(2) {
        r if r < 7 * 7 => 2,
        r if r < 13 * 13 => 1,
        _ => 0,
    }
}

/// A noisy 8-bit test volume, the same on every run.
fn test_volume(side: u32) -> Result<Volume> {
    let dims = Dims::new(side, side, side);
    let mut data = Vec::with_capacity(dims.voxels());
    let mut state = 0x9e37_79b9_u32;
    for z in 0..side {
        for y in 0..side {
            for x in 0..side {
                // xorshift: noise of -40..=40 grey values.
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let grey = [60, 110, 170][true_class(x, y, z) as usize];
                data.push((grey + (state % 81) as i32 - 40).clamp(0, 255) as u8);
            }
        }
    }
    Volume::from_u8(dims, [1.0; 3], data)
}

fn test_forest(set: &FeatureSet, samples: usize, cancel: &CancelToken) -> Result<Forest> {
    let side = 96;
    let volume = test_volume(side)?;
    // Points spread over the volume: the multipliers have no common divisor with the side.
    let points: Vec<[u32; 3]> =
        (0..samples as u32).map(|i| [(i * 37) % side, (i * 53 + i / side) % side, (i * 71 + i / 7) % side]).collect();
    let y = points.iter().map(|p| true_class(p[0], p[1], p[2])).collect();
    let x = rvox_features::sample_features(&volume, set, IntensityWindow::default(), &points, cancel)?;
    let training = TrainingSet { num_features: set.channels(), num_classes: CLASSES as usize, x, y };
    Ok(rvox_forest::train(&training, &TrainOptions::default(), cancel)?.forest)
}

/// Times of one tile on the graphics card.
struct GpuTile {
    side: u32,
    features: Duration,
    forest: Duration,
    labels: Duration,
    label_bytes: u64,
    probs: Duration,
    prob_bytes: u64,
}

impl GpuTile {
    fn write(&self, out: &mut dyn Write) -> std::io::Result<()> {
        let side = self.side;
        let voxels = f64::from(side).powi(3);
        let rate = |t: Duration| voxels / t.as_secs_f64() / 1e6;
        writeln!(out, "\nClassification on the graphics card, tile {side} x {side} x {side} (median of {RUNS})")?;
        writeln!(out, "  {:<15} {:>9.1} ms   {:>8.1} million voxels/s", "features", ms(self.features), rate(self.features))?;
        writeln!(out, "  {:<15} {:>9.1} ms   {:>8.1} million voxels/s", "forest", ms(self.forest), rate(self.forest))?;
        for (name, t, bytes) in [("label readback", self.labels, self.label_bytes), ("prob. readback", self.probs, self.prob_bytes)] {
            let mib = bytes as f64 / MIB;
            // The label buffer is padded to whole words, so the number is rounded.
            let each = (bytes as f64 / voxels).round();
            let unit = if each == 1.0 { "byte" } else { "bytes" };
            writeln!(out, "  {name:<15} {:>9.1} ms   {:>8.0} MB/s   ({mib:.1} MB, {each} {unit} per voxel)", ms(t), mib / t.as_secs_f64())?;
        }
        let all = self.features + self.forest + self.labels;
        writeln!(out, "  {:<15} {:>9.1} ms   {:>8.1} million voxels/s   (features + forest + labels)", "tile", ms(all), rate(all))
    }
}

/// Features, forest and read back of one tile, as a run over a whole scan does them.
fn gpu_tile(g: &GpuContext, set: &FeatureSet, forest: &Forest, largest: u32) -> Result<GpuTile> {
    let features = GpuFeatures::new(&g.device, &g.queue)?;
    let forest = GpuForest::new(&g.device, &g.queue, forest)?;
    let halo = set.halo();
    let channels = set.channels() as u32;
    let most = features.max_core_voxels(channels, halo).min(forest.max_voxels());
    let side = [largest, 96, 64, 48, 32]
        .into_iter()
        .filter(|&s| s <= largest)
        .find(|&s| u64::from(s).pow(3) <= most)
        .ok_or_else(|| Error::Gpu("the buffer limits of this device are too small for one tile".into()))?;
    let volume = test_volume(side + 2 * halo[0])?;
    let raw = rvox_features::tile_input_raw(&volume, VoxelBox::new(halo, [side; 3]), set);
    let window = IntensityWindow::default();

    let mut times: [Vec<Duration>; 4] = Default::default();
    let (mut label_bytes, mut prob_bytes) = (0, 0);
    // Run 0 warms the card up and is not counted.
    for run in 0..=RUNS {
        let start = Instant::now();
        let tile = features.compute_raw_to_buffer(&raw, window, set)?;
        wait(&g.device)?;
        let t_features = start.elapsed();

        let start = Instant::now();
        let prediction = forest.predict(&tile.buffer, tile.voxels, tile.channels)?;
        wait(&g.device)?;
        let t_forest = start.elapsed();

        let start = Instant::now();
        std::hint::black_box(forest.read_labels(&prediction)?);
        let t_labels = start.elapsed();

        let start = Instant::now();
        std::hint::black_box(forest.read_probs(&prediction)?);
        let t_probs = start.elapsed();

        (label_bytes, prob_bytes) = (prediction.labels.size(), prediction.probs.size());
        if run > 0 {
            for (list, t) in times.iter_mut().zip([t_features, t_forest, t_labels, t_probs]) {
                list.push(t);
            }
        }
    }
    let [features, forest, labels, probs] = times.map(median);
    Ok(GpuTile { side, features, forest, labels, label_bytes, probs, prob_bytes })
}

fn test_classifier(set: &FeatureSet, forest: &Forest) -> PixelClassifier {
    PixelClassifier {
        name: "benchmark".into(),
        version: 1,
        classes: (1..=CLASSES).map(|c| ClassDef { name: format!("Class {c}"), color: [0; 3] }).collect(),
        features: set.clone(),
        forest: forest.clone(),
        trained_voxel_um: 1.0,
        training: Default::default(),
        neighbours: Default::default(),
        second: None,
    }
}

/// Features and prediction of a cube of `side` voxels per axis on one card, in million voxels per
/// second: the better of two runs, after one that is not counted. For the system check.
pub(crate) fn predict_speed(device: &wgpu::Device, queue: &wgpu::Queue, side: u32, cancel: &CancelToken) -> Result<f64> {
    let set = feature_set();
    let forest = test_forest(&set, 2000, cancel)?;
    let volume = test_volume(side)?;
    let p = Predictor::new(&test_classifier(&set, &forest), &Compute::gpu(device, queue), IntensityWindow::default())?;
    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(volume.dims()), file: None, show: None, focus: None };
    let mut best = Duration::MAX;
    for run in 0..3 {
        cancel.check()?;
        let start = Instant::now();
        let done = classify_scan(&p, request, cancel, None)?;
        if !done.used_gpu {
            return Err(Error::Gpu("the processor had to take over".into()));
        }
        if run > 0 {
            best = best.min(start.elapsed());
        }
    }
    Ok(volume.dims().voxels() as f64 / best.as_secs_f64() / 1e6)
}

/// A run over a whole scan with several tiles in flight, on one card and, when there are more
/// of the same model, on all. The labels come back to the processor and are not stored.
fn whole_scan(g: &GpuContext, set: &FeatureSet, forest: &Forest, side: u32) -> Result<Vec<String>> {
    let volume = test_volume(side)?;
    let classifier = test_classifier(set, forest);
    let one = Compute::gpu(&g.device, &g.queue);
    let mut ways = vec![one.clone()];
    let others = rvox_render::same_model_cards(&g.adapter_info);
    if !others.is_empty() {
        ways.push(one.with_helpers(others));
    }
    let voxels = volume.dims().voxels() as f64;
    let mut lines = Vec::new();
    for compute in ways {
        let p = Predictor::new(&classifier, &compute, IntensityWindow::default())?;
        let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(volume.dims()), file: None, show: None, focus: None };
        let mut times = Vec::new();
        let mut cards = 0;
        for run in 0..=RUNS {
            let start = Instant::now();
            let done = classify_scan(&p, request, &CancelToken::new(), None)?;
            if !done.used_gpu {
                return Err(Error::Gpu("the processor had to take over".into()));
            }
            if run > 0 {
                times.push(start.elapsed());
                cards = cards.max(done.cards);
            }
        }
        let t = median(times);
        let name = if cards > 1 { format!("{cards} cards") } else { "1 card".to_string() };
        lines.push(format!("{name:<15} {:>9.1} ms   {:>8.1} million voxels/s", ms(t), voxels / t.as_secs_f64() / 1e6));
    }
    Ok(lines)
}

/// Features and forest of one tile on the processor: `(features, forest)`.
fn cpu_tile(set: &FeatureSet, forest: &Forest, side: u32, cancel: &CancelToken) -> Result<(Duration, Duration)> {
    let halo = set.halo();
    let volume = test_volume(side + 2 * halo[0])?;
    let core = VoxelBox::new(halo, [side; 3]);
    let start = Instant::now();
    let input = rvox_features::tile_input(&volume, core, set, IntensityWindow::default());
    let features = rvox_features::compute_features(&input, set, cancel)?;
    let t_features = start.elapsed();
    let start = Instant::now();
    std::hint::black_box(rvox_forest::classify_blocks(forest, &features, cancel)?);
    Ok((t_features, start.elapsed()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_benchmark_runs_every_step() {
        let sizes = Sizes { upload_side: 32, gpu_tile: 32, scan_side: 40, cpu_tile: 24, samples: 300 };
        let mut out = Vec::new();
        run(BackendPref::Auto, Some(sizes), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        // Without a graphics card the processor part still runs.
        assert!(text.contains("Classification on the processor, tile 24 x 24 x 24"), "{text}");
        if !text.contains("Graphics card:    not possible") {
            assert!(text.contains("32 x 32 x 32") && text.contains("label readback") && text.contains("1 card "), "{text}");
            assert!(!text.contains("not possible"), "{text}");
        }
    }
}
