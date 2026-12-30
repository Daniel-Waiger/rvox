//! The classifier part of the step Train: classes, brush tools, overlays, undo, and the controls of
//! its fold **Advanced**.

use crate::common::{counted, finite_or, hint, read_only, write_control, write_tip};
use egui::{Key, Ui, vec2};
use rvox_ui_help::tip;

/// Smallest and largest brush radius in voxels.
pub const BRUSH_RANGE: (f32, f32) = (0.5, 60.0);

/// One class of the classifier.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ClassView {
    pub name: String,
    pub color: [u8; 3],
    /// Voxels the user has painted with this class on the open scan.
    pub voxels: u64,
}

/// What the program knows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ClassifierView {
    pub classes: Vec<ClassView>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BrushTool {
    #[default]
    Brush,
    Eraser,
}

/// Where a brush stroke paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PaintIn {
    /// A disc on the shown slice.
    #[default]
    Slice,
    /// A ball through several slices.
    Ball,
}

/// What the user chose. The program reads the tool settings from here.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassifierState {
    /// Name of the classifier.
    pub name: String,
    /// Index of the class that the brush paints.
    pub active: usize,
    pub tool: BrushTool,
    /// Brush radius in voxels.
    pub brush_radius: f32,
    pub paint_in: PaintIn,
    pub show_labels: bool,
    pub show_prediction: bool,
    pub show_uncertainty: bool,
    /// A line on the slice: the plain scan left of it, the prediction right of it.
    pub wipe: bool,
    /// Opacity of the overlays, 0 to 1.
    pub opacity: f32,
    /// A class name that is being typed: class index and text.
    pub rename: Option<(usize, String)>,
    /// The class whose "Remove" waits for a second click.
    pub confirm_remove: Option<usize>,
}

impl Default for ClassifierState {
    fn default() -> Self {
        Self {
            name: String::new(),
            active: 0,
            tool: BrushTool::Brush,
            brush_radius: 5.0,
            paint_in: PaintIn::Slice,
            show_labels: true,
            show_prediction: true,
            show_uncertainty: false,
            wipe: false,
            opacity: 0.5,
            rename: None,
            confirm_remove: None,
        }
    }
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassifierAction {
    AddClass,
    RenameClass(usize, String),
    RecolorClass(usize, [u8; 3]),
    /// Remove the class; its painted voxels are erased.
    RemoveClass(usize),
    /// Open the window "Propose classes".
    Propose,
    Undo,
    Redo,
}

/// The number keys 1 to 9 choose a class, unless the user is typing.
fn number_key(ui: &Ui, classes: usize) -> Option<usize> {
    const KEYS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    if ui.ctx().egui_wants_keyboard_input() {
        return None;
    }
    ui.input(|i| if i.modifiers.any() { None } else { KEYS.iter().take(classes).position(|k| i.key_pressed(*k)) })
}

fn class_row(ui: &mut Ui, i: usize, class: &ClassView, state: &mut ClassifierState, action: &mut Option<ClassifierAction>) {
    ui.horizontal(|ui| {
        let key = if i < 9 { (i + 1).to_string() } else { String::new() };
        ui.allocate_ui_with_layout(vec2(10.0, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(10.0);
            ui.label(egui::RichText::new(key).weak().small());
        });
        let mut color = class.color;
        let picker = ui.add_enabled_ui(!read_only(ui.ctx()), |ui| ui.color_edit_button_srgb(&mut color)).inner;
        if write_tip(picker, "train.class.color").changed() && color != class.color {
            *action = Some(ClassifierAction::RecolorClass(i, color));
        }
        if let Some((editing, text)) = &mut state.rename
            && *editing == i
        {
            let r = tip(ui.add(egui::TextEdit::singleline(text).desired_width(140.0)), "train.class.rename");
            r.request_focus();
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let escape = ui.input(|i| i.key_pressed(Key::Escape));
            if tip(ui.small_button("OK"), "train.class.rename").clicked() || enter {
                let name = text.trim().to_string();
                if !name.is_empty() && name != class.name {
                    *action = Some(ClassifierAction::RenameClass(i, name));
                }
                state.rename = None;
            } else if escape {
                state.rename = None;
            }
            return;
        }
        // The voxel count goes to the right edge; the name takes the rest.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            tip(ui.label(egui::RichText::new(counted(class.voxels, "voxel", "voxels")).weak()), "train.class.voxels");
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let name = if class.name.is_empty() { "(no name)" } else { &class.name };
                let width = ui.available_width();
                let button = egui::Button::selectable(state.active == i, name).truncate();
                if tip(ui.add_sized(vec2(width, ui.spacing().interact_size.y), button.right_text("")), "train.class").clicked() {
                    state.active = i;
                    state.confirm_remove = None;
                }
            });
        });
    });
}

