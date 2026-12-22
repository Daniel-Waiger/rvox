//! Small number formatters (no egui types). The maths crate may offer richer ones later.

/// `v` with about `n` significant digits, trailing zeros trimmed ("-" for NaN / infinity).
pub fn sig_digits(v: f64, n: u32) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let mag = v.abs().log10().floor() as i32;
    let decimals = (n as i32 - 1 - mag).clamp(0, 9) as usize;
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Length in micrometres as text with an automatic unit: nm below 1 um, mm from 1000 um.
pub fn format_length_um(um: f64) -> String {
    if !um.is_finite() {
        return "-".into();
    }
    let a = um.abs();
    if a == 0.0 {
        "0 \u{b5}m".into()
    } else if a < 1.0 {
        format!("{} nm", sig_digits(um * 1000.0, 4))
    } else if a >= 1000.0 {
        format!("{} mm", sig_digits(um / 1000.0, 4))
    } else {
        format!("{} \u{b5}m", sig_digits(um, 4))
    }
}

/// Area in square micrometres: um^2 below 1 mm^2, mm^2 from there.
pub fn format_area_um2(um2: f64) -> String {
    if !um2.is_finite() {
        return "-".into();
    }
    if um2.abs() >= 1.0e6 {
        format!("{} mm\u{b2}", sig_digits(um2 / 1.0e6, 4))
    } else {
        format!("{} \u{b5}m\u{b2}", sig_digits(um2, 4))
    }
}

/// Optional value helper: "-" when `None`.
pub fn or_dash(s: Option<String>) -> String {
    s.unwrap_or_else(|| "-".into())
}

/// Plane name for a slice axis ("XY" for a slice along Z, ...).
pub fn plane_name(axis: rvox_proc::Axis) -> &'static str {
    match axis {
        rvox_proc::Axis::Z => "XY",
        rvox_proc::Axis::Y => "XZ",
        rvox_proc::Axis::X => "YZ",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn significant_digits() {
        assert_eq!(sig_digits(123.456, 4), "123.5");
        assert_eq!(sig_digits(0.012345, 4), "0.01235");
        assert_eq!(sig_digits(12345.0, 4), "12345");
        assert_eq!(sig_digits(1.5, 4), "1.5");
        assert_eq!(sig_digits(100.0, 4), "100");
        assert_eq!(sig_digits(0.0, 4), "0");
        assert_eq!(sig_digits(f64::NAN, 4), "-");
        assert_eq!(sig_digits(-2.5, 3), "-2.5");
    }

    #[test]
    fn lengths_pick_units() {
        assert_eq!(format_length_um(0.25), "250 nm");
        assert_eq!(format_length_um(12.3456), "12.35 \u{b5}m");
        assert_eq!(format_length_um(2500.0), "2.5 mm");
        assert_eq!(format_length_um(0.0), "0 \u{b5}m");
        assert_eq!(format_length_um(f64::INFINITY), "-");
    }

    #[test]
    fn areas_pick_units() {
        assert_eq!(format_area_um2(500.0), "500 \u{b5}m\u{b2}");
        assert_eq!(format_area_um2(2.5e6), "2.5 mm\u{b2}");
    }
}
