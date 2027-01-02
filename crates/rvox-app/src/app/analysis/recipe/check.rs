//! Read-only selected-scan check, with a separate worker and a disposable report.

use super::check_worker::{self, CheckEvent, CheckRequest, FingerprintStatus, ModelStatus, ProbeStatus, ScanReport};
use rvox_core::{Decimation, LoadOptions, ReviewStatus, ThresholdMethod, VoxelType};
use rvox_count::recipe::{DecimationPolicy, Recipe, RecipeSource, ThresholdLimits};
use rvox_workspace::recipe_preflight::{Grid, LoadCaps, SourceKind, ThresholdAssessment};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;

pub(super) struct Choice {
    pub id: String,
    pub label: String,
    pub review: Option<ReviewStatus>,
}

#[derive(PartialEq)]
pub(super) struct Inputs {
    pub project: PathBuf,
    pub changes: u64,
    pub blind: bool,
    pub load: LoadOptions,
    pub caps: LoadCaps,
}

#[derive(Default)]
pub(super) struct Screen {
    pub open: bool,
    inputs: Option<Inputs>,
    choices: Vec<Choice>,
    chosen: BTreeSet<String>,
    report: Option<Report>,
    job: Option<Job>,
    notice: Option<&'static str>,
}

struct Job {
    stop: Arc<AtomicBool>,
    events: Receiver<CheckEvent>,
    thread: JoinHandle<()>,
}

struct Report {
    recipe: Recipe,
    load: LoadOptions,
    model: Option<ModelStatus>,
    rows: Vec<Row>,
    ending: Option<Ending>,
}

struct Row {
    label: String,
    review: Option<ReviewStatus>,
    status: Status,
}

enum Status {
    Queued,
    Checking,
    Checked(Box<ScanReport>),
}

#[derive(Clone, Copy)]
enum Ending {
    Finished,
    Stopped,
    Interrupted,
}

impl Screen {
    pub(super) fn open(&mut self) {
        self.open = true;
    }

    pub(super) fn close(&mut self) {
        self.invalidate(None);
        self.open = false;
        self.inputs = None;
        self.choices.clear();
        self.chosen.clear();
        self.notice = None;
    }

    pub(super) fn is_running(&self) -> bool {
        self.job.is_some()
    }

    fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    fn invalidate(&mut self, notice: Option<&'static str>) {
        self.stop();
        if self.report.take().is_some() {
            self.notice = notice;
        }
    }

    pub(super) fn sync(&mut self, inputs: Option<Inputs>, choices: impl FnOnce() -> Vec<Choice>) {
        if self.inputs == inputs {
            return;
        }
        if !matches!((&self.inputs, &inputs), (Some(old), Some(new)) if old.project == new.project && old.blind == new.blind) {
            self.chosen.clear();
        }
        self.inputs = inputs;
        self.choices = choices();
        self.chosen.retain(|id| self.choices.iter().any(|choice| id == &choice.id));
        self.invalidate(Some("Project or load settings changed. Start a new check to refresh the report."));
    }

    pub(super) fn selection(&self) -> impl Iterator<Item = &Choice> {
        self.choices.iter().filter(|choice| self.chosen.contains(&choice.id))
    }

