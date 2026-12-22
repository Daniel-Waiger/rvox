//! Raw access to the pixels of one slice, for every axis and both voxel types.

use crate::model::SliceRef;
use rvox_core::{Dims, Error, Result, Volume};
use rvox_proc::{Axis, slice_count, slice_dims};
use std::borrow::Cow;

#[derive(Clone, Debug)]
enum Pix<'a> {
    U8(Cow<'a, [u8]>),
    U16(Cow<'a, [u16]>),
}

/// Raw values of one slice, row-major, `width x height`, `u` to the right and `v` down.
///
/// For `Axis::Z` the data borrows the volume memory directly (no copy); for `X` and `Y`
/// it is extracted into a new buffer (or into a [`SliceBuf`] to reuse the allocation).
#[derive(Clone, Debug)]
pub struct SliceData<'a> {
    pub width: u32,
    pub height: u32,
    pix: Pix<'a>,
}

fn check(volume: &Volume, slice: SliceRef) -> Result<()> {
    if slice.index >= slice_count(volume, slice.axis) {
        return Err(Error::invalid(format!(
            "slice index {} out of range (0..{}) along {:?}",
            slice.index,
            slice_count(volume, slice.axis),
            slice.axis
        )));
    }
    Ok(())
}

fn extract_into<T: Copy>(data: &[T], d: Dims, axis: Axis, index: usize, out: &mut Vec<T>) {
    let (nx, ny, nz) = (d.x as usize, d.y as usize, d.z as usize);
    out.clear();
    match axis {
        Axis::Z => out.extend_from_slice(&data[index * nx * ny..(index + 1) * nx * ny]),
        Axis::Y => {
            for z in 0..nz {
                let s = (z * ny + index) * nx;
                out.extend_from_slice(&data[s..s + nx]);
            }
        }
        Axis::X => {
            for z in 0..nz {
                for y in 0..ny {
                    out.push(data[(z * ny + y) * nx + index]);
                }
            }
        }
    }
}

impl<'a> SliceData<'a> {
    /// Slice `slice` of `volume`. `Err` when the index is out of range.
    pub fn new(volume: &'a Volume, slice: SliceRef) -> Result<SliceData<'a>> {
        check(volume, slice)?;
        let (width, height) = slice_dims(volume, slice.axis);
        let d = volume.dims();
        let i = slice.index as usize;
        let pix = if let Some(s) = volume.as_u8() {
            if slice.axis == Axis::Z {
                let n = d.slice_len();
                Pix::U8(Cow::Borrowed(&s[i * n..(i + 1) * n]))
            } else {
                let mut v = Vec::new();
                extract_into(s, d, slice.axis, i, &mut v);
                Pix::U8(Cow::Owned(v))
            }
        } else {
            let s = volume.as_u16().ok_or_else(|| Error::unsupported("unknown voxel storage"))?;
            if slice.axis == Axis::Z {
                let n = d.slice_len();
                Pix::U16(Cow::Borrowed(&s[i * n..(i + 1) * n]))
            } else {
                let mut v = Vec::new();
                extract_into(s, d, slice.axis, i, &mut v);
                Pix::U16(Cow::Owned(v))
            }
        };
        Ok(SliceData { width, height, pix })
    }

    /// True when the data borrows the volume memory (no copy was made).
    pub fn is_borrowed(&self) -> bool {
        match &self.pix {
            Pix::U8(c) => matches!(c, Cow::Borrowed(_)),
            Pix::U16(c) => matches!(c, Cow::Borrowed(_)),
        }
    }

    /// Raw value of pixel `(i, j)`; panics when out of range (use [`SliceData::try_get`]).
    #[inline]
    pub fn get(&self, i: usize, j: usize) -> u32 {
        let k = j * self.width as usize + i;
        match &self.pix {
            Pix::U8(d) => d[k] as u32,
            Pix::U16(d) => d[k] as u32,
        }
    }

    /// Raw value of pixel `(i, j)`, `None` when outside the slice.
    pub fn try_get(&self, i: i64, j: i64) -> Option<u32> {
        if i < 0 || j < 0 || i >= self.width as i64 || j >= self.height as i64 {
            None
        } else {
            Some(self.get(i as usize, j as usize))
        }
    }

    /// Add pixels `x0..x1` (exclusive) of row `y` to `acc`.
    pub(crate) fn accumulate(&self, y: usize, x0: usize, x1: usize, acc: &mut crate::stats::Acc) {
        let w = self.width as usize;
        match &self.pix {
            Pix::U8(d) => d[y * w + x0..y * w + x1].iter().for_each(|&v| acc.add(v as u32)),
            Pix::U16(d) => d[y * w + x0..y * w + x1].iter().for_each(|&v| acc.add(v as u32)),
        }
    }

    pub(crate) fn with_u8_u16<S, R>(&self, state: S, f8: impl FnOnce(&[u8], S) -> R, f16: impl FnOnce(&[u16], S) -> R) -> R {
        match &self.pix {
            Pix::U8(d) => f8(d, state),
            Pix::U16(d) => f16(d, state),
        }
    }
}

/// Reusable extraction buffer: avoids a new allocation per slice when stepping through
/// slices along `X` or `Y`.
#[derive(Default, Debug)]
pub struct SliceBuf {
    u8s: Vec<u8>,
    u16s: Vec<u16>,
}

impl SliceBuf {
    pub fn new() -> Self {
        Self::default()
    }
    /// Like [`SliceData::new`] but extracts into this buffer (Z slices still borrow the volume).
    pub fn load<'a>(&'a mut self, volume: &'a Volume, slice: SliceRef) -> Result<SliceData<'a>> {
        check(volume, slice)?;
        if slice.axis == Axis::Z {
            return SliceData::new(volume, slice);
        }
        let (width, height) = slice_dims(volume, slice.axis);
        let d = volume.dims();
        let i = slice.index as usize;
        let pix = if let Some(s) = volume.as_u8() {
            extract_into(s, d, slice.axis, i, &mut self.u8s);
            Pix::U8(Cow::Borrowed(&self.u8s[..]))
        } else {
            let s = volume.as_u16().ok_or_else(|| Error::unsupported("unknown voxel storage"))?;
            extract_into(s, d, slice.axis, i, &mut self.u16s);
            Pix::U16(Cow::Borrowed(&self.u16s[..]))
        };
        Ok(SliceData { width, height, pix })
    }
}
