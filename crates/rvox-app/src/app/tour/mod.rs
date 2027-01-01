//! Scripted tours: the application driven by real (injected) mouse and keyboard events, on a
//! deterministic clock, with a fake cursor, captions, screenshots and video recording.
//!
//! Entry points used by `app.rs`: [`Tour::from_cli`], [`hook`] (called from
//! `eframe::App::raw_input_hook`, before every frame), [`end_ui`] (last thing in `App::ui`),
//! [`PanelProbe`] (records where the side panels are) and [`note_section`].
//! The script language is in [`script`]; `docs/dev/tour-scripting.md` documents it.

mod actions;
mod capture;
mod motion;
mod overlay;
pub mod script;
mod target;
pub mod watchdog;

use super::{RvoxApp, Tab};
use crate::cli::Cli;
use capture::{DEFAULT_VIDEO_QUALITY, Recorder, Slot};
use egui::{ColorImage, Context, Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use script::{Btn, Cmd, KeyCombo, ModKey, PlaneName, Step, Target, WindowName};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use target::{SidecarEntry, TargetSource, crop_box, reading_order, resolve_point, resolve_rect, sidecar_entries};

/// A tour fails when the window runs without being drawn for this long, and at least this many
/// times. The controls of the script are only there when the window is drawn.
const NOT_DRAWN: std::time::Duration = std::time::Duration::from_secs(20);
const NOT_DRAWN_FRAMES: u32 = 10;

/// Result of the tour, read by `run()` after the window closed.
static OUTCOME: Mutex<Option<Result<(), String>>> = Mutex::new(None);

/// `None` while the tour has not finished; `Some(Err(message))` when a step failed.
pub fn outcome() -> Option<Result<(), String>> {
    OUTCOME.lock().ok().and_then(|o| o.clone())
}

fn set_outcome(r: Result<(), String>) {
    // From here on the program has a short time to end by itself.
    watchdog::ended(r.as_ref().err().map(String::as_str));
    if let Ok(mut o) = OUTCOME.lock()
        && o.is_none()
    {
        *o = Some(r);
    }
}

/// Parse and validate a script file (what `--tour-check` does).
pub fn check_file(path: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    match script::parse_script(&text) {
        Ok(steps) => Ok(steps.len()),
        Err(errors) => Err(errors.iter().map(|e| format!("{}:{e}", path.display())).collect::<Vec<_>>().join("\n")),
    }
}

/// Slug of a section title as used in `region.section.<slug>`.
pub fn section_key(title: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    s.trim_end_matches('-').to_string()
}

/// Called by the side-panel sections: remember the header rectangle and the collapsing-state id.
pub fn note_section(ctx: &Context, title: &str, state_id: egui::Id, header: Rect) {
    let key = section_key(title);
    rvox_ui_help::record_rect(ctx, &format!("region.section.{key}"), header);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("rvox_tour_section", key)), state_id));
}

/// Records the rectangle every top-level panel takes from the window, as `region.*`.
pub struct PanelProbe {
    before: Rect,
}

impl PanelProbe {
    pub fn new(ui: &egui::Ui) -> Self {
        Self { before: ui.available_rect_before_wrap() }
    }
    /// Call right after a panel was shown.
    pub fn note(&mut self, ui: &egui::Ui, id: &str) {
        let after = ui.available_rect_before_wrap();
        if let Some(r) = strip_between(self.before, after) {
            rvox_ui_help::record_rect(ui.ctx(), id, r);
        }
        self.before = after;
    }
    /// The remaining area is the central area.
    pub fn central(&self, ui: &egui::Ui) {
        rvox_ui_help::record_rect(ui.ctx(), "region.central", ui.available_rect_before_wrap());
    }
}

/// The strip a panel cut off the available rectangle, if any.
pub fn strip_between(before: Rect, after: Rect) -> Option<Rect> {
    let eps = 0.5;
    let r = if after.min.y > before.min.y + eps {
        Rect::from_min_max(before.min, pos2(before.max.x, after.min.y))
    } else if after.max.y < before.max.y - eps {
        Rect::from_min_max(pos2(before.min.x, after.max.y), before.max)
    } else if after.min.x > before.min.x + eps {
        Rect::from_min_max(before.min, pos2(after.min.x, before.max.y))
    } else if after.max.x < before.max.x - eps {
        Rect::from_min_max(pos2(after.max.x, before.min.y), before.max)
    } else {
        return None;
    };
    Some(r)
}

// ------------------------------------------------------------------ micro operations

#[derive(Clone, Debug)]
enum Cond {
    Loaded,
    Settled,
    Target(Target),
    Gone(Target),
    Size,
}

impl Cond {
    fn describe(&self) -> String {
        match self {
            Cond::Loaded => "the dataset to finish loading and uploading".into(),
            Cond::Settled => "the image to settle".into(),
            Cond::Target(t) => format!("target {:?} to appear", t.kind),
            Cond::Gone(t) => format!("target {:?} to go away", t.kind),
            Cond::Size => "the window to reach its size".into(),
        }
    }
}

enum Op {
    Move { targets: Vec<Target>, dur: Option<f32>, st: Option<MoveState> },
    Sleep { secs: f32, until: Option<f64> },
    Press(Btn),
    Release(Btn),
    Wheel { notches: f32, dur: f32, st: Option<(f64, f32)> },
    Key(KeyCombo),
    Type { text: Vec<char>, rate: f32, st: Option<(f64, usize)> },
    Hold(ModKey),
    ReleaseMods(Option<ModKey>),
    Wait { cond: Cond, timeout: f32, st: Option<(Instant, u32)> },
    Act(Cmd),
    Shot { name: String, crop: Vec<Target>, pad: f32, cursor: bool, caption: bool, started: bool, t0: Option<Instant> },
    RecordStart { file: PathBuf, fps: Option<f32>, quality: Option<u8> },
    RecordStop,
    Dump(PathBuf),
}

struct MoveState {
    t0: f64,
    start: Pos2,
    dur: f32,
    via: Vec<Pos2>,
}

enum Poll {
    Done,
    Yield,
}

struct Ripple {
    pos: Pos2,
    t0: f64,
    button: PointerButton,
}

struct TitleCard {
    text: String,
    sub: String,
    t0: f64,
    dur: f32,
}

struct Highlight {
    target: Target,
    t0: f64,
    dur: f32,
}

struct PendingShot {
    slot: Slot,
    requested: Option<ShotRequest>,
}

struct ShotRequest {
    crop: Rect,
    targets: Vec<SidecarEntry>,
    texts: Vec<SidecarEntry>,
    window: (f32, f32),
}

