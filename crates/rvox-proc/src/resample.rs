use rayon::prelude::*;
use rvox_core::{CancelToken, Dims, Error, Result, Roi, Volume, VolumeMeta, VoxelType};

fn finish(
    src: &Volume,
    dims: Dims,
    spacing: [f64; 3],
    data8: Option<Vec<u8>>,
    data16: Option<Vec<u16>>,
    meta: VolumeMeta,
) -> Result<Volume> {
    let v = match (data8, data16) {
        (Some(d), _) => Volume::from_u8(dims, spacing, d)?,
        (_, Some(d)) => Volume::from_u16(dims, spacing, d)?,
        _ => return Err(Error::other("no output data")),
    };
    let _ = src;
    Ok(v.with_meta(meta))
}

fn box_average<T>(
    data: &[T],
    d: Dims,
    s: usize,
    od: Dims,
    cancel: &CancelToken,
    narrow: impl Fn(u64) -> T + Sync,
) -> Result<Vec<T>>
where
    T: Copy + Send + Sync + Default + Into<u32>,
{
    let (nx, ny, nz) = (d.x as usize, d.y as usize, d.z as usize);
    let (ox, oy) = (od.x as usize, od.y as usize);
    let mut out = vec![T::default(); od.voxels()];
    out.par_chunks_mut(ox)
        .enumerate()
        .try_for_each_init(
            || vec![0u64; ox],
            |acc, (r, orow)| -> Result<()> {
                cancel.check()?;
                let (zo, yo) = (r / oy, r % oy);
                acc.fill(0);
                let (z0, y0) = (zo * s, yo * s);
                let (z1, y1) = ((z0 + s).min(nz), (y0 + s).min(ny));
                for z in z0..z1 {
                    for y in y0..y1 {
                        let base = (z * ny + y) * nx;
                        let row = &data[base..base + nx];
                        for (a, c) in acc.iter_mut().zip(row.chunks(s)) {
                            let mut sum = 0u64;
                            for &v in c {
                                sum += Into::<u32>::into(v) as u64;
                            }
                            *a += sum;
                        }
                    }
                }
                let cyz = ((z1 - z0) * (y1 - y0)) as u64;
                for (xo, (o, a)) in orow.iter_mut().zip(acc.iter()).enumerate() {
                    let cx = s.min(nx - xo * s) as u64;
                    let cnt = cx * cyz;
                    *o = narrow((*a + cnt / 2) / cnt);
                }
                Ok(())
            },
        )?;
    Ok(out)
}

/// Box-average downsample by an integer `step` (>= 1). Output dims are
/// `Dims::decimated(step)`; partial edge blocks average the voxels that
/// exist. Spacing is multiplied by `step`, `meta.decimation` too. `step == 1`
/// returns a cheap clone.
pub fn downsample(volume: &Volume, step: u32, cancel: &CancelToken) -> Result<Volume> {
    if step == 0 {
        return Err(Error::invalid("downsample step must be >= 1"));
    }
    cancel.check()?;
    log::debug!("downsample {:?} by {step}", volume.dims());
    if step == 1 {
        return Ok(volume.clone());
    }
    let d = volume.dims();
    let od = d.decimated(step);
    let s = step as usize;
    let sp = volume.spacing_um();
    let spacing = [sp[0] * step as f64, sp[1] * step as f64, sp[2] * step as f64];
    let mut meta = volume.meta.clone();
    meta.decimation = meta.decimation.max(1).saturating_mul(step);
    match volume.voxel_type() {
        VoxelType::U8 => {
            let data = volume.as_u8().ok_or_else(|| Error::other("u8 data unavailable"))?;
            let out = box_average(data, d, s, od, cancel, |v| v as u8)?;
            finish(volume, od, spacing, Some(out), None, meta)
        }
        VoxelType::U16 => {
            let data = volume.as_u16().ok_or_else(|| Error::other("u16 data unavailable"))?;
            let out = box_average(data, d, s, od, cancel, |v| v as u16)?;
            finish(volume, od, spacing, None, Some(out), meta)
        }
    }
}

/// Downsample by the smallest step so that the result has at most
/// `max_bytes` bytes and no edge longer than `max_dim`. Returns a clone if
/// the volume already fits. `Err` if even a 1-voxel result cannot fit.
pub fn downsample_to_fit(volume: &Volume, max_bytes: usize, max_dim: u32, cancel: &CancelToken) -> Result<Volume> {
    let d = volume.dims();
    let bpv = volume.voxel_type().bytes();
    let mut step = 1u32;
    loop {
        let od = d.decimated(step);
        if od.voxels() * bpv <= max_bytes && od.max_dim() <= max_dim.max(1) {
            return downsample(volume, step, cancel);
        }
        if od.voxels() == 1 {
            return Err(Error::invalid(format!("volume cannot fit {max_bytes} bytes / {max_dim} voxels")));
        }
        step += 1;
    }
}

