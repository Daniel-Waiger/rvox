//! Sample data for the gallery and the smoke tests: the example values of the mock-up.
//! Nothing here is measured.

use rvox_core::{BorderNote, ObjectState, resolution_check};
use rvox_stats::{Group, compare, dot_layout, nice_axis, pairwise, pairwise_notes, summarize};
use rvox_ui_analysis::*;

pub const COLORS: [[u8; 3]; 3] = [[0x33, 0x8c, 0xed], [0xe7, 0x66, 0x24], [0x00, 0xa8, 0x88]];
pub const LEVELS: [&str; 3] = ["A", "B", "C"];
const COUNTS: [u32; 12] = [214, 188, 243, 201, 96, 131, 88, 117, 12, 31, 8, 19];

pub fn name(i: usize) -> String {
    format!("specimen_{:02}", i + 1)
}

fn result(i: usize) -> ResultMark {
    match i {
        7 => ResultMark::Running { percent: Some(62) },
        8.. => ResultMark::Older,
        _ => ResultMark::Current,
    }
}

fn review(i: usize) -> ReviewMark {
    match i {
        0..3 => ReviewMark::Done,
        3 => ReviewMark::InProgress { left: 12 },
        _ => ReviewMark::None,
    }
}

pub fn tree() -> ProjectTreeView {
    let groups = (0..3)
        .map(|g| TreeGroupView {
            level: format!("Group {}", LEVELS[g]),
            color: COLORS[g],
            scans: (g * 4..g * 4 + 4)
                .map(|i| TreeScanView { id: format!("s{i}"), name: name(i), has_labels: matches!(i, 0 | 2 | 4 | 8), result: result(i), review: review(i), draft: i == 2 })
                .collect(),
        })
        .collect();
    ProjectTreeView { name: "study_01.rvoxproj".into(), groups, blind: false }
}

pub fn scans() -> ScanTableView {
    let factors = vec![FactorView { name: "Group".into(), levels: (0..3).map(|g| LevelView { name: LEVELS[g].into(), color: COLORS[g] }).collect() }];
    let rows = (0..12)
        .map(|i| ScanRowView {
            id: format!("s{i}"),
            name: name(i),
            levels: vec![LEVELS[i / 4].into()],
            voxel_um: 2.5,
            resolution: Some(resolution_check(25.0, if i == 9 { 7.0 } else { 2.5 }, 1)),
            has_labels: matches!(i, 0 | 2 | 4 | 8),
            labels_note: match i {
                0 => "5 slices".into(),
                2 => "2 slices".into(),
                _ => String::new(),
            },
            result: result(i),
            result_note: if i >= 8 { "v2".into() } else { "v3".into() },
            changed: (i >= 8).then(|| (0.031, "Background to Particle 2 %".into())),
            count: Some(COUNTS[i]),
            draft: (i == 2).then(|| COUNTS[i] + 3),
            review: review(i),
            source: if i == 9 { SourceMark::Moved } else { SourceMark::Found },
            grey: match i {
                9 => GreyMark::NotChecked,
                10 => GreyMark::Differs { short: "35 %".into(), words: "Grey values differ.".into() },
                _ => GreyMark::Same("2 %".into()),
            },
        })
        .collect();
    ScanTableView { factors, rows, blind: false, running: false, counted: "Counted class of these results: particle.".into() }
}

pub fn new_project() -> NewProjectView {
    NewProjectView {
        scans: (0..12).map(|i| NewScanView { name: name(i), voxel_um: 2.5, dims: [2016, 2016, 878], bytes_per_voxel: 1 }).collect(),
        error: None,
    }
}

pub fn new_project_state() -> NewProjectState {
    NewProjectState { name: "study_01".into(), folder: "projects/study_01.rvoxproj".into(), diameter_um: 25.0, planned: "3, 3".into() }
}

pub fn classifier() -> ClassifierView {
    let class = |name: &str, color, voxels| ClassView { name: name.into(), color, voxels };
    ClassifierView {
        classes: vec![
            class("Particle", [0xff, 0xb0, 0x20], 1840),
            class("Specimen", [0x33, 0x8c, 0xed], 6210),
            class("Air", [0x90, 0x90, 0x90], 9360),
            class("Debris", [0xc0, 0x60, 0xd0], 320),
        ],
        can_undo: true,
        can_redo: false,
    }
}

pub fn classifier_state() -> ClassifierState {
    ClassifierState { name: "particle-pixel".into(), ..Default::default() }
}

pub fn features_state() -> FeaturesState {
    FeaturesState::new(2.5)
}

pub fn training() -> TrainingView {
    TrainingView {
        trained: true,
        voxels: 17730,
        scans: 4,
        seconds: 0.4,
        groups: LEVELS.iter().map(|l| GroupCoverView { name: (*l).into(), covered: *l != "C" }).collect(),
        oob_accuracy: Some(0.962),
        weakest_class: Some("Debris, confused with Particle".into()),
        device: "Graphics card (example), Vulkan".into(),
        slice_ms: Some(38.0),
        next_version: 4,
        run: Some(RunView { label: "Predicting specimen_03, tile 31 of 50".into(), fraction: Some(0.62) }),
        message: None,
        ..Default::default()
    }
}

pub fn pick() -> PickView {
    PickView { have_scan: true, picks: 46, found: 155, can_undo: true, value_max: 255, run: None }
}

pub fn pick_state() -> PickState {
    PickState { tool: PickTool::Spray, brush_um: 230.0, ..Default::default() }
}

