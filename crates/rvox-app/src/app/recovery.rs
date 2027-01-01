//! Crash recovery. The editor observes in-memory changes and one worker owns all journal I/O.

mod snapshot;
mod worker;

use super::RvoxApp;
use crate::cli::Cli;
use egui::Context;
use rvox_session::Settings;
use snapshot::{RestoreInputs, RestoreLoad, Snapshot, SourceProbe, Stamp, VerificationProbe};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};
use worker::{Entry, Event, PreparedRestore, Request, Worker};

const IDLE: Duration = Duration::from_secs(5);
const MAX_DELAY: Duration = Duration::from_secs(15);
const FALLBACK_KEPT: &str = "The original entry remains available in File > Recover session.";

struct Pending {
    first: Instant,
    last: Instant,
    important: bool,
}

impl Pending {
    fn change(pending: &mut Option<Self>, now: Instant, important: bool) {
        let pending = pending.get_or_insert(Self { first: now, last: now, important: false });
        pending.last = now;
        pending.important |= important;
    }

    fn deadline(&self) -> Instant {
        if self.important { self.last } else { (self.first + MAX_DELAY).min(self.last + IDLE) }
    }
}

#[derive(Default)]
enum Screen {
    #[default]
    Closed,
    Discovering { startup: bool },
    Browse,
    Discarding,
    Restoring(RestoreStage),
}

enum RestoreStage {
    Preparing,
    Loading(Restore),
    Rechecking(Restore),
    Checked(Restore, Result<(), String>),
}

struct Restore {
    snapshot: Box<Snapshot>,
    inputs: Box<RestoreInputs>,
    verified_source: Option<VerificationProbe>,
    used_fallback: bool,
}

#[derive(PartialEq)]
struct EmptyView {
    camera: rvox_core::CameraState,
    render: rvox_core::RenderSettings,
    lut: u64,
    animation_fps: f32,
    animation_loop: bool,
}

impl EmptyView {
    fn capture(app: &RvoxApp) -> Self {
        Self {
            camera: app.state.camera,
            render: app.state.render,
            lut: app.state.lut_gen(),
            animation_fps: app.state.anim.fps,
            animation_loop: app.state.anim.looped,
        }
    }
}

#[derive(Default)]
pub(super) struct Recovery {
    worker: Option<Worker>,
    screen: Screen,
    discover_pending: bool,
    entries: Vec<Entry>,
    unreadable: usize,
    selection: usize,
    inspecting: bool,
    confirm_discard: bool,
    feedback: Option<String>,
    source: Option<SourceProbe>,
    last_stamp: Option<Stamp>,
    pending: Option<Pending>,
    writing: bool,
    retry_at: Option<Instant>,
    retry_used: bool,
    attempted_save: bool,
    replacement: Option<Box<Snapshot>>,
    writing_replacement: bool,
    closing: bool,
    close_warning: Option<String>,
    empty_view: Option<EmptyView>,
}

impl Recovery {
    pub(super) fn new(app: &mut RvoxApp, ctx: &Context, cli: &Cli) -> Self {
        let Some(path) = recovery_directory(cli, app.state.settings_dir.clone()) else { return Self::default() };
        let worker = match Worker::start(path, ctx.clone()) {
            Ok(worker) => worker,
            Err(e) => {
                app.state.warn(format!("Could not start crash recovery: {e}"));
                return Self::default();
            }
        };
        let mut recovery = Self { worker: Some(worker), empty_view: Some(EmptyView::capture(app)), ..Self::default() };
        let project_requested = std::env::var_os("RVOX_ANALYSIS_PROJECT").is_some_and(|v| !v.is_empty());
        if cli.path.is_none() && cli.phantom.is_none() && !project_requested {
            recovery.discover(ctx, true);
        }
        recovery
    }