    pub(super) fn start(&mut self, ctx: &egui::Context, request: CheckRequest) {
        if self.job.is_some() || request.items.is_empty() {
            return;
        }
        let report = Report {
            recipe: request.recipe.clone(),
            load: request.load.clone(),
            model: None,
            rows: self.selection().map(|scan| Row { label: scan.label.clone(), review: scan.review, status: Status::Queued }).collect(),
            ending: None,
        };
        debug_assert_eq!(request.items.len(), report.rows.len());
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&stop);
        let (tx, events) = channel();
        let ctx = ctx.clone();
        let thread = std::thread::Builder::new().name("recipe-scan-check".into()).spawn(move || {
            check_worker::run(request, &cancelled, |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            });
            ctx.request_repaint();
        });
        match thread {
            Ok(thread) => {
                self.notice = None;
                self.report = Some(report);
                self.job = Some(Job { stop, events, thread });
            }
            Err(_) => self.notice = Some("Could not start the background check."),
        }
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        if let Some(report) = &mut self.report {
            for event in job.events.try_iter() {
                report.receive(event);
            }
        }
        if !job.thread.is_finished() {
            // A repaint requested before the worker exits can arrive before `is_finished`.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        let job = self.job.take().unwrap();
        let interrupted = job.thread.join().is_err();
        if let Some(report) = &mut self.report {
            for event in job.events.try_iter() {
                report.receive(event);
            }
            let complete = report.model.is_some() && report.rows.iter().all(|row| matches!(row.status, Status::Checked(_)));
            report.ending = Some(if interrupted {
                Ending::Interrupted
            } else if job.stop.load(Ordering::Relaxed) {
                Ending::Stopped
            } else if complete {
                Ending::Finished
            } else {
                Ending::Interrupted
            });
        }
    }

    pub(super) fn window(&mut self, ctx: &egui::Context, recipe: &Recipe, busy: bool) -> bool {
        if !self.open {
            return false;
        }
        if self.report.as_ref().is_some_and(|report| report.recipe != *recipe) {
            self.invalidate(Some("The recipe changed. Start a new check to refresh the report."));
        }
        if busy {
            self.stop();
        }
        let mut open = true;
        let mut start = false;
        egui::Window::new("Check selected scans").default_width(550.0).open(&mut open).vscroll(true).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Read-only check of scan headers, sampled fingerprints and the exact model.");
                rvox_ui_help::info_button(ui, "recipe.check-scans");
            });
            if self.choices.is_empty() {
                ui.label("Open a project with scans to select what to check.");
            } else {
                let mut changed = false;
                egui::CollapsingHeader::new(format!("Scans selected ({}/{})", self.chosen.len(), self.choices.len()))
                    .id_salt("scan-selection")
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.set_min_width(320.0);
                        ui.horizontal(|ui| {
                            if ui.button("Select all").clicked() && self.chosen.len() != self.choices.len() {
                                self.chosen = self.choices.iter().map(|choice| choice.id.clone()).collect();
                                changed = true;
                            }
                            if ui.button("Clear selection").clicked() && !self.chosen.is_empty() {
                                self.chosen.clear();
                                changed = true;
                            }
                        });
                        let row_height = ui.spacing().interact_size.y;
                        egui::ScrollArea::vertical().id_salt("scans-to-check").max_height(210.0).show_rows(
                            ui,
                            row_height,
                            self.choices.len(),
                            |ui, rows| {
                                for index in rows {
                                    let choice = &self.choices[index];
                                    let mut selected = self.chosen.contains(&choice.id);
                                    if ui.push_id(index, |ui| ui.checkbox(&mut selected, choice.label.as_str())).inner.changed() {
                                        if selected {
                                            self.chosen.insert(choice.id.clone());
                                        } else {
                                            self.chosen.remove(&choice.id);
                                        }
                                        changed = true;
                                    }
                                }
                            },
                        );
                    });
                if changed {
                    self.invalidate(Some("The scan selection changed. Start a new check to refresh the report."));
                }
            }

            if let Some(job) = &self.job {
                if self.report.is_none() || job.stop.load(Ordering::Relaxed) {
                    ui.label("Stopping the scan check…");
                } else if ui.button("Stop check").clicked() {
                    self.stop();
                }
            } else {
                let complete = recipe.complete().is_ok();
                if !complete {
                    ui.label("Complete the recipe and resolve invalid settings before starting the check.");
                }
                if busy {
                    ui.label("Wait for the current analysis or file operation to finish.");
                }
                start = ui.add_enabled(complete && !busy && !self.chosen.is_empty(), egui::Button::new("Start check")).clicked();
            }
            if let Some(notice) = self.notice {
                ui.label(notice);
            }
            if let Some(report) = &self.report {
                report.show(ui);
            }
        });
        if !open {
            self.close();
        }
        start && open
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Report {
    fn receive(&mut self, event: CheckEvent) {
        match event {
            CheckEvent::Started(index) => {
                if let Some(row) = self.rows.get_mut(index) {
                    row.status = Status::Checking;
                }
            }
            CheckEvent::Scan(index, report) => {
                if let Some(row) = self.rows.get_mut(index) {
                    row.status = Status::Checked(report);
                }
            }
            CheckEvent::Model(model) => self.model = Some(model),
        }
    }

    fn show(&self, ui: &mut egui::Ui) {
        ui.separator();
        let checked = self.rows.iter().filter(|row| matches!(row.status, Status::Checked(_))).count();
        let progress = match self.ending {
            None => "Check running",
            Some(Ending::Finished) => "Check finished",
            Some(Ending::Stopped) => "Check stopped",
            Some(Ending::Interrupted) => "Check interrupted",
        };
        ui.label(format!("{progress} · {checked} of {} scans checked", self.rows.len()));
        if self.ending.is_some() {
            ui.label("The report reflects the files and settings at the time of the check.");
        }
        if let Some(model) = self.model {
            let status = if matches!(model, ModelStatus::NotRequired | ModelStatus::Verified) { "Model" } else { "Model blocker" };
            ui.label(format!("{status} — {}", model.message()));
        } else if matches!(self.recipe.settings.source, Some(RecipeSource::Classifier { .. })) {
            ui.label(if self.ending.is_none() { "Exact model check pending" } else { "Exact model check incomplete" });
        }
        let model =
            self.model.or_else(|| matches!(self.recipe.settings.source, Some(RecipeSource::Mask {})).then_some(ModelStatus::NotRequired));
        for (index, row) in self.rows.iter().enumerate() {
            ui.push_id(index, |ui| row.show(ui, model, self));
        }
    }
}

