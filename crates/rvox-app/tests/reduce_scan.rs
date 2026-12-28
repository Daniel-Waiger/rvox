//! The reduced copy of a scan (`examples/reduce_scan.rs`), on synthetic data.

#[path = "../examples/reduce_scan.rs"]
#[allow(dead_code)]
mod reduce_scan;

use reduce_scan::{add_spheres, parse, reduce, run};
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
fn a_crop_reads_only_its_box_and_gives_the_same_voxels() {
    let tmp = tempfile::tempdir().unwrap();
    let scan = tmp.path().join("scan");
    rvox_formats::write_bmp_stack(&scan, "scan_rec", &rvox_core::phantom::cube(32), &CancelToken::new(), &Progress::default()).unwrap();
    // The same voxels as one file: this way reads all and crops after it.
    let file = tmp.path().join("scan.nrrd");
    rvox_formats::write_nrrd(&file, &rvox_core::phantom::cube(32)).unwrap();
    // A slice outside the box that cannot be read does no harm.
    std::fs::write(scan.join("scan_rec0002.bmp"), std::fs::read(scan.join("scan_rec0002.bmp")).unwrap()[..200].to_vec()).unwrap();
    for (n, reduced, crop) in [(0, ["1", "1"], "5,19,8,30,10,31"), (1, ["1", "2"], "2,9,4,15,5,16"), (2, ["2", "2"], "1,8,0,8,3,8")] {
        let make = |from: &std::path::Path, to: String| {
            let to = tmp.path().join(to);
            run(&args(&[from.to_str().unwrap(), to.to_str().unwrap(), "--step", reduced[0], "--average", reduced[1], "--crop", crop]).unwrap()).unwrap()
        };
        let a = make(&scan, format!("a{n}"));
        if reduced[0] == "1" {
            let b = make(&file, format!("b{n}"));
            assert_eq!((a.dims(), a.as_bytes()), (b.dims(), b.as_bytes()), "crop {crop}");
        }
    }
    let outside = args(&[scan.to_str().unwrap(), tmp.path().join("c").to_str().unwrap(), "--crop", "0,40,0,8,8,16"]).unwrap();
    assert!(run(&outside).is_err(), "a crop outside the scan is refused");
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
fn test_spheres_have_a_known_number() {
    // A specimen: a dim ball in air.
    let d = Dims::new(96, 96, 96);
    let mut data = vec![5u8; d.voxels()];
    for (i, v) in data.iter_mut().enumerate() {
        let p = [i % 96, i / 96 % 96, i / 9216].map(|a| a as f64 - 47.5);
        if p.iter().map(|a| a * a).sum::<f64>() < 900.0 {
            *v = 90;
        }
    }
    let v = Volume::from_u8(d, [10.0; 3], data).unwrap();
    let (out, centres) = add_spheres(&v, 12, 100.0, 220.0).unwrap();
    assert_eq!(centres.len(), 12);
    let dist = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
    let touching = (1..12).flat_map(|i| (0..i).map(move |j| (i, j))).filter(|&(i, j)| dist(centres[i], centres[j]) < 10.0).count();
    assert_eq!(touching, 2, "spheres 6 and 12 touch the one before");
    for c in &centres {
        assert!(out.get(c[0] as u32, c[1] as u32, c[2] as u32) > 190);
        let from_middle = dist(*c, [47.5; 3]);
        assert!((29.0..36.0).contains(&from_middle), "on the surface, not at {from_middle}");
    }
    assert_eq!(add_spheres(&v, 12, 100.0, 220.0).unwrap().0.as_bytes(), out.as_bytes(), "the same on every run");
    assert!(add_spheres(&v, 1, 900.0, 220.0).is_err());
}

#[test]
fn the_command_line_is_checked() {
    let r = args(&["a", "b", "--grey", "0,85.5", "--threads", "2", "--use-cache"]).unwrap();
    assert_eq!((r.grey, r.threads, r.use_cache, r.step), (Some([0.0, 85.5]), 2, true, 1));
    for bad in [&["a"][..], &["a", "b", "--grey", "1"], &["a", "b", "--step", "0"], &["a", "b", "--nope"], &["a", "b", "--crop"]] {
        assert!(args(bad).is_err(), "{bad:?}");
    }
}
