//! The "Measure" side-panel section: tool selector, options, readout and the measurement table.

use crate::format::{format_area_um2, format_length_um, or_dash, plane_name, sig_digits};
use crate::labels::{GroupRow, format_volume_um3, group_rows, is_ticked, label_color32, merge_choice, merge_targets, prune_ticks, set_tick, suggest_labels};
use egui::{Align, Button, Color32, ComboBox, DragValue, Key, Label, Layout, Modifiers, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, vec2};
use rvox_ui_help::{info_button, tip, tip_with};
use rvox_measure::{LabelSummary, MAX_WAND_SMOOTH, MeasureList, MeasureOptions, Measurement, Tool, clean_label, label_key};

/// What the user asked for in the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeasureAction {
    /// Select a measurement (`None` = deselect).
    Select(Option<u32>),
    Delete(u32),
    Clear,
    CopyTable,
    ExportCsv,
    /// Jump to that measurement's slice.
    GoTo(u32),
    /// The user committed (Enter, focus loss, or a click in the suggestion popup) a new label for
    /// measurement `id`: apply `MeasureList::set_label(id, &text)`. Sent once per edit, never per keystroke.
    Rename(u32, String),
    /// Rename a label on all its measurements (`MeasureList::rename_label`); when `to` is an
    /// existing label this merges the two (the panel has already asked for confirmation).
    RenameLabel { from: String, to: String },
    /// Merge all labels in `from` into `into` (`MeasureList::merge_labels`).
    MergeLabels { from: Vec<String>, into: String },
    /// The user clicked a group's label in the "By label" view; the application may highlight
    /// the group. Safe to ignore.
    SelectLabel(String),
    /// Copy the per-label summary (`rvox_measure::groups_to_tsv`) to the clipboard.
    CopyGroups,
    /// Ask where to save the per-label summary CSV (`rvox_measure::save_groups_csv`).
    ExportGroupsCsv,
}

/// Which list the panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ListView {
    /// One flat table of all measurements.
    #[default]
    All,
    /// One collapsible block per label.
    ByLabel,
}

/// Extra, optional inputs of [`measure_panel_with`].
#[derive(Clone, Copy, Debug, Default)]
pub struct MeasurePanelExtras<'a> {
    /// Per-label totals (`rvox_measure::summarize`). Empty: the "By label" view builds the
    /// membership itself from the list and shows only counts.
    pub groups: &'a [LabelSummary],
}

/// An uncommitted edit of one measurement's label field (internal).
#[derive(Clone, Debug, PartialEq)]
pub struct LabelEdit {
    pub id: u32,
    pub buffer: String,
    /// Highlighted suggestion (Up / Down).
    pub sel: Option<usize>,
}

/// An open rename of a whole label (internal).
#[derive(Clone, Debug, PartialEq)]
pub struct GroupRename {
    pub from: String,
    pub buffer: String,
    pub focus_pending: bool,
}

/// Coordinate system of the x, y, z columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CoordSystem {
    #[default]
    Um,
    SourceVoxel,
    LoadedVoxel,
}

impl CoordSystem {
    pub const ALL: [CoordSystem; 3] = [CoordSystem::Um, CoordSystem::SourceVoxel, CoordSystem::LoadedVoxel];
    pub fn label(&self) -> &'static str {
        match self {
            CoordSystem::Um => "\u{b5}m",
            CoordSystem::SourceVoxel => "source voxels",
            CoordSystem::LoadedVoxel => "loaded voxels",
        }
    }
}

/// Persistent UI state of the panel.
#[derive(Clone, Debug)]
pub struct MeasurePanelState {
    pub coords: CoordSystem,
    /// Show the "mean \u{b1} sd" column.
    pub show_stats: bool,
    /// Show the x, y, z columns.
    pub show_coords: bool,
    /// A "Clear" click is waiting for confirmation.
    pub confirm_clear: bool,
    /// Flat table or grouped by label.
    pub view: ListView,
    /// Label fields being edited (internal; see [`LabelEdit`]).
    pub edits: Vec<LabelEdit>,
    /// Measurement whose suggestion popup was shown last frame, and where (internal).
    pub popup_owner: Option<u32>,
    pub popup_rect: Option<Rect>,
    /// Labels ticked for a multi-merge (internal).
    pub ticked: Vec<String>,
    /// Chosen target of the multi-merge (internal).
    pub merge_into: String,
    /// Group rename in progress (internal).
    pub group_rename: Option<GroupRename>,
    /// Rename onto an existing label waiting for confirmation: (from, to) (internal).
    pub merge_confirm: Option<(String, String)>,
    /// Selection seen in the previous frame, and the row to scroll to because it changed (internal).
    pub last_selected: Option<u32>,
    pub scroll_to: Option<u32>,
}

