//! Step 1, Mask: a threshold with a preview, used as a mask or counted as objects.
//!
//! * The plain threshold is a comparison per voxel. It is made for the slices on the screen only
//!   ([`rvox_proc::range_slice`]), so the picture follows the drag of a limit.
//! * The mask of the whole scan ([`Built`]) is made in a thread, when something needs it: the
//!   clean-up steps (after the drag has ended), the 3D view, "Use as mask" or "Count these
//!   objects". Until it is there, the slices show the plain threshold.
//! * The mask in use ([`InUse`]) belongs to the loaded volume. The project keeps only its rule.

mod cleanup;

use super::super::{RvoxApp, Tab};
use super::{Picture, Step, steps};
use crate::palette;
use crate::sections::{StepLine, StepState};
use crate::slicetab::axis_slot;
use egui::Color32;
use rvox_core::{
    BitMask, CancelToken, ForEachScan, Histogram, Keep, KeptRange, MaskRule, ThresholdMethod, ThresholdRule, ThresholdSource, Volume,
};
use rvox_measure::SliceRef;
use rvox_proc::{MaskStage, auto_thresholds, fraction_in_range};
use rvox_ui_analysis::mask::percent_text;
use rvox_ui_analysis::{MaskAction, MaskKeep, MaskMethod, MaskState, MaskView, RunView, mask_advanced, mask_panel};
use rvox_ui_slice::{OverlayLayer, SLICE_TEXTURE_OPTIONS};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Most bars of the histogram.
const BARS: usize = 256;
/// Most pixels of a preview picture while a limit is dragged; larger slices take every second (or
/// third ...) voxel until the drag ends.
const DRAG_PIXELS: u64 = 2 << 20;
/// Opacity of the kept voxels on a slice.
const TINT: f32 = 0.5;
const REMOVED: Color32 = Color32::from_rgb(255, 69, 87);
/// A stored rule is run without a click when the scan has at most this many voxels: that takes
/// less than about a second. The first number is for a plain threshold, the second with clean-up.
const QUICK_VOXELS: [u64; 2] = [1 << 30, 1 << 26];

/// What decides the voxels of a mask on one volume.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    range: KeptRange,
    specks: u64,
    extent: Option<([u32; 3], bool)>,
    holes: bool,
    grow: u32,
}

impl Key {
    fn new(rule: &ThresholdRule, range: KeptRange) -> Self {
        Self { range, extent: None, specks: if rule.min_object_voxels > 1 { rule.min_object_voxels } else { 0 }, holes: rule.fill_holes, grow: rule.grow_voxels }
    }

    fn for_volume(rule: &ThresholdRule, range: KeptRange, volume: &Volume) -> rvox_core::Result<Self> {
        let mut key = Self::new(&rule.resolved(volume)?, range);
        if let Some(extent) = rule.extent {
            key.extent = Some((extent.voxels(volume.spacing_um())?, extent.all_axes));
        }
        Ok(key)
    }

    fn is_plain(&self) -> bool {
        self.extent.is_none() && self.specks == 0 && !self.holes && self.grow == 0
    }
}

/// The mask of the whole loaded volume.
pub(super) struct Built {
    key: Key,
    pub mask: Arc<BitMask>,
    summary: Option<String>,
    before_growth: Option<Arc<BitMask>>,
    /// Kept share of the voxels, 0 to 1.
    kept: f64,
    /// A number of its own, to know its pictures.
    pub serial: u64,
}

impl Built {
    fn can_preview(&self) -> bool {
        self.summary.is_some() && ((!self.key.holes && self.key.grow == 0) || self.before_growth.is_some())
    }
}

/// The mask in force.
struct InUse {
    built: Arc<Built>,
    stored: MaskRule,
    /// "Otsu, from 97, 18 % kept", with dots.
    words: String,
}

/// What happens when the mask is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// Show it.
    Show,
    /// Put it in force and keep the rule in the project.
    Use,
    /// Put it in force: the rule is the one of the project.
    Again,
    Recover { only_inside: bool },
    Count,
}

struct Job {
    rx: Receiver<rvox_core::Result<Built>>,
    cancel: CancelToken,
    stage: Arc<AtomicU8>,
    key: Key,
    rule: MaskRule,
    then: Then,
    started: Instant,
}

/// What the slices of one plane were painted from.
#[derive(Clone, Copy, PartialEq)]
struct PaneKey {
    slice: SliceRef,
    volume: u64,
    what: What,
    preview: bool,
    only_removed: bool,
    step: u32,
    color: Color32,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Plain(KeptRange),
    Whole(u64),
}

/// The histogram as bars.
struct Bars {
    volume: u64,
    bars: Vec<u64>,
    from: u32,
    to: u32,
}

struct Estimate {
    serial: u64,
    model_rev: u64,
    cancel: CancelToken,
    result: Receiver<String>,
    message: Option<String>,
}

