use super::*;
use rvox_core::{Decimation, LoadQuality, Roi, phantom};
use rvox_decode::{DecodePlan, Scratch, XyFilter};
use std::path::Path;
use std::time::Instant;

fn tok() -> (CancelToken, Progress) {
    (CancelToken::new(), Progress::default())
}

/// Write `vol` as a slice stack named `s_rec*` plus a SkyScan log (10 um pixels).
fn write_stack(dir: &Path, vol: &Volume) -> SliceStack {
    let (c, p) = tok();
    if vol.voxel_type() == VoxelType::U8 {
        rvox_formats::write_bmp_stack(dir, "s_rec", vol, &c, &p).unwrap();
    } else {
        rvox_formats::write_tiff_stack(dir, "s_rec", vol, &c, &p).unwrap();
    }
    std::fs::write(dir.join("s_rec.log"), "[Acquisition]\nImage Pixel Size (um)=10.0\nScanner=Test\n").unwrap();
    rvox_dataset::open_stack(dir).unwrap()
}

fn opts(step: u32) -> LoadOptions {
    LoadOptions { decimation: Decimation::Fixed(step), preview: false, use_cache: false, threads: 3, ..Default::default() }
}

fn blocking(src: &LoadSource, o: &LoadOptions) -> Result<Loaded> {
    let (c, p) = tok();
    load_blocking(src, o, None, &c, &p, &mut |_, _| {})
}

fn values(v: &Volume) -> Vec<u32> {
    match v.as_u8() {
        Some(d) => d.iter().map(|&x| x as u32).collect(),
        None => v.as_u16().unwrap().iter().map(|&x| x as u32).collect(),
    }
}

/// Naive reference: rvox-decode with Box per file, then rounded mean over z.
fn reference(stack: &SliceStack, roi: Roi, step: u32, best: bool) -> Vec<u32> {
    let info = stack.info;
    let od = roi.dims().decimated(step);
    let plan = DecodePlan::new(info, Some([roi.x0, roi.y0, roi.x1, roi.y1]), step, XyFilter::Box).unwrap();
    let n = plan.out_len();
    let mut sc = Scratch::default();
    let mut out = Vec::new();
    for oz in 0..od.z {
        let z0 = roi.z0 + oz * step;
        let z1 = if best { (z0 + step).min(roi.z1) } else { z0 + 1 };
        let mut acc = vec![0u32; n];
        for z in z0..z1 {
            let f = &stack.files[z as usize];
            match info.voxel {
                VoxelType::U8 => {
                    let mut b = vec![0u8; n];
                    rvox_decode::decode_u8(f, &plan, &mut sc, &mut b).unwrap();
                    acc.iter_mut().zip(&b).for_each(|(a, &x)| *a += x as u32);
                }
                VoxelType::U16 => {
                    let mut b = vec![0u16; n];
                    rvox_decode::decode_u16(f, &plan, &mut sc, &mut b).unwrap();
                    acc.iter_mut().zip(&b).for_each(|(a, &x)| *a += x as u32);
                }
            }
        }
        let c = z1 - z0;
        out.extend(acc.iter().map(|a| (a + c / 2) / c));
    }
    out
}

fn collect(h: &LoadHandle) -> Vec<LoadEvent> {
    let mut v = Vec::new();
    while let Some(ev) = h.recv() {
        let end = matches!(ev, LoadEvent::Finished(_) | LoadEvent::Failed(_) | LoadEvent::Cancelled);
        v.push(ev);
        if end {
            break;
        }
    }
    v
}

fn phantom_vol(x: u32, y: u32, z: u32) -> Volume {
    phantom::generate(Dims::new(x, y, z), [10.0; 3])
}

#[test]
fn step1_is_bit_exact_u8() {
    let d = tempfile::tempdir().unwrap();
    let ph = phantom_vol(30, 22, 17);
    let stack = write_stack(d.path(), &ph);
    let l = blocking(&LoadSource::Stack(stack), &opts(1)).unwrap();
    assert_eq!(l.volume.dims(), ph.dims());
    assert_eq!(l.volume.as_u8().unwrap(), ph.as_u8().unwrap());
    assert_eq!(l.histogram, rvox_proc::histogram(&l.volume));
    assert_eq!(l.volume.spacing_um(), [10.0; 3]);
    assert!(!l.volume.meta.is_preview);
    assert_eq!(l.stats.files_read, 17);
    assert_eq!(l.stats.threads, 3);
}

