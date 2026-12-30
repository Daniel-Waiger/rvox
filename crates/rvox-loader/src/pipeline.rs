//! The load pipeline (internal). See the crate docs in `lib.rs` for the API.

use crate::{LoadInfo, LoadStats, Loaded};
use rayon::{ThreadPool, ThreadPoolBuilder};
use rvox_cache::{Cache, CacheKey};
use rvox_core::{
    CancelToken, Dims, Error, Histogram, LoadOptions, LoadQuality, Progress, Result, Roi, SliceStack, Volume, VolumeMeta,
    VoxelType,
};
use rvox_decode::{DecodePlan, Scratch, XyFilter};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Events handed to the caller of [`run`].
pub(crate) enum Ev<'a> {
    Started(&'a LoadInfo),
    Preview(&'a Volume, &'a Histogram, Duration),
}

/// A finished volume that should be written to the cache after delivery.
pub(crate) struct Pending {
    pub key: CacheKey,
    pub volume: Volume,
    pub histogram: Histogram,
}

/// Worker threads when `LoadOptions::threads == 0`.
///
/// I/O-bound decoding (read + decimate + page-fault the output) scales past
/// the physical core count on SSD / network storage, but returns flatten out
/// (measurements: see `examples/bench_load.rs` and the crate report).
pub(crate) fn default_threads() -> usize {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    cores.clamp(1, DEFAULT_MAX_THREADS)
}
const DEFAULT_MAX_THREADS: usize = 12;

fn make_pool(threads: usize) -> Result<ThreadPool> {
    ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .thread_name(|i| format!("rvox-load-{i}"))
        .build()
        .map_err(|e| Error::other(format!("could not create the loader thread pool: {e}")))
}

// ---------------------------------------------------------------------------
// Voxel abstraction so the pass is written once for u8 and u16
// ---------------------------------------------------------------------------

trait Voxel: Copy + Default + Send + Sync + bytemuck::Zeroable + 'static {
    const TYPE: VoxelType;
    /// Histogram scratch owned by one worker.
    type Work: Default + Send;
    fn decode(path: &Path, plan: &DecodePlan, scratch: &mut Scratch, out: &mut [Self]) -> Result<()>;
    fn accumulate(data: &[Self], bins: &mut [u64], work: &mut Self::Work);
    fn add(acc: &mut [u32], slice: &[Self]);
    fn finish(acc: &[u32], count: u32, out: &mut [Self]);
    fn into_volume(dims: Dims, spacing: [f64; 3], data: Vec<Self>) -> Result<Volume>;
}

impl Voxel for u8 {
    const TYPE: VoxelType = VoxelType::U8;
    type Work = ();
    fn decode(path: &Path, plan: &DecodePlan, scratch: &mut Scratch, out: &mut [u8]) -> Result<()> {
        rvox_decode::decode_u8(path, plan, scratch, out)
    }
    fn accumulate(data: &[u8], bins: &mut [u64], _: &mut ()) {
        rvox_proc::accumulate_u8(data, bins);
    }
    fn add(acc: &mut [u32], slice: &[u8]) {
        rvox_proc::average_into_u8(acc, slice);
    }
    fn finish(acc: &[u32], count: u32, out: &mut [u8]) {
        rvox_proc::finish_average_u8(acc, count, out);
    }
    fn into_volume(dims: Dims, spacing: [f64; 3], data: Vec<u8>) -> Result<Volume> {
        Volume::from_u8(dims, spacing, data)
    }
}

