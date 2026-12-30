//! The tour script language: a line based text format, parsed into typed [`Step`]s.
//!
//! The parser knows nothing about the application; it only checks the shape of every line
//! (command name, argument count and types) so that `rvox --tour-check` can validate a script
//! without opening a window. See `docs/dev/tour-scripting.md` for the reference.

use rvox_core::{ClipBox, Lighting, RenderMode, Sampling};
use std::fmt;
use std::path::PathBuf;

/// A parse error with the 1-based line number it was found on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

type PResult<T> = Result<T, String>;

// ------------------------------------------------------------------ tokens

/// One whitespace separated word; `"..."` protects spaces (also inside a word: `text:"Add keyframe"`).
fn tokenize(line: &str) -> PResult<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' => quoted = false,
                '\\' => match chars.next() {
                    Some('n') => cur.push('\n'),
                    Some('t') => cur.push('\t'),
                    Some(o @ ('"' | '\\')) => cur.push(o),
                    Some(o) => {
                        cur.push('\\');
                        cur.push(o);
                    }
                    None => return Err("a backslash at the end of the line".into()),
                },
                _ => cur.push(c),
            }
        } else if c == '"' {
            quoted = true;
            in_word = true;
        } else if c == '#' && !in_word && (out.is_empty() || chars.peek().is_none_or(|n| n.is_whitespace())) {
            // A comment: `#` at the start of the line, or `# ` after a command. `#102030` is a colour.
            break;
        } else if c.is_whitespace() {
            if in_word {
                out.push(std::mem::take(&mut cur));
                in_word = false;
            }
        } else {
            cur.push(c);
            in_word = true;
        }
    }
    if quoted {
        return Err("a quote is not closed".into());
    }
    if in_word {
        out.push(cur);
    }
    Ok(out)
}

/// Every `name=` option of every command. A word with another `=` in it is plain text.
const OPTION_NAMES: &[&str] = &[
    "dur", "button", "count", "rate", "timeout", "step", "cache", "wand-tolerance", "wand-smoothing", "eight-connected", "side", "timeline", "bbox", "axes", "scale-bar", "sub", "wait", "crop", "pad", "cursor", "caption", "fps", "quality", "noise", "pos",
];

/// Positional words and `key=value` options of one command line.
struct Args {
    pos: Vec<String>,
    opts: Vec<(String, String, bool)>,
    next: usize,
}

impl Args {
    fn new(tokens: &[String]) -> Self {
        let mut pos = Vec::new();
        let mut opts = Vec::new();
        for t in tokens {
            match t.split_once('=') {
                Some((k, v)) if OPTION_NAMES.contains(&k) => opts.push((k.to_string(), v.to_string(), false)),
                _ => pos.push(t.clone()),
            }
        }
        Self { pos, opts, next: 0 }
    }
    fn peek(&self) -> Option<&str> {
        self.pos.get(self.next).map(String::as_str)
    }
    fn word(&mut self, what: &str) -> PResult<String> {
        let w = self.pos.get(self.next).cloned().ok_or_else(|| format!("missing {what}"))?;
        self.next += 1;
        Ok(w)
    }
    fn maybe_word(&mut self) -> Option<String> {
        let w = self.pos.get(self.next).cloned()?;
        self.next += 1;
        Some(w)
    }
    fn number(&mut self, what: &str) -> PResult<f32> {
        let w = self.word(what)?;
        num(&w, what)
    }
    fn maybe_number(&mut self, what: &str) -> PResult<Option<f32>> {
        match self.peek() {
            Some(w) if looks_numeric(w) => {
                let w = self.word(what)?;
                Ok(Some(num(&w, what)?))
            }
            _ => Ok(None),
        }
    }
    fn target(&mut self) -> PResult<Target> {
        let w = self.word("target")?;
        Target::parse(&w)
    }
    fn opt(&mut self, key: &str) -> Option<String> {
        for o in &mut self.opts {
            if o.0 == key {
                o.2 = true;
                return Some(o.1.clone());
            }
        }
        None
    }
    fn opt_secs(&mut self, key: &str) -> PResult<Option<f32>> {
        match self.opt(key) {
            Some(v) => Ok(Some(secs(&v, key)?)),
            None => Ok(None),
        }
    }
    fn opt_num(&mut self, key: &str) -> PResult<Option<f32>> {
        match self.opt(key) {
            Some(v) => Ok(Some(num(&v, key)?)),
            None => Ok(None),
        }
    }
    fn opt_onoff(&mut self, key: &str) -> PResult<Option<bool>> {
        match self.opt(key) {
            Some(v) => Ok(Some(onoff(&v, key)?)),
            None => Ok(None),
        }
    }
    /// Fail on anything not consumed.
    fn done(&self) -> PResult<()> {
        if let Some(extra) = self.pos.get(self.next) {
            let hint = if self.pos.iter().any(|p| p.starts_with("text:") || p.starts_with("text[")) { " (a text target that contains spaces needs quotes: text:\"Magic wand\")" } else { "" };
            return Err(format!("unexpected extra argument {extra:?}{hint}"));
        }
        if let Some(o) = self.opts.iter().find(|o| !o.2) {
            return Err(format!("unknown option {}= for this command", o.0));
        }
        Ok(())
    }
}

fn looks_numeric(w: &str) -> bool {
    w.parse::<f32>().is_ok()
}

fn num(w: &str, what: &str) -> PResult<f32> {
    match w.trim().parse::<f32>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(format!("{what} must be a number, got {w:?}")),
    }
}

fn secs(w: &str, what: &str) -> PResult<f32> {
    let t = w.trim().trim_end_matches('s');
    match t.parse::<f32>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Ok(v),
        _ => Err(format!("{what} must be a time in seconds (like 1.5 or 1.5s), got {w:?}")),
    }
}

fn uint(w: &str, what: &str) -> PResult<u32> {
    w.trim().parse::<u32>().map_err(|_| format!("{what} must be a whole number, got {w:?}"))
}

fn onoff(w: &str, what: &str) -> PResult<bool> {
    match w.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => Err(format!("{what} must be on or off, got {w:?}")),
    }
}

fn one_of<T: Copy>(w: &str, what: &str, table: &[(&str, T)]) -> PResult<T> {
    let lw = w.to_ascii_lowercase();
    table.iter().find(|(n, _)| *n == lw).map(|(_, v)| *v).ok_or_else(|| format!("unknown {what} {w:?} (use {})", table.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")))
}

// ----------------------------------------------------------------- targets

/// Which slice pane a slice position refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneName {
    Xy,
    Xz,
    Yz,
}

impl PlaneName {
    pub fn id(self) -> &'static str {
        match self {
            PlaneName::Xy => "xy",
            PlaneName::Xz => "xz",
            PlaneName::Yz => "yz",
        }
    }
}

