//! The comparison as text and the values as CSV.

use crate::hypothesis::TestResult;
use crate::summary::{Group, summarize};

/// `x` with `digits` significant digits and without trailing zeros. Very large and very
/// small numbers use a power of ten; NaN and infinity give "n/a".
pub(crate) fn number(x: f64, digits: i32) -> String {
    if !x.is_finite() {
        return "n/a".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if !(1e-6..1e12).contains(&x.abs()) {
        return format!("{x:.*e}", (digits - 1).max(0) as usize);
    }
    let magnitude = x.abs().log10().floor() as i32;
    let decimals = (digits - 1 - magnitude).clamp(0, 12) as usize;
    let s = format!("{x:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// A name on one line: line breaks and other control characters become spaces.
fn one_line(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// The comparison as text for the clipboard or a report: one line per group (n, median,
/// quartiles, range), then the test line and the notes. `value_label` says what the numbers
/// are, for example "Particles per specimen". Values that are not finite are left out and
/// counted in the group line.
pub fn report_text(groups: &[Group], test: &TestResult, value_label: &str) -> String {
    let mut out = format!("{}\nOne value per specimen.\n\n", one_line(value_label));
    for g in groups {
        let finite = Group { name: g.name.clone(), values: g.values.iter().copied().filter(|v| v.is_finite()).collect() };
        let left_out = g.values.len() - finite.values.len();
        // All values are finite here, so this cannot fail.
        for s in summarize(std::slice::from_ref(&finite)).unwrap_or_default() {
            out += &format!("{}: n = {}", one_line(&s.name), s.n);
            if s.n == 0 {
                out += ", no values";
            } else {
                out += &format!(
                    ", median {}, quartiles {} to {}, range {} to {}",
                    number(s.median, 6),
                    number(s.q1, 6),
                    number(s.q3, 6),
                    number(s.min, 6),
                    number(s.max, 6)
                );
            }
            if left_out > 0 {
                out += &format!(" ({left_out} value(s) that are not numbers left out)");
            }
            out.push('\n');
        }
    }

    let (statistic, effect) = if test.df.is_some() { ("H", "epsilon squared") } else { ("U", "rank-biserial correlation") };
    out += &format!("\n{}: {statistic} = {}", test.test, number(test.statistic, 4));
    if let Some(df) = test.df {
        out += &format!(", df = {df}");
    }
    // Four decimals for ordinary p-values; below 0.001 two significant digits, so that a
    // very small p does not print as 0.0002 or 0.0000.
    let p = if test.p < 0.001 { number(test.p, 2) } else { format!("{:.4}", test.p) };
    out += &format!(", p = {p} ({})", if test.exact { "exact" } else { "approximate" });
    if let Some(e) = test.effect {
        out += &format!(", {effect} = {}", number(e, 3));
    }
    out.push('\n');
    if !test.notes.is_empty() {
        out += "\nNotes:\n";
        for note in &test.notes {
            out += &format!("- {}\n", one_line(note));
        }
    }
    out
}

/// A CSV cell: quoted when it holds a comma, a quote or a line break (quotes doubled).
fn field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

/// Table as CSV with the columns group, specimen, value (the last one is headed by
/// `value_label`). `specimen` is the position of the value inside its group, counted from 1.
/// A value that is not finite gives an empty cell.
pub fn values_csv(groups: &[Group], value_label: &str) -> String {
    let label = if value_label.is_empty() { "value" } else { value_label };
    let mut out = format!("group,specimen,{}\n", field(label));
    for g in groups {
        let name = field(&g.name);
        for (i, v) in g.values.iter().enumerate() {
            let value = if v.is_finite() { v.to_string() } else { String::new() };
            out += &format!("{name},{},{value}\n", i + 1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hypothesis::compare;

    fn group(name: &str, values: &[f64]) -> Group {
        Group { name: name.into(), values: values.to_vec() }
    }

    #[test]
    fn number_format() {
        assert_eq!(number(9.846153846, 4), "9.846");
        assert_eq!(number(197.75, 6), "197.75");
        assert_eq!(number(250.0, 6), "250");
        assert_eq!(number(0.0, 3), "0");
        assert_eq!(number(-0.5, 3), "-0.5");
        assert_eq!(number(2.1e-9, 2), "2.1e-9");
        assert_eq!(number(f64::NAN, 3), "n/a");
    }

    #[test]
    fn report_of_three_groups() {
        let g = [
            group("A", &[214.0, 188.0, 243.0, 201.0]),
            group("B", &[96.0, 131.0, 88.0, 117.0]),
            group("C", &[12.0, 31.0, 8.0, 19.0]),
        ];
        let r = compare(&g).unwrap();
        let text = report_text(&g, &r, "Particles per specimen");
        assert!(text.starts_with("Particles per specimen\n"));
        assert!(text.contains("A: n = 4, median 207.5, quartiles 197.75 to 221.25, range 188 to 243\n"), "{text}");
        assert!(text.contains("Kruskal-Wallis: H = 9.846, df = 2, p = 0.00017 (exact), epsilon squared = 0.895\n"), "{text}");
        for note in &r.notes {
            assert!(text.contains(note.as_str()));
        }
    }

    #[test]
    fn report_of_two_groups_with_empty_and_bad_values() {
        let g = [group("A", &[1.0, 2.0, 3.0]), group("B", &[4.0, 5.0, 6.0])];
        let r = compare(&g).unwrap();
        let extra = [group("A", &[1.0, f64::NAN]), group("new\nline", &[])];
        let text = report_text(&extra, &r, "Count");
        assert!(text.contains("A: n = 1, median 1") && text.contains("1 value(s) that are not numbers left out"), "{text}");
        assert!(text.contains("new line: n = 0, no values"));
        assert!(text.contains("Mann-Whitney U: U = 0, p = 0.1000 (exact), rank-biserial correlation = 1\n"), "{text}");
        assert!(!report_text(&[], &r, "Count").is_empty());
    }

    #[test]
    fn csv_table() {
        let g = [group("A", &[1.5, 2.0]), group("B, \"x\"", &[f64::NAN]), group("empty", &[])];
        assert_eq!(values_csv(&g, "Count, per mm2"), "group,specimen,\"Count, per mm2\"\nA,1,1.5\nA,2,2\n\"B, \"\"x\"\"\",1,\n");
        assert_eq!(values_csv(&[], ""), "group,specimen,value\n");
    }
}