#[test]
fn step_fast_and_best_match_reference() {
    let d = tempfile::tempdir().unwrap();
    let stack = write_stack(d.path(), &phantom_vol(31, 23, 19));
    let full = Roi::full(stack.dims());
    for step in [2u32, 3, 4] {
        for best in [false, true] {
            let mut o = opts(step);
            o.quality = if best { LoadQuality::Best } else { LoadQuality::Fast };
            let l = blocking(&LoadSource::Stack(stack.clone()), &o).unwrap();
            let want = reference(&stack, full, step, best);
            assert_eq!(l.volume.dims(), stack.dims().decimated(step), "step {step}");
            assert_eq!(values(&l.volume), want, "step {step} best {best}");
            assert_eq!(l.histogram, rvox_proc::histogram(&l.volume));
            assert_eq!(l.volume.spacing_um(), [10.0 * step as f64; 3]);
            assert_eq!(l.volume.meta.decimation, step);
            assert_eq!(l.info.step, step);
            assert_eq!(l.stats.files_read, if best { 19 } else { 19u64.div_ceil(step as u64) });
        }
    }
}

#[test]
fn roi_is_cropped_and_clamped() {
    let d = tempfile::tempdir().unwrap();
    let ph = phantom_vol(30, 22, 17);
    let stack = write_stack(d.path(), &ph);
    let roi = Roi { x0: 3, y0: 2, z0: 4, x1: 20, y1: 19, z1: 15 };
    let mut o = opts(1);
    o.roi = Some(roi);
    let l = blocking(&LoadSource::Stack(stack.clone()), &o).unwrap();
    let want = rvox_proc::crop(&ph, roi).unwrap();
    assert_eq!(l.volume.dims(), roi.dims());
    assert_eq!(l.volume.as_u8().unwrap(), want.as_u8().unwrap());
    assert_eq!(l.volume.meta.roi, Some(roi));
    assert_eq!(l.volume.meta.source_dims, Some(ph.dims()));
    assert_eq!(l.info.source_dims, roi.dims());
    // Step 3 with a ROI, both qualities.
    for best in [false, true] {
        let mut o = opts(3);
        o.roi = Some(roi);
        o.quality = if best { LoadQuality::Best } else { LoadQuality::Fast };
        let l = blocking(&LoadSource::Stack(stack.clone()), &o).unwrap();
        assert_eq!(values(&l.volume), reference(&stack, roi, 3, best));
    }
    // Oversized ROI is clamped, an empty one fails.
    let mut o = opts(1);
    o.roi = Some(Roi { x0: 0, y0: 0, z0: 10, x1: 999, y1: 999, z1: 999 });
    let l = blocking(&LoadSource::Stack(stack.clone()), &o).unwrap();
    assert_eq!(l.volume.dims(), Dims::new(30, 22, 7));
    o.roi = Some(Roi { x0: 50, y0: 0, z0: 0, x1: 60, y1: 5, z1: 5 });
    assert!(blocking(&LoadSource::Stack(stack), &o).is_err());
}

#[test]
fn u16_tiff_stack() {
    let d = tempfile::tempdir().unwrap();
    let ph = phantom::cube_u16(20);
    let stack = write_stack(d.path(), &ph);
    assert_eq!(stack.info.voxel, VoxelType::U16);
    let l = blocking(&LoadSource::Path(d.path().to_path_buf()), &opts(1)).unwrap();
    assert_eq!(l.volume.voxel_type(), VoxelType::U16);
    assert_eq!(l.volume.as_u16().unwrap(), ph.as_u16().unwrap());
    assert_eq!(l.histogram, rvox_proc::histogram(&l.volume));
    assert_eq!(l.histogram.bins.len(), 65536);
    for best in [false, true] {
        let mut o = opts(3);
        o.quality = if best { LoadQuality::Best } else { LoadQuality::Fast };
        let l = blocking(&LoadSource::Stack(stack.clone()), &o).unwrap();
        assert_eq!(values(&l.volume), reference(&stack, Roi::full(stack.dims()), 3, best));
        assert_eq!(l.histogram, rvox_proc::histogram(&l.volume));
    }
}

#[test]
fn results_do_not_depend_on_thread_count() {
    let d = tempfile::tempdir().unwrap();
    let stack = write_stack(d.path(), &phantom_vol(40, 30, 25));
    let mut o = opts(2);
    o.quality = LoadQuality::Best;
    let mut prev: Option<Loaded> = None;
    for t in [1usize, 2, 7, 16] {
        o.threads = t;
        let l = blocking(&LoadSource::Stack(stack.clone()), &o).unwrap();
        if let Some(p) = &prev {
            assert_eq!(l.volume.as_bytes(), p.volume.as_bytes());
            assert_eq!(l.histogram, p.histogram);
        }
        prev = Some(l);
    }
}

