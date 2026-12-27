//! The reduced copy of a scan (`examples/reduce_scan.rs`), on synthetic data.

#[path = "../examples/reduce_scan.rs"]
#[allow(dead_code)]
mod reduce_scan;

use reduce_scan::{parse, reduce, run};
use rvox_core::{CancelToken, Decimation, Dims, LoadOptions, Progress, Volume};
use rvox_loader::{LoadSource, load_blocking};

const SECRET: &str = "private-name";

fn args(a: &[&str]) -> anyhow::Result<reduce_scan::Reduce> {
    parse(a.iter().map(|s| s.to_string()))
}

#[test]
fn a_copy_keeps_the_voxel_size_and_drops_the_names() {
    let tmp = tempfile::tempdir().unwrap();
    let scan = tmp.path().join(SECRET);
    let v = rvox_core::phantom::cube(32);
    rvox_formats::write_bmp_stack(&scan, &format!("{SECRET}_rec"), &v, &CancelToken::new(), &Progress::default()).unwrap();
    let log = format!("[Acquisition]\nData Directory={SECRET}\nUser Name={SECRET}\n[Reconstruction]\nPixel Size (um)=5.0\n");
    std::fs::write(scan.join(format!("{SECRET}_rec.log")), log).unwrap();
    let before = std::fs::read_dir(&scan).unwrap().count();

    for (out, crop) in [("specimen_01", "0,8,0,8,0,8"), ("specimen_02.nrrd", "1,7,0,8,2,8")] {
        let out = tmp.path().join(out);
        let r = args(&[scan.to_str().unwrap(), out.to_str().unwrap(), "--step", "2", "--average", "2", "--crop", crop]).unwrap();
        let copy = run(&r).unwrap();
        // The program opens the copy: same voxels, voxel size 5 x 2 x 2, the new name only.
        let opts = LoadOptions { decimation: Decimation::Fixed(1), use_cache: false, ..Default::default() };
        let back = load_blocking(&LoadSource::Path(out.clone()), &opts, None, &CancelToken::new(), &Progress::default(), &mut |_, _| {}).unwrap();
        assert_eq!(back.volume.dims(), copy.dims());
        assert_eq!(back.volume.as_bytes(), copy.as_bytes());
        assert!((back.volume.spacing_um()[0] - 20.0).abs() < 1e-6, "{:?}", back.volume.spacing_um());
        assert!(back.info.name.starts_with("specimen_0"), "{}", back.info.name);
        let files = if out.is_dir() { std::fs::read_dir(&out).unwrap().map(|f| f.unwrap().path()).collect() } else { vec![out.clone()] };
        for f in files {
            assert!(!f.file_name().unwrap().to_string_lossy().contains(SECRET));
            let bytes = std::fs::read(&f).unwrap();
            assert!(!bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()), "{} holds the old name", f.display());
        }
        // A copy is never written over something.
        assert!(run(&r).is_err());
    }
    assert_eq!(std::fs::read_dir(&scan).unwrap().count(), before, "the scan folder is not changed");
}

#[test]
fn averages_crops_and_stretches() {
    // Blocks of 2 x 2 x 2 with the values 10 and 20 give 15; the odd last column has one voxel in x.
    let d = Dims::new(5, 2, 2);
    let data = (0..d.voxels()).map(|i| if i % 5 == 4 { 40 } else if i % 5 % 2 == 0 { 10 } else { 20 }).collect();
    let v = Volume::from_u8(d, [3.0; 3], data).unwrap();
    let r = reduce(&v, 2, None, None).unwrap();
    assert_eq!((r.dims(), r.as_u8().unwrap()), (Dims::new(3, 1, 1), &[15u8, 15, 40][..]));
    assert_eq!(r.spacing_um(), [6.0; 3]);
    // The grey values 10..30 go to 0..255; 40 is cut off.
    let r = reduce(&v, 2, Some([1, 3, 0, 1, 0, 1]), Some([10.0, 30.0])).unwrap();
    assert_eq!(r.as_u8().unwrap(), &[64, 255]);
    assert!(reduce(&v, 2, Some([0, 4, 0, 1, 0, 1]), None).is_err(), "crop outside");
    // 16-bit scans become 8-bit.
    let v = Volume::from_u16(Dims::new(2, 1, 1), [1.0; 3], vec![0, 65535]).unwrap();
    assert_eq!(reduce(&v, 1, None, None).unwrap().as_u8().unwrap(), &[0, 255]);
}

#[test]
fn the_command_line_is_checked() {
    let r = args(&["a", "b", "--grey", "0,85.5", "--threads", "2", "--use-cache"]).unwrap();
    assert_eq!((r.grey, r.threads, r.use_cache, r.step), (Some([0.0, 85.5]), 2, true, 1));
    for bad in [&["a"][..], &["a", "b", "--grey", "1"], &["a", "b", "--step", "0"], &["a", "b", "--nope"], &["a", "b", "--crop"]] {
        assert!(args(bad).is_err(), "{bad:?}");
    }
}
