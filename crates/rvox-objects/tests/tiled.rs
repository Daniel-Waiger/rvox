//! The tiled object step against the untiled one: the same objects for every block size and
//! margin, nothing counted twice or lost at the block borders, and pieces for objects that are
//! too large.

use rvox_core::{
    Block, BlockU8, BorderNote, CancelToken, Dims, Error, ObjectRecord, Progress, Volume, VoxelBox,
};
use rvox_objects::{
    BlockMask, Connectivity, FnMask, MaskSource, SplitOptions, TiledOutcome, TilingOptions, label_components,
    measure_objects, objects_tiled, split_touching, tiling_summary,
};

const SPACING: [f64; 3] = [1.5, 2.0, 2.5];
const SPLIT: SplitOptions = SplitOptions { min_depth_um: 2.0, smooth_vox: 1.0 };

/// Block sizes and margins that every comparison runs with. The volumes are at most 64 wide.
const CASES: [([u32; 3], u32); 11] = [
    ([64, 64, 64], 32), // one block
    ([200, 300, 100], 1), // blocks larger than the volume
    ([16, 16, 16], 32), // margin larger than a block
    ([16, 16, 16], 4),
    ([24, 24, 24], 12),
    ([8, 8, 8], 1),
    ([7, 11, 13], 3),
    ([1, 64, 64], 1), // one voxel wide in x, in y, in z
    ([64, 1, 64], 5),
    ([64, 64, 1], 2),
    ([5, 5, 5], 200), // every extended box is the whole volume
];

fn ball(mask: &mut BlockU8, c: [f64; 3], r: f64) {
    for z in 0..mask.size[2] {
        for y in 0..mask.size[1] {
            for x in 0..mask.size[0] {
                let d2 = (x as f64 - c[0]).powi(2) + (y as f64 - c[1]).powi(2) + (z as f64 - c[2]).powi(2);
                if d2 <= r * r {
                    mask.set(x, y, z, 1);
                }
            }
        }
    }
}

fn cuboid(mask: &mut BlockU8, o: [u32; 3], size: [u32; 3]) {
    for z in o[2]..o[2] + size[2] {
        for y in o[1]..o[1] + size[1] {
            for x in o[0]..o[0] + size[0] {
                mask.set(x, y, z, 1);
            }
        }
    }
}

/// A small seeded random generator.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as u32
    }
}

fn noise(size: [u32; 3], percent: u32, seed: u64) -> BlockU8 {
    let mut rng = Rng(seed);
    let n = (size[0] * size[1] * size[2]) as usize;
    Block { size, data: (0..n).map(|_| u8::from(rng.below(100) < percent)).collect() }
}

/// Grey values that differ from voxel to voxel, so that wrong positions are noticed.
fn volume_for(size: [u32; 3]) -> Volume {
    let dims = Dims::new(size[0], size[1], size[2]);
    let mut rng = Rng(7);
    Volume::from_u8(dims, SPACING, (0..dims.voxels()).map(|_| rng.below(256) as u8).collect()).unwrap()
}

fn untiled(mask: &BlockU8, volume: &Volume, split: Option<&SplitOptions>, conn: Connectivity) -> Vec<ObjectRecord> {
    let cancel = CancelToken::new();
    let (ids, count) = match split {
        Some(s) => split_touching(mask, volume.spacing_um(), s, &cancel).unwrap(),
        None => label_components(mask, conn, &cancel).unwrap(),
    };
    measure_objects(&ids, count, volume, [0; 3], &cancel).unwrap()
}

fn tiled(mask: &BlockU8, volume: &Volume, split: Option<&SplitOptions>, opts: &TilingOptions) -> TiledOutcome {
    objects_tiled(&mut BlockMask::new(mask), volume, split, opts, &CancelToken::new(), None).unwrap()
}

fn options(block: [u32; 3], margin: u32) -> TilingOptions {
    TilingOptions { block, margin, ..Default::default() }
}

/// True when the box lies inside one block of size `block`.
fn in_one_block(b: VoxelBox, block: [u32; 3]) -> bool {
    (0..3).all(|a| b.origin[a] / block[a] == (b.origin[a] + b.size[a] - 1) / block[a])
}

