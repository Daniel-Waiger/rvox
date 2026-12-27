//! The dialog that makes a new project: name, folder, scans, and the resolution calculator that
//! says whether the scans can show the objects the user wants to count.

use crate::common::{Icon, counted, finite_or, hint, icon, short, voxel_text, warning_box};
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use rvox_core::{ResolutionLevel, resolution_check};
use rvox_ui_help::tip;

/// One scan that was added to the new project.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NewScanView {
    pub name: String,
    /// Smallest voxel edge in micrometres; 0 = not known.
    pub voxel_um: f64,
    /// Full size in voxels.
    pub dims: [u32; 3],
    /// 1 for 8-bit data, 2 for 16-bit data.
    pub bytes_per_voxel: u8,
}

/// What the program knows while the dialog is open.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NewProjectView {
    pub scans: Vec<NewScanView>,
    /// A message from the program, for example "The folder is not empty".
    pub error: Option<String>,
}

/// What the user typed.
#[derive(Clone, Debug, PartialEq)]
pub struct NewProjectState {
    pub name: String,
    pub folder: String,
    /// Diameter of the smallest object to find, micrometres.
    pub diameter_um: f64,
    /// Planned specimens in each group, as typed: "4, 4, 4". Only for the warning about small
    /// groups; the project does not store it.
    pub planned: String,
}

impl Default for NewProjectState {
    fn default() -> Self {
        Self { name: String::new(), folder: String::new(), diameter_um: 25.0, planned: String::new() }
    }
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewProjectAction {
    /// The program opens the folder dialog and writes [`NewProjectState::folder`].
    BrowseFolder,
    AddScans,
    /// Make the project from the state.
    Create,
    Cancel,
}

/// One load step in the resolution calculator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolutionRow {
    /// The load step: 1 keeps every voxel, 2 every second one, 4 every fourth one.
    pub load: u32,
    /// Size of one stored voxel after the load step, micrometres.
    pub voxel_um: f64,
    pub voxels_across: f64,
    pub level: ResolutionLevel,
}

impl ResolutionRow {
    /// What works at this setting, in words.
    pub fn verdict(&self) -> &'static str {
        match self.level {
            ResolutionLevel::Good => "Good: count, split touching objects, measure sizes",
            ResolutionLevel::CountOnly => "Count only: touching objects and sizes are not reliable",
            ResolutionLevel::TooCoarse => "Too coarse: objects cannot be told from noise",
        }
    }
    fn icon(&self) -> Icon {
        match self.level {
            ResolutionLevel::Good => Icon::Check,
            ResolutionLevel::CountOnly => Icon::Warn,
            ResolutionLevel::TooCoarse => Icon::Cross,
        }
    }
}

/// The three rows of the calculator, for load steps 1, 2 and 4.
///
/// The formula is that of [`resolution_check`]: `voxels_across = diameter / (voxel * load)`,
/// the number of voxels that lie side by side across the object. Example: a 25 um object and
/// 2.5 um voxels give 10, 5 and 2.5 voxels across at load steps 1, 2 and 4.
pub fn resolution_rows(diameter_um: f64, voxel_um: f64) -> [ResolutionRow; 3] {
    [1, 2, 4].map(|load| {
        let c = resolution_check(diameter_um, voxel_um, load);
        ResolutionRow { load, voxel_um: c.effective_voxel_um, voxels_across: c.voxels_across, level: c.level }
    })
}

/// The picture of one round object sampled by voxels: a square of `cells` x `cells` voxels, of
/// which the middle `side` voxels are shown.
#[derive(Clone, Debug, PartialEq)]
pub struct DiscPicture {
    /// Voxels along one edge of the grid (the outer ones can be cut by the frame).
    pub cells: u32,
    /// Width of the picture in voxels.
    pub side: f64,
    /// For each voxel (row by row) the share of its area that the object covers, 0 to 1.
    pub coverage: Vec<f32>,
}

/// The picture is this many object diameters wide.
pub const PICTURE_DIAMETERS: f64 = 1.5;
/// Largest grid that is drawn. A finer setting looks smooth anyway.
pub const PICTURE_MAX_CELLS: u32 = 48;