impl Drop for Estimate {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// State of the step.
#[derive(Default)]
pub(in crate::app) struct Screen {
    ui: MaskState,
    cache: cleanup::Cache,
    estimate: Option<Estimate>,
    bars: Option<Bars>,
    /// The thresholds of the method for a volume.
    thresholds: Option<(u64, ThresholdMethod, Vec<u32>)>,
    /// The mask that the pictures show, when one was made for the present rule.
    shown: Option<Arc<Built>>,
    in_use: Option<InUse>,
    job: Option<Job>,
    /// The making of this mask was stopped or failed: not tried again until something changes.
    held: Option<Key>,
    /// "Only inside the mask" of the step Train.
    only_inside: bool,
    /// Counts up when the voxels that may train and get a class change.
    rev: u64,
    serial: u64,
    panes: [Option<(PaneKey, egui::TextureHandle)>; 3],
    /// The step is open over the slices: they show the kept voxels.
    painting: bool,
    /// The project, its scan and the volume that the state belongs to.
    home: Option<(Option<PathBuf>, Option<String>, u64)>,
}

fn method_of(ui: &MaskState) -> Option<ThresholdMethod> {
    Some(match ui.method {
        MaskMethod::Manual => return None,
        MaskMethod::Otsu => ThresholdMethod::Otsu,
        MaskMethod::TwoLevels => ThresholdMethod::MultiOtsu,
        MaskMethod::Triangle => ThresholdMethod::Triangle,
        MaskMethod::Li => ThresholdMethod::Li,
        MaskMethod::Yen => ThresholdMethod::Yen,
        MaskMethod::Clusters => ThresholdMethod::KMeans { k: ui.clusters.clamp(2, 6) },
    })
}

/// The rule that the controls show. Numbers that the side does not use are always the same, so
/// that equal rules have equal texts.
fn rule_of(ui: &MaskState, max_value: u32) -> ThresholdRule {
    let mut ui = ui.clone();
    ui.repair();
    let keep = match ui.keep {
        MaskKeep::Above => Keep::Above,
        MaskKeep::Below => Keep::Below,
        MaskKeep::Between => Keep::Between,
    };
    let mut rule = match method_of(&ui) {
        None => ThresholdRule::manual(
            keep,
            if keep == Keep::Below { 0 } else { ui.lower },
            if keep == Keep::Above { max_value } else { ui.upper },
        ),
        Some(method) => {
            let mut rule = ThresholdRule::auto(method, keep);
            // Class c starts above threshold c - 2 and ends at threshold c - 1 (from 0).
            let (first, last) = (ui.first_class.saturating_sub(2), ui.last_class.saturating_sub(1));
            let (lower, upper) = match keep {
                Keep::Above => (first, first),
                Keep::Below => (last, last),
                Keep::Between => (first, last),
            };
            rule.source = ThresholdSource::Auto { method, lower, upper };
            rule
        }
    };
    if let Some(extent) = ui.active_extent() {
        rule.set_extent(extent);
    } else if let Some(minimum) = ui.active_physical() {
        rule.set_physical(minimum);
    } else if ui.extent.is_none() && ui.physical.is_none() && ui.specks > 1 {
        rule.min_object_voxels = u64::from(ui.specks);
    }
    rule.fill_holes = ui.fill_holes;
    rule.grow_voxels = ui.grow;
    rule
}

/// The controls that show a stored rule.
fn state_of(stored: &MaskRule, before: &MaskState) -> MaskState {
    let rule = &stored.rule;
    let mut ui = MaskState {
        same_numbers: stored.each == ForEachScan::SameNumbers,
        keep: match rule.keep {
            Keep::Above => MaskKeep::Above,
            Keep::Below => MaskKeep::Below,
            Keep::Between => MaskKeep::Between,
        },
        physical: rule.physical,
        extent: rule.extent,
        resolution_um: before.resolution_um,
        specks: u32::try_from(rule.min_object_voxels).unwrap_or(u32::MAX),
        fill_holes: rule.fill_holes,
        grow: rule.grow_voxels,
        log: before.log,
        ..MaskState::default()
    };
    match rule.source {
        ThresholdSource::Manual { lower, upper } => (ui.method, ui.lower, ui.upper) = (MaskMethod::Manual, lower, upper),
        ThresholdSource::Auto { method, lower, upper } => {
            ui.method = match method {
                ThresholdMethod::Otsu => MaskMethod::Otsu,
                ThresholdMethod::MultiOtsu => MaskMethod::TwoLevels,
                ThresholdMethod::Triangle => MaskMethod::Triangle,
                ThresholdMethod::Li => MaskMethod::Li,
                ThresholdMethod::Yen => MaskMethod::Yen,
                ThresholdMethod::KMeans { k } => {
                    ui.clusters = k;
                    MaskMethod::Clusters
                }
            };
            (ui.first_class, ui.last_class) = (lower.saturating_add(2), upper.saturating_add(1));
        }
    }
    ui.repair();
    ui
}

/// The method, the limits and the kept share in one line.
fn words_of(rule: &ThresholdRule, range: KeptRange, kept: f64) -> String {
    format!("{} \u{b7} {} \u{b7} {} kept", rule.method_words(), rule.range_words(range), percent_text(kept))
}

fn bars_of(h: &Histogram, volume: u64) -> Bars {
    let max = h.bins.len().saturating_sub(1);
    // 8 bits: all grey values. 16 bits: the part that the scan uses.
    let (from, to) = if h.bins.len() <= BARS {
        (0, max)
    } else {
        let first = h.bins.iter().position(|&n| n > 0).unwrap_or(0);
        (first, h.bins.iter().rposition(|&n| n > 0).unwrap_or(max).max(first))
    };
    let values = to - from + 1;
    let n = values.min(BARS);
    let mut bars = vec![0; n];
    for (i, &count) in h.bins[from..=to].iter().enumerate() {
        bars[i * n / values] += count;
    }
    Bars { volume, bars, from: from as u32, to: to as u32 }
}

impl Screen {
    pub(in crate::app) fn recovery_settings(&self) -> (Option<MaskRule>, bool, f64) {
        if let Some(Job { rule, then: Then::Recover { only_inside }, .. }) = &self.job {
            return (Some(*rule), *only_inside, self.ui.resolution_um);
        }
        (self.recipe_rule(), self.only_inside, self.ui.resolution_um)
    }

    /// The voxels that train and get a class: those of the mask in force, when the switch of the
    /// step Train is on. `None`: all.
    pub(super) fn inside(&self) -> Option<Arc<BitMask>> {
        self.in_use.as_ref().filter(|_| self.only_inside).map(|m| m.built.mask.clone())
    }