/// The counters of the outcome agree with its records.
fn check_counters(out: &TiledOutcome) {
    let count = |note| out.objects.iter().filter(|o| o.border == note).count() as u32;
    assert_eq!(out.near_border, count(BorderNote::NearBorder));
    assert_eq!(out.reprocessed, count(BorderNote::Reprocessed));
    assert_eq!(out.pieces, count(BorderNote::Piece));
    for (i, o) in out.objects.iter().enumerate() {
        assert_eq!(o.id, i as u32 + 1);
    }
}

/// The tiled run gives exactly the records of the untiled run (every number bit for bit),
/// except for `border`. Returns the outcomes, one for each case.
fn same_as_untiled(
    mask: &BlockU8,
    volume: &Volume,
    split: Option<&SplitOptions>,
    conn: Connectivity,
    cases: &[([u32; 3], u32)],
) -> Vec<TiledOutcome> {
    let want = untiled(mask, volume, split, conn);
    cases
        .iter()
        .map(|&(block, margin)| {
            let opts = TilingOptions { connectivity: conn, ..options(block, margin) };
            let out = tiled(mask, volume, split, &opts);
            let case = format!("block {block:?} margin {margin} split {} {conn:?}", split.is_some());
            assert_eq!(out.objects.len(), want.len(), "{case}");
            for (got, want) in out.objects.iter().zip(&want) {
                assert_eq!(&ObjectRecord { border: BorderNote::Inside, ..got.clone() }, want, "{case}");
                match got.border {
                    BorderNote::Inside => assert!(in_one_block(got.bbox, block), "{case}: {:?}", got.bbox),
                    BorderNote::NearBorder => assert!(!in_one_block(got.bbox, block), "{case}: {:?}", got.bbox),
                    BorderNote::Reprocessed => assert!(out.large_components > 0, "{case}"),
                    BorderNote::Piece => panic!("{case}: a piece"),
                }
            }
            let expected_blocks: u32 = (0..3).map(|a| mask.size[a].div_ceil(block[a].min(mask.size[a]))).product();
            assert_eq!(out.blocks, expected_blocks, "{case}");
            check_counters(&out);
            out
        })
        .collect()
}

/// Both connectivities without split, and with split.
fn all_ways(mask: &BlockU8, cases: &[([u32; 3], u32)]) {
    let volume = volume_for(mask.size);
    for conn in [Connectivity::Six, Connectivity::TwentySix] {
        same_as_untiled(mask, &volume, None, conn, cases);
    }
    same_as_untiled(mask, &volume, Some(&SPLIT), Connectivity::TwentySix, cases);
}

#[test]
fn random_small_balls() {
    let mut rng = Rng(11);
    let mut mask: BlockU8 = Block::new([48, 40, 36]);
    for _ in 0..45 {
        let c = [rng.below(48) as f64, rng.below(40) as f64, rng.below(36) as f64];
        ball(&mut mask, c, 1.0 + rng.below(30) as f64 / 10.0);
    }
    all_ways(&mask, &CASES);
}

#[test]
fn random_noise() {
    // From single voxels to one object that runs through the whole volume.
    for (percent, seed) in [(3, 1), (12, 2), (25, 3), (45, 4)] {
        let mask = noise([23, 19, 17], percent, seed);
        all_ways(&mask, &[([8, 8, 8], 1), ([5, 7, 3], 2), ([23, 1, 4], 3), ([6, 6, 6], 30)]);
        all_ways(&noise([9, 7, 8], percent, seed + 100), &[([1, 1, 1], 1), ([2, 3, 2], 1)]);
    }
}