pub fn count() -> CountView {
    // Diameters 14 to 70 µm in steps of 4 µm.
    let counts = [2, 5, 9, 22, 46, 61, 38, 12, 4, 2, 1, 3, 2, 1];
    CountView {
        scan: "specimen_04".into(),
        count: Some(201),
        picked: 46,
        found: 155,
        clumps: 9,
        in_clumps: 37,
        rejected: 58,
        to_review: 12,
        histogram: counts.iter().enumerate().map(|(i, &c)| Bin { lo: 14.0 + 4.0 * i as f64, hi: 18.0 + 4.0 * i as f64, count: c }).collect(),
        sphericity: (0..10).map(|i| Bin { lo: f64::from(i) / 10.0, hi: f64::from(i + 1) / 10.0, count: counts[i as usize] }).collect(),
        elongation: (0..10).map(|i| Bin { lo: 1.0 + 0.3 * f64::from(i), hi: 1.3 + 0.3 * f64::from(i), count: counts[13 - i as usize] }).collect(),
        longest: 5.5,
        out_round: 4,
        out_long: 7,
        shape_start: (0.6, 2.5),
        surface: SurfaceView { why_not: None, note: "The rule leaves out 3 objects (red in the views).".into(), start_um: 30.0 },
        tiling_line: "8 blocks with overlap; 14 objects near a border, none in pieces.".into(),
        has_classifier_result: true,
        classifier_line: "Counts with the classifier demo v2.".into(),
        classes: vec!["background".into(), "particle".into()],
        class: Some(1),
        from_mask: false, mask_line: "The count goes only inside the mask: Otsu, above.".into(), class_warning: String::new(),
        clump_rule: Some(true),
        accent: egui::Color32::from_rgb(160, 200, 175),
        save_blocked: None,
        volume_blocked: None,
        volume_run: None,
        draft: Some(DraftView { line: "Draft, not saved.".into(), load: false, discard: true, needs_decision: false }),
        run: None,
    }
}

pub fn count_state() -> CountState {
    CountState { min_um: 26.0, max_um: 50.0, ..Default::default() }
}

pub fn review_view() -> ReviewView {
    let item = |id, class: &str, d, c, n, border| ReviewItem { id, class: class.into(), diameter_um: d, confidence: c, count: n, border };
    ReviewView {
        queue: vec![
            item(118, "clump", 44.9, 0.41, 5, BorderNote::NearBorder),
            item(121, "clump", 40.2, 0.44, 4, BorderNote::Inside),
            item(302, "elongated", 9.2, 0.48, 1, BorderNote::Inside),
            item(307, "particle", 25.3, 0.51, 1, BorderNote::Reprocessed),
            item(311, "particle", 24.1, 0.55, 1, BorderNote::Inside),
            item(402, "clump", 120.5, 0.56, 30, BorderNote::Piece),
            item(415, "particle", 23.0, 0.58, 1, BorderNote::Inside),
            item(420, "particle", 26.7, 0.62, 1, BorderNote::Inside),
        ],
        checked: None,
    }
}

pub fn objects() -> Vec<ObjectRow> {
    let row = |id, class: &str, color, d: f64, s, region: &str, c, state, count| ObjectRow {
        id,
        class: class.into(),
        color,
        diameter_um: d,
        volume_um3: std::f64::consts::PI / 6.0 * d * d * d,
        sphericity: s,
        count,
        region: region.into(),
        confidence: c,
        state,
    };
    let amber = [0xff, 0xb0, 0x20];
    let red = [0xd0, 0x50, 0x50];
    let grey = [0x80, 0x80, 0x80];
    vec![
        row(204, "particle", amber, 24.8, 0.94, "Region 2", 0.97, ObjectState::Picked, 1),
        row(205, "particle", amber, 26.1, 0.92, "Region 2", 0.95, ObjectState::Picked, 1),
        row(231, "particle", amber, 23.4, 0.93, "Region 3", 0.91, ObjectState::Found, 1),
        row(118, "clump", red, 44.9, 0.71, "Region 2", 0.66, ObjectState::NeedsReview, 5),
        row(302, "elongated", grey, 9.2, 0.31, "Region 4", 0.88, ObjectState::Rejected, 1),
        row(307, "particle", amber, 25.3, 0.90, "", 0.62, ObjectState::Accepted, 1),
    ]
}

/// A comparison of the three groups made with the statistics crate, as the program does it.
pub fn comparison() -> CompareView {
    let groups: Vec<Group> = (0..3).map(|g| Group { name: format!("Group {}", LEVELS[g]), values: (g * 4..g * 4 + 4).map(|i| f64::from(COUNTS[i])).collect() }).collect();
    let points = (0..12)
        .map(|i| {
            let stale = i >= 7;
            ComparePointView {
                scan: format!("s{i}"),
                name: name(i),
                group: i / 4,
                value: f64::from(COUNTS[i]),
                stale,
                reviewed: i < 3,
                note: if stale { "v2".into() } else { "v3".into() },
                picked: false,
            }
        })
        .collect();
    let axis = nice_axis(8.0, 243.0, 5, true);
    let dots = dot_layout(&groups, (axis.max - axis.min) * 0.04);
    CompareView {
        drafts: 1,
        measures: vec!["Particles".into(), "Particles per mm²".into(), "Mean particle diameter".into()],
        factors: vec!["Group".into()],
        sources: vec!["Classifier results only".into(), "Picked results only".into(), "Classifier, else picked (mixed)".into()],
        value_label: "Particles per specimen".into(),
        groups: (0..3).map(|g| CompareGroupView { name: format!("Group {}", LEVELS[g]), color: COLORS[g] }).collect(),
        points,
        summaries: summarize(&groups).unwrap_or_default(),
        test: compare(&groups).ok(),
        pairs: pairwise(&groups).unwrap_or_default(),
        pair_notes: pairwise_notes(&groups).unwrap_or_default(),
        axis,
        dots,
        missing: vec![("specimen_13".into(), "not counted yet".into())],
        stale: 5,
    }
}
