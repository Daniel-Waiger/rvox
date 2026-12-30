//! The Datasets tab: a tool row and one table row per scan.

use crate::common::{AMBER, Icon, ResultMark, ReviewMark, group_size_note, hint, icon, mark_line, read_only, share_text, short, sideways, swatch, voxel_text, warning_box, write_control, write_tip};
use egui::{Ui, vec2};
use rvox_core::{ResolutionCheck, ResolutionLevel};
use rvox_ui_help::{tip, tip_with};

/// One level of a factor, for example "A" of "Group".
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LevelView {
    pub name: String,
    pub color: [u8; 3],
}

/// One way to group the scans.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FactorView {
    pub name: String,
    pub levels: Vec<LevelView>,
}

/// Whether the files of a scan are where the project expects them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SourceMark {
    #[default]
    Found,
    /// The files are not at the stored place.
    Moved,
    /// The files are there, but their content changed.
    Changed,
}

/// How the grey scale of a scan stands against the training scans.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum GreyMark {
    /// The grey values of the scan were not read yet: open the scan once.
    #[default]
    NotChecked,
    /// There is nothing to compare with.
    Alone,
    /// The same grey scale; the move of the levels as a share of the contrast, as words.
    Same(String),
    /// Another grey scale: short words for the cell and the whole warning.
    Differs { short: String, words: String },
}

/// One row of the table.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ScanRowView {
    pub id: String,
    /// The name to show (the blind name when the project is blind).
    pub name: String,
    /// The level of each factor of [`ScanTableView::factors`], in that order; empty = none.
    pub levels: Vec<String>,
    /// Smallest voxel edge in micrometres.
    pub voxel_um: f64,
    /// The smallest object of the project against the voxel size (load step 1).
    pub resolution: Option<ResolutionCheck>,
    pub has_labels: bool,
    /// Extra words for the labels column, for example "5 slices"; empty = "yes" or "none".
    pub labels_note: String,
    pub result: ResultMark,
    /// The classifier of the result, for example "v3"; empty = not shown.
    pub result_note: String,
    /// The share of the voxels whose class the neighbours changed, and the largest change in words.
    pub changed: Option<(f64, String)>,
    pub count: Option<u32>,
    /// The count of a draft that is not saved.
    pub draft: Option<u32>,
    pub review: ReviewMark,
    pub source: SourceMark,
    pub grey: GreyMark,
}

/// What the table shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ScanTableView {
    pub factors: Vec<FactorView>,
    pub rows: Vec<ScanRowView>,
    /// Group names are hidden while the user labels and reviews.
    pub blind: bool,
    /// A run is going; "Run on all" is off.
    pub running: bool,
    /// Which class the shown results counted, in one line below the table; empty = not known.
    pub counted: String,
}

/// What the user typed and chose.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ScanTableState {
    pub search: String,
    pub selected: Option<String>,
    /// The scan whose "Remove" waits for a second click.
    pub confirm_remove: Option<String>,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScanTableAction {
    Open(String),
    /// Put a scan in a level of a factor; an empty `level` takes it out.
    SetLevel { scan: String, factor: String, level: String },
    AddScans,
    AddFactor,
    RunAll,
    /// Hide or show the group names.
    SetBlind(bool),
    /// Point a moved or changed scan at its files again.
    Relink(String),
    /// Take a scan out of the project. The files of the scan stay.
    Remove(String),
}

fn grey_cell(ui: &mut Ui, mark: &GreyMark) {
    let (i, text, extra) = match mark {
        GreyMark::NotChecked => (Icon::Dash, "not checked".to_string(), "Open the scan once, or run it, to check it."),
        GreyMark::Alone => (Icon::Dash, "-".to_string(), "There is no other checked scan to compare with."),
        GreyMark::Same(share) => (Icon::Check, format!("same ({share})"), "The levels moved by this share of the contrast."),
        GreyMark::Differs { short, words } => (Icon::Warn, format!("differs ({short})"), words.as_str()),
    };
    let r = mark_line(ui, i, &text);
    tip_with(r, "scans.grey", extra);
}

/// Does a row match the search text? Each word of `search` must be in the scan name or, when
/// the group names are shown, in one of its levels. Upper and lower case do not matter.
pub fn matches_search(row: &ScanRowView, search: &str, blind: bool) -> bool {
    let name = row.name.to_lowercase();
    let levels: Vec<String> = if blind { Vec::new() } else { row.levels.iter().map(|l| l.to_lowercase()).collect() };
    search.to_lowercase().split_whitespace().all(|w| name.contains(w) || levels.iter().any(|l| l.contains(w)))
}

