//! Pixel conversion (file samples -> output sample type) and box reduction.

use crate::parse::{Kind, luma};

pub(crate) trait Sample: Copy + Default + bytemuck::Pod {
    fn from8(v: u8) -> Self;
    fn from16(v: u16) -> Self;
    fn to_u32(self) -> u32;
    fn from_u32(v: u32) -> Self;
    /// True when file rows of this kind are already bit-identical output samples.
    fn native(kind: &Kind) -> bool;
}

impl Sample for u8 {
    #[inline(always)]
    fn from8(v: u8) -> u8 {
        v
    }
    #[inline(always)]
    fn from16(v: u16) -> u8 {
        (v >> 8) as u8
    }
    #[inline(always)]
    fn to_u32(self) -> u32 {
        self as u32
    }
    #[inline(always)]
    fn from_u32(v: u32) -> u8 {
        v as u8
    }
    fn native(kind: &Kind) -> bool {
        matches!(kind, Kind::G8)
    }
}

impl Sample for u16 {
    #[inline(always)]
    fn from8(v: u8) -> u16 {
        v as u16 * 257
    }
    #[inline(always)]
    fn from16(v: u16) -> u16 {
        v
    }
    #[inline(always)]
    fn to_u32(self) -> u32 {
        self as u32
    }
    #[inline(always)]
    fn from_u32(v: u32) -> u16 {
        v as u16
    }
    fn native(kind: &Kind) -> bool {
        matches!(kind, Kind::G16 { be, invert: false } if *be == cfg!(target_endian = "big"))
    }
}

#[inline(always)]
fn fill<T: Sample, const B: usize>(dst: &mut [T], row: &[u8], step: usize, f: impl Fn(&[u8]) -> T) {
    if step == 1 {
        for (d, p) in dst.iter_mut().zip(row.as_chunks::<B>().0) {
            *d = f(p);
        }
    } else {
        for (i, d) in dst.iter_mut().enumerate() {
            let o = i * step * B;
            *d = f(&row[o..o + B]);
        }
    }
}

/// `dst[i] = grey(row pixel i*step)`. `row` holds exactly the ROI pixels.
pub(crate) fn map_row<T: Sample>(kind: &Kind, row: &[u8], step: usize, dst: &mut [T]) {
    if step == 1 && T::native(kind) {
        let n = std::mem::size_of_val(dst);
        bytemuck::cast_slice_mut::<T, u8>(dst).copy_from_slice(&row[..n]);
        return;
    }
    match kind {
        Kind::G8 => fill::<T, 1>(dst, row, step, |p| T::from8(p[0])),
        Kind::G8Lut(l) => fill::<T, 1>(dst, row, step, |p| T::from8(l[p[0] as usize])),
        Kind::G16 { be, invert } => {
            let x = if *invert { 0xFFFFu16 } else { 0 };
            if *be {
                fill::<T, 2>(dst, row, step, |p| T::from16(u16::from_be_bytes([p[0], p[1]]) ^ x));
            } else {
                fill::<T, 2>(dst, row, step, |p| T::from16(u16::from_le_bytes([p[0], p[1]]) ^ x));
            }
        }
        Kind::Bgr24 => fill::<T, 3>(dst, row, step, |p| T::from8(luma(p[2], p[1], p[0]))),
        Kind::Bgra32 => fill::<T, 4>(dst, row, step, |p| T::from8(luma(p[2], p[1], p[0]))),
    }
}

#[inline(always)]
fn acc_fill<T: Sample, const B: usize>(acc: &mut [u32], row: &[u8], f: impl Fn(&[u8]) -> T) {
    for (a, p) in acc.iter_mut().zip(row.as_chunks::<B>().0) {
        *a += f(p).to_u32();
    }
}

/// `acc[i] += grey(row pixel i)` (converting to `T` first), fused so no row buffer is needed.
pub(crate) fn accumulate_row<T: Sample>(kind: &Kind, row: &[u8], acc: &mut [u32]) {
    match kind {
        Kind::G8 => acc_fill::<T, 1>(acc, row, |p| T::from8(p[0])),
        Kind::G8Lut(l) => acc_fill::<T, 1>(acc, row, |p| T::from8(l[p[0] as usize])),
        Kind::G16 { be, invert } => {
            let x = if *invert { 0xFFFFu16 } else { 0 };
            if *be {
                acc_fill::<T, 2>(acc, row, |p| T::from16(u16::from_be_bytes([p[0], p[1]]) ^ x));
            } else {
                acc_fill::<T, 2>(acc, row, |p| T::from16(u16::from_le_bytes([p[0], p[1]]) ^ x));
            }
        }
        Kind::Bgr24 => acc_fill::<T, 3>(acc, row, |p| T::from8(luma(p[2], p[1], p[0]))),
        Kind::Bgra32 => acc_fill::<T, 4>(acc, row, |p| T::from8(luma(p[2], p[1], p[0]))),
    }
}

/// Exact `round(n / d)` by multiplication (n < 2^40, d < 2^25).
struct Recip {
    m: u128,
    shift: u32,
    half: u64,
}

impl Recip {
    fn new(d: u64) -> Self {
        let l = 64 - (d - 1).leading_zeros(); // ceil(log2 d), 0 for d == 1
        let shift = 40 + l;
        Recip { m: (1u128 << shift) / d as u128 + 1, shift, half: d / 2 }
    }
    #[inline(always)]
    fn div(&self, n: u64) -> u32 {
        (((n + self.half) as u128 * self.m) >> self.shift) as u32
    }
}

/// Horizontal step of the box filter: sums of `step` columns of `acc`
/// (already summed over `nrows` rows), rounded mean into `dst`.
pub(crate) fn reduce_cols<T: Sample>(acc: &[u32], step: usize, nrows: usize, dst: &mut [T]) {
    let full = acc.len() / step;
    let rem = acc.len() % step;
    let rc = Recip::new((nrows * step) as u64);
    let d = nrows * step;
    if d.is_power_of_two() && step <= 256 && matches!(step, 2 | 4 | 8 | 16) {
        // Power-of-two block: shift instead of reciprocal; the u32 sums cannot overflow (step <= 256).
        let (sh, half) = (d.trailing_zeros(), (d >> 1) as u32);
        match step {
            2 => pow2::<T, 2>(acc, dst, sh, half),
            4 => pow2::<T, 4>(acc, dst, sh, half),
            8 => pow2::<T, 8>(acc, dst, sh, half),
            _ => pow2::<T, 16>(acc, dst, sh, half),
        }
    } else {
        for (d, c) in dst[..full].iter_mut().zip(acc.chunks_exact(step)) {
            let s: u64 = c.iter().map(|&v| v as u64).sum();
            *d = T::from_u32(rc.div(s));
        }
    }
    if rem > 0 {
        let s: u64 = acc[full * step..].iter().map(|&v| v as u64).sum();
        dst[full] = T::from_u32(Recip::new((nrows * rem) as u64).div(s));
    }
}

#[inline(always)]
fn pow2<T: Sample, const N: usize>(acc: &[u32], dst: &mut [T], sh: u32, half: u32) {
    for (d, c) in dst.iter_mut().zip(acc.as_chunks::<N>().0) {
        let s: u32 = c.iter().sum();
        *d = T::from_u32((s + half) >> sh);
    }
}
