//! The second pass over a whole scan: every way gives, voxel for voxel, the classes of a plain
//! reference. The reference walks the first forest on the processor, makes the vote images of the
//! WHOLE scan, smooths each of them in one piece, and walks the second forest on the processor. So
//! a seam between two tiles of the run would show. The slice preview gives the same classes on its
//! slice.
//!
//! The two filters of the reference, that of the image features and that of the vote images, run on
//! the card, because the sums of the card and of the processor differ in the last digit. With the
//! vote images smoothed on the processor the classes are the same but for a few voxels in a
//! million: that is tested too.

#[path = "../examples/common/mod.rs"]
mod synthetic;

#[path = "reference/mod.rs"]
mod reference;

use reference::*;
use rvox_core::{
    BitMask, BlockF32, CancelToken, Dims, FEATURE_VERSION, FeatureKind, FeatureSpec, IntensityWindow, LabelReduction, NeighbourUse, Neighbourhood,
    Neighbours, PixelClassifier, SecondPass, Volume, VoxelBox,
};
use rvox_features_gpu::GpuFeatures;
use rvox_render::{GpuContext, VolumeRenderer};
use rvox_train::{Compute, Inside, Predictor, ScanRequest, Show, classify_scan_inside};

/// The channels of the context for the whole scan, as `rvox_core::SecondPass` tells them.
/// `features`: smooth on the card; `None`: on the processor.
fn context(features: Option<&GpuFeatures>, first: &Voted, second: &SecondPass, classes: usize, dims: Dims, mask: Option<&BitMask>) -> Vec<BlockF32> {
    let whole = VoxelBox::of_dims(dims);
    let inside: Vec<bool> = (0..dims.voxels() as u32).map(|i| mask.is_none_or(|m| m.get(i % dims.x, i / dims.x % dims.y, i / (dims.x * dims.y)))).collect();
    let smoothed = |image: Vec<u8>| {
        let image = Volume::from_u8(dims, [1.0; 3], image).unwrap();
        let window = IntensityWindow::default();
        match features {
            Some(f) => f.compute_levels(&rvox_features::tile_levels(&image, whole, &second.context, window).unwrap(), window, &second.context).unwrap(),
            None => rvox_features::compute_region(&image, whole, &second.context, window, &CancelToken::new()).unwrap(),
        }
    };
    let share = smoothed(inside.iter().map(|&i| if i { 255 } else { 0 }).collect());
    let mut out = Vec::new();
    let images: Vec<Vec<u8>> = (0..SecondPass::images(classes)).map(|c| first.votes.iter().map(|q| q[c]).collect()).collect();
    for image in &images {
        let of = |v: usize| image[v];
        out.push(BlockF32 { size: whole.size, data: (0..dims.voxels()).map(|v| f32::from(of(v)) * (1.0 / 255.0)).collect() });
        for (k, block) in smoothed((0..dims.voxels()).map(|v| if inside[v] { of(v) } else { 0 }).collect()).into_iter().enumerate() {
            // The largest step `n` with `(n - 0.5) * m <= 1024 * value`; `m` = the smoothed mask.
            let step = |v: usize| {
                let m = if mask.is_some() { share[k].data[v] } else { 1.0 };
                let x = block.data[v] * 1024.0;
                let mut n = (x / m - 2.0).max(0.0) as u32;
                while inside[v] && (n as f32 + 0.5) * m <= x {
                    n += 1;
                }
                n as f32 / 1024.0
            };
            out.push(BlockF32 { size: whole.size, data: (0..dims.voxels()).map(step).collect() });
        }
    }
    out
}

/// The votes of both passes for the whole scan.
fn two_passes(g: &GpuContext, c: &PixelClassifier, v: &Volume, mask: Option<&BitMask>) -> [Voted; 2] {
    let second = c.second.as_ref().unwrap();
    assert_eq!((second.first_trees, c.forest.tree_roots.len(), second.forest.tree_roots.len()), (32, 100, 64));
    let first = voted(g, &c.features, &c.forest.first_trees(32), v, &[]);
    let features = GpuFeatures::new(&g.device, &g.queue).unwrap();
    let votes_with = |f| voted(g, &c.features, &second.forest, v, &context(f, &first, second, c.classes.len(), v.dims(), mask));
    let votes = votes_with(Some(&features));
    // All on the processor but the image features.
    let other = votes_with(None);
    let differ = votes.own.iter().zip(&other.own).filter(|(a, b)| a != b).count();
    println!("smoothed on the processor: {differ} of {} voxels differ", votes.own.len());
    assert!(differ <= votes.own.len() / 100_000);
    [first, votes]
}

