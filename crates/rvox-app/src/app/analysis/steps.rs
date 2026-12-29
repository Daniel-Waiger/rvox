//! The Analysis tab: the start page, the project line, the numbered steps, the table of all scans,
//! and the bar over the picture.
//!
//! One step is open at a time. The picture follows it ([`Step::picture`]); in the steps that work on
//! the voxels the user can look at the other picture too ([`Analysis::view`]). A step that is folded
//! stays the current one: its picture and its tool stay.

use super::super::{RvoxApp, Tab};
use super::Analysis;
use crate::sections::{self, StepLine, StepState};
use egui::Ui;
use rvox_ui_analysis::OverlayChoice;
use rvox_ui_help::tip;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum Step {
    Mask,
    #[default]
    Train,
    Check,
    Count,
    Review,
    Compare,
    /// The table of all scans, below the numbered steps.
    Scans,
}

/// What the picture area shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Picture {
    Slices,
    Volume,
    /// The plot of the comparison.
    Plot,
    /// The table of the scans.
    Table,
}

impl Step {
    pub const NUMBERED: [Step; 6] = [Step::Mask, Step::Train, Step::Check, Step::Count, Step::Review, Step::Compare];

    pub fn title(self) -> &'static str {
        match self {
            Step::Mask => "Mask",
            Step::Train => "Train",
            Step::Check => "Check",
            Step::Count => "Count",
            Step::Review => "Review",
            Step::Compare => "Compare",
            Step::Scans => "All scans",
        }
    }

    pub fn picture(self) -> Picture {
        match self {
            Step::Mask | Step::Train | Step::Check => Picture::Slices,
            Step::Count | Step::Review => Picture::Volume,
            Step::Compare => Picture::Plot,
            Step::Scans => Picture::Table,
        }
    }
}

impl Analysis {
    /// The picture of the open step, or the one that the user chose instead.
    pub fn picture(&self) -> Picture {
        self.view.unwrap_or(self.step.picture())
    }

    /// The start page shows: no project is open, and the user did not choose to work without one.
    pub fn on_start_page(&self) -> bool {
        !self.has_project() && !self.without_project
    }
}

/// Open a step. The tool of the step before goes off, and the picture is the one of the step.
pub(in crate::app) fn open(app: &mut RvoxApp, step: Step) {
    app.analysis.folded = false;
    if app.analysis.step == step {
        return;
    }
    app.all_tools_off();
    app.analysis.step = step;
    app.analysis.view = None;
    if matches!(step, Step::Count | Step::Review) && app.analysis.count.watch().1 {
        // The objects of the count, not the prediction of the step before.
        app.analysis.predict.choose_layer(OverlayChoice::Objects);
    }
    app.state.invalidate_render();
}

/// Show the Analysis tab with this step.
pub(in crate::app) fn go(app: &mut RvoxApp, step: Step) {
    app.set_tab(Tab::Analysis);
    open(app, step);
}

/// Look at the other picture in this step.
pub(in crate::app) fn look_at(app: &mut RvoxApp, picture: Picture) {
    if app.analysis.picture() != picture {
        // A tool belongs to one picture: a brush paints on slices, the wand picks in 3D.
        app.all_tools_off();
        app.analysis.view = Some(picture);
        app.state.invalidate_render();
    }
}

// ------------------------------------------------------------------ side panel

/// What the closed steps show. Made anew in each frame from what the screens hold.
fn state_of(app: &RvoxApp, step: Step) -> StepState {
    match step {
        Step::Mask => StepState { lines: Vec::new(), todo: "next version".into() },
        Step::Train => super::train::step_state(app),
        Step::Check => super::train::check_state(app),
        Step::Count => super::count::step_state(app),
        Step::Review => super::count::review_state(app),
        Step::Compare => super::compare::step_state(app),
        Step::Scans => super::project::scans_state(app),
    }
}

fn body(app: &mut RvoxApp, ui: &mut Ui, step: Step) {
    match step {
        Step::Mask => {
            tip(ui.label("Coming in the next version."), "analysis.mask");
        }
        Step::Train => super::train::step(app, ui),
        Step::Check => super::train::check_step(app, ui),
        Step::Count => super::count::step(app, ui),
        Step::Review => super::count::review_step(app, ui),
        Step::Compare => super::compare::step(app, ui),
        Step::Scans => super::project::scans_step(app, ui),
    }
}

/// The side panel of the tab (inside the scroll area).
pub(in crate::app) fn side(app: &mut RvoxApp, ui: &mut Ui, force: Option<bool>) {
    let open_line = force.unwrap_or(app.analysis.project_open);
    let line = StepState { lines: vec![StepLine { text: super::project::line_text(app), warn: false }], todo: String::new() };
    let (clicked, _) = sections::step(ui, "Project", None, open_line, &line, |ui| super::project::project_step(app, ui));
    if clicked {
        app.analysis.project_open = !app.analysis.project_open;
    }
    let numbered = Step::NUMBERED.into_iter().enumerate().map(|(i, s)| (s, Some(i as u8 + 1)));
    for (step, number) in numbered.chain([(Step::Scans, None)]) {
        let current = app.analysis.step == step;
        let is_open = force.unwrap_or(current && !app.analysis.folded);
        let state = if is_open { StepState::default() } else { state_of(app, step) };
        let (clicked, _) = sections::step(ui, step.title(), number, is_open, &state, |ui| body(app, ui, step));
        if clicked {
            if current {
                app.analysis.folded = !app.analysis.folded;
            } else {
                open(app, step);
            }
        }
    }
}