/// How a round object of `across` voxels diameter looks on a voxel grid.
///
/// A CT voxel that the object fills only partly gets a grey value in between: the share of the
/// voxel that lies inside the object. That share is found here by looking at 8 x 8 points in
/// each voxel and counting the points inside the circle of radius `across / 2` around the middle
/// of the picture: `coverage = points inside / 64`. The picture is `1.5 * across` voxels wide,
/// so that the object takes the same place on screen at every setting. Example: 2 voxels across
/// gives a picture 3 voxels wide; its middle voxel is fully inside (1), a corner voxel almost not.
pub fn disc_picture(across: f64) -> DiscPicture {
    let across = if across.is_finite() && across > 0.0 { across } else { 0.0 };
    let max_side = PICTURE_MAX_CELLS as f64;
    let side = (across * PICTURE_DIAMETERS).clamp(1.0, max_side);
    // `across` is made smaller with the side when the grid is at its limit.
    let across = across.min(side / PICTURE_DIAMETERS);
    let cells = (side.ceil() as u32).clamp(1, PICTURE_MAX_CELLS);
    let centre = f64::from(cells) / 2.0;
    let radius2 = (across / 2.0) * (across / 2.0);
    const SUB: u32 = 8;
    let mut coverage = Vec::with_capacity((cells * cells) as usize);
    for y in 0..cells {
        for x in 0..cells {
            let mut inside = 0u32;
            for j in 0..SUB {
                for i in 0..SUB {
                    let px = f64::from(x) + (f64::from(i) + 0.5) / f64::from(SUB) - centre;
                    let py = f64::from(y) + (f64::from(j) + 0.5) / f64::from(SUB) - centre;
                    if px * px + py * py <= radius2 {
                        inside += 1;
                    }
                }
            }
            coverage.push(inside as f32 / (SUB * SUB) as f32);
        }
    }
    DiscPicture { cells, side, coverage }
}

fn draw_picture(ui: &mut Ui, picture: &DiscPicture, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 0.0, Color32::from_gray(14));
    let cell = size / picture.side as f32;
    let start = rect.center() - Vec2::splat(cell * picture.cells as f32 / 2.0);
    for y in 0..picture.cells {
        for x in 0..picture.cells {
            let c = picture.coverage.get((y * picture.cells + x) as usize).copied().unwrap_or(0.0);
            // Dark background 30, full object 215.
            let grey = (30.0 + 185.0 * c.clamp(0.0, 1.0)) as u8;
            let at = start + vec2(x as f32 * cell, y as f32 * cell);
            painter.rect_filled(Rect::from_min_size(at, Vec2::splat(cell - if cell >= 8.0 { 0.8 } else { 0.0 })), 0.0, Color32::from_gray(grey));
        }
    }
    ui.painter().rect(rect, 0.0, Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_gray(56)), StrokeKind::Outside);
    resp
}

/// Bytes of one scan: one value per voxel, `x * y * z * bytes`.
fn scan_bytes(s: &NewScanView) -> u64 {
    s.dims.iter().map(|&d| u64::from(d)).fold(u64::from(s.bytes_per_voxel), u64::saturating_mul)
}

/// The data to process: the mean size of one scan and the size of all scans, in bytes.
///
/// The formula: `bytes = x * y * z * bytes per voxel` for each scan, then the sum. Example:
/// 2016 x 2016 x 878 voxels of 1 byte are 3.57 GB.
pub fn data_bytes(scans: &[NewScanView]) -> (u64, u64) {
    let total = scans.iter().map(scan_bytes).fold(0u64, u64::saturating_add);
    (total.checked_div(scans.len() as u64).unwrap_or(0), total)
}

/// A size in MB, GB or TB (1 GB = 1000 MB, as file managers on some systems show it).
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e12 {
        format!("{:.1} TB", b / 1e12)
    } else if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else {
        format!("{:.1} MB", b / 1e6)
    }
}

