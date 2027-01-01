//! Undo and redo.
//!
//! While a stroke is open, the old content of every chunk is kept the first time the
//! stroke changes it. When the stroke ends, old and new content are compared and only
//! the differences are stored, as runs of equal (old, new) pairs.

use crate::volume::{CHUNK_VOXELS, Chunk, Key, LabelVolume};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

const DEFAULT_STEPS: usize = 100;
const DEFAULT_BYTES: usize = 64 << 20;

/// The content of the changed chunks before the open stroke.
pub(crate) type Snapshots = HashMap<Key, Arc<[u8]>>;

/// Remember the content of a chunk before its first change in the open stroke
/// (`chunk` = `None`: the chunk does not exist yet, all zeros). No stroke: nothing.
pub(crate) fn keep_before(stroke: &mut Option<Snapshots>, key: Key, chunk: Option<&Chunk>) {
    if let Some(s) = stroke {
        s.entry(key).or_insert_with(|| chunk.map_or_else(|| Chunk::empty().data, |c| c.data.clone()));
    }
}

/// `len` cells from `start` that all changed from `old` to `new`.
#[derive(Clone, Copy, Debug)]
struct Run {
    start: u16,
    len: u16,
    old: u8,
    new: u8,
}

#[derive(Clone, Debug)]
struct ChunkDelta {
    key: Key,
    runs: Vec<Run>,
}

/// One undo step.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    chunks: Vec<ChunkDelta>,
}

impl Step {
    /// Memory used by the step: the size of one record times their number.
    fn bytes(&self) -> usize {
        self.chunks.iter().map(|c| size_of::<ChunkDelta>() + c.runs.len() * size_of::<Run>()).sum()
    }
}

/// The differences between two chunk contents.
fn diff(before: &[u8], after: Option<&Chunk>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (i, &old) in before.iter().enumerate() {
        let new = after.map_or(0, |c| c.data[i]);
        if old == new {
            continue;
        }
        match runs.last_mut() {
            Some(r) if r.start as usize + r.len as usize == i && r.old == old && r.new == new => r.len += 1,
            _ => runs.push(Run { start: i as u16, len: 1, old, new }),
        }
    }
    debug_assert!(before.len() == CHUNK_VOXELS);
    runs
}

#[derive(Clone, Debug)]
pub(crate) struct History {
    /// Oldest first.
    undo: VecDeque<Step>,
    /// The next step to redo is the last one.
    redo: VecDeque<Step>,
    max_steps: usize,
    max_bytes: usize,
    bytes: usize,
}

impl Default for History {
    fn default() -> Self {
        Self { undo: VecDeque::new(), redo: VecDeque::new(), max_steps: DEFAULT_STEPS, max_bytes: DEFAULT_BYTES, bytes: 0 }
    }
}

impl History {
    /// Store a new edit: the redo steps are no longer possible.
    fn push(&mut self, step: Step) {
        self.bytes -= self.redo.drain(..).map(|s| s.bytes()).sum::<usize>();
        self.bytes += step.bytes();
        self.undo.push_back(step);
        self.trim();
    }

    /// Drop steps until the limits hold: the oldest undo steps first, then the redo
    /// steps farthest from now. The byte limit never drops the only step left.
    fn trim(&mut self) {
        loop {
            let n = self.undo.len() + self.redo.len();
            if n <= self.max_steps && (self.bytes <= self.max_bytes || n <= 1) {
                break;
            }
            let Some(step) = self.undo.pop_front().or_else(|| self.redo.pop_front()) else { break };
            self.bytes -= step.bytes();
        }
    }
}

impl LabelVolume {
    /// Start a stroke: all edits until [`LabelVolume::end_stroke`] are one undo step.
    /// A stroke that is still open is ended first.
    pub fn begin_stroke(&mut self) {
        self.end_stroke();
        self.stroke = Some(Snapshots::new());
    }

