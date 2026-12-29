//! "Smooth the result" over a whole scan: every way gives, voxel for voxel, the classes of a
//! plain reference. The reference takes the features of the whole scan from the card, walks the
//! forest on the processor and sums the votes one voxel after the other, without any tile of the
//! run. So a tile seam of the run would show. The slice preview gives the same classes on its
//! slice.

#[path = "../examples/common/mod.rs"]
mod synthetic;

use rvox_core::{CancelToken, Dims, FEATURE_VERSION, IntensityWindow, LabelReduction, NeighbourUse, Neighbourhood, Neighbours, Volume, VoxelBox};
use rvox_labels::DenseReader;
use rvox_render::VolumeRenderer;
use rvox_train::{Compute, Inside, Predictor, ScanRequest, Show, classify_scan_inside};

#[path = "reference/mod.rs"]
mod reference;

use reference::*;

#[test]
fn the_smoothed_run_gives_the_classes_of_the_reference() {
    let Some(g) = gpu() else { return };
    let helper = gpu().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancelToken::new();
    let cases = [
        // 16 bit, radius, 2-D, heavy features
        (false, 1, false, false),
        (true, 1, false, true),
        (false, 3, false, false),
        (false, 2, true, false),
    ];
    for (sixteen, radius, flat, heavy) in cases {
        let mut set = synthetic::features(heavy, FEATURE_VERSION);
        if flat {
            set.neighbourhood = Neighbourhood::Slice2D;
        }
        let mut classifier = synthetic::classifier(&set, 50, 5000, 20);
        classifier.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius };
        let volume = synthetic::scan(DIMS, 50, sixteen);
        let reach = classifier.neighbours.reach(set.neighbourhood);
        assert_eq!(reach[2], if flat { 0 } else { u32::from(radius) });
        let votes = voted(&g, &classifier.features, &classifier.forest, &volume, &[]);
        let one = Compute::gpu(&g.device, &g.queue);
        let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
        r.set_volume(&g.device, &g.queue, &volume).unwrap();
        for mask in [None, Some(mask())] {
            let mask = mask.as_ref();
            let want = summed(&votes, DIMS, reach, mask);
            let plain = summed(&votes, DIMS, [0; 3], mask);
            assert!(want.iter().zip(&plain).filter(|(a, b)| a != b).count() > 1000, "the smoothing changes classes");
            let name = format!("{sixteen} radius {radius} flat {flat} heavy {heavy} mask {}", mask.is_some());
            for (with_helper, show_it, from_texture) in [(false, false, false), (false, true, true), (true, true, false)] {
                let compute = if with_helper { one.clone().with_helpers(vec![(helper.device.clone(), helper.queue.clone())]) } else { one.clone() };
                let mut p = Predictor::new(&classifier, &compute, IntensityWindow::default()).unwrap();
                if with_helper {
                    // Many small tiles: many seams.
                    p.set_tile_limit(40);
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

/// A scan with a large part of one grey value: those tiles are filled, with the same result.
#[test]
fn even_tiles_and_a_box_are_smoothed_right() {
    let Some(g) = gpu() else { return };
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(400, 80, 70);
    let noisy = synthetic::scan(dims, 30, false);
    let mut data = noisy.as_u8().unwrap().to_vec();
    for row in data.as_chunks_mut::<400>().0 {
        row[121..].fill(0);
    }
    let volume = Volume::from_u8(dims, [1.0; 3], data).unwrap();
    let mut classifier = synthetic::classifier(&synthetic::features(false, 1), 30, 2000, 5);
    classifier.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius: 1 };
    let p = Predictor::new(&classifier, &Compute::gpu(&g.device, &g.queue), IntensityWindow::default()).unwrap();
    let votes = voted(&g, &classifier.features, &classifier.forest, &volume, &[]);
    let want = summed(&votes, dims, [1; 3], None);
    let file = dir.path().join("labels.rvseg");
    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(dims), file: Some(&file), show: None, focus: None };
    let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    assert!(run.even_tiles > 0, "{run:?}");
    assert_same(&read(&file, dims), &want, "even tiles");
    // Only a box of the scan: its voxels near its faces still see their neighbours outside it.
    let region = VoxelBox::new([33, 11, 7], [70, 50, 40]);
    classify_scan_inside(&p, ScanRequest { region, ..request }, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    let got = DenseReader::<u8>::open(&file).unwrap().read_box(region).unwrap().data;
    let want: Vec<u8> = (7..47).flat_map(|z| (11..61).flat_map(move |y| (33..103).map(move |x| dims.index(x, y, z)))).map(|i| want[i]).collect();
    assert_same(&got, &want, "a box");
}

/// Without a card the processor does the run; it smooths too.
#[test]
fn without_a_card_the_processor_smooths() {
    let dir = tempfile::tempdir().unwrap();
    let dims = Dims::new(101, 40, 33);
    let volume = synthetic::scan(dims, 30, false);
    let set = synthetic::features(false, FEATURE_VERSION);
    let mut classifier = synthetic::classifier(&set, 30, 1000, 20);
    classifier.neighbours = Neighbours { mode: NeighbourUse::Smooth, radius: 1 };
    let features = rvox_features::compute_region(&volume, VoxelBox::of_dims(dims), &set, IntensityWindow::default(), &CancelToken::new()).unwrap();
    let mut votes = Voted { own: Vec::new(), votes: Vec::new() };
    let mut row = vec![0.0; features.len()];
    for v in 0..dims.voxels() {
        row.iter_mut().zip(&features).for_each(|(r, f)| *r = f.data[v]);
        let (own, q) = walk(&classifier.forest, &row);
        votes.own.push(own);
        votes.votes.push(q);
    }
    let want = summed(&votes, dims, [1; 3], None);
    let mut p = Predictor::new(&classifier, &Compute::cpu(), IntensityWindow::default()).unwrap();
    p.set_tile_limit(32);
    let file = dir.path().join("labels.rvseg");
    let request = ScanRequest { volume: &volume, region: VoxelBox::of_dims(dims), file: Some(&file), show: None, focus: None };
    let run = classify_scan_inside(&p, request, LabelReduction::new(1), None, &CancelToken::new(), None).unwrap();
    assert!(run.complete && !run.used_gpu);
    assert_same(&read(&file, dims), &want, "processor");
}