impl Default for MeasurePanelState {
    fn default() -> Self {
        Self {
            coords: CoordSystem::Um,
            show_stats: true,
            show_coords: true,
            confirm_clear: false,
            last_selected: None,
            scroll_to: None,
            view: ListView::All,
            edits: Vec::new(),
            popup_owner: None,
            popup_rect: None,
            ticked: Vec::new(),
            merge_into: String::new(),
            group_rename: None,
            merge_confirm: None,
        }
    }
}

/// One-line hint on how a tool works.
pub fn tool_hint(tool: Tool) -> &'static str {
    match tool {
        Tool::Pointer => "Click a shape to select it. Drag with the middle or right button to pan, Ctrl + wheel to zoom, double-click to fit.",
        Tool::Line => "Press, drag and release to measure a straight line.",
        Tool::Freehand => "Press and draw a free line; release to finish.",
        Tool::Polygon => "Click the corners; double-click, Enter or the first corner closes it. Backspace undoes, Esc cancels.",
        Tool::Wand => "Click inside a structure to select the connected region of similar intensity. On noisy data, increase Smoothing.",
    }
}

/// x, y, z of a measurement's anchor in the chosen coordinate system.
pub fn anchor_xyz(m: &Measurement, c: CoordSystem) -> [f64; 3] {
    match c {
        CoordSystem::Um => m.anchor.um,
        CoordSystem::SourceVoxel => m.anchor.source_voxel,
        CoordSystem::LoadedVoxel => m.anchor.voxel,
    }
}

/// Column headers for the current settings.
pub fn column_headers(state: &MeasurePanelState) -> Vec<String> {
    let mut h: Vec<String> = ["id", "kind", "slice", "length", "area"].iter().map(|s| s.to_string()).collect();
    if state.show_stats {
        h.push("mean \u{b1} sd".into());
    }
    if state.show_coords {
        let u = match state.coords {
            CoordSystem::Um => " (\u{b5}m)",
            _ => " (vox)",
        };
        for a in ["x", "y", "z"] {
            h.push(format!("{a}{u}"));
        }
    }
    h
}

/// Cell texts of one table row (same order as [`column_headers`]).
pub fn row_cells(m: &Measurement, state: &MeasurePanelState) -> Vec<String> {
    let mut r = vec![
        m.id.to_string(),
        m.kind.label().to_string(),
        format!("{} {}", plane_name(m.slice.axis), m.slice.index),
        or_dash(m.length_um.map(format_length_um)),
        or_dash(m.area_um2.map(format_area_um2)),
    ];
    if state.show_stats {
        r.push(match (m.mean, m.sd) {
            (Some(a), Some(s)) => format!("{} \u{b1} {}", sig_digits(a, 4), sig_digits(s, 3)),
            (Some(a), None) => sig_digits(a, 4),
            _ => "-".into(),
        });
    }
    if state.show_coords {
        for v in anchor_xyz(m, state.coords) {
            r.push(format!("{v:.1}"));
        }
    }
    r
}

// Records widget rectangles so headless tests can click them (no-op in release builds).
#[cfg(test)]
thread_local! {
    pub(crate) static RECTS: std::cell::RefCell<std::collections::HashMap<String, Rect>> = std::cell::RefCell::new(Default::default());
}
fn note(name: impl FnOnce() -> String, rect: Rect) {
    #[cfg(test)]
    RECTS.with(|r| r.borrow_mut().insert(name(), rect));
    #[cfg(not(test))]
    {
        let _ = (name, rect);
    }
}

