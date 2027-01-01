//! "Propose classes" on the screen: the window, the work in threads, the colours of the groups on
//! the slices, and the step from groups to classes with painted labels.
//!
//! A proposal belongs to the open scan. With a project it is kept in `labels/<scan>.proposal.json`
//! and comes back when the window is opened again; without one it lasts as long as the scan is
//! open. Nothing here trains a classifier.

use super::overlay::{Pane, Stored};
use super::{Screen, Target, brush, setup};
use crate::app::RvoxApp;
use crate::app::analysis::{Step, compute, with_all_cards};
use crate::slicetab::{ORTHO_PANES, axis_slot};
use rvox_core::{BitMask, CancelToken, ClassDef, FeatureKind, FeatureSet, Progress};
use rvox_measure::SliceRef;
use rvox_train::{Compute, Predictor, Prediction, ProposeRequest, Proposal, feature_set_um, propose, seed_voxels};
use rvox_ui_analysis::{ProposeAction, ProposeGroupView, ProposeState, ProposeView, RunView, propose_window};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A changed name or tick is written to the project after this time without another change.
const SAVE_AFTER: Duration = Duration::from_secs(1);
/// A slice must stay this long before its groups are asked for while another slice is in work.
const SETTLE: Duration = Duration::from_millis(150);

/// Work in a thread. Dropping it cancels it.
struct Job<T> {
    rx: Receiver<rvox_core::Result<T>>,
    cancel: CancelToken,
    progress: Progress,
}

impl<T: Send + 'static> Job<T> {
    fn start(ctx: Option<egui::Context>, work: impl FnOnce(&CancelToken, &Progress) -> rvox_core::Result<T> + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let (cancel, progress) = (CancelToken::new(), Progress::default());
        let (stop, report) = (cancel.clone(), progress.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work(&stop, &report));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        Self { rx, cancel, progress }
    }

    /// The result, when it is there.
    fn poll(&self) -> Option<rvox_core::Result<T>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(rvox_core::Error::other("the work stopped with an internal error"))),
        }
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// The mask that a proposal was made in.
#[derive(Clone)]
pub(super) struct Within {
    pub mask: Arc<BitMask>,
    /// Its rule, to know it again.
    text: String,
}

/// The groups of a slice that are being made.
struct SliceJob {
    slice: SliceRef,
    rev: u64,
    job: Job<Prediction>,
}

/// The rule of the proposal of this number, on the graphics card.
type Ready = (u64, Arc<Predictor>);

/// The state of "Propose classes".
#[derive(Default)]
pub(super) struct Propose {
    open: bool,
    /// The window is up in this frame: it is open and the step Train is on the screen.
    visible: bool,
    ui: ProposeState,
    proposal: Option<Proposal>,
    within: Option<Within>,
    /// Goes up when the group of a voxel can have changed.
    rev: u64,
    /// The place in the project that was looked at for a stored proposal.
    looked: Option<Option<PathBuf>>,
    /// Not saved yet, since then.
    unsaved: Option<Instant>,
    finding: Option<Job<(Proposal, Option<Within>)>>,
    /// The search for the voxels that become labels.
    labels: Option<Job<Vec<Vec<[u32; 3]>>>>,
    slice: Option<SliceJob>,
    /// The rule on the graphics card, for the slices.
    ready: Arc<Mutex<Option<Ready>>>,
    panes: [Pane; 3],
    serial: u64,
    on_screen: (Vec<SliceRef>, Option<Instant>),
    /// The slices could not be coloured with the groups of this number.
    failed: Option<u64>,
    message: Option<String>,
}

fn path_of(target: &Target) -> PathBuf {
    target.labels.with_extension("proposal.json")
}

impl Propose {
    /// The groups colour the slices now, in place of the prediction.
    pub fn is_shown(&self) -> bool {
        self.visible && self.ui.show && self.proposal.is_some()
    }