#[test]
fn events_in_order_with_preview() {
    let d = tempfile::tempdir().unwrap();
    let ph = phantom_vol(64, 48, 40);
    write_stack(d.path(), &ph);
    let o = LoadOptions {
        decimation: Decimation::Fixed(1),
        preview: true,
        preview_max_dim: 16,
        use_cache: false,
        threads: 2,
        ..Default::default()
    };
    let h = start_load(LoadSource::Path(d.path().to_path_buf()), o, None);
    let evs = collect(&h);
    assert_eq!(evs.len(), 3, "{evs:?}");
    let LoadEvent::Started(info) = &evs[0] else { panic!("first event: {:?}", evs[0]) };
    assert_eq!(info.name, "s_rec");
    assert_eq!(info.source_dims, ph.dims());
    assert_eq!(info.target_dims, ph.dims());
    assert!(!info.from_cache);
    assert!(info.stack.is_some());
    let LoadEvent::Preview { volume, histogram, elapsed } = &evs[1] else { panic!("second: {:?}", evs[1]) };
    // preview step = ceil(64 / 16) = 4
    assert_eq!(volume.dims(), ph.dims().decimated(4));
    assert!(volume.meta.is_preview);
    assert_eq!(volume.meta.decimation, 4);
    assert_eq!(volume.spacing_um(), [40.0; 3]);
    assert_eq!(*histogram, rvox_proc::histogram(volume));
    // Point sampling: value at (ox,oy,oz) is the source value at 4*o.
    let (x, y, z) = (5u32, 3u32, 2u32);
    assert_eq!(volume.get(x, y, z), ph.get(x * 4, y * 4, z * 4));
    let LoadEvent::Finished(l) = &evs[2] else { panic!("third: {:?}", evs[2]) };
    assert_eq!(l.volume.as_u8().unwrap(), ph.as_u8().unwrap());
    assert!(!l.volume.meta.is_preview);
    assert_eq!(l.stats.time_to_preview, Some(*elapsed));
    assert!(l.stats.elapsed >= *elapsed);
    assert!(l.volume.meta.spacing_known);
    assert_eq!(l.volume.meta.name, "s_rec");
    assert_eq!(l.volume.meta.properties.get("Acquisition/Scanner").map(String::as_str), Some("Test"));
    assert!((h.progress().fraction() - 1.0).abs() < 1e-6);
}

#[test]
fn no_preview_when_final_step_is_not_finer() {
    let d = tempfile::tempdir().unwrap();
    write_stack(d.path(), &phantom_vol(32, 32, 32));
    // preview step would be 1 (<= final step 1): no preview event.
    let o = LoadOptions { decimation: Decimation::Fixed(1), preview: true, preview_max_dim: 192, use_cache: false, ..Default::default() };
    let evs = collect(&start_load(LoadSource::Path(d.path().to_path_buf()), o, None));
    assert!(matches!(evs.as_slice(), [LoadEvent::Started(_), LoadEvent::Finished(_)]), "{evs:?}");
}

#[test]
fn cancel_after_preview_is_prompt() {
    let d = tempfile::tempdir().unwrap();
    write_stack(d.path(), &phantom_vol(64, 64, 64));
    let o = LoadOptions { decimation: Decimation::Fixed(1), preview: true, preview_max_dim: 16, use_cache: false, ..Default::default() };
    let (c, p) = tok();
    let c2 = c.clone();
    let t = Instant::now();
    let r = load_blocking(&LoadSource::Path(d.path().to_path_buf()), &o, None, &c, &p, &mut |_, _| c2.cancel());
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
    assert!(t.elapsed().as_secs() < 5);
}

#[test]
fn cancel_handle_ends_with_cancelled() {
    let d = tempfile::tempdir().unwrap();
    write_stack(d.path(), &phantom_vol(128, 128, 300));
    let mut o = opts(1);
    o.threads = 1;
    let h = start_load(LoadSource::Path(d.path().to_path_buf()), o, None);
    let first = h.recv().unwrap();
    assert!(matches!(first, LoadEvent::Started(_)));
    h.cancel();
    let t = Instant::now();
    let last = h.recv().unwrap();
    // The race is legitimate: a very fast machine may finish before the flag is seen.
    assert!(matches!(last, LoadEvent::Cancelled | LoadEvent::Finished(_)), "{last:?}");
    assert!(t.elapsed().as_secs() < 5);
    assert!(h.is_cancelled());
}

