//! "Propose classes": groups of voxels that look alike, without painting.
//!
//! 1. **Sample.** 262 144 voxels ([`SAMPLES`]) at random places of the scan, or of the mask. The
//!    scaling laws of e-means were fitted for 100 000 rows and more, and their share of a group is
//!    then right to about half a percent; more rows change nothing that a user sees. The
//!    voxels come from 2048 small blocks at random places, 128 random voxels from each: the features
//!    need the voxels around, and a block shares them. A scan (or a mask) with fewer voxels is
//!    used whole.
//! 2. **Standardise.** `z = (value - mean) / deviation` for each channel, with the mean and the
//!    standard deviation of the sample. Without it the channel with the largest numbers would
//!    decide alone. A channel that has one value everywhere does not count. Then every feature
//!    but "Smoothed" counts a quarter ([`weights`]).
//! 3. **Cluster.** e-means ([`rvox_cluster`]) from 8 random starts; the one with the lowest loss
//!    stays. With so few groups one start can end in a poor place, and a run takes 0.1 s.
//! 4. **Order.** The groups are numbered from dark to bright.
//!
//! All random choices come from one seed, so the same scan and the same settings give the same
//! proposal. (The features of two graphics cards can differ in the last digits.)
//!
//! [`seed_voxels`] chooses the voxels that become painted labels when the user takes the groups
//! as classes.

use crate::compute::Compute;
use crate::groups::{GROUPS, Group, Proposal, clearness};
use rayon::prelude::*;
use rvox_cluster::{EMeans, Rng, emeans};
use rvox_core::{BitMask, CancelToken, Dims, Error, FeatureKind, FeatureSet, IntensityWindow, Progress, Result, Volume, VoxelBox};
use rvox_features_gpu::{GpuFeatureTile, GpuFeatures};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

/// Voxels that are looked at to find the groups.
pub const SAMPLES: usize = 1 << 18;
/// Side of a block of the sample in voxels, and the voxels that are taken from each.
const BLOCK_SIDE: u32 = 16;
const PER_BLOCK: usize = 128;
/// Side of the tiles of a scan that is used whole.
const WHOLE_SIDE: u32 = 64;
/// Seed of every proposal.
pub const SEED: u64 = 1;
/// Runs of e-means from other start centres.
const STARTS: u64 = 8;
/// Voxels of the shown slice, and of the scan, that are looked at to choose labels.
const LABEL_SAMPLES: usize = 1 << 16;
/// Labelled spots for each group: in the shown slice, and in the rest of the scan.
pub const SPOTS: [usize; 2] = [30, 70];
/// Radius of a spot in voxels: at most 13 voxels.
const SPOT_RADIUS: i32 = 2;
/// Smallest distance of two spots of one group in voxels.
const SPOT_GAP: i64 = 8;
/// Blocks that a graphics card has at a time.
const IN_FLIGHT: usize = 24;
/// Longest wait for one block.
const TIMEOUT: Duration = Duration::from_secs(60);

/// What a proposal is made from.
#[derive(Clone)]
pub struct ProposeRequest {
    pub volume: Volume,
    /// Take voxels of this mask only.
    pub mask: Option<Arc<BitMask>>,
    /// The features, in voxels of the scan.
    pub features: FeatureSet,
    pub window: IntensityWindow,
    /// Number of groups, 2 to 8.
    pub k: u32,
}

/// How long the parts of a proposal took, in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProposeTimes {
    /// The features of the sample.
    pub sample: f32,
    /// e-means, all starts.
    pub cluster: f32,
}

/// Voxels to look at, in boxes that hold them.
type Plan = Vec<(VoxelBox, Vec<[u32; 3]>)>;