/// The line of a step that needs a project, with the way to one.
pub(super) fn needs_project(app: &mut RvoxApp, ui: &mut Ui, why: &str) {
    ui.add(egui::Label::new(why).wrap());
    project_buttons(app, ui);
}

/// "New project..." and "Open project...".
fn project_buttons(app: &mut RvoxApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ui.horizontal_wrapped(|ui| {
        if tip(ui.button("New project..."), "analysis.start.new").clicked() {
            super::project::open_new_dialog(app);
        }
        if tip(ui.button("Open project..."), "analysis.start.open").clicked() {
            super::project::choose_project(app, &ctx);
        }
    });
}

/// The project line without a project.
pub(super) fn no_project(app: &mut RvoxApp, ui: &mut Ui) {
    ui.add(egui::Label::new("No project is open. You can train and count on this scan. Nothing is stored when you close the program.").wrap());
    project_buttons(app, ui);
    if tip(ui.button("Back to the start page"), "analysis.start.back").clicked() {
        app.all_tools_off();
        app.analysis.without_project = false;
    }
}

// ------------------------------------------------------------------ picture area

/// The bar over the picture of the steps that work on the voxels: which picture, and for slices
/// the plane, the slice and the window.
pub(in crate::app) fn picture_bar(app: &mut RvoxApp, ui: &mut Ui) {
    let picture = app.analysis.picture();
    if !matches!(picture, Picture::Slices | Picture::Volume) {
        return;
    }
    egui::Panel::top("analysis_picture_bar").resizable(false).show(ui, |ui| {
        rvox_ui_help::record_rect(ui.ctx(), "region.picture-bar", ui.max_rect().expand(4.0));
        ui.horizontal(|ui| {
            for (p, text) in [(Picture::Slices, "Slices"), (Picture::Volume, "3D")] {
                if tip(ui.selectable_label(picture == p, text), "analysis.picture").clicked() {
                    look_at(app, p);
                }
            }
            ui.separator();
            if picture == Picture::Slices {
                app.slice_bar(ui);
            } else if tip(ui.button("Fit"), "camera.view.fit").clicked() {
                app.state.fit_camera();
            }
        });
    });
}

/// The start page: what the tab is for, and the ways to begin.
pub(in crate::app) fn start_page(app: &mut RvoxApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    egui::CentralPanel::default().show(ui, |ui| {
        let rect = ui.max_rect();
        let inner = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width().min(560.0), rect.height().min(420.0)));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.vertical_centered(|ui| {
                tip(ui.label(egui::RichText::new("Analysis").size(26.0).strong()), "analysis.start");
                ui.add_space(4.0);
                ui.label("Count and compare objects in one scan or in many.");
                ui.add_space(14.0);
                let big = |text: &str| egui::Button::new(egui::RichText::new(text).size(15.0)).min_size(egui::vec2(270.0, 32.0));
                if tip(ui.add(big("New project...")), "analysis.start.new").clicked() {
                    super::project::open_new_dialog(app);
                }
                ui.add_space(4.0);
                if tip(ui.add(big("Open project...")), "analysis.start.open").clicked() {
                    super::project::choose_project(app, &ctx);
                }
                ui.add_space(4.0);
                let scan = app.state.volume.is_some();
                if tip(ui.add_enabled(scan, big("Try on this scan, no project")), "analysis.start.try").clicked() {
                    app.analysis.without_project = true;
                    open(app, Step::Train);
                }
                if !scan {
                    ui.weak("Open a scan first to work without a project.");
                }
                let recent: Vec<_> = app.state.settings.recent_projects.iter().take(6).cloned().collect();
                if !recent.is_empty() {
                    ui.add_space(14.0);
                    ui.weak("Recent projects");
                    for folder in recent {
                        let name = folder.file_stem().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
                        // The name on the page, the folder in the tooltip.
                        if rvox_ui_help::tip_with(ui.link(name), "analysis.start.recent", &folder.display().to_string()).clicked() {
                            super::project::open_recent(app, &folder);
                        }
                    }
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_has_a_colour_a_topic_and_a_picture() {
        for step in Step::NUMBERED.into_iter().chain([Step::Scans]) {
            assert!(crate::palette::TABLE.iter().any(|s| s.name == step.title()), "{step:?}");
            assert!(rvox_ui_help::topic(sections::topic_of(step.title())).is_some(), "{step:?}");
        }
        assert_eq!([Step::Train, Step::Count, Step::Compare].map(Step::picture), [Picture::Slices, Picture::Volume, Picture::Plot]);
    }

    #[test]
    fn the_picture_follows_the_step_until_the_user_looks_at_the_other_one() {
        let mut a = Analysis::new();
        assert!(a.on_start_page());
        assert_eq!((a.step, a.picture()), (Step::Train, Picture::Slices));
        a.view = Some(Picture::Volume);
        assert_eq!(a.picture(), Picture::Volume);
        a.without_project = true;
        assert!(!a.on_start_page());
    }
}
