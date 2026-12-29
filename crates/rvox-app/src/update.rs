//! Software updates without the drawing: what the update window shows, what its buttons do,
//! the work in the background and the `rvox update` commands. The window itself is drawn by
//! `app/update_ui.rs`; the files are changed by the crate `rvox-update`.

use rvox_core::{CancelToken, Error, Progress};
use rvox_session::Settings;
use rvox_update::{
    Blocked, Changes, Checked, DOWNLOAD_PAGE, FileTransport, HttpsTransport, Offer, Outcome, Program, Stage, Transport, VersionNotes, Version, auto_check_due, check,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// The list of releases is read from this file of this computer instead of the network
/// (for tests and tours).
pub const FEED_ENV: &str = "RVOX_UPDATE_FEED";

/// The version of the running program.
pub fn running_version() -> Version {
    // The text comes from Cargo and is always three numbers.
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

/// True when the download of the releases runs on this system.
pub fn platform_ok() -> bool {
    cfg!(all(windows, target_arch = "x86_64"))
}

/// Seconds since 1970.
pub fn now_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Where the list of releases and the download come from.
#[derive(Clone)]
pub struct Source {
    pub transport: Arc<dyn Transport>,
    /// The feed file, when it is not the network.
    pub local_feed: Option<PathBuf>,
}

impl Source {
    /// The network, or the file that the value of [`FEED_ENV`] names.
    pub fn new(feed: Option<OsString>) -> Source {
        match feed.filter(|f| !f.is_empty()) {
            Some(f) => {
                let path = PathBuf::from(f);
                Source { transport: Arc::new(FileTransport::new(path.clone())), local_feed: Some(path) }
            }
            None => Source { transport: Arc::new(HttpsTransport::new(env!("CARGO_PKG_VERSION"))), local_feed: None },
        }
    }

    pub fn from_env() -> Source {
        Source::new(std::env::var_os(FEED_ENV))
    }
}

/// The actions of `rvox update`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::Subcommand)]
pub enum UpdateCommand {
    /// Say whether a newer version exists, and what it brings.
    Check,
    /// Download and install the newest version. The present one is kept.
    Install,
    /// Go back to the version that was there before the last update.
    Revert,
    /// Show the program folder, the versions in it and whether updates are possible.
    Status,
}

/// What the update window shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Screen {
    #[default]
    Closed,
    /// A check that the user started is running.
    Checking,
    Offered(Offer),
    UpToDate,
    /// The folder may not be changed, with the reason.
    Blocked(String),
    Failed(String),
    Installing {
        offer: Offer,
        stage: Stage,
    },
    /// The new version is in the folder; `already` = someone else put it there.
    Installed {
        version: Version,
        already: bool,
    },
    ConfirmGoBack {
        from: Version,
        to: Option<Version>,
    },
    /// The program runs from `versions/previous`.
    Restore,
    WentBack {
        now: Option<Version>,
        not_offered: Option<Version>,
    },
    WhatsNew(Vec<VersionNotes>),
}

/// A button (or the check box) of the update window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    UpdateNow,
    Skip,
    CancelDownload,
    Restart,
    DownloadPage,
    GoBack,
    CheckAtStart(bool),
    /// Later, Not now, Close and Cancel: close the window.
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub action: Action,
    pub label: &'static str,
    /// Help topic.
    pub topic: &'static str,
    pub enabled: bool,
}

fn button(action: Action, label: &'static str, topic: &'static str) -> Button {
    Button { action, label, topic, enabled: true }
}

/// Everything the window draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: &'static str,
    pub lines: Vec<String>,
    /// Bulletins, in a scroll area.
    pub notes: Vec<VersionNotes>,
    /// A line below the bulletins.
    pub after_notes: Vec<String>,
    /// Fraction and text of the progress bar.
    pub progress: Option<(f32, String)>,
    pub buttons: Vec<Button>,
    /// Show the check box "Check for updates at start" with this value.
    pub check_at_start: Option<bool>,
    /// Show a busy sign.
    pub busy: bool,
}