/// The places of `n` voxels drawn at random from the scan or from the mask, a voxel perhaps twice.
fn random_voxels(dims: Dims, mask: Option<(&BitMask, u64)>, n: usize, rng: &mut Rng) -> Vec<[u32; 3]> {
    let (nx, ny) = (u64::from(dims.x), u64::from(dims.y));
    let Some((mask, count)) = mask else {
        return (0..n).map(|_| rng.below(dims.voxels() as u64)).map(|i| [(i % nx) as u32, (i / nx % ny) as u32, (i / (nx * ny)) as u32]).collect();
    };
    // The numbers of the drawn voxels among those of the mask, found in one walk over the words.
    let mut wanted: Vec<u64> = (0..n).map(|_| rng.below(count)).collect();
    wanted.sort_unstable();
    let (mut out, mut seen, mut next) = (Vec::with_capacity(n), 0u64, 0);
    let row_words = mask.row_words();
    for (w, &word) in mask.words().iter().enumerate() {
        let ones = u64::from(word.count_ones());
        while next < wanted.len() && wanted[next] < seen + ones {
            // The bit number `wanted - seen` of the set bits of this word.
            let mut bits = word;
            (0..wanted[next] - seen).for_each(|_| bits &= bits - 1);
            let row = w / row_words;
            out.push([(w % row_words) as u32 * 64 + bits.trailing_zeros(), row as u32 % dims.y, row as u32 / dims.y]);
            next += 1;
        }
        seen += ones;
    }
    out
}

/// The voxels of a box that lie in the mask.
fn voxels_of(at: VoxelBox, mask: Option<&BitMask>) -> Vec<[u32; 3]> {
    let end = at.end();
    let all = (at.origin[2]..end[2]).flat_map(|z| (at.origin[1]..end[1]).flat_map(move |y| (at.origin[0]..end[0]).map(move |x| [x, y, z])));
    all.filter(|&[x, y, z]| mask.is_none_or(|m| m.get(x, y, z))).collect()
}

/// Which voxels of the scan are looked at: `most` at random, or all when there are not more.
fn plan_scan(dims: Dims, mask: Option<&BitMask>, most: usize, seed: u64) -> Plan {
    let count = mask.map_or(dims.voxels() as u64, BitMask::count);
    if count <= most as u64 {
        let tiles = VoxelBox::tiles(dims, [WHOLE_SIDE; 3]).into_iter();
        return tiles.filter(|t| mask.is_none_or(|m| m.any_in(*t))).map(|t| (t, voxels_of(t, mask))).collect();
    }
    let mut rng = Rng::new(seed);
    let size = dims.as_array().map(|d| d.min(BLOCK_SIDE));
    let middles = random_voxels(dims, mask.map(|m| (m, count)), most / PER_BLOCK, &mut rng);
    let mut plan: Plan = middles
        .into_iter()
        .map(|p| {
            // A block around the drawn voxel, which can lie anywhere in it: so a voxel near the
            // border of a mask has nearly the same chance as one in the middle.
            let origin = [0, 1, 2].map(|a| p[a].saturating_sub(rng.below(size[a].into()) as u32).min(dims.as_array()[a] - size[a]));
            let block = VoxelBox::new(origin, size);
            let inside = voxels_of(block, mask);
            (block, (0..PER_BLOCK).map(|_| inside[rng.below(inside.len() as u64) as usize]).collect())
        })
        .collect();
    // In the order of the file, which may be mapped from the disk.
    plan.sort_by_key(|(b, _)| [b.origin[2], b.origin[1], b.origin[0]]);
    plan
}

/// About `most` random voxels of one slice.
fn plan_slice(dims: Dims, mask: Option<&BitMask>, slice: VoxelBox, most: usize, seed: u64) -> Plan {
    let mut rng = Rng::new(seed);
    let share = most as f64 / slice.voxels().max(1) as f64;
    let mut tiles = VoxelBox::tiles(Dims::new(slice.size[0], slice.size[1], slice.size[2]), [128; 3]);
    tiles.iter_mut().for_each(|t| (0..3).for_each(|a| t.origin[a] += slice.origin[a]));
    debug_assert!(tiles.iter().all(|t| VoxelBox::of_dims(dims).intersect(t) == *t));
    let tiles = tiles.into_iter().map(|t| (t, voxels_of(t, mask).into_iter().filter(|_| rng.unit() < share).collect::<Vec<_>>()));
    tiles.filter(|t| !t.1.is_empty()).collect()
}