impl Row {
    fn show(&self, ui: &mut egui::Ui, model: Option<ModelStatus>, report: &Report) {
        let label = match (&self.status, report.ending) {
            (Status::Checked(report), _) => scan_status(report, model),
            (Status::Checking | Status::Queued, Some(_)) => "Not checked",
            (Status::Checking, None) => "Checking",
            (Status::Queued, None) => "Queued",
        };
        let review = match self.review {
            None => "No saved result",
            Some(ReviewStatus::NotStarted) => "Latest saved result review not started",
            Some(ReviewStatus::InReview) => "Latest saved result in review",
            Some(ReviewStatus::Reviewed) => "Latest saved result reviewed",
        };
        let title = format!("{} · {label} · {review}", self.label);
        if let Status::Checked(scan) = &self.status {
            egui::CollapsingHeader::new(title).id_salt("scan-report").show(ui, |ui| show_scan(ui, scan, report));
        } else {
            ui.label(title);
        }
    }
}

fn scan_status(report: &ScanReport, model: Option<ModelStatus>) -> &'static str {
    let model_blocked = model.is_some_and(|status| !matches!(status, ModelStatus::NotRequired | ModelStatus::Verified));
    if report.probe != ProbeStatus::HeaderRead
        || report.fingerprint == FingerprintStatus::Changed
        || model_blocked
        || report.assessment.as_ref().is_none_or(|assessment| !assessment.blockers.is_empty())
    {
        "Blocked"
    } else if model.is_none() {
        "Model unverified"
    } else if report.fingerprint != FingerprintStatus::SampledMatch
        || report.assessment.as_ref().is_some_and(|assessment| {
            !assessment.advisories.is_empty() || matches!(assessment.threshold, ThresholdAssessment::PerScanPending { .. })
        })
    {
        "Checked with advisories"
    } else {
        "Header check passed"
    }
}