    pub(super) fn available(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn showing(&self) -> bool {
        !matches!(self.screen, Screen::Closed | Screen::Discovering { startup: true })
    }

    pub(super) fn closing(&self) -> bool {
        self.closing
    }

    pub(super) fn close_warning(&self) -> Option<&str> {
        self.close_warning.as_deref()
    }

    fn can_restore(&self, app: &RvoxApp) -> bool {
        !app.state.is_loading() && app.state.volume.is_none()
            && app.state.project_path.is_none() && !app.analysis.recovery_conflict()
            && app.dialog.is_none() && app.slice.list.is_empty() && app.state.anim.keyframes.is_empty()
            && !snapshot::has_unsaved_recipe(app)
            && self.empty_view.as_ref() == Some(&EmptyView::capture(app))
    }

    fn send(&self, request: Request) -> bool {
        self.worker.as_ref().is_some_and(|worker| worker.tx.send(request).is_ok())
    }

    pub(super) fn discover(&mut self, ctx: &Context, startup: bool) {
        if self.discover_pending || self.send(Request::Discover) {
            self.discover_pending = true;
            self.screen = Screen::Discovering { startup };
            self.feedback = None;
            self.selection = 0;
            self.inspecting = false;
            self.confirm_discard = false;
            ctx.request_repaint();
        }
    }

    /// Returns true while the writer is finishing a user-approved close.
    pub(super) fn request_clean_close(&mut self) -> bool {
        if self.closing {
            return true;
        }
        if self.attempted_save && self.close_warning.is_none()
            && self.replacement.is_none() && !self.writing_replacement && !matches!(self.screen, Screen::Restoring(_))
        {
            self.closing = self.send(Request::Retire);
        }
        self.closing
    }

    pub(super) fn poll(&mut self, app: &mut RvoxApp, ctx: &Context) {
        while let Some(worker) = &self.worker {
            match worker.rx.try_recv() {
                Ok(event) => self.handle_event(event, app, ctx),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.screen = Screen::Closed;
                    self.closing = false;
                    let message = "The crash recovery worker stopped. Existing recovery copies have been kept.";
                    self.close_warning = Some(message.into());
                    app.state.warn(message);
                }
            }
        }

        if app.exit_guard.is_open() {
            return;
        }
        self.screen = match std::mem::take(&mut self.screen) {
            Screen::Restoring(RestoreStage::Loading(restore)) if !app.state.is_loading() => {
                if let Some(probe) = restore.snapshot.verification_probe() {
                    if self.send(Request::Recheck(probe)) {
                        Screen::Restoring(RestoreStage::Rechecking(restore))
                    } else {
                        self.finish_restore(restore, false, app, ctx);
                        return;
                    }
                } else {
                    self.finish_restore(restore, true, app, ctx);
                    return;
                }
            }
            Screen::Restoring(RestoreStage::Checked(restore, result)) => {
                if let Err(e) = &result {
                    app.state.warn(format!("Could not verify the source after loading it: {e}"));
                }
                self.finish_restore(restore, result.is_ok(), app, ctx);
                return;
            }
            other => other,
        };
    }