/// The features of the voxels of a plan, voxel after voxel in the order of the plan.
fn rows(volume: &Volume, plan: &Plan, set: &FeatureSet, window: IntensityWindow, compute: &Compute, cancel: &CancelToken, progress: Option<&Progress>) -> Result<Vec<f32>> {
    if let Some(p) = progress {
        p.set_done(0);
        p.set_total(plan.len() as u64);
    }
    let d = set.channels();
    let mut out: Vec<Vec<f32>> = Vec::new();
    if let Some(main) = &compute.gpu {
        match rows_on_cards(main, &compute.helpers, volume, plan, set, window, cancel, progress) {
            Ok(r) => out = r,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => log::warn!("the GPU cannot compute the features of the sample, the CPU is used instead: {e}"),
        }
    }
    if out.is_empty() {
        if let Some(p) = progress {
            p.set_done(0);
        }
        let one = |(at, points): &(VoxelBox, Vec<[u32; 3]>)| {
            let blocks = rvox_features::compute_region(volume, *at, set, window, cancel)?;
            if let Some(p) = progress {
                p.add(1);
            }
            Ok(points.iter().flat_map(|p| blocks.iter().map(move |b| b.get(p[0] - at.origin[0], p[1] - at.origin[1], p[2] - at.origin[2]))).collect())
        };
        out = plan.par_iter().map(one).collect::<Result<_>>()?;
    }
    debug_assert!(out.iter().zip(plan).all(|(r, p)| r.len() == p.1.len() * d));
    Ok(out.concat())
}

const WORKING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;

/// A block whose features are on their way back.
struct Flight {
    /// Its number in the plan.
    number: usize,
    staging: wgpu::Buffer,
    state: Arc<AtomicU8>,
}

type CardHandle = (wgpu::Device, wgpu::Queue);

#[allow(clippy::too_many_arguments)]
fn rows_on_cards(
    main: &CardHandle,
    helpers: &[CardHandle],
    volume: &Volume,
    plan: &Plan,
    set: &FeatureSet,
    window: IntensityWindow,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<Vec<Vec<f32>>> {
    let next = AtomicUsize::new(0);
    let out = Mutex::new(vec![Vec::new(); plan.len()]);
    let card = |(device, queue): &CardHandle| -> Result<()> {
        let features = GpuFeatures::new(device, queue)?;
        let _keep = features.keep_buffers();
        let mut flights: VecDeque<Flight> = VecDeque::new();
        loop {
            while flights.len() < IN_FLIGHT {
                cancel.check()?;
                let number = next.fetch_add(1, Ordering::Relaxed);
                let Some((at, _)) = plan.get(number) else { break };
                let tile = if set.is_reduced() {
                    features.compute_levels_to_buffer(&rvox_features::tile_levels(volume, *at, set, window)?, window, set)?
                } else {
                    features.compute_raw_to_buffer(&rvox_features::tile_input_raw(volume, *at, set), window, set)?
                };
                flights.push_back(read_later(device, queue, number, &tile));
                features.recycle(tile);
            }
            let Some(f) = flights.pop_front() else { return Ok(()) };
            wait(device, &f.state)?;
            let (at, points) = &plan[f.number];
            let data = f.staging.slice(..).get_mapped_range().map_err(|e| Error::Gpu(format!("could not map the features: {e}")))?;
            let values: &[f32] = bytemuck::cast_slice(&data);
            let n = at.voxels();
            let index = |p: &[u32; 3]| {
                let o = [0, 1, 2].map(|a| (p[a] - at.origin[a]) as usize);
                o[0] + at.size[0] as usize * (o[1] + at.size[1] as usize * o[2])
            };
            let got = points.iter().map(index).flat_map(|v| (0..set.channels()).map(move |c| values[c * n + v])).collect();
            out.lock().unwrap_or_else(PoisonError::into_inner)[f.number] = got;
            if let Some(p) = progress {
                p.add(1);
            }
        }
    };
    std::thread::scope(|s| {
        let others: Vec<_> = helpers.iter().map(|h| s.spawn(move || card(h))).collect();
        let first = card(main);
        // A block of a card that failed is missing: the caller then does all on the processor.
        others.into_iter().map(|o| o.join().unwrap_or_else(|_| Err(Error::other("the thread of a graphics card stopped")))).fold(first, Result::and)
    })?;
    Ok(out.into_inner().unwrap_or_else(PoisonError::into_inner))
}

/// Copy the features of a tile into a buffer that the processor can read, when they are there.
fn read_later(device: &wgpu::Device, queue: &wgpu::Queue, number: usize, tile: &GpuFeatureTile) -> Flight {
    let bytes = u64::from(tile.voxels) * u64::from(tile.channels) * 4;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rvox sample readback"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("rvox sample readback") });
    encoder.copy_buffer_to_buffer(&tile.buffer, 0, &staging, 0, bytes);
    queue.submit([encoder.finish()]);
    let state = Arc::new(AtomicU8::new(WORKING));
    let note = state.clone();
    staging.slice(..).map_async(wgpu::MapMode::Read, move |r| note.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release));
    Flight { number, staging, state }
}