    /// The groups of a slice are in work.
    pub fn is_colouring(&self) -> bool {
        self.slice.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn texture(&self, slice: SliceRef) -> Option<&egui::TextureHandle> {
        self.panes[axis_slot(slice.axis)].prediction_texture(slice)
    }

    /// The proposal, the mask that it was made in, and its number.
    pub fn current(&self) -> Option<(&Proposal, Option<&Within>, u64)> {
        self.proposal.as_ref().map(|p| (p, self.within.as_ref(), self.rev))
    }

    fn changed(&mut self) {
        self.rev += 1;
        self.slice = None;
        self.failed = None;
        self.unsaved = Some(Instant::now());
    }

    fn busy(&self) -> bool {
        self.finding.is_some() || self.labels.is_some()
    }

    pub(super) fn has_unsaved_changes(&self) -> bool {
        self.unsaved.is_some() && self.proposal.is_some()
    }

    /// Forget the scan. What the user chose in the window stays.
    pub fn close(&mut self) {
        let (ui, rev, serial) = (ProposeState { selected: Vec::new(), ..self.ui.clone() }, self.rev + 1, self.serial);
        *self = Self { ui, rev, serial, ..Default::default() };
    }

    /// Write a proposal that is not saved yet.
    pub fn save(&mut self, target: Option<&Target>) -> Result<(), String> {
        if self.unsaved.is_none() {
            return Ok(());
        }
        let (Some(target), Some(p)) = (target, &self.proposal) else { return Ok(()) };
        self.unsaved = Some(Instant::now());
        let path = path_of(target);
        let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        folder.map_err(|e| e.to_string()).and_then(|()| p.save(&path).map_err(|e| e.to_string()))
            .map_err(|e| format!("The proposed groups could not be saved: {e}"))?;
        self.unsaved = None;
        Ok(())
    }

    /// Take the stored proposal of the scan when the window needs one. `mask`: the mask of now.
    pub(super) fn load(&mut self, target: Option<&Target>, voxel_um: f64, mask: Option<Within>) {
        let path = target.map(path_of);
        if self.looked.as_ref() == Some(&path) {
            return;
        }
        self.looked = Some(path.clone());
        let Some(path) = path.filter(|p| p.is_file()) else {
            if self.proposal.is_some() {
                // The scan came into a project after its groups were found.
                self.unsaved = Some(Instant::now());
            }
            return;
        };
        if self.proposal.is_some() {
            return;
        }
        match Proposal::load(&path) {
            Ok(p) => {
                self.ui.k = p.k;
                self.within = mask.filter(|m| p.mask.as_ref() == Some(&m.text));
                self.proposal = Some(p.at_voxel_size(voxel_um));
                self.changed();
                self.unsaved = None;
            }
            Err(e) => self.message = Some(format!("The stored groups of this scan are not used: {e}")),
        }
    }
}

impl Propose {
    /// The mask of a stored proposal is made after the scan is opened: take it when it is there.
    fn find_mask(&mut self, mask: Option<Within>) {
        let wanted = self.proposal.as_ref().and_then(|p| p.mask.as_ref()).filter(|_| self.within.is_none());
        if let Some(mask) = mask.filter(|m| wanted == Some(&m.text)) {
            let unsaved = self.unsaved;
            self.within = Some(mask);
            self.changed();
            self.unsaved = unsaved;
        }
    }
}

/// The colours of `n` groups: those that the classes of these groups will get. They follow the
/// palette in force.
fn colours(classes: &[ClassDef], n: usize) -> Vec<[u8; 3]> {
    let mut all = classes.to_vec();
    (0..n)
        .map(|_| {
            let c = setup::new_class(&all);
            all.push(c.clone());
            c.color
        })
        .collect()
}

impl Screen {
    /// The class list that the groups are added to. The list of a new session, with its first names
    /// and nothing painted in this scan or in another scan of the project, was chosen by nobody: the
    /// groups take its place.
    fn classes_to_keep(&self) -> Vec<ClassDef> {
        let Some(s) = &self.session else { return Vec::new() };
        let others = self.worker.is_reading() || self.others.iter().any(|o| !o.is_empty());
        let first_names = s.classes().iter().map(|c| &c.name).eq(setup::default_classes().iter().map(|c| &c.name));
        let untouched = first_names && !others && s.labels().is_empty() && s.classifier().is_none();
        if untouched { Vec::new() } else { s.classes().to_vec() }
    }

    /// The groups with their names and colours, as classes.
    pub(in crate::app::analysis) fn groups_as_classes(&self) -> Vec<ClassDef> {
        let Some(p) = &self.propose.proposal else { return Vec::new() };
        let kept = self.classes_to_keep();
        let colours = colours(&kept, p.groups.len());
        // A group with the name of a class that is there has its colour.
        let color = |name: &str, or| kept.iter().find(|c| c.name == name).map_or(or, |c| c.color);
        p.groups.iter().zip(colours).map(|(g, c)| ClassDef { name: g.name.clone(), color: color(g.name.trim(), c) }).collect()
    }