    fn handle_event(&mut self, event: Event, app: &mut RvoxApp, ctx: &Context) {
        match event {
            Event::Discovered(result) => {
                self.discover_pending = false;
                if let Screen::Discovering { startup } = self.screen {
                    self.screen = Screen::Closed;
                    match result {
                        Ok(discovery) => {
                            let found = !discovery.entries.is_empty() || discovery.unreadable > 0;
                            self.entries = discovery.entries;
                            self.unreadable = discovery.unreadable;
                            if !startup || (found && self.can_restore(app) && !app.exit_guard.is_open()) {
                                self.screen = Screen::Browse;
                            } else if self.unreadable > 0 {
                                app.state.warn("Some recovery copies could not be read. See File > Recover session.");
                            } else if found {
                                app.state.info("Recovery copies are available in File > Recover session.");
                            }
                        }
                        Err(e) if startup => app.state.warn(format!("Could not inspect crash recovery: {e}")),
                        Err(e) => {
                            self.entries.clear();
                            self.unreadable = 0;
                            self.feedback = Some(format!("Could not inspect crash recovery: {e}"));
                            self.screen = Screen::Browse;
                        }
                    }
                }
            }
            Event::ProbeFailed(e) => app.state.warn(format!("Could not sample the source for crash recovery: {e}")),
            Event::Saved(result) => {
                self.writing = false;
                let replacement = std::mem::take(&mut self.writing_replacement);
                match result {
                    Ok(warning) => {
                        self.close_warning = None;
                        if let Some(warning) = warning {
                            app.state.warn(format!("The recovered session was saved. The earlier recovery entry could not be retired: {warning}"));
                        }
                    }
                    Err(e) => {
                        let extra = if replacement { " The original recovery entry was kept." } else { "" };
                        app.state.warn(format!("Could not save crash recovery. {}{extra}", e.message));
                        if e.retryable && !self.retry_used {
                            self.retry_used = true;
                            let now = Instant::now();
                            self.retry_at = Some(now + MAX_DELAY);
                            Pending::change(&mut self.pending, now, false);
                        }
                    }
                }
            }
            Event::RestorePrepared(result) => {
                if !matches!(self.screen, Screen::Restoring(RestoreStage::Preparing)) {
                    return;
                }
                if app.exit_guard.is_open() || !self.can_restore(app) {
                    self.restore_failed("Keep the current session open or leave this recovery entry for later.");
                    return;
                }
                match result {
                    Ok(PreparedRestore { snapshot, mut inputs, used_fallback }) => match snapshot.begin_restore(app, &mut inputs) {
                        Ok(RestoreLoad::Pending) => {
                            let verified_source = snapshot.verification_probe();
                            self.screen = Screen::Restoring(RestoreStage::Loading(Restore { snapshot, inputs, verified_source, used_fallback }));
                        }
                        Ok(RestoreLoad::Ready) => self.finish_restore(Restore { snapshot, inputs, verified_source: None, used_fallback }, true, app, ctx),
                        Err(e) => self.restore_failed(e),
                    },
                    Err(e) => self.restore_failed(&format!("Could not open the recovery entry: {e}")),
                }
            }
            Event::Rechecked(result) => {
                if matches!(self.screen, Screen::Restoring(RestoreStage::Rechecking(_)))
                    && let Screen::Restoring(RestoreStage::Rechecking(restore)) = std::mem::take(&mut self.screen)
                {
                    self.screen = Screen::Restoring(RestoreStage::Checked(restore, result));
                }
            }
            Event::Discarded(result) => {
                self.screen = Screen::Browse;
                match result {
                    Ok(id) => {
                        self.entries.retain(|entry| entry.id != id);
                        self.selection = 0;
                        self.inspecting = false;
                        self.feedback = Some("Recovery entry discarded.".into());
                    }
                    Err(e) => self.feedback = Some(format!("Could not discard the recovery entry: {e}")),
                }
            }
            Event::Retired(result) => {
                match result {
                    Ok(()) => app.approve_close(ctx),
                    Err(e) => {
                        self.closing = false;
                        self.close_warning = Some(format!("Could not finish crash recovery. {e}"));
                    }
                }
            }
        }
    }

    fn restore_failed(&mut self, error: &str) {
        self.send(Request::Release);
        self.screen = Screen::Browse;
        self.feedback = Some(error.into());
    }

    fn finish_restore(&mut self, restore: Restore, sampled_source_ok: bool, app: &mut RvoxApp, ctx: &Context) {
        match restore.snapshot.finish_restore(app, ctx, *restore.inputs, sampled_source_ok) {
            Ok(notes) => {
                self.screen = Screen::Closed;
                if notes.is_empty() && sampled_source_ok && let Some(mut snapshot) = Snapshot::capture(app) {
                    if let Some(probe) = &restore.verified_source {
                        snapshot.retain_verified_source(probe);
                    }
                    self.replacement = Some(Box::new(snapshot));
                    self.pending = None;
                    self.last_stamp = Snapshot::stamp(app);
                    if restore.used_fallback {
                        app.state.warn(format!("Recovered a verified copy. {FALLBACK_KEPT}"));
                    } else {
                        app.state.info("Recovered session opened.");
                    }
                } else {
                    self.send(Request::Release);
                    let kept = if restore.used_fallback { FALLBACK_KEPT } else { "The original recovery entry was kept." };
                    let note = format!("Recovered what could be restored. {kept} {}", notes.join(" "));
                    app.state.warn(note.trim());
                }
            }
            Err(e) => self.restore_failed(e),
        }
        ctx.request_repaint();
    }