fn wait(device: &wgpu::Device, state: &AtomicU8) -> Result<()> {
    let start = Instant::now();
    loop {
        match state.load(Ordering::Acquire) {
            READY => return Ok(()),
            FAILED => return Err(Error::Gpu("the features of a block could not be read back".into())),
            _ => {}
        }
        device.poll(wgpu::PollType::Poll).map_err(|e| Error::Gpu(format!("waiting for the GPU: {e}")))?;
        if start.elapsed() > TIMEOUT {
            return Err(Error::Gpu("the graphics card does not answer (is the driver hung?)".into()));
        }
        if state.load(Ordering::Acquire) == WORKING {
            // Looking, not a blocking wait: see `scan/card.rs`.
            std::thread::sleep(Duration::from_micros(100));
        }
    }
}

/// Mean and standard deviation of each channel. The deviation of a channel without any spread
/// (below a millionth of the grey scale) is 0.
fn spread(x: &[f32], d: usize) -> (Vec<f32>, Vec<f32>) {
    let n = (x.len() / d).max(1) as f64;
    let mut mean = vec![0f64; d];
    x.chunks_exact(d).for_each(|r| mean.iter_mut().zip(r).for_each(|(m, &v)| *m += f64::from(v) / n));
    let mut square = vec![0f64; d];
    x.chunks_exact(d).for_each(|r| (0..d).for_each(|a| square[a] += (f64::from(r[a]) - mean[a]).powi(2) / n));
    let deviation = square.iter().map(|s| s.sqrt() as f32).map(|s| if s > 1e-6 { s } else { 0.0 }).collect();
    (mean.into_iter().map(|m| m as f32).collect(), deviation)
}

/// Weight of a channel that is not a smoothed grey value.
const TEXTURE_WEIGHT: f32 = 0.25;

/// The weight of each channel in the distance: 1 for "Smoothed", a quarter for all others.
///
/// Why: edges, blobs and texture are near 0 in most voxels and very large at the few voxels of a
/// border. With equal weights those few voxels pull a group to themselves ("all borders"), and two
/// materials end in one group. Measured on six synthetic scenes of known materials, voxels with
/// the right group: 50 to 94 % with equal weights, 89 to 99.7 % with a quarter. Two materials of
/// one grey value that differ in their texture only were still told apart (99.5 %) with the
/// texture feature ticked. With no "Smoothed" ticked all weights are equal, which changes nothing.
fn weights(set: &FeatureSet) -> Vec<f32> {
    let one = |f: &rvox_core::FeatureSpec| {
        let w = if f.kind == FeatureKind::Smoothed { 1.0 } else { TEXTURE_WEIGHT };
        vec![w; f.kind.channels(set.neighbourhood)]
    };
    set.features.iter().flat_map(one).collect()
}

