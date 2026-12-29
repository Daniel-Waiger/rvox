//! Connected components: run-based labelling with union-find.

use crate::{check_block, find};
use rayon::prelude::*;
use rvox_core::{Block, BlockU8, BlockU32, CancelToken, Error, Result};

/// Which voxels count as neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Connectivity {
    /// Voxels that share a face.
    Six,
    /// Voxels that share a face, an edge or a corner.
    TwentySix,
}

/// A stretch of foreground voxels in one row: `start..end` along x.
#[derive(Clone, Copy)]
pub(crate) struct Run {
    pub(crate) start: u32,
    pub(crate) end: u32,
}

/// The rows (dy, dz) that come earlier in the scan and can touch the current row, and by how
/// many voxels the runs may miss each other along x and still touch.
pub(crate) fn earlier_rows(conn: Connectivity) -> (&'static [(isize, isize)], u32) {
    match conn {
        Connectivity::Six => (&[(-1, 0), (0, -1)], 0),
        Connectivity::TwentySix => (&[(-1, 0), (-1, -1), (0, -1), (1, -1)], 1),
    }
}

/// Call `join(i, j)` for every run `a[i]` and run `b[j]` of two neighbouring rows that touch.
/// Both rows are in the order of x. The x ranges overlap (reach 0), or also touch diagonally
/// (reach 1).
pub(crate) fn touching_runs(a: &[Run], b: &[Run], reach: u32, mut join: impl FnMut(usize, usize)) {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (p, q) = (a[i], b[j]);
        if p.start < q.end + reach && q.start < p.end + reach {
            join(i, j);
        }
        if p.end < q.end {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// Runs of one slice and the number of runs of each of its rows.
fn slice_runs(slice: &[u8], nx: usize) -> (Vec<Run>, Vec<u32>) {
    let mut runs = Vec::new();
    let mut counts = Vec::with_capacity(slice.len() / nx);
    for row in slice.chunks_exact(nx) {
        let before = runs.len();
        let mut x = 0;
        while let Some(skip) = row[x..].iter().position(|&v| v != 0) {
            let start = x + skip;
            let len = row[start..].iter().position(|&v| v == 0).unwrap_or(nx - start);
            runs.push(Run { start: start as u32, end: (start + len) as u32 });
            x = start + len;
        }
        counts.push((runs.len() - before) as u32);
    }
    (runs, counts)
}

/// Connected components of the non-zero voxels of `mask`. Returns an id block (0 = background,
/// ids `1..=count`, numbered in the scan order of each object's first voxel) and the count.
///
/// Method: each row is cut into runs of foreground voxels; runs of neighbouring rows that
/// touch are joined with union-find. Memory is one `u32` per voxel plus the runs.
pub fn label_components(mask: &BlockU8, conn: Connectivity, cancel: &CancelToken) -> Result<(BlockU32, u32)> {
    let n = check_block(mask, "mask")?;
    cancel.check()?;
    let [nx, ny, nz] = mask.size.map(|v| v as usize);
    if n == 0 {
        return Ok((Block { size: mask.size, data: Vec::new() }, 0));
    }

    let per_slice: Vec<(Vec<Run>, Vec<u32>)> = mask
        .data
        .par_chunks(nx * ny)
        .map(|slice| {
            cancel.check()?;
            Ok(slice_runs(slice, nx))
        })
        .collect::<Result<_>>()?;

    let total: usize = per_slice.iter().map(|(r, _)| r.len()).sum();
    if total >= u32::MAX as usize {
        return Err(Error::unsupported("too many foreground runs for 32-bit object ids"));
    }
    let mut runs: Vec<Run> = Vec::with_capacity(total);
    // `row_start[row]..row_start[row + 1]` are the runs of row `y + ny * z`.
    let mut row_start: Vec<usize> = Vec::with_capacity(ny * nz + 1);
    row_start.push(0);
    for (slice, counts) in per_slice {
        for c in counts {
            row_start.push(row_start[row_start.len() - 1] + c as usize);
        }
        runs.extend(slice);
    }

    let (neighbours, reach) = earlier_rows(conn);
    let mut parent: Vec<u32> = (0..total as u32).collect();
    for z in 0..nz {
        cancel.check()?;
        for y in 0..ny {
            let row = y + ny * z;
            if row_start[row] == row_start[row + 1] {
                continue;
            }
            for &(dy, dz) in neighbours {
                let (oy, oz) = (y as isize + dy, z as isize + dz);
                if oy < 0 || oy >= ny as isize || oz < 0 {
                    continue;
                }
                let other = oy as usize + ny * oz as usize;
                let (first, other_first) = (row_start[row], row_start[other]);
                touching_runs(
                    &runs[first..row_start[row + 1]],
                    &runs[other_first..row_start[other + 1]],
                    reach,
                    |i, j| {
                        let ra = find(&mut parent, (first + i) as u32);
                        let rb = find(&mut parent, (other_first + j) as u32);
                        // The smaller run index stays root: it holds the first voxel.
                        parent[ra.max(rb) as usize] = ra.min(rb);
                    },
                );
            }
        }
    }

    // Runs are in scan order and a root is the first run of its object, so numbering the
    // roots as they come gives ids in scan order.
    let mut id_of = vec![0u32; total];
    let mut count = 0u32;
    for i in 0..total {
        let root = find(&mut parent, i as u32) as usize;
        if root == i {
            count += 1;
            id_of[i] = count;
        } else {
            id_of[i] = id_of[root];
        }
    }

    let mut data = vec![0u32; n];
    for z in 0..nz {
        cancel.check()?;
        for y in 0..ny {
            let row = y + ny * z;
            for i in row_start[row]..row_start[row + 1] {
                let base = nx * row;
                data[base + runs[i].start as usize..base + runs[i].end as usize].fill(id_of[i]);
            }
        }
    }
    Ok((Block { size: mask.size, data }, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(mask: &BlockU8, conn: Connectivity) -> (BlockU32, u32) {
        label_components(mask, conn, &CancelToken::new()).unwrap()
    }

    /// Plain flood fill, to check the run-based method.
    fn flood(mask: &BlockU8, conn: Connectivity) -> (Vec<u32>, u32) {
        let [nx, ny, nz] = mask.size.map(|v| v as i64);
        let mut ids = vec![0u32; mask.data.len()];
        let mut count = 0;
        for s in 0..mask.data.len() {
            if mask.data[s] == 0 || ids[s] != 0 {
                continue;
            }
            count += 1;
            ids[s] = count;
            let mut stack = vec![s as i64];
            while let Some(i) = stack.pop() {
                let p = [i % nx, (i / nx) % ny, i / (nx * ny)];
                for dz in -1..=1i64 {
                    for dy in -1..=1i64 {
                        for dx in -1..=1i64 {
                            if conn == Connectivity::Six && dx.abs() + dy.abs() + dz.abs() != 1 {
                                continue;
                            }
                            let q = [p[0] + dx, p[1] + dy, p[2] + dz];
                            if q[0] < 0 || q[0] >= nx || q[1] < 0 || q[1] >= ny || q[2] < 0 || q[2] >= nz {
                                continue;
                            }
                            let j = (q[0] + nx * (q[1] + ny * q[2])) as usize;
                            if mask.data[j] != 0 && ids[j] == 0 {
                                ids[j] = count;
                                stack.push(j as i64);
                            }
                        }
                    }
                }
            }
        }
        (ids, count)
    }

    #[test]
    fn corner_contact_depends_on_connectivity() {
        let mut m: BlockU8 = Block::new([4, 4, 4]);
        m.set(0, 0, 0, 1);
        m.set(1, 1, 1, 1);
        assert_eq!(run(&m, Connectivity::Six).1, 2);
        assert_eq!(run(&m, Connectivity::TwentySix).1, 1);
        // Edge contact too.
        let mut m: BlockU8 = Block::new([4, 4, 1]);
        m.set(2, 0, 0, 7);
        m.set(1, 1, 0, 200);
        assert_eq!(run(&m, Connectivity::Six).1, 2);
        assert_eq!(run(&m, Connectivity::TwentySix).1, 1);
    }

    #[test]
    fn ids_are_in_scan_order() {
        let mut m: BlockU8 = Block::new([6, 3, 2]);
        // A "U" whose two arms only join in a later row: it must stay object 1.
        m.set(0, 0, 0, 1);
        m.set(4, 0, 0, 1);
        for y in 1..3 {
            m.set(0, y, 0, 1);
            m.set(4, y, 0, 1);
        }
        for x in 1..4 {
            m.set(x, 2, 0, 1);
        }
        m.set(2, 0, 0, 1); // separate, between the arms
        m.set(5, 2, 1, 1); // last voxel of the block, touches the U by an edge only
        let (ids, count) = run(&m, Connectivity::Six);
        assert_eq!(count, 3);
        assert_eq!((ids.get(0, 0, 0), ids.get(4, 0, 0), ids.get(2, 0, 0), ids.get(5, 2, 1)), (1, 1, 2, 3));
        assert_eq!(ids.get(1, 0, 0), 0);
        assert_eq!(run(&m, Connectivity::TwentySix).1, 2);
    }

    #[test]
    fn empty_and_full_masks() {
        let m: BlockU8 = Block::new([8, 8, 8]);
        let (ids, count) = run(&m, Connectivity::TwentySix);
        assert_eq!(count, 0);
        assert!(ids.data.iter().all(|&v| v == 0));
        let m = Block { size: [8, 8, 8], data: vec![1u8; 512] };
        let (ids, count) = run(&m, Connectivity::Six);
        assert_eq!(count, 1);
        assert!(ids.data.iter().all(|&v| v == 1));
        let none: BlockU8 = Block::new([0, 5, 5]);
        assert_eq!(run(&none, Connectivity::Six).1, 0);
        let one = Block { size: [1, 1, 1], data: vec![1u8] };
        assert_eq!(run(&one, Connectivity::Six).0.data, vec![1]);
    }

    #[test]
    fn agrees_with_flood_fill_on_noise() {
        let mut state = 12345u64;
        for percent in [10u64, 30, 55] {
            let size = [13, 11, 9];
            let data = (0..13 * 11 * 9)
                .map(|_| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    u8::from((state >> 33) % 100 < percent)
                })
                .collect();
            let m = Block { size, data };
            for conn in [Connectivity::Six, Connectivity::TwentySix] {
                let (ids, count) = run(&m, conn);
                let (want, want_count) = flood(&m, conn);
                assert_eq!(count, want_count);
                assert_eq!(ids.data, want);
            }
        }
    }

    #[test]
    fn bad_input_and_cancel() {
        let bad = Block { size: [4, 4, 4], data: vec![0u8; 3] };
        assert!(matches!(label_components(&bad, Connectivity::Six, &CancelToken::new()), Err(Error::Invalid(_))));
        let cancel = CancelToken::new();
        cancel.cancel();
        let m: BlockU8 = Block::new([4, 4, 4]);
        assert!(matches!(label_components(&m, Connectivity::Six, &cancel), Err(Error::Cancelled)));
    }
}
