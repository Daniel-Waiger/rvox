//! The comparison of the groups of one factor: one number per scan.
//!
//! A count that the user picked by hand and a count of a classifier are two different
//! measurements. [`CountSource`] says which of them take part, and every value says how it
//! was made, so that the two are never mixed unseen.

use crate::Workspace;
use crate::rows::StatusCache;
use rvox_core::{ResultRef, ResultSummary, ReviewStatus};
use rvox_project::{MASK_NAME, PICKS_NAME, ResultStatus, StaleReason};
use rvox_stats::{Axis, Dot, Group, GroupSummary, PairResult, TestResult};
use std::fmt::Write as _;

/// About this many steps between the ticks of the value axis.
const AXIS_STEPS: usize = 5;
/// Dots of one group that are closer than this share of the axis are placed side by side.
/// Example: axis 0 to 250: values less than 5 apart.
const DOT_GAP: f64 = 0.02;

/// What is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Count,
    CountPerMm2,
    MeanDiameterUm,
    ClumpShare,
    SurfaceMm2,
}

impl Metric {
    pub const ALL: [Metric; 5] =
        [Metric::Count, Metric::CountPerMm2, Metric::MeanDiameterUm, Metric::ClumpShare, Metric::SurfaceMm2];

    /// The name of the measure, for the axis of the plot and the menu.
    pub fn label(self) -> &'static str {
        match self {
            Metric::Count => "Particles per specimen",
            Metric::CountPerMm2 => "Particles per mm\u{b2} of surface",
            Metric::MeanDiameterUm => "Mean particle diameter (\u{b5}m)",
            Metric::ClumpShare => "Share of particles in clumps",
            Metric::SurfaceMm2 => "Surface area (mm\u{b2})",
        }
    }

    /// The value of one result, or None when the result does not have it.
    pub fn value(self, s: &ResultSummary) -> Option<f64> {
        let surface = s.surface_mm2.filter(|a| a.is_finite() && *a >= 0.0);
        let value = match self {
            Metric::Count => Some(f64::from(s.total)),
            // particles per mm2 = count / surface area. A large specimen has more room for
            // particles; this makes specimens of different size comparable.
            // Example: 120 particles on 40 mm2 = 3 per mm2.
            Metric::CountPerMm2 => surface.and_then(|a| rvox_stats::per_area(f64::from(s.total), a)),
            Metric::MeanDiameterUm => s.mean_diameter_um,
            // share in clumps = particles that sit in clumps / all particles, 0 to 1.
            // Example: 30 of 120 particles in clumps = 0.25.
            Metric::ClumpShare => (s.total > 0).then(|| f64::from(s.in_clumps) / f64::from(s.total)),
            Metric::SurfaceMm2 => surface,
        };
        value.filter(|v| v.is_finite())
    }

    /// True when the value depends on the voxel size.
    fn needs_voxel_size(self) -> bool {
        matches!(self, Metric::CountPerMm2 | Metric::MeanDiameterUm | Metric::SurfaceMm2)
    }

    /// Why [`value`](Self::value) gave None.
    fn why_none(self) -> &'static str {
        match self {
            Metric::Count => "the result has no count",
            Metric::CountPerMm2 => "the result has no surface area of the specimen",
            Metric::MeanDiameterUm => "the result has no single particle to measure",
            Metric::ClumpShare => "the count is 0",
            Metric::SurfaceMm2 => "the result has no surface area of the specimen",
        }
    }
}

/// Which kind of count takes part in a comparison.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CountSource {
    /// Only results of a classifier.
    Classifier,
    /// Only objects that the user picked by hand.
    Picked,
    /// Only the objects of a mask (a threshold), counted without a classifier.
    Mask,
    /// The result of the classifier; for a scan without one, the picked result. The values
    /// then are of two kinds: [`Comparison::kinds`] counts them.
    #[default]
    PreferClassifier,
}

impl CountSource {
    pub const ALL: [CountSource; 4] = [CountSource::Classifier, CountSource::Picked, CountSource::Mask, CountSource::PreferClassifier];

    /// The name for the menu and for the origin of the numbers.
    pub fn label(self) -> &'static str {
        match self {
            CountSource::Classifier => "Classifier results only",
            CountSource::Picked => "Picked results only",
            CountSource::Mask => "Results from the mask only",
            CountSource::PreferClassifier => "Classifier, else picked (mixed)",
        }
    }
}

