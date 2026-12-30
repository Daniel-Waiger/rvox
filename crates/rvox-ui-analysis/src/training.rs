//! The training panel: what the classifier was trained on, how good it looks, and the buttons to
//! use it.

use crate::changed::ChangedAction;
use crate::check::CheckView;
use crate::common::{Icon, RunView, counted, field, finite_or, hint, icon, run_row, short, warning_box};
use egui::{Color32, Ui};
use rvox_core::NeighbourUse;
use rvox_ui_help::tip;

/// Whether the labels of a group went into the training.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GroupCoverView {
    pub name: String,
    pub covered: bool,
}

/// What the program knows about the classifier.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TrainingView {
    /// A classifier is ready.
    pub trained: bool,
    pub voxels: u64,
    pub scans: u32,
    /// Training time.
    pub seconds: f32,
    pub groups: Vec<GroupCoverView>,
    /// Share of right answers (0 to 1) on labelled voxels that each tree did not see.
    pub oob_accuracy: Option<f32>,
    pub weakest_class: Option<String>,
    /// Where the work runs: the name of the graphics card, or "CPU".
    pub device: String,
    /// Time to predict one slice, milliseconds.
    pub slice_ms: Option<f32>,
    /// Number of the version that "Save as new version" makes.
    pub next_version: u32,
    /// A run that is going.
    pub run: Option<RunView>,
    /// A training or a prediction works in the background: "Live update" shows a spinner.
    pub busy: bool,
    /// Fill of the "Live update" button when it is on: the colour of its section
    /// (transparent: the selection colour).
    pub accent: Color32,
    /// A message, for example why the training failed.
    pub message: Option<String>,
    /// The honest checks: held-out strokes and another scan.
    pub check: CheckView,
    /// The open scan has another grey scale than the training scans.
    pub grey_warning: Option<String>,
    /// Why the grey scales were not compared.
    pub grey_note: Option<String>,
    /// Strokes were painted that the classifier was not trained on.
    pub strokes_not_trained: bool,
    /// The mask of the open scan, when it has one.
    pub inside: Option<InsideView>,
    /// "Use the neighbours".
    pub neighbours: NeighbourUse,
    /// Radius of the smoothing in voxels.
    pub radius: u8,
    /// A classifier was trained in this session and its result is not smoothed: say once that it
    /// can be.
    pub suggest_smooth: bool,
    /// The second pass, as far as the classifier has one.
    pub second: SecondView,
}

/// The state of the second pass. (Whether it is wanted: [`TrainingView::neighbours`].)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SecondView {
    /// It is trained, after the first pass that is in use.
    pub trained: bool,
    /// Its training runs, or starts by itself: "Live update" waits for a pause.
    pub coming: bool,
    /// Share of right answers (0 to 1) on strokes that the training did not see.
    pub held_out: Option<f32>,
    /// Training time.
    pub seconds: f32,
}

/// The hint after the first training. It goes when the list was opened once.
pub const SPECKLE_HINT: &str = "Speckle in the result? Try Use the neighbours: Smooth the result.";

/// The warning next to the save button.
pub const NOT_TRAINED_TEXT: &str = "The classifier does not include the latest strokes. Turn on Live update to train it.";

/// What the user chose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrainingState {
    /// Train at once and again after each stroke. Off until the user clicks the button.
    pub live_update: bool,
    /// Id of the scan that "Score on this scan" scores.
    pub score_scan: Option<String>,
    /// The list "Use the neighbours" was opened once since the program started.
    pub neighbours_opened: bool,
}

/// The mask of the open scan, as far as the step Train needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InsideView {
    /// Only voxels of the mask train and get a class.
    pub on: bool,
    /// The mask in words.
    pub mask: String,
    /// Painted voxels that are outside the mask.
    pub outside: u64,
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingAction {
    /// The "Live update" button was clicked: on (true) or off.
    LiveUpdate(bool),
    /// Train once (shown when Live update is off).
    TrainNow,
    /// Go to the step Count, where the whole open scan is run and counted.
    Predict,
    /// Store the classifier as a new version.
    SaveVersion,
    /// Stop the run.
    Cancel,
    /// Score on held-out strokes of this scan.
    CheckStrokes,
    /// Score on the painted voxels of the scan in [`TrainingState::score_scan`].
    ScoreScan,
    /// Stop the running check.
    CancelCheck,
    /// The part "Changed by the neighbours" of the step Check.
    Changed(ChangedAction),
    /// Train and predict only inside the mask, or in the whole scan.
    OnlyInside(bool),
    /// "Use the neighbours": an entry of the list was chosen.
    Neighbours(NeighbourUse),
    /// Radius of the smoothing in voxels.
    SmoothRadius(u8),
}

/// The share of right answers as words: 0.9634 gives "96 %", that is `share * 100`, rounded.
fn percent(share: f32) -> String {
    format!("{:.0} %", finite_or(f64::from(share), 0.0).clamp(0.0, 1.0) * 100.0)
}