    /// The mask in force, whatever the switch says.
    pub(super) fn mask(&self) -> Option<Arc<BitMask>> {
        self.in_use.as_ref().map(|m| m.built.mask.clone())
    }

    pub(super) fn rev(&self) -> u64 {
        self.rev
    }

    /// The mask in force in words, and the state of the switch.
    pub(super) fn in_words(&self) -> Option<(&str, bool)> {
        self.in_use.as_ref().map(|m| (m.words.as_str(), self.only_inside))
    }

    /// The text of the rule in force on this scan ([`ThresholdRule::text`]).
    pub(super) fn text(&self) -> Option<String> {
        self.in_use.as_ref().map(|m| m.stored.for_scan().text())
    }

    /// The policy in force, including the automatic algorithm when its limits were frozen.
    pub(super) fn recipe_rule(&self) -> Option<MaskRule> {
        self.in_use.as_ref().map(|m| m.stored)
    }

    pub(super) fn set_only_inside(&mut self, on: bool) {
        self.only_inside = on;
        self.rev += 1;
    }

    /// The whole mask for a key, when it is there.
    fn whole(&self, key: &Key) -> Option<&Arc<Built>> {
        self.shown.iter().chain(self.in_use.as_ref().map(|m| &m.built)).find(|b| b.key == *key)
    }

    /// The kept voxels on `slice`, for the slice viewer.
    pub(super) fn layer(&self, slice: SliceRef) -> Option<OverlayLayer<'_>> {
        let (key, texture) = self.panes[axis_slot(slice.axis)].as_ref()?;
        (self.painting && key.slice == slice).then_some(OverlayLayer { texture, opacity: TINT })
    }

    /// The step paints the slices: other colours stay away.
    pub(super) fn is_painting(&self) -> bool {
        self.painting
    }

    /// In-place project calibration does not change the volume generation. Discard
    /// physical jobs immediately, before a count or prediction can use the old cutoff.
    pub(super) fn calibration_changed(&mut self) {
        if self.job.as_ref().is_some_and(|j| j.rule.rule.needs_calibration()) {
            self.stop();
        }
        self.held = None;
        self.panes = Default::default();
        self.estimate = None;
        if self.in_use.as_ref().is_some_and(|m| m.stored.rule.needs_calibration()) {
            self.in_use = None;
            self.rev += 1;
            self.home = None;
        }
    }

    fn stop(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.cancel();
        }
    }
}

fn ready(app: &RvoxApp) -> bool {
    app.state.volume.is_some() && app.state.histogram.is_some() && !app.state.preview_only && !app.state.is_loading()
}

/// The rule of the controls with the grey values that it keeps on the loaded scan.
fn present(app: &mut RvoxApp) -> Option<(MaskRule, Key)> {
    if !ready(app) {
        return None;
    }
    let max = app.state.histogram.as_ref()?.voxel.max_value();
    let rule = rule_of(&app.analysis.mask.ui, max);
    let each = if app.analysis.mask.ui.same_numbers { ForEachScan::SameNumbers } else { ForEachScan::MethodAgain };
    let range = range_of(app, &rule)?;
    // Limits that are set by hand are the same numbers anyway.
    let each = if matches!(rule.source, ThresholdSource::Manual { .. }) { ForEachScan::SameNumbers } else { each };
    let key = Key::for_volume(&rule, range, app.state.volume.as_ref()?).ok()?;
    Some((MaskRule { rule, each, lower: range.min, upper: range.max }, key))
}

/// The grey values that a rule keeps on the loaded scan. The thresholds of a method are kept.
fn range_of(app: &mut RvoxApp, rule: &ThresholdRule) -> Option<KeptRange> {
    let volume = app.state.volume_gen();
    let h = app.state.histogram.as_ref()?;
    let max = h.voxel.max_value();
    let ThresholdSource::Auto { method, .. } = rule.source else { return Some(rule.kept_range(&[], max)) };
    let known = &mut app.analysis.mask.thresholds;
    if known.as_ref().is_none_or(|(v, m, _)| (*v, *m) != (volume, method)) {
        let begun = Instant::now();
        *known = Some((volume, method, auto_thresholds(h, method)));
        log::debug!("thresholds of {} found in {:.1} ms", method.name(), begun.elapsed().as_secs_f32() * 1000.0);
    }
    known.as_ref().map(|(.., t)| rule.kept_range(t, max))
}

/// The step is open and on the screen.
fn is_open(app: &RvoxApp) -> bool {
    app.tab == Tab::Analysis && app.analysis.step == Step::Mask && !app.analysis.on_start_page()
}

/// The 3D view of the step is on the screen: it shows the mask and nothing else.
pub(super) fn in_3d(app: &RvoxApp) -> bool {
    is_open(app) && app.analysis.picture() == Picture::Volume
}

/// The mask for the 3D view of the step; `None` while it is made.
pub(super) fn for_3d(app: &mut RvoxApp) -> Option<Arc<Built>> {
    let (_, key) = present(app)?;
    app.analysis.mask.whole(&key).cloned()
}

/// The words of the 3D view of the step.
pub(super) fn legend(app: &RvoxApp) -> (bool, String) {
    let s = &app.analysis.mask;
    if let (Some(volume), Some(h)) = (&app.state.volume, &app.state.histogram)
        && rule_of(&s.ui, h.voxel.max_value()).resolved(volume).is_err()
    {
        return (false, "Check the physical minimum and voxel spacing.".into());
    }
    match &s.job {
        Some(_) => (false, "Making the mask ...".into()),
        None if s.shown.is_none() && s.in_use.is_none() => (false, "No mask is shown".into()),
        None => (true, "Kept voxels".into()),
    }
}

