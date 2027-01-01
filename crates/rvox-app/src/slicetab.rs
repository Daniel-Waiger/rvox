//! GUI-free state of the "Slice view" tab: plane, slice index per plane, measuring tool and
//! options, the measurement list and its selection. Every user action is a method here so the
//! behaviour is unit-testable; `app.rs` only draws and forwards.
//!
//! Measurements are stored in the slice coordinates of the loaded volume, so the list is only
//! kept while the volume keeps the same [`VolumeIdentity`] (see [`SliceTab::on_volume`]).

use crate::state::Severity;
use rvox_core::{Dims, Roi, Volume};
use rvox_measure::{Draft, LabelSummary, MeasureList, MeasureOptions, Probe, SlicePoint, SliceRef, Tool, VoxelFrame, clean_label, groups_to_tsv, label_key, measure, probe, save_groups_csv, summarize, to_tsv};
use rvox_proc::{Axis, slice_count};
use egui::{Color32, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use rvox_ui_slice::{Crosshair, MeasureAction, MeasurePanelState, SliceViewOutput, SliceViewer};
use std::path::PathBuf;

/// A status-bar message produced by a tab action.
pub type Note = (Severity, String);

/// What identifies the coordinate frame of the stored measurements.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeIdentity {
    pub name: String,
    pub source: Option<PathBuf>,
    pub dims: Dims,
    pub source_dims: Option<Dims>,
    pub decimation: u32,
    pub roi: Option<Roi>,
    pub spacing_um: [f64; 3],
}

impl VolumeIdentity {
    pub fn of(v: &Volume) -> Self {
        Self {
            name: v.meta.name.clone(),
            source: v.meta.source.clone(),
            dims: v.dims(),
            source_dims: v.meta.source_dims,
            decimation: v.meta.decimation.max(1),
            roi: v.meta.roi,
            spacing_um: v.spacing_um(),
        }
    }
}

/// Everything that decides the pixels of the slice image. Recompute the texture only when it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextureKey {
    pub volume_gen: u64,
    pub axis: Axis,
    pub index: u32,
    pub window: [u32; 2],
    pub colours: bool,
    pub lut_gen: u64,
}

/// What the app must do after a panel action.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelEffect {
    None,
    CopyText(String),
    ExportCsv,
    ExportGroupsCsv,
}

/// How the Slice tab shows the volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Layout {
    /// One plane ([`SliceTab::plane`]) fills the view.
    #[default]
    Single,
    /// XY, XZ and YZ together, linked by a crosshair at [`SliceTab::index`].
    Ortho,
}

/// The panes of the orthogonal layout in reading order: XY, XZ, YZ.
pub const ORTHO_PANES: [Axis; 3] = [Axis::Z, Axis::Y, Axis::X];

/// Colour that stands for a plane (pane border / tag and the crosshair line that marks it).
pub fn plane_color(a: Axis) -> Color32 {
    match a {
        Axis::Z => Color32::from_rgb(90, 150, 255),
        Axis::Y => Color32::from_rgb(255, 100, 100),
        Axis::X => Color32::from_rgb(90, 210, 120),
    }
}

/// Crosshair position inside the pane of plane `axis`, in slice coordinates (voxel centre =
/// index + 0.5), for the crosshair voxel `idx` (x, y, z).
pub fn pane_cross_uv(axis: Axis, idx: [u32; 3]) -> (f32, f32) {
    let c = |i: u32| i as f32 + 0.5;
    match axis {
        Axis::Z => (c(idx[0]), c(idx[1])),
        Axis::Y => (c(idx[0]), c(idx[2])),
        Axis::X => (c(idx[1]), c(idx[2])),
    }
}

/// The crosshair of a pane: the vertical line stands for the plane cutting at `u`, the
/// horizontal one for the plane cutting at `v`, and they get those planes' colours.
pub fn pane_crosshair(axis: Axis, idx: [u32; 3]) -> Crosshair {
    let (u, v) = pane_cross_uv(axis, idx);
    let (vertical, horizontal) = match axis {
        Axis::Z => (Axis::X, Axis::Y), // x = const is the YZ plane, y = const the XZ plane
        Axis::Y => (Axis::X, Axis::Z),
        Axis::X => (Axis::Y, Axis::Z),
    };
    Crosshair { u, v, vertical: plane_color(vertical), horizontal: plane_color(horizontal) }
}

/// New crosshair voxel after the user pressed at slice point `p` in the pane of plane `axis`.
/// The two in-plane indices follow the point (clamped to the volume); the pane's own index is
/// untouched. `counts` = slice counts along x, y, z.
pub fn pick_indices(axis: Axis, p: SlicePoint, idx: [u32; 3], counts: [u32; 3]) -> [u32; 3] {
    let to = |c: f32, n: u32, old: u32| if c.is_finite() { (c.floor().max(0.0) as u32).min(n.max(1) - 1) } else { old };
    let mut out = idx;
    let (a, b) = match axis {
        Axis::Z => (0, 1),
        Axis::Y => (0, 2),
        Axis::X => (1, 2),
    };
    out[a] = to(p.u, counts[a], idx[a]);
    out[b] = to(p.v, counts[b], idx[b]);
    out
}

/// Which pane keeps its unfinished shape when several panes report one: the newest (one that
/// was not the owner before). Returns the owner and which panes must cancel theirs.
pub fn resolve_active_draft(prev: Option<usize>, has: [bool; 3]) -> (Option<usize>, [bool; 3]) {
    let owner = (0..3).find(|i| has[*i] && Some(*i) != prev).or(prev.filter(|p| has[*p]));
    let cancel = std::array::from_fn(|i| has[i] && Some(i) != owner);
    (owner, cancel)
}

/// Smallest size of the read-out pane before the grid falls back to equal cells.
const READOUT_MIN: Vec2 = vec2(200.0, 130.0);

/// Rectangles (relative to the top-left of the area) of the 2 x 2 grid: XY, XZ, YZ, read-out.
/// XY (top-left) and XZ (below it) share their x extent, XY and YZ (top-right) their height.
/// Cells are sized like the physical extents `phys` (x, y, z) so all planes get the same
/// scale; when that would leave the read-out too small, the cells are equal.
pub fn ortho_layout(avail: Vec2, phys: [f64; 3], gutter: f32) -> [Rect; 4] {
    let g = if gutter.is_finite() { gutter.max(0.0) } else { 0.0 };
    let avail = vec2(if avail.x.is_finite() { avail.x.max(0.0) } else { 0.0 }, if avail.y.is_finite() { avail.y.max(0.0) } else { 0.0 });
    let w: [f32; 3] = std::array::from_fn(|i| if phys[i].is_finite() && phys[i] > 0.0 { phys[i] as f32 } else { 1.0 });
    let (aw, ah) = ((avail.x - g).max(2.0), (avail.y - g).max(2.0));
    let sc = (aw / (w[0] + w[1])).min(ah / (w[1] + w[2]));
    let mut cols = [w[0] * sc, w[1] * sc];
    let mut rows = [w[1] * sc, w[2] * sc];
    if !sc.is_finite() || cols[1] < READOUT_MIN.x || rows[1] < READOUT_MIN.y {
        cols = [aw / 2.0, aw / 2.0];
        rows = [ah / 2.0, ah / 2.0];
    }
    let ox = ((avail.x - (cols[0] + cols[1] + g)) / 2.0).max(0.0);
    let oy = ((avail.y - (rows[0] + rows[1] + g)) / 2.0).max(0.0);
    let cell = |c: usize, r: usize| {
        let x = ox + if c == 0 { 0.0 } else { cols[0] + g };
        let y = oy + if r == 0 { 0.0 } else { rows[0] + g };
        Rect::from_min_size(pos2(x, y), vec2(cols[c], rows[r]))
    };
    [cell(0, 0), cell(0, 1), cell(1, 0), cell(1, 1)]
}

/// Text lines of the read-out pane: the crosshair position and the voxel value there.
pub fn readout_lines(vol: &Volume, idx: [u32; 3]) -> Vec<String> {
    let slice = SliceRef { axis: Axis::Z, index: idx[2] };
    let (u, v) = pane_cross_uv(Axis::Z, idx);
    let mut lines = vec![format!("Crosshair voxel  x {}  y {}  z {}", idx[0], idx[1], idx[2])];
    match probe(vol, slice, SlicePoint::new(u, v)) {
        Some(p) => {
            let (um, s) = (p.position.um, p.position.source_voxel);
            lines.push("Position (\u{b5}m)".to_string());
            lines.push(format!("  x {:.1}  y {:.1}  z {:.1}", um[0], um[1], um[2]));
            lines.push("Source dataset voxel".to_string());
            lines.push(format!("  x {:.1}  y {:.1}  z {:.1}", s[0], s[1], s[2]));
            lines.push(format!("Value  {}", p.value));
        }
        None => lines.push("No value here".to_string()),
    }
    lines
}