fn grey(volume: &Volume, [x, y, z]: [u32; 3]) -> f64 {
    let d = volume.dims();
    let i = x as usize + d.x as usize * (y as usize + d.y as usize * z as usize);
    volume.as_u8().map_or_else(|| volume.as_u16().map_or(0.0, |v| f64::from(v[i])), |v| f64::from(v[i]))
}

fn voxel_um(volume: &Volume) -> f64 {
    let v = volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    if v.is_finite() && v > 0.0 { v } else { 1.0 }
}

/// Find `k` groups in a scan. The progress counts the blocks of the sample.
///
/// Errors: no feature, a number of groups that is not possible, a mask without enough voxels, a
/// scan of one grey value, a cancel.
pub fn propose(r: &ProposeRequest, compute: &Compute, cancel: &CancelToken, progress: Option<&Progress>) -> Result<(Proposal, ProposeTimes)> {
    let started = Instant::now();
    let d = r.features.channels();
    if d == 0 {
        return Err(Error::invalid("tick at least one feature"));
    }
    if !(GROUPS.0..=GROUPS.1).contains(&r.k) {
        return Err(Error::invalid(format!("{} groups are not possible: choose {} to {}", r.k, GROUPS.0, GROUPS.1)));
    }
    let mask = r.mask.as_deref();
    if mask.is_some_and(|m| m.dims() != r.volume.dims()) {
        return Err(Error::invalid("the mask does not have the size of the scan"));
    }
    let plan = plan_scan(r.volume.dims(), mask, SAMPLES, SEED);
    let points: Vec<[u32; 3]> = plan.iter().flat_map(|p| p.1.iter().copied()).collect();
    if points.len() < 10 * r.k as usize {
        return Err(Error::invalid(format!("{} voxels are too few to find {} groups", points.len(), r.k)));
    }
    let mut x = rows(&r.volume, &plan, &r.features, r.window, compute, cancel, progress)?;
    let sample = started.elapsed().as_secs_f32();

    let clustering = Instant::now();
    let (mean, deviation) = spread(&x, d);
    let width: Vec<f32> = deviation.iter().zip(weights(&r.features)).map(|(s, w)| s / w).collect();
    if width.iter().all(|&s| s == 0.0) {
        return Err(Error::invalid("all voxels look the same, there are no groups"));
    }
    for row in x.chunks_exact_mut(d) {
        for a in 0..d {
            row[a] = if width[a] > 0.0 { (row[a] - mean[a]) / width[a] } else { 0.0 };
        }
    }
    let runs: Vec<(f64, Vec<f32>, usize)> = (0..STARTS)
        .into_par_iter()
        .map(|s| {
            let o = EMeans { k: r.k as usize, seed: SEED.wrapping_add(s * 7919), ..Default::default() };
            let found = emeans(&x, d, &o, None, cancel)?;
            Ok((rvox_cluster::loss(&x, d, &found.centres), found.centres, found.recipe.batch))
        })
        .collect::<Result<_>>()?;
    let (loss, centres, batch) = runs.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).ok_or_else(|| Error::other("no run"))?;

    // The share and the mean grey value of each group, then the order from dark to bright.
    let k = r.k as usize;
    let (mut count, mut sum) = (vec![0u64; k], vec![0f64; k]);
    for (row, &p) in x.chunks_exact(d).zip(&points) {
        let j = rvox_cluster::nearest(row, &centres).0;
        count[j] += 1;
        sum[j] += grey(&r.volume, p);
    }
    let of = |j: usize| if count[j] > 0 { sum[j] / count[j] as f64 } else { f64::MAX };
    let mut order: Vec<usize> = (0..k).collect();
    order.sort_by(|&a, &b| of(a).total_cmp(&of(b)));
    let centres: Vec<f32> = order.iter().flat_map(|&j| centres[j * d..(j + 1) * d].iter().copied()).collect();
    let groups = order
        .iter()
        .enumerate()
        .map(|(i, &j)| Group {
            name: format!("Group {}", i + 1),
            centres: vec![i as u8],
            share: (count[j] as f64 / points.len() as f64) as f32,
            grey: if count[j] > 0 { of(j) as f32 } else { 0.0 },
            ticked: count[j] > 0,
        })
        .collect();
    let times = ProposeTimes { sample, cluster: clustering.elapsed().as_secs_f32() };
    log::info!(
        "{k} groups from {} voxels with {d} feature values each: features {:.2} s, e-means {:.2} s ({STARTS} starts, batches of {batch}), loss {loss:.4}",
        points.len(),
        times.sample,
        times.cluster
    );
    Ok((Proposal::new(r.k, SEED, r.features.clone(), voxel_um(&r.volume), points.len() as u32, mean, width, centres, groups), times))
}

