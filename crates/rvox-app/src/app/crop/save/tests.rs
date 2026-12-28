use super::*;
use rvox_core::{VolumeMeta, phantom};

const UM: f64 = 5.0;

fn region(name: &str, shape: CropShape, centre: [f64; 3], size: [f64; 3], angles_deg: [f64; 3]) -> CropRegion {
    CropRegion { name: name.into(), shape, centre_um: centre.map(|v| v * UM), size_um: size.map(|v| v * UM), angles_deg }
}

/// Every voxel has its own value (8 bit: nearly).
fn volume(voxel: VoxelType) -> Volume {
    let d = Dims::new(30, 24, 20);
    let v = match voxel {
        VoxelType::U8 => Volume::from_u8(d, [UM; 3], (0..d.voxels()).map(|i| (i * 13 % 251) as u8 + 1).collect()),
        VoxelType::U16 => Volume::from_u16(d, [UM; 3], (0..d.voxels()).map(|i| i as u16 * 4 + 1).collect()),
    };
    v.unwrap().with_meta(VolumeMeta { name: "sample_rec".into(), source: Some("some/folder".into()), decimation: 1, spacing_known: true, ..Default::default() })
}

fn spec(volume: Volume, regions: Vec<CropRegion>, folder: &Path) -> SaveSpec {
    SaveSpec { regions, volume, voxels: CutVoxels::Turned, full: None, folder: folder.into() }
}
fn run(spec: &SaveSpec) -> Vec<Saved> {
    let (saved, end) = save(spec, &CancelToken::new(), &Report::default());
    end.unwrap();
    saved
}
/// Open a scan as the program does, at the given step.
fn open(path: &Path, step: u32) -> Volume {
    let o = LoadOptions { decimation: Decimation::Fixed(step), preview: false, use_cache: false, ..Default::default() };
    rvox_loader::load_blocking(&LoadSource::Path(path.into()), &o, None, &CancelToken::new(), &Progress::default(), &mut |_, _| {}).unwrap().volume
}
fn entries(folder: &Path) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

#[test]
fn a_saved_box_opens_as_the_same_voxels() {
    for voxel in [VoxelType::U8, VoxelType::U16] {
        let dir = tempfile::tempdir().unwrap();
        let v = volume(voxel);
        let r = region("Left part", CropShape::Box, [12.0, 10.0, 9.0], [10.0, 8.0, 6.0], [0.0; 3]);
        let s = spec(v.clone(), vec![r], dir.path());
        let saved = run(&s).remove(0);
        assert_eq!((saved.name.as_str(), saved.dims, saved.scan.clone()), ("Left_part", Dims::new(10, 8, 6), dir.path().join("Left_part")));
        // Six slices, the log and the info file; no mark of an unfinished save.
        assert_eq!(entries(&saved.folder), 8);
        let back = open(&saved.scan, 1);
        let same = rvox_proc::crop(&v, Roi { x0: 7, y0: 6, z0: 6, x1: 17, y1: 14, z1: 12 }).unwrap();
        assert_eq!((back.dims(), back.voxel_type(), back.spacing_um(), back.meta.spacing_known), (same.dims(), voxel, [UM; 3], true));
        assert_eq!(back.as_bytes(), same.as_bytes(), "bit for bit");
        // The same name again gives another folder.
        assert_eq!(run(&s)[0].name, "Left_part-2");
    }
}