#[test]
fn dropping_the_handle_cancels() {
    let d = tempfile::tempdir().unwrap();
    write_stack(d.path(), &phantom_vol(256, 256, 1200));
    let mut o = opts(1);
    o.threads = 1;
    let h = start_load(LoadSource::Path(d.path().to_path_buf()), o, None);
    assert!(matches!(h.recv().unwrap(), LoadEvent::Started(_)));
    let progress = h.progress().clone();
    drop(h);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let a = progress.done();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(a, progress.done(), "load kept running after the handle was dropped");
    assert!(a < progress.total(), "load completed before it could be cancelled");
}

#[test]
fn corrupt_slice_fails_with_file_name() {
    let d = tempfile::tempdir().unwrap();
    let stack = write_stack(d.path(), &phantom_vol(32, 32, 20));
    let bad = &stack.files[9];
    std::fs::write(bad, b"BM garbage").unwrap();
    let bad_name = bad.file_name().unwrap().to_string_lossy().into_owned();
    for preview in [false, true] {
        let mut o = opts(1);
        o.preview = preview;
        o.preview_max_dim = 8;
        let h = start_load(LoadSource::Stack(stack.clone()), o, None);
        let evs = collect(&h);
        let Some(LoadEvent::Failed(msg)) = evs.last() else { panic!("{evs:?}") };
        assert!(msg.contains(&bad_name), "{msg}");
    }
    let e = blocking(&LoadSource::Stack(stack), &opts(1)).unwrap_err();
    assert!(e.to_string().contains(&bad_name), "{e}");
}

#[test]
fn truncated_slice_fails_cleanly() {
    let d = tempfile::tempdir().unwrap();
    let stack = write_stack(d.path(), &phantom_vol(32, 32, 10));
    let f = &stack.files[4];
    let len = std::fs::metadata(f).unwrap().len();
    std::fs::OpenOptions::new().write(true).open(f).unwrap().set_len(len / 2).unwrap();
    let e = blocking(&LoadSource::Stack(stack), &opts(1)).unwrap_err();
    assert!(e.to_string().contains("s_rec0004"), "{e}");
}

#[test]
fn missing_folder_fails() {
    let d = tempfile::tempdir().unwrap();
    let h = start_load(LoadSource::Path(d.path().join("nope")), opts(1), None);
    let evs = collect(&h);
    assert!(matches!(evs.as_slice(), [LoadEvent::Failed(m)] if m.contains("nope")), "{evs:?}");
    // Folder without any slices.
    let e = blocking(&LoadSource::Path(d.path().to_path_buf()), &opts(1)).unwrap_err();
    assert!(!e.to_string().is_empty());
}

#[test]
fn second_load_hits_the_cache() {
    let d = tempfile::tempdir().unwrap();
    let cd = tempfile::tempdir().unwrap();
    let ph = phantom_vol(40, 30, 20);
    write_stack(d.path(), &ph);
    let cache = Arc::new(rvox_cache::Cache::new(cd.path().to_path_buf(), 1 << 30).unwrap());
    let o = LoadOptions { decimation: Decimation::Fixed(2), preview: true, preview_max_dim: 8, use_cache: true, threads: 2, ..Default::default() };

    let h = start_load(LoadSource::Path(d.path().to_path_buf()), o.clone(), Some(cache.clone()));
    let first = collect(&h);
    let LoadEvent::Finished(a) = first.last().unwrap() else { panic!("{first:?}") };
    assert!(!a.stats.from_cache);
    // Finished comes first; the cache entry follows in the background.
    let t = Instant::now();
    while cache.entries().unwrap().is_empty() && t.elapsed().as_secs() < 20 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(cache.entries().unwrap().len(), 1);

    let h = start_load(LoadSource::Path(d.path().to_path_buf()), o.clone(), Some(cache.clone()));
    let second = collect(&h);
    assert!(matches!(second.as_slice(), [LoadEvent::Started(i), LoadEvent::Finished(_)] if i.from_cache), "{second:?}");
    let LoadEvent::Finished(b) = second.last().unwrap() else { unreachable!() };
    assert!(b.stats.from_cache && b.volume.is_mapped());
    assert_eq!(b.volume.dims(), a.volume.dims());
    assert_eq!(b.volume.as_bytes(), a.volume.as_bytes());
    assert_eq!(b.histogram, a.histogram);
    assert_eq!(b.volume.spacing_um(), a.volume.spacing_um());
    assert_eq!(b.volume.meta, a.volume.meta);

    // Same through load_blocking; different options (step) miss.
    let (c, p) = tok();
    let l = load_blocking(&LoadSource::Path(d.path().to_path_buf()), &o, Some(&cache), &c, &p, &mut |_, _| {}).unwrap();
    assert!(l.stats.from_cache);
    let o3 = LoadOptions { decimation: Decimation::Fixed(3), ..o };
    let l = load_blocking(&LoadSource::Path(d.path().to_path_buf()), &o3, Some(&cache), &c, &p, &mut |_, _| {}).unwrap();
    assert!(!l.stats.from_cache);
    assert_eq!(cache.entries().unwrap().len(), 2);
}