/// Which results take part in a comparison.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompareOptions {
    /// Only results whose review is finished.
    pub reviewed_only: bool,
    /// Only results that are current.
    pub current_only: bool,
    /// The classifier whose results count as classifier results (None: the newest result of
    /// any classifier of each scan). It says nothing about picked results.
    pub classifier: Option<String>,
    /// Which kind of count takes part.
    pub source: CountSource,
    /// The object rules in force.
    pub rules_text: String,
}

/// One scan in the comparison.
#[derive(Clone, Debug, PartialEq)]
pub struct ComparePoint {
    pub scan: String,
    pub display: String,
    /// Index in [`Comparison::groups`].
    pub group: usize,
    pub value: f64,
    /// The result is not current.
    pub stale: bool,
    pub reviewed: bool,
    /// The classifier of the result; [`PICKS_NAME`] for objects picked by hand, [`MASK_NAME`]
    /// for the objects of a mask.
    pub method: String,
    /// The classifier version; 0 for picked objects and those of a mask.
    pub version: u32,
    /// The class that was counted; empty for picked objects and when it was not recorded.
    pub class: String,
    /// Share of the voxels whose class the neighbours changed; `None`: not used or not recorded.
    pub changed: Option<f64>,
}

impl ComparePoint {
    /// The user picked the objects of this value by hand.
    pub fn picked(&self) -> bool {
        self.method == PICKS_NAME
    }

    /// How the value was made, in words: "picked by hand" or "classifier demo v1".
    pub fn counted_by(&self) -> String {
        match self.method.as_str() {
            PICKS_NAME => "picked by hand".to_string(),
            MASK_NAME => MASK_NAME.to_string(),
            name => format!("classifier {name} v{}", self.version),
        }
    }
}

/// Everything of the comparison screen.
///
/// The unit is the scan (one specimen is one value). `points` and `dots` are in the same
/// order (group by group), so `points[i]` and `dots[i]` are the same scan. The group names
/// are the real levels, also when the project is blind.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub value_label: String,
    /// One group per level of the factor, in level order; a level without values is kept, so
    /// that the plot keeps its place.
    pub groups: Vec<Group>,
    pub points: Vec<ComparePoint>,
    pub summaries: Vec<GroupSummary>,
    /// None when fewer than two groups have values.
    pub test: Option<TestResult>,
    /// All pairs, when three or more groups have values.
    pub pairs: Vec<PairResult>,
    pub pair_notes: Vec<String>,
    /// Value axis; it contains 0.
    pub axis: Axis,
    pub dots: Vec<Dot>,
    /// Scan id and why it has no value.
    pub missing: Vec<(String, String)>,
    /// Number of values that come from results that are not current.
    pub stale: u32,
    /// Number of scans with a draft count: work that is not saved and takes no part.
    pub drafts: u32,
}

fn why_stale(reason: StaleReason) -> String {
    match reason {
        StaleReason::OlderClassifier { used, latest } => {
            format!("made with classifier version {used}, the newest is {latest}")
        }
        StaleReason::ClassifierFileChanged => "the classifier file changed or is gone".to_string(),
        StaleReason::RulesChanged => "the object rules changed".to_string(),
        StaleReason::MaskChanged => "it was made with another mask, or without the mask".to_string(),
    }
}

impl Comparison {
    /// The values that were picked by hand and the values that a classifier made.
    pub fn kinds(&self) -> (usize, usize) {
        let picked = self.points.iter().filter(|p| p.picked()).count();
        (picked, self.points.len() - picked)
    }
}

/// The text that says that a comparison holds both kinds of count.
pub fn mixed_note(picked: usize, classified: usize) -> String {
    format!("Mixed counts: {picked} value(s) were picked by hand and {classified} made by a classifier. These are two different measurements.")
}

/// A classifier made the result.
fn is_classified(r: &ResultRef) -> bool {
    r.classifier_name != PICKS_NAME && r.classifier_name != MASK_NAME
}