    /// The proposal for the run over the whole scan, its mask and its number.
    pub(in crate::app::analysis) fn proposal(&self) -> Option<(Proposal, Option<Arc<BitMask>>, u64)> {
        self.propose.current().map(|(p, within, rev)| (p.clone(), within.map(|w| w.mask.clone()), rev))
    }

    pub(in crate::app) fn is_propose_open(&self) -> bool {
        self.propose.is_open()
    }

    /// The features of a new proposal.
    fn propose_features(&self) -> FeatureSet {
        let Some(session) = &self.session else { return FeatureSet::default() };
        if self.propose.ui.grey_only {
            // The smoothed grey value at 1 voxel.
            let voxel = setup::voxel_um(session.volume());
            return feature_set_um(&[(FeatureKind::Smoothed, voxel)], voxel, session.features().neighbourhood);
        }
        session.features().clone()
    }

    fn propose_request(&self, features: FeatureSet, mask: Option<Arc<BitMask>>) -> Option<ProposeRequest> {
        let s = self.session.as_ref()?;
        Some(ProposeRequest { volume: s.volume().clone(), mask, features, window: s.window(), k: self.propose.ui.k })
    }

    /// Look for groups, in a thread.
    pub(super) fn start_propose(&mut self, within: Option<Within>, compute: Compute) {
        let Some(request) = self.propose_request(self.propose_features(), within.as_ref().map(|w| w.mask.clone())) else { return };
        self.propose.message = None;
        self.propose.finding = Some(Job::start(self.ctx.clone(), move |cancel, progress| {
            let d = request.volume.dims();
            let job = rvox_session::Job::start(format!(
                "propose {} groups for a scan of {} x {} x {} voxels, {} feature values{}",
                request.k,
                d.x,
                d.y,
                d.z,
                request.features.channels(),
                if within.is_some() { ", inside the mask" } else { "" }
            ));
            let done = propose(&request, &with_all_cards(compute), cancel, Some(progress));
            match &done {
                Ok((p, t)) => job.ok(format!("{} voxels looked at, features {:.1} s, e-means {:.1} s", p.samples, t.sample, t.cluster)),
                Err(e) => job.failed(e),
            }
            done.map(|(mut p, _)| {
                p.mask = within.as_ref().map(|w| w.text.clone());
                (p, within)
            })
        }));
    }

    /// Choose the voxels that become labels, in a thread. `slice`: the slice on screen.
    pub(super) fn start_labels(&mut self, slice: SliceRef, compute: Compute) {
        let Some((p, mask, _)) = self.proposal() else { return };
        let Some(request) = self.propose_request(p.features.clone(), mask) else { return };
        let region = brush::slice_region(slice, request.volume.dims());
        self.propose.message = None;
        self.propose.labels = Some(Job::start(self.ctx.clone(), move |cancel, _| {
            let job = rvox_session::Job::start(format!("choose labels for {} groups", p.groups.len()));
            let done = seed_voxels(&p, &request, region, &with_all_cards(compute), cancel);
            match &done {
                Ok(v) => job.ok(format!("{} voxels", v.iter().map(Vec::len).sum::<usize>())),
                Err(e) => job.failed(e),
            }
            done
        }));
    }

