//! The window "Propose classes": groups of voxels that look alike, found without painting.

use crate::common::{Icon, RunView, hint, icon, read_only, run_row, short, swatch, write_control};
use egui::{Context, Ui};
use rvox_ui_help::tip;

/// Smallest and largest number of groups.
pub const GROUP_RANGE: (u32, u32) = (2, 8);

/// One group of the table.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProposeGroupView {
    pub name: String,
    pub color: [u8; 3],
    /// Share of the voxels, 0 to 1.
    pub share: f32,
    /// Mean grey value.
    pub grey: f32,
    /// "Use as class" is ticked.
    pub ticked: bool,
}

/// What the program knows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProposeView {
    /// Why no groups can be proposed now.
    pub why_not: Option<String>,
    /// Values that the ticked features give for each voxel.
    pub values: usize,
    /// The mask in words, when there is one.
    pub mask: Option<String>,
    /// The work that runs.
    pub run: Option<RunView>,
    /// The groups of a slice are in work: a spinner beside "Colour the slices".
    pub colouring: bool,
    /// The groups that were found; empty: none yet.
    pub groups: Vec<ProposeGroupView>,
    /// What the groups were made from, in one line.
    pub made_from: String,
    /// The groups do not fit what is set now, and why.
    pub warning: Option<String>,
    /// Why the last work failed.
    pub message: Option<String>,
}

/// What the user chose.
#[derive(Clone, Debug, PartialEq)]
pub struct ProposeState {
    /// Number of groups.
    pub k: u32,
    /// Look at the grey value only, not at the ticked features.
    pub grey_only: bool,
    /// Take voxels of the mask only, when there is one.
    pub only_inside: bool,
    /// Colour the slices with the groups.
    pub show: bool,
    /// Places in the table of the groups that are selected for "Merge".
    pub selected: Vec<usize>,
}

