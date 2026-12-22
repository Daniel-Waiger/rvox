//! Load options panel: decimation, quality, memory budget, ROI, toggles, live outcome.

use crate::util::{clamp_hi, clamp_lo, format_bytes};
use egui::Ui;
use rvox_core::{Decimation, Dims, LoadOptions, LoadQuality, Roi, SliceStack};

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

fn int_range(ui: &mut Ui, label: &str, lo: &mut u32, hi: &mut u32, limit: u32, tip: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(tip);
        let mut a = *lo;
        let hi_now = *hi;
        let max_a = hi_now.saturating_sub(1);
        if ui.add(egui::DragValue::new(&mut a).range(0..=max_a).speed(1.0)).on_hover_text("first voxel (inclusive)").changed() {
            *lo = clamp_lo(a as f64, hi_now as f64, 1.0, 0.0) as u32;
            changed = true;
        }
        ui.label("to");
        let mut b = *hi;
        let lo_now = *lo;
        if ui.add(egui::DragValue::new(&mut b).range((lo_now + 1)..=limit).speed(1.0)).on_hover_text("end voxel (exclusive)").changed() {
            *hi = clamp_hi(b as f64, lo_now as f64, 1.0, limit as f64) as u32;
            changed = true;
        }
        ui.label("vox");
    });
    changed
}

/// Load options editor. When `stack` is given, shows the live outcome.
/// Returns true when any option changed.
pub fn load_options_panel(ui: &mut Ui, opts: &mut LoadOptions, stack: Option<&SliceStack>) -> bool {
    let mut changed = false;
    let full = stack.map(|s| s.dims());

    egui::Grid::new("rvox_load_opts").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label("Decimation").on_hover_text("Shrink factor applied on every axis while loading.");
        let text = match opts.decimation {
            Decimation::Auto => "Auto".to_string(),
            Decimation::Fixed(s) => format!("1/{s}"),
        };
        egui::ComboBox::from_id_salt("rvox_decimation").selected_text(text).show_ui(ui, |ui| {
            if ui.selectable_label(opts.decimation == Decimation::Auto, "Auto").on_hover_text("Smallest step that fits the memory budget and texture limit").clicked() {
                opts.decimation = Decimation::Auto;
                changed = true;
            }
            for s in FIXED_STEPS {
                let sel = opts.decimation == Decimation::Fixed(s);
                if ui.selectable_label(sel, if s == 1 { "1 (full)".to_string() } else { format!("1/{s}") }).clicked() {
                    opts.decimation = Decimation::Fixed(s);
                    changed = true;
                }
            }
        });
        ui.end_row();

        ui.label("Quality").on_hover_text("Fast reads only every step-th slice file; Best averages all slices.");
        ui.horizontal(|ui| {
            changed |= ui.selectable_value(&mut opts.quality, LoadQuality::Fast, "Fast").changed();
            changed |= ui.selectable_value(&mut opts.quality, LoadQuality::Best, "Best").changed();
        });
        ui.end_row();

        ui.label("Memory budget").on_hover_text("Largest loaded volume (used by Auto decimation).");
        let mut gb = opts.max_bytes as f64 / GIB;
        if ui.add(egui::DragValue::new(&mut gb).range(0.05..=1024.0).speed(0.05).suffix(" GB").max_decimals(2)).changed() {
            opts.max_bytes = ((gb.clamp(0.05, 1024.0)) * GIB) as u64;
            changed = true;
        }
        ui.end_row();

        ui.label("Max dimension").on_hover_text("Largest edge in voxels (GPU 3-D texture limit).");
        changed |= ui.add(egui::DragValue::new(&mut opts.max_dim).range(64..=16384).suffix(" vox")).changed();
        ui.end_row();

        ui.label("Threads").on_hover_text("Worker threads for reading and decoding. 0 = automatic.");
        changed |= ui.add(egui::DragValue::new(&mut opts.threads).range(0..=256).custom_formatter(|v, _| {
            if v == 0.0 { "auto".to_string() } else { format!("{v}") }
        })).changed();
        ui.end_row();
    });

    ui.separator();
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut opts.preview, "Preview").on_hover_text("Show a coarse volume first, then replace it with the full load.").changed();
        changed |= ui.checkbox(&mut opts.use_cache, "Cache").on_hover_text("Read from / write to the on-disk volume cache.").changed();
    });
    if opts.preview {
        ui.horizontal(|ui| {
            ui.label("Preview size");
            changed |= ui.add(egui::DragValue::new(&mut opts.preview_max_dim).range(32..=1024).suffix(" vox")).on_hover_text("Longest edge of the preview volume.").changed();
        });
    }

    // Region of interest.
    ui.separator();
    let limits = full.unwrap_or(Dims::new(UNKNOWN_LIMIT, UNKNOWN_LIMIT, UNKNOWN_LIMIT));
    let mut enabled = opts.roi.is_some();
    if ui.checkbox(&mut enabled, "Region of interest").on_hover_text("Load only a sub-box of the source stack (source voxel coordinates).").changed() {
        opts.roi = if enabled { Some(Roi::full(limits)) } else { None };
        changed = true;
    }
    if let Some(roi) = opts.roi.as_mut() {
        let fixed = clamp_roi(*roi, limits);
        if fixed != *roi {
            *roi = fixed;
            changed = true;
        }
        changed |= int_range(ui, "Z (slices)", &mut roi.z0, &mut roi.z1, limits.z, "Slice range");
        changed |= int_range(ui, "X (columns)", &mut roi.x0, &mut roi.x1, limits.x, "Column range");
        changed |= int_range(ui, "Y (rows)", &mut roi.y0, &mut roi.y1, limits.y, "Row range");
        if ui.small_button("Reset ROI").clicked() {
            *roi = Roi::full(limits);
            changed = true;
        }
    }

    if let (Some(stack), Some(full)) = (stack, full) {
        ui.separator();
        let bpv = stack.info.voxel.bytes();
        let o = load_outcome(opts, full, bpv);
        egui::Grid::new("rvox_load_outcome").num_columns(2).show(ui, |ui| {
            ui.label("Source");
            ui.label(format!("{} x {} x {}", o.source.x, o.source.y, o.source.z));
            ui.end_row();
            ui.label("Step");
            ui.label(format!("{}", o.step));
            ui.end_row();
            ui.label("Result");
            ui.label(format!("{} x {} x {}", o.dims.x, o.dims.y, o.dims.z));
            ui.end_row();
            ui.label("Memory");
            ui.label(format!("{:.2} GB ({})", o.bytes as f64 / GIB, format_bytes(o.bytes)));
            ui.end_row();
        });
        if o.exceeds_max_dim {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Warning: longest edge {} exceeds the {} voxel limit.", o.dims.max_dim(), opts.max_dim));
        }
        if o.exceeds_budget {
            ui.colored_label(ui.visuals().warn_fg_color, "Warning: result exceeds the memory budget.");
        }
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