    pub(super) fn observe(&mut self, app: &RvoxApp, ctx: &Context) {
        if !self.available() || self.closing || app.exit_guard.is_open() || matches!(self.screen, Screen::Restoring(_)) {
            return;
        }
        if let Some(source) = Snapshot::source_probe(app)
            && self.source.as_ref() != Some(&source)
        {
            self.source = Some(source.clone());
            self.send(Request::Probe(source));
        }
        let Some(stamp) = Snapshot::stamp(app) else { return };
        let now = Instant::now();
        if self.last_stamp.as_ref() != Some(&stamp) {
            let important = self.last_stamp.as_ref().is_some_and(|last| stamp.important_changed(last));
            self.last_stamp = Some(stamp);
            if self.retry_at.is_none() {
                self.retry_used = false;
            }
            Pending::change(&mut self.pending, now, important);
        }
        if self.writing || app.state.is_loading() {
            return;
        }
        if let Some(snapshot) = self.replacement.take() {
            self.writing = self.send(Request::Save(snapshot, true));
            self.writing_replacement = self.writing;
            self.attempted_save |= self.writing;
            return;
        }
        let Some(pending) = &self.pending else { return };
        let deadline = self.retry_at.map_or_else(|| pending.deadline(), |retry| pending.deadline().max(retry));
        if deadline > now {
            ctx.request_repaint_after(deadline - now);
        } else if let Some(snapshot) = Snapshot::capture(app) {
            self.pending = None;
            self.retry_at = None;
            self.writing = self.send(Request::Save(Box::new(snapshot), false));
            self.attempted_save |= self.writing;
        }
    }

    pub(super) fn show(&mut self, app: &RvoxApp, ctx: &Context) {
        let can_restore = self.can_restore(app);
        let shown = egui::Modal::new(egui::Id::unique("rvox crash recovery")).show(ctx, |ui| {
            let content = ctx.content_rect();
            ui.set_width((content.width() - 32.0).clamp(150.0, 480.0));
            ui.heading("Session recovery");
            match &self.screen {
                Screen::Closed => None,
                Screen::Discovering { .. } => {
                    progress(ui, "Looking for recoverable sessions…");
                    ui.button("Leave for later").clicked().then_some(Action::Later)
                }
                Screen::Discarding => {
                    progress(ui, "Discarding the selected recovery entry…");
                    None
                }
                Screen::Restoring(stage) => {
                    progress(ui, match stage {
                        RestoreStage::Preparing => "Checking the saved source and project…",
                        RestoreStage::Loading(_) => "Loading the saved dataset…",
                        RestoreStage::Rechecking(_) | RestoreStage::Checked(_, _) => "Checking the loaded dataset against the recovery entry…",
                    });
                    None
                }
                Screen::Browse => self.browse(ui, can_restore, (content.height() - 160.0).max(60.0)),
            }
        });
        if ctx.will_discard() {
            return;
        }
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let action = shown.inner.or(match self.screen {
            Screen::Discovering { .. } if escape => Some(Action::Later),
            Screen::Browse if escape && self.confirm_discard => Some(Action::CancelDiscard),
            Screen::Browse if escape => Some(Action::Later),
            _ => None,
        });
        match action {
            Some(Action::Later) => self.screen = Screen::Closed,
            Some(Action::Recover) => {
                if can_restore && let Some(entry) = self.entries.get(self.selection)
                    && self.send(Request::Restore(entry.id.clone()))
                {
                    self.screen = Screen::Restoring(RestoreStage::Preparing);
                }
            }
            Some(Action::Inspect) => self.inspecting = !self.inspecting,
            Some(Action::AskDiscard) => self.confirm_discard = true,
            Some(Action::CancelDiscard) => self.confirm_discard = false,
            Some(Action::Discard) => {
                if let Some(entry) = self.entries.get(self.selection)
                    && self.send(Request::Discard(entry.id.clone()))
                {
                    self.screen = Screen::Discarding;
                    self.confirm_discard = false;
                }
            }
            None => {}
        }
        if action.is_some() {
            ctx.request_repaint();
        }
    }