impl Default for ProposeState {
    fn default() -> Self {
        Self { k: 4, grey_only: false, only_inside: true, show: true, selected: Vec::new() }
    }
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProposeAction {
    /// Look for groups.
    Propose,
    Cancel,
    /// Put the selected groups into one.
    Merge(Vec<usize>),
    Rename(usize, String),
    /// "Use as class" of a group.
    Tick(usize, bool),
    /// Show the groups of the whole scan in the 3-D view.
    Show3d,
    /// Make classes of the ticked groups.
    UseAsClasses,
}

/// The line that says what a proposal is.
pub const START_LINE: &str = "The groups are a start. Correct them with the brush, then click Train now.";

/// Record where a control of row `i` is, for tours: `propose.name.2` is the name of the second group.
fn place(r: egui::Response, what: &str, i: usize) -> egui::Response {
    rvox_ui_help::record_rect(&r.ctx, &format!("propose.{what}.{}", i + 1), r.rect);
    r
}

fn table(ui: &mut Ui, view: &ProposeView, state: &mut ProposeState, busy: bool, action: &mut Option<ProposeAction>) {
    egui::Grid::new("propose_groups").num_columns(5).spacing([12.0, 4.0]).striped(true).show(ui, |ui| {
        for (title, topic) in [
            ("Group", "propose.group"),
            ("Share", "propose.share"),
            ("Mean grey", "propose.grey"),
            ("Name", "propose.name"),
            ("Use as class", "propose.tick"),
        ] {
            tip(ui.label(egui::RichText::new(title).weak().small()), topic);
        }
        ui.end_row();
        for (i, g) in view.groups.iter().enumerate() {
            ui.horizontal(|ui| {
                swatch(ui, g.color);
                let selected = state.selected.contains(&i);
                if tip(place(ui.selectable_label(selected, format!("{}", i + 1)), "group", i), "propose.group").clicked() {
                    if selected {
                        state.selected.retain(|&s| s != i);
                    } else {
                        state.selected.push(i);
                    }
                }
            });
            // Formula: percent = share * 100. A small group must not read as nothing.
            let percent = g.share * 100.0;
            let share = if percent > 0.0 && percent < 0.1 { "< 0.1 %".to_string() } else { format!("{percent:.1} %") };
            tip(ui.label(share), "propose.share");
            tip(ui.label(short(f64::from(g.grey), 0)), "propose.grey");
            let mut name = g.name.clone();
            let edit = egui::TextEdit::singleline(&mut name).id_salt(("propose_name", i));
            let size = egui::vec2(140.0, ui.spacing().interact_size.y);
            if tip(place(ui.add_enabled_ui(!busy, |ui| ui.add_sized(size, edit)).inner, "name", i), "propose.name").changed() {
                *action = Some(ProposeAction::Rename(i, name));
            }
            let mut ticked = g.ticked;
            if tip(place(ui.add_enabled(!busy, egui::Checkbox::without_text(&mut ticked)), "tick", i), "propose.tick").changed() {
                *action = Some(ProposeAction::Tick(i, ticked));
            }
            ui.end_row();
        }
    });
}

/// The content of the window.
pub fn propose_panel(ui: &mut Ui, view: &ProposeView, state: &mut ProposeState) -> Option<ProposeAction> {
    let mut action = None;
    state.k = state.k.clamp(GROUP_RANGE.0, GROUP_RANGE.1);
    state.selected.retain(|&s| s < view.groups.len());
    let busy = view.run.is_some();
    hint(ui, "RVox looks for groups of voxels that look alike. You do not paint anything.");
    ui.add_space(4.0);
    ui.add_enabled_ui(!busy, |ui| {
        ui.horizontal(|ui| {
            tip(ui.label("Number of groups"), "propose.k");
            ui.spacing_mut().slider_width = 130.0;
            tip(ui.add(egui::Slider::new(&mut state.k, GROUP_RANGE.0..=GROUP_RANGE.1)), "propose.k");
        });
        ui.horizontal_wrapped(|ui| {
            tip(ui.label("Use"), "propose.use");
            let values = if view.values == 1 { "1 value".to_string() } else { format!("{} values", view.values) };
            tip(ui.radio_value(&mut state.grey_only, false, format!("Features ticked in Advanced ({values})")), "propose.use");
            tip(ui.radio_value(&mut state.grey_only, true, "Grey value only"), "propose.use");
        });
        if let Some(mask) = &view.mask {
            tip(ui.checkbox(&mut state.only_inside, format!("Only inside the mask ({mask})")), "propose.inside");
        }
    });
    let again = if view.groups.is_empty() { "Propose" } else { "Propose again" };
    if tip(ui.add_enabled(!busy && view.why_not.is_none(), egui::Button::new(again)), "propose.run").clicked() {
        action = Some(ProposeAction::Propose);
    }
    if let Some(why) = &view.why_not {
        ui.add(egui::Label::new(egui::RichText::new(why).weak().small()).wrap());
    }
    if let Some(run) = &view.run
        && run_row(ui, run, "propose.cancel")
    {
        action = Some(ProposeAction::Cancel);
    }
    for text in view.message.iter().chain(&view.warning) {
        ui.horizontal_top(|ui| {
            icon(ui, Icon::Warn);
            ui.add(egui::Label::new(text).wrap());
        });
    }
    if view.groups.is_empty() {
        return action;
    }
    ui.separator();
    table(ui, view, state, busy, &mut action);
    ui.add(egui::Label::new(egui::RichText::new(&view.made_from).weak().small()).wrap());
    ui.horizontal_wrapped(|ui| {
        if tip(ui.add_enabled(!busy && state.selected.len() >= 2, egui::Button::new("Merge")), "propose.merge").clicked() {
            action = Some(ProposeAction::Merge(std::mem::take(&mut state.selected)));
        }
        tip(ui.checkbox(&mut state.show, "Colour the slices"), "propose.show");
        if view.colouring && state.show {
            ui.add(egui::Spinner::new().size(ui.spacing().interact_size.y - 4.0));
        }
        if tip(ui.add_enabled(!busy, egui::Button::new("Show in 3D")), "propose.show3d").clicked() {
            action = Some(ProposeAction::Show3d);
        }
    });
    ui.separator();
    hint(ui, START_LINE);
    let some = view.groups.iter().any(|g| g.ticked);
    if write_control(ui, some && !busy && !read_only(ui.ctx()), egui::Button::new("Use as classes"), "propose.use-as-classes").clicked() {
        action = Some(ProposeAction::UseAsClasses);
    }
    action
}

/// The title of the window.
pub const PROPOSE_TITLE: &str = "Propose classes";

/// The window "Propose classes". `at`: the place of its lower left corner when it opens for the first
/// time.
pub fn propose_window(ctx: &Context, at: egui::Pos2, open: &mut bool, view: &ProposeView, state: &mut ProposeState) -> Option<ProposeAction> {
    egui::Window::new(PROPOSE_TITLE)
        .open(open)
        .resizable(false)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .default_pos(at)
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 40.0).clamp(200.0, 420.0));
            propose_panel(ui, view, state)
        })
        .and_then(|r| r.inner.flatten())
}