    /// Make classes of the ticked groups and paint `voxels` (of each group) with them. Voxels that
    /// the user painted stay as they are. One Undo takes the new labels away. Gives the line for
    /// the status bar.
    pub(super) fn use_groups(&mut self, voxels: &[Vec<[u32; 3]>]) -> Option<String> {
        let groups = self.groups_as_classes();
        let ticked: Vec<bool> = self.propose.proposal.as_ref()?.groups.iter().map(|g| g.ticked).collect();
        let mut classes = self.classes_to_keep();
        let mut labels: Vec<(u8, &[[u32; 3]])> = Vec::new();
        for ((mut group, ticked), voxels) in groups.into_iter().zip(ticked).zip(voxels) {
            if !ticked {
                continue;
            }
            group.name = group.name.trim().to_string();
            if group.name.is_empty() {
                group.name = setup::new_class(&classes).name;
            }
            // Two groups of one name, or a class of that name: one class.
            let place = classes.iter().position(|c| c.name == group.name).unwrap_or_else(|| {
                classes.push(group);
                classes.len() - 1
            });
            labels.push((u8::try_from(place + 1).ok()?, voxels));
        }
        let first = usize::from(labels.first()?.0) - 1;
        let used = labels.iter().map(|l| l.0).collect::<std::collections::BTreeSet<_>>().len();
        let session = self.session.as_mut()?;
        session.set_classes(classes);
        let map = session.labels_mut();
        map.begin_stroke();
        let mut painted = 0;
        for (label, voxels) in labels {
            let free: Vec<[u32; 3]> = voxels.iter().copied().filter(|&[x, y, z]| map.get(x, y, z) == 0).collect();
            painted += map.paint_voxels(&free, label);
        }
        map.end_stroke();
        self.training = None;
        self.classifier_ui.active = first;
        self.classifier_ui.show_labels = true;
        self.setup_changed();
        self.labels_changed();
        self.propose.open = false;
        log::info!(target: rvox_session::STEP, "proposed groups used as {used} classes, {painted} labelled voxels");
        Some(format!("{used} classes with {painted} labelled voxels. Correct them with the brush, then click Train now."))
    }

    /// Ask for the groups of the next slice on screen that has none.
    fn color_slices(&mut self, slices: Vec<SliceRef>, compute: impl FnOnce() -> Compute) {
        let s = &mut self.propose;
        if s.on_screen.0 != slices {
            s.on_screen = (slices, Some(Instant::now()));
        }
        let (rev, Some(session)) = (s.rev, &self.session) else { return };
        let Some(p) = s.proposal.as_ref().filter(|_| s.failed != Some(rev)) else { return };
        let need = s.on_screen.0.iter().copied().find(|&at| s.panes[axis_slot(at.axis)].stored.as_ref().is_none_or(|p| p.slice != at || p.model_rev != rev));
        let Some(slice) = need else { return };
        if let Some(running) = &s.slice {
            let wanted = running.rev == rev && s.on_screen.0.contains(&running.slice);
            if wanted || s.on_screen.1.is_some_and(|t| t.elapsed() < SETTLE) {
                return;
            }
        }
        let (volume, window, compute, ready) = (session.volume().clone(), session.window(), compute(), s.ready.clone());
        let (p, mask) = (p.clone(), s.within.as_ref().map(|w| w.mask.clone()));
        let color = move |cancel: &CancelToken, region| {
            let known = ready.lock().unwrap_or_else(PoisonError::into_inner).as_ref().filter(|r| r.0 == rev).map(|r| r.1.clone());
            let predictor = match known {
                Some(p) => p,
                None => {
                    let made = Arc::new(Predictor::of_groups(&p, &compute, window)?);
                    *ready.lock().unwrap_or_else(PoisonError::into_inner) = Some((rev, made.clone()));
                    made
                }
            };
            let mut done = predictor.classify(&volume, region, cancel)?;
            if let Some(m) = mask {
                m.clear_outside(region, &mut done.labels.data)?;
            }
            Ok(done)
        };
        let region = brush::slice_region(slice, session.volume().dims());
        let job = Job::start(self.ctx.clone(), move |cancel, _| {
            let job = rvox_session::Job::start(format!("proposed groups of a slice, {:?} voxels", region.size));
            let done = color(cancel, region);
            job.result(&done);
            done
        });
        s.slice = Some(SliceJob { slice, rev, job });
    }

    /// Take what the threads finished. Gives the labels of the groups, when they were asked for.
    pub(super) fn receive_propose(&mut self) -> Option<Vec<Vec<[u32; 3]>>> {
        let s = &mut self.propose;
        if let Some(done) = s.finding.as_ref().and_then(Job::poll) {
            s.finding = None;
            match done {
                Ok((p, within)) => {
                    s.proposal = Some(p);
                    s.within = within;
                    s.ui.selected.clear();
                    s.ui.show = true;
                    s.changed();
                }
                Err(rvox_core::Error::Cancelled) => {}
                Err(e) => s.message = Some(format!("No groups were found: {e}")),
            }
        }
        if let Some(done) = s.slice.as_ref().and_then(|j| j.job.poll())
            && let Some(j) = s.slice.take()
        {
            match done {
                Ok(prediction) if j.rev == s.rev => {
                    s.serial += 1;
                    s.panes[axis_slot(j.slice.axis)].stored = Some(Stored { slice: j.slice, model_rev: j.rev, first_only: false, serial: s.serial, prediction });
                }
                Ok(_) | Err(rvox_core::Error::Cancelled) => {}
                Err(e) => {
                    s.failed = Some(s.rev);
                    s.message = Some(format!("The slice cannot be coloured: {e}"));
                }
            }
        }
        let done = s.labels.as_ref().and_then(Job::poll)?;
        s.labels = None;
        match done {
            Ok(voxels) => Some(voxels),
            Err(e) => {
                s.message = Some(format!("The groups were not used: {e}"));
                None
            }
        }
    }

