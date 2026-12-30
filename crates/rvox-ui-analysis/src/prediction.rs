//! The prediction of the whole scan in the 3D view: the section of the side panel and the window
//! of the export.

use crate::common::{Icon, RunView, hint, icon, run_row, swatch};
use egui::{Context, Ui};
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
    /// Made with the classifier and the mask that are in force now.
    pub current: bool,
    /// One line: the size and where and how long it ran.
    pub summary: String,
    /// The part of the scan that has a class, in words, when it is not the whole scan.
    pub part: Option<String>,
    /// The run was stopped before its end: the result cannot be exported.
    pub unfinished: bool,
    /// The colours are the groups of a proposal, not the classes of a classifier. They cannot be
    /// exported: a group is not a class until the user checks it.
    pub groups: bool,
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
    /// What the clip box holds, in words, when it is smaller than the scan.
    pub clip: Option<String>,
    /// What the 3D view draws.
    pub layer: OverlayChoice,
    /// There are picked or counted objects that the 3D view could draw.
    pub has_objects: bool,
    /// The export that runs.
    pub export: Option<RunView>,
    /// A message, for example why the last run failed.
    pub message: Option<String>,
    /// A line about the picture, for example that its colours are coarse; empty = none.
    pub note: String,
}

/// What the user chose.
#[derive(Clone, Debug, PartialEq)]
pub struct PredictionState {
    /// Strength of the class colours, 0 to 1.
    pub opacity: f32,
    /// Draw the voxels of the checked classes only; all other voxels are left out.
    pub only_checked: bool,
    /// Classify only the voxels inside the clip box, when it is smaller than the scan.
    pub only_clip: bool,
}

impl Default for PredictionState {
    fn default() -> Self {
        Self { opacity: 0.8, only_checked: false, only_clip: true }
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
    /// Open the export window.
    Export,
    CancelExport,
}

/// The section "Prediction" of the 3D view.
pub fn prediction_panel(ui: &mut Ui, view: &PredictionView, state: &mut PredictionState) -> Option<PredictionAction> {
    let mut action = None;
    if view.result.is_none() {
        hint(ui, "Show the class of the voxels in the 3D view. The work starts when you click, and the picture fills.");
    }
    let mut only = state.only_clip && view.clip.is_some();
    ui.add_enabled_ui(view.clip.is_some() && view.run.is_none(), |ui| {
        if tip(ui.checkbox(&mut only, "Only inside the clip box"), "predict.clip").changed() {
            state.only_clip = only;
        }
    });
    if only && let Some(clip) = &view.clip {
        ui.add(egui::Label::new(egui::RichText::new(clip).weak().small()).wrap());
    }
    let label = if view.result.as_ref().is_some_and(|r| !r.groups) { "Make the prediction again" } else { "Show prediction in 3D" };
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
    if !view.note.is_empty() {
        ui.add(egui::Label::new(&view.note).wrap());
    }
    if let Some(m) = &view.message {
        ui.horizontal_top(|ui| {
            icon(ui, Icon::Warn);
            ui.add(egui::Label::new(m).wrap());
        });
    }
    if let Some(result) = &view.result {
        if view.run.is_none()
            && let Some(part) = &result.part
        {
            let line = ui.horizontal_top(|ui| {
                icon(ui, if result.unfinished { Icon::Warn } else { Icon::Dash });
                ui.add(egui::Label::new(part).wrap());
            });
            tip(line.response, "predict.part");
        }
        // While the picture fills, only bad news shows, without a topic: tours wait for the
        // topic to see the end.
        let running = view.run.is_some();
        let line = (!running || !result.current).then(|| ui.horizontal_top(|ui| {
            icon(ui, if result.current { Icon::Check } else { Icon::Warn });
            let text = match (result.groups, result.current) {
                (false, true) => "Current: made with the classifier in force.",
                (false, false) => "Not current: the classifier or the mask changed after this prediction was made.",
                (true, true) => "Groups of \"Propose classes\". They are not classes of a classifier, so they cannot be exported.",
                (true, false) => "Not current: the proposed groups or the mask changed after this picture was made.",
            };
            ui.add(egui::Label::new(text).wrap());
        }));
        if let Some(line) = line.filter(|_| !running) {
            tip(line.response, "predict.state");
        }
        ui.add(egui::Label::new(egui::RichText::new(&result.summary).small()).wrap());
    }

    // The choice of the colours matters only when there are two things to choose from, or
    // when the colours of the prediction can be turned off.
    if let Some(groups) = view.result.as_ref().map(|r| r.groups) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            tip(ui.label("Colours in 3D"), "predict.layer");
            for (choice, text) in [(OverlayChoice::Prediction, if groups { "Groups" } else { "Prediction" }), (OverlayChoice::Objects, "Objects"), (OverlayChoice::Off, "None")] {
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
        if !result.groups && tip(ui.add_enabled(view.export.is_none() && view.run.is_none() && !result.unfinished, egui::Button::new("Export prediction...")), "predict.export").clicked() {
            action = Some(PredictionAction::Export);
        }
    }
    if let Some(run) = &view.export
        && run_row(ui, run, "predict.export.cancel")
    {
        action = Some(PredictionAction::CancelExport);
    }
    action
}

/// The file format of an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportFormat {
    /// One 8-bit TIFF file for each XY slice.
    #[default]
    TiffSlices,
    /// One NRRD file for the class map and for each mask.
    Nrrd,
}