fn class_list(ui: &mut Ui, view: &ClassifierView, state: &mut ClassifierState, action: &mut Option<ClassifierAction>) {
    if view.classes.is_empty() {
        hint(ui, "No classes yet. Add one class for each thing to tell apart, for example particle and background.");
    }
    for (i, class) in view.classes.iter().enumerate() {
        class_row(ui, i, class, state, action);
    }
    let active = view.classes.get(state.active);
    ui.horizontal_wrapped(|ui| {
        if write_control(ui, true, egui::Button::new("Add class..."), "train.class.add").clicked() {
            *action = Some(ClassifierAction::AddClass);
        }
        if write_control(ui, active.is_some(), egui::Button::new("Rename"), "train.class.rename").clicked()
            && let Some(c) = active
        {
            state.rename = Some((state.active, c.name.clone()));
        }
        if write_control(ui, active.is_some(), egui::Button::new("Remove"), "train.class.remove").clicked() {
            state.confirm_remove = Some(state.active);
        }
        if tip(ui.button("Propose classes..."), "train.class.propose").clicked() {
            *action = Some(ClassifierAction::Propose);
        }
    });
    if let Some(i) = state.confirm_remove {
        match view.classes.get(i) {
            Some(c) => {
                let voxels = counted(c.voxels, "painted voxel", "painted voxels");
                ui.add(egui::Label::new(format!("Remove \"{}\" and erase its {voxels}?", c.name)).wrap());
                ui.horizontal(|ui| {
                    if tip(ui.button("Remove it"), "train.class.remove").clicked() {
                        *action = Some(ClassifierAction::RemoveClass(i));
                        state.confirm_remove = None;
                    }
                    if tip(ui.button("Keep it"), "train.class.remove").clicked() {
                        state.confirm_remove = None;
                    }
                });
            }
            None => state.confirm_remove = None,
        }
    }
}

/// The main controls: the classes, the brush, what the slice shows, undo. `paint`: the brush is on;
/// a click on a tool switches it on.
pub fn classifier_panel(ui: &mut Ui, view: &ClassifierView, state: &mut ClassifierState, paint: &mut bool) -> Option<ClassifierAction> {
    let mut action = None;
    // Repair the state: an index of a class that is gone, numbers out of range.
    state.active = state.active.min(view.classes.len().saturating_sub(1));
    state.brush_radius = (finite_or(f64::from(state.brush_radius), 5.0) as f32).clamp(BRUSH_RANGE.0, BRUSH_RANGE.1);
    state.opacity = (finite_or(f64::from(state.opacity), 0.5) as f32).clamp(0.0, 1.0);
    if state.rename.as_ref().is_some_and(|(i, _)| *i >= view.classes.len()) {
        state.rename = None;
    }
    if let Some(i) = number_key(ui, view.classes.len()) {
        state.active = i;
    }

    class_list(ui, view, state, &mut action);
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        write_control(ui, true, egui::Checkbox::new(paint, "Paint"), "train.paint");
        for (tool, name) in [(BrushTool::Brush, "Brush"), (BrushTool::Eraser, "Eraser")] {
            if tip(ui.selectable_label(state.tool == tool, name), "train.tool").clicked() {
                state.tool = tool;
                *paint = !read_only(ui.ctx());
            }
        }
        ui.add_space(8.0);
        if tip(ui.add_enabled(view.can_undo, egui::Button::new("Undo")), "train.undo").clicked() {
            action = Some(ClassifierAction::Undo);
        }
        if tip(ui.add_enabled(view.can_redo, egui::Button::new("Redo")), "train.redo").clicked() {
            action = Some(ClassifierAction::Redo);
        }
    });
    ui.spacing_mut().slider_width = (ui.available_width() - 190.0).clamp(60.0, 200.0);
    tip(
        ui.add(egui::Slider::new(&mut state.brush_radius, BRUSH_RANGE.0..=BRUSH_RANGE.1).logarithmic(true).max_decimals(1).text("brush radius, voxels")),
        "train.brush",
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("Show");
        tip(ui.toggle_value(&mut state.show_labels, "Labels"), "train.overlay.labels");
        tip(ui.toggle_value(&mut state.show_prediction, "Prediction"), "train.overlay.prediction");
    });
    action
}

/// The controls of the classifier that are needed less often: they are in the fold **Advanced**.
pub fn classifier_advanced(ui: &mut Ui, state: &mut ClassifierState) {
    ui.label("Name");
    tip(ui.add(egui::TextEdit::singleline(&mut state.name).hint_text("name of the classifier").desired_width(f32::INFINITY)), "train.name");
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label("Paint in");
        for (mode, name) in [(PaintIn::Slice, "This slice"), (PaintIn::Ball, "3-D ball")] {
            if tip(ui.selectable_label(state.paint_in == mode, name), "train.paint-in").clicked() {
                state.paint_in = mode;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Overlay");
        tip(ui.toggle_value(&mut state.show_uncertainty, "Uncertainty"), "train.overlay.uncertainty");
        if tip(ui.toggle_value(&mut state.wipe, "Wipe line"), "train.overlay.wipe").clicked()
            && state.wipe
            && !state.show_prediction
            && !state.show_uncertainty
        {
            // The line cuts the prediction: show it.
            state.show_prediction = true;
        }
    });
    ui.spacing_mut().slider_width = (ui.available_width() - 190.0).clamp(60.0, 200.0);
    tip(ui.add(egui::Slider::new(&mut state.opacity, 0.0..=1.0).max_decimals(2).text("overlay opacity")), "train.overlay.opacity");
}