#[test]
fn balls_on_corners_and_borders() {
    // A ball on the corner of eight blocks of 16.
    let mut mask: BlockU8 = Block::new([32, 32, 32]);
    ball(&mut mask, [15.5, 15.5, 15.5], 5.0);
    all_ways(&mask, &CASES);
    let out = tiled(&mask, &volume_for(mask.size), Some(&SPLIT), &options([16; 3], 12));
    assert_eq!((out.blocks, out.objects.len(), out.near_border, out.large_components), (8, 1, 1, 0));

    // Objects whose first voxel is exactly on a block border, and one that ends just before.
    let mut mask: BlockU8 = Block::new([48, 48, 48]);
    cuboid(&mut mask, [16, 16, 16], [3, 3, 3]);
    cuboid(&mut mask, [13, 30, 16], [3, 2, 2]);
    cuboid(&mut mask, [32, 5, 32], [20 - 4, 1, 1]);
    ball(&mut mask, [16.0 + 4.0, 32.0, 36.0], 4.0);
    all_ways(&mask, &CASES);
    let out = tiled(&mask, &volume_for(mask.size), None, &options([16; 3], 4));
    let inside = out.objects.iter().filter(|o| o.border == BorderNote::Inside).count();
    assert!(inside >= 2, "objects that start at a border and stay in their block are Inside");
}

#[test]
fn ring_around_a_block_corner() {
    // A ring around the corner (16, 16): its centre of mass is not part of it.
    let mut mask: BlockU8 = Block::new([32, 32, 8]);
    for y in 0..32 {
        for x in 0..32 {
            let r = ((x as f64 - 15.5).powi(2) + (y as f64 - 15.5).powi(2)).sqrt();
            if (6.0..=8.0).contains(&r) {
                mask.set(x, y, 3, 1);
            }
        }
    }
    all_ways(&mask, &CASES);
    for margin in [1, 4, 12] {
        let out = tiled(&mask, &volume_for(mask.size), None, &options([16, 16, 8], margin));
        assert_eq!(out.objects.len(), 1, "margin {margin}");
        let c = out.objects[0].centroid_vox.map(|v| v.round() as u32);
        assert_eq!(mask.get(c[0], c[1], c[2]), 0, "the centre lies outside the ring");
    }
}

#[test]
fn thin_rod_through_many_blocks_is_counted_once() {
    let mut mask: BlockU8 = Block::new([64, 16, 16]);
    cuboid(&mut mask, [5, 7, 7], [50, 2, 2]);
    all_ways(&mask, &CASES);
    let out = tiled(&mask, &volume_for(mask.size), Some(&SPLIT), &options([16; 3], 4));
    assert_eq!((out.objects.len(), out.reprocessed, out.large_components), (1, 1, 1));
    assert_eq!(out.objects[0].border, BorderNote::Reprocessed);
    assert_eq!(out.objects[0].voxels, 200);

    // A diagonal rod goes through blocks only by corners.
    let mut mask: BlockU8 = Block::new([48, 48, 48]);
    for i in 1..47 {
        mask.set(i, i, i, 1);
    }
    all_ways(&mask, &CASES);
    let out = tiled(&mask, &volume_for(mask.size), None, &options([16; 3], 2));
    assert_eq!((out.objects.len(), out.reprocessed), (1, 1));
}

#[test]
fn rods_that_cross_blocks_and_touch() {
    let mut mask: BlockU8 = Block::new([48, 48, 16]);
    cuboid(&mut mask, [2, 20, 6], [44, 3, 3]); // along x
    cuboid(&mut mask, [20, 2, 9], [3, 44, 3]); // along y, lies on the first one
    cuboid(&mut mask, [2, 30, 6], [15, 2, 2]); // close to them, but apart
    all_ways(&mask, &CASES);
    let out = tiled(&mask, &volume_for(mask.size), None, &options([16; 3], 4));
    // The crossed pair and the short rod. With this margin both are processed again.
    assert_eq!((out.objects.len(), out.reprocessed, out.large_components), (2, 2, 2));
}

