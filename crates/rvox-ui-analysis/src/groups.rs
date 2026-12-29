//! The window "Groups and factors": add, rename and delete the factors of a project and the
//! groups (levels) of each factor.
//!
//! A delete that would take the group away from scans asks first. Scans and results are never
//! deleted here; the program only changes which group a scan is in.

use crate::common::{group_size_note, hint, read_only, rgb, warning_box, write_control};
use egui::{Key, Ui, vec2};
use rvox_ui_help::tip;
use std::collections::BTreeMap;

/// One group of a factor.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GroupRowView {
    pub name: String,
    pub color: [u8; 3],
    /// Scans in this group.
    pub scans: u32,
}

/// One factor with its groups.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FactorGroupsView {
    pub name: String,
    pub groups: Vec<GroupRowView>,
}

/// What the window shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GroupsView {
    pub factors: Vec<FactorGroupsView>,
    /// The factor whose groups the project tree shows.
    pub group_by: String,
    /// The project hides the group names: the tree has no groups, so "Group the scans by"
    /// is not shown.
    pub blind: bool,
}

/// The change that the user is making and has not confirmed yet.
#[derive(Clone, Debug, PartialEq)]
enum Edit {
    RenameGroup { factor: String, group: String, text: String },
    RenameFactor { factor: String, text: String },
    /// `move_to`: None = not chosen yet, Some(None) = the scans get no group,
    /// Some(Some(g)) = the scans go to the group g.
    DeleteGroup { factor: String, group: String, move_to: Option<Option<String>> },
    DeleteFactor { factor: String },
}

/// What the user typed and chose.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GroupsState {
    /// Text of the "new group" field of each factor, by factor name.
    new_group: BTreeMap<String, String>,
    pub factor_name: String,
    /// Group names of the new factor, with commas between them.
    pub factor_groups: String,
    edit: Option<Edit>,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupsAction {
    AddGroup { factor: String, group: String },
    AddFactor { name: String, groups: Vec<String> },
    RenameGroup { factor: String, from: String, to: String },
    RenameFactor { from: String, to: String },
    /// Delete a group. Its scans go to the group `move_to`, or have no group when None.
    DeleteGroup { factor: String, group: String, move_to: Option<String> },
    DeleteFactor { factor: String },
    GroupBy(String),
    Close,
}

/// Group names typed as "A, B, C": parts between commas, without empty ones and repeats.
pub fn name_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if !out.iter().any(|o| o == part) {
            out.push(part.to_string());
        }
    }
    out
}

/// Why `text` cannot be the new name of `old`. `taken`: the other names of the same kind.
/// None: the name is good.
fn name_problem(text: &str, old: &str, mut taken: impl Iterator<Item = impl AsRef<str>>, kind: &str) -> Option<String> {
    let name = text.trim();
    if name.is_empty() {
        return Some("Type a name.".into());
    }
    (name != old && taken.any(|t| t.as_ref() == name)).then(|| format!("There is a {kind} \"{name}\" already."))
}

/// Forget an edit whose factor or group is gone.
fn repair(state: &mut GroupsState, view: &GroupsView) {
    let factor = |name: &str| view.factors.iter().find(|f| f.name == name);
    let group = |f: &str, g: &str| factor(f).is_some_and(|f| f.groups.iter().any(|x| x.name == g));
    let keep = match &state.edit {
        None => true,
        Some(Edit::RenameGroup { factor: f, group: g, .. } | Edit::DeleteGroup { factor: f, group: g, .. }) => group(f, g),
        Some(Edit::RenameFactor { factor: f, .. } | Edit::DeleteFactor { factor: f }) => factor(f).is_some(),
    };
    if !keep {
        state.edit = None;
    }
}