impl Voxel for u16 {
    const TYPE: VoxelType = VoxelType::U16;
    /// Four interleaved count tables (avoids store-to-load stalls on runs of
    /// equal values); allocated once per worker, not per slice.
    type Work = Vec<u32>;
    fn decode(path: &Path, plan: &DecodePlan, scratch: &mut Scratch, out: &mut [u16]) -> Result<()> {
        rvox_decode::decode_u16(path, plan, scratch, out)
    }
    fn accumulate(data: &[u16], bins: &mut [u64], work: &mut Vec<u32>) {
        if bins.len() < 65536 || data.len() < 4096 {
            let last = bins.len().saturating_sub(1);
            for &v in data {
                if let Some(b) = bins.get_mut((v as usize).min(last)) {
                    *b += 1;
                }
            }
            return;
        }
        work.clear();
        work.resize(4 * 65536, 0);
        let (t0, rest) = work.split_at_mut(65536);
        let (t1, rest) = rest.split_at_mut(65536);
        let (t2, t3) = rest.split_at_mut(65536);
        let (body, rem) = data.as_chunks::<4>();
        for c in body {
            t0[c[0] as usize] += 1;
            t1[c[1] as usize] += 1;
            t2[c[2] as usize] += 1;
            t3[c[3] as usize] += 1;
        }
        for &v in rem {
            t0[v as usize] += 1;
        }
        for (i, b) in bins.iter_mut().take(65536).enumerate() {
            *b += t0[i] as u64 + t1[i] as u64 + t2[i] as u64 + t3[i] as u64;
        }
    }
    fn add(acc: &mut [u32], slice: &[u16]) {
        rvox_proc::average_into_u16(acc, slice);
    }
    fn finish(acc: &[u32], count: u32, out: &mut [u16]) {
        rvox_proc::finish_average_u16(acc, count, out);
    }
    fn into_volume(dims: Dims, spacing: [f64; 3], data: Vec<u16>) -> Result<Volume> {
        Volume::from_u16(dims, spacing, data)
    }
}

// ---------------------------------------------------------------------------
// One parallel pass over the slice files
// ---------------------------------------------------------------------------

struct PassSpec<'a> {
    stack: &'a SliceStack,
    roi: Roi,
    step: u32,
    filter: XyFilter,
    /// Average `step` consecutive files per output slice (else read every step-th).
    z_average: bool,
    strategy: Option<rvox_decode::ReadStrategy>,
}

impl PassSpec<'_> {
    fn out_dims(&self) -> Dims {
        self.roi.dims().decimated(self.step)
    }
    /// Source files read by this pass.
    fn files_read(&self) -> u64 {
        let od = self.out_dims();
        if self.z_average { self.roi.dims().z as u64 } else { od.z as u64 }
    }
}

fn read_err(path: &Path, e: Error) -> Error {
    match e {
        Error::Cancelled => e,
        e => Error::other(format!("failed to read slice {}: {e}", path.display())),
    }
}

/// Decode (and z-average) the files of one output slice into `dst`.
#[allow(clippy::too_many_arguments)]
fn do_slice<T: Voxel>(
    spec: &PassSpec<'_>,
    plan: &DecodePlan,
    oz: usize,
    dst: &mut [T],
    scratch: &mut Scratch,
    acc: &mut Vec<u32>,
    tmp: &mut Vec<T>,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    file_bytes: u64,
) -> Result<()> {
    let step = spec.step as usize;
    let z0 = spec.roi.z0 as usize + oz * step;
    let z1 = if spec.z_average { (z0 + step).min(spec.roi.z1 as usize) } else { z0 + 1 };
    let files = &spec.stack.files;
    if z1 - z0 == 1 {
        let p = &files[z0];
        T::decode(p, plan, scratch, dst).map_err(|e| read_err(p, e))?;
        if let Some(pr) = progress {
            pr.add(file_bytes);
        }
        return Ok(());
    }
    acc.clear();
    acc.resize(dst.len(), 0);
    tmp.clear();
    tmp.resize(dst.len(), T::default());
    for p in &files[z0..z1] {
        cancel.check()?;
        T::decode(p, plan, scratch, tmp).map_err(|e| read_err(p, e))?;
        T::add(acc, tmp);
        if let Some(pr) = progress {
            pr.add(file_bytes);
        }
    }
    T::finish(acc, (z1 - z0) as u32, dst);
    Ok(())
}

