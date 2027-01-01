//! FROZEN data model for slice measurements. The slice-view widget
//! (`rvox-ui-slice`) and the application are written against exactly these
//! types: do not rename or remove public items; adding is fine.
//!
//! ## Coordinates
//! * **Slice coordinates** `(u, v)`: continuous pixel coordinates on one
//!   slice image, `u` to the right, `v` down, origin at the top-left corner
//!   of the top-left pixel. Pixel `(i, j)` covers `[i, i+1) x [j, j+1)`, so
//!   its centre is `(i + 0.5, j + 0.5)`.
//! * Slice orientation is the one of `rvox_proc::slice_to_frame`:
//!   `Axis::Z` slice -> `u = x`, `v = y`; `Axis::Y` -> `u = x`, `v = z`;
//!   `Axis::X` -> `u = y`, `v = z`.
//! * **Voxel index coordinates**: voxel centres sit at integers (voxel 0 has
//!   centre 0.0), so `index = continuous - 0.5`. Values may be fractional.

use rvox_core::Volume;
use rvox_proc::Axis;
use serde::{Deserialize, Serialize};

/// A point on a slice in slice coordinates (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlicePoint {
    pub u: f32,
    pub v: f32,
}

impl SlicePoint {
    pub const fn new(u: f32, v: f32) -> Self {
        Self { u, v }
    }
}

/// Which slice a shape lives on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SliceRef {
    pub axis: Axis,
    pub index: u32,
}

/// Interaction tool selected in the "Measure" section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Tool {
    /// No measuring: the mouse only pans / zooms / reads values.
    #[default]
    Pointer,
    /// Straight line: press, drag, release.
    Line,
    /// Freehand line: press and draw.
    Freehand,
    /// Polygon: click each corner, double-click (or Enter) to close.
    Polygon,
    /// Magic wand: click a seed, the connected region of similar intensity is selected.
    Wand,
}

impl Tool {
    pub const ALL: [Tool; 5] = [Tool::Pointer, Tool::Line, Tool::Freehand, Tool::Polygon, Tool::Wand];
    pub fn label(&self) -> &'static str {
        match self {
            Tool::Pointer => "Pointer",
            Tool::Line => "Line",
            Tool::Freehand => "Freehand",
            Tool::Polygon => "Polygon",
            Tool::Wand => "Magic wand",
        }
    }
}

/// A finished shape as drawn by the user, before it is measured.
#[derive(Clone, Debug, PartialEq)]
pub enum Draft {
    Line { a: SlicePoint, b: SlicePoint },
    /// Open path, in drawing order (>= 2 points).
    Freehand { points: Vec<SlicePoint> },
    /// Closed polygon; the last point connects back to the first (>= 3 points).
    Polygon { points: Vec<SlicePoint> },
    /// Magic-wand seed.
    Wand { seed: SlicePoint },
}

/// Kind of a stored measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Line,
    Freehand,
    Polygon,
    Wand,
}

impl Kind {
    pub fn label(&self) -> &'static str {
        match self {
            Kind::Line => "Line",
            Kind::Freehand => "Freehand",
            Kind::Polygon => "Polygon",
            Kind::Wand => "Wand",
        }
    }
}

/// A 3-D position in the three coordinate systems users ask for.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Voxel index coordinates in the LOADED volume (x, y, z).
    pub voxel: [f64; 3],
    /// Voxel index coordinates in the full-resolution SOURCE dataset
    /// (accounts for decimation and region of interest).
    pub source_voxel: [f64; 3],
    /// Physical position in micrometres from the corner of the source dataset.
    pub um: [f64; 3],
}