/// Bytes as "75 MB" (1 MB = 1 000 000 bytes, as the download page counts).
pub fn size_text(bytes: u64) -> String {
    if bytes < 1_000_000 { format!("{} kB", bytes.div_ceil(1000)) } else { format!("{} MB", (bytes + 500_000) / 1_000_000) }
}

/// The text and the fraction of the progress bar.
///
/// The fraction is `done / total`, the part of the download that has arrived. Example:
/// 30 of 75 million bytes give 0.4, shown as "30 MB of 75 MB".
fn progress_of(stage: Stage, done: u64, total: u64) -> (f32, String) {
    match stage {
        Stage::Downloading => {
            let fraction = if total == 0 { 0.0 } else { (done as f64 / total as f64).min(1.0) as f32 };
            (fraction, format!("Downloading: {} of {}", size_text(done), size_text(total)))
        }
        Stage::Unpacking => (1.0, "Checked. Unpacking ...".to_string()),
        Stage::Installing => (1.0, "Installing ...".to_string()),
    }
}

/// What the window shows for `screen`, or `None` when there is no window. `progress` is
/// (bytes downloaded, bytes of the download).
pub fn view(screen: &Screen, running: Version, check_at_start: bool, local_feed: Option<&Path>, progress: (u64, u64)) -> Option<View> {
    let mut v = View { title: "Update RVox", ..View::default() };
    let close = || button(Action::Close, "Close", "update.close");
    let page = || button(Action::DownloadPage, "Open the download page", "update.download-page");
    let restart = || [button(Action::Restart, "Restart now", "update.restart"), button(Action::Close, "Later", "update.restart-later")];
    let restart_warning = "Restart closes RVox. Save your project and export your measurements first.";
    match screen {
        Screen::Closed => return None,
        Screen::Checking => {
            v.lines = vec!["Looking for a new version ...".into()];
            v.busy = true;
            v.buttons = vec![close()];
        }
        Screen::Offered(offer) => {
            v.lines = vec![format!("You have version {running}. Version {} is available.", offer.version), format!("Download: {}.", size_text(offer.asset.size))];
            v.notes = offer.notes.clone();
            if v.notes.iter().all(|n| n.items.is_empty()) {
                v.lines.push("There is no list of changes for this version.".into());
            }
            v.after_notes = vec!["Your present version is kept. Help > Go back to the previous version undoes the update.".into()];
            v.buttons = vec![button(Action::UpdateNow, "Update now", "update.now"), button(Action::Skip, "Skip this version", "update.skip"), button(Action::Close, "Later", "update.later")];
            v.check_at_start = Some(check_at_start);
        }
        Screen::UpToDate => {
            v.lines = vec![format!("You have the newest version ({running}).")];
            v.buttons = vec![close()];
            v.check_at_start = Some(check_at_start);
        }
        Screen::Blocked(why) => {
            v.lines = vec![why.clone(), "You can download a new version by hand.".into()];
            v.buttons = vec![page(), close()];
        }
        Screen::Failed(why) => {
            v.lines = vec!["RVox could not do this.".into(), why.clone()];
            v.buttons = vec![page(), close()];
        }
        Screen::Installing { offer, stage } => {
            v.lines = vec![format!("Updating to version {}.", offer.version)];
            v.progress = Some(progress_of(*stage, progress.0, progress.1));
            let mut cancel = button(Action::CancelDownload, "Cancel", "update.cancel");
            // The exchange of the files is short and is not stopped half way.
            cancel.enabled = *stage != Stage::Installing;
            v.buttons = vec![cancel];
        }
        Screen::Installed { version, already } => {
            let first = if *already { format!("Version {version} is already installed in this folder.") } else { format!("Version {version} is installed.") };
            v.lines = vec![first, "It starts the next time you start RVox.".into(), restart_warning.into()];
            v.buttons = restart().to_vec();
        }
        Screen::ConfirmGoBack { from, to } => {
            v.title = "Go back to the previous version";
            let to = to.map_or_else(|| "the previous version".to_string(), |t| format!("version {t}"));
            v.lines = vec![format!("Go back from version {from} to {to}?"), format!("Version {from} is kept, so you can change again in the same way.")];
            v.buttons = vec![button(Action::GoBack, "Go back", "update.go-back"), button(Action::Close, "Cancel", "update.go-back.cancel")];
        }
        Screen::Restore => {
            v.title = "Go back to the previous version";
            v.lines = vec![
                format!("This is version {running}, started from the folder versions\\previous."),
                format!("Do this when the newer version does not start. Make version {running} the current version again?"),
            ];
            v.buttons = vec![button(Action::GoBack, "Make it current", "update.make-current"), button(Action::Close, "Not now", "update.later")];
        }
        Screen::WentBack { now, not_offered } => {
            v.title = "Go back to the previous version";
            let now = now.map_or_else(|| "The previous version".to_string(), |n| format!("Version {n}"));
            v.lines = vec![format!("{now} is the current version again."), "It starts the next time you start RVox.".into()];
            if let Some(n) = not_offered {
                v.lines.push(format!("RVox does not offer version {n} again by itself. Help > Check for updates offers it."));
            }
            v.lines.push(restart_warning.into());
            v.buttons = restart().to_vec();
        }
        Screen::WhatsNew(notes) => {
            v.title = "What's new";
            v.lines = vec![format!("You have version {running}.")];
            v.notes = notes.clone();
            v.buttons = vec![close()];
        }
    }
    if let Some(feed) = local_feed
        && !matches!(screen, Screen::WhatsNew(_))
    {
        // Only the file name: a picture of the window must not show folders of a computer.
        let name = feed.file_name().unwrap_or(feed.as_os_str()).to_string_lossy();
        v.lines.push(format!("The list of versions comes from a file on this computer, not from GitHub: {name} ({FEED_ENV})."));
    }
    Some(v)
}