/// Crop to `roi` (clamped to the volume; empty -> `Err`). `meta.roi` is set
/// in source voxel coordinates: an existing `meta.roi` origin is the base and
/// local offsets are scaled by `meta.decimation`.
pub fn crop(volume: &Volume, roi: Roi) -> Result<Volume> {
    let d = volume.dims();
    let r = roi
        .clamped(d)
        .filter(|r| r.x1 > r.x0 && r.y1 > r.y0 && r.z1 > r.z0)
        .ok_or_else(|| Error::invalid(format!("crop region {roi:?} is empty for volume {d:?}")))?;
    let od = r.dims();
    let (nx, ny) = (d.x as usize, d.y as usize);
    let (ox, oy) = (od.x as usize, od.y as usize);
    let sp = volume.spacing_um();
    let mut meta = volume.meta.clone();
    let dec = meta.decimation.max(1);
    let base = meta.roi.unwrap_or(Roi { x0: 0, y0: 0, z0: 0, x1: 0, y1: 0, z1: 0 });
    meta.roi = Some(Roi {
        x0: base.x0 + r.x0 * dec,
        y0: base.y0 + r.y0 * dec,
        z0: base.z0 + r.z0 * dec,
        x1: base.x0 + r.x1 * dec,
        y1: base.y0 + r.y1 * dec,
        z1: base.z0 + r.z1 * dec,
    });
    fn copy<T: Copy + Default + Send + Sync>(data: &[T], r: Roi, nx: usize, ny: usize, ox: usize, oy: usize, n: usize) -> Vec<T> {
        let mut out = vec![T::default(); n];
        out.par_chunks_mut(ox).enumerate().for_each(|(i, row)| {
            let (z, y) = (i / oy + r.z0 as usize, i % oy + r.y0 as usize);
            let s = (z * ny + y) * nx + r.x0 as usize;
            row.copy_from_slice(&data[s..s + ox]);
        });
        out
    }
    let n = od.voxels();
    match volume.voxel_type() {
        VoxelType::U8 => {
            let data = volume.as_u8().ok_or_else(|| Error::other("u8 data unavailable"))?;
            finish(volume, od, sp, Some(copy(data, r, nx, ny, ox, oy, n)), None, meta)
        }
        VoxelType::U16 => {
            let data = volume.as_u16().ok_or_else(|| Error::other("u16 data unavailable"))?;
            finish(volume, od, sp, None, Some(copy(data, r, nx, ny, ox, oy, n)), meta)
        }
    }
}

/// Convert to 8 bit through the linear window `[lo, hi]` (raw units; values
/// `<= lo` -> 0, `>= hi` -> 255). Requires `lo < hi`. Works on 8-bit input too.
pub fn to_u8(volume: &Volume, window: [u32; 2]) -> Result<Volume> {
    let [lo, hi] = window;
    if lo >= hi {
        return Err(Error::invalid(format!("to_u8 window must have lo < hi, got {lo}..{hi}")));
    }
    let span = (hi - lo) as f64;
    let map = |v: u32| -> u8 { (((v.clamp(lo, hi) - lo) as f64 / span) * 255.0 + 0.5) as u8 };
    let d = volume.dims();
    let out: Vec<u8> = if let Some(src) = volume.as_u8() {
        let lut: Vec<u8> = (0..256u32).map(map).collect();
        let mut out = vec![0u8; src.len()];
        out.par_chunks_mut(1 << 20).zip(src.par_chunks(1 << 20)).for_each(|(o, s)| {
            for (o, &v) in o.iter_mut().zip(s) {
                *o = lut[v as usize];
            }
        });
        out
    } else {
        let src = volume.as_u16().ok_or_else(|| Error::other("u16 data unavailable"))?;
        let lut: Vec<u8> = (0..65536u32).into_par_iter().map(map).collect();
        let mut out = vec![0u8; src.len()];
        out.par_chunks_mut(1 << 20).zip(src.par_chunks(1 << 20)).for_each(|(o, s)| {
            for (o, &v) in o.iter_mut().zip(s) {
                *o = lut[v as usize];
            }
        });
        out
    };
    finish(volume, d, volume.spacing_um(), Some(out), None, volume.meta.clone())
}

/// `acc[i] += slice[i]` (for z-averaging on load). Lengths are paired up to the shorter.
pub fn average_into_u8(acc: &mut [u32], slice: &[u8]) {
    for (a, &v) in acc.iter_mut().zip(slice) {
        *a += v as u32;
    }
}

/// `acc[i] += slice[i]` for 16-bit slices (safe up to 65537 slices).
pub fn average_into_u16(acc: &mut [u32], slice: &[u16]) {
    for (a, &v) in acc.iter_mut().zip(slice) {
        *a = a.wrapping_add(v as u32);
    }
}

/// `out[i] = round(acc[i] / count)`; `count == 0` writes zeros.
pub fn finish_average_u8(acc: &[u32], count: u32, out: &mut [u8]) {
    if count == 0 {
        out.fill(0);
        return;
    }
    let h = count / 2;
    for (o, &a) in out.iter_mut().zip(acc) {
        *o = ((a + h) / count).min(255) as u8;
    }
}

/// `out[i] = round(acc[i] / count)` for 16-bit data; `count == 0` writes zeros.
pub fn finish_average_u16(acc: &[u32], count: u32, out: &mut [u16]) {
    if count == 0 {
        out.fill(0);
        return;
    }
    let h = count / 2;
    for (o, &a) in out.iter_mut().zip(acc) {
        *o = ((a + h) / count).min(65535) as u16;
    }
}
