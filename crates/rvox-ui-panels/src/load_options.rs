//! Load options panel: decimation with the needs of each step, quality, memory budget, ROI and
//! toggles, inside the limits of the computer (`rvox_system::limits`).

use crate::util::{clamp_hi, clamp_lo};
use egui::Ui;
use rvox_core::{Decimation, Dims, LoadOptions, LoadQuality, Roi, VoxelType};
use rvox_system::limits::{Limits, Scan, Zone};
use rvox_ui_help::tip;

const GIB: f64 = (1u64 << 30) as f64;
/// Fixed decimation steps offered in the UI.
pub const FIXED_STEPS: [u32; 6] = [1, 2, 3, 4, 6, 8];
/// Upper bound for ROI coordinates when no stack is known.
const UNKNOWN_LIMIT: u32 = 1 << 20;

/// What a load with the current options would produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadOutcome {
    /// Source region (ROI or full stack).
    pub source: Dims,
    /// Resolved decimation step (`LoadOptions::resolve_step`).
    pub step: u32,
    /// Resulting dimensions (`Dims::decimated`).
    pub dims: Dims,
    /// Resulting memory in bytes.
    pub bytes: u64,
    /// The longest result edge exceeds `max_dim`.
    pub exceeds_max_dim: bool,
    /// The result is larger than the memory budget.
    pub exceeds_budget: bool,
}

/// Compute the outcome for a stack of `full` dims and `bytes_per_voxel`.
pub fn load_outcome(opts: &LoadOptions, full: Dims, bytes_per_voxel: usize) -> LoadOutcome {
    let source = match opts.roi.and_then(|r| r.clamped(full)) {
        Some(r) => r.dims(),
        None => full,
    };
    let step = opts.resolve_step(source, bytes_per_voxel);
    let dims = source.decimated(step);
    let bytes = dims.voxels() as u64 * bytes_per_voxel as u64;
    LoadOutcome {
        source,
        step,
        dims,
        bytes,
        exceeds_max_dim: dims.max_dim() > opts.max_dim,
        exceeds_budget: bytes > opts.max_bytes,
    }
}

/// Clamp a ROI to `dims` so that it is non-empty and inside (>= 1 voxel per axis).
pub fn clamp_roi(roi: Roi, dims: Dims) -> Roi {
    fn axis(a: u32, b: u32, n: u32) -> (u32, u32) {
        let n = n.max(1);
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let a = a.min(n - 1);
        let b = b.clamp(a + 1, n);
        (a, b)
    }
    let (x0, x1) = axis(roi.x0, roi.x1, dims.x);
    let (y0, y1) = axis(roi.y0, roi.y1, dims.y);
    let (z0, z1) = axis(roi.z0, roi.z1, dims.z);
    Roi { x0, y0, z0, x1, y1, z1 }
}

fn int_range(ui: &mut Ui, label: &str, lo: &mut u32, hi: &mut u32, limit: u32, topic: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        tip(ui.label(label), topic);
        let mut a = *lo;
        let hi_now = *hi;
        let max_a = hi_now.saturating_sub(1);
        if tip(ui.add(egui::DragValue::new(&mut a).range(0..=max_a).speed(1.0)), topic).changed() {
            *lo = clamp_lo(a as f64, hi_now as f64, 1.0, 0.0) as u32;
            changed = true;
        }
        ui.label("to");
        let mut b = *hi;
        let lo_now = *lo;
        if tip(ui.add(egui::DragValue::new(&mut b).range((lo_now + 1)..=limit).speed(1.0)), topic).changed() {
            *hi = clamp_hi(b as f64, lo_now as f64, 1.0, limit as f64) as u32;
            changed = true;
        }
        ui.label("vox");
    });
    changed
}

/// The scan in front of the user, before a region of interest is taken out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadScan {
    pub full: Dims,
    pub voxel: VoxelType,
    /// One file that holds the whole volume, not a folder of slices.
    pub one_file: bool,
}