#[test]
fn use_cache_false_ignores_the_cache() {
    let d = tempfile::tempdir().unwrap();
    let cd = tempfile::tempdir().unwrap();
    write_stack(d.path(), &phantom_vol(16, 16, 8));
    let cache = rvox_cache::Cache::new(cd.path().to_path_buf(), 1 << 30).unwrap();
    let (c, p) = tok();
    let l = load_blocking(&LoadSource::Path(d.path().to_path_buf()), &opts(1), Some(&cache), &c, &p, &mut |_, _| {}).unwrap();
    assert!(!l.stats.from_cache);
    assert!(cache.entries().unwrap().is_empty());
}

#[test]
fn single_file_nrrd() {
    let d = tempfile::tempdir().unwrap();
    let ph = phantom_vol(24, 20, 16);
    let p = d.path().join("scan.nrrd");
    rvox_formats::write_nrrd(&p, &ph).unwrap();
    let h = start_load(LoadSource::Path(p.clone()), opts(1), None);
    let evs = collect(&h);
    assert!(matches!(evs.as_slice(), [LoadEvent::Started(i), LoadEvent::Finished(_)] if i.stack.is_none()), "{evs:?}");
    let LoadEvent::Finished(l) = evs.last().unwrap() else { unreachable!() };
    assert_eq!(l.volume.as_u8().unwrap(), ph.as_u8().unwrap());
    assert_eq!(l.histogram, rvox_proc::histogram(&l.volume));
    assert_eq!(l.volume.meta.name, "scan");

    // Memory budget forces decimation: box average, like rvox_proc::downsample.
    let mut o = opts(1);
    o.decimation = Decimation::Auto;
    o.max_bytes = (24 * 20 * 16) / 4;
    let l = blocking(&LoadSource::Path(p.clone()), &o).unwrap();
    let step = l.info.step;
    assert!(step >= 2);
    let want = rvox_proc::downsample(&ph, step, &CancelToken::new()).unwrap();
    assert_eq!(l.volume.dims(), want.dims());
    assert_eq!(l.volume.as_u8().unwrap(), want.as_u8().unwrap());
    assert_eq!(l.volume.spacing_um(), want.spacing_um());
    assert!(l.volume.byte_len() as u64 <= o.max_bytes);

    // ROI on a single file.
    let mut o = opts(1);
    o.roi = Some(Roi { x0: 2, y0: 2, z0: 2, x1: 10, y1: 12, z1: 9 });
    let l = blocking(&LoadSource::Path(p), &o).unwrap();
    assert_eq!(l.volume.dims(), Dims::new(8, 10, 7));
    assert_eq!(l.volume.get(0, 0, 0), ph.get(2, 2, 2));
}

#[test]
fn auto_step_follows_the_budget() {
    let d = tempfile::tempdir().unwrap();
    let stack = write_stack(d.path(), &phantom_vol(40, 40, 40));
    let o = LoadOptions { decimation: Decimation::Auto, max_bytes: 10_000, preview: false, use_cache: false, ..Default::default() };
    let l = blocking(&LoadSource::Stack(stack), &o).unwrap();
    assert_eq!(l.info.step, o.resolve_step(Dims::new(40, 40, 40), 1));
    assert_eq!(l.volume.dims(), l.info.target_dims);
    assert!(l.volume.byte_len() <= 10_000);
}

#[test]
fn bad_thread_count_and_empty_stack_do_not_panic() {
    let d = tempfile::tempdir().unwrap();
    let mut stack = write_stack(d.path(), &phantom_vol(16, 16, 4));
    let mut o = opts(1);
    o.threads = 0;
    assert!(blocking(&LoadSource::Stack(stack.clone()), &o).is_ok());
    stack.files.clear();
    assert!(blocking(&LoadSource::Stack(stack), &o).is_err());
}
