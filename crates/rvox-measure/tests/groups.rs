use rvox_core::phantom;
use rvox_measure::*;

fn frame(sp: [f64; 3]) -> VoxelFrame {
    VoxelFrame { spacing_um: sp, decimation: 1, roi_origin: [0; 3] }
}
fn near(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} vs {b}");
}
fn base(kind: Kind, axis: Axis, index: u32) -> Measurement {
    let f = frame([1.0; 3]);
    let slice = SliceRef { axis, index };
    Measurement {
        id: 0,
        label: String::new(),
        kind,
        slice,
        paths: vec![],
        closed: false,
        length_um: None,
        area_um2: None,
        pixels: None,
        mean: None,
        sd: None,
        min: None,
        max: None,
        angle_deg: None,
        anchor: f.position(slice, SlicePoint::new(0.5, 0.5)),
        start: None,
        end: None,
    }
}
fn line(len: f64, label: &str) -> Measurement {
    let mut m = base(Kind::Line, Axis::Z, 0);
    m.length_um = Some(len);
    m.label = label.into();
    m
}
fn area(axis: Axis, index: u32, a: f64, label: &str) -> Measurement {
    let mut m = base(Kind::Polygon, axis, index);
    m.area_um2 = Some(a);
    m.length_um = Some(999.0); // perimeter: must not count as length
    m.pixels = Some(a as u64);
    m.mean = Some(10.0);
    m.label = label.into();
    m
}
fn list_of(ms: Vec<Measurement>) -> MeasureList {
    let mut l = MeasureList::new();
    for m in ms {
        l.push(m);
    }
    l
}
fn vol(ms: Vec<Measurement>, sp: [f64; 3]) -> LabelSummary {
    summarize(&list_of(ms), &frame(sp)).remove(0)
}

#[test]
fn mixed_list_sums_and_order() {
    let mut a1 = area(Axis::Z, 3, 100.0, "liver");
    a1.mean = Some(10.0);
    a1.pixels = Some(100);
    let mut a2 = area(Axis::Z, 4, 300.0, "Liver");
    a2.mean = Some(50.0);
    a2.pixels = Some(300);
    let l = list_of(vec![
        line(5.0, "femur"),
        a1,
        line(7.0, ""),
        line(2.0, "femur"),
        a2,
        area(Axis::Z, 9, 40.0, ""),
        line(1.5, "femur"),
    ]);
    let s = summarize(&l, &frame([1.0; 3]));
    assert_eq!(s.len(), 3);
    assert_eq!((s[0].label.as_str(), s[1].label.as_str(), s[2].label.as_str()), ("femur", "liver", ""));
    assert_eq!(s[0].ids, [1, 4, 7]);
    assert_eq!(s[1].ids, [2, 5]);
    assert_eq!(s[2].ids, [3, 6]);
    assert_eq!((s[0].color, s[1].color, s[2].color), (Some(0), Some(1), None));
    // femur: lines only
    near(s[0].total_length_um.unwrap(), 8.5, 1e-12);
    assert!(s[0].total_area_um2.is_none() && s[0].mean.is_none() && s[0].volume_um3.is_none());
    assert_eq!(s[0].pixels, 0);
    assert_eq!(s[0].volume_slices, 0);
    // liver: areas only, perimeters ignored, pixel weighted mean (10*100 + 50*300)/400 = 40
    assert!(s[1].total_length_um.is_none());
    near(s[1].total_area_um2.unwrap(), 400.0, 1e-12);
    assert_eq!(s[1].pixels, 400);
    near(s[1].mean.unwrap(), 40.0, 1e-12);
    // unlabelled: one line and one area
    near(s[2].total_length_um.unwrap(), 7.0, 1e-12);
    near(s[2].total_area_um2.unwrap(), 40.0, 1e-12);
    assert!(s[2].volume_um3.is_none());
    // no unlabelled entry without unlabelled measurements; empty list gives nothing
    let l = list_of(vec![line(1.0, "a")]);
    assert_eq!(summarize(&l, &frame([1.0; 3])).len(), 1);
    assert!(summarize(&MeasureList::new(), &frame([1.0; 3])).is_empty());
}

#[test]
fn non_finite_members_are_skipped() {
    let mut bad = area(Axis::Z, 1, f64::NAN, "x");
    bad.mean = Some(f64::NAN);
    let s = vol(vec![bad, area(Axis::Z, 2, 10.0, "x"), line(f64::INFINITY, "x"), line(2.0, "x")], [1.0; 3]);
    near(s.total_area_um2.unwrap(), 10.0, 1e-12);
    near(s.total_length_um.unwrap(), 2.0, 1e-12);
    near(s.mean.unwrap(), 10.0, 1e-12);
    assert!(s.volume_um3.is_none(), "only one finite slice");
    let s = vol(vec![area(Axis::Z, 1, f64::NAN, "x")], [1.0; 3]);
    assert!(s.total_area_um2.is_none() && s.mean.is_none());
}