    fn browse(&mut self, ui: &mut egui::Ui, can_restore: bool, max_height: f32) -> Option<Action> {
        if let Some(feedback) = &self.feedback {
            ui.label(feedback);
        }
        if self.unreadable > 0 {
            let message = if self.unreadable == 1 {
                "RVox could not read any generation of one previous session.".into()
            } else {
                format!("RVox could not read any generation of {} previous sessions.", self.unreadable)
            };
            rvox_ui_help::warn_line(ui, &message);
        }
        if self.entries.is_empty() {
            if self.feedback.is_none() && self.unreadable == 0 {
                ui.label("No recoverable sessions were found.");
            }
            return ui.button("Close").clicked().then_some(Action::Later);
        }
        if self.confirm_discard {
            let entry = &self.entries[self.selection];
            ui.label(format!("Permanently discard the recovery copy from {}?", saved_at(entry.saved_at)));
            return ui.horizontal_wrapped(|ui| {
                if ui.button("Cancel").clicked() {
                    Some(Action::CancelDiscard)
                } else {
                    ui.button("Discard recovery copy").clicked().then_some(Action::Discard)
                }
            }).inner;
        }
        ui.label("Choose a copy from a previous session.");
        if !can_restore {
            rvox_ui_help::warn_line(ui, "A dataset, project or other work is already open. Start RVox without an input to recover this copy.");
        }
        egui::ScrollArea::vertical().max_height(max_height).show(ui, |ui| {
            for (index, entry) in self.entries.iter().enumerate() {
                let description = entry.summary.as_deref().unwrap_or("Unreadable recovery copy");
                let label = format!("{}   {description}", saved_at(entry.saved_at));
                if ui.selectable_label(self.selection == index, label).clicked() {
                    self.selection = index;
                    self.feedback = None;
                }
            }
            let entry = &self.entries[self.selection];
            if entry.fallback {
                rvox_ui_help::warn_line(ui, "One or more generations were unreadable. This is the newest verified copy. Recovering it keeps the original entry.");
            }
            if self.inspecting {
                ui.separator();
                ui.label(format!("Generation {}", entry.generation));
                match &entry.summary {
                    Ok(_) => {
                        for detail in &entry.details {
                            ui.label(*detail);
                        }
                        ui.label("Recover checks sampled source data and the geometry RVox actually loads before applying edits tied to the dataset.");
                        ui.label("A sampled check can miss changes between sampled regions.");
                    }
                    Err(e) => {
                        rvox_ui_help::warn_line(ui, &format!("This recovery data could not be read: {e}"));
                    }
                }
            } else if entry.summary.is_err() {
                rvox_ui_help::warn_line(ui, "This copy could not be read. Inspect shows the recovery error.");
            }
        });
        let readable = self.entries[self.selection].summary.is_ok();
        ui.horizontal_wrapped(|ui| {
            let mut action = None;
            for (enabled, label, next) in [
                (can_restore && readable, "Recover", Action::Recover),
                (true, if self.inspecting { "Hide details" } else { "Inspect" }, Action::Inspect),
                (true, "Leave for later", Action::Later),
                (true, "Discard…", Action::AskDiscard),
            ] {
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    action = Some(next);
                }
            }
            action
        }).inner
    }
}

#[derive(Clone, Copy)]
enum Action { Later, Recover, Inspect, AskDiscard, CancelDiscard, Discard }

fn progress(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}

fn saved_at(seconds: u64) -> String {
    let millis = i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX);
    let time = rvox_session::format_timestamp(millis);
    format!("{} UTC", time.strip_suffix(".000").unwrap_or(&time))
}

fn recovery_directory(cli: &Cli, tour_settings: Option<PathBuf>) -> Option<PathBuf> {
    if cfg!(test) || cli.screenshot_and_exit.is_some() {
        return None;
    }
    if cli.tour.is_some() {
        return (std::env::var_os("RVOX_TOUR_RECOVERY").as_deref() == Some(std::ffi::OsStr::new("1")))
            .then_some(tour_settings).flatten().map(|dir| dir.join("recovery"));
    }
    std::env::var_os("RVOX_RECOVERY_DIR").filter(|path| !path.is_empty()).map(PathBuf::from)
        .or_else(|| Settings::default_dir().map(|dir| dir.join("recovery")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_wait_for_idle_and_no_later_than_the_continuous_deadline() {
        let now = Instant::now();
        let mut pending = None;
        Pending::change(&mut pending, now, false);
        assert_eq!(pending.as_ref().unwrap().deadline(), now + IDLE);
        for second in 1..15 {
            Pending::change(&mut pending, now + Duration::from_secs(second), false);
        }
        assert_eq!(pending.unwrap().deadline(), now + MAX_DELAY);
    }

    #[test]
    fn completed_edits_make_a_pending_save_due_immediately() {
        let now = Instant::now();
        let mut pending = None;
        Pending::change(&mut pending, now, false);
        let completed_at = now + Duration::from_secs(2);
        Pending::change(&mut pending, completed_at, true);
        assert_eq!(pending.unwrap().deadline(), completed_at);
    }
}
