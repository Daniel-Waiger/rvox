//! Random scenes, block sizes, margins and size limits for the tiled object step.
//! Two rules must hold for every one of them:
//! 1. Every foreground voxel is in exactly one record: the voxel counts of all records add
//!    up to the number of foreground voxels (nothing lost, nothing counted twice).
//! 2. When no object had to be cut into pieces, the records are those of the untiled run.

use rvox_core::{Block, BlockU8, BorderNote, CancelToken, Dims, Volume};
use rvox_objects::{
    BlockMask, Connectivity, SplitOptions, TilingOptions, label_components, measure_objects, objects_tiled,
    split_touching,
};

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % n as u64) as u32
    }
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + self.below(hi - lo + 1)
    }
}

const N: u32 = 40;

/// Balls, rods along an axis and hollow boxes at random places.
fn scene(rng: &mut Rng) -> BlockU8 {
    let mut mask: BlockU8 = Block::new([N, N, N]);
    for _ in 0..rng.range(3, 14) {
        let c = [rng.below(N) as i64, rng.below(N) as i64, rng.below(N) as i64];
        match rng.below(3) {
            0 => {
                let r = rng.range(1, 5) as i64;
                for z in (c[2] - r).max(0)..=(c[2] + r).min(N as i64 - 1) {
                    for y in (c[1] - r).max(0)..=(c[1] + r).min(N as i64 - 1) {
                        for x in (c[0] - r).max(0)..=(c[0] + r).min(N as i64 - 1) {
                            if (x - c[0]).pow(2) + (y - c[1]).pow(2) + (z - c[2]).pow(2) <= r * r {
                                mask.set(x as u32, y as u32, z as u32, 1);
                            }
                        }
                    }
                }
            }
            1 => {
                let axis = rng.below(3) as usize;
                let len = rng.range(4, N) as i64;
                for k in 0..len {
                    let mut p = c;
                    p[axis] = (c[axis] + k).min(N as i64 - 1);
                    mask.set(p[0] as u32, p[1] as u32, p[2] as u32, 1);
                }
            }
            _ => {
                // The shell of a box: its centre of mass is not a voxel of the object.
                let s = rng.range(3, 9) as i64;
                for z in 0..s {
                    for y in 0..s {
                        for x in 0..s {
                            let edge = [x, y, z].iter().any(|&v| v == 0 || v == s - 1);
                            let p = [c[0] + x, c[1] + y, c[2] + z];
                            if edge && p.iter().all(|&v| v < N as i64) {
                                mask.set(p[0] as u32, p[1] as u32, p[2] as u32, 1);
                            }
                        }
                    }
                }
            }
        }
    }
    mask
}

#[test]
fn random_scenes_lose_nothing_and_count_nothing_twice() {
    let cancel = CancelToken::new();
    let dims = Dims::new(N, N, N);
    let mut grey = Rng(99);
    let volume = Volume::from_u8(dims, [2.0, 2.0, 3.0], (0..dims.voxels()).map(|_| grey.below(256) as u8).collect()).unwrap();
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let (mut with_pieces, mut reprocessed, mut near) = (0, 0, 0);
    for case in 0..60 {
        let mask = scene(&mut rng);
        let foreground = mask.data.iter().filter(|&&v| v != 0).count() as u64;
        let split = (rng.below(2) == 0).then_some(SplitOptions { min_depth_um: 2.0, smooth_vox: 0.0 });
        let opts = TilingOptions {
            block: [rng.range(3, 30), rng.range(3, 30), rng.range(3, 30)],
            margin: rng.range(1, 12),
            // Small limits now and then, so that some objects must be cut into pieces.
            max_object_voxels: if rng.below(3) == 0 { rng.range(200, 6000) as u64 } else { 1 << 30 },
            connectivity: Connectivity::TwentySix,
        };
        let what = format!("case {case}: {opts:?}, split {}", split.is_some());
        let out = objects_tiled(&mut BlockMask::new(&mask), &volume, split.as_ref(), &opts, &cancel, None).expect(&what);

        // Rule 1.
        let counted: u64 = out.objects.iter().map(|o| o.voxels).sum();
        assert_eq!(counted, foreground, "{what}");
        assert!(out.objects.iter().enumerate().all(|(i, o)| o.id == i as u32 + 1), "{what}");

        // Rule 2.
        let pieces = out.objects.iter().filter(|o| o.border == BorderNote::Piece).count();
        assert_eq!(pieces as u32, out.pieces, "{what}");
        if pieces == 0 {
            let (ids, n) = match &split {
                Some(s) => split_touching(&mask, volume.spacing_um(), s, &cancel).unwrap(),
                None => label_components(&mask, Connectivity::TwentySix, &cancel).unwrap(),
            };
            let whole = measure_objects(&ids, n, &volume, [0; 3], &cancel).unwrap();
            assert_eq!(out.objects.len(), whole.len(), "{what}");
            for (a, b) in out.objects.iter().zip(&whole) {
                let mut a = a.clone();
                a.border = b.border;
                assert_eq!(&a, b, "{what}");
            }
        } else {
            with_pieces += 1;
        }
        reprocessed += out.reprocessed;
        near += out.near_border;
    }
    // The random cases must really reach all three paths.
    assert!(with_pieces >= 3 && reprocessed >= 10 && near >= 50, "{with_pieces} {reprocessed} {near}");
}