/// The voxels that become the painted labels of each group.
///
/// Not all voxels of a group, and not any: the classifier shall learn what a group looks like, not
/// copy the borders that the clustering drew. For each group: random voxels of the shown slice and of
/// the whole scan; the clearer half of them ([`clearness`]: near their own centre and far from the
/// next group); of these up to 30 places in the slice and 70 in the scan ([`SPOTS`]), at least 8
/// voxels apart; and at each place a spot of radius 2 (at most 13 voxels) without the voxels that
/// belong to another group or are less clear. So a group gets 1300 voxels at most.
///
/// `slice`: the box of the shown slice. The spots are flat, along the axis on which that box is one
/// voxel deep.
pub fn seed_voxels(p: &Proposal, r: &ProposeRequest, slice: VoxelBox, compute: &Compute, cancel: &CancelToken) -> Result<Vec<Vec<[u32; 3]>>> {
    let (rule, set, mask, dims) = (p.rule(), &p.features, r.mask.as_deref(), r.volume.dims());
    let d = set.channels();
    let axis = (0..3).rev().find(|&a| slice.size[a] == 1).unwrap_or(2);
    // Other voxels than those that made the groups.
    let plans = [plan_slice(dims, mask, slice, LABEL_SAMPLES, p.seed + 1), plan_scan(dims, mask, LABEL_SAMPLES, p.seed + 2)];
    let mut found: Vec<Vec<([u32; 3], f32, usize)>> = vec![Vec::new(); p.groups.len()];
    for (from, plan) in plans.iter().enumerate() {
        let x = rows(&r.volume, plan, set, r.window, compute, cancel, None)?;
        for (row, &at) in x.chunks_exact(d).zip(plan.iter().flat_map(|b| &b.1)) {
            let (g, own, next) = rule.nearest(|a| row[a]);
            found[usize::from(g) - 1].push((at, clearness(own, next), from));
        }
    }
    let mut rng = Rng::new(p.seed + 3);
    let mut out = Vec::with_capacity(found.len());
    for (g, mut candidates) in found.into_iter().enumerate() {
        candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
        candidates.truncate(candidates.len().div_ceil(2));
        let least = candidates.last().map_or(0.0, |c| c.1);
        let mut places: Vec<[u32; 3]> = Vec::new();
        let mut left = SPOTS;
        for i in rng.permutation(candidates.len()) {
            let (at, _, from) = candidates[i as usize];
            let near = |p: &[u32; 3]| (0..3).map(|a| (i64::from(p[a]) - i64::from(at[a])).pow(2)).sum::<i64>() < SPOT_GAP * SPOT_GAP;
            if left[from] > 0 && !places.iter().any(near) {
                left[from] -= 1;
                places.push(at);
            }
            if left == [0; 2] {
                break;
            }
        }
        let spots: Vec<[u32; 3]> = places.iter().flat_map(|&at| spot(at, axis, dims)).filter(|&[x, y, z]| mask.is_none_or(|m| m.get(x, y, z))).collect();
        let x = rvox_features::sample_features(&r.volume, set, r.window, &spots, cancel)?;
        let mut voxels = places.clone();
        for (row, &at) in x.chunks_exact(d).zip(&spots) {
            let (of, own, next) = rule.nearest(|a| row[a]);
            if usize::from(of) == g + 1 && clearness(own, next) >= least {
                voxels.push(at);
            }
        }
        voxels.sort_unstable();
        voxels.dedup();
        out.push(voxels);
    }
    Ok(out)
}