pub struct SliceTab {
    pub plane: Axis,
    pub layout: Layout,
    /// Orthogonal layout: draw the linked crosshair lines.
    pub crosshair: bool,
    /// One viewer per pane of the orthogonal layout, indexed by [`axis_slot`].
    pub ortho_viewers: [SliceViewer; 3],
    /// Pane (axis slot) that owns the shape being drawn in the orthogonal layout.
    draft_owner: Option<usize>,
    /// Remembered slice index per plane, indexed by [`axis_slot`].
    pub index: [u32; 3],
    pub tool: Tool,
    pub opts: MeasureOptions,
    pub list: MeasureList,
    /// Bumped by every change of [`SliceTab::list`]; the per-label summaries are cached per revision.
    rev: u64,
    pub(crate) groups_cache: Option<(u64, Vec<LabelSummary>)>,
    /// Label given automatically to every newly finished measurement (empty = none).
    pub new_label: String,
    /// Label whose group was clicked in the "By label" view (state only).
    pub highlight_label: Option<String>,
    pub selected: Option<u32>,
    /// Use the transfer function colours instead of grey.
    pub colours: bool,
    pub panel: MeasurePanelState,
    pub viewer: SliceViewer,
    pub hover_text: Option<String>,
    identity: Option<VolumeIdentity>,
}

impl Default for SliceTab {
    fn default() -> Self {
        Self::new()
    }
}

/// Position of an axis in per-plane arrays (X, Y, Z).
pub fn axis_slot(a: Axis) -> usize {
    match a {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    }
}

/// Plane name the user sees: the plane spanned by the two in-slice axes.
pub fn plane_label(a: Axis) -> &'static str {
    rvox_measure::plane_name(a)
}

fn mid_indices(v: &Volume) -> [u32; 3] {
    let d = v.dims();
    [d.x / 2, d.y / 2, d.z / 2]
}

/// Text of the value readout under the cursor.
pub fn hover_line(p: &Probe) -> String {
    let (u, s) = (p.position.um, p.position.source_voxel);
    format!("val {}  x {:.1} y {:.1} z {:.1} \u{b5}m  src {:.1} {:.1} {:.1}", p.value, u[0], u[1], u[2], s[0], s[1], s[2])
}

/// True when a magic-wand region is speckled: many holes, or an outline that is very long
/// for the area (a disc gives about 1.6 here, a region grown on noise gives hundreds).
/// Used to point the user at the Smoothing option.
pub fn is_ragged(m: &rvox_measure::Measurement) -> bool {
    if m.kind != rvox_measure::Kind::Wand {
        return false;
    }
    let (Some(pixels), Some(area), Some(len)) = (m.pixels, m.area_um2, m.length_um) else { return false };
    if pixels < 200 || area <= 0.0 {
        return false;
    }
    let edge = (area / pixels as f64).sqrt(); // pixel edge in micrometres
    let perimeter_px = len / edge;
    m.paths.len() >= 20 || perimeter_px * perimeter_px / (4.0 * std::f64::consts::PI * pixels as f64) > 40.0
}

impl SliceTab {
    pub fn new() -> Self {
        Self {
            plane: Axis::Z,
            layout: Layout::Single,
            crosshair: true,
            ortho_viewers: std::array::from_fn(|_| SliceViewer::new()),
            draft_owner: None,
            index: [0; 3],
            tool: Tool::Pointer,
            opts: MeasureOptions::default(),
            list: MeasureList::new(),
            rev: 0,
            groups_cache: None,
            new_label: String::new(),
            highlight_label: None,
            selected: None,
            colours: false,
            panel: MeasurePanelState::default(),
            viewer: SliceViewer::new(),
            hover_text: None,
            identity: None,
        }
    }

    pub fn slice_ref(&self) -> SliceRef {
        SliceRef { axis: self.plane, index: self.index[axis_slot(self.plane)] }
    }

    pub fn current_index(&self) -> u32 {
        self.index[axis_slot(self.plane)]
    }

    /// Choose a plane; its remembered index is clamped to the volume.
    pub fn set_plane(&mut self, axis: Axis, vol: Option<&Volume>) {
        if self.plane != axis {
            self.plane = axis;
            self.hover_text = None;
        }
        if let Some(v) = vol {
            self.clamp(v);
        }
    }

    pub fn set_index(&mut self, index: u32, vol: &Volume) {
        self.set_index_of(self.plane, index, vol);
    }

    /// Set the slice index of one plane (the crosshair coordinate along that plane's normal).
    pub fn set_index_of(&mut self, axis: Axis, index: u32, vol: &Volume) {
        let n = slice_count(vol, axis).max(1);
        self.index[axis_slot(axis)] = index.min(n - 1);
    }

    pub fn is_ortho(&self) -> bool {
        self.layout == Layout::Ortho
    }

    /// Switch between one plane and the orthogonal views.
    pub fn set_layout(&mut self, layout: Layout, vol: Option<&Volume>) {
        if self.layout != layout {
            self.layout = layout;
            self.hover_text = None;
            self.cancel_all_drafts();
        }
        if let Some(v) = vol {
            self.clamp(v);
        }
    }

    pub fn cancel_all_drafts(&mut self) {
        self.viewer.cancel_draft();
        for v in &mut self.ortho_viewers {
            v.cancel_draft();
        }
        self.draft_owner = None;
    }

    /// Fit the image(s) to the view on the next frame.
    pub fn fit(&mut self) {
        self.viewer.fit();
        for v in &mut self.ortho_viewers {
            v.fit();
        }
    }

    /// The slice shown by the pane of plane `axis`.
    pub fn slice_of(&self, axis: Axis) -> SliceRef {
        SliceRef { axis, index: self.index[axis_slot(axis)] }
    }

    /// Orthogonal layout, start of a frame: forget the hover read-out (the hovered pane sets it again).
    pub fn begin_ortho_frame(&mut self) {
        self.hover_text = None;
    }

    /// Orthogonal layout, end of a frame: only one shape can be in progress, so a pane that
    /// started drawing cancels the unfinished shape of the others.
    pub fn end_ortho_frame(&mut self) {
        let has = std::array::from_fn(|i| self.ortho_viewers[i].has_draft());
        let (owner, cancel) = resolve_active_draft(self.draft_owner, has);
        self.draft_owner = owner;
        for (i, c) in cancel.iter().enumerate() {
            if *c {
                self.ortho_viewers[i].cancel_draft();
            }
        }
    }

    fn clamp(&mut self, vol: &Volume) {
        for a in [Axis::X, Axis::Y, Axis::Z] {
            let n = slice_count(vol, a).max(1);
            let i = &mut self.index[axis_slot(a)];
            *i = (*i).min(n - 1);
        }
    }

    /// Step the current slice by `delta` (already limited by the viewer; clamped again here).
    pub fn step(&mut self, delta: i32, vol: &Volume) {
        self.step_axis(self.plane, delta, vol);
    }

    /// Step the slice of plane `axis` by `delta` (clamped to the volume).
    pub fn step_axis(&mut self, axis: Axis, delta: i32, vol: &Volume) {
        let n = slice_count(vol, axis).max(1) as i64;
        let i = (self.index[axis_slot(axis)] as i64 + delta as i64).clamp(0, n - 1);
        self.index[axis_slot(axis)] = i as u32;
    }

    /// Number of the current slice in the full-resolution source dataset (region of interest and
    /// decimation applied), when it differs from the loaded slice number.
    pub fn source_slice(&self, vol: &Volume) -> Option<u32> {
        self.source_slice_of(self.plane, vol)
    }

    /// [`SliceTab::source_slice`] for the slice of plane `axis`.
    pub fn source_slice_of(&self, axis: Axis, vol: &Volume) -> Option<u32> {
        let frame = VoxelFrame::from_volume(vol);
        if frame.decimation == 1 && frame.roi_origin == [0; 3] {
            return None;
        }
        let pos = frame.position(self.slice_of(axis), SlicePoint::new(0.5, 0.5));
        Some(pos.source_voxel[axis_slot(axis)].round().max(0.0) as u32)
    }