fn btn_of(b: Btn) -> PointerButton {
    match b {
        Btn::Left => PointerButton::Primary,
        Btn::Right => PointerButton::Secondary,
        Btn::Middle => PointerButton::Middle,
    }
}

fn btn_index(b: PointerButton) -> usize {
    match b {
        PointerButton::Primary => 0,
        PointerButton::Secondary => 1,
        _ => 2,
    }
}

/// Press or release of a key that is held but is no modifier (`hold l`, `hold space`).
fn held_key(key: egui::Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers }
}

/// Real user input that a running tour must not let through.
fn is_user_input(e: &Event) -> bool {
    matches!(
        e,
        Event::PointerMoved(_)
            | Event::PointerButton { .. }
            | Event::PointerGone
            | Event::MouseMoved(_)
            | Event::MouseWheel { .. }
            | Event::Key { .. }
            | Event::Text(_)
            | Event::Ime(_)
            | Event::Touch { .. }
            | Event::Zoom(_)
            | Event::Rotate(_)
            | Event::Copy
            | Event::Cut
            | Event::Paste(_)
    )
}

// ------------------------------------------------------------------ the tour

pub struct Tour {
    steps: Vec<Step>,
    next: usize,
    out: PathBuf,
    // clock
    time: f64,
    dt: f32,
    frame: u64,
    // window
    want: (f32, f32),
    size_ok: u32,
    size_tries: u32,
    ready: bool,
    screen: Rect,
    // pointer
    pos: Pos2,
    sent_first: bool,
    down: [bool; 3],
    mods: (bool, bool, bool),
    /// The L key is held (`hold l`).
    l_held: bool,
    space_held: bool,
    ripples: Vec<Ripple>,
    ops: VecDeque<Op>,
    cur_line: usize,
    cur_src: String,
    idle_frames: u32,
    /// The script waits for a control to appear (see `repaint`).
    calm: bool,
    // overlay
    caption: String,
    caption_top: bool,
    text_scale: f32,
    title: Option<TitleCard>,
    highlights: Vec<Highlight>,
    hide_cursor: bool,
    hide_caption: bool,
    // discovery
    texts: Arc<Vec<(String, Rect)>>,
    slice_geom: [Option<(Pos2, Pos2)>; 3],
    // capture
    pending_shot: Option<PendingShot>,
    shot_spec: Option<(Vec<Target>, f32)>,
    rec: Option<Recorder>,
    /// `record pause`: no frames go into the recording.
    rec_paused: bool,
    captured_frame: u64,
    keep_every: Option<u64>,
    /// The last frame that the window drew, and the calls of [`Tour::frame`] since then.
    drawn: (Instant, u32),
    finished: bool,
    close_sent: bool,
}

impl Tour {
    /// Build a tour from the command line (`None` without `--tour`). The script was validated by `run()`.
    pub fn from_cli(cli: &Cli) -> Option<Tour> {
        let path = cli.tour.as_ref()?;
        let text = std::fs::read_to_string(path).ok()?;
        let steps = script::parse_script(&text).ok()?;
        let out = cli.tour_out.clone().unwrap_or_else(|| PathBuf::from("tour-out"));
        let _ = std::fs::create_dir_all(&out);
        let want = (1600.0, 900.0);
        Some(Tour {
            steps,
            next: 0,
            out,
            time: 0.0,
            dt: 1.0 / 30.0,
            frame: 0,
            want,
            size_ok: 0,
            size_tries: 0,
            ready: false,
            screen: Rect::from_min_size(Pos2::ZERO, vec2(want.0, want.1)),
            pos: pos2(want.0 / 2.0, want.1 / 2.0),
            sent_first: false,
            down: [false; 3],
            mods: (false, false, false),
            l_held: false,
            space_held: false,
            ripples: Vec::new(),
            ops: VecDeque::new(),
            cur_line: 0,
            cur_src: String::new(),
            idle_frames: 0,
            calm: false,
            caption: String::new(),
            text_scale: 1.0,
            caption_top: false,
            title: None,
            highlights: Vec::new(),
            hide_cursor: false,
            hide_caption: false,
            texts: Arc::new(Vec::new()),
            slice_geom: [None; 3],
            pending_shot: None,
            shot_spec: None,
            rec: None,
            rec_paused: false,
            captured_frame: 0,
            keep_every: cli.tour_frames,
            drawn: (Instant::now(), 0),
            finished: false,
            close_sent: false,
        })
    }

    /// Output folder of the tour (settings of the run live in a sub folder).
    pub fn settings_dir(&self) -> PathBuf {
        self.out.join(".tour-settings")
    }

    fn fail(&mut self, msg: String) {
        let full = if self.cur_line > 0 { format!("tour failed at line {} (`{}`): {msg}", self.cur_line, self.cur_src) } else { format!("tour failed: {msg}") };
        eprintln!("[tour] {full}");
        log::error!("{full}");
        set_outcome(Err(full));
        self.ops.clear();
        self.finished = true;
    }

    fn live<'a>(&'a self, ctx: &'a Context) -> Live<'a> {
        Live { ctx, screen: self.screen, texts: &self.texts, pointer: self.pos, slices: self.slice_geom }
    }

    fn resolve(&self, ctx: &Context, t: &Target) -> Result<Pos2, String> {
        resolve_point(t, &self.live(ctx))
    }

