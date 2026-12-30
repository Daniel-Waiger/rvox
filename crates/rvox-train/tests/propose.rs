//! "Propose classes": the groups of a scan of known materials, on the card and on the processor.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{BitMask, CancelToken, Dims, IntensityWindow, LabelReduction, Volume, VoxelBox};
use rvox_labels::DenseReader;
use rvox_render::{BackendPref, GpuContext, same_model_cards};
use rvox_train::{Compute, Inside, Predictor, ProposeRequest, Proposal, SAMPLES, ScanRequest, classify_scan, classify_scan_inside, propose, seed_voxels};
use std::sync::Arc;

const DIMS: Dims = Dims { x: 150, y: 130, z: 110 };

/// Four materials: thick layers of 20, 90, 150 and 220 with noise of up to 18 grey values.
fn material(z: u32) -> u8 {
    [0, 2, 1, 3, 0][(z / 22) as usize % 5]
}

fn scan() -> Volume {
    let mut state = 1u64;
    let data = (0..DIMS.voxels())
        .map(|i| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let noise = (state >> 40) % 37;
            ([20, 90, 150, 220][usize::from(material(i as u32 / (DIMS.x * DIMS.y)))] + noise as i32 - 18) as u8
        })
        .collect();
    Volume::from_u8(DIMS, [2.0; 3], data).unwrap()
}

fn request(k: u32, mask: Option<BitMask>) -> ProposeRequest {
    ProposeRequest { volume: scan(), mask: mask.map(Arc::new), features: synthetic::features(false, 1), window: IntensityWindow::default(), k }
}

fn compute() -> Option<Compute> {
    let g = GpuContext::new_headless(BackendPref::Auto).map_err(|e| eprintln!("NOTE: no graphics card, skipping: {e}")).ok()?;
    let others = same_model_cards(&g.device.adapter_info());
    Some(Compute::gpu(&g.device, &g.queue).with_helpers(others))
}

/// Share of the voxels at least 4 slices from a border of two materials whose group is the one
/// that `rank` gives.
fn right(labels: &[u8]) -> f64 {
    let slice = DIMS.slice_len();
    let inner = |z: u32| (4..18).contains(&(z % 22));
    let of: Vec<(u8, u8)> = (0..DIMS.z).filter(|&z| inner(z)).flat_map(|z| labels[z as usize * slice..][..slice].iter().map(move |&l| (l, material(z) + 1))).collect();
    of.iter().filter(|(a, b)| a == b).count() as f64 / of.len() as f64
}

fn check(p: &Proposal) {
    assert_eq!((p.groups.len(), p.samples as usize), (4, SAMPLES));
    // The layers have 44, 22, 22 and 22 slices; the borders move some of it.
    for (g, (share, grey)) in p.groups.iter().zip([(0.4, 20.0), (0.2, 90.0), (0.2, 150.0), (0.2, 220.0)]) {
        assert!((f64::from(g.share) - share).abs() < 0.05, "{:?}", p.groups);
        assert!((f64::from(g.grey) - grey).abs() < 12.0, "{:?}", p.groups);
    }
}

