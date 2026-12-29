//! The honest checks of the Training section: start them on a click, keep their reports and
//! turn them into what the panel shows.

use super::Screen;
use rvox_train::{CheckKind, CheckReport, Compute, FEW_STROKES, FEW_VOXELS, LoadScan, Retrain, ScanCheck};
use rvox_ui_analysis::{CheckClassView, CheckResultView, CheckScanView, CheckView, RunView};
use std::path::PathBuf;

/// The state of the checks of one session.
#[derive(Default)]
pub(super) struct Checks {
    /// The last score on held-out strokes, and what it was made from.
    strokes: Option<(CheckReport, Made)>,
    /// The last score on another scan.
    scan: Option<(CheckReport, Made)>,
    error: Option<String>,
    /// What the running check started from.
    started: Made,
}

/// What a check was made from, to say when it is out of date.
#[derive(Clone, Default)]
struct Made {
    input_rev: u64,
    model_rev: u64,
    /// Scans that a second classifier should be trained on (its own scan left out).
    wanted: Vec<String>,
}

impl Screen {
    pub(super) fn forget_checks(&mut self) {
        if let Some(session) = &mut self.session {
            session.cancel_check();
        }
        self.checks = Checks::default();
    }

    /// "Check held-out strokes".
    pub(super) fn start_stroke_check(&mut self, compute: &Compute) {
        let Some(session) = &mut self.session else { return };
        self.checks.error = None;
        self.checks.started = Made { input_rev: self.input_rev, model_rev: self.model_rev, wanted: Vec::new() };
        session.check_strokes(self.others.clone(), Default::default(), compute);
        self.repaint();
    }

    /// "Score on this scan": `scan` is another scan of the project, `labels` its label file.
    pub(super) fn start_scan_check(&mut self, scan: &str, labels: PathBuf, load: Option<LoadScan>, compute: &Compute) {
        let current = self.target.as_ref().map(|t| t.scan.clone());
        let Some(session) = &mut self.session else { return };
        let Some(classifier) = session.classifier() else { return };
        let Some(target) = self.others.iter().find(|o| o.scan == scan).cloned() else { return };
        // A classifier that has seen the scan cannot be scored on it: one that has not is
        // trained from the same scans without this one.
        let trained_on = &classifier.training.datasets;
        let mut wanted = Vec::new();
        let retrain = trained_on.iter().any(|s| s == scan).then(|| {
            wanted = trained_on.iter().filter(|s| *s != scan).cloned().collect();
            Retrain {
                own: current.as_ref().is_some_and(|c| wanted.contains(c)),
                others: self.others.iter().filter(|o| wanted.contains(&o.scan)).cloned().collect(),
            }
        });
        self.checks.error = None;
        self.checks.started = Made { input_rev: self.input_rev, model_rev: self.model_rev, wanted };
        session.score_scan(ScanCheck { target, labels, retrain, load }, Default::default(), compute);
        self.repaint();
    }

    pub(super) fn cancel_check(&mut self) {
        if let Some(session) = &mut self.session {
            session.cancel_check();
        }
        self.repaint();
    }

    pub(super) fn checked(&mut self, report: CheckReport) {
        let made = self.checks.started.clone();
        match report.kind {
            CheckKind::Strokes => self.checks.strokes = Some((report, made)),
            CheckKind::Scan { .. } => self.checks.scan = Some((report, made)),
        }
    }

    pub(super) fn check_failed(&mut self, text: String) {
        self.checks.error = Some(text);
    }

    /// What the panel shows. `name_of`: the name to show for a scan id.
    pub(super) fn check_view(&self, name_of: impl Fn(&str) -> String) -> CheckView {
        let Some(session) = &self.session else { return CheckView::default() };
        let painted = session.labels().counts().iter().take(session.classes().len()).filter(|&&n| n > 0).count();
        let progress = session.check_progress();
        CheckView {
            shown: true,
            can_check: painted >= 2,
            can_score: session.classifier().is_some(),
            scans: self
                .others
                .iter()
                .filter(|o| !o.is_empty())
                .map(|o| CheckScanView { id: o.scan.clone(), name: name_of(&o.scan) })
                .collect(),
            running: session.is_checking().then(|| RunView { label: "Checking...".into(), fraction: progress }),
            results: [&self.checks.strokes, &self.checks.scan]
                .into_iter()
                .flatten()
                .map(|(report, made)| self.result_view(report, made, &name_of))
                .collect(),
            error: self.checks.error.clone(),
        }
    }