    /// The id of a target that is scrolled out of the side panel: a click there would hit nothing.
    fn out_of_view<'t>(&self, ctx: &Context, t: &'t Target) -> Option<&'t str> {
        let script::TargetKind::Id(id) = &t.kind else { return None };
        let (r, panel) = (rvox_ui_help::rect_of(ctx, id)?, rvox_ui_help::rect_of(ctx, "region.panel.side")?);
        let c = r.center();
        (panel.x_range().contains(c.x) && !panel.y_range().contains(c.y)).then_some(id.as_str())
    }

    fn mods_now(&self) -> Modifiers {
        let (shift, ctrl, alt) = self.mods;
        Modifiers { alt, ctrl, shift, mac_cmd: false, command: ctrl }
    }

    // ---------------------------------------------------------- per frame, before the UI

    fn frame(&mut self, app: &mut RvoxApp, ctx: &Context, raw: &mut egui::RawInput) {
        self.frame += 1;
        watchdog::beat(|| format!("line {} (`{}`)", self.cur_line, self.cur_src));
        self.drawn.1 += 1;
        if !self.finished && self.drawn.1 > NOT_DRAWN_FRAMES && self.drawn.0.elapsed() > NOT_DRAWN {
            self.fail(format!("the window was not drawn for {} s (is the Remote Desktop session disconnected?)", NOT_DRAWN.as_secs()));
        }
        ctx.set_pixels_per_point(1.0);
        raw.events.retain(|e| !is_user_input(e));
        raw.hovered_files.clear();
        raw.dropped_files.clear();
        raw.focused = true;
        self.time += self.dt as f64;
        raw.time = Some(self.time);
        raw.predicted_dt = self.dt;
        if let Some(r) = raw.screen_rect {
            self.screen = Rect::from_min_size(Pos2::ZERO, r.size());
        }
        let mut ev: Vec<Event> = Vec::new();
        if !self.sent_first {
            self.sent_first = true;
            ev.push(Event::PointerMoved(self.pos));
        }
        if let Some(rec) = &mut self.rec {
            rec.drain();
            if let Some(e) = rec.error.clone() {
                self.rec = None;
                self.fail(format!("recording failed: {e}"));
            }
        }
        // Reaching the wanted window size (and pixels_per_point = 1) comes first.
        if !self.ready {
            self.check_size(ctx);
        }
        if self.ready && !self.finished {
            self.slice_geom = slice_geometry(app);
            self.calm = false;
            self.tick(app, ctx, &mut ev);
        }
        self.close_when_finished(ctx);
        if ev.is_empty() { self.idle_frames += 1 } else { self.idle_frames = 0 }
        raw.events.extend(ev);
        self.repaint(ctx);
    }

    /// Close the window in the frame in which the tour failed: nothing says that there will be another
    /// one. (A tour that failed while it waited for a control was left running for hours: the next
    /// frame that it had asked for never came, until something else drew the window again.)
    fn close_when_finished(&mut self, ctx: &Context) {
        if self.finished && !self.close_sent {
            self.close_sent = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Ask for the next frame. A person who waits for a control to appear does not move the
    /// mouse, and the window then draws only now and then. Drawing without a pause would hold
    /// up background work that shares the graphics card with the window.
    fn repaint(&self, ctx: &Context) {
        if self.calm && !self.finished && (self.rec.is_none() || self.rec_paused) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            ctx.request_repaint();
        }
    }

    fn check_size(&mut self, ctx: &Context) {
        let ppp_ok = (ctx.pixels_per_point() - 1.0).abs() < 1e-3;
        let size_ok = (self.screen.width() - self.want.0).abs() < 0.5 && (self.screen.height() - self.want.1).abs() < 0.5;
        if ppp_ok && size_ok {
            self.size_ok += 1;
            if self.size_ok >= 6 {
                self.ready = true;
                self.size_tries = 0;
            }
            return;
        }
        self.size_ok = 0;
        self.size_tries += 1;
        if self.size_tries % 8 == 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(self.want.0, self.want.1)));
        }
        if self.size_tries > 400 {
            let got = self.screen.size();
            self.fail(format!("the window could not be set to {}x{} (it is {}x{}, pixels per point {}); is the screen big enough?", self.want.0, self.want.1, got.x, got.y, ctx.pixels_per_point()));
        }
    }

    fn tick(&mut self, app: &mut RvoxApp, ctx: &Context, ev: &mut Vec<Event>) {
        for _ in 0..10_000 {
            if self.finished {
                return;
            }
            if self.ops.is_empty() {
                match self.next_step() {
                    Some(ops) => self.ops.extend(ops),
                    None => {
                        self.finish(ctx);
                        return;
                    }
                }
                continue;
            }
            let Some(mut op) = self.ops.pop_front() else { return };
            match self.run_op(&mut op, app, ctx, ev) {
                Ok(Poll::Done) => {}
                Ok(Poll::Yield) => {
                    self.ops.push_front(op);
                    return;
                }
                Err(msg) => {
                    self.fail(msg);
                    return;
                }
            }
        }
    }

    fn finish(&mut self, ctx: &Context) {
        if let Some(rec) = self.rec.take() {
            eprintln!("[tour] warning: the script ended while a recording was running; closing it");
            match rec.finish(5000) {
                Ok((n, b)) => eprintln!("[tour] recording closed: {n} frames, {b} bytes"),
                Err(e) => eprintln!("[tour] recording failed: {e}"),
            }
        }
        eprintln!("[tour] finished: {} steps", self.steps.len());
        // A tour that ran to its end while the program logged an error did not pass.
        match rvox_session::error_lines().first() {
            None => set_outcome(Ok(())),
            Some(line) => {
                let why = format!("tour failed: the program logged an error: {line}");
                eprintln!("[tour] {why}");
                set_outcome(Err(why));
            }
        }
        self.finished = true;
        self.close_sent = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn next_step(&mut self) -> Option<Vec<Op>> {
        let step = self.steps.get(self.next)?.clone();
        self.next += 1;
        self.cur_line = step.line;
        self.cur_src = step.source.clone();
        // While recording, the time in the video helps to find a step again.
        let at = self.rec.as_ref().map(|r| format!(" @{:.1}s", r.next_seq as f32 / r.fps)).unwrap_or_default();
        eprintln!("[tour] line {}{at}: {}", step.line, step.source);
        Some(compile(&step.cmd))
    }

    fn emit_move(&mut self, p: Pos2, ev: &mut Vec<Event>) {
        if p != self.pos {
            self.pos = p;
            ev.retain(|e| !matches!(e, Event::PointerMoved(_)));
            ev.push(Event::PointerMoved(p));
        }
    }

    fn run_op(&mut self, op: &mut Op, app: &mut RvoxApp, ctx: &Context, ev: &mut Vec<Event>) -> Result<Poll, String> {
        match op {
            Op::Sleep { secs, until } => {
                if *secs <= 0.0 {
                    return Ok(Poll::Done);
                }
                let u = *until.get_or_insert(self.time + *secs as f64);
                if self.time + 1e-4 >= u { Ok(Poll::Done) } else { Ok(Poll::Yield) }
            }
            Op::Move { targets, dur, st } => {
                if st.is_none() {
                    let mut via = Vec::new();
                    for t in targets.iter() {
                        via.push(self.resolve(ctx, t)?);
                    }
                    let end = *via.last().ok_or("empty move")?;
                    let d = dur.unwrap_or_else(|| motion::default_move_secs((end - self.pos).length()));
                    *st = Some(MoveState { t0: self.time, start: self.pos, dur: d, via });
                }
                let Some(s) = st.as_mut() else { return Ok(Poll::Done) };
                if targets.len() == 1
                    && let Some(id) = self.out_of_view(ctx, &targets[0])
                {
                    if self.time > s.t0 + s.dur as f64 + 3.0 {
                        return Err(format!("target {id:?} is outside the visible part of the side panel"));
                    }
                    rvox_ui_help::scroll_into_view(ctx, id);
                    return Ok(Poll::Yield);
                }
                if targets.len() == 1 && !matches!(targets[0].kind, script::TargetKind::By { .. }) {
                    // A moving target (layout change, animation) is followed. A distance from the
                    // pointer is taken once, at the start of the move.
                    if let Ok(p) = self.resolve(ctx, &targets[0]) {
                        s.via = vec![p];
                    }
                }
                let mut pts = vec![s.start];
                pts.extend(s.via.iter().copied());
                let curve = motion::PathCurve::new(&pts);
                let k = if s.dur <= 0.0 { 1.0 } else { ((self.time - s.t0) / s.dur as f64) as f32 };
                let p = curve.at(motion::ease(k));
                self.emit_move(p, ev);
                if k >= 1.0 { Ok(Poll::Done) } else { Ok(Poll::Yield) }
            }
            Op::Press(b) => {
                let button = btn_of(*b);
                self.down[btn_index(button)] = true;
                ev.push(Event::PointerButton { pos: self.pos, button, pressed: true, modifiers: self.mods_now() });
                self.ripples.push(Ripple { pos: self.pos, t0: self.time, button });
                Ok(Poll::Done)
            }
            Op::Release(b) => {
                let button = btn_of(*b);
                self.down[btn_index(button)] = false;
                ev.push(Event::PointerButton { pos: self.pos, button, pressed: false, modifiers: self.mods_now() });
                Ok(Poll::Done)
            }
            Op::Wheel { notches, dur, st } => {
                // A real wheel sends whole notches (one event each), evenly spread over `dur`.
                let total = notches.abs().round() as i32;
                let (t0, emitted) = st.get_or_insert((self.time, 0.0));
                let k = if *dur <= 0.0 { 1.0 } else { (((self.time - *t0) / *dur as f64) as f32).clamp(0.0, 1.0) };
                let due = (total as f32 * k).floor() as i32 - *emitted as i32;
                for _ in 0..due.max(0) {
                    ev.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: vec2(0.0, notches.signum()),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: self.mods_now(),
                    });
                    *emitted += 1.0;
                }
                if k >= 1.0 && *emitted as i32 >= total { Ok(Poll::Done) } else { Ok(Poll::Yield) }
            }
            Op::Key(c) => {
                let mut m = self.mods_now();
                m.shift |= c.shift;
                m.ctrl |= c.ctrl;
                m.alt |= c.alt;
                m.command |= c.ctrl;
                ev.push(Event::ModifiersChanged(m));
                for pressed in [true, false] {
                    ev.push(Event::Key { key: c.key, physical_key: Some(c.key), pressed, repeat: false, modifiers: m });
                }
                ev.push(Event::ModifiersChanged(self.mods_now()));
                Ok(Poll::Done)
            }
            Op::Type { text, rate, st } => {
                let (t0, done) = st.get_or_insert((self.time, 0));
                let due = (((self.time - *t0) * *rate as f64).floor() as usize + 1).min(text.len());
                if due > *done {
                    let s: String = text[*done..due].iter().collect();
                    ev.push(Event::Text(s));
                    *done = due;
                }
                if *done >= text.len() { Ok(Poll::Done) } else { Ok(Poll::Yield) }
            }
            Op::Hold(m) => {
                match m {
                    ModKey::Shift => self.mods.0 = true,
                    ModKey::Ctrl => self.mods.1 = true,
                    ModKey::Alt => self.mods.2 = true,
                    ModKey::L => {
                        self.l_held = true;
                        ev.push(held_key(egui::Key::L, true, self.mods_now()));
                    }
                    ModKey::Space => {
                        self.space_held = true;
                        ev.push(held_key(egui::Key::Space, true, self.mods_now()));
                    }
                }
                ev.push(Event::ModifiersChanged(self.mods_now()));
                Ok(Poll::Done)
            }
            Op::ReleaseMods(m) => {
                match m {
                    Some(ModKey::Shift) => self.mods.0 = false,
                    Some(ModKey::Ctrl) => self.mods.1 = false,
                    Some(ModKey::Alt) => self.mods.2 = false,
                    Some(ModKey::L | ModKey::Space) => {}
                    None => self.mods = (false, false, false),
                }
                if matches!(m, None | Some(ModKey::L)) && self.l_held {
                    self.l_held = false;
                    ev.push(held_key(egui::Key::L, false, self.mods_now()));
                }
                if matches!(m, None | Some(ModKey::Space)) && self.space_held {
                    self.space_held = false;
                    ev.push(held_key(egui::Key::Space, false, self.mods_now()));
                }
                ev.push(Event::ModifiersChanged(self.mods_now()));
                Ok(Poll::Done)
            }
            Op::Wait { cond, timeout, st } => {
                let (started, ok_frames) = st.get_or_insert((Instant::now(), 0));
                if cond_is(cond, self, app, ctx)? {
                    *ok_frames += 1;
                } else {
                    *ok_frames = 0;
                }
                let need = match cond {
                    Cond::Target(_) => 1,
                    _ => 3,
                };
                if *ok_frames >= need {
                    return Ok(Poll::Done);
                }
                self.calm = matches!(cond, Cond::Target(_));
                if started.elapsed().as_secs_f32() > *timeout {
                    return Err(format!("timed out after {timeout} s waiting for {}", cond.describe()));
                }
                Ok(Poll::Yield)
            }
            Op::Act(cmd) => {
                self.act(cmd, app, ctx)?;
                Ok(Poll::Done)
            }
            Op::Shot { name, crop, pad, cursor, caption, started, t0 } => {
                if !*started {
                    *started = true;
                    *t0 = Some(Instant::now());
                    for t in crop.iter() {
                        resolve_rect(t, &self.live(ctx))?;
                    }
                    self.pending_shot = Some(PendingShot { slot: Arc::default(), requested: None });
                    self.hide_cursor = !*cursor;
                    self.hide_caption = !*caption;
                    // The request is made at the end of this frame (see `end_frame`), with the crop it computes.
                    self.shot_spec = Some((crop.clone(), *pad));
                    return Ok(Poll::Yield);
                }
                let Some(p) = &self.pending_shot else { return Ok(Poll::Done) };
                let img = p.slot.lock().ok().and_then(|s| s.clone());
                if let (Some(img), Some(req)) = (img, &p.requested) {
                    let scale = img.resolution()[0] as f32 / self.screen.width().max(1.0);
                    let frame = capture::crop_frame(&img, req.crop, scale)?;
                    let json = capture::sidecar_json(&format!("{name}.png"), (frame.width, frame.height), req.window, req.crop, &req.targets, &req.texts);
                    let path = capture::save_shot(&self.out, name, &frame, &json)?;
                    eprintln!("[tour]   saved {} ({}x{})", path.display(), frame.width, frame.height);
                    self.pending_shot = None;
                    // The picture is taken from the frame after the request, so the overlay stays hidden until now.
                    self.hide_cursor = false;
                    self.hide_caption = false;
                    return Ok(Poll::Done);
                }
                if t0.is_some_and(|t| t.elapsed().as_secs() > 30) {
                    return Err("the screenshot was not delivered within 30 s".into());
                }
                Ok(Poll::Yield)
            }
            Op::RecordStart { file, fps, quality } => {
                if let Some(f) = fps {
                    self.dt = 1.0 / *f;
                }
                let path = if file.is_absolute() { file.clone() } else { self.out.join(&file) };
                let keep = self.keep_every.map(|n| (n.max(1), self.out.join("frames")));
                let rec = Recorder::start(&path, 1.0 / self.dt, quality.unwrap_or(DEFAULT_VIDEO_QUALITY), keep)?;
                eprintln!("[tour]   recording {} at {} fps", path.display(), 1.0 / self.dt);
                self.rec = Some(rec);
                self.rec_paused = false;
                Ok(Poll::Done)
            }
            Op::RecordStop => {
                let rec = self.rec.take().ok_or("record stop without a running recording")?;
                let path = rec.path.clone();
                let (n, bytes) = rec.finish(10_000)?;
                eprintln!("[tour]   saved {} ({n} frames, {:.1} s, {:.1} MB)", path.display(), n as f32 * self.dt, bytes as f32 / 1e6);
                Ok(Poll::Done)
            }
            Op::Dump(file) => {
                let path = if file.is_absolute() { file.clone() } else { self.out.join(&file) };
                let all = rvox_ui_help::recorded_rects(ctx);
                let targets: Vec<SidecarEntry> = sidecar_entries(&all, self.screen);
                let texts: Vec<(String, Rect)> = self.texts.to_vec();
                let texts: Vec<SidecarEntry> = sidecar_entries(&texts, self.screen);
                let json = capture::sidecar_json("", (self.screen.width() as u32, self.screen.height() as u32), (self.screen.width(), self.screen.height()), self.screen, &targets, &texts);
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                std::fs::write(&path, json).map_err(|e| format!("could not write {}: {e}", path.display()))?;
                eprintln!("[tour]   {} targets and {} texts written to {}", targets.len(), texts.len(), path.display());
                Ok(Poll::Done)
            }
        }
    }

    /// Commands that change the application or the presentation without input events.
    fn act(&mut self, cmd: &Cmd, app: &mut RvoxApp, ctx: &Context) -> Result<(), String> {
        match cmd {
            Cmd::Caption { text, top } => {
                self.caption = text.clone();
                self.caption_top = *top;
            }
            Cmd::TextScale(s) => self.text_scale = *s,
            Cmd::Title { text, sub, dur } => self.title = Some(TitleCard { text: text.clone(), sub: sub.clone(), t0: self.time, dur: *dur }),
            Cmd::Highlight { t, dur, .. } => {
                // Fail early when the target does not exist.
                resolve_rect(t, &self.live(ctx))?;
                self.highlights.push(Highlight { target: t.clone(), t0: self.time, dur: *dur });
            }
            Cmd::Fps(f) => self.dt = 1.0 / *f,
            Cmd::RecordPause => self.rec_paused = true,
            Cmd::RecordResume => self.rec_paused = false,
            Cmd::WindowSize { w, h } => {
                self.want = (*w as f32, *h as f32);
                self.ready = false;
                self.size_ok = 0;
                self.size_tries = 0;
            }
            other => actions::run_action(app, ctx, other)?,
        }
        Ok(())
    }
}