#[test]
fn whole_in_one_block_but_not_in_the_next() {
    // Blocks of 24 with margin 12: x 12..=30 is whole in the extended box of the first block
    // (0..36) and reaches the edge of that of the second (12..48). It is counted once.
    let mut mask: BlockU8 = Block::new([48, 8, 8]);
    cuboid(&mut mask, [12, 3, 3], [19, 2, 2]);
    // The other way round: the second block sees it whole, the first does not.
    let mut other: BlockU8 = Block::new([48, 8, 8]);
    cuboid(&mut other, [18, 3, 3], [18, 2, 2]);
    // The first voxel lies in the second block, an arm reaches back into the first.
    let mut arm: BlockU8 = Block::new([48, 8, 8]);
    cuboid(&mut arm, [30, 3, 1], [2, 2, 5]);
    cuboid(&mut arm, [12, 3, 5], [18, 2, 1]);
    for mask in [mask, other, arm] {
        all_ways(&mask, &CASES);
        let out = tiled(&mask, &volume_for(mask.size), None, &options([24, 8, 8], 12));
        assert_eq!((out.objects.len(), out.reprocessed, out.large_components), (1, 1, 1));
    }
}

#[test]
fn touching_pair_split_with_the_border_through_the_neck() {
    let mut mask: BlockU8 = Block::new([48, 20, 20]);
    ball(&mut mask, [10.0, 10.0, 10.0], 7.0);
    ball(&mut mask, [21.0, 10.0, 10.0], 7.0);
    let volume = volume_for(mask.size);
    // The neck is 1.8 um lower than the middles of the balls on the distance map.
    let split = SplitOptions { min_depth_um: 1.0, smooth_vox: 1.0 };
    let want = untiled(&mask, &volume, Some(&split), Connectivity::TwentySix);
    assert_eq!(want.len(), 2);
    let outs = same_as_untiled(&mask, &volume, Some(&split), Connectivity::TwentySix, &CASES);
    assert!(outs.iter().all(|o| o.objects.len() == 2));
    // The neck is at x = 15.5: a border there, with a wide and with a narrow margin.
    let wide = same_as_untiled(&mask, &volume, Some(&split), Connectivity::TwentySix, &[([16, 20, 20], 32)]);
    assert_eq!((wide[0].reprocessed, wide[0].large_components), (0, 0));
    let narrow = same_as_untiled(&mask, &volume, Some(&split), Connectivity::TwentySix, &[([16, 20, 20], 2)]);
    assert_eq!((narrow[0].reprocessed, narrow[0].large_components), (2, 1));
}

#[test]
fn faces_and_corners_of_the_volume() {
    let mut mask: BlockU8 = Block::new([32, 28, 24]);
    let [nx, ny, nz] = mask.size;
    for x in [0, nx - 3] {
        for y in [0, ny - 3] {
            for z in [0, nz - 3] {
                cuboid(&mut mask, [x, y, z], [3, 3, 3]);
            }
        }
    }
    cuboid(&mut mask, [0, 12, 10], [4, 4, 4]);
    cuboid(&mut mask, [14, 12, 0], [4, 4, 4]);
    ball(&mut mask, [31.0, 14.0, 12.0], 5.0);
    all_ways(&mask, &CASES);
}

#[test]
fn empty_and_full_masks() {
    let empty: BlockU8 = Block::new([24, 24, 24]);
    let volume = volume_for(empty.size);
    all_ways(&empty, &CASES);
    let out = tiled(&empty, &volume, Some(&SPLIT), &options([8; 3], 2));
    assert_eq!((out.blocks, out.objects.len(), out.large_components), (27, 0, 0));

    let full = Block { size: [24, 24, 24], data: vec![255u8; 24 * 24 * 24] };
    all_ways(&full, &CASES);
    let out = tiled(&full, &volume, Some(&SPLIT), &options([8; 3], 2));
    assert_eq!((out.objects.len(), out.reprocessed, out.large_components), (1, 1, 1));
}

#[test]
fn sixteen_bit_grey_values() {
    let dims = Dims::new(32, 32, 32);
    let data = (0..dims.voxels()).map(|i| (i * 7919 % 65536) as u16).collect();
    let volume = Volume::from_u16(dims, SPACING, data).unwrap();
    let mut mask: BlockU8 = Block::new([32, 32, 32]);
    ball(&mut mask, [15.5, 16.0, 17.0], 9.0);
    cuboid(&mut mask, [0, 0, 0], [32, 2, 2]);
    for split in [None, Some(&SPLIT)] {
        same_as_untiled(&mask, &volume, split, Connectivity::TwentySix, &CASES);
    }
}