/// Something on the screen a script can point at.
#[derive(Clone, Debug, PartialEq)]
pub enum TargetKind {
    /// A help-topic id or a `region.*` id recorded by the application.
    Id(String),
    /// Visible text, `n`-th match (1-based) in reading order.
    Text { text: String, nth: usize },
    /// Position on a slice image, normalised 0..1 of the whole image.
    Slice { plane: PlaneName, u: f32, v: f32 },
    /// Fractions of the window.
    Window { fx: f32, fy: f32 },
    /// Window pixels.
    Pixels { x: f32, y: f32 },
    /// This far from where the pointer is when the move starts.
    By { dx: f32, dy: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub kind: TargetKind,
    /// Position inside the target's rectangle as fractions (default centre). Not used by slice / window / pixel targets.
    pub rel: Option<(f32, f32)>,
}

fn pair(s: &str, what: &str) -> PResult<(f32, f32)> {
    let (a, b) = s.split_once(',').ok_or_else(|| format!("{what} must look like 0.5,0.5, got {s:?}"))?;
    Ok((num(a, what)?, num(b, what)?))
}

impl Target {
    pub fn parse(tok: &str) -> PResult<Target> {
        if let Some(t) = tok.strip_prefix("text:") {
            return Self::text(t, 1);
        }
        if let Some(rest) = tok.strip_prefix("text[") {
            let (n, t) = rest.split_once("]:").ok_or_else(|| format!("bad text target {tok:?}; use text[2]:\"Label\""))?;
            let nth = uint(n, "text index")? as usize;
            if nth == 0 {
                return Err("the text index starts at 1".into());
            }
            return Self::text(t, nth);
        }
        for (prefix, plane) in [("slice.xy:", PlaneName::Xy), ("slice.xz:", PlaneName::Xz), ("slice.yz:", PlaneName::Yz)] {
            if let Some(p) = tok.strip_prefix(prefix) {
                let (u, v) = pair(p, "slice position")?;
                return Ok(Target { kind: TargetKind::Slice { plane, u, v }, rel: None });
            }
        }
        if let Some(p) = tok.strip_prefix("win:") {
            let (fx, fy) = pair(p, "window position")?;
            return Ok(Target { kind: TargetKind::Window { fx, fy }, rel: None });
        }
        if let Some(p) = tok.strip_prefix("by:") {
            let (dx, dy) = pair(p, "distance in pixels")?;
            return Ok(Target { kind: TargetKind::By { dx, dy }, rel: None });
        }
        if let Some(p) = tok.strip_prefix("px:") {
            let (x, y) = pair(p, "pixel position")?;
            return Ok(Target { kind: TargetKind::Pixels { x, y }, rel: None });
        }
        let (id, rel) = match tok.split_once('@') {
            Some((id, r)) => (id, Some(pair(r, "relative position")?)),
            None => (tok, None),
        };
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_')) {
            return Err(format!("{tok:?} is not a target: use a topic id (render.mode), text:\"Label\", slice.xy:0.5,0.5, win:0.5,0.5, by:40,-20 or px:100,200"));
        }
        Ok(Target { kind: TargetKind::Id(id.to_string()), rel })
    }

    fn text(t: &str, nth: usize) -> PResult<Target> {
        let (text, rel) = match t.rsplit_once('@') {
            Some((a, r)) if pair(r, "relative position").is_ok() => (a, Some(pair(r, "relative position")?)),
            _ => (t, None),
        };
        if text.is_empty() {
            return Err("text target without text".into());
        }
        Ok(Target { kind: TargetKind::Text { text: text.to_string(), nth }, rel })
    }
}

