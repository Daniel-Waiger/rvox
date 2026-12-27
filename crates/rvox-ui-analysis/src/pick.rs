//! The panel of the tools that pick objects on the 3-D surface.

use crate::common::{RunView, finite_or, hint, run_row};
use egui::Ui;
use rvox_ui_help::tip;

/// Smallest and largest brush width in micrometres.
pub const BRUSH_UM_RANGE: (f64, f64) = (1.0, 5000.0);

/// What a drag or a click in the 3-D view does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PickTool {
    /// Turn the view.
    #[default]
    Orbit,
    /// Click one object.
    Wand,
    /// Drag over the surface to pick all objects under the brush.
    Spray,
    /// Click an object to take it away.
    Erase,
}

impl PickTool {
    const ALL: [(PickTool, &str, &str); 4] = [
        (PickTool::Orbit, "Orbit", "count.pick.orbit"),
        (PickTool::Wand, "Wand", "count.pick.wand"),
        (PickTool::Spray, "Spray", "count.pick.spray"),
        (PickTool::Erase, "Erase", "count.pick.erase"),
    ];
    /// What the tool does, in one line.
    pub fn hint(self) -> &'static str {
        match self {
            PickTool::Orbit => "Drag to turn the view.",
            PickTool::Wand => "Click one object to pick it.",
            PickTool::Spray => "Drag over the surface to pick the objects under the brush.",
            PickTool::Erase => "Click a picked or found object to take it away.",
        }
    }
}

/// What the program knows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PickView {
    /// A scan is open.
    pub have_scan: bool,
    /// Objects the user picked.
    pub picks: u32,
    /// Objects found by "Find all like these".
    pub found: u32,
    pub can_undo: bool,
    /// Largest raw value of the data (255 or 65535); limits the tolerance.
    pub value_max: u32,
    /// A search that is going.
    pub run: Option<RunView>,
}

/// The settings of the tools.
#[derive(Clone, Debug, PartialEq)]
pub struct PickState {
    pub tool: PickTool,
    /// Brush width in micrometres.
    pub brush_um: f64,
    /// A voxel joins when its value is at most this far from the value at the click (raw values).
    pub tolerance: u32,
    pub visible_only: bool,
    pub split: bool,
    pub brighter_join: bool,
    /// "Clear" waits for a second click.
    pub confirm_clear: bool,
}

impl Default for PickState {
    fn default() -> Self {
        Self { tool: PickTool::Orbit, brush_um: 200.0, tolerance: 40, visible_only: true, split: true, brighter_join: false, confirm_clear: false }
    }
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickAction {
    FindSimilar,
    Undo,
    Clear,
    /// Stop the search.
    Cancel,
}

/// The picking section.
pub fn pick_panel(ui: &mut Ui, state: &mut PickState, view: &PickView) -> Option<PickAction> {
    let mut action = None;
    state.brush_um = finite_or(state.brush_um, 200.0).clamp(BRUSH_UM_RANGE.0, BRUSH_UM_RANGE.1);
    let value_max = if view.value_max == 0 { 255 } else { view.value_max };
    state.tolerance = state.tolerance.min(value_max);
    if !view.have_scan {
        hint(ui, "Open a scan to pick objects.");
        return None;
    }
    ui.horizontal_wrapped(|ui| {
        for (tool, name, topic) in PickTool::ALL {
            if tip(ui.selectable_label(state.tool == tool, name), topic).clicked() {
                state.tool = tool;
            }
        }
    });
    hint(ui, state.tool.hint());
    ui.spacing_mut().slider_width = (ui.available_width() - 170.0).clamp(60.0, 200.0);
    ui.add_enabled_ui(matches!(state.tool, PickTool::Spray), |ui| {
        tip(
            ui.add(egui::Slider::new(&mut state.brush_um, BRUSH_UM_RANGE.0..=BRUSH_UM_RANGE.1).logarithmic(true).max_decimals(0).suffix(" µm").text("brush width")),
            "count.pick.brush",
        );
    });
    tip(ui.add(egui::Slider::new(&mut state.tolerance, 0..=value_max).logarithmic(value_max > 1000).text("tolerance")), "count.pick.tolerance");
    tip(ui.checkbox(&mut state.visible_only, "Pick and find only what I can see"), "count.pick.visible");
    tip(ui.checkbox(&mut state.split, "Split touching particles"), "count.pick.split");
    tip(ui.checkbox(&mut state.brighter_join, "Brighter voxels join"), "count.pick.brighter");
    ui.separator();

    if view.picks == 0 {
        hint(ui, "No picks yet. Pick a few particles with Wand or Spray.");
    } else {
        ui.label(format!("{} picked, {} found like these", view.picks, view.found));
    }
    let find = ui.add_enabled(view.picks > 0 && view.run.is_none(), egui::Button::new("Find all like these"));
    if tip(find, "count.pick.find").clicked() {
        action = Some(PickAction::FindSimilar);
    }
    if view.picks > 0 {
        let examples = if view.picks == 1 { "Uses the 1 pick as an example.".to_string() } else { format!("Uses the {} picks as examples.", view.picks) };
        let place = if state.visible_only { "Looks only at what you can see." } else { "Looks at the whole scan, also at hidden parts." };
        hint(ui, &format!("{examples} {place}"));
    }
    if let Some(run) = &view.run
        && run_row(ui, run, "count.pick.cancel")
    {
        action = Some(PickAction::Cancel);
    }
    let anything = view.picks > 0 || view.found > 0;
    if !anything {
        state.confirm_clear = false;
    }
    ui.horizontal_wrapped(|ui| {
        if tip(ui.add_enabled(view.can_undo, egui::Button::new("Undo")), "count.pick.undo").clicked() {
            action = Some(PickAction::Undo);
        }
        if state.confirm_clear {
            ui.label("Clear all picks?");
            if tip(ui.button("Yes"), "count.pick.clear").clicked() {
                state.confirm_clear = false;
                action = Some(PickAction::Clear);
            }
            if tip(ui.button("No"), "count.pick.clear").clicked() {
                state.confirm_clear = false;
            }
        } else if tip(ui.add_enabled(anything, egui::Button::new("Clear")), "count.pick.clear").clicked() {
            state.confirm_clear = true;
        }
    });
    action
}