#[test]
fn finds_the_materials_and_gives_every_voxel_its_group() {
    let r = request(4, None);
    let cancel = CancelToken::new();
    let (cpu, _) = propose(&r, &Compute::cpu(), &cancel, None).unwrap();
    check(&cpu);
    assert_eq!(propose(&r, &Compute::cpu(), &cancel, None).unwrap().0, cpu, "the same scan gives the same proposal");
    let whole = VoxelBox::of_dims(DIMS);
    let by_cpu = Predictor::of_groups(&cpu, &Compute::cpu(), r.window).unwrap().classify(&r.volume, whole, &cancel).unwrap();
    assert!(right(&by_cpu.labels.data) > 0.995, "{}", right(&by_cpu.labels.data));

    let Some(compute) = compute() else { return };
    let (gpu, _) = propose(&r, &compute, &cancel, None).unwrap();
    check(&gpu);
    assert!(gpu.centres.iter().zip(&cpu.centres).all(|(a, b)| (a - b).abs() < 0.02), "{:?} {:?}", gpu.centres, cpu.centres);
    // The same centres on both: the same groups but for a few voxels half way between two.
    let p = Predictor::of_groups(&cpu, &compute, r.window).unwrap();
    let slices = p.classify(&r.volume, whole, &cancel).unwrap();
    assert!(slices.used_gpu);
    let differ = slices.labels.data.iter().zip(&by_cpu.labels.data).filter(|(a, b)| a != b).count();
    assert!(differ < DIMS.voxels() / 20_000, "{differ}");
    // The run over the whole scan gives the groups of the slices, voxel for voxel.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("groups");
    let run = classify_scan(&p, ScanRequest { volume: &r.volume, region: whole, file: Some(&file), show: None, focus: None }, &cancel, None).unwrap();
    assert!(run.complete && run.used_gpu, "{run:?}");
    let got = DenseReader::<u8>::open(&file).unwrap().read_box(whole).unwrap();
    assert_eq!(got.data.iter().zip(&slices.labels.data).filter(|(a, b)| a != b).count(), 0);
}

#[test]
fn a_mask_and_merged_groups_are_respected() {
    let cancel = CancelToken::new();
    // Slices 0 to 65 hold three materials.
    let mut mask = BitMask::new(DIMS);
    (0..66).for_each(|z| (0..DIMS.y).for_each(|y| mask.set_run(y, z, 0, DIMS.x)));
    let r = request(3, Some(mask.clone()));
    let compute = compute().unwrap_or(Compute::cpu());
    let (mut p, _) = propose(&r, &compute, &cancel, None).unwrap();
    assert!(p.groups.iter().all(|g| (g.share - 1.0 / 3.0).abs() < 0.05 && g.grey < 165.0), "{:?}", p.groups);
    assert!(p.merge(&[0, 1]));
    let predictor = Predictor::of_groups(&p, &compute, r.window).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("groups");
    let request = ScanRequest { volume: &r.volume, region: VoxelBox::of_dims(DIMS), file: Some(&file), show: None, focus: None };
    let inside = Inside { mask: &mask, skipped: None };
    classify_scan_inside(&predictor, request, LabelReduction::new(1), Some(inside), &cancel, None).unwrap();
    let got = DenseReader::<u8>::open(&file).unwrap().read_box(VoxelBox::of_dims(DIMS)).unwrap();
    let layer = |z: u32| (got.get(70, 60, z), got.get(20, 100, z));
    // 20 and 90 are one group now, 150 is the second one, and nothing lies outside the mask.
    assert_eq!([layer(10), layer(55), layer(33), layer(80), layer(100)], [(1, 1), (1, 1), (2, 2), (0, 0), (0, 0)]);
}

#[test]
fn a_slice_in_tiles_is_the_whole_scan_inside_a_mask_too() {
    let cancel = CancelToken::new();
    let mut mask = BitMask::new(DIMS);
    (0..DIMS.z).for_each(|z| (0..DIMS.y).for_each(|y| mask.set_run(y, z, (y + z) % 50, 90 + (y * z) % 60)));
    let r = request(4, Some(mask.clone()));
    let Some(compute) = compute() else { return };
    let (p, _) = propose(&r, &compute, &cancel, None).unwrap();
    let mut predictor = Predictor::of_groups(&p, &compute, r.window).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("groups");
    let whole = VoxelBox::of_dims(DIMS);
    let request = ScanRequest { volume: &r.volume, region: whole, file: Some(&file), show: None, focus: None };
    classify_scan_inside(&predictor, request, LabelReduction::new(1), Some(Inside { mask: &mask, skipped: None }), &cancel, None).unwrap();
    let mut got = DenseReader::<u8>::open(&file).unwrap();
    // Many tiles go to the card together. Their sides here are no multiples of 4.
    predictor.set_tile_limit(27);
    let slices = [VoxelBox::new([0, 0, 47], [DIMS.x, DIMS.y, 1]), VoxelBox::new([0, 61, 0], [DIMS.x, 1, DIMS.z]), VoxelBox::new([23, 0, 0], [1, DIMS.y, DIMS.z])];
    for slice in slices {
        let mut shown = predictor.classify(&r.volume, slice, &cancel).unwrap();
        assert!(shown.used_gpu);
        mask.clear_outside(slice, &mut shown.labels.data).unwrap();
        let want = got.read_box(slice).unwrap().data;
        assert!(want.contains(&0) && want.iter().any(|&l| l > 0));
        assert_eq!(shown.labels.data.iter().zip(&want).filter(|(a, b)| a != b).count(), 0, "{slice:?}");
    }
    cancel.cancel();
    assert!(matches!(predictor.classify(&r.volume, slices[0], &cancel), Err(rvox_core::Error::Cancelled)));
}

