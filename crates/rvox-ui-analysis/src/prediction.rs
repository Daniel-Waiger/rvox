//! The prediction of the whole scan in the 3D view: the section of the side panel.

use crate::common::{Icon, RunView, hint, icon, run_row, swatch};
use egui::Ui;
use rvox_ui_help::tip;

/// Which colours the 3D view draws over the volume. There is room for one of them at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OverlayChoice {
    /// The picked and counted objects.
    #[default]
    Objects,
    /// The class that the classifier gives to each voxel.
    Prediction,
    /// No colours.
    Off,
}

/// One class of the prediction.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PredictionClassView {
    pub name: String,
    pub color: [u8; 3],
    /// Its colour is drawn in the 3D view.
    pub shown: bool,
}

/// The prediction that was made.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PredictionResultView {
    /// Made with the classifier that is in force now.
    pub current: bool,
    /// One line: the size and where and how long it ran.
    pub summary: String,
    pub classes: Vec<PredictionClassView>,
}

/// What the program knows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PredictionView {
    /// A classifier is trained and a whole scan is loaded: a prediction can be made.
    pub ready: bool,
    /// Why it cannot be made now.
    pub why_not: Option<String>,
    pub result: Option<PredictionResultView>,
    /// The classification that runs, or the sending of its result to the graphics card.
    pub run: Option<RunView>,
    /// What the 3D view draws.
    pub layer: OverlayChoice,
    /// There are picked or counted objects that the 3D view could draw.
    pub has_objects: bool,
    /// A message, for example why the last run failed.
    pub message: Option<String>,
}

/// What the user chose.
#[derive(Clone, Debug, PartialEq)]
pub struct PredictionState {
    /// Strength of the class colours, 0 to 1.
    pub opacity: f32,
    /// Draw the voxels of the checked classes only; all other voxels are left out.
    pub only_checked: bool,
}

impl Default for PredictionState {
    fn default() -> Self {
        Self { opacity: 0.8, only_checked: false }
    }
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredictionAction {
    /// Classify the whole scan and show it.
    Run,
    /// Stop the classification.
    Cancel,
    /// Draw these colours in the 3D view.
    Choose(OverlayChoice),
    /// Show or hide the colour of the class with this index.
    SetShown(usize, bool),
}

/// The section "Prediction" of the 3D view.
pub fn prediction_panel(ui: &mut Ui, view: &PredictionView, state: &mut PredictionState) -> Option<PredictionAction> {
    let mut action = None;
    if view.result.is_none() {
        hint(ui, "Show the class of every voxel in the 3D view. The whole scan is classified when you click.");
    }
    let label = if view.result.is_some() { "Make the prediction again" } else { "Show prediction in 3D" };
    let can_run = view.ready && view.run.is_none();
    if tip(ui.add_enabled(can_run, egui::Button::new(label)), "predict.run").clicked() {
        action = Some(PredictionAction::Run);
    }
    if let Some(why) = &view.why_not {
        ui.add(egui::Label::new(egui::RichText::new(why).weak().small()).wrap());
    }
    if let Some(run) = &view.run
        && run_row(ui, run, "predict.cancel")
    {
        action = Some(PredictionAction::Cancel);
    }
    if let Some(m) = &view.message {
        ui.horizontal_top(|ui| {
            icon(ui, Icon::Warn);
            ui.add(egui::Label::new(m).wrap());
        });
    }
    if let Some(result) = &view.result {
        let line = ui.horizontal_top(|ui| {
            icon(ui, if result.current { Icon::Check } else { Icon::Warn });
            let text = if result.current {
                "Current: made with the classifier in force."
            } else {
                "Not current: the classifier changed after this prediction was made."
            };
            ui.add(egui::Label::new(text).wrap());
        });
        tip(line.response, "predict.state");
        ui.add(egui::Label::new(egui::RichText::new(&result.summary).small()).wrap());
    }

    // The choice of the colours matters only when there are two things to choose from, or
    // when the colours of the prediction can be turned off.
    if view.result.is_some() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            tip(ui.label("Colours in 3D"), "predict.layer");
            for (choice, text) in [(OverlayChoice::Prediction, "Prediction"), (OverlayChoice::Objects, "Objects"), (OverlayChoice::Off, "None")] {
                let enabled = choice != OverlayChoice::Objects || view.has_objects;
                if tip(ui.add_enabled(enabled, egui::Button::selectable(view.layer == choice, text)), "predict.layer").clicked() {
                    action = Some(PredictionAction::Choose(choice));
                }
            }
        });
    }
    if let Some(result) = &view.result {
        for (i, class) in result.classes.iter().enumerate() {
            ui.horizontal(|ui| {
                swatch(ui, class.color);
                let mut shown = class.shown;
                if tip(ui.checkbox(&mut shown, &class.name), "predict.class").changed() {
                    action = Some(PredictionAction::SetShown(i, shown));
                }
            });
        }
        tip(ui.checkbox(&mut state.only_checked, "Show only the checked classes"), "predict.only");
        ui.horizontal(|ui| {
            tip(ui.label("Opacity"), "predict.opacity");
            tip(ui.add(egui::Slider::new(&mut state.opacity, 0.05..=1.0).fixed_decimals(2)), "predict.opacity");
        });
    }
    action
}
