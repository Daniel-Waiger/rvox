//! The honest checks of the Training section: start them on a click, keep their reports and
//! turn them into what the panel shows.

use super::Screen;
use rvox_core::Neighbours;
use rvox_train::{Changes, CheckKind, CheckReport, Compute, FEW_STROKES, FEW_VOXELS, OtherScan, Retrain, ScanCheck};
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

    /// "Check held-out strokes". `scans`: the other scans of the project, for a second pass.
    pub(super) fn start_stroke_check(&mut self, scans: Vec<OtherScan>, compute: &Compute) {
        let Some(session) = &mut self.session else { return };
        self.checks.error = None;
        self.checks.started = Made { input_rev: self.input_rev, model_rev: self.model_rev, wanted: Vec::new() };
        session.check_strokes(self.others.clone(), scans, Default::default(), compute);
        self.repaint();
    }

    /// "Score on this scan": `scan` is another scan of the project, `labels` its label file, `scans`
    /// all other scans of the project.
    pub(super) fn start_scan_check(&mut self, scan: &str, labels: PathBuf, scans: Vec<OtherScan>, compute: &Compute) {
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
                scans: scans.iter().filter(|o| wanted.contains(&o.scan)).cloned().collect(),
            }
        });
        self.checks.error = None;
        self.checks.started = Made { input_rev: self.input_rev, model_rev: self.model_rev, wanted };
        let scan = scans.into_iter().find(|o| o.scan == scan);
        session.score_scan(ScanCheck { target, labels, retrain, scan }, Default::default(), compute);
        self.repaint();
    }

    pub(super) fn cancel_check(&mut self) {
        if let Some(session) = &mut self.session {
            session.cancel_check();
        }
        self.repaint();
    }

    /// The changes of the checked voxels, of all checks with the setting in force: what those numbers
    /// know of them. Also of a check that is out of date, as long as its number shows.
    pub(super) fn tested_changes(&self) -> Option<Changes> {
        let now = self.session.as_ref()?.neighbours();
        let mut reports = [&self.checks.strokes, &self.checks.scan].into_iter().flatten().filter(|(r, _)| r.neighbours == now).filter_map(|(r, _)| r.score.changes.as_ref());
        let mut all = reports.next()?.clone();
        reports.for_each(|c| all.add_all(c));
        (all.voxels() > 0).then_some(all)
    }

    /// What the neighbours change in the open scan by the sample of its check, when the classifier is
    /// still the same.
    pub(super) fn sampled_changes(&self) -> Option<&Changes> {
        let (report, made) = self.checks.strokes.as_ref()?;
        let now = self.session.as_ref()?.neighbours();
        report.changes.as_ref().filter(|_| report.neighbours == now && made.model_rev == self.model_rev)
    }

    pub(super) fn checked(&mut self, report: CheckReport) {
        log::info!(target: rvox_session::STEP, "{}", self.check_words(&report));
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
            // The caller knows the slice in view.
            changed: None,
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
                let more = if report.apart.contains(&k) { format!(" {}", apart_words(&row.name)) } else { String::new() };
                warnings.push(format!("{}: too few for a sure number ({number}).{more}", row.name));
                continue;
            }
            if report.apart.contains(&k) {
                warnings.push(apart_words(&row.name));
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
        let now = self.session.as_ref().map(|s| s.neighbours());
        if made.input_rev != self.input_rev || old_model || now != Some(report.neighbours) {
            warnings.push("Out of date: the painted voxels, the features or the classifier changed since this check.".into());
        }
        let title = format!("{title}, {}", setting_words(report.neighbours));
        let how = if report.neighbours.is_off() {
            how
        } else {
            format!("{how} The voxels were classified as in a prediction: {}.", report.neighbours.words())
        };
        let changed = match (&report.changes, &report.score.changes) {
            (Some(scan), tested) => {
                let tested = tested.as_ref().map(|t| format!(", and {} of the {} checked voxels", t.changed(), t.voxels())).unwrap_or_default();
                format!("About {}{tested}.", super::changed::scan_words(classes, scan))
            }
            _ => String::new(),
        };
        CheckResultView {
            changed,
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

/// The advice for a class that was painted in the open only.
fn apart_words(class: &str) -> String {
    format!("{class} was painted only far from other classes. Paint it next to them too.")
}

/// "Use the neighbours" in the title of a score.
fn setting_words(neighbours: Neighbours) -> &'static str {
    match (neighbours.second_pass(), neighbours.smoothing() > 0) {
        (false, false) => "neighbours off",
        (false, true) => "smoothed",
        (true, false) => "second pass",
        (true, true) => "second pass and smoothed",
    }
}