// --- Too large objects ----------------------------------------------------------------------

/// Voxels, box and centroid of the foreground voxels of component `id` inside `part`.
fn part_of(ids: &Block<u32>, id: u32, part: VoxelBox) -> Option<(u64, VoxelBox, [f64; 3])> {
    let (mut n, mut sum, mut min, mut max) = (0u64, [0u64; 3], [u32::MAX; 3], [0u32; 3]);
    let end = part.end();
    for z in part.origin[2]..end[2] {
        for y in part.origin[1]..end[1] {
            for x in part.origin[0]..end[0] {
                if ids.get(x, y, z) != id {
                    continue;
                }
                n += 1;
                for (a, v) in [x, y, z].into_iter().enumerate() {
                    sum[a] += v as u64;
                    min[a] = min[a].min(v);
                    max[a] = max[a].max(v);
                }
            }
        }
    }
    (n > 0).then(|| {
        let size = [0, 1, 2].map(|a| max[a] - min[a] + 1);
        (n, VoxelBox::new(min, size), sum.map(|s| s as f64 / n as f64))
    })
}

/// Take out of `left` the record with these measurements.
fn take<'a>(
    left: &mut Vec<&'a ObjectRecord>,
    (voxels, bbox, centroid): (u64, VoxelBox, [f64; 3]),
    piece: bool,
) -> Option<&'a ObjectRecord> {
    let found = left.iter().position(|o| {
        (o.voxels, o.bbox, o.centroid_vox, o.border == BorderNote::Piece) == (voxels, bbox, centroid, piece)
    });
    found.map(|i| left.remove(i))
}

/// With a small `max_object_voxels` every component is either there once, whole and as in the
/// untiled run, or cut: then there is exactly one piece for each core it has voxels in.
/// Only a component whose box (with one voxel around it) is larger than the limit may be cut.
fn check_pieces(mask: &BlockU8, conn: Connectivity, block: [u32; 3], margin: u32, max: u64) -> TiledOutcome {
    let volume = volume_for(mask.size);
    let dims = volume.dims();
    let opts = TilingOptions { block, margin, max_object_voxels: max, connectivity: conn };
    let out = tiled(mask, &volume, None, &opts);
    check_counters(&out);
    let case = format!("block {block:?} margin {margin} max {max} {conn:?}");

    let (ids, count) = label_components(mask, conn, &CancelToken::new()).unwrap();
    let want = untiled(mask, &volume, None, conn);
    let cores = VoxelBox::tiles(dims, block);
    let mut left: Vec<&ObjectRecord> = out.objects.iter().collect();
    for id in 1..=count {
        let w = &want[id as usize - 1];
        if let Some(o) = take(&mut left, (w.voxels, w.bbox, w.centroid_vox), false) {
            assert_eq!(&ObjectRecord { id: w.id, border: BorderNote::Inside, ..o.clone() }, w, "{case}");
            continue;
        }
        let around = w.bbox.expanded([1; 3], dims).voxels() as u64;
        assert!(around > max, "{case}: component {id} with a box of {around} voxels was cut or lost");
        let mut sum = 0;
        for core in &cores {
            if let Some((n, bbox, centroid)) = part_of(&ids, id, *core) {
                let o = take(&mut left, (n, bbox, centroid), true);
                let o = o.unwrap_or_else(|| panic!("{case}: component {id} has no piece in {core:?}"));
                assert_eq!(o.volume_um3, n as f64 * SPACING.iter().product::<f64>(), "{case}");
                sum += n;
            }
        }
        assert_eq!(sum, w.voxels, "{case}: component {id}");
    }
    assert!(left.is_empty(), "{case}: records too many: {left:?}");
    // No voxel twice and none missing.
    let foreground = mask.data.iter().filter(|&&v| v != 0).count() as u64;
    assert_eq!(out.objects.iter().map(|o| o.voxels).sum::<u64>(), foreground, "{case}");
    out
}

