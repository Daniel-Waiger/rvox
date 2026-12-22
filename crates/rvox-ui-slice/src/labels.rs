//! Pure (egui-free apart from the `Color32` value type) logic of shared labels: colours,
//! name suggestions, merge targets, tick bookkeeping and the grouped-row model.

use egui::Color32;
use rvox_measure::{LabelSummary, MeasureList, Measurement, label_key};

/// Number of hand-picked colours before the palette cycles with a different brightness.
pub const PALETTE_LEN: usize = 14;

/// Colour of label colour slot `slot` (see `MeasureList::label_color`). At least 12 clearly
/// distinct hues that read on grey CT images and on the dark panel; beyond the first
/// [`PALETTE_LEN`] slots the palette cycles (slot `n` and `n + PALETTE_LEN` share a colour).
pub fn label_color32(slot: usize) -> Color32 {
    const P: [[u8; 3]; PALETTE_LEN] = [
        [255, 99, 71],   // tomato
        [255, 193, 7],   // amber
        [102, 205, 80],  // green
        [0, 200, 190],   // teal
        [66, 165, 245],  // blue
        [171, 130, 255], // violet
        [255, 105, 180], // pink
        [255, 140, 0],   // orange
        [200, 230, 60],  // lime
        [120, 220, 255], // sky
        [230, 120, 255], // orchid
        [210, 160, 110], // tan
        [255, 235, 140], // pale yellow
        [150, 255, 190], // mint
    ];
    let c = P[slot % PALETTE_LEN];
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Colour a measurement is drawn in: its label's colour, or `fallback` (the per-kind colour)
/// when it has no label.
pub fn measurement_color(list: &MeasureList, m: &Measurement, fallback: Color32) -> Color32 {
    match list.label_color(&m.label) {
        Some(slot) => label_color32(slot),
        None => fallback,
    }
}

/// Labels offered while typing: those containing `typed` (case-insensitive substring; all when
/// `typed` is blank). Each name is offered once; a label equal to the typed text comes first.
pub fn suggest_labels(labels: &[String], typed: &str) -> Vec<String> {
    let q = label_key(typed);
    let mut out: Vec<String> = Vec::new();
    for l in labels {
        let k = label_key(l);
        if k.is_empty() || !k.contains(&q) || out.iter().any(|o| label_key(o) == k) {
            continue;
        }
        out.push(l.clone());
    }
    if !q.is_empty()
        && let Some(i) = out.iter().position(|o| label_key(o) == q)
    {
        let exact = out.remove(i);
        out.insert(0, exact);
    }
    out
}

/// Labels a group can be merged into: every label except `this` (compared like `label_key`).
pub fn merge_targets(labels: &[String], this: &str) -> Vec<String> {
    let k = label_key(this);
    let mut out: Vec<String> = Vec::new();
    for l in labels {
        let lk = label_key(l);
        if !lk.is_empty() && lk != k && !out.iter().any(|o| label_key(o) == lk) {
            out.push(l.clone());
        }
    }
    out
}

/// Drop ticks of labels that no longer exist (compared like `label_key`) and duplicates.
pub fn prune_ticks(ticked: &mut Vec<String>, labels: &[String]) {
    let mut seen: Vec<String> = Vec::new();
    ticked.retain(|t| {
        let k = label_key(t);
        let keep = !k.is_empty() && labels.iter().any(|l| label_key(l) == k) && !seen.contains(&k);
        if keep {
            seen.push(k);
        }
        keep
    });
}

/// Tick or untick `label`.
pub fn set_tick(ticked: &mut Vec<String>, label: &str, on: bool) {
    let k = label_key(label);
    ticked.retain(|t| label_key(t) != k);
    if on && !k.is_empty() {
        ticked.push(label.to_string());
    }
}

/// Is `label` ticked?
pub fn is_ticked(ticked: &[String], label: &str) -> bool {
    let k = label_key(label);
    ticked.iter().any(|t| label_key(t) == k)
}

/// Target of a multi-merge: `chosen` when it is one of the ticked labels, else the first ticked.
pub fn merge_choice(ticked: &[String], chosen: &str) -> Option<String> {
    let k = label_key(chosen);
    ticked.iter().find(|t| label_key(t) == k).or_else(|| ticked.first()).cloned()
}

/// One block of the "By label" view.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupRow {
    /// Label; empty for the unlabelled group.
    pub label: String,
    /// Colour slot, `None` for the unlabelled group.
    pub color: Option<usize>,
    /// Member measurement ids, in list order.
    pub ids: Vec<u32>,
    /// Totals, when the application supplied summaries.
    pub summary: Option<LabelSummary>,
}