    /// Call whenever a (new) volume was installed. Keeps the measurements only when the new
    /// volume has the same dataset, dimensions, decimation and region of interest; otherwise
    /// clears them and reports how many were dropped.
    pub fn on_volume(&mut self, vol: Option<&Volume>) -> Option<Note> {
        let v = vol?;
        let id = VolumeIdentity::of(v);
        match &self.identity {
            Some(old) if *old == id => {
                self.clamp(v);
                return None;
            }
            _ => {}
        }
        let dropped = self.list.len();
        let had_identity = self.identity.is_some();
        self.identity = Some(id);
        self.list.clear();
        self.touch();
        self.selected = None;
        self.highlight_label = None;
        self.hover_text = None;
        self.cancel_all_drafts();
        self.index = mid_indices(v);
        if had_identity && dropped > 0 {
            let s = if dropped == 1 { "" } else { "s" };
            Some((Severity::Warn, format!("{dropped} measurement{s} dropped: the loaded volume changed (dataset, size, decimation or region), so their coordinates no longer match.")))
        } else {
            None
        }
    }

    pub(crate) fn measurement_revision(&self) -> u64 {
        self.rev
    }

    /// Install a completed list after the normal volume-change hook set the coordinate frame.
    pub(crate) fn restore_measurements(&mut self, list: MeasureList, selected: Option<u32>) {
        self.selected = selected.filter(|&id| list.get(id).is_some());
        self.list = list;
        self.highlight_label = None;
        self.cancel_all_drafts();
        self.touch();
    }

    /// While only the low-resolution preview is loaded, measuring is off.
    pub fn enforce_preview(&mut self, preview_only: bool) {
        if preview_only && self.tool != Tool::Pointer {
            self.tool = Tool::Pointer;
            self.cancel_all_drafts();
        }
    }

    pub fn texture_key(&self, volume_gen: u64, window: [f32; 2], lut_gen: u64) -> TextureKey {
        self.texture_key_for(self.plane, volume_gen, window, lut_gen)
    }

    /// Texture key of the pane of plane `axis`: changes only when that pane's own image changes.
    pub fn texture_key_for(&self, axis: Axis, volume_gen: u64, window: [f32; 2], lut_gen: u64) -> TextureKey {
        TextureKey {
            volume_gen,
            axis,
            index: self.index[axis_slot(axis)],
            window: [window[0].to_bits(), window[1].to_bits()],
            colours: self.colours,
            lut_gen: if self.colours { lut_gen } else { 0 },
        }
    }

    /// Apply what the viewer reported this frame.
    pub fn apply_viewer_output(&mut self, out: &SliceViewOutput, vol: &Volume, preview_only: bool) -> Option<Note> {
        self.apply_output_on(self.plane, out, vol, preview_only, false)
    }

    /// Orthogonal layout: apply what the viewer of the pane of plane `axis` reported.
    pub fn apply_pane_output(&mut self, axis: Axis, out: &SliceViewOutput, vol: &Volume, preview_only: bool) -> Option<Note> {
        self.apply_output_on(axis, out, vol, preview_only, true)
    }

    /// Move the crosshair to slice point `p` of the pane of plane `axis` (Pointer tool in the orthogonal layout).
    pub fn pick(&mut self, axis: Axis, p: SlicePoint, vol: &Volume) {
        let d = vol.dims();
        self.index = pick_indices(axis, p, self.index, [d.x, d.y, d.z]);
    }

    fn apply_output_on(&mut self, axis: Axis, out: &SliceViewOutput, vol: &Volume, preview_only: bool, keep_hover: bool) -> Option<Note> {
        let mut note = None;
        if out.slice_delta != 0 {
            self.step_axis(axis, out.slice_delta, vol);
        }
        if self.is_ortho()
            && self.tool == Tool::Pointer
            && let Some(p) = out.picked
        {
            self.pick(axis, p, vol);
        }
        let slice = self.slice_of(axis);
        if out.hover.is_some() || !keep_hover {
            self.hover_text = out.hover.and_then(|p| probe(vol, slice, p)).map(|p| hover_line(&p));
        }
        if let Some(id) = out.clicked_measurement {
            self.selected = Some(id);
        } else if out.clicked_blank {
            self.selected = None;
        }
        if let Some(draft) = &out.finished {
            if preview_only {
                note = Some((Severity::Warn, "Only the low-resolution preview is loaded: measuring is not available.".to_string()));
            } else {
                note = self.measure_draft(vol, slice, draft);
            }
        }
        note
    }

    fn measure_draft(&mut self, vol: &Volume, slice: SliceRef, draft: &Draft) -> Option<Note> {
        match measure(vol, slice, draft, &self.opts) {
            Ok(m) => {
                let mut text = rvox_measure::summary(&m);
                if self.opts.wand_smooth == 0 && is_ragged(&m) {
                    text += ". The outline is ragged: increase Smoothing";
                }
                let id = self.list.push(m);
                if !clean_label(&self.new_label).is_empty() {
                    self.list.set_label(id, &self.new_label);
                }
                self.touch();
                self.selected = Some(id);
                let label = self.list.get(id).map(|m| m.label.clone()).unwrap_or_default();
                let tag = if label.is_empty() { String::new() } else { format!(" [{label}]") };
                Some((Severity::Info, format!("Measurement {id}{tag}: {text}")))
            }
            Err(e) => Some((Severity::Warn, format!("Could not measure this shape: {e}"))),
        }
    }

    /// Apply an action from the Measure panel.
    pub fn apply_panel_action(&mut self, action: MeasureAction, vol: Option<&Volume>) -> (PanelEffect, Option<Note>) {
        match action {
            MeasureAction::Select(id) => {
                self.selected = id.filter(|i| self.list.get(*i).is_some());
                // Clicking a measurement in the list shows it: jump there when its slice
                // is not the one on screen (nothing moves when it is already visible).
                if let Some(id) = self.selected
                    && self.list.get(id).is_some_and(|m| !self.is_shown(m.slice))
                {
                    self.go_to(id, vol);
                }
                (PanelEffect::None, None)
            }
            MeasureAction::Delete(id) => {
                self.list.remove(id);
                self.touch();
                self.forget_stale_highlight();
                if self.selected == Some(id) {
                    self.selected = None;
                }
                (PanelEffect::None, None)
            }
            MeasureAction::Clear => {
                let n = self.list.len();
                self.list.clear();
                self.touch();
                self.selected = None;
                self.highlight_label = None;
                (PanelEffect::None, Some((Severity::Info, format!("{n} measurements cleared."))))
            }
            MeasureAction::CopyTable => match vol {
                Some(v) if !self.list.is_empty() => {
                    let n = self.list.len();
                    (PanelEffect::CopyText(to_tsv(&self.list, &VoxelFrame::from_volume(v))), Some((Severity::Info, format!("{n} measurements copied to the clipboard."))))
                }
                _ => (PanelEffect::None, Some((Severity::Warn, "There are no measurements to copy.".into()))),
            },
            MeasureAction::ExportCsv => {
                if self.list.is_empty() {
                    (PanelEffect::None, Some((Severity::Warn, "There are no measurements to export.".into())))
                } else {
                    (PanelEffect::ExportCsv, None)
                }
            }
            MeasureAction::Rename(id, label) => {
                if !self.list.set_label(id, &label) {
                    return (PanelEffect::None, Some((Severity::Warn, format!("Measurement {id} no longer exists."))));
                }
                self.touch();
                self.forget_stale_highlight();
                let typed = clean_label(&label);
                let stored = self.list.get(id).map(|m| m.label.clone()).unwrap_or_default();
                let note = if typed.is_empty() {
                    format!("Label removed from measurement {id}.")
                } else if stored != typed {
                    format!("Joined existing label \"{stored}\"")
                } else {
                    format!("Measurement {id} labelled \"{stored}\".")
                };
                (PanelEffect::None, Some((Severity::Info, note)))
            }
            MeasureAction::RenameLabel { from, to } => {
                let to_clean = clean_label(&to);
                let from_key = label_key(&from);
                let to_existed = self.list.label_color(&to_clean).is_some() && label_key(&to_clean) != from_key;
                let n = self.list.rename_label(&from, &to);
                self.touch();
                if self.highlight_label.as_deref().map(label_key) == Some(from_key) {
                    self.highlight_label = None;
                }
                self.forget_stale_highlight();
                let s = if n == 1 { "" } else { "s" };
                let note = if n == 0 {
                    (Severity::Warn, format!("Label \"{from}\" was not renamed."))
                } else if to_clean.is_empty() {
                    (Severity::Info, format!("Label \"{from}\" removed from {n} measurement{s}."))
                } else if to_existed {
                    let stored = self.canonical_label(&to_clean);
                    (Severity::Info, format!("{n} measurement{s} merged into \"{stored}\"."))
                } else {
                    let stored = self.canonical_label(&to_clean);
                    (Severity::Info, format!("Label \"{from}\" renamed to \"{stored}\" ({n} measurement{s})."))
                };
                (PanelEffect::None, Some(note))
            }
            MeasureAction::MergeLabels { from, into } => {
                let n = self.list.merge_labels(&from, &into);
                self.touch();
                self.forget_stale_highlight();
                if n == 0 {
                    (PanelEffect::None, Some((Severity::Warn, "Nothing to merge.".into())))
                } else {
                    let stored = self.canonical_label(&into);
                    let s = if n == 1 { "" } else { "s" };
                    (PanelEffect::None, Some((Severity::Info, format!("{n} measurement{s} merged into \"{stored}\"."))))
                }
            }
            MeasureAction::SelectLabel(label) => {
                self.highlight_label = Some(label).filter(|l| !label_key(l).is_empty());
                (PanelEffect::None, None)
            }
            MeasureAction::CopyGroups => match vol {
                Some(v) if !self.list.is_empty() => {
                    let text = groups_to_tsv(self.groups(v));
                    (PanelEffect::CopyText(text), Some((Severity::Info, "Per-label summary copied to the clipboard.".into())))
                }
                _ => (PanelEffect::None, Some((Severity::Warn, "There are no measurements to summarise.".into()))),
            },
            MeasureAction::ExportGroupsCsv => {
                if self.list.is_empty() {
                    (PanelEffect::None, Some((Severity::Warn, "There are no measurements to summarise.".into())))
                } else {
                    (PanelEffect::ExportGroupsCsv, None)
                }
            }
            MeasureAction::GoTo(id) => {
                self.go_to(id, vol);
                (PanelEffect::None, None)
            }
        }
    }