/// The line that renames: a field, "OK" and "Cancel". Returns Some(Some(name)) on OK,
/// Some(None) on Cancel.
fn rename_line(ui: &mut Ui, text: &mut String, old: &str, problem: Option<&str>) -> Option<Option<String>> {
    let mut out = None;
    ui.horizontal(|ui| {
        let field = tip(ui.add(egui::TextEdit::singleline(text).desired_width(200.0)), "project.groups.new-name");
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if !field.has_focus() && !field.lost_focus() && ui.memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
        let good = problem.is_none();
        let ok = tip(ui.add_enabled(good, egui::Button::new("OK")), "project.groups.rename-ok").clicked();
        let cancel = tip(ui.button("Cancel"), "project.groups.rename-cancel").clicked();
        if ok || (enter && good) {
            let name = text.trim().to_string();
            // The same name again changes nothing.
            out = Some((name != old).then_some(name));
        } else if cancel || escape {
            out = Some(None);
        }
    });
    if let Some(p) = problem {
        ui.add(egui::Label::new(egui::RichText::new(p).small()).wrap());
    }
    out
}

/// The question before a group with scans is deleted.
fn delete_group_box(ui: &mut Ui, factor: &FactorGroupsView, group: &GroupRowView, move_to: &mut Option<Option<String>>) -> Option<bool> {
    let mut out = None;
    let others: Vec<&str> = factor.groups.iter().map(|g| g.name.as_str()).filter(|n| *n != group.name).collect();
    egui::Frame::group(ui.style()).show(ui, |ui| {
        let n = if group.scans == 1 { "1 scan".to_string() } else { format!("{} scans", group.scans) };
        ui.add(egui::Label::new(format!("Group \"{}\" has {n}. What happens to them?", group.name)).wrap());
        if tip(ui.radio(matches!(move_to, Some(None)), "They have no group"), "project.groups.move-none").clicked() {
            *move_to = Some(None);
        }
        ui.horizontal(|ui| {
            let moving = matches!(move_to, Some(Some(_)));
            let radio = ui.add_enabled(!others.is_empty(), egui::RadioButton::new(moving, "Move them to"));
            if tip(radio, "project.groups.move-to").clicked() {
                *move_to = others.first().map(|g| Some(g.to_string()));
            }
            ui.add_enabled_ui(!others.is_empty(), |ui| {
                let now = match move_to {
                    Some(Some(g)) => g.clone(),
                    _ => "-".to_string(),
                };
                let combo = egui::ComboBox::from_id_salt(("rvox_move_to", &factor.name)).selected_text(now).width(90.0).show_ui(ui, |ui| {
                    for g in &others {
                        if ui.selectable_label(matches!(move_to, Some(Some(x)) if x == g), *g).clicked() {
                            *move_to = Some(Some(g.to_string()));
                        }
                    }
                });
                tip(combo.response, "project.groups.move-to");
            });
        });
        ui.add(egui::Label::new(egui::RichText::new("No scan and no result is deleted.").small()).wrap());
        ui.horizontal(|ui| {
            if tip(ui.add_enabled(move_to.is_some(), egui::Button::new("Delete group")), "project.groups.delete-yes").clicked() {
                out = Some(true);
            }
            if tip(ui.button("Keep group"), "project.groups.delete-no").clicked() {
                out = Some(false);
            }
        });
    });
    out
}

/// The question before a factor with groups is deleted.
fn delete_factor_box(ui: &mut Ui, factor: &FactorGroupsView) -> Option<bool> {
    let mut out = None;
    let scans: u32 = factor.groups.iter().map(|g| g.scans).sum();
    let groups = factor.groups.len();
    egui::Frame::group(ui.style()).show(ui, |ui| {
        let text = format!(
            "Delete the factor \"{}\" with its {groups} {}? {scans} {} their group of this factor. No scan and no result is deleted.",
            factor.name,
            if groups == 1 { "group" } else { "groups" },
            if scans == 1 { "scan loses" } else { "scans lose" },
        );
        ui.add(egui::Label::new(text).wrap());
        ui.horizontal(|ui| {
            if tip(ui.button("Delete factor"), "project.groups.delete-yes").clicked() {
                out = Some(true);
            }
            if tip(ui.button("Keep factor"), "project.groups.delete-no").clicked() {
                out = Some(false);
            }
        });
    });
    out
}