/// The training time in words: with tenths below 10 s, so that a short run is not "0 s".
fn time_text(seconds: f32) -> String {
    let s = finite_or(f64::from(seconds), 0.0).max(0.0);
    if s < 0.05 {
        "under 0.1 s".into()
    } else if s < 9.95 {
        format!("{s:.1} s")
    } else {
        format!("{s:.0} s")
    }
}

fn report(ui: &mut Ui, view: &TrainingView) {
    let voxels = counted(view.voxels, "voxel", "voxels");
    let scans = counted(view.scans.into(), "scan", "scans");
    tip(field(ui, "Trained on", format!("{voxels} from {scans}, in {}", time_text(view.seconds))), "train.trained");
    if !view.groups.is_empty() {
        let r = ui.horizontal_top(|ui| {
            let width = (ui.available_width() * 0.36).min(112.0);
            ui.allocate_ui_with_layout(egui::vec2(width, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.set_min_width(width);
                ui.add(egui::Label::new("Groups covered").wrap());
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for g in &view.groups {
                    icon(ui, if g.covered { Icon::Check } else { Icon::Cross });
                    ui.label(&g.name);
                    ui.add_space(4.0);
                }
            });
        });
        tip(r.response, "train.groups");
    }
    let second = matches!(view.neighbours, NeighbourUse::SecondPass | NeighbourUse::Both);
    let plain = match view.neighbours {
        NeighbourUse::Off => "",
        NeighbourUse::Smooth => ", not smoothed",
        NeighbourUse::SecondPass | NeighbourUse::Both => ", first pass only",
    };
    let check = match view.oob_accuracy {
        Some(a) => format!("{} right on labelled voxels that each tree did not see{plain}", percent(a)),
        None => "not known".into(),
    };
    tip(field(ui, "Out-of-bag check", check), "train.oob");
    if second {
        let s = &view.second;
        let text = match (s.trained, s.coming, s.held_out) {
            (false, true, _) => "in training".to_string(),
            (false, false, _) => "not trained: click Train now".to_string(),
            (true, _, None) => format!("trained in {}", time_text(s.seconds)),
            (true, _, Some(a)) => {
                let plain = if view.neighbours == NeighbourUse::Both { ", not smoothed" } else { "" };
                format!("{} right on strokes that the training did not see{plain}, trained in {}", percent(a), time_text(s.seconds))
            }
        };
        tip(field(ui, "Second pass", text), "train.second");
    }
    if let Some(w) = &view.weakest_class {
        tip(field(ui, "Weakest class", w.as_str()), "train.weakest");
    }
}

/// Size of the "Live update" button. It does not change with the text or the spinner.
const LIVE_SIZE: egui::Vec2 = egui::vec2(184.0, 28.0);
/// Fill of the "Live update" button while it is on.
const LIVE_ON_FILL: Color32 = Color32::from_rgb(34, 150, 84);

/// The "Live update" toggle: a normal button when off, filled when on, with a spinner while
/// the program works. True when it was clicked (`state` then holds the new value).
fn live_button(ui: &mut Ui, view: &TrainingView, state: &mut TrainingState) -> bool {
    let on = state.live_update;
    let button = if on {
        // A fixed, bright green: "on" must be clear at a glance on every section colour.
        let fill = LIVE_ON_FILL;
        egui::Button::new(egui::RichText::new("Live update: on").strong().color(Color32::WHITE))
            .fill(fill)
            .stroke(egui::Stroke::new(1.5, Color32::WHITE))
    } else {
        egui::Button::new("Live update")
    };
    let response = tip(ui.add_sized(LIVE_SIZE, button), "train.live");
    if on && view.busy {
        let side = response.rect.height() - 10.0;
        let centre = egui::pos2(response.rect.left() + 8.0 + side / 2.0, response.rect.center().y);
        egui::Spinner::new().color(Color32::WHITE).paint_at(ui, egui::Rect::from_center_size(centre, egui::Vec2::splat(side)));
    }
    if response.clicked() {
        state.live_update = !on;
    }
    response.clicked()
}

/// The list: each entry, its help topic, and what it costs (measured with `scan_speed` of
/// `rvox-train`: a run over a whole scan takes 1.2 times as long with the smoothing, 1.8 to 2 times
/// with a second pass, 2 to 2.1 times with both).
const NEIGHBOURS: [(NeighbourUse, &str, &str, &str); 4] = [
    (NeighbourUse::Off, "Off", "train.neighbours.off", ""),
    (NeighbourUse::Smooth, "Smooth the result", "train.neighbours.smooth", "A run over the whole scan takes about 1.2 times as long."),
    (
        NeighbourUse::SecondPass,
        "Second pass",
        "train.neighbours.second",
        "Learns again, from the first result around each voxel. A run over the whole scan takes about 2 times as long.",
    ),
    (NeighbourUse::Both, "Both", "train.neighbours.both", "The second pass, then smoothed. A run over the whole scan takes about 2 times as long."),
];