/// The planned sizes typed as "4, 4, 4" (commas, semicolons or spaces between them). Zeros
/// and huge numbers are refused like words.
pub fn parse_sizes(text: &str) -> Option<Vec<usize>> {
    text.split([',', ';', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().ok().filter(|n| (1..=100_000).contains(n)))
        .collect()
}

/// The optional planned group sizes and what they allow.
fn planned_groups(ui: &mut Ui, state: &mut NewProjectState) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Planned specimens in each group");
        let field = egui::TextEdit::singleline(&mut state.planned).hint_text("for example 4, 4, 4").desired_width(150.0);
        tip(ui.add(field), "project.new.sizes");
    });
    match parse_sizes(&state.planned) {
        None => hint(ui, "Give one whole number for each group, with commas between them."),
        Some(sizes) if sizes.len() < 2 => {
            hint(ui, "Optional: give two groups or more, to see if their sizes allow p below 0.05.");
        }
        Some(sizes) => match rvox_stats::group_size_warning(&sizes) {
            Some(warning) => {
                tip(warning_box(ui, &warning), "project.groups.sizes");
            }
            None => hint(ui, "With these group sizes a test can give p below 0.05."),
        },
    }
}

/// The voxel size the calculator uses: the coarsest one of the scans, so that the verdict holds
/// for all of them. 0 when no scan has a known voxel size. The second value says whether the
/// scans differ.
pub fn coarsest_voxel_um(scans: &[NewScanView]) -> (f64, bool) {
    let known = scans.iter().map(|s| s.voxel_um).filter(|v| v.is_finite() && *v > 0.0);
    let max = known.clone().fold(0.0, f64::max);
    let differ = known.fold(max, f64::min) < max * (1.0 - 1e-6);
    (max, differ)
}

/// The formula line with the numbers put in, for load step 1.
fn formula_line(diameter: f64, row: &ResolutionRow) -> String {
    format!("{} ÷ ({} × {}) = {}", short(diameter, 2), voxel_text(row.voxel_um / f64::from(row.load)), row.load, short(row.voxels_across, 1))
}

