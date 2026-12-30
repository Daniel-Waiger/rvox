//! The window "Set up RVox for this computer", the line "The hardware changed", and the limits
//! for Load options. What is found, measured and recommended comes from `crate::system` and
//! `rvox_system`; nothing is applied without a click.

use super::RvoxApp;
use super::pacing::Pacing;
use crate::system::{self, ENV_TOUR, Link, STEPS, Subject};
use egui::RichText;
use rvox_session::STEP;
use rvox_system::limits::Limits;
use rvox_system::rules::{Choices, Offer, RULES, Setting, Speeds, factors, heading, recommend};
use rvox_system::{System, gb};
use rvox_ui_help::{info_button, tip, warn_line};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// The start of the program waits this long for the detection, so that a scan of the command line
/// loads with the right limits. (It takes some milliseconds; a cache folder on a network drive
/// that does not answer can take longer.)
const START_WAIT: Duration = Duration::from_millis(400);
/// Load options asks for the free memory this often.
const FREE_EVERY: Duration = Duration::from_secs(1);

type Found = (System, u64);

/// How the user came to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// RVox never ran here.
    New,
    /// RVox ran here before it had the check: the settings are those of the user.
    Existing,
    /// From the menu or from the line about the hardware.
    Asked,
}

struct Running {
    link: Arc<Link>,
    done: Receiver<Speeds>,
    job: Option<rvox_session::Job>,
    began: Instant,
}

struct Window {
    why: Why,
    running: Option<Running>,
    speeds: Speeds,
    offer: Option<Offer>,
    /// The settings that are ticked, while the user chooses.
    ticks: Option<BTreeSet<Setting>>,
}

#[derive(Default)]
pub(super) struct Check {
    finding: Option<Receiver<Found>>,
    found: Option<Found>,
    window: Option<Window>,
    /// The other hardware than at the last check, while the line is up.
    changed: bool,
    /// What a tour asked for, or how a normal start goes.
    start: Option<String>,
    free_at: Option<Instant>,
    /// The folder dialog for the cache.
    folder: Option<Receiver<Option<PathBuf>>>,
    pub(super) pacing: Pacing,
}

impl Check {
    pub(super) fn is_open(&self) -> bool {
        self.window.is_some()
    }
    fn link(&self) -> Option<Arc<Link>> {
        Some(self.window.as_ref()?.running.as_ref()?.link.clone())
    }
}

/// `None`: the check stays quiet (a tour without the variable, a debug screenshot).
fn start_word(tour: bool, shot: bool) -> Option<String> {
    let asked = std::env::var(ENV_TOUR).ok().filter(|v| !v.is_empty());
    if tour {
        return asked;
    }
    if shot {
        return Some("quiet".into());
    }
    Some(asked.unwrap_or_else(|| if rvox_session::Settings::file_exists() { "normal".into() } else { "first".into() }))
}

/// At the start of the program: look at the computer, and take the start values of a new
/// installation from it.
pub(super) fn begin(app: &mut RvoxApp, ctx: &egui::Context) {
    let word = start_word(app.tour.is_some(), app.shot.is_some());
    app.check.start = word.clone();
    if word.is_none() {
        return;
    }
    detect(app, ctx);
    if let Some(rx) = &app.check.finding
        && let Ok(found) = rx.recv_timeout(START_WAIT)
    {
        app.check.finding = None;
        note(app, found);
    }
}

/// Ask the system again, in a thread.
fn detect(app: &mut RvoxApp, ctx: &egui::Context) {
    let (adapters, info) = match &app.gpu {
        Some(g) => (g.rs.available_adapters.clone(), Some(g.rs.adapter.get_info())),
        None => (Vec::new(), None),
    };
    let settings = app.state.settings.clone();
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(system::detect(&adapters, info.as_ref(), &settings));
        ctx.request_repaint();
    });
    app.check.finding = Some(rx);
}