    /// Record that the measurement list changed (invalidates the cached summaries).
    pub fn touch(&mut self) {
        self.rev = self.rev.wrapping_add(1);
        self.groups_cache = None;
    }

    /// Per-label totals of the list, recomputed only after the list changed.
    pub fn groups(&mut self, vol: &Volume) -> &[LabelSummary] {
        let rev = self.rev;
        if self.groups_cache.as_ref().is_none_or(|(r, _)| *r != rev) {
            self.groups_cache = Some((rev, summarize(&self.list, &VoxelFrame::from_volume(vol))));
        }
        self.groups_cache.as_ref().map(|(_, g)| g.as_slice()).unwrap_or(&[])
    }

    /// Cached summaries without a volume (empty when none were computed for this revision).
    pub fn cached_groups(&self) -> &[LabelSummary] {
        match &self.groups_cache {
            Some((r, g)) if *r == self.rev => g,
            _ => &[],
        }
    }

    /// Stored spelling of `label` (the typed text when it is not in use).
    fn canonical_label(&self, label: &str) -> String {
        let key = label_key(label);
        self.list.labels().into_iter().find(|l| label_key(l) == key).unwrap_or_else(|| clean_label(label))
    }

    fn forget_stale_highlight(&mut self) {
        if let Some(h) = &self.highlight_label
            && self.list.label_color(h).is_none()
        {
            self.highlight_label = None;
        }
    }

    /// Save the per-label summary as CSV (used by the file dialog result).
    pub fn save_groups(&mut self, path: &std::path::Path, vol: &Volume) -> Result<usize, String> {
        let groups = self.groups(vol).to_vec();
        save_groups_csv(path, &groups).map_err(|e| e.to_string())?;
        Ok(groups.len())
    }

    /// True when `slice` is currently on screen (the single plane shown, or that plane's
    /// pane in the orthogonal views).
    pub fn is_shown(&self, slice: SliceRef) -> bool {
        (self.is_ortho() || self.plane == slice.axis) && self.index[axis_slot(slice.axis)] == slice.index
    }

    /// Show measurement `id` and select it. Single-plane mode switches to its plane and
    /// slice; the orthogonal views stay and the crosshair moves to the measurement.
    pub fn go_to(&mut self, id: u32, vol: Option<&Volume>) {
        let Some(m) = self.list.get(id) else { return };
        let slice = m.slice;
        let anchor = m.anchor.voxel;
        self.plane = slice.axis;
        if self.is_ortho() {
            for k in 0..3 {
                if anchor[k].is_finite() {
                    self.index[k] = anchor[k].round().max(0.0) as u32;
                }
            }
        }
        self.index[axis_slot(slice.axis)] = slice.index;
        if let Some(v) = vol {
            self.clamp(v);
        }
        self.selected = Some(id);
        self.hover_text = None;
    }

    /// Save the list as CSV (used by the file dialog result).
    pub fn save_csv(&self, path: &std::path::Path, vol: &Volume) -> Result<usize, String> {
        rvox_measure::save_csv(path, &self.list, &VoxelFrame::from_volume(vol)).map_err(|e| e.to_string())?;
        Ok(self.list.len())
    }

    /// Debug (`--demo-measurements`): four measurements on the middle XY slice of the phantom,
    /// made through the real measuring code. Selects the wand one.
    pub fn add_demo_measurements(&mut self, vol: &Volume) -> Result<usize, String> {
        let d = vol.dims();
        self.plane = Axis::Z;
        self.index[axis_slot(Axis::Z)] = d.z / 2;
        let slice = self.slice_ref();
        let (w, h) = (d.x as f32, d.y as f32);
        let p = |fx: f32, fy: f32| SlicePoint::new(fx * w, fy * h);
        let wave: Vec<SlicePoint> = (0..=24)
            .map(|i| {
                let t = i as f32 / 24.0;
                p(0.18 + 0.44 * t, 0.78 + 0.05 * (t * std::f32::consts::TAU * 1.5).sin())
            })
            .collect();
        let drafts = [
            Draft::Line { a: p(0.10, 0.31), b: p(0.90, 0.31) },
            Draft::Freehand { points: wave },
            Draft::Polygon { points: vec![p(0.25, 0.37), p(0.45, 0.30), p(0.50, 0.48), p(0.28, 0.52)] },
            Draft::Wand { seed: p(0.74, 0.50) },
        ];
        let mut last = None;
        for dr in &drafts {
            let m = measure(vol, slice, dr, &self.opts).map_err(|e| e.to_string())?;
            last = Some(self.list.push(m));
        }
        // Shared labels: the marker ball outlined on five XY slices (the middle one above and two
        // and four slices to either side), two other shapes share "specimen", the polygon stays unlabelled.
        let wand_seed = p(0.74, 0.50);
        let mid = d.z / 2;
        let mut ball = vec![];
        if let Some(w) = last {
            ball.push(w);
        }
        for off in [-4i64, -2, 2, 4] {
            let z = (mid as i64 + off).clamp(0, d.z as i64 - 1) as u32;
            let sl = SliceRef { axis: Axis::Z, index: z };
            let m = measure(vol, sl, &Draft::Wand { seed: wand_seed }, &self.opts).map_err(|e| e.to_string())?;
            ball.push(self.list.push(m));
        }
        for id in ball {
            self.list.set_label(id, "marker ball");
        }
        let ids: Vec<u32> = self.list.items.iter().filter(|m| m.slice == slice && matches!(m.kind, rvox_measure::Kind::Line | rvox_measure::Kind::Freehand)).map(|m| m.id).collect();
        for id in ids {
            self.list.set_label(id, "specimen");
        }
        self.touch();
        self.selected = last;
        Ok(self.list.len())
    }
}