/// Most suggestions shown under a label field.
const MAX_SUGGESTIONS: usize = 8;
/// Width of the label text field in the list.
const LABEL_WIDTH: f32 = 100.0;

/// Contents of the "Measure" section. `hover_text` is a line with the value and xyz under the cursor.
/// Same as [`measure_panel_with`] without per-label totals.
pub fn measure_panel(
    ui: &mut Ui,
    state: &mut MeasurePanelState,
    tool: &mut Tool,
    opts: &mut MeasureOptions,
    list: &MeasureList,
    selected: Option<u32>,
    hover_text: Option<&str>,
) -> Option<MeasureAction> {
    measure_panel_with(ui, state, tool, opts, list, selected, hover_text, MeasurePanelExtras::default())
}

/// Contents of the "Measure" section with per-label totals for the "By label" view.
#[allow(clippy::too_many_arguments)]
pub fn measure_panel_with(
    ui: &mut Ui,
    state: &mut MeasurePanelState,
    tool: &mut Tool,
    opts: &mut MeasureOptions,
    list: &MeasureList,
    selected: Option<u32>,
    hover_text: Option<&str>,
    extras: MeasurePanelExtras<'_>,
) -> Option<MeasureAction> {
    let mut action = None;
    if selected != state.last_selected {
        state.last_selected = selected;
        state.scroll_to = selected;
    }

    // Tools.
    ui.horizontal_wrapped(|ui| {
        for t in Tool::ALL {
            let topic = match t {
                Tool::Pointer => "measure.tool.pointer",
                Tool::Line => "measure.tool.line",
                Tool::Freehand => "measure.tool.freehand",
                Tool::Polygon => "measure.tool.polygon",
                Tool::Wand => "measure.tool.wand",
            };
            if tip(ui.selectable_label(*tool == t, t.label()), topic).clicked() {
                *tool = t;
            }
        }
        info_button(ui, "measure");
    });
    ui.add(Label::new(RichText::new(tool_hint(*tool)).small().weak()).wrap());

    if *tool == Tool::Wand {
        ui.horizontal(|ui| {
            tip(ui.label("Tolerance"), "measure.tolerance");
            tip(ui.add(DragValue::new(&mut opts.wand_tolerance).range(0..=65535).speed(1.0)), "measure.tolerance");
            ui.add_space(8.0);
            tip(ui.label("Smoothing"), "measure.smoothing");
            tip(ui.add(DragValue::new(&mut opts.wand_smooth).range(0..=MAX_WAND_SMOOTH).speed(0.05).suffix(" px")), "measure.smoothing");
        });
        tip(ui.checkbox(&mut opts.wand_eight_connected, "Diagonal neighbours"), "measure.diagonal");
    }

    // Value readout in a fixed-height row.
    let row_h = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), row_h), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(row_h);
        let t = hover_text.filter(|t| !t.is_empty()).unwrap_or("-");
        tip(ui.add(Label::new(RichText::new(t).monospace().small()).truncate()), "measure.readout");
    });
    ui.separator();

    let labels = list.labels();
    // Housekeeping: forget state about things that no longer exist.
    state.edits.retain(|e| list.get(e.id).is_some());
    prune_ticks(&mut state.ticked, &labels);
    if let Some(g) = &state.group_rename
        && !labels.iter().any(|l| label_key(l) == label_key(&g.from))
    {
        state.group_rename = None;
    }
    if let Some((from, _)) = &state.merge_confirm
        && !labels.iter().any(|l| label_key(l) == label_key(from))
    {
        state.merge_confirm = None;
    }

    if list.is_empty() {
        state.confirm_clear = false;
        state.edits.clear();
        state.ticked.clear();
        state.group_rename = None;
        state.merge_confirm = None;
        ui.add(Label::new(RichText::new("No measurements yet. Pick Line, Freehand, Polygon or Magic wand above and draw on the slice.").weak()).wrap());
        return action;
    }

    ui.horizontal_wrapped(|ui| {
        tip(ui.label("Coordinates"), "measure.coords");
        let combo = ComboBox::from_id_salt("measure_coords").selected_text(state.coords.label()).show_ui(ui, |ui| {
            for c in CoordSystem::ALL {
                ui.selectable_value(&mut state.coords, c, c.label());
            }
        });
        tip(combo.response, "measure.coords");
        tip(ui.checkbox(&mut state.show_stats, "Stats"), "measure.stats");
        tip(ui.checkbox(&mut state.show_coords, "xyz"), "measure.xyz");
    });

    ui.horizontal(|ui| {
        ui.label("List");
        for (v, text, topic) in [(ListView::All, "All", "measure.view.all"), (ListView::ByLabel, "By label", "measure.view.by-label")] {
            let r = tip(ui.selectable_label(state.view == v, text), topic);
            note(|| format!("view:{text}"), r.rect);
            if r.clicked() && state.view != v {
                state.view = v;
                state.edits.clear();
                state.popup_owner = None;
            }
        }
        info_button(ui, "measure.view.by-label");
    });

    match state.view {
        ListView::All => {
            let ids: Vec<u32> = list.items.iter().map(|m| m.id).collect();
            ScrollArea::both().id_salt("measure_table_scroll").max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
                member_table(ui, state, list, &labels, &ids, selected, "measure_table", &mut action);
                // Room for the floating scroll bar, which would otherwise cover the last row.
                ui.add_space(8.0);
            });
        }
        ListView::ByLabel => {
            let rows = group_rows(list, extras.groups);
            groups_view(ui, state, list, &labels, &rows, selected, &mut action);
        }
    }

    ui.add_space(4.0);
    if let Some(id) = selected.filter(|id| list.get(*id).is_some())
        && tip(ui.button("Go to slice"), "measure.goto").clicked()
    {
        action = Some(MeasureAction::GoTo(id));
    }
    ui.horizontal_wrapped(|ui| {
        if tip(ui.button("Copy table"), "measure.copy").clicked() {
            action = Some(MeasureAction::CopyTable);
        }
        if tip(ui.button("Export CSV..."), "measure.export").clicked() {
            action = Some(MeasureAction::ExportCsv);
        }
        if state.confirm_clear {
            if tip(ui.add(Button::new(format!("Really clear {}?", list.len()))), "measure.clear").clicked() {
                state.confirm_clear = false;
                action = Some(MeasureAction::Clear);
            }
            if ui.button("Cancel").clicked() {
                state.confirm_clear = false;
            }
        } else if tip(ui.button("Clear"), "measure.clear").clicked() {
            state.confirm_clear = true;
        }
    });
    if state.view == ListView::ByLabel {
        ui.horizontal_wrapped(|ui| {
            let r = tip(ui.button("Copy summary"), "measure.group.copy");
            note(|| "copy_groups".into(), r.rect);
            if r.clicked() {
                action = Some(MeasureAction::CopyGroups);
            }
            let r = tip(ui.button("Export summary CSV..."), "measure.group.export");
            note(|| "export_groups".into(), r.rect);
            if r.clicked() {
                action = Some(MeasureAction::ExportGroupsCsv);
            }
        });
    }
    action
}