/// The detection is there.
fn note(app: &mut RvoxApp, found: Found) {
    let first = app.check.found.is_none();
    let (s, used) = &found;
    if first {
        log::info!(target: "system", "{}; {}", heading(s), s.fingerprint());
        for (name, value) in s.lines() {
            log::info!(target: "system", "{name}: {value}");
        }
    }
    app.check.pacing.screens(s);
    let offer = recommend(s, &Speeds::default(), *used);
    app.state.limits = Limits::new(s, offer.choices.load.clone());
    let print = s.fingerprint();
    let known = app.state.settings.checked_system.clone();
    app.check.found = Some(found);
    if !first {
        if app.check.window.is_some() {
            measure(app);
        }
        return;
    }
    let word = app.check.start.clone().unwrap_or_default();
    if word == "first" {
        // A new installation has no values of the user: it starts with those of this computer.
        let roi = app.state.settings.load_options.roi;
        app.state.settings.load_options = rvox_core::LoadOptions { roi, ..offer.choices.load };
        log::info!(target: "system", "first start: load options from the system, memory budget {}", gb(app.state.settings.load_options.max_bytes));
    }
    match (word.as_str(), known) {
        ("first", None) => open(app, Why::New),
        ("existing" | "normal", None) => open(app, Why::Existing),
        ("changed", _) => app.check.changed = true,
        ("normal", Some(k)) if k != print => {
            log::info!(target: "system", "the hardware changed: it was {k}");
            app.check.changed = true;
        }
        _ => {}
    }
}

/// Tools > System check... : the same window with fresh values.
pub(super) fn open_asked(app: &mut RvoxApp, ctx: &egui::Context) {
    app.check.changed = false;
    app.check.window = Some(Window { why: Why::Asked, running: None, speeds: Speeds::default(), offer: None, ticks: None });
    app.check.start.get_or_insert_with(|| "quiet".into());
    detect(app, ctx);
}

fn open(app: &mut RvoxApp, why: Why) {
    app.check.window = Some(Window { why, running: None, speeds: Speeds::default(), offer: None, ticks: None });
    measure(app);
}

/// Start the short measurements.
fn measure(app: &mut RvoxApp) {
    let subject = Subject {
        adapter: app.gpu.as_ref().map(|g| g.rs.adapter.clone()),
        window: app.gpu.as_ref().map(|g| (g.rs.device.clone(), g.rs.queue.clone())),
        offers_fast: system::fast_mode().is_some(),
        cache: system::cache_folder(&app.state.settings),
    };
    let Some(w) = &mut app.check.window else { return };
    if let Some(r) = w.running.take() {
        r.link.cancel.cancel();
    }
    let link = Arc::new(Link::default());
    let (tx, done) = channel();
    let l = link.clone();
    std::thread::spawn(move || {
        let _ = tx.send(system::measure(&subject, &l));
    });
    let job = Some(rvox_session::Job::start("system check: measurements"));
    w.running = Some(Running { link, done, job, began: Instant::now() });
}

/// Stop a measurement (at the end of the program).
pub(super) fn on_exit(app: &mut RvoxApp) {
    if let Some(l) = app.check.link() {
        l.cancel.cancel();
        // The thread removes its test file; give it the moment that takes.
        if let Some(r) = app.check.window.as_ref().and_then(|w| w.running.as_ref()) {
            let _ = r.done.recv_timeout(Duration::from_secs(2));
        }
    }
}

/// First thing in a frame.
pub(super) fn begin_frame(app: &mut RvoxApp, frame: &mut eframe::Frame) {
    let link = app.check.link();
    app.check.pacing.begin(frame, !app.state.settings.wait_for_screen, link.as_deref());
}

/// An error of the card. True when it is handled here (it came during the test of the window).
pub(super) fn gpu_error(app: &mut RvoxApp, text: &str) -> bool {
    if let Some(l) = app.check.link().filter(|l| l.pace() == system::Pace::Fast) {
        l.error();
        return true;
    }
    if app.check.pacing.error() {
        app.state.warn(format!("The window waits for the screen again, because the graphics card reported an error: {text}"));
    }
    false
}