/// The command that starts the current program again, with the open dataset.
pub fn restart_command(program: &Program, dataset: Option<&Path>) -> (PathBuf, Vec<OsString>) {
    let mut args = Vec::new();
    if let Some(d) = dataset {
        // After "--" a path is never read as a command or an option.
        args.push(OsString::from("--"));
        args.push(std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf()).into_os_string());
    }
    (program.layout.exe(), args)
}

/// What a check in the background found.
enum Found {
    Blocked(Blocked),
    /// The folder already holds a newer version than the one that runs.
    Newer(Version),
    Done(std::result::Result<Checked, String>),
}

enum InstallMessage {
    Stage(Stage),
    Done(rvox_core::Result<Outcome>),
}

enum Job {
    Check { rx: Receiver<Found>, by_user: bool },
    Install { rx: Receiver<InstallMessage>, cancel: CancelToken, progress: Progress },
}

/// Look for a new version on this thread.
fn look(program: &Program, transport: &dyn Transport, platform_ok: bool, skipped: Option<&str>) -> Found {
    let status = program.status(platform_ok);
    if let Some(why) = status.install_blocked {
        return Found::Blocked(why);
    }
    // Another user of the same folder can have updated it while this program runs.
    if let Some(v) = status.installed.filter(|v| *v > program.running) {
        return Found::Newer(v);
    }
    Found::Done(check(transport, program.running, skipped, &CancelToken::new()).map_err(|e| e.to_string()))
}

/// The state of the updates in the window program.
pub struct Updater {
    /// `None` when the place of the program is not known.
    program: Option<Program>,
    source: Source,
    platform_ok: bool,
    screen: Screen,
    job: Option<Job>,
    /// Held while files are exchanged, so that the program does not end in the middle.
    gate: Arc<Mutex<()>>,
    started: bool,
}

impl Updater {
    pub fn new(program: Option<Program>, source: Source, platform_ok: bool) -> Updater {
        Updater { program, source, platform_ok, screen: Screen::Closed, job: None, gate: Arc::new(Mutex::new(())), started: false }
    }

