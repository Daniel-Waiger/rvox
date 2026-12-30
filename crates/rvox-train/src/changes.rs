//! What "Use the neighbours" changed: the voxels whose class differs from that of the plain first
//! pass, and whether a check on painted voxels says anything about them.
//!
//! **Why.** A check knows the painted voxels only. When a second pass fills the gaps between thin
//! objects with their class, and nobody painted in a gap, the check gives the same share of right
//! answers as before, or a better one. [`not_checked`] finds that case.
//!
//! **The first pass.** With "Smooth the result" it is the class that each voxel has on its own, the
//! result of "Off". With a second pass it is the class of the trees that vote for the second pass
//! (the first 32 trees of the first forest), because that result is there already: to ask all trees
//! would be one more prediction. Between two classes that the first pass can only guess, the two
//! differ now and then.

use rvox_core::{Dims, VoxelBox};

/// Voxels that went from one class to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    /// Index of the class of the first pass.
    pub from: usize,
    /// Index of the class in the result.
    pub to: usize,
    pub voxels: u64,
    /// Share of all voxels that have a class (0 to 1).
    pub share: f64,
}

/// The classes of the first pass against those of the result, over some voxels.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Changes {
    classes: usize,
    /// `table[class of the first pass * classes + class of the result]`.
    table: Vec<u64>,
    /// For x, y and z: the changed voxels of each slice at right angles to that axis. Empty when
    /// the slices were not asked for.
    slices: [Vec<u32>; 3],
}

impl Changes {
    pub fn new(classes: usize) -> Self {
        Self { classes, table: vec![0; classes * classes], slices: Default::default() }
    }

    /// Counts the slices of a scan too.
    pub fn with_slices(classes: usize, dims: Dims) -> Self {
        Self { slices: dims.as_array().map(|n| vec![0; n as usize]), ..Self::new(classes) }
    }

    pub fn classes(&self) -> usize {
        self.classes
    }

    /// One voxel, with class indices.
    pub fn add(&mut self, from: usize, to: usize) {
        if from < self.classes && to < self.classes {
            self.table[from * self.classes + to] += 1;
        }
    }

    /// The voxels of a box: the class of the first pass and of the result (index + 1; 0 = no class,
    /// not counted), x fastest.
    pub fn add_box(&mut self, at: VoxelBox, first: &[u8], last: &[u8]) {
        let [sx, sy, _] = at.size.map(|s| s as usize);
        for (v, (&a, &b)) in first.iter().zip(last).enumerate() {
            if a == 0 || b == 0 {
                continue;
            }
            self.add(usize::from(a) - 1, usize::from(b) - 1);
            if a != b {
                self.add_to_slices(at, [v % sx, v / sx % sy, v / (sx * sy)], 1);
            }
        }
    }

    fn add_to_slices(&mut self, at: VoxelBox, place: [usize; 3], voxels: u32) {
        for ((list, origin), i) in self.slices.iter_mut().zip(at.origin).zip(place) {
            if let Some(n) = list.get_mut(origin as usize + i) {
                *n += voxels;
            }
        }
    }

    /// The counts of a box as the graphics card gives them (`scan/changes.wgsl`): the table, then
    /// the changed voxels of the slices of the box along x, y and z.
    pub(crate) fn add_counts(&mut self, at: VoxelBox, counts: &[u32]) {
        let (table, mut slices) = counts.split_at(self.table.len().min(counts.len()));
        self.table.iter_mut().zip(table).for_each(|(t, &n)| *t += u64::from(n));
        for ((list, origin), size) in self.slices.iter_mut().zip(at.origin).zip(at.size) {
            let (own, rest) = slices.split_at((size as usize).min(slices.len()));
            if let Some(list) = list.get_mut(origin as usize..) {
                list.iter_mut().zip(own).for_each(|(t, &n)| *t += n);
            }
            slices = rest;
        }
    }

    /// Voxels that have a class.
    pub fn voxels(&self) -> u64 {
        self.table.iter().sum()
    }

    /// Voxels whose class changed.
    pub fn changed(&self) -> u64 {
        self.voxels() - (0..self.classes).map(|k| self.get(k, k)).sum::<u64>()
    }

    pub fn get(&self, from: usize, to: usize) -> u64 {
        self.table.get(from * self.classes + to).copied().unwrap_or(0)
    }

    /// Changed voxels / voxels that have a class; 0 without one.
    pub fn share(&self) -> f64 {
        self.changed() as f64 / self.voxels().max(1) as f64
    }

    /// The moves, the largest first.
    pub fn moves(&self) -> Vec<Move> {
        let all = self.voxels().max(1) as f64;
        let mut out: Vec<Move> = (0..self.classes)
            .flat_map(|from| (0..self.classes).map(move |to| (from, to)))
            .filter(|&(from, to)| from != to && self.get(from, to) > 0)
            .map(|(from, to)| Move { from, to, voxels: self.get(from, to), share: self.get(from, to) as f64 / all })
            .collect();
        out.sort_by_key(|m| (std::cmp::Reverse(m.voxels), m.from, m.to));
        out
    }

    /// The slices at right angles to `axis` (0 = x) with the most changed voxels, in their order:
    /// at most `most`, none with less than a quarter of the voxels of the first one, and none near
    /// another one (a twentieth of the scan), because slices next to each other look alike.
    pub fn busy_slices(&self, axis: usize, most: usize) -> Vec<u32> {
        let Some(list) = self.slices.get(axis) else { return Vec::new() };
        let apart = (list.len() / 20).max(1);
        let mut order: Vec<usize> = (0..list.len()).filter(|&i| list[i] > 0).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(list[i]), i));
        let least = order.first().map_or(0, |&i| list[i] / 4);
        let mut out: Vec<usize> = Vec::new();
        for i in order {
            if out.len() < most && list[i] >= least && out.iter().all(|&o| o.abs_diff(i) >= apart) {
                out.push(i);
            }
        }
        out.sort_unstable();
        out.into_iter().map(|i| i as u32).collect()
    }
}
