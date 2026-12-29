//! The scans of a project, grouped by level, with three status marks each.

use crate::common::{AMBER, BLUE, DONE_FILL, GREY, ResultMark, ReviewMark, counted, hint, read_only, rgb, write_control};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use rvox_ui_help::{tip, tip_with};
use std::collections::BTreeSet;

/// One scan in the tree.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TreeScanView {
    pub id: String,
    /// The name to show (the blind name when the project is blind).
    pub name: String,
    pub has_labels: bool,
    pub result: ResultMark,
    pub review: ReviewMark,
    /// The scan has a count that is not saved.
    pub draft: bool,
}

/// The scans of one group.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TreeGroupView {
    /// Name of the level; empty = scans without a level.
    pub level: String,
    pub color: [u8; 3],
    pub scans: Vec<TreeScanView>,
}

/// What the tree shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProjectTreeView {
    /// Name of the project; empty = no project is open.
    pub name: String,
    pub groups: Vec<TreeGroupView>,
    /// Hide the group names. The scans then appear in one list, sorted by name, so that the
    /// order does not tell the groups.
    pub blind: bool,
}

/// What the user chose in the tree.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProjectTreeState {
    /// Id of the selected scan.
    pub selected: Option<String>,
    /// Names of the groups that are folded.
    pub closed: BTreeSet<String>,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectAction {
    OpenScan(String),
    AddScans,
    EditGroups,
}

const ROW: f32 = 20.0;
const MARK_W: f32 = 20.0;
const MARK_H: f32 = 14.0;

/// Text, text colour, border colour and fill of one status mark.
type Mark = (&'static str, Color32, Color32, Color32);

fn done(text: &'static str) -> Mark {
    (text, Color32::WHITE, DONE_FILL, DONE_FILL)
}
fn open(text: &'static str, color: Color32) -> Mark {
    (text, color, color, Color32::from_rgb(27, 27, 27))
}
const OFF_BORDER: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a);
fn off(text: &'static str) -> Mark {
    (text, GREY, OFF_BORDER, Color32::from_rgb(27, 27, 27))
}

fn label_mark(has: bool) -> Mark {
    if has { done("L") } else { off("L") }
}
fn result_mark(r: ResultMark) -> Mark {
    match r {
        ResultMark::None => off("S"),
        ResultMark::Current => done("S"),
        ResultMark::Older => open("S!", AMBER),
        ResultMark::Running { .. } => open("S…", BLUE),
    }
}
fn review_mark(r: ReviewMark) -> Mark {
    match r {
        ReviewMark::None => off("R"),
        ReviewMark::InProgress { .. } => open("R…", AMBER),
        ReviewMark::Done => done("R"),
    }
}

fn paint_mark(p: &egui::Painter, rect: Rect, (text, ink, line, fill): Mark) {
    p.rect(rect, 2.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(10.0), ink);
}

fn scan_row(ui: &mut Ui, scan: &TreeScanView, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let status = format!(
        "{}: {}, result {}, review {}.{}",
        scan.name,
        if scan.has_labels { "has labels" } else { "no labels" },
        scan.result.text(),
        scan.review.text(),
        if scan.draft { " It has a draft count that is not saved." } else { "" }
    );
    let resp = tip_with(resp, "project.scan", &status);
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        let (back, ink) = if selected {
            (v.selection.bg_fill, v.selection.stroke.color)
        } else if resp.hovered() {
            (v.widgets.hovered.weak_bg_fill, v.strong_text_color())
        } else {
            (Color32::TRANSPARENT, v.text_color())
        };
        ui.painter().rect_filled(rect, 3.0, back);
        let mut x = rect.right() - 4.0;
        for mark in [review_mark(scan.review), result_mark(scan.result), label_mark(scan.has_labels)] {
            paint_mark(ui.painter(), Rect::from_min_size(Pos2::new(x - MARK_W, rect.center().y - MARK_H / 2.0), vec2(MARK_W, MARK_H)), mark);
            x -= MARK_W + 3.0;
        }
        // The name is cut at the first mark, so it never runs under it.
        let clip = Rect::from_min_max(rect.min, Pos2::new(x - 2.0, rect.max.y));
        ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())).text(Pos2::new(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, &scan.name, FontId::proportional(13.0), ink);
    }
    resp.clicked()
}