    /// Before a slice is shown: make or refresh its picture of the groups.
    pub(super) fn prepare_groups(&mut self, ctx: &egui::Context, slice: SliceRef) {
        if !self.propose.is_shown() {
            return;
        }
        let groups = self.groups_as_classes();
        // The colours of the picture are part of what it was made from.
        let key = groups.iter().fold(0u64, |k, g| g.color.iter().fold(k, |k, &c| k.wrapping_mul(257).wrapping_add(u64::from(c) + 1)));
        let plane = axis_slot(slice.axis);
        self.propose.panes[plane].refresh_prediction(ctx, plane + 3, slice, &groups, false, key);
    }

    pub(super) fn propose_action(&mut self, action: ProposeAction) {
        let s = &mut self.propose;
        let Some(p) = &mut s.proposal else { return };
        match action {
            ProposeAction::Merge(places) => {
                if p.merge(&places) {
                    s.changed();
                }
            }
            ProposeAction::Rename(i, name) => {
                if let Some(g) = p.groups.get_mut(i) {
                    g.name = name;
                    s.unsaved = Some(Instant::now());
                }
            }
            ProposeAction::Tick(i, on) => {
                if let Some(g) = p.groups.get_mut(i) {
                    g.ticked = on;
                    s.unsaved = Some(Instant::now());
                }
            }
            ProposeAction::Propose | ProposeAction::Cancel | ProposeAction::Show3d | ProposeAction::UseAsClasses => {}
        }
    }
}

/// The mask of the scan, when there is one.
fn mask_of(app: &RvoxApp) -> Option<Within> {
    let mask = &app.analysis.mask;
    Some(Within { mask: mask.mask()?, text: mask.text().unwrap_or_default() })
}

/// The window is up: it belongs to the step Train.
fn visible(app: &RvoxApp) -> bool {
    app.analysis.train.propose.open && app.tab == crate::app::Tab::Analysis && app.analysis.step == Step::Train && !app.analysis.on_start_page()
}

/// Open the window, with the groups that are stored for this scan.
pub(super) fn open(app: &mut RvoxApp) {
    app.analysis.train.propose.open = true;
    app.analysis.train.propose.message = None;
}

/// Once per frame.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    app.analysis.train.propose.visible = visible(app);
    if let Some(voxels) = app.analysis.train.receive_propose()
        && let Some(line) = app.analysis.train.use_groups(&voxels)
    {
        app.state.info(line);
    }
    let mask = mask_of(app);
    let train = &mut app.analysis.train;
    let Some(voxel) = train.session.as_ref().map(|s| setup::voxel_um(s.volume())) else { return };
    if train.propose.open {
        let target = train.target.clone();
        train.propose.load(target.as_ref(), voxel, mask.clone());
        train.propose.find_mask(mask);
    }
    if app.shows_slices() && app.analysis.train.propose.is_shown() {
        let slices = if app.slice.is_ortho() { ORTHO_PANES.map(|a| app.slice.slice_of(a)).to_vec() } else { vec![app.slice.slice_ref()] };
        let compute = compute(app);
        app.analysis.train.color_slices(slices, || compute);
    }
    let s = &app.analysis.train.propose;
    if s.finding.is_some() || s.labels.is_some() || s.slice.is_some() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
    match s.unsaved.map(|t| SAVE_AFTER.saturating_sub(t.elapsed())) {
        Some(left) if !left.is_zero() => ctx.request_repaint_after(left),
        Some(_) => save(app),
        None => {}
    }
}