#[test]
fn the_info_file_repeats_the_crop_and_names_no_folder() {
    let dir = tempfile::tempdir().unwrap();
    let r = region("a", CropShape::Cylinder, [15.0, 12.0, 10.0], [8.0, 8.0, 14.0], [12.0, 34.5, -7.25]);
    let s = spec(volume(VoxelType::U8), vec![r.clone()], dir.path());
    let text = std::fs::read_to_string(run(&s)[0].folder.join(INFO_FILE)).unwrap();
    let i: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!((i["source_name"].as_str(), i["region"]["shape"].as_str()), (Some("sample_rec"), Some("Cylinder")));
    assert_eq!(i["size_voxels_xyz"], serde_json::json!([8, 8, 14]));
    assert!(i["voxels"].as_str().unwrap().contains("trilinear"));
    let numbers = |k: &str| -> [f64; 3] { serde_json::from_value(i["region"][k].clone()).unwrap() };
    assert_eq!((numbers("centre_um"), numbers("size_um"), numbers("angles_deg")), (r.centre_um, r.size_um, r.angles_deg));
    assert!(!text.contains("some/folder") && !text.contains(&*dir.path().file_name().unwrap().to_string_lossy()), "{text}");
}

#[test]
fn the_files_give_the_full_resolution() {
    for voxel in [VoxelType::U8, VoxelType::U16] {
        let dir = tempfile::tempdir().unwrap();
        let v = volume(voxel);
        let scan = dir.path().join("scan");
        rvox_formats::write_tiff_stack(&scan, "sample_rec", &v, &CancelToken::new(), &Progress::default()).unwrap();
        std::fs::write(scan.join("sample_rec.log"), format!("[Reconstruction]\nPixel Size (um)={UM}\n")).unwrap();
        let stack = rvox_dataset::open_stack(&scan).unwrap();
        let loaded = open(&scan, 2);
        assert_eq!((loaded.dims(), loaded.spacing_um()), (Dims::new(15, 12, 10), [2.0 * UM; 3]));
        let full = FullSource::of(&loaded, Some(&stack));
        assert!(full.is_some() && FullSource::of(&v, Some(&stack)).is_none() && FullSource::of(&loaded, None).is_none());
        let shapes = [
            region("upright", CropShape::Box, [12.0, 10.0, 4.0], [10.0, 8.0, 12.0], [0.0; 3]),
            region("round", CropShape::Cylinder, [12.0, 10.0, 9.0], [10.0, 8.0, 12.0], [0.0; 3]),
            region("turned", CropShape::Box, [14.0, 12.0, 9.0], [12.0, 7.0, 6.0], [20.0, -30.0, 40.0]),
            region("right angle", CropShape::Box, [14.0, 12.0, 9.0], [12.0, 7.0, 6.0], [0.0, 90.0, 0.0]),
        ];
        for voxels in [CutVoxels::Turned, CutVoxels::Original] {
            let s = SaveSpec { voxels, full: full.clone(), ..spec(loaded.clone(), shapes.to_vec(), dir.path()) };
            for (r, saved) in shapes.iter().zip(run(&s)) {
                // The same as a cut out of the scan at full resolution.
                let wanted = rvox_proc::cut_volume(&v, r, voxels, &CancelToken::new()).unwrap();
                let back = open(&saved.scan, 1);
                assert_eq!((back.dims(), back.spacing_um()), (wanted.dims(), [UM; 3]), "{}", r.name);
                assert_eq!(back.as_bytes(), wanted.as_bytes(), "{}", r.name);
            }
            // As loaded: half as many voxels, twice as large, the same place.
            let saved = run(&SaveSpec { full: None, ..s }).remove(0);
            let back = open(&saved.scan, 1);
            assert_eq!((back.dims(), back.spacing_um()), (Dims::new(5, 4, 6), [2.0 * UM; 3]));
        }
    }
}