fn cond_is(cond: &Cond, tour: &Tour, app: &RvoxApp, ctx: &Context) -> Result<bool, String> {
    let busy = app.state.is_loading() || app.movie.is_some();
    let gpu_busy = app.upload_fraction().is_some() || (app.shows_volume() && app.state.volume.is_some() && app.gpu.as_ref().is_some_and(|g| !g.renderer.has_volume()));
    let r = match cond {
        Cond::Loaded => {
            if !app.state.is_loading() && app.state.volume.is_none() {
                let why = app.state.error_dialog.clone().or_else(|| app.state.status.as_ref().map(|s| s.text.clone())).unwrap_or_default();
                return Err(format!("the dataset did not load. {why}"));
            }
            app.state.volume.is_some() && !app.state.preview_only && !busy && !gpu_busy
        }
        Cond::Settled => app.state.volume.is_some() && !busy && !gpu_busy && !app.state.is_interacting() && tour.idle_frames >= 4 && !app.state.timeline.playing,
        Cond::Target(t) => resolve_rect(t, &tour.live(ctx)).is_ok(),
        Cond::Gone(t) => resolve_rect(t, &tour.live(ctx)).is_err(),
        Cond::Size => (tour.screen.width() - tour.want.0).abs() < 0.5 && (tour.screen.height() - tour.want.1).abs() < 0.5,
    };
    Ok(r)
}