/// One measurement in the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    /// Unique within a [`MeasureList`]; assigned by [`MeasureList::push`].
    pub id: u32,
    /// Name the user gave this measurement (empty until they type one).
    pub label: String,
    pub kind: Kind,
    pub slice: SliceRef,
    /// Geometry to draw on the slice: one path for line / freehand / polygon;
    /// one or more boundary contours for a wand region.
    pub paths: Vec<Vec<SlicePoint>>,
    /// True when each path is a closed loop (polygon, wand).
    pub closed: bool,
    /// Line / freehand: path length. Polygon / wand: perimeter. Micrometres.
    pub length_um: Option<f64>,
    /// Polygon / wand: enclosed area in square micrometres.
    pub area_um2: Option<f64>,
    /// Number of pixels sampled for the intensity statistics.
    pub pixels: Option<u64>,
    /// Intensity statistics in raw voxel values (along the line, or inside the area).
    pub mean: Option<f64>,
    pub sd: Option<f64>,
    pub min: Option<u32>,
    pub max: Option<u32>,
    /// Straight line only: angle in degrees, counter-clockwise from the +u
    /// (right) direction as seen on screen, in `(-180, 180]`.
    pub angle_deg: Option<f64>,
    /// Representative point: midpoint of a line / path, centroid of an area.
    pub anchor: Position,
    /// Line / freehand: first and last point.
    pub start: Option<Position>,
    pub end: Option<Position>,
}

/// Settings of the measuring tools.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeasureOptions {
    /// Magic wand: a pixel joins the region when its raw value is within
    /// `+- wand_tolerance` of the seed pixel's value.
    pub wand_tolerance: u32,
    /// Magic wand: grow through diagonal neighbours too.
    pub wand_eight_connected: bool,
    /// Magic wand: smoothing radius in pixels, `0..=MAX_WAND_SMOOTH`. 0 = off (compare the
    /// raw pixels). With a radius the region grows on a smoothed copy of the slice (see
    /// `smooth.rs`); statistics still come from the raw pixels.
    pub wand_smooth: u32,
}

impl Default for MeasureOptions {
    fn default() -> Self {
        Self { wand_tolerance: 16, wand_eight_connected: false, wand_smooth: 0 }
    }
}

/// Longest label kept for a measurement.
pub const MAX_LABEL_CHARS: usize = 60;

/// A label as stored: no control characters (tabs and line breaks become
/// spaces), trimmed, and at most [`MAX_LABEL_CHARS`] characters.
pub fn clean_label(label: &str) -> String {
    let flat: String = label.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    flat.trim().chars().take(MAX_LABEL_CHARS).collect::<String>().trim_end().to_string()
}

/// Key under which labels are compared: two labels name the same structure
/// when they are equal ignoring case and surrounding spaces.
pub fn label_key(label: &str) -> String {
    clean_label(label).to_lowercase()
}

/// Totals of all measurements sharing one label (one structure).
/// Computed by `rvox_measure::summarize`; plain data so the UI can show it.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelSummary {
    /// The label; empty for the group of measurements without a label.
    pub label: String,
    /// Colour slot of the label (see [`MeasureList::label_color`]); `None` for the unlabelled group.
    pub color: Option<usize>,
    /// Ids of the member measurements, in list order.
    pub ids: Vec<u32>,
    /// Sum of the lengths of the line and freehand members; `None` when there are none.
    pub total_length_um: Option<f64>,
    /// Sum of the areas of the polygon and wand members; `None` when there are none.
    pub total_area_um2: Option<f64>,
    /// Pixels inside those areas.
    pub pixels: u64,
    /// Pixel-weighted mean intensity over those areas.
    pub mean: Option<f64>,
    /// Volume estimated from areas drawn on two or more different slices of
    /// one plane (see `rvox_measure::summarize` for the exact rule).
    pub volume_um3: Option<f64>,
    /// Plane the volume estimate was integrated along.
    pub volume_axis: Option<Axis>,
    /// Number of distinct slices that entered the volume estimate.
    pub volume_slices: usize,
}

/// The accumulated measurements, in the order they were made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeasureList {
    pub items: Vec<Measurement>,
    next_id: u32,
    /// Labels in use, in order of first use: (spelling, colour slot).
    label_slots: Vec<(String, usize)>,
}

