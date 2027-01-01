//! Crash recovery of completed training edits, using the session's sparse label data.

use super::{Screen, follow_project};
use crate::app::RvoxApp;
use rvox_core::{ClassDef, Dims};
use rvox_labels::{CHUNK_EDGE, LabelVolume};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAX_CHUNKS: usize = 1024;
const MAX_LABELLED: u64 = 200_000;
const LIMIT: &str = "The training labels exceed the recovery limit. The previous recovery copy was kept.";
const INVALID: &str = "The training draft could not be validated. Its recovery entry was kept.";
const CONFLICT: &str = "The project’s saved training labels or classes have changed. Its training draft is still in the recovery copy.";
const NO_BASELINE: &str = "The stored training labels or classes could not be verified. The previous recovery copy was kept.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum LabelFile {
    Missing,
    Present(u64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum ClassFile {
    Missing,
    Present(Vec<ClassDef>),
}

/// The files actually read when this editor was attached to its scan, or saved by it later.
/// Missing and unreadable files must remain distinguishable.
#[derive(Default)]
pub(super) struct Baseline {
    pub(super) labels: Option<LabelFile>,
    pub(super) classes: Option<ClassFile>,
}

#[derive(Serialize, Deserialize)]
struct Owner {
    scan: String,
    labels: Option<LabelFile>,
    classes: Option<ClassFile>,
}

impl Owner {
    fn matches(&self, screen: &Screen) -> bool {
        screen.target.as_ref().is_some_and(|t| t.scan == self.scan) && !screen.read_only
            && self.labels.is_some() && self.labels == screen.label_baseline.labels
            && self.classes.is_some() && self.classes == screen.label_baseline.classes
    }
}

#[derive(Serialize, Deserialize)]
pub(in crate::app) struct Draft {
    owner: Option<Owner>,
    dims: Dims,
    classes: Vec<ClassDef>,
    points: Vec<([u32; 3], u8)>,
    /// Carried from the GUI to the worker and expanded once, immediately before writing.
    #[serde(skip)]
    work: Option<Result<LabelVolume, &'static str>>,
}

pub(in crate::app) struct Ready {
    owner: Option<Owner>,
    classes: Vec<ClassDef>,
    labels: LabelVolume,
}

fn has_edits(screen: &Screen) -> bool {
    screen.session.is_some() && (screen.labels_dirty || screen.classes_dirty)
}

pub(in crate::app) fn stamp(app: &RvoxApp) -> (u64, u64, bool) {
    let screen = &app.analysis.train;
    (screen.completed_labels_rev, screen.colour_rev, has_edits(screen))
}

pub(in crate::app) fn stroke_in_progress(app: &RvoxApp) -> bool {
    app.analysis.train.stroke.is_some()
}

pub(in crate::app) fn capture(app: &RvoxApp) -> Option<Draft> {
    capture_screen(&app.analysis.train)
}

fn capture_screen(screen: &Screen) -> Option<Draft> {
    if screen.stroke.is_some() || !has_edits(screen) {
        return None;
    }
    let session = screen.session.as_ref()?;
    let owner = screen.target.as_ref().map(|target| Owner {
        scan: target.scan.clone(),
        labels: screen.label_baseline.labels.clone(),
        classes: screen.label_baseline.classes.clone(),
    });
    let labels = session.labels();
    Some(Draft {
        owner,
        dims: labels.dims(),
        classes: session.classes().to_vec(),
        points: Vec::new(),
        work: Some(labels.snapshot(MAX_CHUNKS, MAX_LABELLED).ok_or(LIMIT)),
    })
}

impl Draft {
    pub(in crate::app) fn prepare_save(&mut self) -> Result<(), &'static str> {
        if self.owner.as_ref().is_some_and(|owner| owner.labels.is_none() || owner.classes.is_none()) {
            return Err(NO_BASELINE);
        }
        if let Some(work) = &self.work {
            self.points = work.as_ref().map_err(|e| *e)?.labelled();
            self.work = None;
        }
        self.validate()
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.points.len() as u64 > MAX_LABELLED || self.classes.len() > 255 || self.dims.as_array().contains(&0) {
            return Err(INVALID);
        }
        let mut chunks = BTreeSet::new();
        let mut previous = None;
        for &(pos, class) in &self.points {
            let [x, y, z] = pos;
            let order = (z, y, x);
            if x >= self.dims.x || y >= self.dims.y || z >= self.dims.z || usize::from(class) >= self.classes.len()
                || previous.is_some_and(|p| p >= order)
            {
                return Err(INVALID);
            }
            previous = Some(order);
            chunks.insert(pos.map(|n| n / CHUNK_EDGE));
            if chunks.len() > MAX_CHUNKS {
                return Err(LIMIT);
            }
        }
        Ok(())
    }

    /// Decode only bounded sparse data on the journal worker, before the GUI installs it.
    pub(in crate::app) fn prepare_restore(&self) -> Result<Ready, &'static str> {
        self.validate()?;
        let mut positions = vec![Vec::new(); self.classes.len()];
        for &(pos, class) in &self.points {
            positions[usize::from(class)].push(pos);
        }
        let mut labels = LabelVolume::new(self.dims);
        labels.set_history_limit(0, 0);
        for (class, voxels) in positions.iter().enumerate().filter(|(_, coords)| !coords.is_empty()) {
            labels.paint_voxels(voxels, class as u8 + 1);
        }
        labels.set_history_limit(100, 64 << 20);
        Ok(Ready {
            owner: self.owner.as_ref().map(|owner| Owner { scan: owner.scan.clone(), labels: owner.labels.clone(), classes: owner.classes.clone() }),
            classes: self.classes.clone(),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::analysis::train::Target;
    use rvox_core::Volume;

    fn screen() -> Screen {
        let mut screen = Screen::default();
        let volume = Volume::from_u8(Dims::new(8, 8, 8), [1.0; 3], vec![0; 8 * 8 * 8]).unwrap();
        screen.open(volume, super::super::setup::feature_window(), None, None);
        screen
    }

    fn paint(screen: &mut Screen, pos: [u32; 3], label: u8) {
        screen.session.as_mut().unwrap().labels_mut().paint_voxels(&[pos], label);
        screen.labels_changed();
    }

    #[test]
    fn captures_completed_standalone_strokes_and_keeps_numeric_class_mapping() {
        let mut original = screen();
        paint(&mut original, [1, 2, 3], 1);
        let mut draft = capture_screen(&original).unwrap();
        paint(&mut original, [1, 2, 3], 2);
        draft.prepare_save().unwrap();
        assert_eq!(draft.points, vec![([1, 2, 3], 0)]);
        let draft: Draft = serde_json::from_slice(&serde_json::to_vec(&draft).unwrap()).unwrap();
        let mut restored = screen();
        draft.prepare_restore().unwrap().install_screen(&mut restored).unwrap();
        assert_eq!(restored.session.as_ref().unwrap().labels().get(1, 2, 3), 1);
        assert_eq!(restored.session.as_ref().unwrap().classes(), draft.classes.as_slice());
        assert!(capture_screen(&restored).is_some());
    }

    #[test]
    fn project_draft_conflicts_are_withheld_and_empty_drafts_preserve_erasure() {
        let mut original = screen();
        let target = Target { scan: "scan".into(), labels: "labels/scan.rvlbl".into(), samples: "labels/scan.samples.json".into() };
        original.target = Some(target.clone());
        original.label_baseline = Baseline { labels: Some(LabelFile::Present(9)), classes: Some(ClassFile::Missing) };
        paint(&mut original, [1, 2, 3], 1);
        paint(&mut original, [1, 2, 3], 0);
        let mut draft = capture_screen(&original).unwrap();
        draft.prepare_save().unwrap();
        assert!(draft.points.is_empty());
        let mut restored = screen();
        paint(&mut restored, [1, 2, 3], 1);
        assert_eq!(draft.prepare_restore().unwrap().install_screen(&mut restored), Err(CONFLICT));
        restored.target = Some(target);
        restored.frozen = true;
        restored.label_baseline = Baseline { labels: Some(LabelFile::Present(10)), classes: Some(ClassFile::Missing) };
        assert_eq!(draft.prepare_restore().unwrap().install_screen(&mut restored), Err(CONFLICT));
        assert_eq!(restored.session.as_ref().unwrap().labels().get(1, 2, 3), 1);
        restored.label_baseline.labels = Some(LabelFile::Present(9));
        draft.prepare_restore().unwrap().install_screen(&mut restored).unwrap();
        assert!(restored.session.as_ref().unwrap().labels().is_empty());
        assert!(restored.labels_dirty && restored.frozen);
    }

    #[test]
    fn validates_positions_class_indices_and_unique_order_before_install() {
        let mut screen = screen();
        paint(&mut screen, [1, 2, 3], 1);
        let mut draft = capture_screen(&screen).unwrap();
        draft.prepare_save().unwrap();
        for point in [([1, 2, 3], 0), ([1, 2, 8], 0), ([2, 2, 3], 255)] {
            draft.points.push(point);
            assert_eq!(draft.prepare_restore().err(), Some(INVALID));
            draft.points.pop();
        }
        draft.work = Some(Err(LIMIT));
        assert_eq!(draft.prepare_save(), Err(LIMIT));
    }
}

impl Ready {
    pub(in crate::app) fn install(self, app: &mut RvoxApp) -> Result<(), &'static str> {
        // Apply the saved classifier first. Its own class list must not reinterpret recovered
        // label numbers on the next frame through the ordinary project sync hook.
        follow_project(app);
        self.install_screen(&mut app.analysis.train)
    }

    fn install_screen(self, screen: &mut Screen) -> Result<(), &'static str> {
        match &self.owner {
            Some(owner) if !screen.frozen || !owner.matches(screen) => return Err(CONFLICT),
            None if screen.target.is_some() => return Err(CONFLICT),
            _ => {}
        }
        let Some(session) = &mut screen.session else { return Err(INVALID) };
        if session.volume().dims() != self.labels.dims() || screen.stroke.is_some() {
            return Err(INVALID);
        }
        // The saved labels already use the saved class order. No relabelling of the previous
        // list is necessary. The read-only project target receives no writes.
        *session.labels_mut() = LabelVolume::new(self.labels.dims());
        session.set_classes(self.classes);
        *session.labels_mut() = self.labels;
        screen.labels_changed();
        screen.classes_dirty = true;
        screen.colour_rev += 1;
        screen.forget_predictions();
        screen.forget_checks();
        screen.remember();
        Ok(())
    }
}