#[test]
fn labels_are_few_clear_and_in_the_shown_slice_too() {
    let cancel = CancelToken::new();
    let r = request(4, None);
    let (p, _) = propose(&r, &Compute::cpu(), &cancel, None).unwrap();
    // A slice across all layers.
    let slice = VoxelBox::new([0, 60, 0], [DIMS.x, 1, DIMS.z]);
    let seeds = seed_voxels(&p, &r, slice, &Compute::cpu(), &cancel).unwrap();
    assert_eq!(seeds.len(), 4);
    for (g, voxels) in seeds.iter().enumerate() {
        assert!((300..=1300).contains(&voxels.len()), "{}", voxels.len());
        let right = voxels.iter().filter(|v| usize::from(material(v[2])) == g).count();
        assert!(right as f64 > 0.99 * voxels.len() as f64, "group {g}: {right} of {}", voxels.len());
        let shown = voxels.iter().filter(|v| v[1] == 60).count();
        assert!((60..=500).contains(&shown), "{shown}");
        assert!(voxels.windows(2).all(|v| v[0] != v[1]));
    }
    assert_eq!(seed_voxels(&p, &r, slice, &Compute::cpu(), &cancel).unwrap(), seeds);
}

#[test]
fn a_scan_of_16_bits_gives_the_same_groups() {
    let cancel = CancelToken::new();
    let r = request(4, None);
    let wide = r.volume.as_u8().unwrap().iter().map(|&v| u16::from(v) * 257).collect();
    let wide = ProposeRequest { volume: Volume::from_u16(DIMS, [2.0; 3], wide).unwrap(), ..r.clone() };
    let compute = compute().unwrap_or(Compute::cpu());
    let (a, b) = (propose(&r, &compute, &cancel, None).unwrap().0, propose(&wide, &compute, &cancel, None).unwrap().0);
    assert!(a.centres.iter().zip(&b.centres).all(|(a, b)| (a - b).abs() < 1e-3), "{:?} {:?}", a.centres, b.centres);
    // Mean grey values as stored: 257 times as large.
    assert!(a.groups.iter().zip(&b.groups).all(|(a, b)| (b.grey / a.grey - 257.0).abs() < 0.5), "{:?}", b.groups);
}

#[test]
fn what_cannot_be_grouped_is_an_error() {
    let cancel = CancelToken::new();
    let run = |r: &ProposeRequest| propose(r, &Compute::cpu(), &cancel, None);
    let mut r = request(9, None);
    assert!(run(&r).is_err() && run(&ProposeRequest { k: 1, ..r.clone() }).is_err());
    r.k = 4;
    r.features.features.clear();
    assert!(run(&r).is_err());
    let mut mask = BitMask::new(DIMS);
    mask.set_run(5, 5, 0, 30);
    assert!(run(&request(4, Some(mask))).unwrap_err().to_string().contains("too few"));
    let even = Volume::from_u8(DIMS, [1.0; 3], vec![9; DIMS.voxels()]).unwrap();
    assert!(run(&ProposeRequest { volume: even, ..request(4, None) }).unwrap_err().to_string().contains("look the same"));
    cancel.cancel();
    assert!(matches!(propose(&request(4, None), &Compute::cpu(), &cancel, None), Err(rvox_core::Error::Cancelled)));
}