/// Write the proposal into the project, when it can be written.
pub(super) fn save(app: &mut RvoxApp) {
    if let Err(e) = app.analysis.train.save_proposal() {
        app.state.error(super::super::save_error(app.analysis.blind(), "The proposed groups could not be saved.", e));
    }
}

impl Screen {
    /// Write the proposal into the project of the open scan.
    pub(super) fn save_proposal(&mut self) -> Result<(), String> {
        let target = self.target.as_ref().filter(|_| !self.read_only && !self.frozen);
        self.propose.save(target)
    }
}

fn view(app: &RvoxApp) -> ProposeView {
    let train = &app.analysis.train;
    let s = &train.propose;
    let mask = mask_of(app);
    let values = train.session.as_ref().map_or(0, |s| s.features().channels());
    let why_not = if train.session.is_none() {
        Some("Open a scan first.")
    } else if values == 0 && !s.ui.grey_only {
        Some("Tick at least one feature in Advanced, or use the grey value only.")
    } else if app.analysis.predict.is_running() || app.analysis.batch.is_running() {
        Some("Wait until the work on the whole scan has ended.")
    } else {
        None
    };
    let run = match (&s.finding, &s.labels) {
        (Some(j), _) if j.progress.total() > 0 && j.progress.fraction() >= 1.0 => Some(RunView { label: "Looking for groups".into(), fraction: None }),
        (Some(j), _) => Some(RunView { label: "Looking at the voxels".into(), fraction: (j.progress.total() > 0).then(|| j.progress.fraction()) }),
        (None, Some(_)) => Some(RunView { label: "Choosing the voxels to label".into(), fraction: None }),
        (None, None) => None,
    };
    let mut out = ProposeView {
        why_not: why_not.map(str::to_string),
        values,
        mask: app.analysis.mask.in_words().map(|(words, _)| words.to_string()).filter(|_| mask.is_some()),
        run,
        colouring: s.is_colouring(),
        message: s.message.clone(),
        ..Default::default()
    };
    let Some(p) = &s.proposal else { return out };
    out.groups = train
        .groups_as_classes()
        .into_iter()
        .zip(&p.groups)
        .map(|(c, g)| ProposeGroupView { name: g.name.clone(), color: c.color, share: g.share, grey: g.grey, ticked: g.ticked })
        .collect();
    let values = if p.mean.len() == 1 { "1 feature value".to_string() } else { format!("{} feature values", p.mean.len()) };
    let part = if p.mask.is_some() { " inside the mask" } else { "" };
    out.made_from = format!("Made from {} random voxels{part}, {values} each.", rvox_ui_analysis::common::thousands(p.samples.into()));
    out.warning = match (&p.mask, &mask) {
        (Some(m), Some(now)) if *m != now.text => Some("The mask changed after these groups were found."),
        (Some(_), None) => Some("These groups were found inside a mask that is not there now. All voxels get a group."),
        _ => None,
    }
    .map(str::to_string);
    out
}

/// The window.
pub(super) fn window(app: &mut RvoxApp, ctx: &egui::Context) {
    if !visible(app) {
        return;
    }
    let view = view(app);
    // Below the legend of the 3-D view, above the scale bar.
    let at = rvox_ui_help::rect_of(ctx, "region.central").map_or(egui::pos2(20.0, 600.0), |r| r.left_bottom() + egui::vec2(14.0, -44.0));
    let train = &mut app.analysis.train;
    let mut open = true;
    let action = propose_window(ctx, at, &mut open, &view, &mut train.propose.ui);
    if !open {
        train.propose.open = false;
        save(app);
        return;
    }
    let compute = compute(app);
    match action {
        Some(ProposeAction::Propose) => {
            let within = mask_of(app).filter(|_| app.analysis.train.propose.ui.only_inside);
            app.analysis.train.start_propose(within, compute);
        }
        Some(ProposeAction::Cancel) => {
            app.analysis.train.propose.finding = None;
            app.analysis.train.propose.labels = None;
        }
        Some(ProposeAction::UseAsClasses) if !app.analysis.train.propose.busy() && !app.analysis.read_only() => {
            let slice = app.slice.slice_ref();
            app.analysis.train.start_labels(slice, compute);
        }
        Some(ProposeAction::Show3d) => {
            super::super::steps::look_at(app, super::super::Picture::Volume);
            super::super::predict3d::show_groups(app, ctx);
        }
        Some(action) => app.analysis.train.propose_action(action),
        None => {}
    }
}