#[test]
fn volume_full_run_equals_sum_times_thickness() {
    let ms: Vec<_> = (10..15).map(|z| area(Axis::Z, z, 100.0 + z as f64 * 7.0, "o")).collect();
    let sum: f64 = (10..15).map(|z| 100.0 + z as f64 * 7.0).sum();
    let s = vol(ms, [2.0, 2.0, 3.0]);
    near(s.volume_um3.unwrap(), sum * 3.0, 1e-9);
    assert_eq!((s.volume_axis, s.volume_slices), (Some(Axis::Z), 5));
}

#[test]
fn volume_sparse_slices_trapezoids() {
    // z = 0, 4, 10 with A = 10, 30, 20, t = 2:
    // (10+30)/2*4*2 + (30+20)/2*6*2 + (10+20)/2*2 = 160 + 300 + 30 = 490
    let s = vol(vec![area(Axis::Z, 0, 10.0, "o"), area(Axis::Z, 10, 20.0, "o"), area(Axis::Z, 4, 30.0, "o")], [1.0, 1.0, 2.0]);
    near(s.volume_um3.unwrap(), 490.0, 1e-9);
    assert_eq!(s.volume_slices, 3);
}

#[test]
fn volume_same_slice_areas_add() {
    // slice 5: 10 + 5 = 15, slice 7: 20, t = 1: (15+20)/2*2 + (15+20)/2 = 35 + 17.5
    let s = vol(vec![area(Axis::Z, 5, 10.0, "o"), area(Axis::Z, 5, 5.0, "o"), area(Axis::Z, 7, 20.0, "o")], [1.0; 3]);
    near(s.volume_um3.unwrap(), 52.5, 1e-9);
    assert_eq!(s.volume_slices, 2);
    near(s.total_area_um2.unwrap(), 35.0, 1e-9);
}

#[test]
fn volume_picks_plane_with_most_slices() {
    let ms = vec![
        area(Axis::Z, 0, 10.0, "o"),
        area(Axis::Z, 1, 10.0, "o"),
        area(Axis::X, 0, 4.0, "o"),
        area(Axis::X, 1, 4.0, "o"),
        area(Axis::X, 2, 4.0, "o"),
    ];
    let s = vol(ms, [1.0, 1.0, 1.0]);
    assert_eq!((s.volume_axis, s.volume_slices), (Some(Axis::X), 3));
    near(s.volume_um3.unwrap(), 12.0, 1e-9);
    // tie: Z wins over Y and X
    let ms = vec![area(Axis::X, 0, 1.0, "o"), area(Axis::X, 1, 1.0, "o"), area(Axis::Y, 0, 1.0, "o"), area(Axis::Y, 1, 1.0, "o"), area(Axis::Z, 0, 2.0, "o"), area(Axis::Z, 1, 2.0, "o")];
    assert_eq!(vol(ms, [1.0; 3]).volume_axis, Some(Axis::Z));
    let ms = vec![area(Axis::X, 0, 1.0, "o"), area(Axis::X, 1, 1.0, "o"), area(Axis::Y, 0, 1.0, "o"), area(Axis::Y, 1, 1.0, "o")];
    assert_eq!(vol(ms, [1.0; 3]).volume_axis, Some(Axis::Y));
}

#[test]
fn volume_single_slice_is_none() {
    let s = vol(vec![area(Axis::Z, 3, 10.0, "o"), area(Axis::Z, 3, 10.0, "o"), area(Axis::X, 1, 5.0, "o")], [1.0; 3]);
    assert_eq!((s.volume_um3, s.volume_axis, s.volume_slices), (None, None, 0));
}

#[test]
fn volume_uses_thickness_of_integration_axis() {
    let ms = |axis| vec![area(axis, 0, 10.0, "o"), area(axis, 1, 10.0, "o")];
    let sp = [1.0, 5.0, 7.0];
    near(vol(ms(Axis::X), sp).volume_um3.unwrap(), 20.0 * 1.0, 1e-9);
    near(vol(ms(Axis::Y), sp).volume_um3.unwrap(), 20.0 * 5.0, 1e-9);
    near(vol(ms(Axis::Z), sp).volume_um3.unwrap(), 20.0 * 7.0, 1e-9);
}

fn ball_volume(step: usize) -> (f64, usize) {
    let v = phantom::cube(128);
    let o = MeasureOptions::default();
    let seed = SlicePoint::new(0.74 * 128.0, 64.0);
    let mut l = MeasureList::new();
    let mut k = 0;
    for zi in 0..128u32 {
        let slice = SliceRef { axis: Axis::Z, index: zi };
        let hit = probe(&v, slice, seed).is_some_and(|p| p.value == 250);
        if !hit {
            continue;
        }
        if k % step == 0 {
            let m = measure(&v, slice, &Draft::Wand { seed }, &o).unwrap();
            let id = l.push(m);
            l.set_label(id, "ball");
        }
        k += 1;
    }
    let s = summarize(&l, &VoxelFrame::from_volume(&v));
    assert_eq!(s.len(), 1);
    (s[0].volume_um3.unwrap(), s[0].volume_slices)
}

