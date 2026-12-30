//! What the neighbours change, and the rule for the warning, on three kinds of scans. Run with
//! `--nocapture` to see the numbers that the limits of the rule come from.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{ClassDef, Dims, FeatureKind, FeatureSet, IntensityWindow, NeighbourUse, Neighbours, Volume, VoxelBox, phantom};
use rvox_render::{BackendPref, GpuContext};
use rvox_train::{Changes, CheckReport, Compute, Session, SessionEvent, feature_set_um};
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

/// The features of a new session.
fn features(v: &Volume) -> FeatureSet {
    use FeatureKind::*;
    let um = v.spacing_um()[0];
    feature_set_um(&[(Smoothed, 1.0 * um), (Smoothed, 2.0 * um), (GradientMagnitude, 1.0 * um), (LaplacianOfGaussian, 2.0 * um)], um, rvox_core::Neighbourhood::Volume3D)
}

struct Case {
    slice: Changes,
    check: CheckReport,
}

/// Train, look at a slice, check the strokes: what a user does.
fn run(name: &str, volume: &Volume, names: &[&str], painted: &[([u32; 3], u8)], mode: NeighbourUse, z: u32, compute: &Compute) -> Case {
    let classes = names.iter().map(|n| ClassDef { name: (*n).into(), color: [0; 3] }).collect();
    let mut s = Session::new("scan", volume.clone(), classes, features(volume), IntensityWindow::default());
    for class in 0..names.len() as u8 {
        let at: Vec<[u32; 3]> = painted.iter().filter(|p| p.1 == class).map(|p| p.0).collect();
        s.labels_mut().paint_voxels(&at, class + 1);
    }
    let mut out = None;
    for mode in [NeighbourUse::Off, mode] {
        s.set_neighbours(Neighbours { mode, radius: 1 });
        s.train(Vec::new(), Default::default());
        let SessionEvent::Trained(_) = wait(&mut s) else { panic!("{name}: not trained") };
        if s.second_missing() {
            s.train_second(Vec::new(), Default::default(), compute);
            let SessionEvent::SecondTrained(_) = wait(&mut s) else { panic!("{name}: the second pass is not trained") };
        }
        s.check_strokes(Vec::new(), Vec::new(), Default::default(), compute);
        let check = match wait(&mut s) {
            SessionEvent::Checked(c) => *c,
            e => panic!("{name}: {e:?}"),
        };
        let d = volume.dims();
        s.predict(VoxelBox::new([0, 0, z], [d.x, d.y, 1]), compute);
        let SessionEvent::Predicted { prediction, .. } = wait(&mut s) else { panic!("{name}: no prediction") };
        println!("{name}, {mode:?}: {:.1} % right, apart {:?} (reach {})", check.score.confusion.accuracy().unwrap() * 100.0, check.apart, check.reach);
        let print = |what: &str, c: &Changes| {
            println!("  {what}: {:.2} % of {} changed", c.share() * 100.0, c.voxels());
            for m in c.moves().iter().take(4) {
                let after: u64 = (0..c.classes()).map(|f| c.get(f, m.to)).sum();
                println!("    {} -> {}: {:.2} % ({:.0} % of the class after)", names[m.from], names[m.to], m.share * 100.0, m.voxels as f64 / after as f64 * 100.0);
            }
        };
        if let Some(slice) = prediction.changes(names.len()) {
            print("slice", &slice);
            print("sample", check.changes.as_ref().unwrap());
            print("checked voxels", check.score.changes.as_ref().unwrap());
            out = Some(Case { slice, check });
        } else {
            assert!(check.changes.is_none() && check.score.changes.is_none());
        }
    }
    out.unwrap()
}

/// The phantom with the noise and the strokes of the tour `analysis-smooth.tour`.
fn noisy_phantom(mode: NeighbourUse, compute: &Compute) -> Case {
    let noise = 120u8;
    let v = phantom::cube(96);
    let mut data = v.as_u8().unwrap().to_vec();
    for (i, value) in data.iter_mut().enumerate() {
        let mut h = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        h = (h ^ (h >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let step = ((h >> 33) % (u64::from(noise) * 2 + 1)) as i16 - i16::from(noise);
        *value = (i16::from(*value) + step).clamp(0, 255) as u8;
    }
    let v = Volume::from_u8(v.dims(), v.spacing_um(), data).unwrap();
    let mut painted = Vec::new();
    for (from, to, class) in
        [([0.72, 0.50], [0.77, 0.50], 0), ([0.38, 0.30], [0.55, 0.27], 1), ([0.40, 0.62], [0.55, 0.70], 1), ([0.05, 0.06], [0.25, 0.05], 2), ([0.94, 0.60], [0.94, 0.92], 2)]
    {
        for step in 0..=40 {
            let at = [0, 1].map(|a: usize| ((from[a] + (to[a] - from[a]) * step as f32 / 40.0) * 96.0) as u32);
            for (dx, dy) in (0..49).map(|k| (k % 7, k / 7)) {
                let p = ([at[0] + dx - 3, at[1] + dy - 3, 48], class);
                if p.0[0] < 96 && !painted.contains(&p) {
                    painted.push(p);
                }
            }
        }
    }
    run("noisy phantom", &v, &["Particle", "Specimen", "Background"], &painted, mode, 48, compute)
}

fn shells(mode: NeighbourUse, compute: &Compute) -> Case {
    let d = Dims::new(240, 240, 80);
    let (v, truth) = synthetic::shells(d, 20, 0);
    let painted = synthetic::strokes(d, &|x, y, z| truth[d.index(x, y, z)]);
    run("shells", &v, &synthetic::SHELL_CLASSES, &painted, mode, 45, compute)
}

fn hairs(mode: NeighbourUse, gaps: bool, compute: &Compute) -> Case {
    let (v, _) = synthetic::hairs(Dims::new(240, 240, 80), 20);
    run(if gaps { "hairs, gaps painted" } else { "hairs" }, &v, &synthetic::HAIR_CLASSES, &synthetic::hair_strokes(38, gaps), mode, 38, compute)
}

#[test]
fn numbers() {
    let c = compute();
    for mode in [NeighbourUse::Smooth, NeighbourUse::SecondPass, NeighbourUse::Both] {
        noisy_phantom(mode, &c);
        shells(mode, &c);
        hairs(mode, false, &c);
        hairs(mode, true, &c);
    }
}