impl Workspace {
    /// The source that a comparison starts with: classifier results when there is a
    /// classifier (one in use, or a stored result of one), else the kind of the newest result.
    pub fn default_source(&self, classifier_in_use: bool) -> CountSource {
        let results = &self.store().project().results;
        if classifier_in_use || results.iter().any(is_classified) {
            return CountSource::Classifier;
        }
        match results.last() {
            Some(r) if r.classifier_name == MASK_NAME => CountSource::Mask,
            _ => CountSource::Picked,
        }
    }

    /// The result of a scan that takes part in a comparison, or why there is none. A result
    /// that takes part but cannot be used (not reviewed, old, unreadable) is not replaced by
    /// one of the other kind.
    fn compared_result(&self, scan: &str, opts: &CompareOptions) -> Result<&ResultRef, String> {
        let of_scan = || self.store().project().results.iter().rev().filter(|r| r.dataset_id == scan);
        let classifier = opts.classifier.as_deref();
        let classified = of_scan().find(|r| is_classified(r) && classifier.is_none_or(|c| r.classifier_name == c));
        let picked = of_scan().find(|r| r.classifier_name == PICKS_NAME);
        let from_mask = of_scan().find(|r| r.classifier_name == MASK_NAME);
        let found = match opts.source {
            CountSource::Classifier => classified,
            CountSource::Picked => picked,
            CountSource::Mask => from_mask,
            CountSource::PreferClassifier => classified.or(picked),
        };
        found.ok_or_else(|| match (opts.source, classifier) {
            (CountSource::Classifier, Some(c)) if picked.is_some() => format!("no result of classifier \"{c}\", only a picked count"),
            (CountSource::Classifier, _) if from_mask.is_some() => "no classifier result, only a count from the mask".to_string(),
            (CountSource::Mask, _) if of_scan().next().is_some() => "no count from the mask".to_string(),
            (CountSource::Classifier, Some(c)) => format!("no result of classifier \"{c}\""),
            (CountSource::Classifier, None) if picked.is_some() => "no classifier result, only a picked count".to_string(),
            (CountSource::Picked, _) if of_scan().next().is_some() => (if of_scan().any(is_classified) { "no picked count, only a classifier result" } else { "no picked count" }).to_string(),
            (CountSource::PreferClassifier, Some(c)) => format!("no result of classifier \"{c}\" and no picked count"),
            _ => "no result".to_string(),
        })
    }

    /// The value of one scan, or why it has none.
    fn value_of(
        &self,
        scan: &str,
        metric: Metric,
        opts: &CompareOptions,
        cache: &mut StatusCache,
    ) -> Result<ComparePoint, String> {
        let result = self.compared_result(scan, opts)?;
        let reviewed = result.review == ReviewStatus::Reviewed;
        if opts.reviewed_only && !reviewed {
            return Err("the review is not finished".to_string());
        }
        let status = self.status_of_result(result, &opts.rules_text, cache);
        if opts.current_only
            && let ResultStatus::Stale(reason) = &status
        {
            return Err(format!("the result is not current: {}", why_stale(*reason)));
        }
        if metric.needs_voxel_size() && !self.voxel_size_known(scan) {
            return Err("the voxel size of the scan is not known".to_string());
        }
        let summary = self.summary_of_result(result).ok_or("the result files cannot be read")?;
        let value = metric.value(&summary).ok_or_else(|| metric.why_none().to_string())?;
        Ok(ComparePoint {
            scan: scan.to_string(),
            display: scan.to_string(),
            group: 0,
            value,
            stale: status != ResultStatus::Current,
            reviewed,
            method: result.classifier_name.clone(),
            version: result.classifier_version,
            class: summary.counted_class,
            changed: summary.changed,
        })
    }