// ------------------------------------------------------------------ commands

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Btn {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModKey {
    Shift,
    Ctrl,
    Alt,
    /// The L key: held during a left drag, it moves the light in the 3-D view.
    L,
    /// The space bar: held while a tool is on, the mouse moves the view.
    Space,
}

/// A key with the modifiers held while it is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyCombo {
    pub key: egui::Key,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

pub fn parse_key_combo(s: &str) -> PResult<KeyCombo> {
    let mut c = KeyCombo { key: egui::Key::Enter, shift: false, ctrl: false, alt: false };
    let parts: Vec<&str> = s.split('+').collect();
    let (last, mods) = parts.split_last().ok_or("empty key")?;
    for m in mods {
        match m.to_ascii_lowercase().as_str() {
            "shift" => c.shift = true,
            "ctrl" | "control" | "cmd" | "command" => c.ctrl = true,
            "alt" => c.alt = true,
            other => return Err(format!("unknown modifier {other:?} in key {s:?} (shift, ctrl, alt)")),
        }
    }
    let alias = match last.to_ascii_lowercase().as_str() {
        "esc" => "Escape",
        "return" => "Enter",
        "del" => "Delete",
        "pgup" | "pageup" => "PageUp",
        "pgdn" | "pagedown" => "PageDown",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "space" => "Space",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "enter" => "Enter",
        _ => last,
    };
    let key = egui::Key::from_name(alias).or_else(|| egui::Key::from_name(&alias.to_ascii_uppercase())).ok_or_else(|| format!("unknown key {last:?}"))?;
    c.key = key;
    Ok(c)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabName {
    View3d,
    Slice,
    Analysis,
    /// The Analysis tab with the step "All scans".
    Datasets,
    /// The Analysis tab with the step Compare.
    Compare,
}

/// A step of the Analysis tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepName {
    Mask,
    Train,
    Check,
    Count,
    Review,
    Compare,
    Scans,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneSel {
    Xy,
    Xz,
    Yz,
    Ortho,
}

/// A slice index: absolute, a fraction of the stack, or the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IndexSpec {
    Abs(u32),
    Frac(f32),
}

pub fn parse_index(w: &str) -> PResult<IndexSpec> {
    if w == "mid" || w == "middle" {
        return Ok(IndexSpec::Frac(0.5));
    }
    if let Some(p) = w.strip_suffix('%') {
        let v = num(p, "percentage")?;
        return Ok(IndexSpec::Frac((v / 100.0).clamp(0.0, 1.0)));
    }
    Ok(IndexSpec::Abs(uint(w, "slice index")?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolName {
    Pointer,
    Line,
    Freehand,
    Polygon,
    Wand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CuttingPlane {
    Off,
    On,
    FromView,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraOp {
    View(rvox_camera::StandardView),
    Fit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecorderOp {
    AddKeyframe,
    Turntable(f32),
    Clear,
    Play,
    Stop,
    Time(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowName {
    Export,
    ExportMovie,
    Diagnostics,
    SystemCheck,
    LoadOptions,
    Log,
    Help,
    About,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    // input
    Move { t: Target, dur: Option<f32> },
    Click { t: Option<Target>, button: Btn, count: u8, dur: Option<f32> },
    MouseDown(Btn),
    MouseUp(Btn),
    Drag { path: Vec<Target>, dur: f32, button: Btn },
    Wheel { t: Option<Target>, notches: f32, dur: f32 },
    Key { combo: KeyCombo, count: u32 },
    Hold(ModKey),
    Release(Option<ModKey>),
    Type { text: String, rate: f32 },
    // waits
    Wait(f32),
    WaitLoaded { timeout: f32 },
    WaitSettled { timeout: f32 },
    WaitTarget { t: Target, timeout: f32 },
    /// Wait until the target is not on the screen.
    WaitGone { t: Target, timeout: f32 },
    WaitFrames(u32),
    // state actions
    WindowSize { w: u32, h: u32 },
    Open(PathBuf),
    /// `noise`: grey values that are added or taken away at most.
    Phantom { size: u32, noise: u8 },
    LoadOptions { step: Option<Option<u32>>, cache: Option<bool> },
    Reload,
    /// Stop the program with a panic, to test the run log and the message at the next start.
    Crash,
    Tab(TabName),
    /// Open a step of the Analysis tab.
    Step(StepName),
    /// The picture of the open step: slices (true) or 3D.
    Picture(bool),
    Plane(PlaneSel),
    Slice { plane: PlaneName, index: IndexSpec },
    Crosshair { x: IndexSpec, y: IndexSpec, z: IndexSpec },
    Tool(ToolName),
    ToolOption { tolerance: Option<u32>, eight: Option<bool>, smoothing: Option<u32> },
    ListView { by_label: bool },
    Label(String),
    ClearMeasurements,
    RenderMode(RenderMode),
    Quality(f32),
    Sampling(Sampling),
    IntensityWindow(Option<[f32; 2]>),
    Preset(String),
    Opacity(f32),
    Lighting(bool),
    /// Direction of the light in degrees as seen on screen, and its brightness.
    Light { azimuth: f32, elevation: f32, intensity: Option<f32> },
    Background { top: [f32; 3], bottom: [f32; 3] },
    ClipBox(ClipBox),
    ClipReset,
    CuttingPlane(CuttingPlane),
    Camera(CameraOp),
    Orbit { yaw: f32, pitch: f32 },
    Zoom(f32),
    Projection(rvox_core::Projection),
    Overlays { bbox: Option<bool>, axes: Option<bool>, scale_bar: Option<bool> },
    Section { name: String, open: bool },
    /// Open or close the fold Advanced of a section, or another fold by its id.
    Fold { key: String, open: bool },
    Menu(String),
    CloseMenu,
    Show(WindowName),
    CloseWindows,
    Recorder(RecorderOp),
    // presentation
    /// `top`: at the top of the window instead of the bottom.
    Caption { text: String, top: bool },
    /// Size factor for captions and title cards (1 = normal).
    TextScale(f32),
    /// Show or hide the side panel and the flight recorder panel (View menu items).
    Panels { side: Option<bool>, timeline: Option<bool> },
    Title { text: String, sub: String, dur: f32 },
    Highlight { t: Target, dur: f32, wait: bool },
    Pause(f32),
    // capture
    Fps(f32),
    Shot { name: String, crop: Vec<Target>, pad: f32, cursor: bool, caption: bool },
    RecordStart { file: PathBuf, fps: Option<f32>, quality: Option<u8> },
    RecordStop,
    /// Leave frames out of the recording (a cut), until `RecordResume`.
    RecordPause,
    RecordResume,
    DumpTargets(PathBuf),
}

/// One parsed line.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub line: usize,
    pub cmd: Cmd,
    /// The line as written (for messages).
    pub source: String,
}

/// All commands, for the error message of an unknown name and for the documentation.
pub const COMMAND_NAMES: &[&str] = &[
    "crash", "move", "click", "double-click", "right-click", "mouse-down", "mouse-up", "drag", "wheel", "key", "hold", "release", "type", "wait", "pause", "window", "open", "phantom", "load-options", "reload", "tab", "step", "picture", "plane", "slice",
    "crosshair", "tool", "tool-option", "list-view", "label", "clear-measurements", "render-mode", "quality", "sampling", "intensity-window", "preset", "opacity", "lighting", "light", "background", "clip-box", "clip-reset", "cutting-plane",
    "camera", "orbit", "zoom", "projection", "overlays", "section", "fold", "menu", "close-menu", "show", "close-windows", "recorder", "caption", "title", "highlight", "fps", "shot", "record", "dump-targets",
];

fn rgb(w: &str) -> PResult<[f32; 3]> {
    let named = [("black", [0.0, 0.0, 0.0]), ("white", [1.0, 1.0, 1.0]), ("grey", [0.5, 0.5, 0.5]), ("gray", [0.5, 0.5, 0.5]), ("blue", [0.05, 0.1, 0.25])];
    if let Some((_, c)) = named.iter().find(|(n, _)| *n == w.to_ascii_lowercase()) {
        return Ok(*c);
    }
    let h = w.strip_prefix('#').unwrap_or(w);
    if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
        return Ok([v(0), v(2), v(4)]);
    }
    Err(format!("{w:?} is not a colour (black, white, grey, blue or #rrggbb)"))
}

fn parse_line(tokens: &[String]) -> PResult<Cmd> {
    let name = tokens[0].to_ascii_lowercase();
    let mut a = Args::new(&tokens[1..]);
    let cmd = match name.as_str() {
        "move" => {
            let t = a.target()?;
            Cmd::Move { t, dur: a.opt_secs("dur")? }
        }
        "click" | "double-click" | "right-click" => {
            let t = if a.peek().is_some() { Some(a.target()?) } else { None };
            let button = match (name.as_str(), a.opt("button")) {
                ("right-click", _) => Btn::Right,
                (_, Some(b)) => one_of(&b, "button", &[("left", Btn::Left), ("right", Btn::Right), ("middle", Btn::Middle)])?,
                _ => Btn::Left,
            };
            let count = if name == "double-click" { 2 } else { 1 };
            Cmd::Click { t, button, count, dur: a.opt_secs("dur")? }
        }
        "mouse-down" | "mouse-up" => {
            let b = match a.maybe_word() {
                Some(w) => one_of(&w, "button", &[("left", Btn::Left), ("right", Btn::Right), ("middle", Btn::Middle)])?,
                None => Btn::Left,
            };
            if name == "mouse-down" { Cmd::MouseDown(b) } else { Cmd::MouseUp(b) }
        }
        "drag" => {
            let mut path = Vec::new();
            let mut via = false;
            let mut from_to = Vec::new();
            while let Some(w) = a.maybe_word() {
                if w == "->" || w == "to" {
                    continue;
                }
                if w == "via" {
                    via = true;
                    continue;
                }
                let t = Target::parse(&w)?;
                if via { path.push(t) } else { from_to.push(t) }
            }
            if from_to.len() != 2 {
                return Err("drag needs a start and an end target: drag <from> <to> [via <p1> <p2> ...]".into());
            }
            let mut full = vec![from_to[0].clone()];
            full.extend(path);
            full.push(from_to[1].clone());
            let button = match a.opt("button") {
                Some(b) => one_of(&b, "button", &[("left", Btn::Left), ("right", Btn::Right), ("middle", Btn::Middle)])?,
                None => Btn::Left,
            };
            Cmd::Drag { path: full, dur: a.opt_secs("dur")?.unwrap_or(1.0), button }
        }
        "wheel" => {
            let t = if a.peek().is_some_and(|w| !looks_numeric(w)) { Some(a.target()?) } else { None };
            let notches = a.number("number of wheel notches (positive = away from you / zoom in / previous slice)")?;
            Cmd::Wheel { t, notches, dur: a.opt_secs("dur")?.unwrap_or(0.5) }
        }
        "key" => {
            let combo = parse_key_combo(&a.word("key")?)?;
            let count = a.opt_num("count")?.map_or(1, |c| c.max(1.0) as u32);
            Cmd::Key { combo, count }
        }
        "hold" | "release" => {
            let w = a.maybe_word();
            let m = match w.as_deref() {
                None | Some("all") if name == "release" => None,
                Some(w) => Some(one_of(w, "modifier", &[("shift", ModKey::Shift), ("ctrl", ModKey::Ctrl), ("alt", ModKey::Alt), ("l", ModKey::L), ("space", ModKey::Space)])?),
                None => return Err("hold needs a modifier or a key: shift, ctrl, alt, l or space".into()),
            };
            if name == "hold" { Cmd::Hold(m.ok_or("hold needs a modifier")?) } else { Cmd::Release(m) }
        }
        "type" => {
            let text = a.word("text")?;
            Cmd::Type { text, rate: a.opt_num("rate")?.unwrap_or(14.0).max(1.0) }
        }
        "wait" => match a.word("what to wait for (seconds, loaded, settled, target <t>, gone <t>, frames <n>)")?.as_str() {
            "loaded" => Cmd::WaitLoaded { timeout: a.opt_secs("timeout")?.unwrap_or(300.0) },
            "settled" => Cmd::WaitSettled { timeout: a.opt_secs("timeout")?.unwrap_or(30.0) },
            "target" => {
                let t = a.target()?;
                Cmd::WaitTarget { t, timeout: a.opt_secs("timeout")?.unwrap_or(10.0) }
            }
            "gone" => {
                let t = a.target()?;
                Cmd::WaitGone { t, timeout: a.opt_secs("timeout")?.unwrap_or(5.0) }
            }
            "frames" => Cmd::WaitFrames(uint(&a.word("number of frames")?, "frames")?),
            s => Cmd::Wait(secs(s, "wait time")?),
        },
        "pause" => Cmd::Pause(match a.maybe_word() {
            Some(w) => secs(&w, "pause time")?,
            None => 1.0,
        }),
        "window" => {
            let w = uint(&a.word("width")?, "width")?;
            let h = uint(&a.word("height")?, "height")?;
            if !(640..=7680).contains(&w) || !(420..=4320).contains(&h) {
                return Err("window size must be between 640x420 and 7680x4320".into());
            }
            Cmd::WindowSize { w, h }
        }
        "open" => Cmd::Open(PathBuf::from(a.word("path of the dataset")?)),
        "phantom" => {
            let n = uint(&a.word("size")?, "phantom size")?;
            if !(8..=1600).contains(&n) {
                return Err("phantom size must be between 8 and 1600".into());
            }
            let noise = a.opt_num("noise")?.map_or(0, |v| v.clamp(0.0, 127.0) as u8);
            Cmd::Phantom { size: n, noise }
        }
        "load-options" => {
            let step = match a.opt("step") {
                Some(s) if s == "auto" => Some(None),
                Some(s) => Some(Some(uint(&s, "step")?.max(1))),
                None => None,
            };
            let cache = a.opt_onoff("cache")?;
            if step.is_none() && cache.is_none() {
                return Err("load-options needs step=<n|auto> and / or cache=on|off".into());
            }
            Cmd::LoadOptions { step, cache }
        }
        "reload" => Cmd::Reload,
        "crash" => Cmd::Crash,
        "tab" => Cmd::Tab(one_of(&a.word("tab")?, "tab", &[("3d", TabName::View3d), ("view3d", TabName::View3d), ("slice", TabName::Slice), ("slices", TabName::Slice), ("analysis", TabName::Analysis), ("datasets", TabName::Datasets), ("compare", TabName::Compare)])?),
        "plane" => Cmd::Plane(one_of(&a.word("plane")?, "plane", &[("xy", PlaneSel::Xy), ("xz", PlaneSel::Xz), ("yz", PlaneSel::Yz), ("ortho", PlaneSel::Ortho)])?),
        "slice" => {
            let plane = one_of(&a.word("plane")?, "plane", &[("xy", PlaneName::Xy), ("xz", PlaneName::Xz), ("yz", PlaneName::Yz)])?;
            Cmd::Slice { plane, index: parse_index(&a.word("slice index (number, 40% or mid)")?)? }
        }
        "crosshair" => {
            let x = parse_index(&a.word("x index")?)?;
            let y = parse_index(&a.word("y index")?)?;
            let z = parse_index(&a.word("z index")?)?;
            Cmd::Crosshair { x, y, z }
        }
        "tool" => Cmd::Tool(one_of(
            &a.word("tool")?,
            "tool",
            &[("pointer", ToolName::Pointer), ("line", ToolName::Line), ("freehand", ToolName::Freehand), ("polygon", ToolName::Polygon), ("wand", ToolName::Wand)],
        )?),
        "tool-option" => {
            let tolerance = a.opt_num("wand-tolerance")?.map(|v| v.max(0.0) as u32);
            let eight = a.opt_onoff("eight-connected")?;
            let smoothing = a.opt_num("wand-smoothing")?.map(|v| v.max(0.0) as u32);
            if tolerance.is_none() && eight.is_none() && smoothing.is_none() {
                return Err("tool-option needs wand-tolerance=<n>, wand-smoothing=<px> and / or eight-connected=on|off".into());
            }
            Cmd::ToolOption { tolerance, eight, smoothing }
        }
        "list-view" => Cmd::ListView { by_label: one_of(&a.word("view")?, "list view", &[("all", false), ("label", true), ("bylabel", true), ("by-label", true)])? },
        "label" => Cmd::Label(a.maybe_word().unwrap_or_default()),
        "clear-measurements" => Cmd::ClearMeasurements,
        "render-mode" => {
            Cmd::RenderMode(one_of(&a.word("mode")?, "render mode", &[("composite", RenderMode::Composite), ("mip", RenderMode::Mip), ("minip", RenderMode::MinIp), ("average", RenderMode::Average), ("iso", RenderMode::Isosurface)])?)
        }
        "quality" => Cmd::Quality(a.number("quality")?.clamp(0.1, 4.0)),
        "sampling" => Cmd::Sampling(one_of(&a.word("sampling")?, "sampling", &[("nearest", Sampling::Nearest), ("linear", Sampling::Linear)])?),
        "intensity-window" => match a.word("lo hi (fractions 0..1) or auto")?.as_str() {
            "auto" => Cmd::IntensityWindow(None),
            lo => {
                let lo = num(lo, "lower end")?;
                let hi = a.number("upper end")?;
                if !(0.0..1.0).contains(&lo) || !(0.0..=1.0).contains(&hi) || hi <= lo {
                    return Err("intensity-window needs 0 <= lo < hi <= 1".into());
                }
                Cmd::IntensityWindow(Some([lo, hi]))
            }
        },
        "preset" => Cmd::Preset(a.word("preset name")?),
        "opacity" => Cmd::Opacity(a.number("opacity scale")?.clamp(0.0, 20.0)),
        "lighting" => Cmd::Lighting(onoff(&a.word("on or off")?, "lighting")?),
        "light" => {
            let azimuth = a.number("azimuth in degrees")?;
            let elevation = a.number("elevation in degrees")?;
            if !(-180.0..=180.0).contains(&azimuth) || !(-90.0..=90.0).contains(&elevation) {
                return Err("light needs an azimuth of -180 to 180 and an elevation of -90 to 90".into());
            }
            let intensity = a.maybe_number("intensity")?.map(|v| v.clamp(0.0, Lighting::MAX_INTENSITY));
            Cmd::Light { azimuth, elevation, intensity }
        }
        "background" => {
            let top = rgb(&a.word("colour")?)?;
            let bottom = match a.maybe_word() {
                Some(w) => rgb(&w)?,
                None => top,
            };
            Cmd::Background { top, bottom }
        }
        "clip-box" => {
            let mut v = [0.0f32; 6];
            for (i, n) in ["x min", "x max", "y min", "y max", "z min", "z max"].iter().enumerate() {
                v[i] = a.number(n)?;
                if !(0.0..=1.0).contains(&v[i]) {
                    return Err(format!("{n} must be between 0 and 1"));
                }
            }
            if v[0] > v[1] || v[2] > v[3] || v[4] > v[5] {
                return Err("clip-box: every min must be at most its max".into());
            }
            Cmd::ClipBox(ClipBox { min: glam::Vec3::new(v[0], v[2], v[4]), max: glam::Vec3::new(v[1], v[3], v[5]) })
        }
        "clip-reset" => Cmd::ClipReset,
        "cutting-plane" => Cmd::CuttingPlane(one_of(&a.word("state")?, "cutting plane state", &[("off", CuttingPlane::Off), ("on", CuttingPlane::On), ("from-view", CuttingPlane::FromView)])?),
        "camera" => {
            use rvox_camera::StandardView as S;
            Cmd::Camera(one_of(
                &a.word("view")?,
                "camera view",
                &[
                    ("front", CameraOp::View(S::Front)),
                    ("back", CameraOp::View(S::Back)),
                    ("left", CameraOp::View(S::Left)),
                    ("right", CameraOp::View(S::Right)),
                    ("top", CameraOp::View(S::Top)),
                    ("bottom", CameraOp::View(S::Bottom)),
                    ("iso", CameraOp::View(S::Isometric)),
                    ("isometric", CameraOp::View(S::Isometric)),
                    ("slice", CameraOp::View(S::Slice)),
                    ("fit", CameraOp::Fit),
                ],
            )?)
        }
        "orbit" => {
            let yaw = a.number("yaw in degrees")?;
            let pitch = a.number("pitch in degrees")?;
            Cmd::Orbit { yaw, pitch }
        }
        "zoom" => {
            let f = a.number("zoom factor")?;
            if f <= 0.0 {
                return Err("zoom factor must be positive".into());
            }
            Cmd::Zoom(f)
        }
        "projection" => Cmd::Projection(one_of(&a.word("projection")?, "projection", &[("perspective", rvox_core::Projection::Perspective), ("orthographic", rvox_core::Projection::Orthographic)])?),
        "overlays" => {
            let (bbox, axes, scale_bar) = (a.opt_onoff("bbox")?, a.opt_onoff("axes")?, a.opt_onoff("scale-bar")?);
            if bbox.is_none() && axes.is_none() && scale_bar.is_none() {
                return Err("overlays needs bbox=, axes= and / or scale-bar= (on or off)".into());
            }
            Cmd::Overlays { bbox, axes, scale_bar }
        }
        "step" => Cmd::Step(one_of(
            &a.word("step")?,
            "step",
            &[
                ("mask", StepName::Mask),
                ("train", StepName::Train),
                ("check", StepName::Check),
                ("count", StepName::Count),
                ("review", StepName::Review),
                ("compare", StepName::Compare),
                ("scans", StepName::Scans),
            ],
        )?),
        "picture" => Cmd::Picture(one_of(&a.word("picture")?, "picture", &[("slices", true), ("3d", false)])?),
        "fold" => {
            let key = a.word("section, such as render, or the id of a fold")?;
            let open = one_of(&a.word("open or close")?, "state", &[("open", true), ("close", false)])?;
            Cmd::Fold { key, open }
        }
        "section" => {
            let name = a.word("section title")?;
            let open = one_of(&a.word("open or close")?, "state", &[("open", true), ("close", false)])?;
            Cmd::Section { name, open }
        }
        "menu" => Cmd::Menu(a.word("menu name (File, View, Tools, Help)")?),
        "close-menu" => Cmd::CloseMenu,
        "show" => Cmd::Show(one_of(
            &a.word("window")?,
            "window",
            &[("export", WindowName::Export), ("export-movie", WindowName::ExportMovie), ("diagnostics", WindowName::Diagnostics), ("system-check", WindowName::SystemCheck), ("load-options", WindowName::LoadOptions), ("log", WindowName::Log), ("help", WindowName::Help), ("about", WindowName::About)],
        )?),
        "close-windows" => Cmd::CloseWindows,
        "recorder" => {
            let w = a.word("recorder action")?;
            Cmd::Recorder(match w.as_str() {
                "add-keyframe" => RecorderOp::AddKeyframe,
                "turntable" => RecorderOp::Turntable(a.maybe_number("seconds")?.unwrap_or(6.0).clamp(0.5, 600.0)),
                "clear" => RecorderOp::Clear,
                "play" => RecorderOp::Play,
                "stop" => RecorderOp::Stop,
                "time" => RecorderOp::Time(a.number("time in seconds")?.max(0.0)),
                o => return Err(format!("unknown recorder action {o:?} (add-keyframe, turntable [s], clear, play, stop, time <s>)")),
            })
        }
        "caption" => {
            let text = a.maybe_word().unwrap_or_default();
            let top = match a.opt("pos") {
                Some(p) => one_of(&p, "caption position", &[("top", true), ("bottom", false)])?,
                None => false,
            };
            Cmd::Caption { text, top }
        }
        "text-scale" => Cmd::TextScale(a.number("text scale (0.5 to 3)")?.clamp(0.5, 3.0)),
        "panels" => {
            let (side, timeline) = (a.opt_onoff("side")?, a.opt_onoff("timeline")?);
            if side.is_none() && timeline.is_none() {
                return Err("panels needs side= and / or timeline= (on or off)".into());
            }
            Cmd::Panels { side, timeline }
        }
        "title" => {
            let text = a.word("title text")?;
            let sub = a.opt("sub").unwrap_or_default();
            Cmd::Title { text, sub, dur: a.opt_secs("dur")?.unwrap_or(3.0) }
        }
        "highlight" => {
            let t = a.target()?;
            Cmd::Highlight { t, dur: a.opt_secs("dur")?.unwrap_or(1.5), wait: a.opt_onoff("wait")?.unwrap_or(true) }
        }
        "fps" => {
            let f = a.number("frames per second")?;
            if !(5.0..=60.0).contains(&f) {
                return Err("fps must be between 5 and 60".into());
            }
            Cmd::Fps(f)
        }
        "shot" => {
            let name = a.word("name of the picture")?;
            if name.contains(['/', '\\', ':']) || name.is_empty() {
                return Err("the shot name is a file name without folders (it gets .png and .json)".into());
            }
            let crop = match a.opt("crop") {
                Some(c) => c.split(',').filter(|s| !s.is_empty()).map(Target::parse).collect::<PResult<Vec<_>>>()?,
                None => Vec::new(),
            };
            Cmd::Shot { name, crop, pad: a.opt_num("pad")?.unwrap_or(12.0).max(0.0), cursor: a.opt_onoff("cursor")?.unwrap_or(true), caption: a.opt_onoff("caption")?.unwrap_or(true) }
        }
        "record" => match a.word("start, stop, pause or resume")?.as_str() {
            "start" => {
                let file = PathBuf::from(a.word("output file (.mp4)")?);
                if !file.to_string_lossy().to_ascii_lowercase().ends_with(".mp4") {
                    return Err("the recording file must end in .mp4".into());
                }
                Cmd::RecordStart { file, fps: a.opt_num("fps")?.map(|f| f.clamp(5.0, 60.0)), quality: a.opt_num("quality")?.map(|q| q.clamp(1.0, 100.0) as u8) }
            }
            "stop" => Cmd::RecordStop,
            "pause" => Cmd::RecordPause,
            "resume" => Cmd::RecordResume,
            o => return Err(format!("record needs start <file.mp4>, stop, pause or resume, got {o:?}")),
        },
        "dump-targets" => Cmd::DumpTargets(PathBuf::from(a.word("output file (.json)")?)),
        other => {
            return Err(format!("unknown command {other:?}; the commands are: {}", COMMAND_NAMES.join(", ")));
        }
    };
    a.done()?;
    Ok(cmd)
}

/// Parse a whole script. Every error is reported (not only the first).
/// Replace every `${NAME}` of a script line with the value of the environment variable
/// `NAME` (letters, digits and `_`). Scripts can then name a dataset or an output folder
/// without a path of one machine in the file. Comment lines are not expanded. A variable
/// that is not set is an error, so that `--tour-check` finds it.
pub fn expand_env(line: &str, get: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    if line.trim_start().starts_with('#') || !line.contains("${") {
        return Ok(line.to_string());
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after.find('}').ok_or_else(|| "a ${ without the closing }".to_string())?;
        let name = &after[..end];
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("${{{name}}} is not a variable name (use letters, digits and _)"));
        }
        let value = get(name).filter(|v| !v.trim().is_empty()).ok_or_else(|| format!("the environment variable {name} is not set"))?;
        // Forward slashes: a backslash would start an escape inside a quoted word.
        out.push_str(&value.replace('\\', "/"));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

pub fn parse_script(text: &str) -> Result<Vec<Step>, Vec<ParseError>> {
    let mut steps = Vec::new();
    let mut errors = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let raw = raw.trim_start_matches('\u{feff}');
        let expanded = match expand_env(raw, |name| std::env::var(name).ok()) {
            Ok(t) => t,
            Err(message) => {
                errors.push(ParseError { line, message });
                continue;
            }
        };
        let raw = expanded.as_str();
        let tokens = match tokenize(raw) {
            Ok(t) => t,
            Err(message) => {
                errors.push(ParseError { line, message });
                continue;
            }
        };
        if tokens.is_empty() {
            continue;
        }
        match parse_line(&tokens) {
            Ok(cmd) => steps.push(Step { line, cmd, source: raw.trim().to_string() }),
            Err(message) => errors.push(ParseError { line, message }),
        }
    }
    // Cross-line checks.
    let mut recording = false;
    for s in &steps {
        match &s.cmd {
            Cmd::RecordStart { .. } => {
                if recording {
                    errors.push(ParseError { line: s.line, message: "record start while a recording is already running".into() });
                }
                recording = true;
            }
            Cmd::RecordStop => {
                if !recording {
                    errors.push(ParseError { line: s.line, message: "record stop without record start".into() });
                }
                recording = false;
            }
            Cmd::RecordPause | Cmd::RecordResume if !recording => {
                errors.push(ParseError { line: s.line, message: "record pause and resume need a running recording".into() });
            }
            _ => {}
        }
    }
    if errors.is_empty() { Ok(steps) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> Cmd {
        let v = parse_script(s).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(v.len(), 1);
        v[0].cmd.clone()
    }
    fn err(s: &str) -> ParseError {
        parse_script(s).unwrap_err().remove(0)
    }

    #[test]
    fn tokenizer_quotes_comments_and_escapes() {
        assert_eq!(tokenize(r#"caption "Hello  world" # tail"#).unwrap(), vec!["caption", "Hello  world"]);
        assert_eq!(tokenize(r#"click text:"Add keyframe""#).unwrap(), vec!["click", "text:Add keyframe"]);
        assert_eq!(tokenize(r#"type "a \"b\" \\ \n""#).unwrap(), vec!["type", "a \"b\" \\ \n"]);
        assert_eq!(tokenize("   # only a comment").unwrap(), Vec::<String>::new());
        assert_eq!(tokenize("#no space comment").unwrap(), Vec::<String>::new());
        assert_eq!(tokenize("background #102030 black").unwrap(), vec!["background", "#102030", "black"]);
        assert_eq!(tokenize(r#"label "x#y""#).unwrap(), vec!["label", "x#y"]);
        assert!(tokenize(r#"caption "open"#).is_err());
    }

    #[test]
    fn targets() {
        assert_eq!(Target::parse("render.mode").unwrap(), Target { kind: TargetKind::Id("render.mode".into()), rel: None });
        assert_eq!(Target::parse("region.side@0.9,0.1").unwrap().rel, Some((0.9, 0.1)));
        assert_eq!(Target::parse("text:Line").unwrap().kind, TargetKind::Text { text: "Line".into(), nth: 1 });
        assert_eq!(Target::parse("text[2]:Line").unwrap().kind, TargetKind::Text { text: "Line".into(), nth: 2 });
        assert_eq!(Target::parse("slice.xz:0.25,0.75").unwrap().kind, TargetKind::Slice { plane: PlaneName::Xz, u: 0.25, v: 0.75 });
        assert_eq!(Target::parse("win:0.5,0.5").unwrap().kind, TargetKind::Window { fx: 0.5, fy: 0.5 });
        assert_eq!(Target::parse("by:-15,20.5").unwrap().kind, TargetKind::By { dx: -15.0, dy: 20.5 });
        assert!(Target::parse("by:15").is_err());
        assert_eq!(Target::parse("px:10,20").unwrap().kind, TargetKind::Pixels { x: 10.0, y: 20.0 });
        assert!(Target::parse("Render Mode").is_err());
        assert!(Target::parse("slice.xy:0.5").is_err());
        assert!(Target::parse("text[0]:a").is_err());
    }

    #[test]
    fn input_commands() {
        assert_eq!(one("move render.mode dur=1.5"), Cmd::Move { t: Target::parse("render.mode").unwrap(), dur: Some(1.5) });
        match one("double-click region.viewport") {
            Cmd::Click { count: 2, button: Btn::Left, t: Some(_), .. } => {}
            c => panic!("{c:?}"),
        }
        assert!(matches!(one("right-click win:0.5,0.5"), Cmd::Click { button: Btn::Right, .. }));
        assert!(matches!(one("click"), Cmd::Click { t: None, .. }));
        match one("drag slice.xy:0.2,0.2 slice.xy:0.8,0.8 via slice.xy:0.5,0.1 dur=2") {
            Cmd::Drag { path, dur, .. } => {
                assert_eq!(path.len(), 3);
                assert_eq!(dur, 2.0);
            }
            c => panic!("{c:?}"),
        }
        assert!(matches!(one("drag a.b -> c.d"), Cmd::Drag { .. }));
        assert_eq!(one("wheel region.viewport 3"), Cmd::Wheel { t: Some(Target::parse("region.viewport").unwrap()), notches: 3.0, dur: 0.5 });
        assert_eq!(one("wheel -2 dur=1s"), Cmd::Wheel { t: None, notches: -2.0, dur: 1.0 });
        match one("key Ctrl+2") {
            Cmd::Key { combo, count: 1 } => assert!(combo.ctrl && combo.key == egui::Key::Num2),
            c => panic!("{c:?}"),
        }
        assert!(matches!(one("key Esc"), Cmd::Key { combo: KeyCombo { key: egui::Key::Escape, .. }, .. }));
        assert!(matches!(one("key PageDown count=5"), Cmd::Key { count: 5, .. }));
        assert_eq!(one("hold shift"), Cmd::Hold(ModKey::Shift));
        assert_eq!(one("release"), Cmd::Release(None));
        assert_eq!(one("release ctrl"), Cmd::Release(Some(ModKey::Ctrl)));
        assert_eq!(one("hold L"), Cmd::Hold(ModKey::L));
        assert_eq!(one("hold space"), Cmd::Hold(ModKey::Space));
        assert_eq!(one("release l"), Cmd::Release(Some(ModKey::L)));
        assert_eq!(one(r#"type "fibre" rate=20"#), Cmd::Type { text: "fibre".into(), rate: 20.0 });
    }

    #[test]
    fn waits_and_state_commands() {
        assert_eq!(one("wait 1.5"), Cmd::Wait(1.5));
        assert_eq!(one("wait loaded timeout=60"), Cmd::WaitLoaded { timeout: 60.0 });
        assert_eq!(one("wait settled"), Cmd::WaitSettled { timeout: 30.0 });
        assert!(matches!(one("wait target text:Line timeout=5"), Cmd::WaitTarget { timeout, .. } if timeout == 5.0));
        assert_eq!(one("wait frames 3"), Cmd::WaitFrames(3));
        assert_eq!(one("pause"), Cmd::Pause(1.0));
        assert_eq!(one("window 1280 720"), Cmd::WindowSize { w: 1280, h: 720 });
        assert_eq!(one("open D:/data/scan"), Cmd::Open("D:/data/scan".into()));
        assert_eq!(one("phantom 128"), Cmd::Phantom { size: 128, noise: 0 });
        assert_eq!(one("phantom 1500 noise=20"), Cmd::Phantom { size: 1500, noise: 20 });
        assert_eq!(one("load-options step=2 cache=off"), Cmd::LoadOptions { step: Some(Some(2)), cache: Some(false) });
        assert_eq!(one("load-options step=auto"), Cmd::LoadOptions { step: Some(None), cache: None });
        assert_eq!(one("tab slice"), Cmd::Tab(TabName::Slice));
        assert_eq!(one("tab analysis"), Cmd::Tab(TabName::Analysis));
        assert_eq!(one("step count"), Cmd::Step(StepName::Count));
        assert_eq!(one("picture 3d"), Cmd::Picture(false));
        assert_eq!(one("fold render open"), Cmd::Fold { key: "render".into(), open: true });
        assert_eq!(one("plane ortho"), Cmd::Plane(PlaneSel::Ortho));
        assert_eq!(one("slice xy 40%"), Cmd::Slice { plane: PlaneName::Xy, index: IndexSpec::Frac(0.4) });
        assert_eq!(one("slice yz 12"), Cmd::Slice { plane: PlaneName::Yz, index: IndexSpec::Abs(12) });
        assert_eq!(one("crosshair mid 10 mid"), Cmd::Crosshair { x: IndexSpec::Frac(0.5), y: IndexSpec::Abs(10), z: IndexSpec::Frac(0.5) });
        assert_eq!(one("tool wand"), Cmd::Tool(ToolName::Wand));
        assert_eq!(one("tool-option wand-tolerance=30 eight-connected=on"), Cmd::ToolOption { tolerance: Some(30), eight: Some(true), smoothing: None });
        assert_eq!(one("tool-option wand-smoothing=2"), Cmd::ToolOption { tolerance: None, eight: None, smoothing: Some(2) });
        assert_eq!(one("list-view label"), Cmd::ListView { by_label: true });
        assert_eq!(one(r#"label "Left region""#), Cmd::Label("Left region".into()));
        assert_eq!(one("label"), Cmd::Label(String::new()));
        assert_eq!(one("clear-measurements"), Cmd::ClearMeasurements);
    }

    #[test]
    fn render_commands() {
        assert_eq!(one("render-mode mip"), Cmd::RenderMode(RenderMode::Mip));
        assert_eq!(one("quality 2"), Cmd::Quality(2.0));
        assert_eq!(one("sampling nearest"), Cmd::Sampling(Sampling::Nearest));
        assert_eq!(one("intensity-window 0.1 0.9"), Cmd::IntensityWindow(Some([0.1, 0.9])));
        assert_eq!(one("intensity-window auto"), Cmd::IntensityWindow(None));
        assert_eq!(one("preset Bone"), Cmd::Preset("Bone".into()));
        assert_eq!(one("opacity 0.5"), Cmd::Opacity(0.5));
        assert_eq!(one("lighting off"), Cmd::Lighting(false));
        assert_eq!(one("light -45 30"), Cmd::Light { azimuth: -45.0, elevation: 30.0, intensity: None });
        assert_eq!(one("light 180 -90 1.5"), Cmd::Light { azimuth: 180.0, elevation: -90.0, intensity: Some(1.5) });
        assert_eq!(one("light 0 0 99"), Cmd::Light { azimuth: 0.0, elevation: 0.0, intensity: Some(Lighting::MAX_INTENSITY) });
        assert!(err("light").message.contains("azimuth"));
        assert!(err("light 10").message.contains("elevation"));
        assert!(err("light 10 100").message.contains("-90 to 90"));
        assert!(err("light 200 0").message.contains("-180 to 180"));
        assert!(err("light 0 nan").message.contains("number"));
        assert!(err("light 0 0 bright").message.contains("extra"));
        assert!(matches!(one("background #102030 black"), Cmd::Background { .. }));
        assert!(matches!(one("clip-box 0 1 0 0.5 0.2 1"), Cmd::ClipBox(_)));
        assert_eq!(one("clip-reset"), Cmd::ClipReset);
        assert_eq!(one("cutting-plane from-view"), Cmd::CuttingPlane(CuttingPlane::FromView));
        assert_eq!(one("camera fit"), Cmd::Camera(CameraOp::Fit));
        assert!(matches!(one("camera top"), Cmd::Camera(CameraOp::View(_))));
        assert_eq!(one("orbit 30 -10"), Cmd::Orbit { yaw: 30.0, pitch: -10.0 });
        assert_eq!(one("zoom 1.5"), Cmd::Zoom(1.5));
        assert_eq!(one("projection orthographic"), Cmd::Projection(rvox_core::Projection::Orthographic));
        assert_eq!(one("overlays bbox=off axes=on"), Cmd::Overlays { bbox: Some(false), axes: Some(true), scale_bar: None });
        assert_eq!(one(r#"section "Crop region" open"#), Cmd::Section { name: "Crop region".into(), open: true });
        assert_eq!(one("menu File"), Cmd::Menu("File".into()));
        assert_eq!(one("show export"), Cmd::Show(WindowName::Export));
        assert_eq!(one("recorder turntable 4"), Cmd::Recorder(RecorderOp::Turntable(4.0)));
        assert_eq!(one("recorder time 1.5"), Cmd::Recorder(RecorderOp::Time(1.5)));
        assert_eq!(one("recorder add-keyframe"), Cmd::Recorder(RecorderOp::AddKeyframe));
    }

    #[test]
    fn presentation_and_capture() {
        assert_eq!(one(r#"caption "Drag to orbit""#), Cmd::Caption { text: "Drag to orbit".into(), top: false });
        assert_eq!(one("caption"), Cmd::Caption { text: String::new(), top: false });
        assert_eq!(one("text-scale 1.6"), Cmd::TextScale(1.6));
        let env = |n: &str| (n == "DATA").then(|| r"X:\scans\one".to_string());
        assert_eq!(expand_env("open ${DATA}/REC", env).unwrap(), "open X:/scans/one/REC");
        assert_eq!(expand_env(r#"shot a crop=text:"${DATA}""#, env).unwrap(), r#"shot a crop=text:"X:/scans/one""#);
        assert_eq!(expand_env("# open ${NOPE}", env).unwrap(), "# open ${NOPE}", "comments stay as they are");
        assert!(expand_env("open ${NOPE}", env).unwrap_err().contains("NOPE is not set"));
        assert!(expand_env("open ${DATA", env).is_err());
        assert!(expand_env("open ${a b}", env).is_err());
        assert_eq!(one("text-scale 9"), Cmd::TextScale(3.0));
        assert_eq!(one("panels side=off timeline=on"), Cmd::Panels { side: Some(false), timeline: Some(true) });
        assert!(parse_script("panels").is_err());
        assert_eq!(one(r#"caption "Up here" pos=top"#), Cmd::Caption { text: "Up here".into(), top: true });
        assert_eq!(one(r#"title "RVox" sub="A tour" dur=2"#), Cmd::Title { text: "RVox".into(), sub: "A tour".into(), dur: 2.0 });
        assert!(matches!(one("highlight render.mode dur=2 wait=off"), Cmd::Highlight { wait: false, dur, .. } if dur == 2.0));
        match one("shot side crop=region.side_panel,render.mode pad=20 cursor=off") {
            Cmd::Shot { name, crop, pad, cursor: false, caption: true } => {
                assert_eq!((name.as_str(), crop.len(), pad), ("side", 2, 20.0));
            }
            c => panic!("{c:?}"),
        }
        assert!(matches!(one("shot whole"), Cmd::Shot { .. }));
        assert!(matches!(one("record start out/demo.mp4 fps=25"), Cmd::RecordStart { fps: Some(f), quality: None, .. } if f == 25.0));
        assert!(matches!(one("record start a.mp4 fps=15 quality=55"), Cmd::RecordStart { fps: Some(f), quality: Some(55), .. } if f == 15.0));
        let cut = parse_script("record start a.mp4\nrecord pause\nrecord resume\nrecord stop").unwrap();
        assert_eq!((&cut[1].cmd, &cut[2].cmd), (&Cmd::RecordPause, &Cmd::RecordResume));
        assert_eq!(one("dump-targets t.json"), Cmd::DumpTargets("t.json".into()));
        assert_eq!(one("fps 24"), Cmd::Fps(24.0));
    }

    #[test]
    fn errors_have_line_numbers_and_are_all_reported() {
        let e = parse_script("# c\n\nfrobnicate 1\nmove\nclick render.mode extra\nwheel 2 bbox=on\ntool brush\n").unwrap_err();
        let lines: Vec<usize> = e.iter().map(|e| e.line).collect();
        assert_eq!(lines, vec![3, 4, 5, 6, 7]);
        assert!(e[0].message.contains("unknown command"));
        assert!(e[1].message.contains("missing target"));
        assert!(e[2].message.contains("extra"));
        assert!(e[3].message.contains("unknown option"));
        assert!(e[4].message.contains("unknown tool"));
        assert_eq!(err("quality fast").message, "quality must be a number, got \"fast\"");
        assert!(err("shot a/b").message.contains("file name"));
        assert!(err("clip-box 0 1 0 1 0.9 0.1").message.contains("at most"));
        assert!(err("key Hyper+A").message.contains("modifier"));
        assert!(err("key Banana").message.contains("unknown key"));
        assert!(err("record start x.avi").message.contains(".mp4"));
        assert!(err("record stop").message.contains("without"));
        assert!(err("record pause").message.contains("running recording"));
        assert!(err("record start a.mp4\nrecord start b.mp4").line == 2);
        assert!(err("window 100 100").message.contains("between"));
        assert!(err("tool-option").message.contains("needs"));
        assert!(err("drag a.b").message.contains("start and an end"));
        assert!(err("hold").message.contains("modifier"));
        assert!(err(r#"caption "oops"#).message.contains("quote"));
    }

    #[test]
    fn every_listed_command_name_is_accepted_by_the_parser() {
        // A name that parses far enough to complain about its *arguments* is known.
        for n in COMMAND_NAMES {
            if let Err(e) = parse_script(n) {
                assert!(!e[0].message.contains("unknown command"), "{n} is listed but unknown");
            }
        }
    }
}