/// Make the mask of the whole scan in a thread.
fn start(app: &mut RvoxApp, ctx: &egui::Context, rule: MaskRule, key: Key, then: Then) {
    let Some(volume) = app.state.volume.clone() else { return };
    let s = &mut app.analysis.mask;
    if let Some(j) = s.job.as_mut().filter(|j| j.key == key) {
        // It is made already: now something waits for it.
        if then != Then::Show {
            (j.then, j.rule) = (then, rule);
        }
        return;
    }
    s.stop();
    s.estimate = None;
    // The mask of another rule makes room.
    s.shown = None;
    s.held = None;
    s.serial += 1;
    let serial = s.serial;
    let (tx, rx) = channel();
    let cache = s.cache.clone();
    let (cancel, stage) = (CancelToken::new(), Arc::new(AtomicU8::new(0)));
    let (stop, report, ctx) = (cancel.clone(), stage.clone(), ctx.clone());
    std::thread::spawn(move || {
        let d = volume.dims();
        let job = rvox_session::Job::start(format!("mask of {} x {} x {} voxels, {}", d.x, d.y, d.z, rule.rule.text()));
        let done = cache.build(&volume, key, serial, &stop, &|s| {
            report.store(s as u8, Ordering::Relaxed);
            ctx.request_repaint();
        });
        match &done {
            Ok(b) => job.ok(format!("{:.1} % of the voxels kept", b.kept * 100.0)),
            Err(e) => job.failed(e),
        }
        let _ = tx.send(done);
        ctx.request_repaint();
    });
    s.job = Some(Job { rx, cancel, stage, key, rule, then, started: Instant::now() });
}

fn finish(app: &mut RvoxApp, ctx: &egui::Context, job: Job, done: rvox_core::Result<Built>) {
    let built = match done {
        Ok(b) => Arc::new(b),
        Err(e) => {
            app.analysis.mask.held = Some(job.key);
            match e {
                rvox_core::Error::Cancelled => app.state.info("Stopped: the mask was not made."),
                e => app.state.error(format!("The mask could not be made: {e}")),
            }
            return;
        }
    };
    log::info!(
        "mask of {:?} voxels ({}) made in {} ms, {} kept",
        built.mask.dims().as_array(),
        job.rule.rule.words(),
        job.started.elapsed().as_millis(),
        percent_text(built.kept)
    );
    app.analysis.mask.shown = Some(built.clone());
    app.state.invalidate_render();
    act_with(app, ctx, built, job.rule, job.then);
}

fn act_with(app: &mut RvoxApp, ctx: &egui::Context, built: Arc<Built>, rule: MaskRule, then: Then) {
    if then == Then::Show {
        return;
    }
    if built.kept <= 0.0 {
        app.state.warn("The mask keeps no voxel, so it is not used. Move a limit or change the clean-up.");
        return;
    }
    match then {
        Then::Show => {}
        Then::Use => put_in_force(app, built, rule, true),
        Then::Again => put_in_force(app, built, rule, false),
        Then::Recover { only_inside } => {
            put_in_force(app, built, rule, false);
            app.analysis.mask.set_only_inside(only_inside);
        }
        Then::Count => super::count::start_mask_count(app, ctx, built.mask.clone(), rule.for_scan().text()),
    }
}

fn put_in_force(app: &mut RvoxApp, built: Arc<Built>, stored: MaskRule, keep_rule: bool) {
    let mut words = words_of(&stored.rule, built.key.range, built.kept);
    if let Some(extent) = stored.rule.extent {
        let edge = if extent.all_axes { "shortest" } else { "longest" };
        words.push_str(&format!(", minimum {edge} extent {} \u{b5}m", extent.um));
    } else if stored.rule.physical.is_some() {
        words.push_str(&format!(", minimum {} loaded voxels", built.key.specks.max(1)));
    }
    let s = &mut app.analysis.mask;
    if s.in_use.is_none() {
        s.only_inside = true;
    }
    s.in_use = Some(InUse { built, stored, words: words.clone() });
    s.rev += 1;
    if keep_rule {
        store_rule(app, Some(stored));
    }
    app.analysis.touch();
    app.state.info(format!("Mask in use: {words}."));
}

/// Keep the rule in the project (or take it out).
fn store_rule(app: &mut RvoxApp, rule: Option<MaskRule>) {
    let Some(w) = app.analysis.workspace.as_mut().filter(|w| !w.store().is_read_only()) else { return };
    let mut changed = false;
    if rule.is_some()
        && let Some(id) = &app.analysis.scan
        && let Some(scan) = w.store_mut().project_mut().datasets.iter_mut().find(|d| &d.id == id)
    {
        let entered = app.analysis.mask.ui.resolution_um;
        let resolution = (entered.is_finite() && entered > 0.0).then_some(entered);
        changed = scan.user_resolution_um != resolution;
        scan.user_resolution_um = resolution;
    }
    if !changed && w.store().project().mask == rule {
        return;
    }
    w.store_mut().project_mut().mask = rule;
    if let Err(e) = w.save() {
        app.state.error(format!("The rule of the mask could not be kept in the project: {e}"));
    }
}

fn scan_resolution(app: &RvoxApp) -> f64 {
    app.analysis.workspace.as_ref()
        .and_then(|w| w.store().dataset(app.analysis.scan.as_deref()?))
        .and_then(|scan| scan.user_resolution_um)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(0.0)
}

/// The rule of the open project.
fn project_rule(app: &RvoxApp) -> Option<MaskRule> {
    app.analysis.workspace.as_ref()?.store().project().mask
}