impl MeasureList {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate completed measurements and their label/identifier bookkeeping on restore.
    pub fn valid_for_volume(&self, volume: &Volume) -> bool {
        use std::collections::{BTreeMap, BTreeSet};

        let labels: BTreeMap<_, _> = self.label_slots.iter().map(|(label, slot)| (label_key(label), (label, slot))).collect();
        let slots: BTreeSet<_> = self.label_slots.iter().map(|(_, slot)| slot).collect();
        if self.next_id == u32::MAX || labels.len() != self.label_slots.len() || slots.len() != labels.len() || labels.contains_key("") {
            return false;
        }
        let finite_position = |p: Position| [p.voxel, p.source_voxel, p.um].into_iter().flatten().all(f64::is_finite);
        let mut last = 0;
        for m in &self.items {
            if m.id <= last || m.id > self.next_id || m.slice.index >= rvox_proc::slice_count(volume, m.slice.axis) {
                return false;
            }
            last = m.id;
            if !m.label.is_empty() && !labels.get(&label_key(&m.label)).is_some_and(|(label, _)| label.as_str() == m.label && clean_label(label) == m.label) {
                return false;
            }
            if m.paths.iter().flatten().any(|p| !p.u.is_finite() || !p.v.is_finite())
                || [m.length_um, m.area_um2, m.mean, m.sd, m.angle_deg].into_iter().flatten().any(|value| !value.is_finite())
                || [Some(m.anchor), m.start, m.end].into_iter().flatten().any(|p| !finite_position(p))
            {
                return false;
            }
        }
        true
    }
    /// Append `m`, giving it the next free id (ids start at 1 and are never reused). Returns the id.
    pub fn push(&mut self, mut m: Measurement) -> u32 {
        self.next_id += 1;
        m.id = self.next_id;
        m.label = self.register_label(&m.label);
        self.items.push(m);
        self.next_id
    }
    /// Remove the measurement with `id`; false when there is none.
    pub fn remove(&mut self, id: u32) -> bool {
        let n = self.items.len();
        self.items.retain(|m| m.id != id);
        self.prune_labels();
        self.items.len() != n
    }
    pub fn get(&self, id: u32) -> Option<&Measurement> {
        self.items.iter().find(|m| m.id == id)
    }
    /// Set the label of measurement `id`. Labels are SHARED: several
    /// measurements with the same label belong to one structure.
    /// The text is cleaned ([`clean_label`]); when a label that differs only
    /// in case already exists, its spelling is used, so "Left Fibre" joins
    /// "left fibre". An empty label removes it. False when there is no such id.
    pub fn set_label(&mut self, id: u32, label: &str) -> bool {
        let Some(pos) = self.items.iter().position(|m| m.id == id) else { return false };
        self.items[pos].label.clear();
        self.prune_labels();
        let stored = self.register_label(label);
        self.items[pos].label = stored;
        true
    }

    /// The distinct labels in use, in order of first use.
    pub fn labels(&self) -> Vec<String> {
        self.label_slots.iter().map(|(l, _)| l.clone()).collect()
    }

    /// Colour slot of `label` (0, 1, 2, ...): stable while the label is in
    /// use, the lowest free slot when a label is new. `None` for an empty or
    /// unknown label. The UI maps slots to colours.
    pub fn label_color(&self, label: &str) -> Option<usize> {
        let key = label_key(label);
        self.label_slots.iter().find(|(l, _)| label_key(l) == key).map(|(_, c)| *c)
    }

    /// Ids of the measurements carrying `label` (compared like [`label_key`]), in list order.
    pub fn ids_with_label(&self, label: &str) -> Vec<u32> {
        let key = label_key(label);
        self.items.iter().filter(|m| label_key(&m.label) == key).map(|m| m.id).collect()
    }