    /// The updater of the running program.
    pub fn for_this_program() -> Updater {
        Updater::new(Program::locate(running_version()).ok(), Source::from_env(), platform_ok())
    }

    pub fn has_local_feed(&self) -> bool {
        self.source.local_feed.is_some()
    }
    pub fn screen(&self) -> &Screen {
        &self.screen
    }
    /// Work is running in the background.
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }
    fn installing(&self) -> bool {
        matches!(self.job, Some(Job::Install { .. }))
    }

    /// Is an earlier version stored?
    pub fn has_previous(&self) -> bool {
        self.program.as_ref().is_some_and(|p| p.layout.has_previous())
    }

    pub fn view(&self, check_at_start: bool) -> Option<View> {
        let progress = match &self.job {
            Some(Job::Install { progress, .. }) => (progress.done(), progress.total()),
            _ => (0, 0),
        };
        let running = self.program.as_ref().map_or_else(running_version, |p| p.running);
        view(&self.screen, running, check_at_start, self.source.local_feed.as_deref(), progress)
    }

    /// Call once, after the window is up. When the program runs from `versions/previous`
    /// it offers to make itself the current version. Else, when a check is due, it looks for
    /// a new version in the background. Never blocks.
    pub fn start(&mut self, settings: &Settings, now: u64, wake: impl Fn() + Send + 'static) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        let Some(program) = self.program.clone() else { return };
        if program.from_previous {
            if self.screen == Screen::Closed {
                self.screen = Screen::Restore;
            }
            return;
        }
        if auto_check_due(settings.check_updates, settings.last_update_check, now) && self.job.is_none() {
            self.spawn_check(program, settings.skipped_version.clone(), false, wake);
        }
    }

    fn spawn_check(&mut self, program: Program, skipped: Option<String>, by_user: bool, wake: impl Fn() + Send + 'static) {
        let (tx, rx) = channel();
        let (transport, platform_ok) = (self.source.transport.clone(), self.platform_ok);
        std::thread::spawn(move || {
            let job = rvox_session::Job::start(if by_user { "update check (asked for)" } else { "update check" });
            let found = look(&program, transport.as_ref(), platform_ok, skipped.as_deref());
            match &found {
                Found::Blocked(_) => job.ok("not possible here"),
                Found::Newer(v) => job.ok(format!("version {v} is installed beside this one")),
                Found::Done(Ok(_)) => job.ok("answer received"),
                Found::Done(Err(e)) => job.failed(e),
            }
            let _ = tx.send(found);
            wake();
        });
        self.job = Some(Job::Check { rx, by_user });
    }

    /// Help > Check for updates: always asks, also for a skipped version.
    pub fn check_now(&mut self, wake: impl Fn() + Send + 'static) {
        if self.installing() {
            return;
        }
        let Some(program) = self.program.clone() else {
            self.screen = Screen::Blocked("The place of the program is not known.".into());
            return;
        };
        if program.from_previous {
            self.screen = Screen::Restore;
            return;
        }
        self.screen = Screen::Checking;
        self.spawn_check(program, None, true, wake);
    }

    /// Help > What's new: the bulletins of this version and older ones, from the program.
    pub fn show_whats_new(&mut self) {
        if !self.installing() {
            self.job = None;
            let running = self.program.as_ref().map_or_else(running_version, |p| p.running);
            self.screen = Screen::WhatsNew(Changes::embedded().up_to(running));
        }
    }

    /// Help > Go back to the previous version: ask for confirmation.
    pub fn ask_go_back(&mut self) {
        if self.installing() {
            return;
        }
        let Some(program) = &self.program else { return };
        self.job = None;
        let status = program.status(self.platform_ok);
        self.screen = if let Some(why) = status.change_blocked {
            Screen::Blocked(why.to_string())
        } else if program.from_previous {
            Screen::Restore
        } else if !status.has_previous {
            Screen::Failed("There is no earlier version to go back to.".into())
        } else {
            Screen::ConfirmGoBack { from: status.installed.unwrap_or(status.running), to: status.previous }
        };
    }

    /// Take the results of the background work. Returns true when `settings` changed.
    pub fn poll(&mut self, settings: &mut Settings, now: u64) -> bool {
        let mut changed = false;
        match self.job.take() {
            None => {}
            Some(Job::Check { rx, by_user }) => match rx.try_recv() {
                Err(TryRecvError::Empty) => self.job = Some(Job::Check { rx, by_user }),
                Err(TryRecvError::Disconnected) => {
                    log::warn!("the check for updates stopped unexpectedly");
                    if by_user {
                        self.screen = Screen::Failed("The check for updates stopped unexpectedly.".into());
                    }
                }
                Ok(Found::Blocked(why)) => {
                    log::info!("no check for updates: {why}");
                    if by_user {
                        self.screen = Screen::Blocked(why.to_string());
                    }
                }
                Ok(Found::Newer(version)) => {
                    if by_user || self.screen == Screen::Closed {
                        self.screen = Screen::Installed { version, already: true };
                    }
                }
                Ok(Found::Done(result)) => {
                    settings.last_update_check = Some(now);
                    changed = true;
                    match result {
                        Ok(Checked { offer: Some(offer), .. }) => {
                            if by_user || self.screen == Screen::Closed {
                                self.screen = Screen::Offered(offer);
                            }
                        }
                        Ok(_) => {
                            if by_user {
                                self.screen = Screen::UpToDate;
                            }
                        }
                        // A failed automatic check only goes to the log.
                        Err(e) => {
                            log::warn!("check for updates: {e}");
                            if by_user {
                                self.screen = Screen::Failed(e);
                            }
                        }
                    }
                }
            },
            Some(Job::Install { rx, cancel, progress }) => loop {
                match rx.try_recv() {
                    Ok(InstallMessage::Stage(s)) => {
                        if let Screen::Installing { stage, .. } = &mut self.screen {
                            *stage = s;
                        }
                    }
                    Ok(InstallMessage::Done(result)) => {
                        self.screen = match result {
                            Ok(Outcome::Installed { version }) => Screen::Installed { version, already: false },
                            Ok(Outcome::AlreadyInstalled { version }) => Screen::Installed { version, already: true },
                            Err(Error::Cancelled) => match std::mem::take(&mut self.screen) {
                                Screen::Installing { offer, .. } => Screen::Offered(offer),
                                other => other,
                            },
                            Err(e) => {
                                log::error!("update failed: {e}");
                                Screen::Failed(e.to_string())
                            }
                        };
                        break;
                    }
                    Err(TryRecvError::Empty) => {
                        self.job = Some(Job::Install { rx, cancel, progress });
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.screen = Screen::Failed("The update stopped unexpectedly.".into());
                        break;
                    }
                }
            },
        }
        changed
    }

    fn start_install(&mut self, offer: Offer, wake: impl Fn() + Send + 'static) {
        let Some(program) = self.program.clone() else { return };
        let (tx, rx) = channel();
        let cancel = CancelToken::new();
        let progress = Progress::new(offer.asset.size);
        let (transport, platform_ok, gate) = (self.source.transport.clone(), self.platform_ok, self.gate.clone());
        let (thread_cancel, thread_progress, thread_offer) = (cancel.clone(), progress.clone(), offer.clone());
        std::thread::spawn(move || {
            let held = std::cell::RefCell::new(None);
            let stage = |s: Stage| {
                if s == Stage::Installing {
                    // Kept until the thread ends. A cancel that came first is seen next.
                    *held.borrow_mut() = Some(gate.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
                }
                let _ = tx.send(InstallMessage::Stage(s));
                wake();
            };
            let job = rvox_session::Job::start(format!("install version {}", thread_offer.version));
            let result = program.install(transport.as_ref(), &thread_offer, platform_ok, &thread_progress, &stage, &thread_cancel);
            job.result(&result);
            drop(held);
            let _ = tx.send(InstallMessage::Done(result));
            wake();
        });
        self.screen = Screen::Installing { offer, stage: Stage::Downloading };
        self.job = Some(Job::Install { rx, cancel, progress });
    }

    /// Exchange the current and the earlier version. Only renames, so it is done at once.
    fn go_back(&mut self, settings: &mut Settings) -> bool {
        let Some(program) = &self.program else { return false };
        match program.revert() {
            Ok(done) => {
                // The version that was left is not offered again by itself.
                if let Some(v) = done.kept {
                    settings.skipped_version = Some(v.to_string());
                }
                self.screen = Screen::WentBack { now: done.now, not_offered: done.kept };
                done.kept.is_some()
            }
            Err(e) => {
                log::error!("going back failed: {e}");
                self.screen = Screen::Failed(e.to_string());
                false
            }
        }
    }

    /// A button of the window. Returns what the program must still do.
    pub fn act(&mut self, action: Action, settings: &mut Settings, wake: impl Fn() + Send + 'static) -> Effect {
        let mut effect = Effect::default();
        match action {
            Action::UpdateNow => {
                if let Screen::Offered(offer) = self.screen.clone() {
                    self.start_install(offer, wake);
                }
            }
            Action::Skip => {
                if let Screen::Offered(offer) = &self.screen {
                    settings.skipped_version = Some(offer.version.to_string());
                    effect.settings_changed = true;
                    self.screen = Screen::Closed;
                }
            }
            Action::CancelDownload => {
                if let Some(Job::Install { cancel, .. }) = &self.job {
                    cancel.cancel();
                }
            }
            Action::Restart => effect.restart = matches!(self.screen, Screen::Installed { .. } | Screen::WentBack { .. }),
            Action::DownloadPage => effect.open_page = Some(DOWNLOAD_PAGE),
            Action::GoBack => {
                if matches!(self.screen, Screen::ConfirmGoBack { .. } | Screen::Restore) {
                    effect.settings_changed = self.go_back(settings);
                }
            }
            Action::CheckAtStart(on) => {
                settings.check_updates = on;
                effect.settings_changed = true;
            }
            Action::Close => {
                if !self.installing() {
                    self.job = None;
                    self.screen = Screen::Closed;
                }
            }
        }
        effect
    }

    /// The command for "Restart now".
    pub fn restart_command(&self, dataset: Option<&Path>) -> Option<(PathBuf, Vec<OsString>)> {
        self.program.as_ref().map(|p| restart_command(p, dataset))
    }

    /// Show a failure that happened outside the updater (the restart).
    pub fn fail(&mut self, why: String) {
        self.screen = Screen::Failed(why);
    }

    /// Call when the program ends: stops a download, and waits when files are being
    /// exchanged right now.
    pub fn shutdown(&mut self) {
        if let Some(Job::Install { cancel, .. }) = &self.job {
            cancel.cancel();
            drop(self.gate.lock());
        }
    }
}