impl SliceTab {
    /// Debug (`--demo-measurements`): one more measurement on the middle XZ slice (wand on the
    /// cube) and one on the middle YZ slice (a line), so every orthogonal pane has an overlay.
    /// Does not change the selection or the crosshair.
    pub fn add_demo_measurements_orthogonal(&mut self, vol: &Volume) -> Result<usize, String> {
        let d = vol.dims();
        let xz = SliceRef { axis: Axis::Y, index: d.y / 2 };
        let yz = SliceRef { axis: Axis::X, index: d.x / 2 };
        let p = |w: u32, h: u32, fx: f32, fy: f32| SlicePoint::new(fx * w as f32, fy * h as f32);
        let jobs = [
            (xz, Draft::Wand { seed: p(d.x, d.z, 0.50, 0.76) }, "cube"),
            (yz, Draft::Line { a: p(d.y, d.z, 0.20, 0.30), b: p(d.y, d.z, 0.80, 0.30) }, "yz width"),
        ];
        for (slice, draft, label) in jobs {
            let m = measure(vol, slice, &draft, &self.opts).map_err(|e| e.to_string())?;
            let id = self.list.push(m);
            self.list.set_label(id, label);
        }
        self.touch();
        Ok(self.list.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::phantom;

    fn vol(n: u32) -> Volume {
        phantom::cube(n)
    }

    #[test]
    fn starts_in_the_middle_and_remembers_index_per_plane() {
        let v = Volume::from_u8(Dims::new(10, 20, 30), [1.0; 3], vec![0; 6000]).unwrap();
        let mut t = SliceTab::new();
        assert!(t.on_volume(Some(&v)).is_none());
        assert_eq!(t.index, [5, 10, 15]);
        assert_eq!(t.slice_ref(), SliceRef { axis: Axis::Z, index: 15 });
        t.set_index(3, &v);
        t.set_plane(Axis::X, Some(&v));
        assert_eq!(t.current_index(), 5);
        t.step(100, &v);
        assert_eq!(t.current_index(), 9);
        t.step(-100, &v);
        assert_eq!(t.current_index(), 0);
        t.set_plane(Axis::Z, Some(&v));
        assert_eq!(t.current_index(), 3, "per-plane index is remembered");
        t.set_index(99, &v);
        assert_eq!(t.current_index(), 29);
    }

    #[test]
    fn list_survives_same_volume_but_not_a_different_one() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.add_demo_measurements(&v).unwrap();
        assert_eq!(t.list.len(), 8);
        assert!(t.on_volume(Some(&v.clone())).is_none());
        assert_eq!(t.list.len(), 8);
        // Different size.
        let (note, len) = (t.on_volume(Some(&vol(24))), t.list.len());
        assert_eq!(len, 0);
        let (sev, text) = note.unwrap();
        assert_eq!(sev, Severity::Warn);
        assert!(text.contains("8 measurements dropped"), "{text}");
        assert_eq!(t.selected, None);
        assert_eq!(t.index, [12, 12, 12]);
    }

    #[test]
    fn roi_decimation_and_dataset_changes_drop_the_list() {
        let base = vol(16);
        let variants: Vec<Volume> = vec![
            {
                let mut v = base.clone();
                v.meta.decimation = 2;
                v
            },
            {
                let mut v = base.clone();
                v.meta.roi = Some(Roi { x0: 1, y0: 0, z0: 0, x1: 17, y1: 16, z1: 16 });
                v
            },
            {
                let mut v = base.clone();
                v.meta.name = "other".into();
                v
            },
        ];
        for nv in variants {
            let mut t = SliceTab::new();
            t.on_volume(Some(&base));
            t.add_demo_measurements(&base).unwrap();
            let note = t.on_volume(Some(&nv));
            assert!(t.list.is_empty());
            assert!(note.unwrap().1.contains("8 measurements"));
        }
        // Empty list: nothing to report.
        let mut t = SliceTab::new();
        t.on_volume(Some(&base));
        assert!(t.on_volume(Some(&vol(8))).is_none());
        // No volume: state untouched.
        t.add_demo_measurements(&vol(8)).unwrap();
        assert!(t.on_volume(None).is_none());
        assert_eq!(t.list.len(), 8);
    }

    #[test]
    fn texture_key_changes_only_for_relevant_inputs() {
        let v = vol(16);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        let w = [0.1, 0.9];
        let k = t.texture_key(1, w, 5);
        assert_eq!(k, t.texture_key(1, w, 6), "lut generation is ignored in grey mode");
        assert_ne!(k, t.texture_key(2, w, 5));
        assert_ne!(k, t.texture_key(1, [0.1, 0.8], 5));
        t.colours = true;
        let kc = t.texture_key(1, w, 5);
        assert_ne!(k, kc);
        assert_ne!(kc, t.texture_key(1, w, 6));
        t.step(1, &v);
        assert_ne!(kc, t.texture_key(1, w, 5));
        t.set_plane(Axis::Y, Some(&v));
        assert_eq!(t.texture_key(1, w, 5).axis, Axis::Y);
    }

    #[test]
    fn finished_shapes_are_measured_selected_and_errors_reported() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        let line = Draft::Line { a: SlicePoint::new(2.0, 5.0), b: SlicePoint::new(30.0, 5.0) };
        let out = SliceViewOutput { finished: Some(line), ..Default::default() };
        let (sev, text) = t.apply_viewer_output(&out, &v, false).unwrap();
        assert_eq!(sev, Severity::Info);
        assert!(text.starts_with("Measurement 1"), "{text}");
        assert_eq!((t.list.len(), t.selected), (1, Some(1)));
        let m = t.list.get(1).unwrap();
        assert!((m.length_um.unwrap() - 280.0).abs() < 1e-6, "28 px of 10 um");
        // Zero-length line: Err becomes a warning, nothing is added.
        let bad = Draft::Line { a: SlicePoint::new(2.0, 5.0), b: SlicePoint::new(2.0, 5.0) };
        let out = SliceViewOutput { finished: Some(bad), ..Default::default() };
        let (sev, _) = t.apply_viewer_output(&out, &v, false).unwrap();
        assert_eq!((sev, t.list.len()), (Severity::Warn, 1));
        // Preview only: ignored.
        let line = Draft::Line { a: SlicePoint::new(2.0, 5.0), b: SlicePoint::new(30.0, 5.0) };
        let out = SliceViewOutput { finished: Some(line), ..Default::default() };
        assert_eq!(t.apply_viewer_output(&out, &v, true).unwrap().0, Severity::Warn);
        assert_eq!(t.list.len(), 1);
    }