    /// Rename a label on every measurement that carries it. When `to` is
    /// another label already in use the two groups are MERGED (and keep the
    /// colour and spelling of `to`); when `to` differs from `from` only in
    /// case, the spelling changes; an empty `to` removes the label. Returns
    /// the number of measurements changed.
    pub fn rename_label(&mut self, from: &str, to: &str) -> usize {
        let ids = self.ids_with_label(from);
        if ids.is_empty() || label_key(from).is_empty() {
            return 0;
        }
        if clean_label(from) == clean_label(to) && self.labels().contains(&clean_label(to)) {
            return 0;
        }
        for m in self.items.iter_mut().filter(|m| ids.contains(&m.id)) {
            m.label.clear();
        }
        self.prune_labels();
        let stored = self.register_label(to);
        for m in self.items.iter_mut().filter(|m| ids.contains(&m.id)) {
            m.label = stored.clone();
        }
        ids.len()
    }

    /// Merge every label in `from` into `into` (which keeps its colour and
    /// spelling when it already exists, and is created otherwise). Returns
    /// the number of measurements that changed label.
    pub fn merge_labels<S: AsRef<str>>(&mut self, from: &[S], into: &str) -> usize {
        let target = label_key(into);
        if target.is_empty() {
            return 0;
        }
        // Make sure the target exists first so its colour and spelling win.
        let mut moved = 0;
        let sources: Vec<String> = from.iter().map(|s| s.as_ref().to_string()).filter(|s| label_key(s) != target).collect();
        let target_exists = self.label_color(into).is_some();
        for (i, src) in sources.iter().enumerate() {
            let to = if target_exists || i > 0 { self.canonical_label(into).unwrap_or_else(|| clean_label(into)) } else { clean_label(into) };
            moved += self.rename_label(src, &to);
        }
        moved
    }

    fn canonical_label(&self, label: &str) -> Option<String> {
        let key = label_key(label);
        self.label_slots.iter().find(|(l, _)| label_key(l) == key).map(|(l, _)| l.clone())
    }

    /// Spelling to store for `label`, registering it (with the lowest free
    /// colour slot) when it is new. Empty in, empty out.
    fn register_label(&mut self, label: &str) -> String {
        let cleaned = clean_label(label);
        if cleaned.is_empty() {
            return cleaned;
        }
        if let Some(existing) = self.canonical_label(&cleaned) {
            return existing;
        }
        let slot = (0..).find(|i| !self.label_slots.iter().any(|(_, c)| c == i)).unwrap_or(0);
        self.label_slots.push((cleaned.clone(), slot));
        cleaned
    }

    /// Forget labels no measurement carries any more.
    fn prune_labels(&mut self) {
        let items = &self.items;
        self.label_slots.retain(|(l, _)| items.iter().any(|m| &m.label == l));
    }
    pub fn clear(&mut self) {
        self.items.clear();
        self.label_slots.clear();
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    /// Measurements lying on `slice`.
    pub fn on_slice(&self, slice: SliceRef) -> impl Iterator<Item = &Measurement> {
        self.items.iter().filter(move |m| m.slice == slice)
    }
}

/// How the loaded volume sits inside the source dataset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoxelFrame {
    /// Voxel size of the LOADED volume in micrometres (x, y, z).
    pub spacing_um: [f64; 3],
    /// Decimation step used on load (1 = full resolution).
    pub decimation: u32,
    /// First source voxel of the loaded region (region of interest origin).
    pub roi_origin: [u32; 3],
}

impl VoxelFrame {
    pub fn from_volume(volume: &Volume) -> Self {
        let roi_origin = volume.meta.roi.map(|r| [r.x0, r.y0, r.z0]).unwrap_or([0; 3]);
        Self { spacing_um: volume.spacing_um(), decimation: volume.meta.decimation.max(1), roi_origin }
    }

    /// Size in micrometres of one slice pixel along `u` and `v` for a slice along `axis`.
    pub fn pixel_size_um(&self, axis: Axis) -> (f64, f64) {
        let s = self.spacing_um;
        match axis {
            Axis::Z => (s[0], s[1]),
            Axis::Y => (s[0], s[2]),
            Axis::X => (s[1], s[2]),
        }
    }