#[test]
fn large_slab_becomes_pieces() {
    let mut mask: BlockU8 = Block::new([48, 40, 24]);
    cuboid(&mut mask, [2, 3, 9], [44, 35, 5]);
    ball(&mut mask, [5.0, 5.0, 3.0], 2.0); // a small object stays a normal object
    for conn in [Connectivity::Six, Connectivity::TwentySix] {
        for (block, margin) in [([16, 16, 16], 4), ([10, 13, 24], 1), ([48, 8, 8], 3)] {
            let out = check_pieces(&mask, conn, block, margin, 500);
            // The slab is one large component; with a margin of 1 in blocks of 10 the small
            // ball may have to be processed again as well.
            assert!(out.large_components >= 1);
            assert_eq!(out.objects.iter().filter(|o| o.border != BorderNote::Piece).count(), 1);
            // One piece for every core the slab has voxels in.
            let slab = VoxelBox::new([2, 3, 9], [44, 35, 5]);
            let cores = VoxelBox::tiles(Dims::new(48, 40, 24), block);
            assert_eq!(out.pieces as usize, cores.iter().filter(|c| !c.intersect(&slab).is_empty()).count());
        }
    }
    // A limit that the slab fits in: no piece.
    let out = check_pieces(&mask, Connectivity::TwentySix, [16; 3], 4, 48 * 40 * 7);
    assert_eq!((out.pieces, out.reprocessed, out.large_components), (0, 1, 1));
}

#[test]
fn too_large_components_in_the_same_blocks_stay_apart() {
    // Two plates one voxel apart run through the same blocks: one record each in every core.
    let mut mask: BlockU8 = Block::new([48, 16, 16]);
    cuboid(&mut mask, [0, 0, 5], [48, 16, 1]);
    cuboid(&mut mask, [0, 0, 7], [48, 16, 1]);
    let out = check_pieces(&mask, Connectivity::TwentySix, [16; 3], 4, 100);
    assert_eq!((out.pieces, out.large_components), (6, 2));
    // A "U" whose two arms join only in the last block: in the first blocks the arms are one
    // object although they do not meet there.
    let mut u: BlockU8 = Block::new([48, 16, 8]);
    cuboid(&mut u, [1, 2, 3], [46, 2, 2]);
    cuboid(&mut u, [1, 12, 3], [46, 2, 2]);
    cuboid(&mut u, [45, 2, 3], [2, 12, 2]);
    let out = check_pieces(&u, Connectivity::Six, [16, 16, 8], 2, 100);
    assert_eq!((out.pieces, out.large_components), (3, 1));
}

#[test]
fn too_large_but_whole_in_some_block() {
    // Whole in the extended box of one block, at its edge in the other: cut in both, and the
    // block that saw it whole does not report it a second time.
    for origin in [12, 18] {
        let mut mask: BlockU8 = Block::new([48, 8, 8]);
        cuboid(&mut mask, [origin, 3, 3], [18, 2, 2]);
        let out = check_pieces(&mask, Connectivity::TwentySix, [24, 8, 8], 12, 50);
        assert_eq!((out.pieces, out.objects.len(), out.large_components), (2, 2, 1), "from {origin}");
    }
}

#[test]
fn pieces_of_noise() {
    let mut cut = 0;
    for (percent, seed) in [(10, 5), (22, 6), (35, 7), (60, 8)] {
        let mask = noise([21, 18, 16], percent, seed);
        for conn in [Connectivity::Six, Connectivity::TwentySix] {
            for (block, margin, max) in [([8, 8, 8], 1, 30), ([5, 7, 3], 2, 100), ([8, 8, 8], 6, 1), ([3, 3, 3], 1, 0)] {
                cut += check_pieces(&mask, conn, block, margin, max).pieces;
            }
        }
    }
    assert!(cut > 100, "{cut}");
}