impl GroupRow {
    pub fn count(&self) -> usize {
        self.ids.len()
    }
    pub fn is_unlabelled(&self) -> bool {
        self.label.is_empty()
    }
    /// Heading shown for the group.
    pub fn title(&self) -> &str {
        if self.label.is_empty() { "(no label)" } else { &self.label }
    }
}

/// Groups of the "By label" view. With `summaries` they are used as given (empty groups dropped);
/// without, membership is built from `list`. The unlabelled group is always last.
pub fn group_rows(list: &MeasureList, summaries: &[LabelSummary]) -> Vec<GroupRow> {
    let mut rows: Vec<GroupRow> = if summaries.is_empty() {
        let mut rows: Vec<GroupRow> = list
            .labels()
            .into_iter()
            .map(|l| GroupRow { color: list.label_color(&l), ids: list.ids_with_label(&l), label: l, summary: None })
            .collect();
        let none: Vec<u32> = list.items.iter().filter(|m| label_key(&m.label).is_empty()).map(|m| m.id).collect();
        rows.push(GroupRow { label: String::new(), color: None, ids: none, summary: None });
        rows
    } else {
        summaries
            .iter()
            .map(|s| GroupRow { label: s.label.clone(), color: s.color, ids: s.ids.clone(), summary: Some(s.clone()) })
            .collect()
    };
    rows.retain(|r| !r.ids.is_empty());
    // Stable: the unlabelled group moves to the end, everything else keeps its order.
    rows.sort_by_key(|r| r.is_unlabelled());
    rows
}