/// The voxels of a flat disc around `at`, inside the scan.
fn spot(at: [u32; 3], axis: usize, dims: Dims) -> Vec<[u32; 3]> {
    let (u, v) = [(1, 2), (0, 2), (0, 1)][axis];
    let r = SPOT_RADIUS;
    let mut out = Vec::new();
    for (a, b) in (-r..=r).flat_map(|b| (-r..=r).map(move |a| (a, b))).filter(|(a, b)| a * a + b * b <= r * r) {
        let mut p = at;
        let (pu, pv) = (at[u].checked_add_signed(a), at[v].checked_add_signed(b));
        if let (Some(pu), Some(pv)) = (pu, pv)
            && pu < dims.as_array()[u]
            && pv < dims.as_array()[v]
        {
            (p[u], p[v]) = (pu, pv);
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_voxels_of_a_mask_are_in_the_mask_and_even() {
        let dims = Dims::new(130, 20, 12);
        let mut mask = BitMask::new(dims);
        // Two boxes: 1/4 of the mask in the first.
        for z in 2..6 {
            for y in 3..13 {
                mask.set_run(y, z, 60, 70);
                mask.set_run(y, z + 6, 100, 130);
            }
        }
        let count = mask.count();
        let got = random_voxels(dims, Some((&mask, count)), 8000, &mut Rng::new(3));
        assert_eq!(got.len(), 8000);
        assert!(got.iter().all(|&[x, y, z]| mask.get(x, y, z)));
        let first = got.iter().filter(|p| p[2] < 6).count();
        assert!((1800..2200).contains(&first), "{first}");
        let all = random_voxels(dims, None, 8000, &mut Rng::new(3));
        assert!((1800..2200).contains(&all.iter().filter(|p| p[2] < 3).count()));
        assert!(all.iter().all(|p| p[0] < 130 && p[1] < 20 && p[2] < 12));
    }

    #[test]
    fn a_plan_has_the_wanted_number_of_voxels() {
        let dims = Dims::new(300, 90, 7);
        let plan = plan_scan(dims, None, 1 << 14, 1);
        assert_eq!(plan.iter().map(|p| p.1.len()).sum::<usize>(), 1 << 14);
        assert!(plan.iter().all(|(b, p)| VoxelBox::of_dims(dims).intersect(b) == *b && p.iter().all(|&p| b.contains(p))));
        assert_eq!(plan, plan_scan(dims, None, 1 << 14, 1), "the same seed, the same voxels");
        assert_ne!(plan, plan_scan(dims, None, 1 << 14, 2));
        // Fewer voxels than wanted: each one time.
        let mut mask = BitMask::new(dims);
        mask.set_run(50, 3, 10, 200);
        let mut few: Vec<[u32; 3]> = plan_scan(dims, Some(&mask), 1 << 14, 1).into_iter().flat_map(|p| p.1).collect();
        few.sort_unstable();
        assert_eq!(few, (10..200).map(|x| [x, 50, 3]).collect::<Vec<_>>());
        let slice = plan_slice(dims, None, VoxelBox::new([0, 0, 4], [300, 90, 1]), 5000, 1);
        let n = slice.iter().map(|p| p.1.len()).sum::<usize>();
        assert!((4600..5400).contains(&n) && slice.iter().all(|p| p.1.iter().all(|v| v[2] == 4)));
    }

    #[test]
    fn a_spot_is_a_flat_disc_inside_the_scan() {
        let dims = Dims::new(10, 10, 10);
        assert_eq!(spot([5, 5, 5], 2, dims).len(), 13);
        assert!(spot([5, 5, 5], 0, dims).iter().all(|p| p[0] == 5));
        assert_eq!(spot([0, 0, 3], 2, dims).len(), 6);
    }
}