#[test]
fn a_cut_face_is_not_surface() {
    // A rod of 30 x 2 x 2 voxels of 1 um cut in the middle. Each piece of 15 x 2 x 2 has
    // 60 + 60 faces along y and z and only the 4 faces of its own end: A = 124 / 1.5.
    let mut mask: BlockU8 = Block::new([32, 8, 8]);
    cuboid(&mut mask, [1, 3, 3], [30, 2, 2]);
    let volume = Volume::from_u8(Dims::new(32, 8, 8), [1.0; 3], vec![9; 32 * 8 * 8]).unwrap();
    let opts = TilingOptions { max_object_voxels: 10, ..options([16, 8, 8], 2) };
    let out = tiled(&mask, &volume, Some(&SPLIT), &opts);
    assert_eq!((out.pieces, out.blocks), (2, 2));
    let want = std::f64::consts::PI.cbrt() * 360f64.powf(2.0 / 3.0) / (124.0 / 1.5);
    for o in &out.objects {
        assert_eq!(o.voxels, 60);
        assert!((o.sphericity - want).abs() < 1e-12, "{} {want}", o.sphericity);
        assert_eq!((o.mean, o.min, o.max, o.confidence, o.count), (9.0, 9, 9, 0.0, 1));
    }
}

// --- Sources, options, errors ---------------------------------------------------------------

#[test]
fn summary_and_options() {
    let mut out = TiledOutcome {
        objects: Vec::new(),
        blocks: 8,
        near_border: 214,
        reprocessed: 3,
        large_components: 3,
        pieces: 0,
    };
    assert_eq!(tiling_summary(&out), "214 objects near block borders, 3 processed again, 0 pieces of too large objects");
    (out.near_border, out.pieces) = (1, 1);
    assert_eq!(tiling_summary(&out), "1 object near block borders, 3 processed again, 1 piece of too large objects");

    let d = TilingOptions::default();
    assert_eq!((d.block, d.margin, d.max_object_voxels), ([256; 3], 32, 64 * 1024 * 1024));
    assert_eq!(d.connectivity, Connectivity::TwentySix);
    assert_eq!(TilingOptions::for_object(10.0), TilingOptions { margin: 30, ..d });
    assert_eq!(TilingOptions::for_object(9.5).margin, 29);
    for (diameter, margin) in [(0.0, 8), (1.0, 8), (-4.0, 8), (f64::NAN, 8), (50.0, 128), (f64::INFINITY, 128)] {
        assert_eq!(TilingOptions::for_object(diameter).margin, margin, "{diameter}");
    }
}

#[test]
fn mask_sources() {
    let mask = noise([20, 14, 12], 20, 9);
    let dims = Dims::new(20, 14, 12);
    let mut source = BlockMask::new(&mask);
    assert_eq!(source.dims(), dims);
    let part = source.read(VoxelBox::new([3, 2, 1], [4, 5, 6])).unwrap();
    assert_eq!(part.size, [4, 5, 6]);
    assert_eq!(part.get(1, 2, 3), mask.get(4, 4, 4));
    assert!(source.read(VoxelBox::new([18, 0, 0], [3, 1, 1])).is_err());
    assert!(source.read(VoxelBox::new([u32::MAX, 0, 0], [2, 1, 1])).is_err());
    let damaged = Block { size: [4, 4, 4], data: vec![0u8; 5] };
    assert!(BlockMask::new(&damaged).read(VoxelBox::new([0; 3], [1; 3])).is_err());

    // A function that reads box by box gives the same result, and no box is larger than an
    // extended block while nothing goes to level 2.
    let volume = volume_for(mask.size);
    let mut boxes = Vec::new();
    let mut inner = BlockMask::new(&mask);
    let mut reader = FnMask::new(dims, |b| {
        boxes.push(b);
        inner.read(b)
    });
    assert_eq!(reader.dims(), dims);
    let opts = options([8; 3], 20);
    let out = objects_tiled(&mut reader, &volume, None, &opts, &CancelToken::new(), None).unwrap();
    assert_eq!(out, tiled(&mask, &volume, None, &opts));
    assert_eq!(out.large_components, 0);
    assert_eq!(boxes.len(), out.blocks as usize);
    assert!(boxes.iter().all(|b| b.size.iter().all(|&s| s <= 8 + 2 * 20)));
}