#[test]
fn cancel_and_errors_leave_no_folder() {
    let dir = tempfile::tempdir().unwrap();
    let r = region("a", CropShape::Box, [12.0, 10.0, 9.0], [10.0, 8.0, 6.0], [0.0; 3]);
    let s = spec(volume(VoxelType::U8), vec![r.clone(), CropRegion { name: "b".into(), ..r.clone() }], dir.path());
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(save(&s, &cancel, &Report::default()), (v, Err(Error::Cancelled)) if v.is_empty()));
    assert_eq!(entries(dir.path()), 0);

    // Cancelled in the middle: a thread waits for the first voxels of the second substack.
    let v = phantom::cube(160);
    let size = v.physical_size_um();
    let whole = CropRegion { name: "a".into(), shape: CropShape::Box, centre_um: size.map(|s| s / 2.0), size_um: size, angles_deg: [0.0, 0.0, 10.0] };
    let s = spec(v, vec![whole.clone(), CropRegion { name: "b".into(), ..whole }], dir.path());
    let (cancel, report) = (CancelToken::new(), Report::default());
    let (saved, end) = std::thread::scope(|scope| {
        let job = scope.spawn(|| save(&s, &cancel, &report));
        while !job.is_finished() && (report.cut.total() == 0 || report.cut.done() <= report.cut.total() / 2) {
            std::thread::yield_now();
        }
        cancel.cancel();
        job.join().unwrap()
    });
    assert!(matches!(end, Err(Error::Cancelled)));
    assert_eq!((saved.len(), entries(dir.path())), (1, 1), "the complete substack stays, the other is gone");

    // One region that cannot be cut: nothing is written at all.
    let dir = tempfile::tempdir().unwrap();
    let outside = region("far away", CropShape::Box, [-500.0, 0.0, 0.0], [4.0; 3], [0.0; 3]);
    let (saved, end) = save(&spec(volume(VoxelType::U8), vec![r, outside], dir.path()), &CancelToken::new(), &Report::default());
    assert!(saved.is_empty() && end.unwrap_err().to_string().contains("far away"));
    assert_eq!(entries(dir.path()), 0);
}

#[test]
fn voxels_with_three_edge_lengths_go_into_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let d = Dims::new(12, 10, 8);
    let v = Volume::from_u16(d, [1.0, 2.0, 3.0], (0..d.voxels()).map(|i| i as u16 * 50).collect()).unwrap();
    let r = CropRegion { name: "a".into(), shape: CropShape::Box, centre_um: [5.0, 10.0, 12.0], size_um: [6.0, 8.0, 12.0], angles_deg: [0.0; 3] };
    let saved = run(&spec(v.clone(), vec![r], dir.path())).remove(0);
    assert!(saved.scan.ends_with("a/a.nrrd"));
    let back = open(&saved.scan, 1);
    let same = rvox_proc::crop(&v, Roi { x0: 2, y0: 3, z0: 2, x1: 8, y1: 7, z1: 6 }).unwrap();
    assert_eq!((back.dims(), back.as_bytes()), (same.dims(), same.as_bytes()));
    assert!(back.spacing_um().iter().zip([1.0, 2.0, 3.0]).all(|(a, b)| (a - b).abs() < 1e-9));
}

#[test]
fn an_unknown_voxel_size_stays_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let mut v = volume(VoxelType::U8);
    v.meta.spacing_known = false;
    let r = region("a", CropShape::Box, [12.0, 10.0, 9.0], [10.0, 8.0, 6.0], [0.0; 3]);
    assert!(!open(&run(&spec(v, vec![r], dir.path()))[0].scan, 1).meta.spacing_known);
}

#[test]
fn folder_names() {
    assert_eq!(folder_name(" Region 1 "), "Region_1");
    assert_eq!(folder_name("a/b\\c:d."), "a_b_c_d_");
    assert_eq!((folder_name(""), folder_name("con"), folder_name("COM1"), folder_name("común")), ("region".into(), "con_".into(), "COM1_".into(), "común".into()));
    assert_eq!(folder_name(&"x".repeat(300)).len(), 60);
}

#[test]
fn memory_and_its_limit() {
    if cfg!(windows) {
        assert!(free_memory().is_some_and(|b| b > 1 << 20));
    }
    assert!(check_memory(700, Some(1000)).is_ok() && check_memory(900, None).is_ok());
    assert!(check_memory(900, Some(1000)).unwrap_err().to_string().contains("Keep the original voxels"));
}