impl LoadScan {
    /// The part that the options load.
    fn part(&self, opts: &LoadOptions) -> Scan {
        let dims = opts.roi.and_then(|r| r.clamped(self.full)).map_or(self.full, |r| r.dims());
        Scan { dims, voxel: self.voxel, one_file: self.one_file }
    }
}

/// The line of a zone: the warning colour with its sign, or nothing.
fn zone_line(ui: &mut Ui, zone: &Zone) {
    if *zone != Zone::Fine {
        rvox_ui_help::warn_line(ui, zone.text());
    }
}

fn step_name(step: u32) -> String {
    if step == 1 { "1 (full)".to_string() } else { format!("1/{step}") }
}

/// Load options editor. A number stops at its hard limit; above the recommended range, and when
/// the control stands at its hard limit, a line says why. When `scan` is given, a table shows what
/// each decimation step needs. Values that were saved on another computer stay until the user
/// changes them. Returns true when any option changed.
pub fn load_options_panel(ui: &mut Ui, opts: &mut LoadOptions, scan: Option<LoadScan>, limits: &Limits) -> bool {
    let mut changed = false;
    // Existing values above a limit are shown as they are (`clamp_existing_to_range`), with a line.
    // A typed number counts when it is complete: else the limit would change it digit by digit.
    let number = |ui: &mut Ui, drag: egui::DragValue, topic: &str| tip(ui.add(drag.clamp_existing_to_range(false).update_while_editing(false)), topic).changed();

    let rows = scan.map(|s| (s, FIXED_STEPS.map(|n| limits.step(&s.part(opts), n, opts))));
    ui.horizontal(|ui| {
        tip(ui.label("Decimation"), "load.decimation");
        let text = match opts.decimation {
            Decimation::Auto => "Auto".to_string(),
            Decimation::Fixed(s) => step_name(s),
        };
        let combo = egui::ComboBox::from_id_salt("rvox_decimation").selected_text(text).show_ui(ui, |ui| {
            if tip(ui.selectable_label(opts.decimation == Decimation::Auto, "Auto"), "load.decimation.auto").clicked() {
                opts.decimation = Decimation::Auto;
                changed = true;
            }
            for (i, s) in FIXED_STEPS.into_iter().enumerate() {
                let zone = rows.as_ref().map_or(&Zone::Fine, |(_, r)| &r[i].zone);
                let entry = egui::Button::selectable(opts.decimation == Decimation::Fixed(s), step_name(s));
                let resp = ui.add_enabled(!zone.is_hard(), entry);
                if zone.is_hard() {
                    resp.on_disabled_hover_text(zone.text());
                } else if resp.clicked() {
                    opts.decimation = Decimation::Fixed(s);
                    changed = true;
                }
            }
        });
        tip(combo.response, "load.decimation");
        tip(ui.label("Quality"), "load.quality");
        changed |= tip(ui.selectable_value(&mut opts.quality, LoadQuality::Fast, "Fast"), "load.quality").changed();
        changed |= tip(ui.selectable_value(&mut opts.quality, LoadQuality::Best, "Best"), "load.quality").changed();
    });

    if let Some((scan, _)) = &rows {
        changed |= step_table(ui, opts, &scan.part(opts), limits);
    }

    ui.separator();
    ui.horizontal(|ui| {
        tip(ui.label("Memory budget"), "load.memory");
        let (most, _) = limits.budget_most();
        let mut gb = opts.max_bytes as f64 / GIB;
        // Down to a tenth, so that the control never shows more than there is.
        let top = ((most as f64 / GIB * 10.0).floor() / 10.0).max(0.05);
        if number(ui, egui::DragValue::new(&mut gb).range(0.05..=top).speed(0.05).suffix(" GB").max_decimals(2), "load.memory") {
            opts.max_bytes = ((gb.clamp(0.05, top)) * GIB) as u64;
            changed = true;
        }
        ui.weak(format!("recommended {}, at most {top:.1} GB", rvox_system::gb(limits.recommended.max_bytes)));
    });
    let (most, why) = limits.budget_most();
    // One byte less: the control rounds down.
    if opts.max_bytes as f64 + 1.0 >= (most as f64 / GIB * 10.0).floor() / 10.0 * GIB {
        zone_line(ui, &Zone::Hard(why));
    } else {
        zone_line(ui, &limits.budget(opts.max_bytes));
    }

    ui.horizontal(|ui| {
        tip(ui.label("Max dimension"), "load.max-dim");
        changed |= number(ui, egui::DragValue::new(&mut opts.max_dim).range(64..=limits.side).speed(4.0).suffix(" vox"), "load.max-dim");
        ui.weak(format!("at most {}: the card holds no longer side", limits.side));
    });
    zone_line(ui, &limits.max_dim(opts.max_dim));

    ui.horizontal(|ui| {
        tip(ui.label("Threads"), "load.threads");
        let drag = egui::DragValue::new(&mut opts.threads).range(0..=limits.threads_most()).speed(0.1);
        changed |= number(ui, drag.custom_formatter(|v, _| if v == 0.0 { "auto".to_string() } else { format!("{v}") }), "load.threads");
        ui.weak(format!("the processor has {}", limits.threads));
    });
    zone_line(ui, &limits.threads(opts.threads));

    ui.horizontal(|ui| {
        changed |= tip(ui.checkbox(&mut opts.use_cache, "Cache"), "load.cache").changed();
        changed |= tip(ui.checkbox(&mut opts.preview, "Preview"), "load.preview").changed();
        if opts.preview {
            tip(ui.label("Preview size"), "load.preview-size");
            changed |= number(ui, egui::DragValue::new(&mut opts.preview_max_dim).range(32..=limits.preview_most()).suffix(" vox"), "load.preview-size");
        }
    });
    if opts.preview {
        zone_line(ui, &limits.preview(opts.preview_max_dim));
    }
    let wanted = LoadOptions { roi: opts.roi, ..limits.recommended.clone() };
    if tip(ui.add_enabled(*opts != wanted, egui::Button::new("Use the recommended values")), "load.recommended").clicked() {
        *opts = wanted;
        changed = true;
    }

    // Region of interest.
    ui.separator();
    let bounds = scan.map_or(Dims::new(UNKNOWN_LIMIT, UNKNOWN_LIMIT, UNKNOWN_LIMIT), |s| s.full);
    let mut enabled = opts.roi.is_some();
    if tip(ui.checkbox(&mut enabled, "Region of interest"), "load.roi").changed() {
        opts.roi = if enabled { Some(Roi::full(bounds)) } else { None };
        changed = true;
    }
    if let Some(roi) = opts.roi.as_mut() {
        let fixed = clamp_roi(*roi, bounds);
        if fixed != *roi {
            *roi = fixed;
            changed = true;
        }
        changed |= int_range(ui, "Z (slices)", &mut roi.z0, &mut roi.z1, bounds.z, "load.roi.z");
        changed |= int_range(ui, "X (columns)", &mut roi.x0, &mut roi.x1, bounds.x, "load.roi.x");
        changed |= int_range(ui, "Y (rows)", &mut roi.y0, &mut roi.y1, bounds.y, "load.roi.y");
        if tip(ui.small_button("Reset ROI"), "load.roi.reset").clicked() {
            *roi = Roi::full(bounds);
            changed = true;
        }
    }
    changed
}