fn calculator(ui: &mut Ui, state: &mut NewProjectState, view: &NewProjectView) {
    ui.add(egui::Label::new(egui::RichText::new("Can these scans show what you want to count?").strong()).wrap());
    ui.horizontal_wrapped(|ui| {
        ui.label("Smallest object to find, diameter");
        state.diameter_um = finite_or(state.diameter_um, 25.0).clamp(0.01, 1e7);
        tip(ui.add(egui::DragValue::new(&mut state.diameter_um).range(0.01..=1e7).speed(0.2).suffix(" µm")), "project.new.diameter");
    });
    let (voxel, differ) = coarsest_voxel_um(&view.scans);
    if voxel <= 0.0 {
        hint(ui, "Add scans first: the voxel size comes from them.");
        return;
    }
    if differ {
        hint(ui, "The voxel sizes differ. The table uses the coarsest one.");
    }
    let rows = resolution_rows(state.diameter_um, voxel);
    let table = ui
        .scope(|ui| {
            if ui.available_width() >= 520.0 {
                egui::Grid::new("rvox_resolution").striped(true).spacing(vec2(16.0, 6.0)).show(ui, |ui| {
                    for h in ["Load", "Voxel µm", "Voxels across", "What works"] {
                        ui.label(egui::RichText::new(h).small().strong());
                    }
                    ui.end_row();
                    for r in &rows {
                        ui.label(format!("×{}", r.load));
                        ui.label(voxel_text(r.voxel_um));
                        ui.label(short(r.voxels_across, 1));
                        ui.horizontal(|ui| {
                            icon(ui, r.icon());
                            ui.label(r.verdict());
                        });
                        ui.end_row();
                    }
                });
            } else {
                for r in &rows {
                    ui.label(format!("Load ×{}: {} µm voxels, {} across", r.load, voxel_text(r.voxel_um), short(r.voxels_across, 1)));
                    ui.horizontal_top(|ui| {
                        ui.add_space(8.0);
                        icon(ui, r.icon());
                        ui.add(egui::Label::new(r.verdict()).wrap());
                    });
                }
            }
        })
        .response;
    tip(table, "project.new.resolution");

    ui.add_space(4.0);
    let size = ((ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0).clamp(60.0, 120.0);
    ui.horizontal(|ui| {
        for r in &rows {
            ui.vertical(|ui| {
                ui.set_width(size);
                tip(draw_picture(ui, &disc_picture(r.voxels_across), size), "project.new.picture");
                ui.label(egui::RichText::new(format!("×{}: {} across", r.load, short(r.voxels_across, 1))).small());
            });
        }
    });
    hint(ui, "The pictures show one round object at each setting. Below 4 voxels across it is a few grey squares.");
    ui.add_space(4.0);
    let formula = ui
        .scope(|ui| {
            ui.add(egui::Label::new("Voxels across = diameter ÷ (voxel size × load step)").wrap());
            ui.label(egui::RichText::new(formula_line(state.diameter_um, &rows[0])).monospace());
        })
        .response;
    tip(formula, "project.new.formula");
}

fn scan_list(ui: &mut Ui, view: &NewProjectView, action: &mut Option<NewProjectAction>) {
    let n = view.scans.len();
    let (voxel, differ) = coarsest_voxel_um(&view.scans);
    let summary = match n {
        0 => "No scans yet. A project can start without scans.".to_string(),
        _ if voxel <= 0.0 => format!("{n} added. The voxel size is not known."),
        _ if differ => format!("{n} added. The voxel sizes differ."),
        1 => format!("1 added. Voxel size: {} µm.", voxel_text(voxel)),
        _ => format!("{n} added. Voxel size: {} µm in all {n}.", voxel_text(voxel)),
    };
    ui.horizontal_wrapped(|ui| {
        ui.strong("Scans");
        ui.label(summary);
    });
    if n > 0 {
        egui::ScrollArea::vertical().id_salt("rvox_new_scans").max_height(72.0).auto_shrink([false, true]).show(ui, |ui| {
            for s in &view.scans {
                let size = format!("{} × {} × {}", s.dims[0], s.dims[1], s.dims[2]);
                ui.horizontal_wrapped(|ui| {
                    ui.label(&s.name);
                    ui.label(egui::RichText::new(format!("{} µm, {size} voxels", voxel_text(s.voxel_um))).weak());
                });
            }
        });
    }
    if tip(ui.button("Add scans..."), "project.new.add-scans").clicked() {
        *action = Some(NewProjectAction::AddScans);
    }
}

/// The dialog "New analysis project". Call once per frame while it is open.
pub fn new_project_dialog(ctx: &egui::Context, state: &mut NewProjectState, view: &NewProjectView) -> Option<NewProjectAction> {
    let mut action = None;
    let screen = ctx.content_rect();
    let width = (screen.width() - 36.0).clamp(240.0, 640.0);
    let height = (screen.height() - 130.0).max(120.0);
    egui::Modal::new(egui::Id::unique("rvox_new_project")).show(ctx, |ui| {
        ui.set_width(width);
        ui.heading("New analysis project");
        ui.separator();
        egui::ScrollArea::vertical().id_salt("rvox_new_body").max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
            ui.label("Name");
            tip(ui.add(egui::TextEdit::singleline(&mut state.name).hint_text("name of the project").desired_width(f32::INFINITY)), "project.new.name");
            ui.label("Folder");
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 90.0).max(80.0);
                tip(ui.add(egui::TextEdit::singleline(&mut state.folder).hint_text("where the project is stored").desired_width(w)), "project.new.folder");
                if tip(ui.button("Browse..."), "project.new.browse").clicked() {
                    action = Some(NewProjectAction::BrowseFolder);
                }
            });
            ui.add_space(4.0);
            scan_list(ui, view, &mut action);
            ui.separator();
            planned_groups(ui, state);
            ui.separator();
            calculator(ui, state, view);
            if !view.scans.is_empty() {
                ui.separator();
                let (one, all) = data_bytes(&view.scans);
                ui.add(egui::Label::new("Training and counting use the volume that is loaded. For full resolution, set Decimation to 1 in Load options.").wrap());
                let scans = counted(view.scans.len() as u64, "scan", "scans");
                ui.add(egui::Label::new(format!("Data to process: {} per scan, {} for {scans}. Scans are not copied.", size_text(one), size_text(all))).wrap());
            }
        });
        ui.separator();
        if let Some(e) = &view.error {
            ui.horizontal_wrapped(|ui| {
                icon(ui, Icon::Cross);
                ui.label(e);
            });
        }
        let ready = !state.name.trim().is_empty() && !state.folder.trim().is_empty();
        if !ready {
            hint(ui, "Enter a name and a folder to create the project.");
        }
        ui.horizontal(|ui| {
            if tip(ui.button("Cancel"), "project.new.cancel").clicked() {
                action = Some(NewProjectAction::Cancel);
            }
            if tip(ui.add_enabled(ready, egui::Button::new("Create project")), "project.new.create").clicked() {
                action = Some(NewProjectAction::Create);
            }
        });
    });
    // Escape cancels. A click outside the dialog does not, so that typed text is not lost.
    if action.is_none() && ctx.memory(|m| m.focused().is_none()) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action = Some(NewProjectAction::Cancel);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_of_the_example() {
        let r = resolution_rows(25.0, 2.5);
        assert_eq!(r.map(|r| r.load), [1, 2, 4]);
        assert_eq!(r.map(|r| r.voxel_um), [2.5, 5.0, 10.0]);
        assert_eq!(r.map(|r| r.voxels_across), [10.0, 5.0, 2.5]);
        assert_eq!(r.map(|r| r.level), [ResolutionLevel::Good, ResolutionLevel::CountOnly, ResolutionLevel::TooCoarse]);
        assert_eq!(formula_line(25.0, &r[0]), "25 ÷ (2.50 × 1) = 10");
        for bad in [resolution_rows(f64::NAN, 2.5), resolution_rows(25.0, 0.0)] {
            assert!(bad.iter().all(|r| r.voxels_across == 0.0 && r.level == ResolutionLevel::TooCoarse));
        }
    }

    #[test]
    fn disc_coverage_values() {
        // 2 voxels across: a picture of 3 x 3 voxels with the object in the middle.
        let p = disc_picture(2.0);
        assert_eq!((p.cells, p.side), (3, 3.0));
        assert_eq!(p.coverage[4], 1.0, "the middle voxel is inside");
        // A corner voxel reaches to 0.71 from the middle, the radius is 1: a small part.
        assert!(p.coverage[0] > 0.0 && p.coverage[0] < 0.15, "{}", p.coverage[0]);
        // An edge voxel reaches from 0.5 to 1.5 from the middle: about half is inside.
        assert!((p.coverage[1] - 0.45).abs() < 0.1, "{}", p.coverage[1]);
        // The covered area is that of the circle, pi * radius^2.
        for across in [2.0, 2.5, 5.0, 10.0] {
            let area: f32 = disc_picture(across).coverage.iter().sum();
            let circle = std::f64::consts::PI * across * across / 4.0;
            assert!((f64::from(area) - circle).abs() < circle * 0.04, "{across}: {area} {circle}");
        }
        // Same picture left / right and top / bottom.
        let p = disc_picture(5.0);
        let n = p.cells as usize;
        for y in 0..n {
            for x in 0..n {
                assert_eq!(p.coverage[y * n + x], p.coverage[y * n + (n - 1 - x)]);
                assert_eq!(p.coverage[y * n + x], p.coverage[x * n + y]);
            }
        }
        // Nothing to show and very fine settings stay small.
        assert!(disc_picture(f64::NAN).coverage.iter().all(|&c| c == 0.0));
        let fine = disc_picture(1e9);
        assert_eq!(fine.cells, PICTURE_MAX_CELLS);
        assert_eq!(fine.coverage.len(), 48 * 48);
    }

    #[test]
    fn planned_sizes() {
        assert_eq!(parse_sizes(""), Some(vec![]));
        assert_eq!(parse_sizes(" 3, 4;5 6 "), Some(vec![3, 4, 5, 6]));
        for bad in ["a", "3, x", "0, 3", "-1", "2.5", "1000000"] {
            assert_eq!(parse_sizes(bad), None, "{bad}");
        }
    }

    #[test]
    fn data_size_and_voxel() {
        let s = |v: f64, b: u8| NewScanView { name: "a".into(), voxel_um: v, dims: [2016, 2016, 878], bytes_per_voxel: b };
        assert_eq!(data_bytes(&[]), (0, 0));
        let (one, all) = data_bytes(&[s(2.5, 1), s(2.5, 1)]);
        assert_eq!((size_text(one).as_str(), all), ("3.6 GB", 2 * one));
        assert_eq!(data_bytes(&[NewScanView { dims: [u32::MAX; 3], bytes_per_voxel: 2, ..Default::default() }]).1, u64::MAX);
        assert_eq!(coarsest_voxel_um(&[]), (0.0, false));
        assert_eq!(coarsest_voxel_um(&[s(2.5, 1), s(2.5, 1)]), (2.5, false));
        assert_eq!(coarsest_voxel_um(&[s(2.5, 1), s(5.0, 1), s(f64::NAN, 1)]), (5.0, true));
    }
}