fn show_scan(ui: &mut egui::Ui, scan: &ScanReport, report: &Report) {
    let header = if scan.probe == ProbeStatus::HeaderRead { "Header" } else { "Blocker" };
    ui.label(format!("{header} — {}", scan.probe.message()));
    let fingerprint = match scan.fingerprint {
        FingerprintStatus::Changed => "Blocker",
        FingerprintStatus::SampledMatch | FingerprintStatus::Unchecked => "Fingerprint",
        _ => "Advisory",
    };
    ui.label(format!("{fingerprint} — {}", scan.fingerprint.message()));
    if let Some(assessment) = &scan.assessment {
        for issue in &assessment.blockers {
            ui.label(format!("Blocker — {}", issue.message()));
        }
        for issue in &assessment.advisories {
            ui.label(format!("Advisory — {}", issue.message()));
        }
        show_grid(ui, "Recipe grid", assessment.recipe_grid.as_ref());
        if let (Some(requested), Some(effective)) = (assessment.recipe_caps, assessment.effective_recipe_caps) {
            ui.label(format!("Recipe Auto limits · Requested {} · Effective {}", load_caps(requested), load_caps(effective)));
        } else if let Some(DecimationPolicy::Fixed { step }) = report.recipe.settings.decimation {
            ui.label(format!("Recipe requested step · Fixed {step}"));
        }
        show_grid(ui, "Current load settings grid", assessment.current_grid.as_ref());
        match report.load.decimation {
            Decimation::Auto => {
                let requested = LoadCaps { max_bytes: report.load.max_bytes, max_dim: report.load.max_dim };
                ui.label(format!(
                    "Current Auto limits · Requested {} · Effective {}",
                    load_caps(requested),
                    load_caps(assessment.current_caps)
                ));
            }
            Decimation::Fixed(step) => {
                ui.label(format!("Current requested step · Fixed {step}"));
            }
        }
        ui.label(threshold_text(&assessment.threshold));
    } else if scan.probe == ProbeStatus::HeaderRead {
        ui.label("Blocker — Could not assess the recipe against this header.");
    }
}

fn load_caps(caps: LoadCaps) -> String {
    format!("{} bytes and {} voxels per axis", caps.max_bytes, caps.max_dim)
}

fn show_grid(ui: &mut egui::Ui, title: &str, grid: Option<&Grid>) {
    ui.strong(title);
    let Some(grid) = grid else {
        ui.label("Grid unavailable");
        return;
    };
    let kind = match grid.source_kind {
        SourceKind::SliceStack => "Slice stack",
        SourceKind::VolumeFile => "Volume file",
    };
    let sample = match grid.voxel {
        VoxelType::U8 => "8-bit unsigned",
        VoxelType::U16 => "16-bit unsigned",
    };
    let [x, y, z] = grid.source_dims.as_array();
    ui.label(format!("{kind} · {x} × {y} × {z} source voxels · {sample}"));
    let roi = grid.roi;
    ui.label(format!("Source region · X [{}, {}) · Y [{}, {}) · Z [{}, {})", roi.x0, roi.x1, roi.y0, roi.y1, roi.z0, roi.z1));
    let [x, y, z] = grid.dims.as_array();
    ui.label(format!("{x} × {y} × {z} output voxels · Step {} · {}", grid.step, grid.sampling.label()));
    ui.label(format!("Source spacing (X × Y × Z) — {}", spacing(grid.source_spacing_um)));
    ui.label(format!("Output spacing (X × Y × Z) — {}", spacing(grid.pitch_um)));
    let resolution = grid.measured_resolution_um.map_or_else(|| "Unknown".to_string(), |value| format!("{value} µm"));
    ui.label(format!("Measured resolution — {resolution}"));
}

fn spacing(value: Option<[f64; 3]>) -> String {
    value.map_or_else(|| "Unknown".to_string(), |[x, y, z]| format!("{x} × {y} × {z} µm"))
}

fn threshold_text(threshold: &ThresholdAssessment) -> String {
    match *threshold {
        ThresholdAssessment::Unmasked => "No mask threshold".into(),
        ThresholdAssessment::Fixed { samples } => format!("Fixed threshold · Raw samples {}", threshold_limits(samples)),
        ThresholdAssessment::FrozenAuto { method, indices, samples } => format!(
            "Frozen {} threshold · Raw samples {} · Recorded indices {}",
            ThresholdMethod::from(method).name(),
            threshold_limits(samples),
            threshold_limits(indices)
        ),
        ThresholdAssessment::PerScanPending { method, indices } => {
            format!("{} threshold pending scan histogram · Indices {}", ThresholdMethod::from(method).name(), threshold_limits(indices))
        }
    }
}

