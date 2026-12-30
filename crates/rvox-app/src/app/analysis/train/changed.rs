//! "Changed by the neighbours" of the step Check: the count for the slice in view and for the whole scan,
//! the warning when the check says nothing about a change, and the tint on the slices.
//!
//! The first pass and the result of a slice come with its prediction, so the slice costs nothing more. The
//! whole scan is a run like that of a count, but no label leaves the card.

use super::super::{count::job::Running, with_all_cards};
use super::Screen;
use super::overlay::put;
use super::setup;
use crate::slicetab::axis_slot;
use rvox_core::{BitMask, CancelToken, ClassDef, LabelReduction, PixelClassifier, Progress, Volume, VoxelBox};
use rvox_measure::{Axis, SliceRef};
use rvox_train::{Changes, Compute, Inside, Move, Predictor, ScanRequest, classify_scan_inside, not_checked};
use rvox_ui_analysis::common::share_text;
use rvox_ui_analysis::{ChangedAction, ChangedView, MoveView, RunView, ShareView, move_words};
use rvox_ui_slice::{OverlayLayer, overlay_image};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Slices with many changes that the button steps through.
const STOPS: usize = 12;
/// Opacity of the tint: the grey values stay visible under it.
const TINT: f32 = 0.85;

/// What a tint was made from: slice, prediction, change, colour.
type TintKey = (SliceRef, u64, Option<(usize, usize)>, [u8; 3]);

/// The count over the scan that runs. Dropping it stops the count.
struct Run {
    cancel: CancelToken,
    progress: Progress,
    result: Receiver<Result<Changes, String>>,
    model_rev: u64,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// The state of the part.
#[derive(Default)]
pub(super) struct Changed {
    /// The switch "Show changed voxels".
    pub show: bool,
    /// The step Check is on the screen: it needs the classes of the slice, also when they are not drawn.
    pub in_view: bool,
    /// Only this change is tinted: class indices of the first pass and of the result.
    only: Option<(usize, usize)>,
    /// The changes of the whole scan with the classifier of that number.
    scan: Option<(u64, Changes)>,
    run: Option<Run>,
    error: Option<String>,
    tints: [Option<(TintKey, Option<egui::TextureHandle>)>; 3],
}

impl Changed {
    /// The classes, the mask or the scan changed: what was counted is of no use.
    pub fn forget(&mut self) {
        *self = Self { show: self.show, ..Default::default() };
    }
}

fn percent(share: f32) -> String {
    format!("{:.0} %", share * 100.0)
}

/// The name of a class.
fn name(classes: &[ClassDef], k: usize) -> String {
    classes.get(k).map_or_else(|| format!("Class {}", k + 1), |c| c.name.clone())
}

/// "Background to Hair 27 %".
pub(in crate::app) fn words_of(classes: &[ClassDef], m: &Move) -> String {
    move_words(&name(classes, m.from), &name(classes, m.to), m.share)
}

/// What the neighbours changed in a stored result: "31 % of the voxels changed (Background to Hair 27 %)".
pub(in crate::app) fn changed_words(s: &rvox_core::ResultSummary) -> Option<String> {
    let share = share_text(s.changed?);
    Some(if s.changed_most.is_empty() { format!("{share} of the voxels changed") } else { format!("{share} of the voxels changed ({})", s.changed_most) })
}

/// One sentence about the changes of a scan.
pub(super) fn scan_words(classes: &[ClassDef], c: &Changes) -> String {
    let most = c.moves().first().map(|m| format!(" ({})", words_of(classes, m))).unwrap_or_default();
    format!("{} of the scan changed{most}", share_text(c.share()))
}

fn share_view(classes: &[ClassDef], c: &Changes) -> ShareView {
    let color = |k: usize| classes.get(k).map_or([128; 3], |c| c.color);
    let view = |m: &Move| MoveView { from: m.from, to: m.to, names: [m.from, m.to].map(|k| name(classes, k)), colors: [m.from, m.to].map(color), share: m.share };
    ShareView { share: c.share(), moves: c.moves().iter().take(rvox_ui_analysis::changed::ROWS).map(view).collect() }
}

/// The text of the warning. `of`: "this slice" or "the scan".
fn warning(by: &str, of: &str, classes: &[ClassDef], changes: &Changes, checked: &Changes, m: &Move) -> String {
    let covered = checked.get(m.from, m.to);
    let check = if covered == 0 {
        "The check covers 0 of those voxels: its number says nothing about this change.".to_string()
    } else {
        format!("Only {covered} of the {} checked voxels changed like this: its number says little about this change.", checked.voxels())
    };
    let what = if is_most(changes, m) {
        format!("{by} changed {} of {of} ({}).", share_text(changes.share()), words_of(classes, m))
    } else {
        // Other changes are larger, and the check knows them: "those voxels" are the ones of this change.
        format!("{by} changed {} of {of}. A part of it is {}.", share_text(changes.share()), words_of(classes, m))
    };
    format!("{what} {check} Look at the slice, or paint some voxels there and check again.")
}

/// Nearly all that changed (four fifths) made this move.
fn is_most(changes: &Changes, m: &Move) -> bool {
    m.share >= 0.8 * changes.share()
}

/// A change that the check does not cover, where it was found.
pub(super) struct Uncovered {
    /// Of all changes when they are nearly this one alone, else of this one.
    pub share: f64,
    text: String,
}

impl Screen {
    /// "Use the neighbours" is on, and the classifier follows it.
    fn neighbours_in_use(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.classifier().is_some_and(|c| !c.neighbours.is_off()))
    }