/// Turn one command into micro operations.
fn compile(cmd: &Cmd) -> Vec<Op> {
    let sleep = |s: f32| Op::Sleep { secs: s, until: None };
    let mv = |t: &Target, dur: Option<f32>| Op::Move { targets: vec![t.clone()], dur, st: None };
    match cmd {
        Cmd::Move { t, dur } => vec![mv(t, *dur), sleep(0.1)],
        Cmd::Click { t, button, count, dur } => {
            let mut v = Vec::new();
            if let Some(t) = t {
                v.push(mv(t, *dur));
                v.push(sleep(0.15));
            }
            for i in 0..*count {
                v.push(Op::Press(*button));
                v.push(sleep(0.07));
                v.push(Op::Release(*button));
                v.push(sleep(if i + 1 < *count { 0.07 } else { 0.15 }));
            }
            v
        }
        Cmd::MouseDown(b) => vec![Op::Press(*b), sleep(0.1)],
        Cmd::MouseUp(b) => vec![Op::Release(*b), sleep(0.1)],
        Cmd::Drag { path, dur, button } => {
            let mut v = vec![mv(&path[0], None), sleep(0.2), Op::Press(*button), sleep(0.12)];
            v.push(Op::Move { targets: path[1..].to_vec(), dur: Some(*dur), st: None });
            v.push(sleep(0.12));
            v.push(Op::Release(*button));
            v.push(sleep(0.15));
            v
        }
        Cmd::Wheel { t, notches, dur } => {
            let mut v = Vec::new();
            if let Some(t) = t {
                v.push(mv(t, None));
                v.push(sleep(0.15));
            }
            v.push(Op::Wheel { notches: *notches, dur: *dur, st: None });
            v.push(sleep(0.15));
            v
        }
        Cmd::Key { combo, count } => {
            let mut v = Vec::new();
            for _ in 0..*count {
                v.push(Op::Key(*combo));
                v.push(sleep(0.1));
            }
            v
        }
        Cmd::Hold(m) => vec![Op::Hold(*m), sleep(0.05)],
        Cmd::Release(m) => vec![Op::ReleaseMods(*m), sleep(0.05)],
        Cmd::Type { text, rate } => vec![Op::Type { text: text.chars().collect(), rate: *rate, st: None }, sleep(0.1)],
        Cmd::Wait(s) | Cmd::Pause(s) => vec![sleep(*s)],
        Cmd::WaitLoaded { timeout } => vec![Op::Wait { cond: Cond::Loaded, timeout: *timeout, st: None }],
        Cmd::WaitSettled { timeout } => vec![Op::Wait { cond: Cond::Settled, timeout: *timeout, st: None }],
        Cmd::WaitTarget { t, timeout } => vec![Op::Wait { cond: Cond::Target(t.clone()), timeout: *timeout, st: None }],
        Cmd::WaitGone { t, timeout } => vec![Op::Wait { cond: Cond::Gone(t.clone()), timeout: *timeout, st: None }],
        Cmd::WaitFrames(n) => vec![Op::Sleep { secs: *n as f32 * 0.0334, until: None }],
        Cmd::WindowSize { .. } => vec![Op::Act(cmd.clone()), Op::Wait { cond: Cond::Size, timeout: 20.0, st: None }],
        Cmd::Menu(name) => {
            let id = format!("region.menu.{}", name.to_ascii_lowercase());
            let t = Target { kind: script::TargetKind::Id(id), rel: None };
            vec![mv(&t, None), sleep(0.15), Op::Press(Btn::Left), sleep(0.07), Op::Release(Btn::Left), sleep(0.3)]
        }
        Cmd::CloseMenu => vec![Op::Key(KeyCombo { key: egui::Key::Escape, shift: false, ctrl: false, alt: false }), sleep(0.2)],
        Cmd::Highlight { dur, wait, .. } => {
            let mut v = vec![Op::Act(cmd.clone())];
            if *wait {
                v.push(sleep(*dur));
            }
            v
        }
        Cmd::Title { dur, .. } => vec![Op::Act(cmd.clone()), sleep(*dur)],
        Cmd::Shot { name, crop, pad, cursor, caption } => vec![Op::Shot { name: name.clone(), crop: crop.clone(), pad: *pad, cursor: *cursor, caption: *caption, started: false, t0: None }],
        Cmd::RecordStart { file, fps, quality } => vec![Op::RecordStart { file: file.clone(), fps: *fps, quality: *quality }],
        Cmd::RecordStop => vec![Op::RecordStop],
        Cmd::DumpTargets(f) => vec![Op::Dump(f.clone())],
        Cmd::Show(w) => vec![Op::Act(cmd.clone()), sleep(if matches!(w, WindowName::Diagnostics) { 0.5 } else { 0.2 })],
        // Everything else is an instant state change followed by a short pause so that the change is shown.
        other => vec![Op::Act(other.clone()), sleep(0.1)],
    }
}