    #[test]
    fn clicks_hover_and_slice_delta() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.selected = Some(1);
        t.apply_viewer_output(&SliceViewOutput { clicked_blank: true, ..Default::default() }, &v, false);
        assert_eq!(t.selected, None);
        t.apply_viewer_output(&SliceViewOutput { clicked_measurement: Some(3), ..Default::default() }, &v, false);
        assert_eq!(t.selected, Some(3));
        let out = SliceViewOutput { slice_delta: 3, hover: Some(SlicePoint::new(16.5, 16.5)), ..Default::default() };
        t.apply_viewer_output(&out, &v, false);
        assert_eq!(t.current_index(), 19);
        let text = t.hover_text.clone().unwrap();
        assert!(text.starts_with("val ") && text.contains("\u{b5}m") && text.contains("src"), "{text}");
        t.apply_viewer_output(&SliceViewOutput::default(), &v, false);
        assert_eq!(t.hover_text, None);
    }

    #[test]
    fn panel_actions() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.add_demo_measurements(&v).unwrap();
        assert_eq!(t.selected, Some(4));
        t.apply_panel_action(MeasureAction::Select(Some(2)), Some(&v));
        assert_eq!(t.selected, Some(2));
        t.apply_panel_action(MeasureAction::Select(Some(99)), Some(&v));
        assert_eq!(t.selected, None);
        // GoTo switches plane and slice.
        t.set_plane(Axis::X, Some(&v));
        t.set_index(1, &v);
        t.apply_panel_action(MeasureAction::Rename(2, "condyle\twidth".into()), Some(&v));
        assert_eq!(t.list.get(2).unwrap().label, "condyle width");
        assert_eq!(t.selected, None, "renaming does not change the selection");
        t.apply_panel_action(MeasureAction::Rename(99, "nobody".into()), Some(&v));
        t.apply_panel_action(MeasureAction::GoTo(3), Some(&v));
        assert_eq!((t.slice_ref(), t.selected), (SliceRef { axis: Axis::Z, index: 16 }, Some(3)));
        // Copy gives a TSV with a header and one line per measurement.
        let (eff, note) = t.apply_panel_action(MeasureAction::CopyTable, Some(&v));
        let PanelEffect::CopyText(s) = eff else { panic!("{eff:?}") };
        assert_eq!(s.lines().count(), 9);
        assert!(note.is_some());
        assert_eq!(t.apply_panel_action(MeasureAction::ExportCsv, Some(&v)).0, PanelEffect::ExportCsv);
        // Delete, then clear.
        t.apply_panel_action(MeasureAction::Delete(3), Some(&v));
        assert_eq!((t.list.len(), t.selected), (7, None));
        t.apply_panel_action(MeasureAction::Clear, Some(&v));
        assert!(t.list.is_empty());
        assert_eq!(t.apply_panel_action(MeasureAction::ExportCsv, Some(&v)).0, PanelEffect::None);
        assert!(matches!(t.apply_panel_action(MeasureAction::CopyTable, Some(&v)).0, PanelEffect::None));
    }

    #[test]
    fn demo_shares_labels_and_leaves_one_unlabelled() {
        let v = vol(128);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.add_demo_measurements(&v).unwrap();
        assert_eq!(t.list.labels(), ["marker ball", "specimen"]);
        let zs: Vec<u32> = t.list.ids_with_label("marker ball").iter().map(|i| t.list.get(*i).unwrap().slice.index).collect();
        assert_eq!(zs, [64, 60, 62, 66, 68]);
        assert_eq!(t.list.ids_with_label("specimen").len(), 2);
        assert_eq!(t.list.items.iter().filter(|m| m.label.is_empty()).count(), 1);
        let g = t.groups(&v).to_vec();
        let ball = g.iter().find(|g| g.label == "marker ball").unwrap();
        let vol_um3 = ball.volume_um3.unwrap();
        assert!((vol_um3 / 3.55e6 - 1.0).abs() < 0.06, "volume {vol_um3}");
    }

    #[test]
    fn label_actions_report_and_keep_the_cache_fresh() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.add_demo_measurements(&v).unwrap();
        let n_groups = t.groups(&v).len();
        // Typing an existing label in another case joins it and says so.
        let (_, note) = t.apply_panel_action(MeasureAction::Rename(3, "SPECIMEN".into()), Some(&v));
        assert_eq!(note.unwrap().1, "Joined existing label \"specimen\"");
        assert_eq!(t.list.ids_with_label("specimen").len(), 3);
        assert_eq!(t.groups(&v).len(), n_groups - 1, "the unlabelled group is gone");
        // A fresh label is a plain note.
        let (_, note) = t.apply_panel_action(MeasureAction::Rename(3, "poly".into()), Some(&v));
        assert!(note.unwrap().1.contains("labelled \"poly\""));
        // Rename a group; then rename onto an existing one = merge.
        let (_, note) = t.apply_panel_action(MeasureAction::RenameLabel { from: "poly".into(), to: "polygon".into() }, Some(&v));
        assert!(note.unwrap().1.contains("renamed to \"polygon\""));
        let (_, note) = t.apply_panel_action(MeasureAction::RenameLabel { from: "polygon".into(), to: "SPECIMEN".into() }, Some(&v));
        assert_eq!(note.unwrap().1, "1 measurement merged into \"specimen\".");
        let (_, note) = t.apply_panel_action(MeasureAction::MergeLabels { from: vec!["specimen".into()], into: "marker ball".into() }, Some(&v));
        assert_eq!(note.unwrap().1, "3 measurements merged into \"marker ball\".");
        assert_eq!(t.list.labels(), ["marker ball"]);
        assert_eq!(t.groups(&v).iter().find(|g| g.label == "marker ball").unwrap().ids.len(), 8);
        let (sev, _) = t.apply_panel_action(MeasureAction::MergeLabels { from: vec!["nothing".into()], into: "marker ball".into() }, Some(&v)).1.unwrap();
        assert_eq!(sev, Severity::Warn);
        // Highlight is state only and is forgotten when its label disappears.
        t.apply_panel_action(MeasureAction::SelectLabel("marker ball".into()), Some(&v));
        assert_eq!(t.highlight_label.as_deref(), Some("marker ball"));
        t.apply_panel_action(MeasureAction::RenameLabel { from: "marker ball".into(), to: "".into() }, Some(&v));
        assert_eq!(t.highlight_label, None);
        // Summaries: copy and export.
        let (eff, _) = t.apply_panel_action(MeasureAction::CopyGroups, Some(&v));
        assert!(matches!(eff, PanelEffect::CopyText(ref s) if s.lines().count() >= 2), "{eff:?}");
        assert_eq!(t.apply_panel_action(MeasureAction::ExportGroupsCsv, Some(&v)).0, PanelEffect::ExportGroupsCsv);
        let path = std::env::temp_dir().join("rvox_groups_test.csv");
        assert!(t.save_groups(&path, &v).is_ok());
        let _ = std::fs::remove_file(&path);
        t.apply_panel_action(MeasureAction::Clear, Some(&v));
        assert_eq!(t.apply_panel_action(MeasureAction::ExportGroupsCsv, Some(&v)).0, PanelEffect::None);
        assert!(matches!(t.apply_panel_action(MeasureAction::CopyGroups, Some(&v)).0, PanelEffect::None));
        assert!(t.groups(&v).is_empty() || t.groups(&v).iter().all(|g| g.ids.is_empty()));
    }

    #[test]
    fn new_measurements_get_the_label_to_apply() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        let sl = SliceRef { axis: Axis::Z, index: 10 };
        let wand = |x: f32| Draft::Wand { seed: SlicePoint::new(x, 16.0) };
        assert!(!is_ragged(&measure(&v, sl, &wand(23.0), &t.opts).unwrap()), "a clean phantom region is not ragged");
        t.measure_draft(&v, sl, &wand(23.0));
        assert!(t.list.get(1).unwrap().label.is_empty(), "no label while the field is empty");
        t.new_label = "  ball ".into();
        let note = t.measure_draft(&v, sl, &wand(23.0)).unwrap();
        assert!(note.1.contains("[ball]"), "{}", note.1);
        t.new_label = "BALL".into();
        t.measure_draft(&v, SliceRef { axis: Axis::Z, index: 12 }, &wand(23.0));
        assert_eq!(t.list.ids_with_label("ball"), [2, 3]);
        assert_eq!(t.list.get(3).unwrap().label, "ball", "joins the existing spelling");
        t.new_label.clear();
        t.measure_draft(&v, sl, &wand(23.0));
        assert!(t.list.get(4).unwrap().label.is_empty());
        assert_eq!(t.groups(&v).iter().find(|g| g.label == "ball").unwrap().ids.len(), 2);
    }

    #[test]
    fn clicking_a_list_row_jumps_only_when_the_measurement_is_off_screen() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.add_demo_measurements(&v).unwrap(); // four on XY slice 16
        let home = SliceRef { axis: Axis::Z, index: 16 };
        // Already visible: selecting changes nothing but the selection.
        t.apply_panel_action(MeasureAction::Select(Some(1)), Some(&v));
        assert_eq!((t.slice_ref(), t.selected), (home, Some(1)));
        // Another slice of the same plane: jump back.
        t.set_index(3, &v);
        assert!(!t.is_shown(home));
        t.apply_panel_action(MeasureAction::Select(Some(2)), Some(&v));
        assert_eq!((t.slice_ref(), t.selected), (home, Some(2)));
        // Another plane: switch plane and slice.
        t.set_plane(Axis::X, Some(&v));
        t.apply_panel_action(MeasureAction::Select(Some(3)), Some(&v));
        assert_eq!((t.slice_ref(), t.selected), (home, Some(3)));
        // Deselecting or an unknown id never moves the view.
        t.set_index(5, &v);
        t.apply_panel_action(MeasureAction::Select(None), Some(&v));
        t.apply_panel_action(MeasureAction::Select(Some(99)), Some(&v));
        assert_eq!((t.current_index(), t.selected), (5, None));

        // Orthogonal views: stay in Ortho; a visible measurement does not move the crosshair,
        // an off-screen one moves it to the measurement.
        t.set_layout(Layout::Ortho, Some(&v));
        t.go_to(4, Some(&v));
        let at = t.index;
        t.set_index_of(Axis::X, 2, &v); // only the YZ pane moved; XY slice 16 is still shown
        t.apply_panel_action(MeasureAction::Select(Some(1)), Some(&v));
        assert_eq!(t.index[axis_slot(Axis::X)], 2, "visible measurement: crosshair untouched");
        t.set_index_of(Axis::Z, 1, &v);
        t.apply_panel_action(MeasureAction::Select(Some(4)), Some(&v));
        assert!(t.is_ortho());
        assert_eq!((t.index, t.selected), (at, Some(4)));
    }

    #[test]
    fn preview_forces_the_pointer_tool() {
        let mut t = SliceTab::new();
        t.tool = Tool::Wand;
        t.enforce_preview(false);
        assert_eq!(t.tool, Tool::Wand);
        t.enforce_preview(true);
        assert_eq!(t.tool, Tool::Pointer);
    }

    #[test]
    fn source_slice_follows_decimation_and_roi() {
        let mut v = Volume::from_u8(Dims::new(4, 4, 4), [10.0; 3], vec![0; 64]).unwrap();
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        assert_eq!(t.source_slice(&v), None);
        v.meta.decimation = 2;
        v.meta.roi = Some(Roi { x0: 100, y0: 200, z0: 300, x1: 108, y1: 208, z1: 308 });
        t.set_index(3, &v);
        assert_eq!(t.source_slice(&v), Some(307)); // source voxel 306.5 rounds to 307
    }

    #[test]
    fn demo_measurements_match_the_phantom() {
        let v = vol(128);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        assert_eq!(t.add_demo_measurements(&v).unwrap(), 8);
        let wand = t.list.get(4).unwrap();
        assert_eq!(t.selected, Some(4));
        let area = wand.area_um2.unwrap();
        let expect = std::f64::consts::PI * 115.2f64.powi(2);
        assert!((area / expect - 1.0).abs() < 0.08, "area {area} vs {expect}");
        assert!((wand.anchor.um[0] - 947.0).abs() < 15.0 && (wand.anchor.um[1] - 640.0).abs() < 15.0 && (wand.anchor.um[2] - 640.0).abs() < 15.0, "{:?}", wand.anchor.um);
        assert!((t.list.get(1).unwrap().length_um.unwrap() - 1024.0).abs() < 1.0);
    }

    #[test]
    fn layout_enum_and_switching() {
        let v = vol(16);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        assert_eq!(t.layout, Layout::Single);
        t.set_layout(Layout::Ortho, Some(&v));
        assert!(t.is_ortho());
        assert_eq!(t.index, [8, 8, 8], "the per-axis indices are the crosshair");
        t.set_layout(Layout::Single, Some(&v));
        assert!(!t.is_ortho());
        assert_eq!(ORTHO_PANES.map(plane_label), ["XY", "XZ", "YZ"]);
    }

    #[test]
    fn picking_a_point_moves_the_crosshair_and_back_for_every_axis() {
        let counts = [20, 30, 40];
        let idx = [5, 6, 7];
        // XY pane (u = x, v = y): z stays.
        let n = pick_indices(Axis::Z, SlicePoint::new(10.7, 20.2), idx, counts);
        assert_eq!(n, [10, 20, 7]);
        assert_eq!(pane_cross_uv(Axis::Z, n), (10.5, 20.5));
        // XZ pane (u = x, v = z): y stays.
        let n = pick_indices(Axis::Y, SlicePoint::new(3.5, 39.9), idx, counts);
        assert_eq!(n, [3, 6, 39]);
        assert_eq!(pane_cross_uv(Axis::Y, n), (3.5, 39.5));
        // YZ pane (u = y, v = z): x stays.
        let n = pick_indices(Axis::X, SlicePoint::new(29.0, 0.1), idx, counts);
        assert_eq!(n, [5, 29, 0]);
        assert_eq!(pane_cross_uv(Axis::X, n), (29.5, 0.5));
        // The other two panes show lines at the new place: XY sees x and y, XZ x and z, YZ y and z.
        let n = [10, 20, 7];
        assert_eq!(pane_cross_uv(Axis::Y, n), (10.5, 7.5));
        assert_eq!(pane_cross_uv(Axis::X, n), (20.5, 7.5));
        // Clamping at the edges, NaN keeps the old index.
        assert_eq!(pick_indices(Axis::Z, SlicePoint::new(-5.0, 1e9), idx, counts), [0, 29, 7]);
        assert_eq!(pick_indices(Axis::Z, SlicePoint::new(20.0, 30.0), idx, counts), [19, 29, 7]);
        assert_eq!(pick_indices(Axis::X, SlicePoint::new(f32::NAN, f32::INFINITY), idx, counts), [5, 6, 7]);
        assert_eq!(pick_indices(Axis::Z, SlicePoint::new(3.0, 3.0), idx, [0, 0, 0]), [0, 0, 7]);
    }

    #[test]
    fn crosshair_lines_carry_the_colour_of_the_plane_they_mark() {
        let c = pane_crosshair(Axis::Z, [1, 2, 3]);
        assert_eq!((c.u, c.v), (1.5, 2.5));
        assert_eq!((c.vertical, c.horizontal), (plane_color(Axis::X), plane_color(Axis::Y)));
        let c = pane_crosshair(Axis::Y, [1, 2, 3]);
        assert_eq!((c.vertical, c.horizontal), (plane_color(Axis::X), plane_color(Axis::Z)));
        let c = pane_crosshair(Axis::X, [1, 2, 3]);
        assert_eq!((c.u, c.v, c.vertical, c.horizontal), (2.5, 3.5, plane_color(Axis::Y), plane_color(Axis::Z)));
    }

    #[test]
    fn stepping_one_pane_and_picking_through_apply_pane_output() {
        let v = Volume::from_u8(Dims::new(10, 20, 30), [1.0; 3], vec![0; 6000]).unwrap();
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.set_layout(Layout::Ortho, Some(&v));
        assert_eq!(t.index, [5, 10, 15]);
        t.step_axis(Axis::Y, 3, &v);
        assert_eq!(t.index, [5, 13, 15]);
        t.step_axis(Axis::X, -100, &v);
        t.step_axis(Axis::Z, 100, &v);
        assert_eq!(t.index, [0, 13, 29]);
        // Wheel in the XZ pane steps y.
        let out = SliceViewOutput { slice_delta: -2, ..Default::default() };
        t.apply_pane_output(Axis::Y, &out, &v, false);
        assert_eq!(t.index, [0, 11, 29]);
        // Pointer pick in the YZ pane (u = y, v = z) sets y and z, not x.
        let out = SliceViewOutput { picked: Some(SlicePoint::new(4.2, 7.9)), ..Default::default() };
        t.apply_pane_output(Axis::X, &out, &v, false);
        assert_eq!(t.index, [0, 4, 7]);
        // A drawing tool ignores the pick; single layout too.
        let out = SliceViewOutput { picked: Some(SlicePoint::new(1.0, 1.0)), ..Default::default() };
        t.tool = Tool::Line;
        t.apply_pane_output(Axis::X, &out, &v, false);
        t.tool = Tool::Pointer;
        t.set_layout(Layout::Single, Some(&v));
        t.apply_viewer_output(&out, &v, false);
        assert_eq!(t.index, [0, 4, 7]);
    }

    #[test]
    fn finished_shapes_in_a_pane_are_measured_on_that_panes_slice() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.set_layout(Layout::Ortho, Some(&v));
        t.tool = Tool::Line;
        t.index = [10, 20, 30];
        let line = Draft::Line { a: SlicePoint::new(2.0, 5.0), b: SlicePoint::new(30.0, 5.0) };
        let out = SliceViewOutput { finished: Some(line), ..Default::default() };
        t.apply_pane_output(Axis::Y, &out, &v, false);
        assert_eq!(t.list.get(1).unwrap().slice, SliceRef { axis: Axis::Y, index: 20 });
        t.apply_pane_output(Axis::X, &out, &v, false);
        assert_eq!(t.list.get(2).unwrap().slice, SliceRef { axis: Axis::X, index: 10 });
        assert_eq!(t.list.len(), 2, "one shared list");
        // Preview only: refused.
        assert_eq!(t.apply_pane_output(Axis::Z, &out, &v, true).unwrap().0, Severity::Warn);
        assert_eq!(t.list.len(), 2);
    }

    #[test]
    fn hover_text_follows_the_hovered_pane() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.set_layout(Layout::Ortho, Some(&v));
        t.begin_ortho_frame();
        t.apply_pane_output(Axis::Z, &SliceViewOutput::default(), &v, false);
        t.apply_pane_output(Axis::Y, &SliceViewOutput { hover: Some(SlicePoint::new(16.5, 16.5)), ..Default::default() }, &v, false);
        t.apply_pane_output(Axis::X, &SliceViewOutput::default(), &v, false);
        assert!(t.hover_text.as_deref().is_some_and(|s| s.starts_with("val ")), "{:?}", t.hover_text);
        t.begin_ortho_frame();
        assert_eq!(t.hover_text, None);
    }

    #[test]
    fn only_one_pane_keeps_a_shape_in_progress() {
        assert_eq!(resolve_active_draft(None, [false; 3]), (None, [false; 3]));
        assert_eq!(resolve_active_draft(None, [false, true, false]), (Some(1), [false; 3]));
        assert_eq!(resolve_active_draft(Some(1), [false, true, false]), (Some(1), [false; 3]));
        // Drawing starts in pane 2 while pane 1 still has a polygon: pane 1 gives up.
        assert_eq!(resolve_active_draft(Some(1), [false, true, true]), (Some(2), [false, true, false]));
        assert_eq!(resolve_active_draft(Some(0), [true, true, true]), (Some(1), [true, false, true]));
        // The owner finished.
        assert_eq!(resolve_active_draft(Some(2), [false; 3]), (None, [false; 3]));
    }

    #[test]
    fn go_to_in_ortho_keeps_the_layout_and_moves_the_crosshair_to_the_anchor() {
        let v = vol(32);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.add_demo_measurements(&v).unwrap();
        t.add_demo_measurements_orthogonal(&v).unwrap();
        assert_eq!(t.list.len(), 10);
        assert_eq!(t.selected, Some(4), "demo selection is the wand on XY");
        t.set_layout(Layout::Ortho, Some(&v));
        t.index = [1, 2, 3];
        t.apply_panel_action(MeasureAction::GoTo(9), Some(&v)); // wand on the XZ slice y = 16
        let m = t.list.get(9).unwrap();
        assert_eq!(m.slice, SliceRef { axis: Axis::Y, index: 16 });
        assert!(t.is_ortho());
        assert_eq!((t.plane, t.selected), (Axis::Y, Some(9)));
        assert_eq!(t.index[1], 16);
        for k in [0, 2] {
            assert_eq!(t.index[k], m.anchor.voxel[k].round() as u32);
        }
        // The cube is at z = 0.76 of the volume.
        assert!((t.index[2] as f32 / 32.0 - 0.76).abs() < 0.08, "{:?}", t.index);
        // Single layout: only the slice changes, as before.
        t.set_layout(Layout::Single, Some(&v));
        t.index = [1, 2, 3];
        t.apply_panel_action(MeasureAction::GoTo(9), Some(&v));
        assert_eq!(t.index, [1, 16, 3]);
    }

    #[test]
    fn per_pane_texture_keys_change_only_for_the_panes_that_must_redraw() {
        let v = vol(16);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.set_layout(Layout::Ortho, Some(&v));
        let w = [0.1, 0.9];
        let keys = |t: &SliceTab| ORTHO_PANES.map(|a| t.texture_key_for(a, 1, w, 5));
        let before = keys(&t);
        // Dragging the crosshair in the XY pane (changes x and y): only XZ (y) and YZ (x) redraw.
        t.pick(Axis::Z, SlicePoint::new(3.5, 4.5), &v);
        let after = keys(&t);
        assert_eq!(before[0], after[0]);
        assert_ne!(before[1], after[1]);
        assert_ne!(before[2], after[2]);
        // Stepping the XZ pane changes only its own image.
        t.step_axis(Axis::Y, 1, &v);
        let after2 = keys(&t);
        assert_eq!((after[0], after[2]), (after2[0], after2[2]));
        assert_ne!(after[1], after2[1]);
        // Hover / crosshair visibility / tool never matter.
        t.crosshair = false;
        t.tool = Tool::Wand;
        assert_eq!(after2, keys(&t));
        // Window and volume apply to all.
        for a in ORTHO_PANES {
            assert_ne!(t.texture_key_for(a, 1, w, 5), t.texture_key_for(a, 2, w, 5));
            assert_ne!(t.texture_key_for(a, 1, w, 5), t.texture_key_for(a, 1, [0.2, 0.9], 5));
        }
        // The single-plane key is the key of that plane.
        assert_eq!(t.texture_key(1, w, 5), t.texture_key_for(t.plane, 1, w, 5));
    }

    #[test]
    fn source_slice_per_axis() {
        let mut v = Volume::from_u8(Dims::new(4, 4, 4), [10.0; 3], vec![0; 64]).unwrap();
        v.meta.decimation = 2;
        v.meta.roi = Some(Roi { x0: 100, y0: 200, z0: 300, x1: 108, y1: 208, z1: 308 });
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.index = [0, 1, 2];
        // Loaded voxel i is source voxel origin + i*2 + 0.5 (its centre).
        assert_eq!(t.source_slice_of(Axis::X, &v), Some(101)); // 100.5
        assert_eq!(t.source_slice_of(Axis::Y, &v), Some(203)); // 202.5
        assert_eq!(t.source_slice_of(Axis::Z, &v), Some(305)); // 304.5
    }

    #[test]
    fn grid_layout_is_a_clean_two_by_two() {
        let g = 4.0;
        for (avail, phys) in [(vec2(1000.0, 700.0), [1280.0, 1280.0, 1280.0]), (vec2(900.0, 900.0), [100.0, 400.0, 250.0]), (vec2(300.0, 200.0), [1.0, 1.0, 1.0])] {
            let [xy, xz, yz, ro] = ortho_layout(avail, phys, g);
            for r in [xy, xz, yz, ro] {
                assert!(r.width() > 0.0 && r.height() > 0.0 && r.min.x >= 0.0 && r.min.y >= 0.0, "{r:?}");
                assert!(r.max.x <= avail.x + 0.01 && r.max.y <= avail.y + 0.01, "{r:?} outside {avail:?}");
            }
            // x axes line up (XZ under XY), rows and columns share edges with a gutter.
            assert_eq!((xy.min.x, xy.max.x), (xz.min.x, xz.max.x));
            assert_eq!((xy.min.y, xy.max.y), (yz.min.y, yz.max.y));
            assert_eq!((yz.min.x, yz.max.x), (ro.min.x, ro.max.x));
            assert_eq!((xz.min.y, xz.max.y), (ro.min.y, ro.max.y));
            assert!((yz.min.x - xy.max.x - g).abs() < 0.01 && (xz.min.y - xy.max.y - g).abs() < 0.01);
        }
        // Proportional: equal physical sizes give equal cells.
        let [xy, xz, yz, _] = ortho_layout(vec2(1000.0, 1000.0), [100.0, 100.0, 100.0], 4.0);
        assert!((xy.width() - yz.width()).abs() < 0.01 && (xy.height() - xz.height()).abs() < 0.01);
        // Degenerate input never panics.
        let _ = ortho_layout(vec2(0.0, 0.0), [0.0, f64::NAN, -1.0], f32::NAN);
        let _ = ortho_layout(vec2(f32::NAN, 50.0), [1.0, 1.0, 1.0], 4.0);
    }

    #[test]
    fn readout_shows_position_and_value() {
        let v = vol(64);
        let lines = readout_lines(&v, [47, 32, 32]);
        assert_eq!(lines[0], "Crosshair voxel  x 47  y 32  z 32");
        assert!(lines.iter().any(|l| l.starts_with("Position") && l.contains("\u{b5}m")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Source dataset voxel")));
        // Inside the dense ball (0.74, 0.5, 0.5): value 250.
        assert!(lines.iter().any(|l| l == "Value  250"), "{lines:?}");
    }

    #[test]
    fn ortho_demo_measurements_land_on_the_middle_slices() {
        let v = vol(64);
        let mut t = SliceTab::new();
        t.on_volume(Some(&v));
        t.add_demo_measurements(&v).unwrap();
        assert_eq!(t.add_demo_measurements_orthogonal(&v).unwrap(), 10);
        assert_eq!(t.list.get(9).unwrap().slice, SliceRef { axis: Axis::Y, index: 32 });
        assert_eq!(t.list.get(10).unwrap().slice, SliceRef { axis: Axis::X, index: 32 });
        assert_eq!((t.list.get(9).unwrap().label.as_str(), t.list.get(10).unwrap().label.as_str()), ("cube", "yz width"));
        assert_eq!(t.selected, Some(4));
    }
}