/// Run one pass: workers claim output slices from a shared counter, decode
/// straight into that slice of the single output buffer and accumulate the
/// histogram of the slice while it is still in cache.
fn run_pass<T: Voxel>(
    pool: &ThreadPool,
    spec: &PassSpec<'_>,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<(Vec<T>, Vec<u64>)> {
    let info = spec.stack.info;
    let roi = spec.roi;
    let full_xy = roi.x0 == 0 && roi.y0 == 0 && roi.x1 == info.width && roi.y1 == info.height;
    let roi_xy = if full_xy { None } else { Some([roi.x0, roi.y0, roi.x1, roi.y1]) };
    let mut plan = DecodePlan::new(info, roi_xy, spec.step, spec.filter)?;
    if let Some(s) = spec.strategy {
        plan = plan.with_read_strategy(s);
    }
    let od = spec.out_dims();
    let slice_len = od.slice_len();
    let nz = od.z as usize;
    if plan.out_len() != slice_len {
        return Err(Error::other("internal error: decode plan size mismatch"));
    }
    let nbins = T::TYPE.max_value() as usize + 1;
    let file_bytes = roi.dims().slice_len() as u64 * T::TYPE.bytes() as u64;

    // This is a calloc: the OS hands out lazily zeroed pages that are first touched (in
    // parallel) by the workers writing their slices. `vec![0; n]` would end the program when the
    // computer has not enough memory.
    let mut out: Vec<T> = bytemuck::allocation::try_zeroed_vec(od.voxels()).map_err(|()| {
        Error::other(format!(
            "there is not enough free memory for {} x {} x {} voxels ({:.1} GB). Choose a larger decimation step or a region of interest in Load options",
            od.x,
            od.y,
            od.z,
            (od.voxels() * T::TYPE.bytes()) as f64 / (1u64 << 30) as f64
        ))
    })?;
    let first_err: Mutex<Option<Error>> = Mutex::new(None);
    let stop = AtomicBool::new(false);
    let next = AtomicUsize::new(0);
    let hists: Vec<Vec<u64>>;
    {
        let slices: Vec<Mutex<&mut [T]>> = out.chunks_mut(slice_len).map(Mutex::new).collect();
        let record = |e: Error| {
            stop.store(true, Ordering::Relaxed);
            let mut g = first_err.lock().unwrap_or_else(|p| p.into_inner());
            if g.is_none() {
                *g = Some(e);
            }
        };
        let worker = || -> Vec<u64> {
            let mut scratch = Scratch::default();
            let mut bins: Vec<u64> = Vec::new();
            let (mut acc, mut tmp, mut work) = (Vec::new(), Vec::new(), T::Work::default());
            loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if cancel.is_cancelled() {
                    record(Error::Cancelled);
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= nz {
                    break;
                }
                if bins.is_empty() {
                    bins = vec![0u64; nbins];
                }
                let mut guard = slices[i].lock().unwrap_or_else(|p| p.into_inner());
                let dst: &mut [T] = &mut guard;
                if let Err(e) = do_slice(spec, &plan, i, dst, &mut scratch, &mut acc, &mut tmp, cancel, progress, file_bytes) {
                    record(e);
                    break;
                }
                T::accumulate(dst, &mut bins, &mut work);
            }
            bins
        };
        let safe_worker = || -> Vec<u64> {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(worker)) {
                Ok(b) => b,
                Err(p) => {
                    record(Error::other(format!("worker thread panicked: {}", crate::panic_message(&*p))));
                    Vec::new()
                }
            }
        };
        hists = pool.broadcast(|_| safe_worker());
    }
    if let Some(e) = first_err.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(e);
    }
    cancel.check()?;
    let mut bins = vec![0u64; nbins];
    for h in hists.iter().filter(|h| !h.is_empty()) {
        for (a, b) in bins.iter_mut().zip(h) {
            *a += *b;
        }
    }
    Ok((out, bins))
}