#[test]
fn errors_cancel_and_progress() {
    let mask = noise([20, 14, 12], 30, 10);
    let volume = volume_for(mask.size);
    let cancel = CancelToken::new();
    let opts = options([8; 3], 2);
    let run = |mask: &mut dyn MaskSource, split, opts: &TilingOptions| {
        objects_tiled(mask, &volume, split, opts, &CancelToken::new(), None)
    };

    let progress = Progress::default();
    let out = objects_tiled(&mut BlockMask::new(&mask), &volume, None, &opts, &cancel, Some(&progress)).unwrap();
    assert_eq!((progress.total(), progress.done()), (3 * 2 * 2, 3 * 2 * 2));
    assert_eq!(out.blocks, 12);

    let small = noise([20, 14, 11], 30, 10);
    assert!(matches!(run(&mut BlockMask::new(&small), None, &opts), Err(Error::Invalid(_))));
    for bad in [TilingOptions { block: [8, 0, 8], ..opts }, TilingOptions { margin: 0, ..opts }] {
        assert!(matches!(run(&mut BlockMask::new(&mask), None, &bad), Err(Error::Invalid(_))), "{bad:?}");
    }
    let split = SplitOptions { min_depth_um: f64::NAN, smooth_vox: 0.0 };
    assert!(matches!(run(&mut BlockMask::new(&mask), Some(&split), &opts), Err(Error::Invalid(_))));
    // Huge sizes are no problem: one block, one box.
    let huge = TilingOptions { block: [u32::MAX; 3], margin: u32::MAX, max_object_voxels: u64::MAX, ..opts };
    assert_eq!(run(&mut BlockMask::new(&mask), None, &huge).unwrap().blocks, 1);

    let dims = volume.dims();
    let mut wrong_size = FnMask::new(dims, |b: VoxelBox| Ok(Block::new([b.size[0] + 1, b.size[1], b.size[2]])));
    assert!(matches!(run(&mut wrong_size, None, &opts), Err(Error::Invalid(_))));
    let mut wrong_data = FnMask::new(dims, |b: VoxelBox| Ok(Block { size: b.size, data: vec![1u8; 3] }));
    assert!(matches!(run(&mut wrong_data, None, &opts), Err(Error::Invalid(_))));
    let mut failing = FnMask::new(dims, |_| Err(Error::other("disk gone")));
    assert!(matches!(run(&mut failing, None, &opts), Err(Error::Other(_))));
    // A source that gives something else the second time: an error, no panic and no endless loop.
    let mut reads = 0;
    let mut changing = FnMask::new(dims, |b: VoxelBox| {
        reads += 1;
        let v = u8::from(reads == 1);
        Ok(Block { size: b.size, data: vec![v; b.voxels()] })
    });
    assert!(matches!(run(&mut changing, None, &opts), Err(Error::Invalid(_))));

    // Cancelled before the start, and while running: in level 1, in level 2 and in the pieces.
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert!(matches!(
        objects_tiled(&mut BlockMask::new(&mask), &volume, None, &opts, &cancelled, None),
        Err(Error::Cancelled)
    ));
    let full = Block { size: mask.size, data: vec![1u8; mask.data.len()] };
    for max in [u64::MAX, 40] {
        for stop_at in [1, 2, 3, 6] {
            let token = CancelToken::new();
            let mut inner = BlockMask::new(&full);
            let mut reads = 0;
            let mut source = FnMask::new(dims, |b| {
                reads += 1;
                if reads == stop_at {
                    token.cancel();
                }
                inner.read(b)
            });
            let opts = TilingOptions { max_object_voxels: max, ..opts };
            let result = objects_tiled(&mut source, &volume, None, &opts, &token, None);
            assert!(matches!(result, Err(Error::Cancelled)), "max {max} read {stop_at}");
            assert_eq!(reads, stop_at, "nothing is read after the cancel");
        }
    }
}

#[test]
fn does_not_depend_on_threads() {
    let mut mask: BlockU8 = Block::new([40, 24, 24]);
    ball(&mut mask, [12.0, 12.0, 12.0], 6.0);
    ball(&mut mask, [22.0, 12.0, 12.0], 6.0);
    ball(&mut mask, [34.0, 6.0, 6.0], 3.0);
    let volume = volume_for(mask.size);
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| tiled(&mask, &volume, Some(&SPLIT), &options([16; 3], 4)))
    };
    assert_eq!(run(1), run(4));
}
