//! Does the second pass help? A scan where only the neighbourhood tells two classes apart, and
//! the honest scores of the program on it. Run with `--nocapture` to see the table.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{ClassDef, Dims, FeatureKind, FeatureSet, IntensityWindow, NeighbourUse, Neighbours, Volume, VoxelBox};
use rvox_render::{BackendPref, GpuContext};
use rvox_train::{Compute, Confusion, Session, SessionEvent, feature_set_um};
use std::time::Duration;

fn compute() -> Compute {
    match GpuContext::new_headless(BackendPref::Auto) {
        Ok(g) => Compute::gpu(&g.device, &g.queue),
        Err(_) => Compute::cpu(),
    }
}

fn wait(s: &mut Session) -> SessionEvent {
    loop {
        if let Some(e) = s.poll().into_iter().next() {
            return e;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn session(volume: &Volume, names: &[&str], features: FeatureSet, painted: &[([u32; 3], u8)]) -> Session {
    let classes = names.iter().map(|n| ClassDef { name: (*n).into(), color: [0; 3] }).collect();
    let mut s = Session::new("scan", volume.clone(), classes, features, IntensityWindow::default());
    for class in 0..names.len() as u8 {
        let at: Vec<[u32; 3]> = painted.iter().filter(|p| p.1 == class).map(|p| p.0).collect();
        s.labels_mut().paint_voxels(&at, class + 1);
    }
    s
}

fn set(mode: NeighbourUse) -> Neighbours {
    Neighbours { mode, radius: 1 }
}

/// Share of the voxels of the classes `of` that got their class, over the box `region`.
fn score(s: &mut Session, compute: &Compute, region: VoxelBox, truth: &[u8], classes: usize) -> Confusion {
    s.predict(region, compute);
    let SessionEvent::Predicted { prediction, first_only: false, .. } = wait(s) else { panic!("no prediction") };
    let dims = s.volume().dims();
    let mut c = Confusion::new(classes);
    let [sx, sy, _] = region.size;
    for (i, &label) in prediction.labels.data.iter().enumerate() {
        let i = i as u32;
        let p = [region.origin[0] + i % sx, region.origin[1] + i / sx % sy, region.origin[2] + i / (sx * sy)];
        c.add(usize::from(truth[dims.index(p[0], p[1], p[2])]), usize::from(label) - 1);
    }
    c
}

/// Off, Smooth, Second pass and Both on one scan: the scores on held-out voxels.
fn table(name: &str, volume: &Volume, names: &[&str], features: FeatureSet, painted: &[([u32; 3], u8)], region: VoxelBox, truth: &[u8]) -> [Confusion; 4] {
    let compute = compute();
    let mut s = session(volume, names, features, painted);
    s.train(Vec::new(), Default::default());
    let SessionEvent::Trained(first) = wait(&mut s) else { panic!("not trained") };
    s.set_neighbours(set(NeighbourUse::SecondPass));
    s.train_second(Vec::new(), Default::default(), &compute);
    let second = match wait(&mut s) {
        SessionEvent::SecondTrained(r) => r,
        e => panic!("{e:?}"),
    };
    println!("{name}: {} painted voxels, first pass {:.2} s, second pass {:.2} s, held-out strokes {:?}", painted.len(), first.seconds, second.seconds, second.held_out_accuracy);
    [NeighbourUse::Off, NeighbourUse::Smooth, NeighbourUse::SecondPass, NeighbourUse::Both].map(|mode| {
        s.set_neighbours(set(mode));
        let c = score(&mut s, &compute, region, truth, names.len());
        let recall: Vec<String> = (0..names.len()).map(|k| format!("{} {:.1} %", names[k], 100.0 * c.recall(k).unwrap_or(0.0))).collect();
        println!("  {mode:?}: {:.1} % of all voxels; {}", 100.0 * c.accuracy().unwrap(), recall.join(", "));
        c
    })
}

/// The start features of the program.
fn start_features() -> FeatureSet {
    use FeatureKind::*;
    feature_set_um(&[(Smoothed, 1.0), (Smoothed, 2.0), (GradientMagnitude, 1.0), (LaplacianOfGaussian, 2.0)], 1.0, Default::default())
}

/// Right answers among the voxels of the two shells.
fn shells_right(c: &Confusion) -> f32 {
    (c.get(0, 0) + c.get(1, 1)) as f32 / (c.tested(0) + c.tested(1)) as f32
}

#[test]
fn the_second_pass_tells_apart_what_only_the_neighbourhood_can() {
    let d = Dims::new(240, 240, 80);
    let (volume, truth) = synthetic::shells(d, 20);
    let painted = synthetic::strokes(d, &|x, y, z| truth[d.index(x, y, z)]);
    // The back part of the scan: nothing there is painted.
    let held_out = VoxelBox::new([0, 120, 0], [240, 120, 80]);
    let [off, smooth, second, both] = table("shells", &volume, &synthetic::SHELL_CLASSES, start_features(), &painted, held_out, &truth);
    let right = [&off, &smooth, &second, &both].map(shells_right);
    println!("  shells right: {right:?}");
    let mut large = start_features();
    large.features.extend([4.0, 8.0].map(|sigma_vox| rvox_core::FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox }));
    let t = table("shells, image features up to 8 voxels", &volume, &synthetic::SHELL_CLASSES, large, &painted, held_out, &truth);
    println!("  shells right: {:?}", t.each_ref().map(shells_right));
}