/// The project, its scan or the volume changed: the mask of before goes away, and the rule of the
/// project is offered or, on a small scan, run at once.
fn follow(app: &mut RvoxApp, ctx: &egui::Context) {
    if app.state.is_loading() {
        return;
    }
    let folder = app.analysis.workspace.as_ref().map(|w| w.store().folder().to_path_buf());
    let home = Some((folder, app.analysis.scan.clone(), app.state.volume_gen()));
    if app.analysis.mask.home == home {
        return;
    }
    let other_volume = app.analysis.mask.home.as_ref().map(|h| h.2) != home.as_ref().map(|h| h.2);
    app.analysis.mask.home = home;
    app.analysis.mask.ui.resolution_um = scan_resolution(app);
    let s = &mut app.analysis.mask;
    if other_volume {
        s.estimate = None;
        s.cache = cleanup::Cache::default();
        s.stop();
        s.shown = None;
        s.held = None;
        s.panes = Default::default();
        s.bars = None;
        if s.in_use.take().is_some() {
            s.rev += 1;
        }
    }
    let Some(stored) = project_rule(app).filter(|_| app.analysis.scan.is_some()) else { return };
    let s = &mut app.analysis.mask;
    if s.in_use.as_ref().is_some_and(|m| m.stored == stored) {
        return;
    }
    if s.in_use.take().is_some() {
        s.rev += 1;
    }
    let rule = stored.for_scan();
    // "Same numbers": this scan gets the limits, not the method that found them on another scan.
    s.ui = state_of(&MaskRule { rule, ..stored }, &s.ui);
    let voxels = app.state.volume.as_ref().map_or(0, |v| v.dims().voxels() as u64);
    if ready(app) && voxels <= QUICK_VOXELS[usize::from(rule.has_clean_up())] {
        make_again(app, ctx);
    }
}

/// Make the mask of this scan with the rule of the project.
fn make_again(app: &mut RvoxApp, ctx: &egui::Context) {
    let Some(stored) = project_rule(app) else { return };
    // "Same numbers": the rule of the scan is the one with fixed limits.
    let mut run = stored;
    run.rule = stored.for_scan();
    let Some(range) = range_of(app, &run.rule) else { return };
    let Some(volume) = app.state.volume.as_ref() else { return };
    let key = match Key::for_volume(&run.rule, range, volume) {
        Ok(rule) => rule,
        Err(e) => {
            app.state.error(format!("Cannot apply the stored mask. {e}"));
            return;
        }
    };
    if let Some(b) = app.analysis.mask.whole(&key).cloned() {
        act_with(app, ctx, b, stored, Then::Again);
        return;
    }
    start(app, ctx, run, key, Then::Again);
    if let Some(j) = app.analysis.mask.job.as_mut() {
        j.rule = stored;
    }
}

/// Rebuild an already applied rule from the validated volume, without storing it in the project.
pub(in crate::app) enum Recovery {
    Applied,
    Pending,
    Unavailable,
}

pub(in crate::app) fn recover_settings(app: &mut RvoxApp, ctx: &egui::Context, stored: MaskRule, only_inside: bool, resolution_um: f64) -> Recovery {
    let mut run = stored;
    run.rule = stored.for_scan();
    if !ready(app) || run.rule.check().is_err() {
        return Recovery::Unavailable;
    }
    let Some(range) = range_of(app, &run.rule) else { return Recovery::Unavailable };
    let Some(volume) = app.state.volume.as_ref() else { return Recovery::Unavailable };
    let Ok(key) = Key::for_volume(&run.rule, range, volume) else { return Recovery::Unavailable };
    let s = &mut app.analysis.mask;
    s.stop();
    s.ui = state_of(&run, &s.ui);
    s.ui.resolution_um = resolution_um;
    let then = Then::Recover { only_inside };
    if let Some(built) = s.whole(&key).cloned() {
        if built.kept <= 0.0 {
            return Recovery::Unavailable;
        }
        act_with(app, ctx, built, stored, then);
        Recovery::Applied
    } else {
        start(app, ctx, run, key, then);
        if let Some(j) = app.analysis.mask.job.as_mut() {
            j.rule = stored;
        }
        Recovery::Pending
    }
}

/// Once per frame.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    follow(app, ctx);
    if let Some(job) = &app.analysis.mask.job {
        let done = match job.rx.try_recv() {
            Ok(d) => Some(d),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(rvox_core::Error::other("the work stopped with an internal error"))),
        };
        if let Some(done) = done
            && let Some(job) = app.analysis.mask.job.take()
        {
            finish(app, ctx, job, done);
        }
    }
    app.analysis.mask.painting = is_open(app) && app.analysis.picture() == Picture::Slices;
    if is_open(app)
        && let Some((rule, key)) = present(app)
    {
        let busy = app.analysis.mask.ui.drag.is_some() || ctx.input(|i| i.pointer.any_down());
        let needed = !key.is_plain() || app.analysis.picture() == Picture::Volume;
        let s = &mut app.analysis.mask;
        if s.job.as_ref().is_some_and(|j| j.then == Then::Show && (j.key != key || !needed)) {
            // Of no use any more: the controls say something else.
            s.stop();
        }
        if !busy && needed && s.job.is_none() && s.held != Some(key) && s.whole(&key).is_none() {
            start(app, ctx, rule, key, Then::Show);
        }
    }
    if app.analysis.mask.job.is_some() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// Before a slice is shown: the picture of its kept voxels.