fn tool_row(ui: &mut Ui, view: &ScanTableView, state: &mut ScanTableState) -> Option<ScanTableAction> {
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if write_control(ui, true, egui::Button::new("Add scans..."), "scans.add").clicked() {
            action = Some(ScanTableAction::AddScans);
        }
        if write_control(ui, true, egui::Button::new("Add factor..."), "scans.add-factor").clicked() {
            action = Some(ScanTableAction::AddFactor);
        }
        let label = if view.rows.is_empty() { "Run on all...".to_string() } else { format!("Run on all {}...", view.rows.len()) };
        if write_control(ui, !view.rows.is_empty() && !view.running, egui::Button::new(label), "scans.run-all").clicked() {
            action = Some(ScanTableAction::RunAll);
        }
        let mut blind = view.blind;
        if write_control(ui, true, egui::Checkbox::new(&mut blind, "Hide group names while I label and review"), "scans.blind").changed() {
            action = Some(ScanTableAction::SetBlind(blind));
        }
        tip(ui.add(egui::TextEdit::singleline(&mut state.search).hint_text("Search scans").desired_width(150.0)), "scans.search");
    });
    action
}

fn header(ui: &mut Ui, text: &str, topic: &str) {
    tip(ui.label(egui::RichText::new(text).small().strong()), topic);
}

fn resolution_cell(ui: &mut Ui, check: Option<ResolutionCheck>) {
    let Some(c) = check else {
        tip_with(ui.label("-"), "scans.resolution", "The project has no smallest object yet.");
        return;
    };
    let (i, words) = match c.level {
        ResolutionLevel::Good => (Icon::Check, "good"),
        ResolutionLevel::CountOnly => (Icon::Warn, "count only"),
        ResolutionLevel::TooCoarse => (Icon::Cross, "too coarse"),
    };
    let r = mark_line(ui, i, &format!("{} across", short(c.voxels_across, 1)));
    tip_with(r, "scans.resolution", &format!("{words}: {} voxels across the smallest object.", short(c.voxels_across, 1)));
}

fn level_picker(ui: &mut Ui, factor: &FactorView, scan: &str, column: usize, now: &str) -> Option<String> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        match factor.levels.iter().find(|l| l.name == now) {
            Some(l) => {
                swatch(ui, l.color);
            }
            None => ui.add_space(11.0),
        }
        if read_only(ui.ctx()) {
            ui.disable();
        }
        let combo = egui::ComboBox::from_id_salt(("rvox_scan_level", scan, column))
            .selected_text(if now.is_empty() { "-" } else { now })
            .width(76.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(now.is_empty(), "(none)").clicked() && !now.is_empty() {
                    picked = Some(String::new());
                }
                for l in &factor.levels {
                    if ui.selectable_label(now == l.name, &l.name).clicked() && now != l.name {
                        picked = Some(l.name.clone());
                    }
                }
            });
        write_tip(combo.response, "scans.level");
    });
    picked
}

/// For each factor whose groups are too small for p below 0.05: the warning, from the groups
/// that the rows are in now.
pub fn size_notes(view: &ScanTableView) -> Vec<String> {
    view.factors
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let size = |level: &str| view.rows.iter().filter(|r| r.levels.get(i).is_some_and(|l| l == level)).count();
            let sizes: Vec<usize> = f.levels.iter().map(|l| size(&l.name)).collect();
            group_size_note(&format!("{}:", f.name), &sizes)
        })
        .collect()
}