// ------------------------------------------------------------------ live target source

struct Live<'a> {
    ctx: &'a Context,
    screen: Rect,
    texts: &'a [(String, Rect)],
    pointer: Pos2,
    slices: [Option<(Pos2, Pos2)>; 3],
}

fn plane_slot(p: PlaneName) -> usize {
    match p {
        PlaneName::Xy => 0,
        PlaneName::Xz => 1,
        PlaneName::Yz => 2,
    }
}

impl TargetSource for Live<'_> {
    fn screen(&self) -> Rect {
        self.screen
    }
    fn rect_of(&self, id: &str) -> Option<Rect> {
        rvox_ui_help::rect_of(self.ctx, id)
    }
    fn pointer(&self) -> Pos2 {
        self.pointer
    }
    fn texts(&self) -> &[(String, Rect)] {
        self.texts
    }
    fn slice_point(&self, plane: PlaneName, u: f32, v: f32) -> Result<Pos2, String> {
        let (a, b) = self.slices[plane_slot(plane)].ok_or_else(|| format!("the {} slice pane is not shown (use `tab slice` and `plane {}` or `plane ortho`, then wait a frame)", plane.id().to_uppercase(), plane.id()))?;
        Ok(target::lerp_corners(a, b, u, v))
    }
}

/// Screen positions of the top-left and bottom-right corner of each slice image, if its viewer is shown.
fn slice_geometry(app: &RvoxApp) -> [Option<(Pos2, Pos2)>; 3] {
    let mut out = [None; 3];
    if !app.shows_slices() {
        return out;
    }
    let Some(v) = &app.state.volume else { return out };
    let corners = |viewer: &rvox_ui_slice::SliceViewer, axis: rvox_proc::Axis| {
        let (w, h) = rvox_proc::slice_dims(v, axis);
        let a = viewer.to_screen(rvox_ui_slice::SlicePoint::new(0.0, 0.0))?;
        let b = viewer.to_screen(rvox_ui_slice::SlicePoint::new(w as f32, h as f32))?;
        Some((a, b))
    };
    if app.slice.is_ortho() {
        for axis in crate::slicetab::ORTHO_PANES {
            let slot = crate::slicetab::axis_slot(axis);
            out[plane_slot(actions::plane_of(axis))] = corners(&app.slice.ortho_viewers[slot], axis);
        }
    } else {
        out[plane_slot(actions::plane_of(app.slice.plane))] = corners(&app.slice.viewer, app.slice.plane);
    }
    out
}

// ------------------------------------------------------------------ the end of each frame

/// Every text drawn this frame (inside its clip rectangle), as `(text, rectangle)`.
pub fn scan_texts(ctx: &Context) -> Vec<(String, Rect)> {
    fn visit(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                let text = t.galley.text();
                if text.trim().is_empty() {
                    return;
                }
                let r = Rect::from_min_size(t.pos + t.galley.rect.min.to_vec2(), t.galley.rect.size()).intersect(clip);
                if r.width() > 0.5 && r.height() > 0.5 {
                    out.push((text.trim().to_string(), r));
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| visit(s, clip, out)),
            _ => {}
        }
    }
    let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    let mut out = Vec::new();
    ctx.graphics(|g| {
        for l in layers {
            if let Some(list) = g.get(l) {
                for cs in list.all_entries() {
                    visit(&cs.shape, cs.clip_rect, &mut out);
                }
            }
        }
    });
    reading_order(&mut out);
    out
}