    /// The prediction of a slice is needed for the part, also when its colours are off.
    pub(super) fn wants_changes(&self) -> bool {
        self.neighbours_in_use() && (self.changed.in_view || self.changed.show)
    }

    /// What the neighbours changed in a slice, when its classes are there.
    fn slice_changes(&self, slice: SliceRef) -> Option<&Changes> {
        let stored = self.panes[axis_slot(slice.axis)].stored.as_ref()?;
        // While the first pass stands in for both, there is nothing to compare yet.
        (stored.slice == slice && stored.model_rev == self.model_rev && !stored.first_only).then_some(())?;
        stored.prediction.changes.as_ref()
    }

    pub(super) fn scan_changes(&self) -> Option<&Changes> {
        self.changed.scan.as_ref().filter(|s| s.0 == self.model_rev).map(|s| &s.1)
    }

    /// What made the changes, for the start of a sentence.
    fn changed_by(&self) -> &'static str {
        let neighbours = self.session.as_ref().map(|s| s.neighbours()).unwrap_or_default();
        match (neighbours.second_pass(), neighbours.smoothing() > 0) {
            (true, true) => "The second pass with the smoothing",
            (true, false) => "The second pass",
            _ => "The smoothing",
        }
    }

    /// The largest change that the checks of this setting do not cover: in the slice in view, else in the
    /// scan (counted, else in the sample of the check).
    pub(super) fn uncovered(&self, slice: SliceRef) -> Option<Uncovered> {
        if !self.neighbours_in_use() {
            return None;
        }
        let checked = self.tested_changes()?;
        let classes = self.session.as_ref()?.classes();
        let places = [("this slice", self.slice_changes(slice)), ("the scan", self.scan_changes().or_else(|| self.sampled_changes()))];
        places.into_iter().find_map(|(of, changes)| {
            let changes = changes?;
            let m = not_checked(changes, &checked)?;
            let share = if is_most(changes, &m) { changes.share() } else { m.share };
            Some(Uncovered { share, text: warning(self.changed_by(), of, classes, changes, &checked, &m) })
        })
    }

    /// The words behind the number of a check in the closed step, and whether they warn:
    /// "31 % changed, not checked".
    pub(super) fn changed_line(&self, slice: SliceRef) -> Option<(String, bool)> {
        if let Some(u) = self.uncovered(slice) {
            return Some((format!("{} changed, not checked", share_text(u.share)), true));
        }
        let c = self.scan_changes().or_else(|| self.sampled_changes()).filter(|_| self.neighbours_in_use())?;
        Some((format!("{} changed", share_text(c.share())), false))
    }

    pub(super) fn changed_view(&self, slice: SliceRef) -> Option<ChangedView> {
        if !self.neighbours_in_use() {
            return None;
        }
        let session = self.session.as_ref()?;
        let classes = session.classes();
        let color = crate::palette::changed_color(crate::palette::current());
        Some(ChangedView {
            by: self.changed_by().into(),
            slice: self.slice_changes(slice).map(|c| share_view(classes, c)),
            scan: self.scan_changes().map(|c| share_view(classes, c)),
            scan_name: if session.inside().is_some() { "Inside the mask" } else { "Whole scan" }.into(),
            running: self.changed.run.as_ref().map(|r| RunView { label: "Counting the changes of the whole scan...".into(), fraction: (r.progress.total() > 0).then(|| r.progress.fraction()) }),
            checked: self.tested_changes().map(|c| (c.changed(), c.voxels())),
            warning: self.uncovered(slice).map(|u| u.text),
            show: self.changed.show,
            color: [color.r(), color.g(), color.b()],
            only: self.changed.only,
            can_step: self.scan_changes().is_some_and(|c| c.changed() > 0),
            error: self.changed.error.clone(),
        })
    }

    /// The next slice with many changes in the plane of `slice`, after the last one the first.
    pub(super) fn next_changed(&self, slice: SliceRef) -> Option<u32> {
        let axis = match slice.axis {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        };
        let stops = self.scan_changes()?.busy_slices(axis, STOPS);
        stops.iter().copied().find(|&s| s > slice.index).or(stops.first().copied())
    }

    /// Start the count over the whole scan, or the mask, in a thread.
    pub(super) fn count_changes(&mut self, compute: Compute) {
        let Some(session) = &self.session else { return };
        let Some(classifier) = session.classifier().cloned() else { return };
        let (volume, inside) = (session.volume().clone(), session.inside());
        let (cancel, progress) = (CancelToken::new(), Progress::default());
        let (stop, of) = (cancel.clone(), progress.clone());
        let (send, result) = channel();
        self.changed.error = None;
        let started = std::thread::Builder::new().name("rvox-changes".into()).spawn(move || {
            let job = rvox_session::Job::start("count what the neighbours changed in the scan");
            let done = count(&classifier, compute, &volume, inside.as_deref(), &stop, &of);
            job.result(&done);
            let _ = send.send(done);
        });
        match started {
            Ok(_) => self.changed.run = Some(Run { cancel, progress, result, model_rev: self.model_rev }),
            Err(e) => self.changed.error = Some(format!("The count could not start: {e}")),
        }
        self.repaint();
    }

    /// Take the count when it is ready. True while one runs.
    pub(super) fn poll_changes(&mut self) -> bool {
        let Some(run) = &self.changed.run else { return false };
        if run.model_rev != self.model_rev {
            // Of a classifier that is gone.
            self.changed.run = None;
            return false;
        }
        match run.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(c)) => self.changed.scan = Some((run.model_rev, c)),
            Ok(Err(e)) => self.changed.error = Some(e),
            Err(TryRecvError::Disconnected) => self.changed.error = Some("The count stopped because of an internal error.".into()),
        }
        self.changed.run = None;
        self.repaint();
        false
    }

    /// Make the tint of a slice when something it depends on changed.
    pub(super) fn prepare_tint(&mut self, ctx: &egui::Context, slice: SliceRef) {
        let plane = axis_slot(slice.axis);
        let stored = self.panes[plane].stored.as_ref().filter(|s| s.slice == slice && self.changed.show);
        let Some((stored, first)) = stored.and_then(|s| Some((s, s.prediction.first.as_ref()?))) else {
            self.changed.tints[plane] = None;
            return;
        };
        let c = crate::palette::changed_color(crate::palette::current());
        let key = (slice, stored.serial, self.changed.only, [c.r(), c.g(), c.b()]);
        let slot = &mut self.changed.tints[plane];
        if slot.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let s = first.size.map(|v| v as usize);
        let size = match slice.axis {
            Axis::X => [s[1], s[2]],
            Axis::Y => [s[0], s[2]],
            Axis::Z => [s[0], s[1]],
        };
        let marks = marked(&first.data, &stored.prediction.labels.data, self.changed.only);
        let fits = size[0].max(size[1]) <= ctx.input(|i| i.max_texture_side);
        let picture = (fits && marks.contains(&1)).then(|| overlay_image(&marks, size, &[[c.r(), c.g(), c.b(), 255]]));
        let mut texture = slot.take().and_then(|(_, t)| t);
        put(ctx, &mut texture, &format!("train_changed_{plane}"), picture);
        *slot = Some((key, texture));
    }

    /// The tint of a slice.
    pub(super) fn tint(&self, slice: SliceRef) -> Option<OverlayLayer<'_>> {
        let (key, texture) = self.changed.tints[axis_slot(slice.axis)].as_ref()?;
        texture.as_ref().filter(|_| key.0 == slice && self.changed.show).map(|texture| OverlayLayer { texture, opacity: TINT })
    }

    /// The line of a check in the run log.
    pub(super) fn check_words(&self, report: &rvox_train::CheckReport) -> String {
        let classes = self.session.as_ref().map_or(&[][..], |s| s.classes());
        let what = match &report.kind {
            rvox_train::CheckKind::Strokes => "held-out strokes".to_string(),
            rvox_train::CheckKind::Scan { id, .. } => format!("scan {id}"),
        };
        let c = &report.score.confusion;
        let mut line = format!("check of {what}, neighbours {}: {} right on {} voxels", report.neighbours.words(), c.accuracy().map_or("-".into(), percent), c.total());
        if let (Some(scan), Some(tested)) = (&report.changes, &report.score.changes) {
            line.push_str(&format!("; about {}, {} of the checked voxels", scan_words(classes, scan), tested.changed()));
            line.push_str(if not_checked(scan, tested).is_some() { "; NOT covered by the check" } else { "" });
        }
        line
    }
}

