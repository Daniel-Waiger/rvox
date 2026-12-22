//! The decode driver: reads the needed rows and decimates into `out`.

use crate::conv::{Sample, accumulate_row, map_row, reduce_cols};
use crate::parse::Layout;
use crate::source::{Source, truncated};
use crate::{DecodePlan, ReadStrategy, XyFilter};
use rvox_core::{Error, Result};

/// Reusable per-thread working buffers.
#[derive(Default)]
pub(crate) struct Bufs {
    pub io: Vec<u8>,
    pub acc: Vec<u32>,
}

const CHUNK_BYTES: u64 = 2 * 1024 * 1024;

struct Reader<'a, S: Source> {
    src: &'a S,
    lay: &'a Layout,
    mem: Option<&'a [u8]>,
    buf: &'a mut Vec<u8>,
    w0: u32,
    w1: u32,
    xoff: usize,
    rb: usize,
    limit_end: u32,
    chunk_rows: u32,
    sparse: bool,
}

fn ensure(buf: &mut Vec<u8>, n: usize) {
    if buf.len() < n {
        buf.resize(n, 0);
    }
}

impl<S: Source> Reader<'_, S> {
    /// ROI bytes of file row `fr`.
    fn row(&mut self, fr: u32) -> Result<&[u8]> {
        let off = self.lay.row_off(fr);
        if let Some(m) = self.mem {
            let s = usize::try_from(off).ok().and_then(|o| {
                let a = o.checked_add(self.xoff)?;
                m.get(a..a.checked_add(self.rb)?)
            });
            return s.ok_or_else(|| truncated("<memory>"));
        }
        if self.sparse {
            ensure(self.buf, self.rb);
            self.src.read_at(off + self.xoff as u64, &mut self.buf[..self.rb])?;
            return Ok(&self.buf[..self.rb]);
        }
        if fr < self.w0 || fr >= self.w1 {
            let n = self.limit_end.saturating_sub(fr).min(self.chunk_rows).min(self.lay.contig(fr, self.chunk_rows)).max(1);
            let len = (n as u64 - 1) as usize * self.lay.stride as usize + self.xoff + self.rb;
            ensure(self.buf, len);
            self.src.read_at(off, &mut self.buf[..len])?;
            self.w0 = fr;
            self.w1 = fr + n;
        }
        let s = (fr - self.w0) as usize * self.lay.stride as usize + self.xoff;
        Ok(&self.buf[s..s + self.rb])
    }
}

pub(crate) fn run<S: Source, T: Sample>(src: &S, lay: &Layout, plan: &DecodePlan, bufs: &mut Bufs, out: &mut [T]) -> Result<()> {
    if lay.width != plan.info.width || lay.height != plan.info.height {
        return Err(Error::invalid(format!(
            "slice is {}x{} but the plan expects {}x{}",
            lay.width, lay.height, plan.info.width, plan.info.height
        )));
    }
    if src.len() < lay.min_len {
        return Err(truncated("slice"));
    }
    let [x0, y0, x1, y1] = plan.roi;
    let (ow, oh) = (plan.ow as usize, plan.oh as usize);
    let step = plan.step as usize;
    let roi_w = (x1 - x0) as usize;
    let bpp = lay.bpp();

    // Zero-conversion fast path: whole-row band straight into `out`.
    if step == 1
        && roi_w == lay.width as usize
        && !lay.bottom_up
        && lay.stride == (lay.width as u64) * bpp as u64
        && T::native(&lay.kind)
        && lay.contig(y0, y1 - y0) >= y1 - y0
    {
        let dst = bytemuck::cast_slice_mut::<T, u8>(out);
        let off = lay.row_off(y0);
        return match src.as_mem() {
            Some(m) => {
                let s = usize::try_from(off).ok().and_then(|o| m.get(o..o.checked_add(dst.len())?));
                dst.copy_from_slice(s.ok_or_else(|| truncated("<memory>"))?);
                Ok(())
            }
            None => src.read_at(off, dst),
        };
    }

    let point = plan.filter == XyFilter::Point || step == 1;
    let sparse = match plan.strategy {
        ReadStrategy::Sparse => true,
        ReadStrategy::Dense => false,
        ReadStrategy::Auto => {
            (point && step >= 4 && (step as u64 - 1) * lay.stride >= 64 * 1024) || roi_w * 4 <= lay.width as usize
        }
    };
    let Bufs { io, acc } = bufs;
    let mut rd = Reader {
        src,
        lay,
        mem: src.as_mem(),
        buf: io,
        w0: 0,
        w1: 0,
        xoff: x0 as usize * bpp,
        rb: roi_w * bpp,
        limit_end: if lay.bottom_up { lay.height - y0 } else { y1 },
        chunk_rows: (CHUNK_BYTES / lay.stride.max(1)).clamp(1, u32::MAX as u64) as u32,
        sparse,
    };
    let h = lay.height;
    for k in 0..oh {
        let oy = if lay.bottom_up { oh - 1 - k } else { k };
        let a = y0 + (oy * step) as u32;
        let dst = &mut out[oy * ow..(oy + 1) * ow];
        if point {
            let fr = if lay.bottom_up { h - 1 - a } else { a };
            let row = rd.row(fr)?;
            map_row(&lay.kind, row, step, dst);
        } else {
            let b = (a + step as u32).min(y1);
            acc.clear();
            acc.resize(roi_w, 0);
            for i in 0..(b - a) {
                // File-ascending order keeps the read window moving forward.
                let y = if lay.bottom_up { b - 1 - i } else { a + i };
                let fr = if lay.bottom_up { h - 1 - y } else { y };
                let row = rd.row(fr)?;
                accumulate_row::<T>(&lay.kind, row, acc);
            }
            reduce_cols(acc, step, (b - a) as usize, dst);
        }
    }
    Ok(())
}