impl Tour {
    fn end_frame(&mut self, app: &mut RvoxApp, ctx: &Context) {
        if ctx.will_discard() {
            return;
        }
        self.drawn = (Instant::now(), 0);
        self.texts = Arc::new(scan_texts(ctx));
        self.record_regions(app, ctx);
        let screen = self.screen;
        let p = overlay::painter(ctx);
        // Highlights, then the caption, the title and the cursor on top.
        self.highlights.retain(|h| self.time - h.t0 <= h.dur as f64);
        for h in &self.highlights {
            if let Ok(r) = resolve_rect(&h.target, &Live { ctx, screen, texts: &self.texts, pointer: self.pos, slices: self.slice_geom }) {
                overlay::paint_highlight(&p, r, (self.time - h.t0) as f32, h.dur);
            }
        }
        if !self.hide_caption {
            overlay::paint_caption(&p, screen, &self.caption, self.caption_top, self.text_scale);
        }
        if let Some(t) = &self.title {
            let age = (self.time - t.t0) as f32;
            if age > t.dur {
                self.title = None;
            } else {
                let k = (age / 0.35).min(((t.dur - age) / 0.35).max(0.0)).min(1.0);
                overlay::paint_title(&p, screen, &t.text, &t.sub, k, self.text_scale);
            }
        }
        self.ripples.retain(|r| self.time - r.t0 < 0.5);
        if !self.hide_cursor {
            for r in &self.ripples {
                overlay::paint_ripple(&p, r.pos, (self.time - r.t0) as f32, r.button);
            }
            overlay::paint_cursor(&p, self.pos, self.down.iter().any(|d| *d));
        }
        self.request_captures(ctx);
        // Also after the end: the window closes in a frame.
        self.repaint(ctx);
    }

    /// Regions the application does not record itself: windows, menu buttons, tab buttons, panes.
    fn record_regions(&mut self, app: &RvoxApp, ctx: &Context) {
        let rec = |id: &str, r: Rect| rvox_ui_help::record_rect(ctx, id, r);
        rec("region.window", self.screen);
        for (id, title) in [
            ("export", "Export"),
            ("diagnostics", "Diagnostics"),
            ("log", "Log"),
            ("about", "About RVox"),
            ("help", "Mouse controls"),
            ("export-done", "Export finished"),
            ("error", "Something went wrong"),
            ("crop-save", "crop_save"),
            ("crop-done", "crop_done"),
            ("load-options", "Load options"),
            ("system-check", "rvox system check"),
            ("propose", rvox_ui_analysis::PROPOSE_TITLE),
        ] {
            // egui makes the id of a window from the text of its title atoms; the crop windows set
            // their own id.
            let by_title = egui::Id::unique(egui::IntoAtoms::into_atoms(title).text());
            if let Some(r) = ctx.memory(|m| m.area_rect(by_title).or_else(|| m.area_rect(egui::Id::unique(title)))) {
                rec(&format!("region.window.{id}"), r);
            }
        }
        // The tooltip that is open now (all tooltip layers together).
        let tip = ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Tooltip).filter_map(|l| m.area_rect(l.id)).reduce(|a, b| a.union(b)));
        if let Some(r) = tip.filter(|r| r.width() > 2.0) {
            rec("region.tooltip", r);
        }
        let in_rect = |region: &str, text: &str| -> Option<Rect> {
            let area = rvox_ui_help::rect_of(ctx, region)?;
            self.texts.iter().find(|(s, r)| s == text && area.contains(r.center())).map(|(_, r)| *r)
        };
        for name in ["File", "View", "Tools", "Help"] {
            if let Some(r) = in_rect("region.menu", name) {
                rec(&format!("region.menu.{}", name.to_ascii_lowercase()), r.expand2(vec2(8.0, 3.0)));
            }
        }
        for (id, label) in [("3d", "3D view"), ("slice", "Slices"), ("analysis", "Analysis")] {
            if let Some(r) = in_rect("region.tabs", label) {
                rec(&format!("region.tab.{id}"), r.expand2(vec2(14.0, 3.0)));
            }
        }
        if let Some(c) = rvox_ui_help::rect_of(ctx, "region.central") {
            use crate::app::analysis::Picture;
            let picture = match app.tab {
                Tab::View3d => Some(Picture::Volume),
                Tab::Slice => Some(Picture::Slices),
                Tab::Analysis => (!app.analysis.on_start_page()).then(|| app.analysis.picture()),
            };
            match picture {
                None => rec("region.start-page", c),
                Some(Picture::Table) => rec("region.datasets", c),
                Some(Picture::Plot) => rec("region.compare", c),
                Some(Picture::Volume) => rec("region.viewport", c),
                Some(Picture::Slices) => {
                    rec("region.slice", c);
                    if let Some(v) = &app.state.volume {
                        if app.slice.is_ortho() {
                            let sp = v.spacing_um();
                            let d = v.dims();
                            let phys = [d.x as f64 * sp[0], d.y as f64 * sp[1], d.z as f64 * sp[2]];
                            let rects = crate::slicetab::ortho_layout(c.size(), phys, 4.0);
                            for (i, axis) in crate::slicetab::ORTHO_PANES.into_iter().enumerate() {
                                let r = rects[i].translate(c.min.to_vec2());
                                rec(&format!("region.slice.{}", actions::plane_of(axis).id()), Rect::from_min_max(pos2(r.min.x, r.min.y), pos2(r.max.x, r.max.y)));
                            }
                            let r = rects[3].translate(c.min.to_vec2());
                            rec("region.slice.readout", r);
                        } else {
                            rec(&format!("region.slice.{}", actions::plane_of(app.slice.plane).id()), c);
                        }
                    }
                }
            }
        }
    }

    fn request_captures(&mut self, ctx: &Context) {
        if self.captured_frame == self.frame {
            return;
        }
        self.captured_frame = self.frame;
        if let Some(p) = &mut self.pending_shot
            && p.requested.is_none()
            && let Some((crop_targets, pad)) = self.shot_spec.take()
        {
            let live = Live { ctx, screen: self.screen, texts: &self.texts, pointer: self.pos, slices: self.slice_geom };
            let mut rects = Vec::new();
            for t in &crop_targets {
                match resolve_rect(t, &live) {
                    Ok(r) => rects.push(r),
                    Err(e) => {
                        // Reported by the runner on the next visit; fall back to the whole window.
                        log::warn!("crop target: {e}");
                    }
                }
            }
            let crop = crop_box(&rects, pad, self.screen);
            let all = rvox_ui_help::recorded_rects(ctx);
            let targets = sidecar_entries(&all, crop);
            let texts = sidecar_entries(&self.texts, crop);
            p.requested = Some(ShotRequest { crop, targets, texts, window: (self.screen.width(), self.screen.height()) });
            let slot = p.slot.clone();
            let c = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img: Arc<ColorImage>| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(img);
                }
                c.request_repaint();
            })));
        }
        if let Some(rec) = &mut self.rec
            && !self.rec_paused
        {
            if rec.in_flight() > 12 {
                return;
            }
            let (seq, inbox) = rec.sender();
            rec.next_seq += 1;
            let c = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img: Arc<ColorImage>| {
                if let Ok(mut m) = inbox.lock() {
                    m.insert(seq, img);
                }
                c.request_repaint();
            })));
        }
    }
}