/// The table of the Datasets tab.
pub fn scan_table(ui: &mut Ui, view: &ScanTableView, state: &mut ScanTableState) -> Option<ScanTableAction> {
    let mut action = tool_row(ui, view, state);
    ui.add_space(4.0);
    if view.rows.is_empty() {
        hint(ui, "No scans yet. Use \"Add scans...\" to begin.");
        return action;
    }
    if view.blind {
        hint(ui, "Group names are hidden.");
    } else {
        for note in size_notes(view) {
            ui.scope(|ui| {
                // About as wide as the table below.
                ui.set_max_width(ui.available_width().min(700.0));
                tip(warning_box(ui, &note), "project.groups.sizes");
            });
        }
    }
    let mut rows: Vec<&ScanRowView> = view.rows.iter().filter(|r| matches_search(r, &state.search, view.blind)).collect();
    if view.blind {
        // Sorted by name, so that the order does not tell the groups.
        rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    }
    if rows.is_empty() {
        hint(ui, "No scan matches the search.");
        return action;
    }
    // Only with results of "Use the neighbours".
    let any_changed = view.rows.iter().any(|r| r.changed.is_some());
    let factors: &[FactorView] = if view.blind { &[] } else { &view.factors };
    sideways(ui, "rvox_scan_table", |ui| {
        egui::Grid::new("rvox_scan_grid").striped(true).spacing(vec2(14.0, 5.0)).show(ui, |ui| {
            header(ui, "Scan", "scans.open");
            for f in factors {
                header(ui, &f.name, "scans.level");
            }
            header(ui, "Voxel µm", "scans.voxel");
            header(ui, "Resolution", "scans.resolution");
            header(ui, "Labels", "scans.labels");
            header(ui, "Segmentation", "scans.result");
            if any_changed {
                header(ui, "Changed", "scans.changed");
            }
            header(ui, "Count", "scans.count");
            header(ui, "Review", "scans.review");
            header(ui, "Source", "scans.source");
            header(ui, "Grey values", "scans.grey");
            header(ui, "", "");
            ui.end_row();

            for row in rows {
                let selected = state.selected.as_deref() == Some(&row.id);
                if tip(ui.add(egui::Button::selectable(selected, &row.name)), "scans.open").clicked() {
                    state.selected = Some(row.id.clone());
                    action = Some(ScanTableAction::Open(row.id.clone()));
                }
                for (i, f) in factors.iter().enumerate() {
                    let now = row.levels.get(i).map_or("", String::as_str);
                    if let Some(level) = level_picker(ui, f, &row.id, i, now) {
                        action = Some(ScanTableAction::SetLevel { scan: row.id.clone(), factor: f.name.clone(), level });
                    }
                }
                ui.label(voxel_text(row.voxel_um));
                resolution_cell(ui, row.resolution);
                let labels = if !row.labels_note.is_empty() {
                    row.labels_note.clone()
                } else if row.has_labels {
                    "yes".into()
                } else {
                    "none".into()
                };
                ui.label(labels);
                let result = if row.result_note.is_empty() { row.result.text() } else { format!("{}, {}", row.result_note, row.result.text()) };
                mark_line(ui, row.result.icon(), &result);
                if any_changed {
                    match &row.changed {
                        Some((share, most)) => tip_with(ui.label(share_text(*share)), "scans.changed", most),
                        None => ui.label("-"),
                    };
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(row.count.map_or_else(|| "-".to_string(), |c| c.to_string()));
                    if let Some(draft) = row.draft {
                        icon(ui, Icon::Warn);
                        tip(ui.colored_label(AMBER, format!("draft {draft}")), "scans.draft");
                    }
                });
                mark_line(ui, row.review.icon(), &row.review.text());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (i, words) = match row.source {
                        SourceMark::Found => (Icon::Check, "found"),
                        SourceMark::Moved => (Icon::Warn, "moved"),
                        SourceMark::Changed => (Icon::Warn, "changed"),
                    };
                    icon(ui, i);
                    ui.label(words);
                    if row.source != SourceMark::Found && write_control(ui, true, egui::Button::new("Relink...").small(), "scans.relink").clicked() {
                        action = Some(ScanTableAction::Relink(row.id.clone()));
                    }
                });
                grey_cell(ui, &row.grey);
                ui.horizontal(|ui| {
                    if state.confirm_remove.as_deref() == Some(&row.id) && !read_only(ui.ctx()) {
                        ui.label("Remove?");
                        if tip(ui.small_button("Yes"), "scans.remove.yes").clicked() {
                            state.confirm_remove = None;
                            action = Some(ScanTableAction::Remove(row.id.clone()));
                        }
                        if tip(ui.small_button("No"), "scans.remove.no").clicked() {
                            state.confirm_remove = None;
                        }
                    } else if write_control(ui, true, egui::Button::new("Remove").small(), "scans.remove").clicked() {
                        state.confirm_remove = Some(row.id.clone());
                    }
                });
                ui.end_row();
            }
        });
    });
    if !view.counted.is_empty() {
        ui.add_space(4.0);
        tip(ui.add(egui::Label::new(&view.counted).wrap()), "scans.counted-class");
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_notes_follow_the_rows() {
        let level = |name: &str| LevelView { name: name.into(), ..Default::default() };
        let row = |l: &str| ScanRowView { levels: vec![l.into()], ..Default::default() };
        let mut view = ScanTableView {
            factors: vec![FactorView { name: "Group".into(), levels: vec![level("A"), level("B")] }],
            rows: vec![row("A"), row("A"), row("A"), row("B"), row("B"), row("B"), row("")],
            ..Default::default()
        };
        let notes = size_notes(&view);
        assert!(notes.len() == 1 && notes[0].starts_with("Group: 3, 3 scans. With 3 and 3 specimens"), "{notes:?}");
        view.rows.extend([row("A"), row("B")]);
        assert!(size_notes(&view).is_empty());
    }

    #[test]
    fn search_looks_at_names_and_shown_groups() {
        let row = ScanRowView { name: "Specimen_03".into(), levels: vec!["Group A".into()], ..Default::default() };
        assert!(matches_search(&row, "", false));
        assert!(matches_search(&row, "  men_0 ", false));
        assert!(matches_search(&row, "specimen group", false));
        assert!(!matches_search(&row, "group b", false));
        // A hidden group name cannot be searched.
        assert!(!matches_search(&row, "group", true));
    }
}