fn threshold_limits(bounds: ThresholdLimits<impl std::fmt::Display>) -> String {
    match bounds {
        ThresholdLimits::Above { lower } => format!("at or above {lower}"),
        ThresholdLimits::Below { upper } => format!("at or below {upper}"),
        ThresholdLimits::Between { lower, upper } => format!("from {lower} through {upper}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::analysis::recipe::check_worker::CheckScan;
    use rvox_core::{Keep, ThresholdRule};
    use rvox_count::CountSettings;
    use rvox_count::recipe::MaskPolicy;
    use rvox_workspace::recipe_preflight::ScanContext;

    fn fixture_recipe() -> Recipe {
        Recipe::from_method(
            "Header check".into(),
            &LoadOptions { decimation: Decimation::Fixed(1), ..LoadOptions::default() },
            VoxelType::U8,
            MaskPolicy::from_rule(ThresholdRule::manual(Keep::Above, 25, 255)).unwrap(),
            None,
            CountSettings::for_object(20.0, 2.5, 0),
        )
        .unwrap()
    }

    fn inputs(project: &str, blind: bool) -> Inputs {
        Inputs { project: PathBuf::from(project), changes: 0, blind, load: LoadOptions::default(), caps: LoadCaps::default() }
    }

    fn choice(id: &str, label: &str) -> Choice {
        Choice { id: id.into(), label: label.into(), review: Some(ReviewStatus::Reviewed) }
    }

    fn sample_report(recipe: Recipe, names: &[&str]) -> Report {
        Report {
            recipe,
            load: LoadOptions::default(),
            model: None,
            rows: names.iter().map(|label| Row { label: (*label).into(), review: None, status: Status::Queued }).collect(),
            ending: None,
        }
    }

    #[test]
    fn real_worker_events_update_their_report_rows_in_scan_order() {
        let folder = tempfile::tempdir().unwrap();
        let recipe = fixture_recipe();
        let mut report = sample_report(recipe.clone(), &["Scan 01", "Scan 02"]);
        let request = CheckRequest {
            recipe,
            items: ["first.nrrd", "second.nrrd"]
                .map(|scan| CheckScan { path: folder.path().join(scan), fingerprint: String::new(), context: ScanContext::default() })
                .to_vec(),
            load: LoadOptions::default(),
            caps: LoadCaps::default(),
            model: None,
        };
        let mut order = Vec::new();
        check_worker::run(request, &AtomicBool::new(false), |event| {
            if let CheckEvent::Started(index) = &event {
                order.push(*index);
            }
            report.receive(event);
            if let Some(index) = report.rows.iter().position(|row| matches!(row.status, Status::Checking)) {
                assert_eq!(Some(&index), order.last());
            }
        });
        assert_eq!(order, [0, 1]);
        assert_eq!(report.model, Some(ModelStatus::NotRequired));
        for row in &report.rows {
            let Status::Checked(summary) = &row.status else { panic!("scan should have a report") };
            assert_eq!(summary.probe, ProbeStatus::Missing);
            assert_eq!(scan_status(summary, report.model), "Blocked");
        }
    }

    #[test]
    fn blind_mode_and_project_switch_discard_reports_and_keep_the_stop_handle() {
        let mut screen = Screen::default();
        screen.sync(Some(inputs("project-one", false)), || vec![choice("private_group", "private_group")]);
        screen.chosen.insert("private_group".into());
        screen.report = Some(sample_report(fixture_recipe(), &["private_group"]));

        let (release, blocked) = channel::<()>();
        let (_, events) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn(move || {
            let _ = blocked.recv();
        });
        screen.job = Some(Job { stop: Arc::clone(&stop), events, thread });

        screen.sync(Some(inputs("project-one", true)), || vec![choice("private_group", "Scan 01")]);
        assert!(screen.report.is_none());
        assert!(screen.chosen.is_empty());
        assert!(stop.load(Ordering::Relaxed));
        screen.poll(&egui::Context::default());
        assert!(screen.is_running());

        screen.chosen.insert("private_group".into());
        screen.report = Some(sample_report(fixture_recipe(), &["Scan 01"]));
        screen.sync(Some(inputs("project-two", true)), || vec![choice("private_group", "Scan 01")]);
        assert!(screen.report.is_none());
        assert!(screen.chosen.is_empty());
        release.send(()).unwrap();
        screen.job.take().unwrap().thread.join().unwrap();
    }
}