fn pass_volume(
    pool: &ThreadPool,
    spec: &PassSpec<'_>,
    spacing: [f64; 3],
    meta: VolumeMeta,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<(Volume, Histogram)> {
    let od = spec.out_dims();
    let voxel = spec.stack.info.voxel;
    let (vol, bins) = match voxel {
        VoxelType::U8 => {
            let (d, b) = run_pass::<u8>(pool, spec, cancel, progress)?;
            (u8::into_volume(od, spacing, d)?, b)
        }
        VoxelType::U16 => {
            let (d, b) = run_pass::<u16>(pool, spec, cancel, progress)?;
            (u16::into_volume(od, spacing, d)?, b)
        }
    };
    Ok((vol.with_meta(meta), Histogram { voxel, bins }))
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub(crate) fn run(
    source: &crate::LoadSource,
    opts: &LoadOptions,
    cache: Option<&Cache>,
    cancel: &CancelToken,
    progress: &Progress,
    emit: &mut dyn FnMut(Ev<'_>),
) -> Result<(Loaded, Option<Pending>)> {
    let t0 = Instant::now();
    cancel.check()?;
    let threads = if opts.threads > 0 { opts.threads } else { default_threads() };
    match source {
        crate::LoadSource::Stack(s) => run_stack(Arc::new(s.clone()), opts, cache, cancel, progress, emit, threads, t0),
        crate::LoadSource::Path(p) => {
            if !p.exists() {
                return Err(Error::NotFound(format!("{} does not exist", p.display())));
            }
            if p.is_file() && rvox_formats::is_volume_file(p) {
                return run_volume_file(p, opts, cancel, progress, emit, threads, t0);
            }
            let stack = rvox_dataset::open_stack(p)?;
            cancel.check()?;
            run_stack(Arc::new(stack), opts, cache, cancel, progress, emit, threads, t0)
        }
    }
}

fn run_volume_file(
    path: &Path,
    opts: &LoadOptions,
    cancel: &CancelToken,
    progress: &Progress,
    emit: &mut dyn FnMut(Ev<'_>),
    threads: usize,
    t0: Instant,
) -> Result<(Loaded, Option<Pending>)> {
    let pool = make_pool(threads)?;
    let vol = pool.install(|| rvox_formats::read_volume(path, cancel, progress))?;
    cancel.check()?;
    let bytes_read = vol.byte_len() as u64;
    let vol = match opts.roi {
        None => vol,
        Some(r) => {
            let c = r.clamped(vol.dims()).ok_or_else(|| Error::invalid("the region of interest is empty"))?;
            if c == Roi::full(vol.dims()) { vol } else { rvox_proc::crop(&vol, c)? }
        }
    };
    let src_dims = vol.dims();
    let step = opts.resolve_step(src_dims, vol.voxel_type().bytes());
    let vol = pool.install(|| rvox_proc::downsample(&vol, step, cancel))?;
    cancel.check()?;
    let hist = pool.install(|| rvox_proc::histogram(&vol));
    let mut vol = vol;
    if vol.meta.name.is_empty() {
        vol.meta.name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    }
    vol.meta.is_preview = false;
    if vol.meta.source.is_none() {
        vol.meta.source = Some(path.to_path_buf());
    }
    let info = LoadInfo {
        name: vol.meta.name.clone(),
        stack: None,
        source_dims: src_dims,
        target_dims: vol.dims(),
        step,
        voxel: vol.voxel_type(),
        from_cache: false,
    };
    // Single files are only inspected once they are read, so Started comes late.
    emit(Ev::Started(&info));
    let elapsed = t0.elapsed();
    let stats = LoadStats {
        elapsed,
        time_to_preview: None,
        files_read: 1,
        bytes_read,
        threads,
        step,
        from_cache: false,
        mb_per_s: bytes_read as f64 / 1e6 / elapsed.as_secs_f64().max(1e-9),
    };
    Ok((Loaded { volume: vol, histogram: hist, stats, info }, None))
}

#[allow(clippy::too_many_arguments)]
fn run_stack(
    stack: Arc<SliceStack>,
    opts: &LoadOptions,
    cache: Option<&Cache>,
    cancel: &CancelToken,
    progress: &Progress,
    emit: &mut dyn FnMut(Ev<'_>),
    threads: usize,
    t0: Instant,
) -> Result<(Loaded, Option<Pending>)> {
    if stack.files.is_empty() {
        return Err(Error::invalid("the slice stack contains no files"));
    }
    let full = stack.dims();
    let roi = match opts.roi {
        Some(r) => r.clamped(full).ok_or_else(|| Error::invalid(format!("the region of interest {r:?} is empty for a {full:?} stack")))?,
        None => Roi::full(full),
    };
    let rdims = roi.dims();
    let voxel = stack.info.voxel;
    let step = opts.resolve_step(rdims, voxel.bytes());
    let target = rdims.decimated(step);
    let (base, spacing_known) = stack.spacing_um();
    let sp = |s: u32| [base[0] * s as f64, base[1] * s as f64, base[2] * s as f64];
    let meta_for = |dec: u32, preview: bool| VolumeMeta {
        name: stack.name.clone(),
        source: Some(stack.dir.clone()),
        source_dims: Some(full),
        decimation: dec,
        roi: (roi != Roi::full(full)).then_some(roi),
        spacing_known,
        is_preview: preview,
        properties: stack.scan.properties.clone(),
    };
    let mut info = LoadInfo {
        name: stack.name.clone(),
        stack: Some(stack.clone()),
        source_dims: rdims,
        target_dims: target,
        step,
        voxel,
        from_cache: false,
    };

    // --- cache -----------------------------------------------------------
    let mut key = None;
    if let Some(c) = cache {
        match CacheKey::for_stack(&stack, opts, step) {
            Ok(k) => {
                match c.lookup(&k) {
                    Ok(Some(hit)) if hit.volume.dims() == target && hit.volume.voxel_type() == voxel => {
                        let mut volume = hit.volume;
                        volume.meta.is_preview = false;
                        info.from_cache = true;
                        emit(Ev::Started(&info));
                        let stats = LoadStats {
                            elapsed: t0.elapsed(),
                            step,
                            from_cache: true,
                            ..Default::default()
                        };
                        return Ok((Loaded { volume, histogram: hit.histogram, stats, info }, None));
                    }
                    Ok(Some(_)) => log::warn!("cache entry does not match the expected volume; reloading"),
                    Ok(None) => {}
                    Err(e) => log::warn!("cache lookup failed: {e}"),
                }
                key = Some(k);
            }
            Err(e) => log::warn!("cannot build a cache key: {e}"),
        }
    }
    emit(Ev::Started(&info));
    cancel.check()?;

    let pool = make_pool(threads)?;
    let strategy = None;

    // --- full pass bookkeeping ---------------------------------------------
    let z_average = opts.quality == LoadQuality::Best && step > 1;
    let full_spec = PassSpec { stack: &stack, roi, step, filter: XyFilter::Box, z_average, strategy };
    let file_bytes = rdims.slice_len() as u64 * voxel.bytes() as u64;
    let files_read = full_spec.files_read();
    progress.set_done(0);
    progress.set_total(files_read * file_bytes);

    // --- preview pass ------------------------------------------------------
    let mut time_to_preview = None;
    if opts.preview {
        let pstep = opts.resolve_preview_step(rdims, voxel.bytes());
        if pstep > step {
            let spec = PassSpec { stack: &stack, roi, step: pstep, filter: XyFilter::Point, z_average: false, strategy };
            let (pv, ph) = pass_volume(&pool, &spec, sp(pstep), meta_for(pstep, true), cancel, None)?;
            let el = t0.elapsed();
            time_to_preview = Some(el);
            emit(Ev::Preview(&pv, &ph, el));
        }
    }
    cancel.check()?;

    // --- full pass ---------------------------------------------------------
    let t_full = Instant::now();
    let (volume, histogram) = pass_volume(&pool, &full_spec, sp(step), meta_for(step, false), cancel, Some(progress))?;
    let full_elapsed = t_full.elapsed();
    progress.set_done(progress.total());
    let bytes_read = files_read * file_bytes;
    let stats = LoadStats {
        elapsed: t0.elapsed(),
        time_to_preview,
        files_read,
        bytes_read,
        threads,
        step,
        from_cache: false,
        mb_per_s: bytes_read as f64 / 1e6 / full_elapsed.as_secs_f64().max(1e-9),
    };
    let pending = key.map(|key| Pending { key, volume: volume.clone(), histogram: histogram.clone() });
    Ok((Loaded { volume, histogram, stats, info }, pending))
}
