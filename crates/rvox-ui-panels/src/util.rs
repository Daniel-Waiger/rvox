//! Small pure helpers shared by the panels: range limits, formatting.

use egui::Ui;

/// Smallest allowed gap between the two ends of a range control (normalised units).
pub const MIN_GAP: f32 = 0.001;

/// New lower end: clamped to `[bound_min, hi - gap]`.
pub fn clamp_lo(new: f64, hi: f64, gap: f64, bound_min: f64) -> f64 {
    let v = if new.is_finite() { new } else { bound_min };
    v.min(hi - gap).max(bound_min)
}

/// New upper end: clamped to `[lo + gap, bound_max]`.
pub fn clamp_hi(new: f64, lo: f64, gap: f64, bound_max: f64) -> f64 {
    let v = if new.is_finite() { new } else { bound_max };
    v.max(lo + gap).min(bound_max)
}

/// Repair a range so that `bmin <= lo < hi <= bmax` (with `gap`), in place.
pub fn sanitize_range(lo: &mut f32, hi: &mut f32, bmin: f32, bmax: f32, gap: f32) {
    if !lo.is_finite() {
        *lo = bmin;
    }
    if !hi.is_finite() {
        *hi = bmax;
    }
    let (a, b) = if *lo <= *hi { (*lo, *hi) } else { (*hi, *lo) };
    let a = a.clamp(bmin, (bmax - gap).max(bmin));
    let b = b.clamp((a + gap).min(bmax), bmax);
    *lo = a;
    *hi = b;
}

/// Double-ended range control built from two sliders that cannot cross.
/// Returns true when either end changed.
pub fn range_sliders(ui: &mut Ui, label: &str, lo: &mut f32, hi: &mut f32, bmin: f32, bmax: f32, gap: f32) -> bool {
    range_sliders_with(ui, label, lo, hi, bmin, bmax, gap, "")
}

/// [`range_sliders`] with a help topic id (`""` for none): the label and both sliders get its tooltip.
#[allow(clippy::too_many_arguments)]
pub fn range_sliders_with(ui: &mut Ui, label: &str, lo: &mut f32, hi: &mut f32, bmin: f32, bmax: f32, gap: f32, topic: &str) -> bool {
    let (o_lo, o_hi) = (*lo, *hi);
    sanitize_range(lo, hi, bmin, bmax, gap);
    let mut changed = o_lo != *lo || o_hi != *hi;
    ui.horizontal(|ui| {
        rvox_ui_help::tip(ui.label(label), topic);
        let mut a = *lo;
        let hi_now = *hi;
        let max_a = (hi_now - gap).max(bmin);
        if rvox_ui_help::tip(ui.add(egui::Slider::new(&mut a, bmin..=max_a).fixed_decimals(3).text("min")), topic).changed() {
            *lo = clamp_lo(a as f64, hi_now as f64, gap as f64, bmin as f64) as f32;
            changed = true;
        }
        let mut b = *hi;
        let lo_now = *lo;
        let min_b = (lo_now + gap).min(bmax);
        if rvox_ui_help::tip(ui.add(egui::Slider::new(&mut b, min_b..=bmax).fixed_decimals(3).text("max")), topic).changed() {
            *hi = clamp_hi(b as f64, lo_now as f64, gap as f64, bmax as f64) as f32;
            changed = true;
        }
    });
    changed
}

/// Replace a non-finite value by `default`; returns true when repaired.
pub fn repair(v: &mut f32, default: f32) -> bool {
    if v.is_finite() {
        false
    } else {
        *v = default;
        true
    }
}

fn trim_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Length in micrometres formatted with an automatic unit: nm, µm or mm.
pub fn format_length_um(um: f64) -> String {
    if !um.is_finite() {
        return "?".to_string();
    }
    let a = um.abs();
    if a < 1.0 && a > 0.0 {
        format!("{} nm", trim_num(um * 1000.0, 1))
    } else if a < 1000.0 {
        format!("{} µm", trim_num(um, 2))
    } else {
        format!("{} mm", trim_num(um / 1000.0, 3))
    }
}

/// Byte count formatted as B / KB / MB / GB (binary multiples).
pub fn format_bytes(bytes: u64) -> String {
    const K: f64 = 1024.0;
    let b = bytes as f64;
    if b < K {
        format!("{bytes} B")
    } else if b < K * K {
        format!("{:.1} KB", b / K)
    } else if b < K * K * K {
        format!("{:.1} MB", b / (K * K))
    } else {
        format!("{:.2} GB", b / (K * K * K))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_ends_cannot_cross() {
        assert_eq!(clamp_lo(0.9, 0.5, 0.01, 0.0), 0.49);
        assert_eq!(clamp_lo(-1.0, 0.5, 0.01, 0.0), 0.0);
        assert_eq!(clamp_hi(0.1, 0.5, 0.01, 1.0), 0.51);
        assert_eq!(clamp_hi(7.0, 0.5, 0.01, 1.0), 1.0);
        assert_eq!(clamp_lo(f64::NAN, 0.5, 0.01, 0.0), 0.0);
    }

    #[test]
    fn sanitize_repairs() {
        let (mut a, mut b) = (0.8_f32, 0.2_f32);
        sanitize_range(&mut a, &mut b, 0.0, 1.0, 0.01);
        assert!(a < b && a >= 0.0 && b <= 1.0);
        let (mut a, mut b) = (f32::NAN, 5.0);
        sanitize_range(&mut a, &mut b, 0.0, 1.0, 0.01);
        assert_eq!((a, b), (0.0, 1.0));
        let (mut a, mut b) = (0.5, 0.5);
        sanitize_range(&mut a, &mut b, 0.0, 1.0, 0.01);
        assert!(b - a >= 0.0099);
    }

    #[test]
    fn formatting() {
        assert_eq!(format_length_um(0.5), "500 nm");
        assert_eq!(format_length_um(12.5), "12.5 µm");
        assert_eq!(format_length_um(2500.0), "2.5 mm");
        assert_eq!(format_length_um(1000.0), "1 mm");
        assert_eq!(format_bytes(1 << 30), "1.00 GB");
        assert_eq!(format_bytes(512), "512 B");
    }
}