#[test]
fn the_second_pass_gives_the_classes_of_the_reference() {
    let Some(g) = gpu() else { return };
    let helper = gpu().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancelToken::new();
    // 16 bit, 2-D, heavy features
    for (sixteen, flat, heavy) in [(false, false, false), (true, false, true), (false, true, false)] {
        let mut set = synthetic::features(heavy, FEATURE_VERSION);
        if flat {
            set.neighbourhood = Neighbourhood::Slice2D;
        }
        let mut classifier = synthetic::two_passes(&set, 50, 5000, 20);
        let volume = synthetic::scan(DIMS, 50, sixteen);
        let one = Compute::gpu(&g.device, &g.queue);
        let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
        r.set_volume(&g.device, &g.queue, &volume).unwrap();
        for mask in [None, Some(mask())] {
            let mask = mask.as_ref();
            let votes = two_passes(&g, &classifier, &volume, mask);
            for mode in [NeighbourUse::SecondPass, NeighbourUse::Both] {
                classifier.neighbours = Neighbours { mode, radius: 1 };
                let reach = classifier.neighbours.reach(set.neighbourhood);
                let want = summed(&votes[1], DIMS, reach, mask);
                let first = summed(&votes[0], DIMS, reach, mask);
                assert!(want.iter().zip(&first).filter(|(a, b)| a != b).count() > 1000, "the second pass changes classes");
                let name = format!("16 bit {sixteen} flat {flat} heavy {heavy} {mode:?} mask {}", mask.is_some());
                for (with_helper, show_it, from_texture) in [(false, false, false), (false, true, true), (true, true, false)] {
                    let compute = if with_helper { one.clone().with_helpers(vec![(helper.device.clone(), helper.queue.clone())]) } else { one.clone() };
                    let mut p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
                    if with_helper || show_it {
                        // Many small tiles: many seams.
                        p.set_tile_limit(if show_it { 64 } else { 40 });
                    }
                    let file = dir.path().join("labels.rvseg");
                    let show = show_it.then(|| Show { labels: overlay(&g, DIMS), volume: r.volume_texture().filter(|_| from_texture) });
                    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(DIMS), file: Some(&file), show: show.as_ref(), focus: None };
                    let inside = mask.map(|mask| Inside { mask, skipped: None });
                    let run = classify_scan_inside(&p, request, LabelReduction::new(1), inside, &cancel, None).unwrap();
                    let what = format!("{name}, helper {with_helper}, picture {show_it}: {run:?}");
                    assert!(run.complete && run.used_gpu && run.cards >= 1, "{what}");
                    assert_same(&read(&file, DIMS), &want, &what);
                    if let Some(show) = &show {
                        g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                        assert_same(&read_texture(&g, &show.labels, DIMS), &want, &format!("{what}, picture"));
                    }
                    if !show_it {
                        previews(&p, &volume, &want, mask, &name);
                    }
                }
            }
        }
    }
}

/// A scan with a large part of one grey value: those tiles are filled, with the same result. A box
/// of the scan sees the votes outside it.
#[test]
fn even_tiles_and_a_box_have_the_classes_of_the_reference() {
    let Some(g) = gpu() else { return };
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(400, 80, 70);
    let noisy = synthetic::scan(dims, 30, false);
    let mut data = noisy.as_u8().unwrap().to_vec();
    for row in data.as_chunks_mut::<400>().0 {
        row[121..].fill(0);
    }
    let volume = Volume::from_u8(dims, [1.0; 3], data).unwrap();
    let classifier = synthetic::two_passes(&synthetic::features(false, 1), 30, 4000, 5);
    let mut p = Predictor::new(&classifier, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
    p.set_tile_limit(96);
    let want = summed(&two_passes(&g, &classifier, &volume, None)[1], dims, [0; 3], None);
    let file = dir.path().join("labels.rvseg");
    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(dims), file: Some(&file), show: None, focus: None };
    let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    assert!(run.even_tiles > 0, "{run:?}");
    assert_same(&read(&file, dims), &want, "even tiles");
    // A card without the memory for a tile: the tiles are made in parts, still on the card.
    p.fail_above(60 * 60 * 60);
    let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    assert!(run.complete && run.used_gpu, "{run:?}");
    assert_same(&read(&file, dims), &want, "tiles in parts");
    p.fail_above(usize::MAX);
    let region = VoxelBox::new([33, 11, 7], [70, 50, 40]);
    classify_scan_inside(&p, ScanRequest { region, ..request }, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    let got = rvox_labels::DenseReader::<u8>::open(&file).unwrap().read_box(region).unwrap().data;
    let want: Vec<u8> = (7..47).flat_map(|z| (11..61).flat_map(move |y| (33..103).map(move |x| dims.index(x, y, z)))).map(|i| want[i]).collect();
    assert_same(&got, &want, "a box");
}

/// Without a card the processor makes both passes, and it gives the classes of the card.
#[test]
fn without_a_card_the_processor_makes_both_passes() {
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(101, 60, 33);
    let volume = synthetic::scan(dims, 30, false);
    let mut set = synthetic::features(false, FEATURE_VERSION);
    set.features.truncate(1);
    set.features[0] = FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 1.0 };
    let classifier = synthetic::two_passes(&set, 30, 2000, 10);
    let run = |compute: &Compute, limit: u32| {
        let mut p = Predictor::new(&classifier, compute, IntensityWindow::default()).unwrap();
        p.set_tile_limit(limit);
        let file = dir.path().join("labels.rvseg");
        let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(dims), file: Some(&file), show: None, focus: None };
        let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
        assert!(run.complete);
        (read(&file, dims), run.used_gpu)
    };
    let (small, used_gpu) = run(&Compute::cpu(), 40);
    assert!(!used_gpu);
    assert_same(&run(&Compute::cpu(), 200).0, &small, "one tile against many");
    if let Some(g) = gpu() {
        let (card, used_gpu) = run(&Compute::gpu(&g.device, &g.queue), 64);
        assert!(used_gpu);
        let differ = card.iter().zip(&small).filter(|(a, b)| a != b).count();
        // The image features of the two differ in the last digits.
        assert!(differ <= small.len() / 10_000, "{differ} of {} voxels", small.len());
    }
}
