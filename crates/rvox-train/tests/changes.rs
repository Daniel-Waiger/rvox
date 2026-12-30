//! What the neighbours change, and the rule for the warning, on three kinds of scans. Run with
//! `--nocapture` to see the numbers that the limits of the rule come from.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{ClassDef, Dims, FeatureKind, FeatureSet, IntensityWindow, NeighbourUse, Neighbours, Volume, VoxelBox, phantom};
use rvox_render::{BackendPref, GpuContext};
use rvox_train::{Changes, CheckReport, Compute, Session, SessionEvent, feature_set_um, not_checked};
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
#[allow(clippy::too_many_arguments)]
fn run(name: &str, volume: &Volume, names: &[&str], painted: &[([u32; 3], u8)], mode: NeighbourUse, z: u32, truth: Option<&[u8]>, compute: &Compute) -> Case {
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
        if let Some(slice) = prediction.changes.clone() {
            print("slice", &slice);
            if let Some(truth) = truth {
                let first = &prediction.first.as_ref().unwrap().data;
                let here = &truth[d.slice_len() * z as usize..];
                let (mut better, mut worse) = (0, 0);
                for ((&a, &b), &t) in first.iter().zip(&prediction.labels.data).zip(here).filter(|((a, b), _)| a != b) {
                    better += u32::from(b == t + 1);
                    worse += u32::from(a == t + 1);
                }
                println!("    now right {better}, now wrong {worse}");
            }
            if let Some(truth) = truth {
                let first = &prediction.first.as_ref().unwrap().data;
                let here = &truth[d.slice_len() * z as usize..];
                for m in slice.moves().iter().take(4) {
                    let of = |k: usize| first.iter().zip(&prediction.labels.data).zip(here).filter(|((a, b), t)| (usize::from(**a), usize::from(**b), usize::from(**t)) == (m.from + 1, m.to + 1, k)).count();
                    println!("    {} -> {}: now right {}, now wrong {}", names[m.from], names[m.to], of(m.to), of(m.from));
                }
            }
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
    // The dense ball, everything else that is not air, and the air.
    let truth: Vec<u8> = data.iter().map(|&g| if g == 250 { 0 } else if g > 0 { 1 } else { 2 }).collect();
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
    run("noisy phantom", &v, &["Particle", "Specimen", "Background"], &painted, mode, 48, Some(&truth), compute)
}

fn shells(mode: NeighbourUse, compute: &Compute) -> Case {
    let d = Dims::new(240, 240, 80);
    let (v, truth) = synthetic::shells(d, 20, 0);
    let painted = synthetic::strokes(d, &|x, y, z| truth[d.index(x, y, z)]);
    run("shells", &v, &synthetic::SHELL_CLASSES, &painted, mode, 45, Some(&truth), compute)
}

fn hairs(mode: NeighbourUse, cure: u8, compute: &Compute) -> Case {
    let (v, truth) = synthetic::hairs(Dims::new(240, 240, 80), 20);
    run(["hairs", "hairs, gaps painted", "hairs, gaps and edge painted"][usize::from(cure)], &v, &synthetic::HAIR_CLASSES, &synthetic::hair_strokes(39, cure), mode, 39, Some(&truth), compute)
}

/// The strokes of a tour on the slice `z` of a scan of 240 x 240 voxels, with its brush of radius 1:
/// `key N` chooses the class, `drag` paints through its points.
fn tour_strokes(tour: &str, z: u32) -> Vec<([u32; 3], u8)> {
    let mut class = 0;
    let mut out = std::collections::BTreeMap::new();
    for line in tour.lines() {
        if let Some(k) = line.strip_prefix("key ").and_then(|k| k.parse::<u8>().ok()) {
            class = k - 1;
        }
        let Some(rest) = line.strip_prefix("drag ") else { continue };
        let at = |w: &str| w.strip_prefix("slice.xy:").and_then(|p| p.split_once(',')).map(|(u, v)| [u, v].map(|f| f.parse::<f32>().unwrap() * 240.0));
        let mut points: Vec<[f32; 2]> = rest.split(' ').filter_map(at).collect();
        // From, to, and then the points between.
        let to = points.remove(1);
        points.push(to);
        for pair in points.windows(2) {
            for step in 0..=60 {
                let p = [0, 1].map(|a| pair[0][a] + (pair[1][a] - pair[0][a]) * step as f32 / 60.0);
                for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let q = [p[0] as i32 + dx, p[1] as i32 + dy];
                    if q.iter().all(|&v| (0..240).contains(&v)) {
                        out.insert([q[0] as u32, q[1] as u32, z], class);
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

/// The shells with the few strokes of `analysis-second-pass.tour`, all but its last ones (Live update).
fn shells_of_the_tour(mode: NeighbourUse, compute: &Compute) -> Case {
    let (v, truth) = synthetic::shells(Dims::new(240, 240, 80), 20, 0);
    let tour = include_str!("../../../docs/dev/tours/analysis-second-pass.tour").split("# Live update").next().unwrap();
    run("shells of the tour", &v, &["Wanted shell", "Other shell", "Rest", "Bright core"], &tour_strokes(tour, 20), mode, 20, Some(&truth.iter().map(|&t| [0, 1, 3, 2][usize::from(t)]).collect::<Vec<u8>>()), compute)
}

/// The numbers of the rule, as the table in `src/changes.rs` has them.
fn warns(case: &Case) -> [bool; 2] {
    let checked = case.check.score.changes.as_ref().unwrap();
    let of = |what: &str, c: &Changes| {
        let m = c.moves()[0];
        let covered = checked.get(m.from, m.to) as f64 / checked.voxels() as f64 / m.share;
        let found = not_checked(c, checked);
        println!("  {what}: share {:.1} %, part {:.0} %, covered {covered:.2}: {found:?}", m.share * 100.0, c.part_of_class(&m) * 100.0);
        found.is_some()
    };
    [of("slice", &case.slice), of("sample", case.check.changes.as_ref().unwrap())]
}

fn right(case: &Case) -> f32 {
    case.check.score.confusion.accuracy().unwrap()
}

#[test]
fn small_or_painted_changes_do_not_warn() {
    let c = compute();
    assert_eq!(warns(&noisy_phantom(NeighbourUse::Smooth, &c)), [false; 2], "speckle");
    let case = shells(NeighbourUse::SecondPass, &c);
    assert_eq!(warns(&case), [false; 2], "a right change that was painted");
    assert!(right(&case) > 0.98 && case.check.changes.unwrap().changed() > 200_000);
}

#[test]
fn a_change_that_the_check_does_not_see_warns_until_it_is_painted() {
    let c = compute();
    let case = hairs(NeighbourUse::SecondPass, 0, &c);
    assert_eq!(warns(&case), [true; 2]);
    // The number of the check is perfect: that is the trap.
    assert!(right(&case) > 0.99, "{}", right(&case));
    let m = case.slice.moves()[0];
    assert_eq!((synthetic::HAIR_CLASSES[m.from], synthetic::HAIR_CLASSES[m.to]), ("Background", "Hair"));
    // Background was painted in the open air only, 25 voxels from the nearest hair or more.
    assert_eq!((case.check.apart.as_slice(), case.check.reach), (&[3][..], 16));
    // The cure: a few strokes between the hairs. The gaps are background again.
    let cured = hairs(NeighbourUse::SecondPass, 1, &c);
    let of = |c: &Changes, from: &str, to: &str| {
        let k = |n: &str| synthetic::HAIR_CLASSES.iter().position(|c| *c == n).unwrap();
        c.get(k(from), k(to)) as f64 / c.voxels() as f64
    };
    assert!(of(&cured.slice, "Background", "Hair") < 0.001 && cured.check.apart.is_empty());
    // What still warns is another change, and it is wrong too: the edge of the specimen became Particle.
    // It is 1.4 % of the slice only, but two thirds of the class; nobody painted at the edge.
    assert_eq!(warns(&cured), [true; 2]);
    assert!(of(&cured.slice, "Specimen", "Particle") > 0.01 && right(&cured) > 0.99);
    // Strokes at the edge cure that as well.
    let cured = hairs(NeighbourUse::SecondPass, 2, &c);
    assert_eq!(warns(&cured), [false; 2]);
    assert!(cured.slice.share() < 0.02);
}

#[test]
fn a_border_that_moved_warns() {
    let case = noisy_phantom(NeighbourUse::SecondPass, &compute());
    assert_eq!(warns(&case), [true; 2]);
}

#[test]
fn with_few_strokes_only_the_wrong_part_of_a_right_change_can_warn() {
    let case = shells_of_the_tour(NeighbourUse::SecondPass, &compute());
    warns(&case);
    let checked = case.check.score.changes.as_ref().unwrap();
    // The two shells changed places in 9 % of the slice: right, and on painted voxels.
    let first = case.slice.moves()[0];
    assert!(first.share > 0.03 && first.from < 2 && first.to < 2);
    // The shells also grew by a voxel, which is wrong and not painted. That is near the limits, so it may
    // warn or not; nothing else may.
    for c in [&case.slice, case.check.changes.as_ref().unwrap()] {
        assert!(not_checked(c, checked).is_none_or(|m| m.from == 2 && m.to < 2));
    }
}