/// Header of a group: triangle, colour, name and number of scans. True when clicked.
fn group_row(ui: &mut Ui, group: &TreeGroupView, open: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW + 2.0), Sense::click());
    let resp = tip(resp, "project.group");
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        if resp.hovered() {
            ui.painter().rect_filled(rect, 3.0, v.widgets.hovered.weak_bg_fill);
        }
        let ink = v.strong_text_color();
        let c = Pos2::new(rect.left() + 7.0, rect.center().y);
        let tri = if open {
            vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 3.5)]
        } else {
            vec![c + vec2(-2.5, -4.0), c + vec2(3.5, 0.0), c + vec2(-2.5, 4.0)]
        };
        ui.painter().add(Shape::convex_polygon(tri, ink, Stroke::NONE));
        ui.painter().rect_filled(Rect::from_center_size(Pos2::new(rect.left() + 22.0, rect.center().y), vec2(11.0, 11.0)), 2.0, rgb(group.color));
        let name = if group.level.is_empty() { "No group" } else { &group.level };
        ui.painter().with_clip_rect(rect.shrink2(vec2(26.0, 0.0)).intersect(ui.clip_rect())).text(
            Pos2::new(rect.left() + 32.0, rect.center().y),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(13.5),
            ink,
        );
        ui.painter().text(Pos2::new(rect.right() - 4.0, rect.center().y), Align2::RIGHT_CENTER, group.scans.len().to_string(), FontId::proportional(12.0), v.weak_text_color());
    }
    resp.clicked()
}

fn legend(ui: &mut Ui) {
    let line = |ui: &mut Ui, items: &[(Mark, &str)]| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (mark, text) in items {
                let (rect, _) = ui.allocate_exact_size(vec2(MARK_W, MARK_H), Sense::hover());
                paint_mark(ui.painter(), rect, *mark);
                ui.label(egui::RichText::new(*text).small());
                ui.add_space(4.0);
            }
        });
    };
    let r = ui
        .scope(|ui| {
            line(ui, &[(done("L"), "has training labels")]);
            line(ui, &[(done("S"), "segmented"), (open("S!", AMBER), "older result"), (open("S…", BLUE), "running")]);
            line(ui, &[(done("R"), "count reviewed"), (open("R…", AMBER), "in review")]);
        })
        .response;
    tip(r, "project.legend");
}

/// The scans of a project by group, with the buttons to add scans and to edit the groups.
pub fn project_tree(ui: &mut Ui, view: &ProjectTreeView, state: &mut ProjectTreeState) -> Option<ProjectAction> {
    let mut action = None;
    let scans: usize = view.groups.iter().map(|g| g.scans.len()).sum();
    if view.name.is_empty() {
        hint(ui, "No project is open. Make or open a project first.");
        return None;
    }
    ui.add(egui::Label::new(egui::RichText::new(&view.name).strong()).truncate());
    let named_groups = view.groups.iter().filter(|g| !g.level.is_empty()).count();
    let scan_text = counted(scans as u64, "scan", "scans");
    let summary = if view.blind {
        format!("{scan_text} · group names hidden")
    } else {
        format!("{scan_text} · {}", counted(named_groups as u64, "group", "groups"))
    };
    ui.label(egui::RichText::new(summary).small());
    if read_only(ui.ctx()) {
        tip(rvox_ui_help::warn_line(ui, "Read-only: nothing can be changed."), "project.lock.note");
    }
    ui.add_space(4.0);

    if scans == 0 {
        hint(ui, "No scans yet. Use \"Add scans...\" to begin.");
    }
    // The list scrolls by itself, so that the buttons below stay in view with many scans.
    egui::ScrollArea::vertical().id_salt("project_tree").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
        if view.blind {
            let mut all: Vec<&TreeScanView> = view.groups.iter().flat_map(|g| &g.scans).collect();
            all.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
            for scan in all {
                if scan_row(ui, scan, state.selected.as_deref() == Some(&scan.id)) {
                    state.selected = Some(scan.id.clone());
                    action = Some(ProjectAction::OpenScan(scan.id.clone()));
                }
            }
        } else {
            for group in &view.groups {
                let is_open = !state.closed.contains(&group.level);
                if group_row(ui, group, is_open) {
                    if is_open {
                        state.closed.insert(group.level.clone());
                    } else {
                        state.closed.remove(&group.level);
                    }
                }
                if !is_open {
                    continue;
                }
                for scan in &group.scans {
                    if scan_row(ui, scan, state.selected.as_deref() == Some(&scan.id)) {
                        state.selected = Some(scan.id.clone());
                        action = Some(ProjectAction::OpenScan(scan.id.clone()));
                    }
                }
            }
        }
    });

    if scans > 0 {
        ui.separator();
        legend(ui);
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if write_control(ui, true, egui::Button::new("Add scans..."), "project.add-scans").clicked() {
            action = Some(ProjectAction::AddScans);
        }
        if tip(ui.button("Groups..."), "project.groups").clicked() {
            action = Some(ProjectAction::EditGroups);
        }
    });
    action
}