/// A small colour square (hollow when `color` is `None`).
fn swatch(ui: &mut Ui, color: Option<Color32>) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    match color {
        Some(c) => {
            ui.painter().rect_filled(rect, 2.0, c);
        }
        None => {
            ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
        }
    }
}

fn slot_color(slot: Option<usize>) -> Option<Color32> {
    slot.map(label_color32)
}

/// The measurement table (flat view and group bodies): one row per id in `ids`.
#[allow(clippy::too_many_arguments)]
fn member_table(
    ui: &mut Ui,
    state: &mut MeasurePanelState,
    list: &MeasureList,
    labels: &[String],
    ids: &[u32],
    selected: Option<u32>,
    salt: impl std::hash::Hash + std::fmt::Debug,
    action: &mut Option<MeasureAction>,
) {
    let headers = column_headers(state);
    egui::Grid::new(salt).striped(true).num_columns(headers.len() + 2).show(ui, |ui| {
        ui.label("");
        for (i, h) in headers.iter().enumerate() {
            let topic = match h.as_str() {
                "id" => "measure.col.id",
                "kind" => "measure.col.kind",
                "slice" => "measure.col.slice",
                "length" => "measure.col.length",
                "area" => "measure.col.area",
                s if s.starts_with("mean") => "measure.col.stats",
                _ => "measure.col.xyz",
            };
            tip(ui.label(RichText::new(h).strong()), topic);
            if i == 0 {
                // The editable label column sits right after the id.
                tip(ui.label(RichText::new("label").strong()), "measure.col.label");
            }
        }
        ui.end_row();
        for m in ids.iter().filter_map(|id| list.get(*id)) {
            let sel = selected == Some(m.id);
            if tip(ui.small_button("x"), "measure.delete").clicked() {
                *action = Some(MeasureAction::Delete(m.id));
            }
            for (i, text) in row_cells(m, state).into_iter().enumerate() {
                let r = if i == 0 {
                    // Colour swatch of the label next to the id.
                    ui.horizontal(|ui| {
                        swatch(ui, slot_color(list.label_color(&m.label)));
                        ui.selectable_label(sel, text)
                    })
                    .inner
                } else {
                    ui.selectable_label(sel, text)
                };
                if i == 0 {
                    note(|| format!("row:{}", m.id), r.rect);
                    // Bring a newly selected row (for example a new measurement) into view.
                    if sel && state.scroll_to == Some(m.id) {
                        r.scroll_to_me(Some(Align::Center));
                        state.scroll_to = None;
                    }
                    tip(r.clone(), "measure.row");
                }
                if r.double_clicked() {
                    *action = Some(MeasureAction::GoTo(m.id));
                } else if r.clicked() {
                    *action = Some(MeasureAction::Select(Some(m.id)));
                }
                if i == 0 {
                    label_field(ui, state, list, labels, m, sel, action);
                }
            }
            ui.end_row();
        }
    });
}