fn factor_block(ui: &mut Ui, view: &GroupsView, factor: &FactorGroupsView, state: &mut GroupsState, action: &mut Option<GroupsAction>) {
    let name = factor.name.clone();
    let last = view.factors.len() <= 1;
    // What the user does with this factor or with one of its groups.
    let mut edit = state.edit.take().filter(|_| !read_only(ui.ctx()));
    match &mut edit {
        Some(Edit::RenameFactor { factor: f, text }) if *f == name => {
            let others = view.factors.iter().map(|f| f.name.as_str());
            let problem = name_problem(text, &name, others, "factor");
            match rename_line(ui, text, &name, problem.as_deref()) {
                Some(Some(to)) => {
                    *action = Some(GroupsAction::RenameFactor { from: name.clone(), to });
                    edit = None;
                }
                Some(None) => edit = None,
                None => {}
            }
        }
        _ => {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(&factor.name).strong()).truncate());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let delete = write_control(ui, !last, egui::Button::new("Delete factor...").small(), "project.groups.delete-factor");
                    if delete.clicked() {
                        if factor.groups.is_empty() {
                            *action = Some(GroupsAction::DeleteFactor { factor: name.clone() });
                        } else {
                            edit = Some(Edit::DeleteFactor { factor: name.clone() });
                        }
                    }
                    if write_control(ui, true, egui::Button::new("Rename factor").small(), "project.groups.rename-factor").clicked() {
                        edit = Some(Edit::RenameFactor { factor: name.clone(), text: name.clone() });
                    }
                });
            });
        }
    }
    if matches!(&edit, Some(Edit::DeleteFactor { factor: f }) if *f == name) {
        match delete_factor_box(ui, factor) {
            Some(true) => {
                *action = Some(GroupsAction::DeleteFactor { factor: name.clone() });
                edit = None;
            }
            Some(false) => edit = None,
            None => {}
        }
    }
    if factor.groups.is_empty() {
        ui.weak("No groups yet.");
    }
    for group in &factor.groups {
        match &mut edit {
            Some(Edit::RenameGroup { factor: f, group: g, text }) if *f == name && *g == group.name => {
                let others = factor.groups.iter().map(|g| g.name.as_str());
                let problem = name_problem(text, &group.name, others, "group");
                match rename_line(ui, text, &group.name, problem.as_deref()) {
                    Some(Some(to)) => {
                        *action = Some(GroupsAction::RenameGroup { factor: name.clone(), from: group.name.clone(), to });
                        edit = None;
                    }
                    Some(None) => edit = None,
                    None => {}
                }
            }
            _ => {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(11.0, 11.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2.0, rgb(group.color));
                    ui.add(egui::Label::new(&group.name).truncate());
                    ui.weak(if group.scans == 1 { "1 scan".to_string() } else { format!("{} scans", group.scans) });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if write_control(ui, true, egui::Button::new("Delete").small(), "project.groups.delete-group").clicked() {
                            // A group without scans loses nothing: no question.
                            if group.scans == 0 {
                                *action = Some(GroupsAction::DeleteGroup { factor: name.clone(), group: group.name.clone(), move_to: None });
                            } else {
                                edit = Some(Edit::DeleteGroup { factor: name.clone(), group: group.name.clone(), move_to: None });
                            }
                        }
                        if write_control(ui, true, egui::Button::new("Rename").small(), "project.groups.rename-group").clicked() {
                            edit = Some(Edit::RenameGroup { factor: name.clone(), group: group.name.clone(), text: group.name.clone() });
                        }
                    });
                });
            }
        }
        if let Some(Edit::DeleteGroup { factor: f, group: g, move_to }) = &mut edit
            && *f == name
            && *g == group.name
        {
            match delete_group_box(ui, factor, group, move_to) {
                Some(true) => {
                    *action = Some(GroupsAction::DeleteGroup { factor: name.clone(), group: group.name.clone(), move_to: move_to.clone().flatten() });
                    edit = None;
                }
                Some(false) => edit = None,
                None => {}
            }
        }
    }
    state.edit = edit;
    let sizes: Vec<usize> = factor.groups.iter().map(|g| g.scans as usize).collect();
    if let Some(note) = group_size_note("Now:", &sizes) {
        tip(warning_box(ui, &note), "project.groups.sizes");
    }
    ui.horizontal(|ui| {
        let text = state.new_group.entry(name.clone()).or_default();
        let field = egui::TextEdit::singleline(text).hint_text("name of a new group").desired_width(220.0);
        let r = write_control(ui, true, field, "project.groups.level-name");
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let group = text.trim().to_string();
        let ready = !group.is_empty() && !factor.groups.iter().any(|g| g.name == group);
        if write_control(ui, ready, egui::Button::new("Add group"), "project.groups.add-level").clicked() || (enter && ready) {
            text.clear();
            *action = Some(GroupsAction::AddGroup { factor: name.clone(), group });
        }
    });
}

