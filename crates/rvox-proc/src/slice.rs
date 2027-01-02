use rayon::prelude::*;
use rvox_core::{Error, Frame, Result, TfLut, Volume, VoxelType};
use serde::{Deserialize, Serialize};

/// Volume axis. A slice "along" an axis is perpendicular to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// Number of slices along `axis` (the extent of the volume on that axis).
pub fn slice_count(volume: &Volume, axis: Axis) -> u32 {
    let d = volume.dims();
    match axis {
        Axis::X => d.x,
        Axis::Y => d.y,
        Axis::Z => d.z,
    }
}

/// Image size `(width, height)` of a slice / projection along `axis`.
/// Z: `(nx, ny)` x right, y down. Y: `(nx, nz)` x right, z down.
/// X: `(ny, nz)` y right, z down.
pub fn slice_dims(volume: &Volume, axis: Axis) -> (u32, u32) {
    let d = volume.dims();
    match axis {
        Axis::Z => (d.x, d.y),
        Axis::Y => (d.x, d.z),
        Axis::X => (d.y, d.z),
    }
}

fn extract<T: Copy + Default + Send + Sync>(data: &[T], v: &Volume, axis: Axis, index: usize) -> Vec<T> {
    let d = v.dims();
    let (nx, ny) = (d.x as usize, d.y as usize);
    let (w, h) = slice_dims(v, axis);
    let w = w as usize;
    let mut out = vec![T::default(); w * h as usize];
    match axis {
        Axis::Z => out.copy_from_slice(&data[index * nx * ny..(index + 1) * nx * ny]),
        Axis::Y => out.par_chunks_mut(w).enumerate().for_each(|(z, row)| {
            let s = (z * ny + index) * nx;
            row.copy_from_slice(&data[s..s + nx]);
        }),
        Axis::X => out.par_chunks_mut(w).enumerate().for_each(|(z, row)| {
            for (y, o) in row.iter_mut().enumerate() {
                *o = data[(z * ny + y) * nx + index];
            }
        }),
    }
    out
}

fn project<T: Copy + Default + Ord + Send + Sync>(data: &[T], v: &Volume, axis: Axis) -> Vec<T> {
    let d = v.dims();
    let (nx, ny, nz) = (d.x as usize, d.y as usize, d.z as usize);
    let (w, h) = slice_dims(v, axis);
    let mut out = vec![T::default(); w as usize * h as usize];
    match axis {
        Axis::Z => out.par_chunks_mut(nx).enumerate().for_each(|(y, row)| {
            for z in 0..nz {
                let s = (z * ny + y) * nx;
                for (o, &v) in row.iter_mut().zip(&data[s..s + nx]) {
                    if v > *o {
                        *o = v;
                    }
                }
            }
        }),
        Axis::Y => out.par_chunks_mut(nx).enumerate().for_each(|(z, row)| {
            for y in 0..ny {
                let s = (z * ny + y) * nx;
                for (o, &v) in row.iter_mut().zip(&data[s..s + nx]) {
                    if v > *o {
                        *o = v;
                    }
                }
            }
        }),
        Axis::X => out.par_chunks_mut(ny).enumerate().for_each(|(z, row)| {
            for (y, o) in row.iter_mut().enumerate() {
                let s = (z * ny + y) * nx;
                *o = data[s..s + nx].iter().copied().max().unwrap_or_default();
            }
        }),
    }
    out
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn check_window(window: [f32; 2]) -> Result<(f32, f32)> {
    if !window[0].is_finite() || !window[1].is_finite() {
        return Err(Error::invalid("window must be finite"));
    }
    let lo = window[0];
    let hi = if window[1] > lo { window[1] } else { lo + 1e-6 };
    Ok((lo, hi))
}

/// Map raw values to RGBA pixels (windowed; grey or LUT colour).
fn to_frame<T: Copy + Into<u32> + Send + Sync>(
    raw: &[T],
    w: u32,
    h: u32,
    vt: VoxelType,
    window: [f32; 2],
    lut: Option<&TfLut>,
) -> Result<Frame> {
    let (lo, hi) = check_window(window)?;
    let maxv = vt.max_value() as f32;
    let f = |v: u32| -> [u8; 4] {
        let t = ((v as f32 / maxv - lo) / (hi - lo)).clamp(0.0, 1.0);
        match lut {
            Some(l) if !l.is_empty() => {
                let c = l.sample(t);
                [linear_to_srgb(c[0]), linear_to_srgb(c[1]), linear_to_srgb(c[2]), 255]
            }
            _ => {
                let g = (t * 255.0 + 0.5) as u8;
                [g, g, g, 255]
            }
        }
    };
    let mut rgba = vec![0u8; raw.len() * 4];
    if raw.len() > vt.max_value() as usize + 1 {
        let table: Vec<[u8; 4]> = (0..=vt.max_value()).into_par_iter().map(f).collect();
        rgba.par_chunks_mut(4096).zip(raw.par_chunks(1024)).for_each(|(o, r)| {
            for (px, &v) in o.as_chunks_mut::<4>().0.iter_mut().zip(r) {
                *px = table[Into::<u32>::into(v) as usize];
            }
        });
    } else {
        for (px, &v) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(raw) {
            *px = f(v.into());
        }
    }
    Frame::new(w, h, rgba)
}

fn dispatch(volume: &Volume, window: [f32; 2], lut: Option<&TfLut>, axis: Axis, index: Option<usize>) -> Result<Frame> {
    let (w, h) = slice_dims(volume, axis);
    let vt = volume.voxel_type();
    if let Some(d) = volume.as_u8() {
        let raw = match index {
            Some(i) => extract(d, volume, axis, i),
            None => project(d, volume, axis),
        };
        to_frame(&raw, w, h, vt, window, lut)
    } else if let Some(d) = volume.as_u16() {
        let raw = match index {
            Some(i) => extract(d, volume, axis, i),
            None => project(d, volume, axis),
        };
        to_frame(&raw, w, h, vt, window, lut)
    } else {
        Err(Error::other("volume has no voxel data"))
    }
}

/// Orthogonal slice at `index` along `axis` as an 8-bit sRGB RGBA frame.
/// `window` is a normalised `[lo, hi]` intensity window. Without `lut` the
/// windowed value is the grey display value directly; with `lut`, its linear
/// RGB is converted to sRGB and alpha is 255. `index >= slice_count` -> `Err`.
pub fn slice_to_frame(volume: &Volume, axis: Axis, index: u32, window: [f32; 2], lut: Option<&TfLut>) -> Result<Frame> {
    let n = slice_count(volume, axis);
    if index >= n {
        return Err(Error::invalid(format!("slice index {index} out of range for axis {axis:?} (0..{n})")));
    }
    dispatch(volume, window, lut, axis, Some(index as usize))
}

/// Maximum-intensity projection along `axis` (same orientation as
/// [`slice_to_frame`]), windowed to grey.
pub fn mip_frame(volume: &Volume, axis: Axis, window: [f32; 2]) -> Result<Frame> {
    dispatch(volume, window, None, axis, None)
}
