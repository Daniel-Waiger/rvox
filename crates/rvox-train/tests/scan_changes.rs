//! What the neighbours changed, counted during a run over a scan: the card and the processor, with
//! many tiles and with one, with and without a mask, give the numbers of a plain comparison of the
//! first pass with the result.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{BitMask, CancelToken, Dims, IntensityWindow, LabelReduction, NeighbourUse, Neighbours, PixelClassifier, Volume, VoxelBox};
use rvox_render::{BackendPref, GpuContext};
use rvox_train::{Changes, Compute, Inside, Predictor, ScanRequest, classify_scan_inside};

const DIMS: Dims = Dims { x: 230, y: 90, z: 70 };

/// Noise on the left, one grey value from x = 121 on: those tiles are filled without the card.
fn scan() -> Volume {
    let mut data = synthetic::scan(DIMS, 60, false).as_u8().unwrap().to_vec();
    for row in data.as_chunks_mut::<230>().0 {
        row[121..].fill(0);
    }
    Volume::from_u8(DIMS, [1.0; 3], data).unwrap()
}

fn mask() -> BitMask {
    let mut m = BitMask::new(DIMS);
    for z in 5..66 {
        for y in 3..81 {
            m.set_run(y, z, 7 + (y + z) % 9, 180);
        }
    }
    m
}

/// First pass and result of the whole scan in one piece, compared here.
fn plain(p: &Predictor, v: &Volume, mask: Option<&BitMask>, classes: usize) -> (Changes, Vec<u8>) {
    let done = p.classify_inside(v, VoxelBox::of_dims(DIMS), mask, &CancelToken::new()).unwrap();
    let first = done.first.unwrap();
    let mut c = Changes::with_slices(classes, DIMS);
    c.add_box(VoxelBox::of_dims(DIMS), &first.data, &done.labels.data);
    (c, first.data)
}

#[test]
fn a_run_counts_what_the_neighbours_changed() {
    let Ok(g) = GpuContext::new_headless(BackendPref::Auto) else { return };
    let volume = scan();
    let set = synthetic::features(false, 1);
    let mut c: PixelClassifier = synthetic::two_passes(&set, 60, 5000, 20);
    let compute = Compute::gpu(&g.device, &g.queue);
    c.neighbours = Neighbours::default();
    let off = Predictor::new(&c, &compute, IntensityWindow::default()).unwrap();
    let off = off.classify(&volume, VoxelBox::of_dims(DIMS), &CancelToken::new()).unwrap();
    assert!(off.first.is_none() && off.changes.is_none());
    for mode in [NeighbourUse::Smooth, NeighbourUse::SecondPass, NeighbourUse::Both] {
        c.neighbours = Neighbours { mode, radius: 2 };
        for mask in [None, Some(mask())] {
            let mask = mask.as_ref();
            let name = format!("{mode:?}, mask {}", mask.is_some());
            let mut p = Predictor::new(&c, &compute, IntensityWindow::default()).unwrap();
            let (want, first) = plain(&p, &volume, mask, 3);
            // The first pass is the result of "Off", for a second pass nearly.
            let known = |v: usize| first[v] != 0;
            let differ = (0..first.len()).filter(|&v| known(v) && first[v] != off.labels.data[v]).count();
            println!("{name}: {:.2} % changed, {:.3} % of the first pass differ from Off", want.share() * 100.0, 100.0 * differ as f64 / want.voxels() as f64);
            assert!(want.changed() > 1000 && want.voxels() == mask.map_or(DIMS.voxels() as u64, |m| m.count()), "{name}");
            if mode == NeighbourUse::Smooth {
                assert_eq!(differ, 0, "{name}");
            } else {
                assert!((differ as u64) < want.voxels() / 20, "{name}: {differ}");
            }
            for limit in [40, 1000] {
                p.set_tile_limit(limit);
                let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(DIMS), file: None, show: None, focus: None };
                let inside = mask.map(|mask| Inside { mask, skipped: None });
                let run = classify_scan_inside(&p, request, LabelReduction::new(1), inside, &CancelToken::new(), None).unwrap();
                assert!(run.complete && run.used_gpu, "{name}: {run:?}");
                // The same grey value can have different neighbours at the edge of the mask.
                if mask.is_some() {
                    assert_eq!(run.even_tiles, 0, "{name}");
                } else if limit == 40 {
                    assert!(run.even_tiles > 0, "{name}");
                }
                assert_eq!(run.changes.as_ref(), Some(&want), "{name}, tiles of {limit}");
            }
        }
    }
}

#[test]
fn without_a_card_the_numbers_are_nearly_the_same() {
    let volume = scan();
    let mut c = synthetic::classifier(&synthetic::features(false, 1), 60, 3000, 20);
    c.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius: 1 };
    let p = Predictor::new(&c, &Compute::cpu(), IntensityWindow::default()).unwrap();
    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(DIMS), file: None, show: None, focus: None };
    let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    assert_eq!(run.changes, Some(plain(&p, &volume, None, 3).0));
}