/// Once per frame.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    if let Some(rx) = &app.check.finding
        && let Ok(found) = rx.try_recv()
    {
        app.check.finding = None;
        note(app, found);
    }
    if let Some(l) = app.check.link() {
        if l.pace() != system::Pace::Usual {
            l.frame();
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
    let ended = app.check.window.as_ref().and_then(|w| w.running.as_ref()).and_then(|r| r.done.try_recv().ok());
    if let Some(speeds) = ended {
        measured(app, speeds);
        ctx.request_repaint();
    }
    if let Some(rx) = &app.check.folder
        && let Ok(chosen) = rx.try_recv()
    {
        app.check.folder = None;
        if let Some(folder) = chosen {
            log::info!(target: STEP, "cache folder: {}", folder.display());
            app.state.settings.cache_dir = Some(folder);
            app.state.cache = None;
            app.state.mark_settings_dirty();
            detect(app, ctx);
        }
    }
}

fn measured(app: &mut RvoxApp, speeds: Speeds) {
    let Some((s, used)) = &app.check.found else { return };
    let Some(w) = &mut app.check.window else { return };
    if let Some(mut r) = w.running.take()
        && let Some(j) = r.job.take()
    {
        let how = if r.link.cancel.is_cancelled() { "stopped by the user" } else { "measured" };
        j.ok(format!("{how} in {:.1} s", r.began.elapsed().as_secs_f64()));
    }
    for (name, value) in system::speed_lines(&speeds) {
        log::info!(target: "system", "{name}: {value}");
    }
    let offer = recommend(s, &speeds, *used);
    let now = system::choices(&app.state.settings);
    for a in &offer.advice {
        log::info!(target: "system", "offered: {}: {} (now {}). {}", rvox_system::rules::rule(a.setting).name, offer.choices.show(a.setting), now.show(a.setting), a.reason);
    }
    (w.speeds, w.offer) = (speeds, Some(offer));
}

/// The free memory for Load options, about once a second while that window is open.
pub(super) fn refresh_free(app: &mut RvoxApp, ctx: &egui::Context) {
    let Some((s, _)) = &app.check.found else { return };
    ctx.request_repaint_after(FREE_EVERY);
    if app.check.free_at.is_some_and(|t| t.elapsed() < FREE_EVERY) {
        return;
    }
    app.check.free_at = Some(Instant::now());
    let l = &mut app.state.limits;
    // The numbers of another computer (`RVOX_FAKE_SYSTEM`) stay as they are.
    if !s.faked {
        l.memory_free = rvox_system::memory().1.or(l.memory_free);
        if let Some(g) = &app.gpu {
            l.card_free = rvox_render::free_memory(&g.rs.adapter).or(l.card_free);
        }
        l.shown = app.state.volume.as_ref().map_or((0, 0), |v| {
            let from_cache = app.state.load_stats.as_ref().is_some_and(|s| s.from_cache);
            let card = rvox_system::limits::card_bytes(v.dims(), v.voxel_type(), l.sixteen_bit);
            (card, if from_cache { 0 } else { v.byte_len() as u64 })
        });
    }
}

// ------------------------------------------------------------------ drawing

/// The line "The hardware changed", above the status bar.
pub(super) fn changed_line(app: &mut RvoxApp, ui: &mut egui::Ui) {
    if !app.check.changed {
        return;
    }
    let ctx = ui.ctx().clone();
    let (mut run, mut no) = (false, false);
    egui::Panel::bottom("system_changed").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("The hardware changed. Run the system check?");
            run = tip(ui.button("System check..."), "system.changed.run").clicked();
            no = tip(ui.button("Not now"), "system.changed.not-now").clicked();
        });
    });
    if run {
        open_asked(app, &ctx);
    }
    if no {
        app.check.changed = false;
        remember(app);
    }
}

/// The computer of now counts as checked.
fn remember(app: &mut RvoxApp) {
    if let Some((s, _)) = &app.check.found {
        app.state.settings.checked_system = Some(s.fingerprint());
        app.state.save_settings();
    }
}

enum Act {
    Use(Vec<Setting>),
    Keep,
    Close,
    Choose(bool),
    Cancel,
    Again,
    Folder,
}