    /// End the stroke. False when nothing changed (no step stored, redo is kept).
    pub fn end_stroke(&mut self) -> bool {
        let Some(snapshots) = self.stroke.take() else { return false };
        let mut chunks: Vec<ChunkDelta> = snapshots
            .into_iter()
            .map(|(key, before)| ChunkDelta { key, runs: diff(&before, self.chunks.get(&key)) })
            .filter(|c| !c.runs.is_empty())
            .collect();
        if chunks.is_empty() {
            return false;
        }
        chunks.sort_unstable_by_key(|c| c.key);
        self.history.push(Step { chunks });
        true
    }

    /// Set one voxel; false when it is outside the volume. Inside an open stroke the
    /// change is part of that stroke, otherwise it is one undo step.
    pub fn set(&mut self, x: u32, y: u32, z: u32, label: u8) -> bool {
        if !self.inside(x, y, z) {
            return false;
        }
        let old = self.get(x, y, z);
        if old == label {
            return true;
        }
        let (key, local) = crate::volume::split(x, y, z);
        keep_before(&mut self.stroke, key, self.chunks.get(&key));
        let chunk = self.chunks.entry(key).or_insert_with(Chunk::empty);
        chunk.write(local, label, &mut self.counts);
        if chunk.used == 0 {
            self.chunks.remove(&key);
        }
        if self.stroke.is_none() {
            // One voxel: store the step directly, without comparing a whole chunk.
            let run = Run { start: local as u16, len: 1, old, new: label };
            self.history.push(Step { chunks: vec![ChunkDelta { key, runs: vec![run] }] });
        }
        true
    }

    /// Write the old (`forward` = false) or new values of a step into the volume.
    fn apply(&mut self, step: &Step, forward: bool) {
        for delta in &step.chunks {
            let mut chunk = self.chunks.remove(&delta.key).unwrap_or_else(Chunk::empty);
            for r in &delta.runs {
                let value = if forward { r.new } else { r.old };
                for local in r.start as usize..r.start as usize + r.len as usize {
                    chunk.write(local, value, &mut self.counts);
                }
            }
            if chunk.used > 0 {
                self.chunks.insert(delta.key, chunk);
            }
        }
    }

    /// Take back the last step. An open stroke is ended first. False when there is none.
    pub fn undo(&mut self) -> bool {
        self.end_stroke();
        let Some(step) = self.history.undo.pop_back() else { return false };
        self.apply(&step, false);
        self.history.redo.push_back(step);
        true
    }

    /// Do the last undone step again. An open stroke is ended first. False when there is none.
    pub fn redo(&mut self) -> bool {
        self.end_stroke();
        let Some(step) = self.history.redo.pop_back() else { return false };
        self.apply(&step, true);
        self.history.undo.push_back(step);
        true
    }

    /// True when a finished step can be undone (the open stroke does not count).
    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Keep at most `steps` steps and about `bytes` bytes of history (oldest dropped
    /// first). The newest step is kept even when it alone is larger than `bytes`;
    /// `steps` = 0 switches undo off.
    pub fn set_history_limit(&mut self, steps: usize, bytes: usize) {
        self.history.max_steps = steps;
        self.history.max_bytes = bytes;
        self.history.trim();
    }
}

#[cfg(test)]
mod tests {
    use crate::{LabelVolume, SliceAxis};
    use rvox_core::Dims;

    fn vol() -> LabelVolume {
        LabelVolume::new(Dims::new(48, 40, 36))
    }

    #[test]
    fn undo_redo_of_strokes() {
        let mut v = vol();
        assert!(!v.undo() && !v.redo() && !v.can_undo() && !v.can_redo());
        v.begin_stroke();
        v.paint_disc(SliceAxis::Z, 1, 5.5, 5.5, 2.5, 1);
        v.paint_disc(SliceAxis::Z, 1, 6.5, 5.5, 2.5, 1); // overlaps the first disc
        v.paint_disc(SliceAxis::Z, 1, 6.5, 5.5, 1.0, 2); // paints voxels a second time
        assert!(v.end_stroke());
        let first = v.labelled();
        v.paint_disc(SliceAxis::Z, 1, 6.5, 5.5, 2.5, 3);
        assert!(v.undo());
        assert_eq!(v.labelled(), first);
        assert!(v.undo());
        assert!(v.is_empty() && !v.can_undo() && v.can_redo());
        assert_eq!(v.counts().iter().sum::<u64>(), 0);
        assert!(v.redo());
        assert_eq!(v.labelled(), first);
        assert!(v.redo());
        assert!(!v.redo());
        assert_eq!(v.get(6, 5, 1), 3);
    }