/// Is the pointer pressing (or just releasing) inside the suggestion popup of `id`?
fn popup_hold(ui: &Ui, state: &MeasurePanelState, id: u32) -> bool {
    let Some(rect) = state.popup_rect.filter(|_| state.popup_owner == Some(id)) else { return false };
    ui.input(|i| (i.pointer.any_down() || i.pointer.any_released()) && i.pointer.interact_pos().is_some_and(|p| rect.expand(2.0).contains(p)))
}

/// Editable label of one row. Edits a private buffer; reports `Rename` once, on Enter or when
/// the field loses focus; Esc restores the old text. A popup lists the labels in use.
fn label_field(ui: &mut Ui, state: &mut MeasurePanelState, list: &MeasureList, labels: &[String], m: &Measurement, sel: bool, action: &mut Option<MeasureAction>) {
    let id = m.id;
    let field_id = ui.make_persistent_id(("measure_label", id));
    let pos = state.edits.iter().position(|e| e.id == id);
    let had_focus = ui.memory(|mem| mem.has_focus(field_id));
    let mut text = pos.map(|p| state.edits[p].buffer.clone()).unwrap_or_else(|| m.label.clone());
    let mut cancelled = false;

    if let Some(p) = pos {
        // egui itself drops the focus on Esc before the frame runs, so look at the key, not the focus.
        let esc = ui.input(|i| i.key_pressed(Key::Escape));
        let (up, down) = if had_focus { ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown))) } else { (false, false) };
        if esc {
            cancelled = true;
            state.edits.remove(p);
            state.popup_owner = None;
            text = m.label.clone();
            ui.memory_mut(|mem| mem.surrender_focus(field_id));
        } else {
            let n = suggest_labels(labels, &text).len().min(MAX_SUGGESTIONS);
            let e = &mut state.edits[p];
            if down && n > 0 {
                e.sel = Some(e.sel.map_or(0, |i| (i + 1).min(n - 1)));
            }
            if up && n > 0 {
                e.sel = match e.sel {
                    None | Some(0) => None,
                    Some(i) => Some(i - 1),
                };
            }
        }
    }

    let edit = TextEdit::singleline(&mut text).id(field_id).hint_text("label").char_limit(rvox_measure::MAX_LABEL_CHARS).desired_width(LABEL_WIDTH);
    // `add_sized`: inside a grid a text field otherwise shrinks to a few characters.
    let size = vec2(LABEL_WIDTH, ui.spacing().interact_size.y);
    let r = tip(ui.add_sized(size, edit), "measure.label");
    note(|| format!("label_field:{id}"), r.rect);

    if cancelled {
        return;
    }
    if r.gained_focus() {
        // Select the whole old name, so that typing replaces it (it used to append).
        if let Some(mut st) = TextEdit::load_state(ui.ctx(), field_id) {
            let end = egui::text::CCursor::new(text.chars().count());
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
            st.store(ui.ctx(), field_id);
        }
        if state.edits.iter().all(|e| e.id != id) {
            state.edits.push(LabelEdit { id, buffer: text.clone(), sel: None });
        }
        if !sel {
            *action = Some(MeasureAction::Select(Some(id)));
        }
    }
    let Some(p) = state.edits.iter().position(|e| e.id == id) else { return };
    if r.changed() {
        state.edits[p].buffer = text.clone();
        state.edits[p].sel = None;
    }
    let focused = r.has_focus();
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let mut suggestions = suggest_labels(labels, &text);
    suggestions.truncate(MAX_SUGGESTIONS);
    let hold = !focused && popup_hold(ui, state, id);

    if !focused && !hold {
        // Committed: Enter or focus lost.
        let choice = if enter { state.edits[p].sel.and_then(|i| suggestions.get(i).cloned()) } else { None };
        commit_label(state, m, choice.unwrap_or(text), action);
        return;
    }

    // Suggestion popup under the field; it never takes the keyboard focus.
    state.popup_owner = Some(id);
    if suggestions.is_empty() {
        state.popup_rect = None;
        return;
    }
    let selected_i = state.edits[p].sel;
    let mut clicked: Option<String> = None;
    let area = egui::Area::new(ui.make_persistent_id(("measure_label_popup", id))).order(egui::Order::Foreground).fixed_pos(r.rect.left_bottom()).constrain(true).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(LABEL_WIDTH);
            for (i, s) in suggestions.iter().enumerate() {
                let resp = ui
                    .horizontal(|ui| {
                        swatch(ui, slot_color(list.label_color(s)));
                        ui.selectable_label(selected_i == Some(i), s)
                    })
                    .inner;
                note(|| format!("suggest:{i}"), resp.rect);
                if resp.clicked() {
                    clicked = Some(s.clone());
                }
            }
        });
    });
    state.popup_rect = Some(area.response.rect);
    if let Some(c) = clicked {
        ui.memory_mut(|mem| mem.surrender_focus(field_id));
        commit_label(state, m, c, action);
    }
}

