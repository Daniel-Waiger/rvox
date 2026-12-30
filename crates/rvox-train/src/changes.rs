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

/// A move is large from this share of all voxels on.
///
/// The limits of the rule come from three kinds of scans (`tests/changes.rs` prints the numbers), each
/// with a few strokes. `share` is that of the largest move on a slice, `part` the part of its new class
/// that came by this move, `covered` its share of the checked voxels divided by `share`:
///
/// | Scan | share | part | covered | the change is |
/// |---|---|---|---|---|
/// | noisy phantom, Smooth the result | 1.8 % | 3 % | 0.20 | small, speckle |
/// | two kinds of shell, Second pass | 2.1 % | 41 % | 5.0 | right, and painted |
/// | thin hairs with gaps, Second pass | 14.6 % | 34 % | 0 | wrong: the gaps are filled |
/// | the same, gaps painted | 1.4 % | 67 % | 0 | wrong: an edge became Particle |
/// | noisy phantom, Second pass | 9.3 % | 15 % | 0.09 (0.12 in the scan) | wrong: a border moved |
/// | two kinds of shell, few strokes | 1.1 % | 9 % | 0 | wrong: the shells grew by a voxel |
///
/// The first two must not warn, the others must; the last one lies at the limit, and in the tour
/// `analysis-second-pass` it warns (1.2 % of the slice). Each limit lies in the middle, on a scale of
/// ratios, between the two that it separates: 5 % between 1.8 % and 14.6 %; 10 % between 3 % and 34 %;
/// 0.15 between 0.12 and 0.20.
pub const LARGE_SHARE: f64 = 0.05;
/// A move is also large when this part of its new class came by it: in a scan that is mostly air the
/// objects are few voxels.
pub const LARGE_PART: f64 = 0.10;
/// But not below this share of all voxels: a class of a few voxels has no part that says much.
pub const LEAST_SHARE: f64 = 0.005;
/// A check covers a move when the move has at least this much of the share among the checked voxels
/// that it has in the scan. (1: as often among them as anywhere.)
pub const COVERED: f64 = 0.15;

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
        if from < self.classes && to < self.classes { self.table[from * self.classes + to] } else { 0 }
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

    /// The part of the class `m.to` in the result that came by this move (0 to 1).
    pub fn part_of_class(&self, m: &Move) -> f64 {
        let after: u64 = (0..self.classes).map(|from| self.get(from, m.to)).sum();
        m.voxels as f64 / after.max(1) as f64
    }

    /// Add the voxels of another check or scan of the same classes.
    pub fn add_all(&mut self, other: &Changes) {
        if other.classes == self.classes {
            self.table.iter_mut().zip(&other.table).for_each(|(a, b)| *a += b);
        }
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

/// The largest move of `changes` that a check says nothing about: it is large ([`LARGE_SHARE`],
/// [`LARGE_PART`]), and among the voxels that the check tested (`checked`) it is rare or missing
/// ([`COVERED`]). `None`: there is none, or nothing was checked.
pub fn not_checked(changes: &Changes, checked: &Changes) -> Option<Move> {
    let tested = checked.voxels();
    changes.moves().into_iter().filter(|_| tested > 0).find(|m| {
        let large = m.share >= LARGE_SHARE || m.share >= LEAST_SHARE && changes.part_of_class(m) >= LARGE_PART;
        large && (checked.get(m.from, m.to) as f64 / tested as f64) < COVERED * m.share
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1000 voxels of class 0 and 1000 of class 1, of which `moved` went from 0 to 1.
    fn table(moved: u64) -> Changes {
        Changes { classes: 2, table: vec![1000 - moved, moved, 0, 1000], slices: Default::default() }
    }

    #[test]
    fn a_large_move_that_no_checked_voxel_made_is_found() {
        let checked = |n: u64| Changes { classes: 2, table: vec![500 - n, n, 0, 500], slices: Default::default() };
        // 15 % of the voxels: 0.15 * 0.15 = 2.25 % of the 1000 checked ones are enough.
        let m = not_checked(&table(300), &checked(0)).unwrap();
        assert_eq!((m.from, m.to, m.voxels, m.share), (0, 1, 300, 0.15));
        assert!(not_checked(&table(300), &checked(22)).is_some() && not_checked(&table(300), &checked(23)).is_none());
        // 4.5 % of the voxels, 8 % of the class: small. 1 % of the voxels, but half of the class: large.
        assert!(not_checked(&table(90), &checked(0)).is_none());
        let mostly_air = Changes { classes: 2, table: vec![9800, 100, 0, 100], slices: Default::default() };
        assert!(not_checked(&mostly_air, &checked(0)).is_some());
        // Nothing was checked: there is no number that could mislead.
        assert!(not_checked(&table(300), &Changes::new(2)).is_none());
    }

    #[test]
    fn a_box_is_counted_by_pair_and_by_slice() {
        let mut c = Changes::with_slices(3, Dims::new(4, 3, 2));
        // 3 x 1 x 2 voxels from (1, 2, 0) on: one without a class, two that changed.
        c.add_box(VoxelBox::new([1, 2, 0], [3, 1, 2]), &[1, 2, 1, 0, 1, 1], &[1, 2, 3, 0, 1, 3]);
        assert_eq!((c.voxels(), c.changed(), c.get(0, 2), c.share()), (5, 2, 2, 0.4));
        assert_eq!(c.slices, [vec![0, 0, 0, 2], vec![0, 0, 2], vec![1, 1]]);
        assert_eq!(c.moves(), [Move { from: 0, to: 2, voxels: 2, share: 0.4 }]);
        assert_eq!(c.part_of_class(&c.moves()[0]), 1.0);
        // The counts of the card in the same order.
        let mut d = Changes::with_slices(3, Dims::new(4, 3, 2));
        d.add_counts(VoxelBox::new([1, 2, 0], [3, 1, 2]), &[2, 0, 2, 0, 1, 0, 0, 0, 0, 0, 0, 2, 2, 1, 1]);
        assert_eq!(c, d);
    }

    #[test]
    fn busy_slices_lie_apart() {
        let mut c = Changes::with_slices(2, Dims::new(1, 1, 100));
        for (z, n) in [(10, 50), (11, 60), (12, 40), (40, 30), (70, 14), (90, 20)] {
            c.slices[2][z] = n;
        }
        // 12 is next to 11, 70 has less than a quarter of 60.
        assert_eq!(c.busy_slices(2, 10), [11, 40, 90]);
        assert_eq!(c.busy_slices(2, 2), [11, 40]);
        assert!(c.busy_slices(0, 10).is_empty());
    }
}