/// What the export window shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ExportView {
    /// Size of the loaded volume in voxels.
    pub size: [u32; 3],
    /// Voxel size of the loaded volume in micrometres.
    pub voxel_um: [f64; 3],
    /// The loaded volume has every `step`-th voxel of the stored scan (1 = all).
    pub step: u32,
    /// The prediction was made with the classifier in force.
    pub current: bool,
    /// The box that was classified, in words, when it is not the whole scan.
    pub part: Option<String>,
    pub classes: u32,
}

/// What the user chose in the export window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportState {
    pub class_map: bool,
    pub masks: bool,
    pub format: ExportFormat,
}

impl Default for ExportState {
    fn default() -> Self {
        Self { class_map: true, masks: true, format: ExportFormat::TiffSlices }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportAction {
    /// Choose the folder and write the files.
    Export,
    Close,
}

/// About how many bytes the chosen files take: one byte for each voxel and each volume that is
/// written (the class map, and one mask for each class). The files are not compressed.
///
/// Formula: `bytes = voxels * (class map + masks * classes)`. Example: 1000 x 1000 x 400 voxels
/// with the class map and the masks of 3 classes are 400 MB * 4 = 1.6 GB.
pub fn export_bytes(size: [u32; 3], classes: u32, state: &ExportState) -> u64 {
    let voxels = size.iter().map(|&s| u64::from(s)).product::<u64>();
    let volumes = u64::from(state.class_map) + u64::from(state.masks) * u64::from(classes);
    voxels.saturating_mul(volumes)
}

/// A number of bytes in words: "1.6 GB", "35 MB".
pub fn size_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb >= 1000.0 { format!("{:.1} GB", mb / 1000.0) } else { format!("{:.0} MB", mb.max(1.0)) }
}

/// The window "Export prediction".
pub fn export_dialog(ctx: &Context, view: &ExportView, state: &mut ExportState) -> Option<ExportAction> {
    let mut action = None;
    let mut open = true;
    egui::Window::new("Export prediction")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 40.0).clamp(200.0, 420.0));
            tip(ui.checkbox(&mut state.class_map, "Class map: one volume with the class number of each voxel"), "predict.export.map");
            tip(ui.checkbox(&mut state.masks, "Masks: one black and white volume (0 and 255) for each class"), "predict.export.masks");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                tip(ui.label("Format"), "predict.export.format");
                tip(ui.radio_value(&mut state.format, ExportFormat::TiffSlices, "TIFF slices"), "predict.export.format");
                tip(ui.radio_value(&mut state.format, ExportFormat::Nrrd, "NRRD files"), "predict.export.format");
            });
            ui.add_space(4.0);
            let [x, y, z] = view.size;
            let [vx, vy, vz] = view.voxel_um;
            let voxel = if (vx - vy).abs() < 1e-6 && (vx - vz).abs() < 1e-6 {
                format!("{vx:.2} µm")
            } else {
                format!("{vx:.2} x {vy:.2} x {vz:.2} µm")
            };
            hint(ui, &format!("The files have the size of the loaded volume: {x} x {y} x {z} voxels of {voxel}."));
            if view.step > 1 {
                ui.horizontal_top(|ui| {
                    icon(ui, Icon::Warn);
                    let text = format!(
                        "The scan is loaded at reduced resolution (every voxel number {} on each axis). The export has this resolution, not that of the scan.",
                        view.step
                    );
                    ui.add(egui::Label::new(text).wrap());
                });
            }
            if !view.current {
                ui.horizontal_top(|ui| {
                    icon(ui, Icon::Warn);
                    let text = "This prediction is not current: the classifier changed after it was made. The files say so.";
                    ui.add(egui::Label::new(text).wrap());
                });
            }
            if let Some(part) = &view.part {
                ui.horizontal_top(|ui| {
                    icon(ui, Icon::Warn);
                    ui.add(egui::Label::new(format!("{part} The files have the size of the volume. All other voxels are 0, not classified.")).wrap());
                });
            }
            hint(ui, &format!("About {}. A new folder is made in the folder that you choose.", size_text(export_bytes(view.size, view.classes, state))));
            ui.separator();
            ui.horizontal(|ui| {
                let some = state.class_map || state.masks;
                if tip(ui.add_enabled(some, egui::Button::new("Choose folder and export...")), "predict.export.start").clicked() {
                    action = Some(ExportAction::Export);
                }
                if tip(ui.button("Close"), "predict.export.close").clicked() {
                    action = Some(ExportAction::Close);
                }
            });
        });
    if !open {
        action = Some(ExportAction::Close);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_sizes() {
        let mut s = ExportState::default();
        assert_eq!(export_bytes([1000, 1000, 400], 3, &s), 1_600_000_000);
        s.masks = false;
        assert_eq!(export_bytes([1000, 1000, 400], 3, &s), 400_000_000);
        s.class_map = false;
        assert_eq!(export_bytes([1000, 1000, 400], 3, &s), 0);
        assert_eq!(size_text(1_600_000_000), "1.6 GB");
        assert_eq!(size_text(35_400_000), "35 MB");
        assert_eq!(size_text(12), "1 MB");
    }
}