/// What the program must do after a button.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    pub settings_changed: bool,
    /// Start the current program and close this one.
    pub restart: bool,
    /// Open this page in the web browser.
    pub open_page: Option<&'static str>,
}

// --------------------------------------------------------------- command line

/// The bulletins as plain text.
pub fn notes_text(notes: &[VersionNotes]) -> String {
    let mut out = String::new();
    for v in notes {
        out.push_str(&format!("New in {}\n", v.version));
        for item in &v.items {
            out.push_str(&format!("  - {}\n", item.title));
            for line in &item.text {
                out.push_str(&format!("      {line}\n"));
            }
        }
    }
    out
}

/// How long ago `then` was, in whole days.
fn ago(then: u64, now: u64) -> String {
    match now.saturating_sub(then) / (24 * 60 * 60) {
        0 => "less than a day ago".into(),
        1 => "1 day ago".into(),
        n => format!("{n} days ago"),
    }
}

/// `rvox update check | install | revert | status`: plain text, for administrators and for
/// the case that the window does not come up. Returns true when `settings` changed.
pub fn run_command(
    command: UpdateCommand,
    program: &Program,
    source: &Source,
    platform_ok: bool,
    settings: &mut Settings,
    now: u64,
    out: &mut dyn std::io::Write,
) -> anyhow::Result<bool> {
    let status = program.status(platform_ok);
    let cancel = CancelToken::new();
    if let Some(feed) = &source.local_feed {
        writeln!(out, "The list of versions comes from the file {} ({FEED_ENV}).", feed.display())?;
    }
    match command {
        UpdateCommand::Status => {
            let known = |v: Option<Version>| v.map_or_else(|| "not recorded".to_string(), |v| v.to_string());
            writeln!(out, "Program folder:    {}", status.root.display())?;
            writeln!(out, "Running version:   {}{}", status.running, if status.from_previous { " (from versions\\previous)" } else { "" })?;
            writeln!(out, "Installed version: {}", known(status.installed))?;
            writeln!(out, "Previous version:  {}", if status.has_previous { known(status.previous) } else { "none".to_string() })?;
            writeln!(out, "Updates:           {}", status.install_blocked.map_or_else(|| "possible".to_string(), |b| b.to_string()))?;
            writeln!(out, "Going back:        {}", status.change_blocked.map_or_else(|| if status.has_previous { "possible" } else { "nothing to go back to" }.to_string(), |b| b.to_string()))?;
            writeln!(out, "Check at start:    {}", if settings.check_updates { "on" } else { "off" })?;
            writeln!(out, "Last check:        {}", settings.last_update_check.map_or_else(|| "never".to_string(), |t| ago(t, now)))?;
            writeln!(out, "Skipped version:   {}", settings.skipped_version.as_deref().unwrap_or("none"))?;
            Ok(false)
        }
        UpdateCommand::Revert => {
            let done = program.revert()?;
            match done.now {
                Some(v) => writeln!(out, "Version {v} is the current version again. Start rvox.exe in {}.", status.root.display())?,
                None => writeln!(out, "The previous version is the current version again. Start rvox.exe in {}.", status.root.display())?,
            }
            if let Some(v) = done.kept {
                writeln!(out, "Version {v} is kept. To change back, run: rvox update revert")?;
                settings.skipped_version = Some(v.to_string());
                return Ok(true);
            }
            Ok(false)
        }
        UpdateCommand::Check | UpdateCommand::Install => {
            writeln!(out, "Running version: {}", status.running)?;
            if let Some(why) = status.install_blocked {
                writeln!(out, "{why}")?;
                writeln!(out, "Download page: {DOWNLOAD_PAGE}")?;
                if command == UpdateCommand::Install {
                    anyhow::bail!("nothing was installed");
                }
                return Ok(false);
            }
            let found = check(source.transport.as_ref(), status.running, None, &cancel)?;
            settings.last_update_check = Some(now);
            let Some(offer) = found.offer else {
                writeln!(out, "You have the newest version.")?;
                return Ok(true);
            };
            writeln!(out, "Version {} is available ({}).", offer.version, size_text(offer.asset.size))?;
            write!(out, "{}", notes_text(&offer.notes))?;
            if command == UpdateCommand::Check {
                writeln!(out, "To install it, run: rvox update install")?;
                return Ok(true);
            }
            out.flush()?;
            let stage = |s: Stage| {
                eprintln!(
                    "{}",
                    match s {
                        Stage::Downloading => "Downloading ...",
                        Stage::Unpacking => "Unpacking ...",
                        Stage::Installing => "Installing ...",
                    }
                );
            };
            match program.install(source.transport.as_ref(), &offer, platform_ok, &Progress::default(), &stage, &cancel)? {
                Outcome::Installed { version } => {
                    writeln!(out, "Version {version} is installed. It starts the next time you start rvox.exe.")?;
                    writeln!(out, "To go back to version {}, run: rvox update revert", status.running)?;
                }
                Outcome::AlreadyInstalled { version } => writeln!(out, "Version {version} is already installed in this folder.")?,
            }
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests;