/// End the edit of `m` with `new_text`; report `Rename` when it really changed.
fn commit_label(state: &mut MeasurePanelState, m: &Measurement, new_text: String, action: &mut Option<MeasureAction>) {
    state.edits.retain(|e| e.id != m.id);
    if state.popup_owner == Some(m.id) {
        state.popup_owner = None;
        state.popup_rect = None;
    }
    if clean_label(&new_text) != m.label {
        *action = Some(MeasureAction::Rename(m.id, new_text));
    }
}

/// Totals text pieces of a group header: (text, tooltip).
fn group_totals(g: &GroupRow) -> Vec<(String, Option<String>)> {
    let mut v = Vec::new();
    if let Some(s) = &g.summary {
        if let Some(l) = s.total_length_um {
            v.push((format!("length {}", format_length_um(l)), None));
        }
        if let Some(a) = s.total_area_um2 {
            v.push((format!("area {}", format_area_um2(a)), None));
        }
        if let Some(vol) = s.volume_um3 {
            let tip = match s.volume_axis {
                Some(ax) => format!("Estimated from {} slices in the {} plane", s.volume_slices, plane_name(ax)),
                None => format!("Estimated from {} slices", s.volume_slices),
            };
            v.push((format!("volume {}", format_volume_um3(vol)), Some(tip)));
        }
    }
    v
}