pub(super) fn prepare_slice(app: &mut RvoxApp, ctx: &egui::Context, volume: &Volume, slice: SliceRef) {
    if !app.analysis.mask.painting {
        return;
    }
    let Some((_, key)) = present(app) else { app.analysis.mask.panes = Default::default(); return };
    let generation = app.state.volume_gen();
    let s = &mut app.analysis.mask;
    let whole = s.whole(&key).cloned();
    let what = whole.as_ref().filter(|_| !key.is_plain()).map_or(What::Plain(key.range), |b| What::Whole(b.serial));
    let (w, h) = rvox_proc::slice_dims(volume, slice.axis);
    // A picture larger than the card takes, or too large to follow the mouse, gets fewer pixels.
    let most = ctx.input(|i| i.max_texture_side).max(1) as u32;
    let mut step = w.max(h).div_ceil(most).max(1);
    if s.ui.drag.is_some() {
        while u64::from(w.div_ceil(step)) * u64::from(h.div_ceil(step)) > DRAG_PIXELS {
            step += 1;
        }
    }
    let color = palette::mask_color(palette::current());
    let pane = &mut s.panes[axis_slot(slice.axis)];
    let preview = s.ui.preview_removed && whole.as_ref().is_some_and(|b| b.can_preview());
    let only_removed = preview && s.ui.removed_only;
    let now = PaneKey { slice, volume: generation, what, step, color, preview, only_removed };
    if pane.as_ref().is_some_and(|(k, _)| *k == now) {
        return;
    }
    let begun = Instant::now();
    let colors = (color, Color32::TRANSPARENT);
    let (pixels, size) = match whole.filter(|_| !key.is_plain()) {
        Some(b) if preview => {
            let filtered = b.before_growth.as_ref().unwrap_or(&b.mask);
            let (mut pixels, size) = rvox_proc::range_slice(volume, slice.axis, slice.index, key.range, step, (REMOVED, Color32::TRANSPARENT));
            let (kept, _) = rvox_proc::mask_slice(filtered, slice.axis, slice.index, step, (true, false));
            for (pixel, keep) in pixels.iter_mut().zip(kept) {
                if keep {
                    *pixel = if only_removed { Color32::TRANSPARENT } else { color };
                }
            }
            (pixels, size)
        }
        Some(b) => rvox_proc::mask_slice(&b.mask, slice.axis, slice.index, step, colors),
        None => rvox_proc::range_slice(volume, slice.axis, slice.index, key.range, step, colors),
    };
    let image = egui::ColorImage::new(size.map(|n| n as usize), pixels);
    // The first picture of a scan goes into the log, the others only for a developer.
    let level = if pane.is_none() { log::Level::Info } else { log::Level::Debug };
    let texture = match pane.take() {
        Some((_, mut t)) => {
            t.set(image, SLICE_TEXTURE_OPTIONS);
            t
        }
        None => ctx.load_texture(format!("mask_{}", axis_slot(slice.axis)), image, SLICE_TEXTURE_OPTIONS),
    };
    *pane = Some((now, texture));
    log::log!(level, "kept voxels of a slice of {w} x {h} voxels (every {step}) made in {:.1} ms", begun.elapsed().as_secs_f32() * 1000.0);
}

fn stage_words(stage: u8) -> &'static str {
    match stage {
        s if s == MaskStage::Specks as u8 => "Removing specks",
        s if s == MaskStage::Holes as u8 => "Filling holes",
        s if s == MaskStage::Grow as u8 => "Growing",
        _ => "Making the mask of the whole scan",
    }
}

fn view_of(app: &mut RvoxApp) -> MaskView {
    let why_not = if app.state.volume.is_none() {
        Some("Open a scan first.")
    } else if app.state.is_loading() || app.state.preview_only {
        Some("Wait until the full scan is loaded.")
    } else {
        None
    };
    if let Some(why) = why_not {
        return MaskView { why_not: Some(why.into()), ..Default::default() };
    }
    let spacing_um = app.state.volume.as_ref().filter(|v| v.meta.spacing_known).map(|v| v.spacing_um());
    let (rule, key, warning) = if let Some((rule, key)) = present(app) {
        (Some(rule), key, String::new())
    } else {
        // Keep the histogram and the active mask controls available when a draft lacks calibration.
        let Some(h) = app.state.histogram.as_ref() else {
            return MaskView { why_not: Some("This scan has no histogram.".into()), ..Default::default() };
        };
        let draft = rule_of(&app.analysis.mask.ui, h.voxel.max_value());
        let why = app.state.volume.as_ref().and_then(|v| draft.resolved(v).err()).map(|e| e.to_string()).unwrap_or_default();
        let range = range_of(app, &draft).unwrap_or(KeptRange::NOTHING);
        (None, Key::new(&draft, range), why)
    };
    let generation = app.state.volume_gen();
    let offer = project_rule(app)
        .filter(|_| app.analysis.scan.is_some() && app.analysis.mask.in_use.is_none())
        .map_or_else(String::new, |m| m.for_scan().words());
    let has_project = app.analysis.has_project() && app.analysis.scan.is_some();
    let resolution_changed = has_project && app.analysis.mask.ui.resolution_um != scan_resolution(app);
    let in_3d = in_3d(app);
    let Some(h) = app.state.histogram.as_ref() else { return MaskView::default() };
    let s = &mut app.analysis.mask;
    if s.bars.as_ref().is_none_or(|b| b.volume != generation) {
        s.bars = Some(bars_of(h, generation));
    }
    let whole = rule.and_then(|_| s.whole(&key).cloned());
    let (bars, from, to) = s.bars.as_ref().map(|b| (b.bars.clone(), b.from, b.to)).unwrap_or_default();
    MaskView {
        why_not: None,
        spacing_um,
        removed_color: REMOVED,
        preview_available: whole.as_ref().is_some_and(|b| b.can_preview()),
        cleanup_summary: whole.as_ref().and_then(|b| b.summary.clone()),
        bars,
        from,
        to,
        max_value: h.voxel.max_value(),
        range: (key.range.min <= key.range.max).then_some((key.range.min, key.range.max)),
        kept: whole.as_ref().map_or_else(|| fraction_in_range(h, key.range), |b| b.kept),
        kept_is_plain: whole.is_none() && !key.is_plain(),
        run: s.job.as_ref().map(|j| RunView { label: stage_words(j.stage.load(Ordering::Relaxed)).into(), fraction: None }),
        warning,
        in_use: s.in_use.as_ref().map_or_else(String::new, |m| m.words.clone()),
        same_as_in_use: !resolution_changed && s.in_use.as_ref().is_some_and(|m| Some(m.stored.for_scan()) == rule.map(|r| r.for_scan()) && m.built.key == key),
        offer,
        in_3d,
        color: palette::mask_color(palette::current()),
        has_project,
    }
}