    /// All three coordinate systems for a point on a slice.
    pub fn position(&self, slice: SliceRef, p: SlicePoint) -> Position {
        let voxel = slice_to_voxel(slice, p);
        let d = self.decimation as f64;
        let mut source_voxel = [0.0; 3];
        let mut um = [0.0; 3];
        for k in 0..3 {
            // Continuous source coordinate (0 = corner of the source dataset).
            let cont = self.roi_origin[k] as f64 + (voxel[k] + 0.5) * d;
            source_voxel[k] = cont - 0.5;
            um[k] = cont * self.spacing_um[k] / d;
        }
        Position { voxel, source_voxel, um }
    }
}

/// Voxel index coordinates (loaded volume) of a point on a slice.
pub fn slice_to_voxel(slice: SliceRef, p: SlicePoint) -> [f64; 3] {
    let (u, v, w) = (p.u as f64 - 0.5, p.v as f64 - 0.5, slice.index as f64);
    match slice.axis {
        Axis::Z => [u, v, w],
        Axis::Y => [u, w, v],
        Axis::X => [w, u, v],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Dims, Roi};

    fn dummy(id: u32) -> Measurement {
        let frame = VoxelFrame { spacing_um: [1.0; 3], decimation: 1, roi_origin: [0; 3] };
        let slice = SliceRef { axis: Axis::Z, index: 0 };
        Measurement {
            id,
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
            anchor: frame.position(slice, SlicePoint::new(0.5, 0.5)),
            start: None,
            end: None,
        }
    }

    #[test]
    fn slice_axes_map_to_volume_axes() {
        let p = SlicePoint::new(10.5, 20.5); // centre of pixel (10, 20)
        assert_eq!(slice_to_voxel(SliceRef { axis: Axis::Z, index: 7 }, p), [10.0, 20.0, 7.0]);
        assert_eq!(slice_to_voxel(SliceRef { axis: Axis::Y, index: 7 }, p), [10.0, 7.0, 20.0]);
        assert_eq!(slice_to_voxel(SliceRef { axis: Axis::X, index: 7 }, p), [7.0, 10.0, 20.0]);
    }

    #[test]
    fn positions_account_for_decimation_and_roi() {
        // Loaded with step 2 from source voxel (100, 200, 300); source voxels are 5 um.
        let mut v = Volume::from_u8(Dims::new(4, 4, 4), [10.0; 3], vec![0; 64]).unwrap();
        v.meta.decimation = 2;
        v.meta.roi = Some(Roi { x0: 100, y0: 200, z0: 300, x1: 108, y1: 208, z1: 308 });
        let f = VoxelFrame::from_volume(&v);
        assert_eq!(f.pixel_size_um(Axis::X), (10.0, 10.0));
        // Centre of loaded voxel (1, 0, 3) = source voxels 102..104 x 200..202 x 306..308.
        let pos = f.position(SliceRef { axis: Axis::Z, index: 3 }, SlicePoint::new(1.5, 0.5));
        assert_eq!(pos.voxel, [1.0, 0.0, 3.0]);
        assert_eq!(pos.source_voxel, [102.5, 200.5, 306.5]);
        assert_eq!(pos.um, [515.0, 1005.0, 1535.0]);
    }

    #[test]
    fn labels_are_shared_between_measurements() {
        let mut l = MeasureList::new();
        for _ in 0..5 {
            l.push(dummy(0));
        }
        // Same structure on three measurements, typed with different case / spaces.
        l.set_label(1, "Left fibre");
        l.set_label(2, "  left FIBRE ");
        l.set_label(3, "pore");
        l.set_label(4, "left fibre");
        assert_eq!(l.get(2).unwrap().label, "Left fibre", "joins the existing spelling");
        assert_eq!(l.labels(), ["Left fibre", "pore"]);
        assert_eq!(l.ids_with_label("LEFT FIBRE"), [1, 2, 4]);
        assert_eq!((l.label_color("left fibre"), l.label_color("pore"), l.label_color(""), l.label_color("nope")), (Some(0), Some(1), None, None));
        // Colours are stable while a label is in use and slots are reused afterwards.
        l.set_label(3, "");
        assert_eq!(l.labels(), ["Left fibre"]);
        l.set_label(5, "crack");
        assert_eq!((l.label_color("Left fibre"), l.label_color("crack")), (Some(0), Some(1)));
        // A label used once can change its spelling by retyping it.
        l.set_label(5, "Crack");
        assert_eq!(l.get(5).unwrap().label, "Crack");
        // Pushing an already labelled measurement registers the label.
        let mut m = dummy(0);
        m.label = "CRACK".into();
        let id = l.push(m);
        assert_eq!(l.get(id).unwrap().label, "Crack");
        // Removing the last member forgets the label.
        l.remove(5);
        l.remove(id);
        assert_eq!(l.labels(), ["Left fibre"]);
    }

    #[test]
    fn renaming_and_merging_labels() {
        let mut l = MeasureList::new();
        for _ in 0..7 {
            l.push(dummy(0));
        }
        for (id, name) in [(1, "fibre"), (2, "fibre"), (3, "fib"), (4, "pore"), (5, "Pore L"), (6, "pore")] {
            l.set_label(id, name);
        }
        assert_eq!(l.labels(), ["fibre", "fib", "pore", "Pore L"]);
        let fibre_colour = l.label_color("fibre");
        // Rename a whole group; case-only change keeps the group together.
        assert_eq!(l.rename_label("fibre", "Fibre"), 2);
        assert_eq!(l.ids_with_label("fibre"), [1, 2]);
        assert_eq!(l.get(1).unwrap().label, "Fibre");
        assert_eq!(l.rename_label("Fibre", "Fibre"), 0, "no-op");
        assert_eq!(l.rename_label("unknown", "x"), 0);
        // Renaming onto an existing label merges into it (target spelling wins).
        assert_eq!(l.rename_label("fib", "FIBRE"), 1);
        assert_eq!(l.ids_with_label("Fibre"), [1, 2, 3]);
        assert_eq!(l.get(3).unwrap().label, "Fibre");
        // Explicit merge of several labels; the target keeps its colour.
        let pore_colour = l.label_color("pore");
        assert_eq!(l.merge_labels(&["Pore L", "pore", "missing"], "pore"), 1);
        assert_eq!(l.ids_with_label("pore"), [4, 5, 6]);
        assert_eq!(l.label_color("pore"), pore_colour);
        assert_eq!(l.labels().len(), 2);
        // Merging into a brand-new name creates it once.
        assert_eq!(l.merge_labels(&["Fibre", "pore"], "phase"), 6);
        assert_eq!(l.labels(), ["phase"]);
        assert_eq!(l.ids_with_label("phase").len(), 6);
        assert!(l.get(7).unwrap().label.is_empty(), "unlabelled measurements are untouched");
        let _ = fibre_colour;
        // Renaming to nothing removes the label.
        assert_eq!(l.rename_label("phase", "  "), 6);
        assert!(l.labels().is_empty());
        assert_eq!(l.merge_labels(&["a"], ""), 0);
    }

    #[test]
    fn list_assigns_ids_and_never_reuses_them() {
        let mut l = MeasureList::new();
        assert_eq!(l.push(dummy(99)), 1);
        assert_eq!(l.push(dummy(99)), 2);
        assert!(l.remove(1) && !l.remove(1));
        assert_eq!(l.push(dummy(0)), 3);
        assert_eq!(l.items.iter().map(|m| m.id).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(l.on_slice(SliceRef { axis: Axis::Z, index: 0 }).count(), 2);
        assert!(l.set_label(3, "  left\tcondyle\nwidth "));
        assert_eq!(l.get(3).unwrap().label, "left condyle width");
        assert!(!l.set_label(77, "x"));
        assert_eq!(clean_label(&"a".repeat(200)).chars().count(), MAX_LABEL_CHARS);
        l.clear();
        assert!(l.is_empty());
        assert_eq!(l.push(dummy(0)), 4);
    }
}