/// The "By label" view.
fn groups_view(ui: &mut Ui, state: &mut MeasurePanelState, list: &MeasureList, labels: &[String], rows: &[GroupRow], selected: Option<u32>, action: &mut Option<MeasureAction>) {
    // Confirmation of a rename onto an existing label.
    if let Some((from, to)) = state.merge_confirm.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Merge into existing label \"{to}\"?"));
            let r = tip(ui.button("Merge"), "measure.merge");
            note(|| "merge_confirm_ok".into(), r.rect);
            if r.clicked() {
                *action = Some(MeasureAction::RenameLabel { from, to });
                state.merge_confirm = None;
            }
            if ui.button("Cancel").clicked() {
                state.merge_confirm = None;
            }
        });
    }
    // Multi-merge bar.
    if state.ticked.len() >= 2 {
        let ticked = state.ticked.clone();
        let chosen = merge_choice(&ticked, &state.merge_into).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Merge {} labels into", ticked.len()));
            let mut pick = chosen.clone();
            let combo = ComboBox::from_id_salt("measure_merge_into").selected_text(chosen.clone()).show_ui(ui, |ui| {
                for t in &ticked {
                    ui.selectable_value(&mut pick, t.clone(), t);
                }
            });
            tip(combo.response, "measure.merge-into");
            state.merge_into = pick.clone();
            let r = tip(ui.button("Merge"), "measure.merge");
            note(|| "multi_merge".into(), r.rect);
            if r.clicked() {
                *action = Some(MeasureAction::MergeLabels { from: ticked.clone(), into: pick });
                state.ticked.clear();
                state.merge_into.clear();
            }
        });
    }

    ScrollArea::both().id_salt("measure_groups_scroll").max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
        for g in rows {
            group_block(ui, state, list, labels, g, selected, action);
        }
        ui.add_space(8.0);
    });
}

fn group_block(ui: &mut Ui, state: &mut MeasurePanelState, list: &MeasureList, labels: &[String], g: &GroupRow, selected: Option<u32>, action: &mut Option<MeasureAction>) {
    let key = label_key(&g.label);
    let cid = ui.make_persistent_id(("measure_group", key.clone()));
    let color = slot_color(g.color);
    let header = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), cid, true).show_header(ui, |ui| {
        if !g.is_unlabelled() {
            let mut on = is_ticked(&state.ticked, &g.label);
            let r = tip(ui.checkbox(&mut on, ""), "measure.group.tick");
            note(|| format!("group_tick:{}", g.label), r.rect);
            if r.changed() {
                set_tick(&mut state.ticked, &g.label, on);
            }
        }
        swatch(ui, color);
        let renaming = state.group_rename.as_ref().is_some_and(|r| label_key(&r.from) == key) && !g.is_unlabelled();
        if renaming {
            group_rename_field(ui, state, labels, g, action);
        } else {
            let r = tip(ui.selectable_label(false, RichText::new(g.title()).strong()), "measure.group.title");
            note(|| format!("group_title:{}", g.label), r.rect);
            if r.clicked() && !g.is_unlabelled() {
                *action = Some(MeasureAction::SelectLabel(g.label.clone()));
            }
        }
        // Normal text size: these totals are the point of the grouped view.
        ui.label(RichText::new(format!("{} meas.", g.count())).weak());
        for (t, extra_tip) in group_totals(g) {
            let r = ui.label(RichText::new(t));
            if let Some(extra) = extra_tip {
                tip_with(r, "measure.group.volume", &extra);
            }
        }
        if !g.is_unlabelled() {
            let r = tip(ui.small_button("Rename"), "measure.group.rename");
            note(|| format!("group_rename:{}", g.label), r.rect);
            if r.clicked() {
                state.group_rename = Some(GroupRename { from: g.label.clone(), buffer: g.label.clone(), focus_pending: true });
            }
            let targets = merge_targets(labels, &g.label);
            let r = ui.menu_button("Merge into", |ui| {
                if targets.is_empty() {
                    ui.label(RichText::new("No other labels").weak());
                }
                for t in &targets {
                    let resp = ui
                        .horizontal(|ui| {
                            swatch(ui, slot_color(list.label_color(t)));
                            ui.button(t)
                        })
                        .inner;
                    note(|| format!("merge_item:{t}"), resp.rect);
                    if resp.clicked() {
                        *action = Some(MeasureAction::MergeLabels { from: vec![g.label.clone()], into: t.clone() });
                        ui.close();
                    }
                }
            });
            note(|| format!("group_merge_into:{}", g.label), r.response.rect);
            tip(r.response, "measure.group.merge-into");
        }
    });
    header.body(|ui| {
        member_table(ui, state, list, labels, &g.ids, selected, ("measure_group_table", key), action);
    });
}