/// The list "Use the neighbours".
fn neighbours_row(ui: &mut Ui, view: &TrainingView, state: &mut TrainingState) -> Option<TrainingAction> {
    let mut action = None;
    let (_, now, _, cost) = NEIGHBOURS.into_iter().find(|n| n.0 == view.neighbours).unwrap_or(NEIGHBOURS[0]);
    ui.horizontal_wrapped(|ui| {
        ui.label("Use the neighbours");
        let combo = egui::ComboBox::from_id_salt("rvox_neighbours").selected_text(now).width(150.0).show_ui(ui, |ui| {
            for (mode, name, topic, _) in NEIGHBOURS {
                if tip(ui.selectable_label(mode == view.neighbours, name), topic).clicked() && mode != view.neighbours {
                    action = Some(TrainingAction::Neighbours(mode));
                }
            }
        });
        state.neighbours_opened |= combo.inner.is_some();
        tip(combo.response, "train.neighbours");
    });
    if !cost.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(cost).small()).wrap());
    }
    if view.suggest_smooth && !state.neighbours_opened {
        ui.add(egui::Label::new(egui::RichText::new(SPECKLE_HINT).weak().small()).wrap());
    }
    action
}

/// The radius of the smoothing, under Advanced.
pub fn neighbours_advanced(ui: &mut Ui, view: &TrainingView) -> Option<TrainingAction> {
    let mut radius = view.radius;
    let slider = egui::Slider::new(&mut radius, 1..=3).text("Smoothing radius (voxels)");
    let smooths = matches!(view.neighbours, NeighbourUse::Smooth | NeighbourUse::Both);
    let changed = tip(ui.add_enabled(smooths, slider), "train.smooth-radius").changed();
    changed.then_some(TrainingAction::SmoothRadius(radius))
}

/// The training part of the step Train.
pub fn training_panel(ui: &mut Ui, view: &TrainingView, state: &mut TrainingState) -> Option<TrainingAction> {
    let mut action = None;
    if let Some(m) = &view.inside {
        let mut on = m.on;
        if tip(ui.checkbox(&mut on, "Only inside the mask"), "train.inside").changed() {
            action = Some(TrainingAction::OnlyInside(on));
        }
        let mut line = m.mask.clone();
        if m.on && m.outside > 0 {
            line.push_str(&format!(". {} painted outside the mask: kept, not used", counted(m.outside, "voxel is", "voxels are")));
        }
        ui.add(egui::Label::new(egui::RichText::new(line).small()).wrap());
    }
    if let Some(a) = neighbours_row(ui, view, state) {
        action = Some(a);
    }
    if live_button(ui, view, state) {
        action = Some(TrainingAction::LiveUpdate(state.live_update));
    }
    let explain = if state.live_update { "Trains again after each stroke. Click to stop." } else { "Off: painting only stores labels." };
    ui.add(egui::Label::new(egui::RichText::new(explain).small()).wrap());
    if !state.live_update && tip(ui.add_enabled(view.run.is_none(), egui::Button::new("Train now")), "train.now").clicked() {
        action = Some(TrainingAction::TrainNow);
    }
    if view.trained {
        report(ui, view);
    } else if state.live_update {
        hint(ui, "Not trained yet. Paint voxels of two classes or more.");
    } else {
        hint(ui, "Not trained yet. Paint voxels of two classes or more, then click Live update.");
    }
    if !view.device.is_empty() {
        let speed = match view.slice_ms {
            Some(ms) if ms.is_finite() && ms >= 0.0 => format!("{}, {} ms per slice", view.device, short(f64::from(ms), 0)),
            _ => view.device.clone(),
        };
        tip(field(ui, "Runs on", speed), "train.device");
    }
    if let Some(m) = &view.message {
        ui.horizontal_top(|ui| {
            icon(ui, Icon::Warn);
            ui.add(egui::Label::new(m).wrap());
        });
    }
    if let Some(run) = &view.run
        && run_row(ui, run, "train.cancel")
    {
        action = Some(TrainingAction::Cancel);
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        let ready = view.trained && view.run.is_none();
        if tip(ui.add_enabled(ready, egui::Button::new("Count this scan")), "train.predict").clicked() {
            action = Some(TrainingAction::Predict);
        }
        let save = if view.next_version > 0 { format!("Save as v{}", view.next_version) } else { "Save as new version".to_string() };
        if crate::common::write_control(ui, view.trained, egui::Button::new(save), "train.save").clicked() {
            action = Some(TrainingAction::SaveVersion);
        }
    });
    // With live update on, the training follows each stroke by itself.
    if view.trained && view.strokes_not_trained && !state.live_update {
        warning_box(ui, NOT_TRAINED_TEXT);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn training_times() {
        assert_eq!(time_text(0.0), "under 0.1 s");
        assert_eq!(time_text(0.42), "0.4 s");
        assert_eq!(time_text(3.0), "3.0 s");
        assert_eq!(time_text(75.4), "75 s");
        assert_eq!(time_text(f32::NAN), "under 0.1 s");
    }
}