    /// The comparison of the groups of `factor` for one measure, one value per scan.
    pub fn compare(&self, metric: Metric, factor: &str, opts: &CompareOptions) -> Comparison {
        let project = self.store().project();
        let levels = project.factors.iter().find(|f| f.name == factor).map(|f| f.levels.as_slice());
        let mut groups: Vec<Group> =
            levels.unwrap_or_default().iter().map(|l| Group { name: l.clone(), values: Vec::new() }).collect();
        let mut by_group: Vec<Vec<ComparePoint>> = vec![Vec::new(); groups.len()];
        let mut missing = Vec::new();
        let mut cache = StatusCache::new();
        let names = if project.blind { self.store().blind_names() } else { Default::default() };
        for d in &project.datasets {
            let group = d.levels.get(factor).and_then(|l| groups.iter().position(|g| &g.name == l));
            let Some(group) = group else {
                let why = match levels {
                    Some(_) => format!("no level of \"{factor}\""),
                    None => format!("the project has no factor \"{factor}\""),
                };
                missing.push((d.id.clone(), why));
                continue;
            };
            match self.value_of(&d.id, metric, opts, &mut cache) {
                Ok(point) => by_group[group].push(ComparePoint {
                    display: names.get(&d.id).unwrap_or(&d.id).clone(),
                    group,
                    ..point
                }),
                Err(why) => missing.push((d.id.clone(), why)),
            }
        }
        for (g, points) in groups.iter_mut().zip(&by_group) {
            g.values = points.iter().map(|p| p.value).collect();
        }
        let points: Vec<ComparePoint> = by_group.into_iter().flatten().collect();
        let stale = points.iter().filter(|p| p.stale).count() as u32;
        let drafts = project.datasets.iter().filter(|d| self.store().draft_count(&d.id).is_some()).count() as u32;

        // All values are finite (see `Metric::value`), so the statistics cannot refuse them.
        let summaries = rvox_stats::summarize(&groups).unwrap_or_default();
        let test = rvox_stats::compare(&groups).ok();
        let with_values = groups.iter().filter(|g| !g.values.is_empty()).count();
        let (pairs, pair_notes) = if with_values >= 3 {
            (rvox_stats::pairwise(&groups).unwrap_or_default(), rvox_stats::pairwise_notes(&groups).unwrap_or_default())
        } else {
            (Vec::new(), Vec::new())
        };
        let low = points.iter().map(|p| p.value).fold(0.0, f64::min);
        let high = points.iter().map(|p| p.value).fold(0.0, f64::max);
        let axis = rvox_stats::nice_axis(low, high, AXIS_STEPS, true);
        // smallest distance of two dots in one column = 2 % of the height of the axis.
        let dots = rvox_stats::dot_layout(&groups, (axis.max - axis.min) * DOT_GAP);
        Comparison {
            value_label: metric.label().to_string(),
            groups,
            points,
            summaries,
            test,
            pairs,
            pair_notes,
            axis,
            dots,
            missing,
            stale,
            drafts,
        }
    }
}

/// A CSV field, quoted when it holds a comma, a quote or a line break.
fn field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// A number with all its digits; empty when there is none.
fn number(x: f64) -> String {
    if x.is_finite() { x.to_string() } else { String::new() }
}

/// A p-value: four decimals, or two digits and a power of ten below 0.001.
fn p_text(p: f64) -> String {
    if p < 0.001 { format!("{p:.1e}") } else { format!("{p:.4}") }
}

/// One comment line of the CSV text.
fn comment(out: &mut String, text: &str) {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let _ = writeln!(out, "# {text}");
}