fn estimate_tiles(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let Some((_, key)) = present(app) else { return };
    let (Some(model), model_rev, _) = app.analysis.train.model() else { return };
    let Some(volume) = app.state.volume.as_ref() else { return };
    if app.analysis.train.not_ready().is_some() {
        return;
    }
    let s = &mut app.analysis.mask;
    let Some(built) = s.whole(&key).cloned() else { return };
    let serial = built.serial;
    if s.estimate.as_ref().is_some_and(|e| (e.serial, e.model_rev) != (serial, model_rev)) {
        s.estimate = None;
    }
    if let Some(job) = s.estimate.as_mut() {
        if job.message.is_none() {
            match job.result.try_recv() {
                Ok(message) => job.message = Some(message),
                Err(TryRecvError::Disconnected) => job.message = Some("The estimate stopped.".into()),
                Err(TryRecvError::Empty) => ui.ctx().request_repaint_after(Duration::from_millis(150)),
            }
        }
        if let Some(message) = &job.message {
            ui.label(message);
        } else if rvox_ui_help::tip(ui.button("Cancel estimate"), "mask.tiles.cancel").clicked() {
            s.estimate = None;
        }
    } else if rvox_ui_help::tip(ui.add_enabled(s.job.is_none(), egui::Button::new("Estimate tile coverage")), "mask.tiles").clicked() {
        let voxel = volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
        let Some(plan) = rvox_train::TileEstimate::for_classifier(&model.at_voxel_size(voxel)) else { return };
        let cache = s.cache.clone();
        let (tx, result) = channel();
        let cancel = CancelToken::new();
        let token = cancel.clone();
        std::thread::spawn(move || {
            let message = cache.estimate(plan, &built, &token).unwrap_or_else(|e| e.to_string());
            let _ = tx.send(message);
        });
        s.estimate = Some(Estimate { serial, model_rev, cancel, result, message: None });
    }
}

/// The step Mask.
pub(super) fn step(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let view = view_of(app);
    if view.why_not.is_none()
        && let Some(step) = app.state.volume.as_ref().map(|v| v.meta.decimation).filter(|&s| s > 1)
    {
        rvox_ui_help::warn_line(
            ui,
            &format!("The scan is loaded at reduced resolution (1/{step}). The mask has this resolution too: one voxel of it stands for {step} x {step} x {step} voxels."),
        );
    }
    let action = mask_panel(ui, &view, &mut app.analysis.mask.ui);
    if view.why_not.is_none() {
        rvox_ui_help::advanced(ui, "mask", |ui| {
            mask_advanced(ui, &view, &mut app.analysis.mask.ui);
            estimate_tiles(app, ui);
        });
    }
    let Some(action) = action else { return };
    let ctx = ui.ctx().clone();
    ctx.request_repaint();
    match action {
        MaskAction::Use | MaskAction::Count => {
            let then = if action == MaskAction::Use { Then::Use } else { Then::Count };
            let Some((rule, key)) = present(app) else { return };
            match app.analysis.mask.whole(&key).cloned() {
                Some(b) => act_with(app, &ctx, b, rule, then),
                None => start(app, &ctx, rule, key, then),
            }
        }
        MaskAction::Clear => {
            let s = &mut app.analysis.mask;
            s.in_use = None;
            s.rev += 1;
            store_rule(app, None);
            app.analysis.touch();
            app.state.info("The mask is cleared. Training, prediction and the count use the whole scan.");
        }
        MaskAction::MakeAgain => make_again(app, &ctx),
        MaskAction::Show3d(on) => steps::look_at(app, if on { Picture::Volume } else { Picture::Slices }),
        MaskAction::Cancel => {
            let s = &mut app.analysis.mask;
            s.held = s.job.as_ref().map(|j| j.key);
            s.stop();
            app.state.info("Stopped: the mask was not made.");
        }
    }
}

pub(super) fn step_state(app: &RvoxApp) -> StepState {
    let s = &app.analysis.mask;
    if let Some(m) = &s.in_use {
        let lines = vec![StepLine { text: m.words.clone(), warn: false }];
        return StepState { lines, todo: String::new() };
    }
    let todo = if s.job.as_ref().is_some_and(|j| j.then != Then::Show) {
        "working"
    } else if app.analysis.scan.is_some() && project_rule(app).is_some() {
        "not made for this scan"
    } else {
        "none"
    };
    StepState { todo: todo.into(), ..Default::default() }
}

/// The line of the step Count about the mask; empty when there is nothing to say.
pub(super) fn count_line(app: &RvoxApp) -> String {
    if let Some(m) = &app.analysis.mask.in_use {
        return format!("Counts only inside the mask ({}).", m.words);
    }
    match project_rule(app).filter(|_| app.analysis.scan.is_some()) {
        Some(_) => "The project has a mask rule, but this scan has no mask yet: the whole scan is counted. Make the mask in step 1.".into(),
        None => String::new(),
    }
}