/// Text field replacing a group's label while it is being renamed.
fn group_rename_field(ui: &mut Ui, state: &mut MeasurePanelState, labels: &[String], g: &GroupRow, action: &mut Option<MeasureAction>) {
    let field_id = ui.make_persistent_id("measure_group_rename");
    let Some(rn) = state.group_rename.as_mut() else { return };
    let esc = ui.input(|i| i.key_pressed(Key::Escape));
    if esc {
        state.group_rename = None;
        ui.memory_mut(|m| m.surrender_focus(field_id));
        return;
    }
    let r = ui.add(TextEdit::singleline(&mut rn.buffer).id(field_id).char_limit(rvox_measure::MAX_LABEL_CHARS).desired_width(LABEL_WIDTH));

    note(|| "group_rename_field".into(), r.rect);
    if rn.focus_pending {
        r.request_focus();
        // The field gets the focus from the program, not from a click: select the old name
        // here, so that typing replaces it.
        let mut st = TextEdit::load_state(ui.ctx(), field_id).unwrap_or_default();
        let end = egui::text::CCursor::new(rn.buffer.chars().count());
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
        st.store(ui.ctx(), field_id);
        rn.focus_pending = false;
        return;
    }
    if r.lost_focus() {
        let to = clean_label(&rn.buffer);
        let from = rn.from.clone();
        state.group_rename = None;
        if to.is_empty() || to == from {
            return;
        }
        let other = label_key(&to) != label_key(&from) && labels.iter().any(|l| label_key(l) == label_key(&to));
        if other {
            state.merge_confirm = Some((from, to));
        } else {
            *action = Some(MeasureAction::RenameLabel { from, to });
        }
        let _ = g;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_measure::{Kind, SlicePoint, SliceRef, VoxelFrame};
    use rvox_proc::Axis;

    fn m() -> Measurement {
        let f = VoxelFrame { spacing_um: [2.0; 3], decimation: 1, roi_origin: [0; 3] };
        let slice = SliceRef { axis: Axis::Y, index: 12 };
        Measurement {
            id: 7,
            label: String::new(),
            kind: Kind::Polygon,
            slice,
            paths: vec![],
            closed: true,
            length_um: Some(1500.0),
            area_um2: Some(250.0),
            pixels: Some(10),
            mean: Some(100.25),
            sd: Some(3.5),
            min: None,
            max: None,
            angle_deg: None,
            anchor: f.position(slice, SlicePoint::new(10.5, 20.5)),
            start: None,
            end: None,
        }
    }

    #[test]
    fn rows_match_headers_for_every_setting() {
        for stats in [true, false] {
            for coords in [true, false] {
                let s = MeasurePanelState { show_stats: stats, show_coords: coords, ..Default::default() };
                assert_eq!(row_cells(&m(), &s).len(), column_headers(&s).len());
            }
        }
    }

    #[test]
    fn row_text_and_coordinate_systems() {
        let mut s = MeasurePanelState::default();
        let r = row_cells(&m(), &s);
        assert_eq!(&r[..5], ["7", "Polygon", "XZ 12", "1.5 mm", "250 \u{b5}m\u{b2}"]);
        assert_eq!(r[5], "100.2 \u{b1} 3.5");
        assert_eq!(&r[6..], ["21.0", "25.0", "41.0"]); // um = (voxel + 0.5) * 2
        s.coords = CoordSystem::LoadedVoxel;
        assert_eq!(&row_cells(&m(), &s)[6..], ["10.0", "12.0", "20.0"]);
        assert!(column_headers(&s)[6].contains("vox"));
    }

    #[test]
    fn missing_values_show_dashes() {
        let mut x = m();
        x.length_um = None;
        x.area_um2 = None;
        x.mean = None;
        let r = row_cells(&x, &MeasurePanelState::default());
        assert_eq!((r[3].as_str(), r[4].as_str(), r[5].as_str()), ("-", "-", "-"));
    }

    #[test]
    fn every_tool_has_a_hint() {
        for t in Tool::ALL {
            assert!(!tool_hint(t).is_empty());
        }
    }
}