pub(super) fn window(app: &mut RvoxApp, ctx: &egui::Context) {
    let Some(w) = &mut app.check.window else { return };
    let mut open = true;
    let mut act = None;
    let now = system::choices(&app.state.settings);
    let room = ctx.content_rect();
    let scan = app.state.load_info.as_ref().map(|i| (i.source_dims, i.source_dims.voxels() as u64 * i.voxel.bytes() as u64, i.step));
    egui::Window::new("Set up RVox for this computer")
        .id(egui::Id::unique("rvox system check"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width((room.width() - 60.0).clamp(400.0, 880.0));
            egui::ScrollArea::vertical().max_height((room.height() - 130.0).max(200.0)).auto_shrink([false, true]).show(ui, |ui| {
                match &app.check.found {
                    Some((s, _)) => found(ui, s, &w.speeds),
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Looking at the computer ...");
                        });
                    }
                }
                if let (Some(offer), Some((s, _)), None) = (&mut w.offer, &app.check.found, &w.running) {
                    ui.separator();
                    table(ui, offer, &now, w.ticks.as_mut());
                    ui.separator();
                    explain(ui, &factors(s, &w.speeds, offer, scan));
                }
            });
            ui.separator();
            act = buttons(ui, w, &now);
        });
    match act {
        None if open => {}
        None => close(app, "the window was closed"),
        Some(Act::Keep) => close(app, "keep my settings"),
        Some(Act::Close) => close(app, "nothing to change"),
        Some(Act::Choose(on)) => {
            if let Some(w) = &mut app.check.window {
                let wanted = w.offer.as_ref().map(|o| RULES.iter().map(|r| r.setting).filter(|s| !now.same(*s, &o.choices)).collect());
                w.ticks = wanted.filter(|_| on);
            }
        }
        Some(Act::Use(which)) => take(app, &which),
        Some(Act::Cancel) => {
            if let Some(l) = app.check.link() {
                l.cancel.cancel();
            }
        }
        Some(Act::Again) => open_asked(app, ctx),
        Some(Act::Folder) => ask_folder(app, ctx),
    }
}

/// What was found: some short lines, and all of it in the fold "Details".
fn found(ui: &mut egui::Ui, s: &System, speeds: &Speeds) {
    ui.horizontal(|ui| {
        info_button(ui, "system");
        ui.label(RichText::new(heading(s)).strong().size(16.0));
    });
    if let Some((_, text)) = s.graphics_note() {
        warn_line(ui, text);
    }
    let of = |b: Option<u64>| b.map_or("unknown".to_string(), gb);
    let card = s.card().map_or("none that RVox can use".to_string(), |c| {
        let n = if s.same_cards() > 1 { format!("{} x ", s.same_cards()) } else { String::new() };
        format!("{n}{}, {} of memory, {} free", c.name, of(c.memory()), of(c.free))
    });
    let grid = egui::Grid::new("rvox_system_found").num_columns(2).spacing([14.0, 2.0]).show(ui, |ui| {
        for (name, text) in [
            ("Graphics", card),
            ("Memory", format!("{}, {} free", of(s.memory), of(s.memory_free))),
            ("Processor", format!("{}, {} threads", s.processor.clone().unwrap_or_else(|| "unknown".into()), s.threads)),
            ("Drive of the cache", format!("{} {}, {} free", s.cache.name, s.cache.kind.words(), of(s.cache.free))),
        ] {
            ui.weak(name);
            ui.label(text.trim());
            ui.end_row();
        }
    });
    tip(grid.response, "system.found");
    rvox_ui_help::fold(ui, "system.details", "Details", "system.details", |ui| {
        egui::Grid::new("rvox_system_details").num_columns(2).spacing([14.0, 2.0]).show(ui, |ui| {
            for (name, text) in s.lines().into_iter().chain(system::speed_lines(speeds)) {
                ui.weak(name);
                ui.add(egui::Label::new(text).wrap());
                ui.end_row();
            }
        });
    });
}