    #[test]
    fn undo_of_erase_restores_old_values() {
        let mut v = vol();
        v.paint_disc(SliceAxis::Y, 2, 31.5, 31.5, 4.0, 1);
        v.paint_disc(SliceAxis::Y, 2, 33.5, 31.5, 2.0, 5);
        let before = v.labelled();
        v.paint_ball([32.5, 2.5, 31.5], 20.0, 0);
        assert!(v.is_empty());
        v.undo();
        assert_eq!(v.labelled(), before);
        v.redo();
        assert!(v.is_empty());
    }

    #[test]
    fn empty_stroke_is_no_step_and_keeps_redo() {
        let mut v = vol();
        v.set(1, 1, 1, 1);
        v.undo();
        v.begin_stroke();
        assert!(!v.end_stroke());
        v.begin_stroke();
        v.set(2, 2, 2, 1);
        v.set(2, 2, 2, 0); // back to the start: nothing changed
        assert!(!v.end_stroke());
        assert!(!v.end_stroke());
        assert!(v.can_redo() && !v.can_undo());
        assert_eq!(v.paint_voxels(&[[3, 3, 3]], 0), 0);
        assert!(v.can_redo());
    }

    #[test]
    fn a_new_edit_clears_redo() {
        for edit in 0..2 {
            let mut v = vol();
            v.set(1, 1, 1, 1);
            v.undo();
            if edit == 0 {
                v.set(2, 2, 2, 1);
            } else {
                v.paint_ball([2.5; 3], 1.0, 1);
            }
            assert!(!v.can_redo());
            assert!(!v.redo());
        }
    }

    #[test]
    fn begin_and_undo_close_an_open_stroke() {
        let mut v = vol();
        v.begin_stroke();
        v.set(1, 1, 1, 1);
        v.begin_stroke();
        v.set(2, 2, 2, 1);
        assert!(v.undo());
        assert_eq!((v.get(1, 1, 1), v.get(2, 2, 2)), (1, 0));
        assert!(v.undo());
        assert!(v.is_empty());
    }

    #[test]
    fn relabel_is_undoable() {
        let mut v = vol();
        v.paint_voxels(&[[1, 1, 1], [40, 1, 1]], 1);
        v.paint_voxels(&[[2, 2, 2]], 2);
        let before = v.labelled();
        v.relabel(1, 2);
        v.relabel(2, 0);
        v.undo();
        v.undo();
        assert_eq!(v.labelled(), before);
    }

    #[test]
    fn history_limits() {
        let mut v = vol();
        v.set_history_limit(3, 1 << 20);
        for x in 0..6 {
            v.set(x, 0, 0, 1);
        }
        let mut n = 0;
        while v.undo() {
            n += 1;
        }
        assert_eq!(n, 3);
        assert_eq!(v.counts()[0], 3);

        // Byte limit: only the newest step stays.
        let mut v = vol();
        v.set_history_limit(100, 1);
        v.set(0, 0, 0, 1);
        v.set(1, 0, 0, 1);
        assert!(v.undo());
        assert!(!v.undo());
        assert!(v.redo());

        // No history at all.
        let mut v = vol();
        v.set_history_limit(0, 1 << 20);
        v.set(0, 0, 0, 1);
        v.paint_ball([5.5; 3], 2.0, 1);
        assert!(!v.can_undo() && !v.undo());

        // Lowering the limit drops undo steps first, then the farthest redo steps.
        let mut v = vol();
        for x in 0..4 {
            v.set(x, 0, 0, 1);
        }
        v.undo();
        v.undo();
        v.set_history_limit(1, 1 << 20);
        assert!(!v.can_undo() && v.can_redo());
        assert!(v.redo());
        assert_eq!(v.counts()[0], 3);
        assert!(!v.redo());
    }
}