#[test]
fn sphere_volume_from_real_wand() {
    let truth = 4.0 / 3.0 * std::f64::consts::PI * 115.2f64.powi(3);
    let (v1, n1) = ball_volume(1);
    let (v4, n4) = ball_volume(4);
    let (e1, e4) = ((v1 - truth) / truth, (v4 - truth) / truth);
    eprintln!("sphere truth {truth:.4e}; all slices ({n1}): {v1:.4e} err {:.2}%; every 4th ({n4}): {v4:.4e} err {:.2}%", e1 * 100.0, e4 * 100.0);
    assert!(n1 >= 20 && n4 >= 5 && n4 < n1);
    assert!(e1.abs() < 0.05, "all slices: {e1}");
    assert!(e4.abs() < 0.10, "every 4th: {e4}");
}

fn sample_groups() -> Vec<LabelSummary> {
    let ms = vec![
        line(5.0, "a, \"b\""),
        area(Axis::Z, 1, 10.0, "a, \"b\""),
        area(Axis::Z, 2, 10.0, "a, \"b\""),
        line(2.5, ""),
        area(Axis::Z, 4, 1.0, "plain"),
    ];
    summarize(&list_of(ms), &frame([1.0; 3]))
}

#[test]
fn csv_export_shape_and_values() {
    let g = sample_groups();
    let csv = groups_to_csv(&g);
    let rows: Vec<&str> = csv.lines().collect();
    assert_eq!(rows[0], "label,count,ids,total_length_um,total_area_um2,pixels,mean,volume_um3,volume_plane,volume_slices");
    assert_eq!(rows.len(), 4);
    assert!(rows[1].starts_with("\"a, \"\"b\"\"\",3,1 2 3,5,20,20,10,20,XY,2"), "{}", rows[1]);
    // plain: one area, no volume -> empty cells
    assert_eq!(rows[2], "plain,1,5,,1,1,10,,,");
    assert_eq!(rows[3], "(no label),1,4,2.5,,0,,,,");
    let tsv = groups_to_tsv(&g);
    for r in tsv.lines() {
        assert_eq!(r.split('\t').count(), 10, "{r}");
    }
    let first: Vec<&str> = tsv.lines().nth(1).unwrap().split('\t').collect();
    assert_eq!(first[0], "a, \"b\"");
    assert_eq!(first[1], "3");
    assert_eq!(first[7].parse::<f64>().unwrap(), 20.0);
    // header only for nothing
    assert_eq!(groups_to_csv(&[]).lines().count(), 1);
    assert_eq!(groups_to_tsv(&[]).lines().count(), 1);
}

#[test]
fn tabs_and_newlines_in_labels_are_flattened_in_tsv() {
    let mut g = sample_groups();
    g[1].label = "x\ty\nz".into();
    let tsv = groups_to_tsv(&g);
    assert!(tsv.lines().all(|r| r.split('\t').count() == 10));
    assert!(tsv.contains("x y z\t"));
    let csv = groups_to_csv(&g);
    assert!(csv.contains("\"x\ty\nz\""));
}

#[test]
fn save_groups_csv_writes_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("g.csv");
    let g = sample_groups();
    save_groups_csv(&p, &g).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), groups_to_csv(&g));
    assert!(save_groups_csv(dir.path().join("nope/g.csv"), &g).is_err());
}

#[test]
fn volume_formatting_and_group_line() {
    assert_eq!(format_volume(0.0), "0 \u{b5}m\u{b3}");
    assert_eq!(format_volume(12.3456), "12.35 \u{b5}m\u{b3}");
    assert_eq!(format_volume(999_999.0), "999999 \u{b5}m\u{b3}");
    assert_eq!(format_volume(6.4e6), "0.0064 mm\u{b3}");
    assert_eq!(format_volume(3.537e6), "0.003537 mm\u{b3}");
    assert_eq!(format_volume(999_999_999.0), "1 mm\u{b3}");
    assert_eq!(format_volume(1.0e9), "1 mm\u{b3}");
    assert_eq!(format_volume(2.5e9), "2.5 mm\u{b3}");
    assert_eq!(format_volume(1.23456e10), "12.35 mm\u{b3}");
    assert_eq!(format_volume(f64::NAN), "n/a");
    let g = sample_groups();
    let l = group_summary_line(&g[0]);
    assert!(l.starts_with("3 measurements") && l.contains("volume 20 \u{b5}m\u{b3} (2 slices XY)"), "{l}");
    assert!(group_summary_line(&g[2]).starts_with("1 measurement  length"));
}