/// "setting · offered · now", with the reason. `ticks`: the user chooses.
fn table(ui: &mut egui::Ui, offer: &mut Offer, now: &Choices, mut ticks: Option<&mut BTreeSet<Setting>>) {
    let choosing = ticks.is_some();
    let Offer { choices, advice } = offer;
    let grid = egui::Grid::new("rvox_system_offer").num_columns(if choosing { 5 } else { 4 }).spacing([14.0, 3.0]).striped(true).show(ui, |ui| {
        if choosing {
            ui.label("");
        }
        for head in ["Setting", "Offered", "Now", "Why"] {
            ui.label(RichText::new(head).strong());
        }
        ui.end_row();
        for a in advice.iter() {
            let same = now.same(a.setting, choices);
            if let Some(t) = &mut ticks {
                let mut on = t.contains(&a.setting);
                if tip(ui.checkbox(&mut on, ""), "system.tick").changed() {
                    if on { t.insert(a.setting) } else { t.remove(&a.setting) };
                }
            }
            let text = |t: String| if same { RichText::new(t).weak() } else { RichText::new(t).strong() };
            ui.label(text(rvox_system::rules::rule(a.setting).name.to_string()));
            if !(choosing && edit(ui, a.setting, choices)) {
                ui.label(text(choices.show(a.setting)));
            }
            ui.label(if same { RichText::new("the same").weak() } else { RichText::new(now.show(a.setting)) });
            if a.warn {
                warn_line(ui, &a.reason);
            } else {
                let reason = RichText::new(&a.reason);
                ui.add(egui::Label::new(if same { reason.weak() } else { reason }).wrap());
            }
            ui.end_row();
        }
    });
    tip(grid.response, "system.offer");
}

/// The settings that have no other place in the program can be changed here. True when this one can.
fn edit(ui: &mut egui::Ui, s: Setting, c: &mut Choices) -> bool {
    let list = |ui: &mut egui::Ui, name: &str, text: String, entries: &mut dyn FnMut(&mut egui::Ui)| {
        tip(egui::ComboBox::from_id_salt(name).selected_text(text).show_ui(ui, |ui| entries(ui)).response, "system.edit");
    };
    let shown = c.show(s);
    match s {
        Setting::CacheSize => {
            let mut size = c.cache_limit as f64 / rvox_system::GIB as f64;
            if tip(ui.add(egui::DragValue::new(&mut size).range(1.0..=10_000.0).speed(1.0).max_decimals(0).suffix(" GB")), "system.edit").changed() {
                c.cache_limit = (size * rvox_system::GIB as f64) as u64;
            }
        }
        Setting::Cards => list(ui, "rvox_sys_cards", shown, &mut |ui| {
            ui.selectable_value(&mut c.all_cards, true, "All of one model");
            ui.selectable_value(&mut c.all_cards, false, "One");
        }),
        Setting::Tiles => list(ui, "rvox_sys_tiles", shown, &mut |ui| {
            for n in 1..=4 {
                ui.selectable_value(&mut c.tiles, n, n.to_string());
            }
        }),
        Setting::Colours => list(ui, "rvox_sys_colours", shown, &mut |ui| {
            ui.selectable_value(&mut c.colours, 1, "As fine as possible");
            for n in [2, 3, 4] {
                ui.selectable_value(&mut c.colours, n, format!("1/{n} at most"));
            }
        }),
        Setting::Frames => list(ui, "rvox_sys_frames", shown, &mut |ui| {
            ui.selectable_value(&mut c.wait_for_screen, true, "Wait for the screen");
            ui.add_enabled_ui(system::fast_mode().is_some(), |ui| ui.selectable_value(&mut c.wait_for_screen, false, "Do not wait"));
        }),
        _ => return false,
    }
    true
}

fn explain(ui: &mut egui::Ui, list: &[rvox_system::rules::Factor]) {
    ui.label(RichText::new("What decides speed and quality").strong().size(15.0));
    let grid = egui::Grid::new("rvox_system_factors").num_columns(4).spacing([14.0, 3.0]).show(ui, |ui| {
        for head in ["Part", "Decides", "Setting", "On this computer"] {
            ui.weak(head);
        }
        ui.end_row();
        for f in list {
            ui.label(RichText::new(f.part).strong());
            ui.label(f.decides);
            ui.label(f.setting);
            ui.add(egui::Label::new(&f.upgrade).wrap());
            ui.end_row();
        }
    });
    tip(grid.response, "system.factors");
}