/// What each step makes of the scan: size, memory, and whether it fits. A click on a row that fits
/// chooses its step. Then the step that Auto takes, and why.
fn step_table(ui: &mut Ui, opts: &mut LoadOptions, scan: &Scan, limits: &Limits) -> bool {
    let mut changed = false;
    let (auto, reason) = limits.auto_reason(scan, opts);
    let used = if let Decimation::Fixed(s) = opts.decimation { s.max(1) } else { auto };
    let mut lines = limits.table(scan, opts);
    if !lines.iter().any(|r| r.step == used) {
        lines.push(limits.step(scan, used, opts));
    }
    let mut note = Zone::Fine;
    ui.add_space(2.0);
    let grid = egui::Grid::new("rvox_load_steps").num_columns(5).spacing([12.0, 3.0]).striped(true).show(ui, |ui| {
        for head in ["Step", "Voxels", "Memory", "Card", ""] {
            ui.weak(head);
        }
        ui.end_row();
        for r in &lines {
            let here = r.step == used;
            let text = |t: String| if here { egui::RichText::new(t).strong() } else { egui::RichText::new(t) };
            let button = egui::Button::selectable(here, text(step_name(r.step)));
            if ui.add_enabled(!r.zone.is_hard(), button).clicked() {
                opts.decimation = Decimation::Fixed(r.step);
                changed = true;
            }
            ui.label(text(format!("{} x {} x {}", r.dims.x, r.dims.y, r.dims.z)));
            ui.label(text(rvox_system::gb(r.need.memory)));
            ui.label(text(rvox_system::gb(r.need.card)));
            ui.horizontal(|ui| {
                match &r.zone {
                    Zone::Fine => {
                        ui.weak("fits");
                    }
                    z => {
                        rvox_ui_help::warn_sign(ui, 12.0).on_hover_text(z.text());
                        ui.label(if z.is_hard() { "does not fit" } else { "tight" }).on_hover_text(z.text());
                    }
                }
                if r.step == auto {
                    ui.weak("(Auto)");
                }
            });
            ui.end_row();
            if here {
                note = r.zone.clone();
            }
        }
    });
    tip(grid.response, "load.outcome");
    ui.label(reason);
    // The step in use, and the first finer one that does not go: the usual question.
    if note != Zone::Fine {
        rvox_ui_help::warn_line(ui, &format!("Step {}: {}", step_name(used), note.text()));
    }
    if let Some(r) = lines.iter().rev().find(|r| r.zone.is_hard() && r.step != used) {
        rvox_ui_help::warn_line(ui, &format!("Step {}: {}", step_name(r.step), r.zone.text()));
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roi_clamping() {
        let d = Dims::new(100, 50, 20);
        let r = clamp_roi(Roi { x0: 90, y0: 0, z0: 5, x1: 10, y1: 999, z1: 5 }, d);
        assert_eq!((r.x0, r.x1), (10, 90));
        assert_eq!((r.y0, r.y1), (0, 50));
        assert_eq!((r.z0, r.z1), (5, 6));
        let r = clamp_roi(Roi { x0: 500, y0: 500, z0: 500, x1: 600, y1: 600, z1: 600 }, d);
        assert_eq!((r.x0, r.x1, r.y0, r.y1, r.z0, r.z1), (99, 100, 49, 50, 19, 20));
        let r = clamp_roi(Roi::full(d), Dims::new(0, 0, 0));
        assert_eq!((r.x0, r.x1), (0, 1));
    }

    #[test]
    fn outcome_matches_core_rules() {
        let o = LoadOptions { max_bytes: 1 << 30, max_dim: 2048, ..Default::default() };
        let r = load_outcome(&o, Dims::new(4000, 4000, 2000), 1);
        assert_eq!(r.step, 4);
        assert_eq!(r.dims, Dims::new(1000, 1000, 500));
        assert_eq!(r.bytes, 500_000_000);
        assert!(!r.exceeds_max_dim && !r.exceeds_budget);
        let f = LoadOptions { decimation: Decimation::Fixed(1), ..o.clone() };
        let r = load_outcome(&f, Dims::new(4000, 4000, 2000), 1);
        assert!(r.exceeds_max_dim && r.exceeds_budget);
    }

    #[test]
    fn outcome_uses_roi() {
        let o = LoadOptions { roi: Some(Roi { x0: 0, y0: 0, z0: 0, x1: 100, y1: 100, z1: 10 }), ..Default::default() };
        let r = load_outcome(&o, Dims::new(4000, 4000, 2000), 2);
        assert_eq!(r.source, Dims::new(100, 100, 10));
        assert_eq!(r.bytes, 200_000);
    }
}