/// 1 for each voxel that changed (as `only` says), else 0.
fn marked(first: &[u8], last: &[u8], only: Option<(usize, usize)>) -> Vec<u8> {
    let wanted = |a: u8, b: u8| only.is_none_or(|(from, to)| (usize::from(a), usize::from(b)) == (from + 1, to + 1));
    first.iter().zip(last).map(|(&a, &b)| u8::from(a != b && a != 0 && b != 0 && wanted(a, b))).collect()
}

/// The run over the scan.
fn count(classifier: &PixelClassifier, compute: Compute, volume: &Volume, mask: Option<&BitMask>, cancel: &CancelToken, progress: &Progress) -> Result<Changes, String> {
    // "Run on all" waits while this runs: one run over a whole scan at a time.
    let _running = Running::start();
    let failed = |e: rvox_core::Error| format!("The changes could not be counted: {e}");
    let predictor = Predictor::new(classifier, &with_all_cards(compute), setup::feature_window()).map_err(failed)?;
    let request = ScanRequest { volume, region: VoxelBox::of_dims(volume.dims()), file: None, show: None, focus: None };
    let inside = mask.map(|mask| Inside { mask, skipped: None });
    let run = classify_scan_inside(&predictor, request, LabelReduction::new(1), inside, cancel, Some(progress)).map_err(failed)?;
    match run.changes {
        Some(c) if run.complete => Ok(c),
        _ => Err("cancelled".into()),
    }
}