/// `raw_input_hook` of the application.
pub fn hook(app: &mut RvoxApp, ctx: &Context, raw: &mut egui::RawInput) {
    let Some(mut t) = app.tour.take() else { return };
    t.frame(app, ctx, raw);
    if t.close_sent {
        app.exit_guard.approve();
    }
    app.tour = Some(t);
}

/// Last call of `App::ui`.
pub fn end_ui(app: &mut RvoxApp, ctx: &Context) {
    let Some(mut t) = app.tour.take() else { return };
    t.end_frame(app, ctx);
    app.tour = Some(t);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tour_that_fails_closes_the_window_in_the_same_frame() {
        use clap::Parser;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("a.tour");
        std::fs::write(&script, "wait target text:\"never there\"\n").unwrap();
        let cli = Cli::parse_from(["rvox", "--tour", script.to_str().unwrap(), "--tour-out", dir.path().to_str().unwrap()]);
        assert_eq!(cli.tour_timeout, watchdog::DEFAULT_TIMEOUT);
        let mut tour = Tour::from_cli(&cli).unwrap();
        let ctx = Context::default();
        let commands = |tour: &mut Tour| {
            // As the window calls it: before the pass of the frame.
            tour.close_when_finished(&ctx);
            let mut out = ctx.run_ui(Default::default(), |_| {});
            out.textures_delta.clear();
            out.viewport_output.values().flat_map(|v| v.commands.clone()).filter(|c| *c == egui::ViewportCommand::Close).count()
        };
        assert_eq!(commands(&mut tour), 0);
        // What the frame of a failed wait leaves behind. (`fail` itself would set the outcome of the
        // whole test program.)
        tour.calm = true;
        tour.finished = true;
        assert_eq!(commands(&mut tour), 1);
        assert_eq!(commands(&mut tour), 0, "once");
    }

    #[test]
    fn section_keys() {
        assert_eq!(section_key("Crop region"), "crop-region");
        assert_eq!(section_key("Slice view"), "slice-view");
        assert_eq!(section_key("  Odd -- name! "), "odd-name");
    }

    #[test]
    fn panel_strips() {
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        let full = r(0.0, 0.0, 1000.0, 800.0);
        assert_eq!(strip_between(full, r(0.0, 30.0, 1000.0, 800.0)), Some(r(0.0, 0.0, 1000.0, 30.0)), "top panel");
        assert_eq!(strip_between(full, r(0.0, 0.0, 1000.0, 770.0)), Some(r(0.0, 770.0, 1000.0, 800.0)), "bottom panel");
        assert_eq!(strip_between(full, r(0.0, 0.0, 640.0, 800.0)), Some(r(640.0, 0.0, 1000.0, 800.0)), "right panel");
        assert_eq!(strip_between(full, r(200.0, 0.0, 1000.0, 800.0)), Some(r(0.0, 0.0, 200.0, 800.0)), "left panel");
        assert_eq!(strip_between(full, full), None, "no panel");
    }

    #[test]
    fn live_source_resolves_ids_recorded_on_a_bare_context() {
        let ctx = Context::default();
        let r = Rect::from_min_size(pos2(100.0, 200.0), vec2(80.0, 20.0));
        rvox_ui_help::record_rect(&ctx, "render.mode", r);
        rvox_ui_help::record_rect(&ctx, "region.viewport", Rect::from_min_size(pos2(0.0, 50.0), vec2(1000.0, 600.0)));
        let texts = vec![("Line".to_string(), Rect::from_min_size(pos2(10.0, 10.0), vec2(30.0, 14.0)))];
        let live = Live { ctx: &ctx, screen: Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0)), texts: &texts, pointer: Pos2::ZERO, slices: [Some((pos2(100.0, 100.0), pos2(300.0, 200.0))), None, None] };
        let p = |s: &str| resolve_point(&Target::parse(s).unwrap(), &live);
        assert_eq!(p("render.mode"), Ok(pos2(140.0, 210.0)));
        assert_eq!(p("region.viewport@0.5,0.5"), Ok(pos2(500.0, 350.0)));
        assert_eq!(p("text:Line"), Ok(pos2(25.0, 17.0)));
        assert_eq!(p("slice.xy:0.5,0.5"), Ok(pos2(200.0, 150.0)));
        assert!(p("slice.xz:0.5,0.5").unwrap_err().contains("not shown"));
        assert!(p("no.such").unwrap_err().contains("dump-targets"));
    }

    #[test]
    fn real_input_is_recognised() {
        assert!(is_user_input(&Event::PointerMoved(pos2(1.0, 1.0))));
        assert!(is_user_input(&Event::Text("a".into())));
        assert!(is_user_input(&Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }));
        assert!(!is_user_input(&Event::WindowFocused(true)));
    }

    #[test]
    fn check_file_reports_line_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.tour");
        std::fs::write(&p, "wait 1\nbogus\n").unwrap();
        let e = check_file(&p).unwrap_err();
        assert!(e.contains(":line 2:"), "{e}");
        std::fs::write(&p, "wait 1\nshot a\n").unwrap();
        assert_eq!(check_file(&p), Ok(2));
        assert!(check_file(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn compile_drag_is_press_move_release() {
        let steps = script::parse_script("drag px:10,10 px:100,100 dur=1").unwrap();
        let ops = compile(&steps[0].cmd);
        let names: Vec<&str> = ops
            .iter()
            .map(|o| match o {
                Op::Move { .. } => "move",
                Op::Sleep { .. } => "sleep",
                Op::Press(_) => "press",
                Op::Release(_) => "release",
                _ => "other",
            })
            .collect();
        assert_eq!(names, ["move", "sleep", "press", "sleep", "move", "sleep", "release", "sleep"]);
    }
}