    fn result_view(&self, report: &CheckReport, made: &Made, name_of: &impl Fn(&str) -> String) -> CheckResultView {
        let score = &report.score;
        let confusion = &score.confusion;
        let classes = self.session.as_ref().map_or(&[][..], |s| s.classes());
        let known = !score.strokes.is_empty();
        let rows: Vec<CheckClassView> = (0..confusion.classes)
            .map(|k| CheckClassView {
                name: classes.get(k).map_or_else(|| format!("Class {}", k + 1), |c| c.name.clone()),
                color: classes.get(k).map_or([128; 3], |c| c.color),
                tested: confusion.tested(k),
                strokes: known.then(|| score.strokes.get(k).copied().unwrap_or(0)),
                recall: confusion.recall(k),
                precision: confusion.precision(k),
            })
            .collect();

        let mut warnings = Vec::new();
        for (k, row) in rows.iter().enumerate() {
            let strokes = row.strokes.unwrap_or(FEW_STROKES);
            if score.untested.contains(&k) {
                warnings.push(format!("{} has one stroke only: it was not tested. Paint a second one apart from it.", row.name));
            } else if row.tested == 0 {
                warnings.push(format!("{} has no painted voxels here: it was not tested.", row.name));
            } else if strokes < FEW_STROKES || row.tested < FEW_VOXELS {
                let number = if strokes < FEW_STROKES {
                    format!("{strokes} {}", if strokes == 1 { "stroke" } else { "strokes" })
                } else {
                    format!("{} voxels", row.tested)
                };
                warnings.push(format!("{}: too few for a sure number ({number}).", row.name));
            }
        }
        let (title, how) = match &report.kind {
            CheckKind::Strokes => (
                "Held-out strokes".to_string(),
                format!("Each stroke was left out of one of {} trainings and then classified. Strokes that touch count as one.", score.folds),
            ),
            CheckKind::Scan { id, trained_again_on, rows_are_old } => {
                if *rows_are_old {
                    warnings.push("The stored samples of this scan are older than its painted voxels. Open the scan, paint or save, and check again.".into());
                }
                let how = match trained_again_on {
                    None => "The classifier was not trained on this scan: it was applied as it is.".to_string(),
                    Some(used) => {
                        let missing = made.wanted.iter().filter(|w| !used.contains(w)).count();
                        if missing > 0 {
                            warnings.push(format!("{missing} of the training scans have no usable stored samples: the second classifier learned from less."));
                        }
                        let names: Vec<String> = used.iter().map(|s| name_of(s)).collect();
                        format!("The classifier has seen this scan, so a second one was trained without it, on {}.", names.join(", "))
                    }
                };
                (name_of(id), how)
            }
        };
        if !report.skipped_scans.is_empty() {
            let names: Vec<String> = report.skipped_scans.iter().map(|s| name_of(s)).collect();
            warnings.push(format!("Not used in the training (other features or classes): {}.", names.join(", ")));
        }
        let old_model = matches!(report.kind, CheckKind::Scan { .. }) && made.model_rev != self.model_rev;
        let now = self.session.as_ref().map_or(0, |s| s.neighbours().smoothing());
        if made.input_rev != self.input_rev || old_model || report.smoothing != now {
            warnings.push("Out of date: the painted voxels, the features or the classifier changed since this check.".into());
        }
        let title = format!("{title}, smoothing {}", if report.smoothing > 0 { "on" } else { "off" });
        let how = if report.smoothing > 0 {
            format!("{how} The voxels were classified as in a prediction: {}.", rvox_core::smoothing_words(report.smoothing))
        } else {
            how
        };
        CheckResultView {
            title,
            accuracy: confusion.accuracy(),
            voxels: confusion.total(),
            strokes: known.then(|| score.strokes.iter().sum()),
            how,
            warnings,
            classes: rows,
            confusion: confusion.counts.clone(),
        }
    }
}