/// What a control of the part asked for.
pub(super) fn act(app: &mut super::RvoxApp, action: ChangedAction) {
    let slice = app.slice.slice_ref();
    match action {
        ChangedAction::Show(on) => app.analysis.train.changed.show = on,
        ChangedAction::Only(only) => {
            app.analysis.train.changed.only = only;
            // A click on a row wants to see it.
            app.analysis.train.changed.show |= only.is_some();
        }
        ChangedAction::CountScan => {
            let compute = super::super::compute(app);
            app.analysis.train.count_changes(compute);
        }
        ChangedAction::CancelScan => app.analysis.train.changed.run = None,
        ChangedAction::NextSlice => {
            if let Some(index) = app.analysis.train.next_changed(slice)
                && let Some(volume) = &app.state.volume
            {
                app.analysis.train.changed.show = true;
                app.slice.set_index_of(slice.axis, index, volume);
            }
        }
        ChangedAction::PaintHere => {
            // The step switches the tools off; then the brush goes on as with a click on "Paint".
            super::super::steps::open(app, super::Step::Train);
            super::super::steps::look_at(app, super::Picture::Slices);
            let train = &mut app.analysis.train;
            train.changed.show = true;
            train.classifier_ui.tool = rvox_ui_analysis::BrushTool::Brush;
            train.classifier_ui.show_labels = true;
            train.paint_on = !train.frozen;
        }
    }
    app.analysis.train.repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tint_marks_changed_voxels_and_one_change() {
        let (first, last) = ([1, 1, 2, 3, 0, 2], [1, 2, 2, 1, 0, 1]);
        assert_eq!(marked(&first, &last, None), [0, 1, 0, 1, 0, 1]);
        assert_eq!(marked(&first, &last, Some((0, 1))), [0, 1, 0, 0, 0, 0]);
    }

    #[test]
    fn the_warning_names_the_change_and_what_the_check_saw() {
        let classes: Vec<ClassDef> = ["Hair", "Background"].iter().map(|n| ClassDef { name: (*n).into(), color: [0; 3] }).collect();
        let mut changes = Changes::new(2);
        for i in 0..100 {
            changes.add(1, usize::from(i >= 27));
        }
        let mut checked = Changes::new(2);
        checked.add(1, 1);
        let m = not_checked(&changes, &checked).unwrap();
        let text = warning("The second pass", "this slice", &classes, &changes, &checked, &m);
        assert_eq!(
            text,
            "The second pass changed 27 % of this slice (Background to Hair 27 %). The check covers 0 of those voxels: its number says nothing about this change. Look at the slice, or paint some voxels there and check again."
        );
        // A small one beside a large one that is covered.
        for _ in 0..40 {
            changes.add(0, 1);
        }
        let text = warning("The second pass", "this slice", &classes, &changes, &checked, &m);
        assert!(text.starts_with("The second pass changed 48 % of this slice. A part of it is Background to Hair 27 %. The check covers 0"), "{text}");
    }
}