pub(super) fn close_status(app: &RvoxApp, warnings: &mut Vec<&'static str>) -> bool {
    let s = &app.analysis.mask;
    if s.in_use.as_ref().is_some_and(|mask| project_rule(app) != Some(mask.stored))
        && (!app.analysis.has_project() || app.analysis.read_only())
    {
        warnings.push("The mask in use has no writable project to keep its rule.");
    }
    let applying = s.job.as_ref().is_some_and(|job| matches!(job.then, Then::Use | Then::Count));
    if applying {
        warnings.push("The requested mask operation is still in progress.");
    }
    applying
}

pub(super) fn on_exit(app: &mut RvoxApp) {
    app.analysis.mask.stop();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::VoxelType;

    #[test]
    fn the_controls_and_the_rule_go_there_and_back() {
        let mut ui = MaskState::default();
        assert_eq!(rule_of(&ui, 255), ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above));
        for method in MaskMethod::ALL {
            for keep in [MaskKeep::Above, MaskKeep::Below, MaskKeep::Between] {
                (ui.method, ui.keep, ui.clusters) = (method, keep, 5);
                (ui.lower, ui.upper) = (40, 90);
                ui.choose_classes();
                let mut rule = rule_of(&ui, 255);
                rule.check().unwrap();
                (rule.min_object_voxels, rule.fill_holes, rule.grow_voxels) = (30, true, 2);
                let stored = MaskRule { rule, each: ForEachScan::SameNumbers, lower: 40, upper: 90 };
                let back = state_of(&stored, &ui);
                assert!(back.same_numbers);
                assert_eq!(rule_of(&back, 255), rule, "{method:?} {keep:?}");
            }
        }
        // A limit that the side does not use is not in the text of the rule.
        (ui.method, ui.keep) = (MaskMethod::Manual, MaskKeep::Above);
        let a = rule_of(&ui, 255);
        ui.upper = 7;
        assert_eq!(rule_of(&ui, 255), a);
        assert_eq!(a.kept_range(&[], 255), KeptRange { min: 40, max: 255 });
    }

    #[test]
    fn changing_calibration_invalidates_only_physical_selections() {
        let mut s = Screen::default();
        for physical in [false, true] {
            let mut rule = ThresholdRule::manual(Keep::Between, 70, 254);
            if physical {
                rule.set_physical(rvox_core::PhysicalMinimum::DiameterUm(20.0));
            }
            let stored = MaskRule { rule, each: ForEachScan::SameNumbers, lower: 70, upper: 254 };
            let key = Key::new(&rule, KeptRange { min: 70, max: 254 });
            let mask = Arc::new(BitMask::new(rvox_core::Dims::new(1, 1, 1)));
            let built = Arc::new(Built { key, mask, summary: None, before_growth: None, kept: 0.0, serial: 1 });
            s.in_use = Some(InUse { built, stored, words: String::new() });
            s.calibration_changed();
            assert_eq!(s.in_use.is_none(), physical);
        }
        assert_eq!(s.rev, 1);
    }

    #[test]
    fn physical_rule_round_trips_without_using_stale_voxel_count() {
        let ui = MaskState { specks: 500, physical: Some(rvox_core::PhysicalMinimum::DiameterUm(20.0)), ..Default::default() };
        let rule = rule_of(&ui, 255);
        assert_eq!(rule.min_object_voxels, 0);
        let stored = MaskRule { rule, each: ForEachScan::SameNumbers, lower: 70, upper: 254 };
        assert_eq!(stored.for_scan().physical, ui.physical);
        assert_eq!(rule_of(&state_of(&stored, &ui), 255), rule);
    }

    #[test]
    fn the_line_of_the_step() {
        let otsu = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
        assert_eq!(words_of(&otsu, KeptRange { min: 97, max: 255 }, 0.181), "Otsu \u{b7} from 97 \u{b7} 18 % kept");
    }

    #[test]
    fn bars_hold_every_voxel() {
        let mut bins = vec![0u64; 65536];
        for (i, b) in bins[1000..4000].iter_mut().enumerate() {
            *b = i as u64 % 7 + 1;
        }
        let h = Histogram { voxel: VoxelType::U16, bins };
        let b = bars_of(&h, 1);
        assert_eq!((b.from, b.to, b.bars.len()), (1000, 3999, BARS));
        assert_eq!(b.bars.iter().sum::<u64>(), h.total());
        let h = Histogram { voxel: VoxelType::U8, bins: vec![3; 256] };
        let b = bars_of(&h, 1);
        assert_eq!((b.from, b.to, b.bars), (0, 255, vec![3; 256]));
        // An empty histogram and one grey value.
        assert_eq!(bars_of(&Histogram { voxel: VoxelType::U16, bins: vec![0; 65536] }, 1).bars.len(), BARS);
        let mut bins = vec![0; 65536];
        bins[500] = 9;
        assert_eq!(bars_of(&Histogram { voxel: VoxelType::U16, bins }, 1).bars, [9]);
    }

    #[test]
    fn equal_voxels_have_equal_keys() {
        let range = KeptRange { min: 97, max: 255 };
        let mut otsu = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
        let manual = ThresholdRule::manual(Keep::Above, 97, 255);
        assert_eq!(Key::new(&otsu, range), Key::new(&manual, range));
        assert!(Key::new(&otsu, range).is_plain());
        otsu.min_object_voxels = 1;
        assert!(Key::new(&otsu, range).is_plain(), "specks under 1 voxel: none");
        otsu.grow_voxels = 1;
        assert!(!Key::new(&otsu, range).is_plain());
    }
}