fn buttons(ui: &mut egui::Ui, w: &Window, now: &Choices) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        if let Some(r) = &w.running {
            ui.spinner();
            ui.label(format!("Measuring {} of {}: {} ...", r.link.step() + 1, STEPS.len(), STEPS[r.link.step()]));
            if tip(ui.button("Cancel"), "system.cancel").clicked() {
                act = Some(Act::Cancel);
            }
            return;
        }
        let Some(offer) = &w.offer else { return };
        // `Enter` presses the button with the strong frame.
        let enter = !ui.ctx().egui_wants_keyboard_input() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
        let button = |ui: &mut egui::Ui, text: &str, topic: &str, usual: bool, on: bool| {
            let b = if usual { egui::Button::new(RichText::new(text).strong()).stroke(ui.visuals().selection.stroke) } else { egui::Button::new(text) };
            tip(ui.add_enabled(on, b), topic).clicked() || (usual && on && enter)
        };
        if let Some(t) = &w.ticks {
            if button(ui, "Use the ticked settings", "system.use-ticked", true, !t.is_empty()) {
                act = Some(Act::Use(t.iter().copied().collect()));
            }
            if button(ui, "Cache folder...", "system.cache-folder", false, true) {
                act = Some(Act::Folder);
            }
            if button(ui, "Back", "system.back", false, true) {
                act = Some(Act::Choose(false));
            }
            return;
        }
        let differs = RULES.iter().any(|r| !now.same(r.setting, &offer.choices));
        // For a user with settings of their own, nothing changes by accident.
        let keep = w.why == Why::Existing;
        if differs {
            if button(ui, "Use these settings", "system.use", !keep, true) {
                act = Some(Act::Use(RULES.iter().map(|r| r.setting).collect()));
            }
            if button(ui, "Keep my settings", "system.keep", keep, true) {
                act = Some(Act::Keep);
            }
        } else {
            ui.label("Your settings are the recommended ones.");
            if button(ui, "Close", "system.close", true, true) {
                act = Some(Act::Close);
            }
        }
        if button(ui, "Choose...", "system.choose", false, true) {
            act = Some(Act::Choose(true));
        }
        if button(ui, "Check again", "system.again", false, true) {
            act = Some(Act::Again);
        }
        ui.weak("Later: Tools > System check...");
    });
    act
}

/// Close the window without a change.
fn close(app: &mut RvoxApp, how: &str) {
    log::info!(target: STEP, "system check: {how}");
    if let Some(l) = app.check.link() {
        l.cancel.cancel();
    }
    app.check.window = None;
    remember(app);
}

/// Put the chosen settings in use.
fn take(app: &mut RvoxApp, which: &[Setting]) {
    let Some(offer) = app.check.window.take().and_then(|w| w.offer) else { return };
    let mut c = system::choices(&app.state.settings);
    let mut words = Vec::new();
    for &s in which {
        if !c.same(s, &offer.choices) {
            words.push(format!("{} {} -> {}", rvox_system::rules::rule(s).name, c.show(s), offer.choices.show(s)));
            c.take(s, &offer.choices);
        }
    }
    log::info!(target: STEP, "system check: settings used: {}", if words.is_empty() { "no change".to_string() } else { words.join("; ") });
    let old = app.state.settings.load_options.clone();
    let limit = app.state.settings.cache_limit_bytes;
    system::apply(&c, &mut app.state.settings);
    app.state.render.quality = c.render_quality.clamp(0.1, 4.0);
    if limit != c.cache_limit {
        // The next load opens the cache with its new size.
        app.state.cache = None;
    }
    use_card_settings(app);
    remember(app);
    let again = old != app.state.settings.load_options && app.state.dataset_path.is_some();
    app.state.info(format!(
        "{} setting(s) of the system check in use.{}",
        words.len(),
        if again { " Load the dataset again to see it with the new load options." } else { "" }
    ));
}

/// The settings that the renderer keeps.
pub(super) fn use_card_settings(app: &mut RvoxApp) {
    let factor = app.state.settings.overlay_factor;
    if let Some(g) = &mut app.gpu {
        g.renderer.set_overlay_min_factor(factor);
    }
}

fn ask_folder(app: &mut RvoxApp, ctx: &egui::Context) {
    if app.check.folder.is_some() || app.tour.is_some() {
        return;
    }
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(rfd::FileDialog::new().set_title("Folder for the volume cache").pick_folder());
        ctx.request_repaint();
    });
    app.check.folder = Some(rx);
}