/// The content of the window "Groups and factors".
pub fn groups_panel(ui: &mut Ui, view: &GroupsView, state: &mut GroupsState) -> Option<GroupsAction> {
    let mut action = None;
    repair(state, view);
    hint(ui, "A factor is one way to group the scans. Its levels are the groups.");
    hint(ui, "Choose the group of each scan in the table of All scans.");
    let height = (ui.ctx().content_rect().height() - 330.0).max(160.0);
    egui::ScrollArea::vertical().id_salt("rvox_groups_scroll").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        for factor in &view.factors {
            ui.separator();
            ui.push_id(&factor.name, |ui| factor_block(ui, view, factor, state, &mut action));
        }
    });
    ui.separator();
    ui.strong("New factor");
    egui::Grid::new("analysis_new_factor").num_columns(2).show(ui, |ui| {
        ui.label("Name");
        write_control(ui, true, egui::TextEdit::singleline(&mut state.factor_name).hint_text("for example Treatment").desired_width(250.0), "project.groups.factor-name");
        ui.end_row();
        ui.label("Groups");
        write_control(ui, true, egui::TextEdit::singleline(&mut state.factor_groups).hint_text("names with commas between").desired_width(250.0), "project.groups.factor-levels");
        ui.end_row();
    });
    let name = state.factor_name.trim().to_string();
    let ready = !name.is_empty() && !view.factors.iter().any(|f| f.name == name);
    if write_control(ui, ready, egui::Button::new("Add factor"), "project.groups.add-factor").clicked() {
        action = Some(GroupsAction::AddFactor { name, groups: name_list(&state.factor_groups) });
        state.factor_name.clear();
        state.factor_groups.clear();
    }
    if view.factors.len() > 1 && !view.blind {
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Group the scans by");
            let mut chosen = view.group_by.clone();
            let combo = egui::ComboBox::from_id_salt("analysis_group_by").selected_text(&chosen).show_ui(ui, |ui| {
                for f in &view.factors {
                    ui.selectable_value(&mut chosen, f.name.clone(), &f.name);
                }
            });
            tip(combo.response, "project.groups.group-by");
            if chosen != view.group_by {
                action = Some(GroupsAction::GroupBy(chosen));
            }
        });
    }
    ui.separator();
    if tip(ui.button("Close"), "project.groups.close").clicked() {
        action = Some(GroupsAction::Close);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_group_names() {
        assert_eq!(name_list(" A, B ,,A, C"), ["A", "B", "C"]);
        assert!(name_list("  , ").is_empty());
    }

    #[test]
    fn new_names_are_checked() {
        let taken = ["A", "B"];
        let problem = |text: &str| name_problem(text, "A", taken.iter(), "group");
        assert_eq!(problem("C"), None);
        // the same name is allowed: it changes nothing
        assert_eq!(problem(" A "), None);
        assert_eq!(problem("  ").as_deref(), Some("Type a name."));
        assert_eq!(problem("B").as_deref(), Some("There is a group \"B\" already."));
    }

    #[test]
    fn an_edit_of_a_group_that_is_gone_is_forgotten() {
        let view = GroupsView {
            factors: vec![FactorGroupsView { name: "F".into(), groups: vec![GroupRowView { name: "A".into(), ..Default::default() }] }],
            ..Default::default()
        };
        for (edit, stays) in [
            (Edit::RenameGroup { factor: "F".into(), group: "A".into(), text: "x".into() }, true),
            (Edit::DeleteGroup { factor: "F".into(), group: "Z".into(), move_to: None }, false),
            (Edit::RenameFactor { factor: "F".into(), text: "x".into() }, true),
            (Edit::DeleteFactor { factor: "G".into() }, false),
        ] {
            let mut state = GroupsState { edit: Some(edit), ..Default::default() };
            repair(&mut state, &view);
            assert_eq!(state.edit.is_some(), stays);
        }
    }
}