/// The comparison as CSV text: one row per scan with a value (`scan` is the scan id, the last
/// column how the value was made), an empty
/// line, one row per group, and then the test, its notes, the pairs and the scans without a
/// value as lines that start with `#`.
pub fn comparison_csv(c: &Comparison) -> String {
    let yes = |b: bool| if b { "yes" } else { "no" };
    let mut out = String::from("scan,group,value,reviewed,current,counted_by\n");
    for p in &c.points {
        let group = c.groups.get(p.group).map_or("", |g| g.name.as_str());
        let _ = writeln!(
            out,
            "{},{},{},{},{},{}",
            field(&p.scan),
            field(group),
            number(p.value),
            yes(p.reviewed),
            yes(!p.stale),
            field(&p.counted_by())
        );
    }
    out.push_str("\ngroup,n,median,q1,q3,min,max\n");
    for s in &c.summaries {
        let values = [s.median, s.q1, s.q3, s.min, s.max].map(number);
        let _ = writeln!(out, "{},{},{}", field(&s.name), s.n, values.join(","));
    }
    comment(&mut out, &format!("Value: {}. One value per specimen.", c.value_label));
    if let (picked @ 1.., classified @ 1..) = c.kinds() {
        comment(&mut out, &mixed_note(picked, classified));
    }
    match &c.test {
        Some(t) => {
            let (statistic, effect) =
                if t.df.is_some() { ("H", "epsilon squared") } else { ("U", "rank-biserial correlation") };
            let mut line = format!("{}: {statistic} = {:.4}", t.test, t.statistic);
            if let Some(df) = t.df {
                let _ = write!(line, ", df = {df}");
            }
            let _ = write!(line, ", p = {} ({})", p_text(t.p), if t.exact { "exact" } else { "approximate" });
            if let Some(e) = t.effect {
                let _ = write!(line, ", {effect} = {e:.3}");
            }
            comment(&mut out, &line);
            for note in &t.notes {
                comment(&mut out, note);
            }
        }
        None => comment(&mut out, "No test: two groups with values are needed."),
    }
    for p in &c.pairs {
        comment(&mut out, &format!("{} against {}: p = {}, adjusted p (Holm) = {}", p.a, p.b, p_text(p.p), p_text(p.p_holm)));
    }
    for note in &c.pair_notes {
        comment(&mut out, note);
    }
    if c.stale > 0 {
        comment(&mut out, &format!("{} value(s) come from results that are not current.", c.stale));
    }
    for (scan, why) in &c.missing {
        comment(&mut out, &format!("No value for {scan}: {why}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{add_result, classifier, review, summary, workspace};

    const IDS: [&str; 12] = ["s01", "s02", "s03", "s04", "s05", "s06", "s07", "s08", "s09", "s10", "s11", "s12"];
    const COUNTS: [u32; 12] = [214, 188, 243, 201, 96, 131, 88, 117, 12, 31, 8, 19];

    /// Three groups of 4 with pick results that are current for the rules "r".
    fn study() -> (tempfile::TempDir, Workspace) {
        let (d, mut w) = workspace(&IDS);
        for (i, (id, n)) in IDS.iter().zip(COUNTS).enumerate() {
            w.set_level(id, "Group", ["A", "B", "C"][i / 4]).unwrap();
            add_result(&mut w, id, None, Some(&summary(n)));
        }
        (d, w)
    }

    fn options() -> CompareOptions {
        CompareOptions { rules_text: "r".into(), ..Default::default() }
    }

    #[test]
    fn metrics_by_hand() {
        let s = ResultSummary { total: 120, in_clumps: 30, mean_diameter_um: Some(24.5), surface_mm2: Some(40.0), ..Default::default() };
        let values = Metric::ALL.map(|m| m.value(&s));
        assert_eq!(values, [Some(120.0), Some(3.0), Some(24.5), Some(0.25), Some(40.0)]);
        let none = ResultSummary::default();
        assert_eq!(Metric::ALL.map(|m| m.value(&none)), [Some(0.0), None, None, None, None]);
        let flat = ResultSummary { total: 5, surface_mm2: Some(0.0), ..Default::default() };
        assert_eq!(Metric::CountPerMm2.value(&flat), None);
        assert_eq!(Metric::SurfaceMm2.value(&flat), Some(0.0));
        assert_eq!(Metric::CountPerMm2.label(), "Particles per mm\u{b2} of surface");
    }

    #[test]
    fn three_groups_fully_separated() {
        let (_d, w) = study();
        let c = w.compare(Metric::Count, "Group", &options());
        assert_eq!(c.value_label, "Particles per specimen");
        assert_eq!(c.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        assert_eq!(c.summaries.iter().map(|s| s.median).collect::<Vec<_>>(), [207.5, 106.5, 15.5]);
        assert_eq!((c.summaries[0].q1, c.summaries[0].q3, c.summaries[0].min, c.summaries[0].max), (197.75, 221.25, 188.0, 243.0));
        let t = c.test.as_ref().unwrap();
        assert_eq!((t.test, t.df, t.exact), ("Kruskal-Wallis", Some(2), true));
        assert!((t.p - 6.0 / 34650.0).abs() < 1e-15, "{}", t.p);
        assert_eq!(c.pairs.len(), 3);
        assert!(!c.pair_notes.is_empty());
        assert_eq!((c.axis.min, c.axis.max), (0.0, 250.0));
        assert_eq!((c.points.len(), c.dots.len(), c.stale, c.missing.len()), (12, 12, 0, 0));
        for (p, dot) in c.points.iter().zip(&c.dots) {
            assert_eq!((p.group, p.value), (dot.group, dot.value));
        }
        assert_eq!((c.points[0].scan.as_str(), c.points[0].stale, c.points[0].reviewed), ("s01", false, false));
    }

    #[test]
    fn drafts_take_no_part_and_are_counted() {
        let (_d, w) = study();
        let before = w.compare(Metric::Count, "Group", &options());
        assert_eq!(before.drafts, 0);
        w.store().write_draft("s01", r#"{"total":999}"#).unwrap();
        let after = w.compare(Metric::Count, "Group", &options());
        // The draft is told, the numbers are those of the stored results.
        assert_eq!(after.drafts, 1);
        assert_eq!((&after.points, &after.summaries), (&before.points, &before.summaries));
        let rows = w.rows(None, "r");
        let row = rows.iter().find(|r| r.id == "s01").unwrap();
        assert_eq!((row.draft, row.summary.as_ref().map(|s| s.total)), (Some(999), Some(214)));
        assert!(rows.iter().filter(|r| r.id != "s01").all(|r| r.draft.is_none()));
    }

    #[test]
    fn two_groups_missing_reasons_and_filters() {
        let (_d, mut w) = workspace(&["a", "b", "c", "d", "e", "f"]);
        let v1 = classifier(&mut w, "c");
        for (id, level) in [("a", "A"), ("b", "A"), ("c", "B"), ("d", "B"), ("e", "B")] {
            w.set_level(id, "Group", level).unwrap();
        }
        w.add_level("Group", "none yet").unwrap();
        add_result(&mut w, "a", Some(&v1), Some(&summary(10)));
        review(&mut w, "a");
        add_result(&mut w, "b", None, Some(&summary(12)));
        add_result(&mut w, "c", Some(&v1), Some(&summary(3)));
        add_result(&mut w, "d", Some(&v1), None); // no files to read
        add_result(&mut w, "f", Some(&v1), Some(&summary(1)));

        let why = |c: &Comparison| c.missing.iter().map(|(s, w)| format!("{s}: {w}")).collect::<Vec<_>>();
        let c = w.compare(Metric::Count, "Group", &options());
        assert_eq!(why(&c), ["d: the result files cannot be read", "e: no result", "f: no level of \"Group\""]);
        assert_eq!(c.groups.len(), 3);
        assert_eq!(c.groups[0].values, [10.0, 12.0]);
        assert_eq!((c.groups[1].values.as_slice(), c.groups[2].values.len()), ([3.0].as_slice(), 0));
        assert_eq!(c.summaries[0].median, 11.0);
        assert_eq!(c.test.as_ref().unwrap().test, "Mann-Whitney U");
        assert!(c.pairs.is_empty() && c.pair_notes.is_empty());
        assert_eq!(c.stale, 0);

        // changed rules: every value is stale, or left out
        let new_rules = CompareOptions { rules_text: "other".into(), ..options() };
        let c = w.compare(Metric::Count, "Group", &new_rules);
        assert_eq!((c.stale, c.points.len()), (3, 3));
        assert!(c.points.iter().all(|p| p.stale));
        let c = w.compare(Metric::Count, "Group", &CompareOptions { current_only: true, ..new_rules });
        assert_eq!((c.points.len(), c.test.is_none()), (0, true));
        assert_eq!(why(&c)[0], "a: the result is not current: the object rules changed");
        assert_eq!((c.axis.min, c.axis.max), (0.0, 1.0));

        let c = w.compare(Metric::Count, "Group", &CompareOptions { reviewed_only: true, ..options() });
        assert_eq!((c.points.len(), c.points[0].reviewed), (1, true));
        assert!(why(&c).contains(&"b: the review is not finished".to_string()));
        assert!(c.test.is_none());

        let classified = CompareOptions { classifier: Some("c".into()), source: CountSource::Classifier, ..options() };
        let c = w.compare(Metric::Count, "Group", &classified);
        assert!(why(&c).contains(&"b: no result of classifier \"c\", only a picked count".to_string()));
        let c = w.compare(Metric::CountPerMm2, "Group", &options());
        assert!(why(&c).contains(&"a: the result has no surface area of the specimen".to_string()));
        let c = w.compare(Metric::Count, "Nope", &options());
        assert_eq!((c.groups.len(), c.missing.len()), (0, 6));
        assert!(c.missing[0].1.contains("no factor"));

        // a newer classifier makes the results of "c" old, not the picks
        classifier(&mut w, "c");
        assert_eq!(w.compare(Metric::Count, "Group", &options()).stale, 2);
    }

    #[test]
    fn two_separated_groups_and_blind() {
        let (_d, mut w) = study();
        for id in &IDS[8..] {
            w.set_level(id, "Group", "").unwrap();
        }
        w.set_blind(true);
        let c = w.compare(Metric::Count, "Group", &options());
        let t = c.test.as_ref().unwrap();
        // 4 against 4, one group entirely above the other: 2 of the 70 ways.
        assert!((t.p - 2.0 / 70.0).abs() < 1e-12, "{}", t.p);
        assert_eq!(t.statistic, 16.0);
        assert!(c.points.iter().all(|p| p.display.starts_with("Scan ")));
        assert_eq!(c.groups[0].name, "A");
        assert_eq!(c.missing.len(), 4);
    }

    #[test]
    fn counts_from_the_mask_are_a_kind_of_their_own() {
        let (_d, mut w) = workspace(&["a", "b"]);
        for id in ["a", "b"] {
            w.set_level(id, "Group", "A").unwrap();
        }
        let store = w.store_mut();
        let r = store.begin_mask_result("a", &rvox_project::with_mask("r", "one")).unwrap();
        let file = store.resolve_file(&r.objects_file).unwrap().with_file_name(rvox_core::RESULT_SUMMARY_FILE);
        std::fs::write(file, serde_json::to_string(&summary(8)).unwrap()).unwrap();
        store.commit_result(r).unwrap();
        assert_eq!((w.default_source(false), w.default_source(true)), (CountSource::Mask, CountSource::Classifier));

        let of = |source, rules: String| CompareOptions { source, rules_text: rules, ..options() };
        let c = w.compare(Metric::Count, "Group", &of(CountSource::Mask, "r".into()));
        let p = &c.points[0];
        assert_eq!((p.value, p.counted_by(), p.stale, p.picked()), (8.0, "from the mask".to_string(), false, false));
        assert_eq!(c.missing, [("b".to_string(), "no result".to_string())]);
        // Another mask is in force now.
        let c = w.compare(Metric::Count, "Group", &of(CountSource::Mask, rvox_project::with_mask("r", "two")));
        assert!(c.points[0].stale);
        for source in [CountSource::Classifier, CountSource::PreferClassifier, CountSource::Picked] {
            assert!(w.compare(Metric::Count, "Group", &of(source, "r".into())).points.is_empty());
        }
        let c = w.compare(Metric::Count, "Group", &of(CountSource::Classifier, "r".into()));
        assert_eq!(c.missing[0].1, "no classifier result, only a count from the mask");
    }

    #[test]
    fn picked_and_classifier_counts_are_not_mixed_unseen() {
        let (_d, mut w) = workspace(&["a", "b", "c", "d", "e"]);
        for (id, level) in [("a", "A"), ("b", "A"), ("c", "B"), ("d", "B"), ("e", "B")] {
            w.set_level(id, "Group", level).unwrap();
        }
        assert_eq!((w.default_source(false), w.default_source(true)), (CountSource::Picked, CountSource::Classifier));
        let v1 = classifier(&mut w, "c");
        let other = classifier(&mut w, "other");
        add_result(&mut w, "a", Some(&v1), Some(&summary(10)));
        add_result(&mut w, "b", None, Some(&summary(12)));
        add_result(&mut w, "c", Some(&v1), Some(&summary(3)));
        add_result(&mut w, "c", None, Some(&summary(4)));
        add_result(&mut w, "d", Some(&other), Some(&summary(9)));
        assert_eq!(w.default_source(false), CountSource::Classifier);

        let why = |c: &Comparison| c.missing.iter().map(|(s, w)| format!("{s}: {w}")).collect::<Vec<_>>();
        let values = |c: &Comparison| c.points.iter().map(|p| (p.scan.clone(), p.value, p.counted_by())).collect::<Vec<_>>();
        let v = |s: &str, x: f64, by: &str| (s.to_string(), x, by.to_string());
        let with = |source| CompareOptions { classifier: Some("c".into()), source, ..options() };

        let c = w.compare(Metric::Count, "Group", &with(CountSource::Classifier));
        assert_eq!(values(&c), [v("a", 10.0, "classifier c v1"), v("c", 3.0, "classifier c v1")]);
        assert_eq!(c.kinds(), (0, 2));
        assert_eq!(why(&c), ["b: no result of classifier \"c\", only a picked count", "d: no result of classifier \"c\"", "e: no result of classifier \"c\""]);
        assert!(!comparison_csv(&c).contains("Mixed"));

        let c = w.compare(Metric::Count, "Group", &with(CountSource::Picked));
        assert_eq!(values(&c), [v("b", 12.0, "picked by hand"), v("c", 4.0, "picked by hand")]);
        assert_eq!(why(&c), ["a: no picked count, only a classifier result", "d: no picked count, only a classifier result", "e: no result"]);

        let c = w.compare(Metric::Count, "Group", &with(CountSource::PreferClassifier));
        assert_eq!(values(&c), [v("a", 10.0, "classifier c v1"), v("b", 12.0, "picked by hand"), v("c", 3.0, "classifier c v1")]);
        assert_eq!(c.kinds(), (1, 2));
        assert_eq!(why(&c), ["d: no result of classifier \"c\" and no picked count", "e: no result of classifier \"c\" and no picked count"]);
        let text = comparison_csv(&c);
        assert!(text.starts_with("scan,group,value,reviewed,current,counted_by\na,A,10,no,yes,classifier c v1\nb,A,12,no,yes,picked by hand\n"), "{text}");
        assert!(text.contains("# Mixed counts: 1 value(s) were picked by hand and 2 made by a classifier."), "{text}");

        // without a classifier in use, the newest result of any classifier is a classifier result
        let any = CompareOptions { source: CountSource::Classifier, ..options() };
        let c = w.compare(Metric::Count, "Group", &any);
        assert_eq!(c.points.len(), 3);
        assert_eq!(why(&c), ["b: no classifier result, only a picked count", "e: no result"]);

        // a classifier result that is left out is not replaced by the picked one
        let c = w.compare(Metric::Count, "Group", &CompareOptions { reviewed_only: true, ..with(CountSource::PreferClassifier) });
        assert!(c.points.is_empty());
        assert!(why(&c).contains(&"c: the review is not finished".to_string()));
    }

    #[test]
    fn sizes_need_the_voxel_size() {
        let (dir, mut w) = workspace(&["a"]);
        let plain = dir.path().join("plain");
        crate::testutil::make_slices(&plain, "p_", 2, None);
        w.add_scan(&plain).unwrap();
        let s = ResultSummary { total: 4, mean_diameter_um: Some(20.0), ..Default::default() };
        for id in ["a", "plain"] {
            w.set_level(id, "Group", "A").unwrap();
            add_result(&mut w, id, None, Some(&s));
        }
        let c = w.compare(Metric::MeanDiameterUm, "Group", &options());
        assert_eq!(c.points.len(), 1);
        assert_eq!(c.missing, [("plain".to_string(), "the voxel size of the scan is not known".to_string())]);
        assert_eq!(w.compare(Metric::Count, "Group", &options()).points.len(), 2);
    }

    #[test]
    fn csv_text() {
        let (_d, mut w) = study();
        w.rename_level("Group", "A", "A, first").unwrap();
        w.set_level("s12", "Group", "").unwrap();
        let text = comparison_csv(&w.compare(Metric::Count, "Group", &options()));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "scan,group,value,reviewed,current,counted_by");
        assert_eq!(lines[1], "s01,\"A, first\",214,no,yes,picked by hand");
        assert_eq!(lines[12], "");
        assert_eq!(lines[13], "group,n,median,q1,q3,min,max");
        assert_eq!(lines[14], "\"A, first\",4,207.5,197.75,221.25,188,243");
        assert_eq!(lines[16], "C,3,12,10,21.5,8,31");
        assert!(lines[17..].iter().all(|l| l.starts_with("# ")), "{text}");
        assert!(text.contains("# Kruskal-Wallis: H = ") && text.contains("(exact)"));
        assert!(text.contains("# A, first against B: p = 0.0286"));
        assert!(text.ends_with("# No value for s12: no level of \"Group\"\n"));

        let empty = comparison_csv(&w.compare(Metric::SurfaceMm2, "Group", &options()));
        assert!(empty.contains("# No test:") && empty.contains("C,0,,,,,"));
    }
}