/// Volume in micrometres cubed: um^3 below 1 mm^3, mm^3 from there.
pub fn format_volume_um3(um3: f64) -> String {
    if !um3.is_finite() {
        return "-".into();
    }
    if um3.abs() >= 1.0e6 {
        format!("{} mm\u{b3}", crate::format::sig_digits(um3 / 1.0e9, 4))
    } else {
        format!("{} \u{b5}m\u{b3}", crate::format::sig_digits(um3, 4))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_measure::{Kind, SlicePoint, SliceRef, VoxelFrame};
    use rvox_proc::Axis;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn meas() -> Measurement {
        let f = VoxelFrame { spacing_um: [1.0; 3], decimation: 1, roi_origin: [0; 3] };
        let slice = SliceRef { axis: Axis::Z, index: 0 };
        Measurement {
            id: 0,
            label: String::new(),
            kind: Kind::Line,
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

    #[test]
    fn palette_is_distinct_and_cycles() {
        const { assert!(PALETTE_LEN >= 12) };
        let cols: Vec<Color32> = (0..PALETTE_LEN).map(label_color32).collect();
        let mut min = f32::MAX;
        for i in 0..cols.len() {
            for j in i + 1..cols.len() {
                let d: f32 = (0..3).map(|k| (cols[i][k] as f32 - cols[j][k] as f32).powi(2)).sum::<f32>().sqrt();
                min = min.min(d);
            }
        }
        assert!(min >= 40.0, "closest pair only {min} apart");
        assert_eq!(label_color32(0), label_color32(PALETTE_LEN));
        assert_eq!(label_color32(3), label_color32(3 + 5 * PALETTE_LEN));
        let _ = label_color32(usize::MAX);
    }

    #[test]
    fn measurement_colour_follows_the_label() {
        let mut l = MeasureList::new();
        let a = l.push(meas());
        let b = l.push(meas());
        l.set_label(b, "femur");
        let fb = Color32::from_rgb(1, 2, 3);
        assert_eq!(measurement_color(&l, l.get(a).unwrap(), fb), fb);
        assert_eq!(measurement_color(&l, l.get(b).unwrap(), fb), label_color32(0));
    }

    #[test]
    fn suggestions_filter_case_insensitively() {
        let all = s(&["Left femur", "Tibia", "femur R", "Tibia"]);
        assert_eq!(suggest_labels(&all, ""), s(&["Left femur", "Tibia", "femur R"]));
        assert_eq!(suggest_labels(&all, "  "), s(&["Left femur", "Tibia", "femur R"]));
        assert_eq!(suggest_labels(&all, "FEM"), s(&["Left femur", "femur R"]));
        assert_eq!(suggest_labels(&all, "xyz"), Vec::<String>::new());
        // Exact match: offered once, first.
        assert_eq!(suggest_labels(&all, "tibia"), s(&["Tibia"]));
        assert_eq!(suggest_labels(&s(&["femur R", "femur"]), "femur"), s(&["femur", "femur R"]));
        assert!(suggest_labels(&[], "a").is_empty());
    }

    #[test]
    fn merge_targets_exclude_self() {
        let all = s(&["a", "B", "c"]);
        assert_eq!(merge_targets(&all, "b"), s(&["a", "c"]));
        assert_eq!(merge_targets(&all, "zzz"), all);
        assert!(merge_targets(&s(&["a"]), "A").is_empty());
        assert!(merge_targets(&[], "a").is_empty());
    }

    #[test]
    fn tick_bookkeeping() {
        let mut t = Vec::new();
        set_tick(&mut t, "a", true);
        set_tick(&mut t, "b", true);
        set_tick(&mut t, "A", true);
        assert_eq!(t, s(&["b", "A"]));
        assert!(is_ticked(&t, "a") && !is_ticked(&t, "c"));
        set_tick(&mut t, "b", false);
        assert_eq!(t, s(&["A"]));
        set_tick(&mut t, "", true);
        assert_eq!(t.len(), 1);
        // Labels vanish.
        let mut t = s(&["a", "gone", "B", "b"]);
        prune_ticks(&mut t, &s(&["a", "b"]));
        assert_eq!(t, s(&["a", "B"]));
        prune_ticks(&mut t, &[]);
        assert!(t.is_empty());
        // Target choice.
        let t = s(&["x", "y"]);
        assert_eq!(merge_choice(&t, "Y").as_deref(), Some("y"));
        assert_eq!(merge_choice(&t, "gone").as_deref(), Some("x"));
        assert_eq!(merge_choice(&[], "x"), None);
    }

    #[test]
    fn grouped_rows_from_list_and_from_summaries() {
        let mut l = MeasureList::new();
        for _ in 0..5 {
            l.push(meas());
        }
        l.set_label(2, "b");
        l.set_label(3, "a");
        l.set_label(5, "b");
        let rows = group_rows(&l, &[]);
        assert_eq!(rows.iter().map(|r| (r.label.as_str(), r.count())).collect::<Vec<_>>(), [("b", 2), ("a", 1), ("", 2)]);
        assert_eq!(rows[0].color, Some(0));
        assert!(rows[2].is_unlabelled() && rows[2].title() == "(no label)" && rows[2].summary.is_none());
        // All labelled: no unlabelled group.
        let mut l2 = MeasureList::new();
        let id = l2.push(meas());
        l2.set_label(id, "x");
        assert_eq!(group_rows(&l2, &[]).len(), 1);
        assert!(group_rows(&MeasureList::new(), &[]).is_empty());
        // With summaries: used as given, unlabelled forced last, empty dropped.
        let sum = |label: &str, ids: &[u32]| LabelSummary {
            label: label.into(),
            color: None,
            ids: ids.to_vec(),
            total_length_um: None,
            total_area_um2: Some(1.0),
            pixels: 0,
            mean: None,
            volume_um3: None,
            volume_axis: None,
            volume_slices: 0,
        };
        let rows = group_rows(&l, &[sum("", &[1, 4]), sum("a", &[3]), sum("zero", &[]), sum("b", &[2, 5])]);
        assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["a", "b", ""]);
        assert!(rows.iter().all(|r| r.summary.is_some()));
    }

    #[test]
    fn volumes_pick_units() {
        assert_eq!(format_volume_um3(500.0), "500 \u{b5}m\u{b3}");
        assert_eq!(format_volume_um3(2.5e9), "2.5 mm\u{b3}");
        assert_eq!(format_volume_um3(3.537e6), "0.003537 mm\u{b3}");
        assert_eq!(format_volume_um3(f64::NAN), "-");
        assert_eq!(format_volume_um3(0.0), "0 \u{b5}m\u{b3}");
    }
}
