//! Minimal BMP and TIFF header parsers producing a [`Layout`].

use crate::source::{Source, truncated};
use rvox_core::{Error, Result, SliceFormat, VoxelType};

/// How the pixels of one file are stored and must be converted to grey.
pub(crate) enum Kind {
    /// 8-bit grey, identity.
    G8,
    /// 8-bit through a lookup table (palette or MinIsWhite).
    G8Lut(Box<[u8; 256]>),
    /// 16-bit grey.
    G16 { be: bool, invert: bool },
    /// 24-bit BGR.
    Bgr24,
    /// 32-bit BGRA (alpha ignored).
    Bgra32,
}

pub(crate) struct Layout {
    pub format: SliceFormat,
    pub width: u32,
    pub height: u32,
    pub kind: Kind,
    /// BMP bottom-up: file row 0 is the bottom image row.
    pub bottom_up: bool,
    /// Offset of file row 0 (when `strips` is empty).
    pub data_off: u64,
    /// Bytes between consecutive rows inside one contiguous run.
    pub stride: u64,
    /// TIFF rows per strip.
    pub rps: u32,
    /// TIFF strip offsets; empty for single-run (BMP / synthetic) layouts.
    pub strips: Vec<u64>,
    /// Smallest file length that contains all pixel data.
    pub min_len: u64,
}

impl Layout {
    pub fn bpp(&self) -> usize {
        match self.kind {
            Kind::G8 | Kind::G8Lut(_) => 1,
            Kind::G16 { .. } => 2,
            Kind::Bgr24 => 3,
            Kind::Bgra32 => 4,
        }
    }
    pub fn voxel(&self) -> VoxelType {
        if matches!(self.kind, Kind::G16 { .. }) { VoxelType::U16 } else { VoxelType::U8 }
    }
    /// Synthetic top-down layout over tightly packed grey rows.
    pub fn packed(width: u32, height: u32, kind: Kind) -> Self {
        let mut l = Layout {
            format: SliceFormat::Bmp,
            width,
            height,
            kind,
            bottom_up: false,
            data_off: 0,
            stride: 0,
            rps: height,
            strips: Vec::new(),
            min_len: 0,
        };
        l.stride = width as u64 * l.bpp() as u64;
        l.min_len = l.stride * height as u64;
        l
    }
    /// File offset of file row `fr`.
    pub fn row_off(&self, fr: u32) -> u64 {
        if self.strips.is_empty() {
            self.data_off + fr as u64 * self.stride
        } else {
            let k = (fr / self.rps) as usize;
            self.strips[k] + (fr % self.rps) as u64 * self.stride
        }
    }
    /// Number of rows from `fr` on that are contiguous in the file (stops once >= `cap`).
    pub fn contig(&self, fr: u32, cap: u32) -> u32 {
        if self.strips.is_empty() {
            return self.height - fr;
        }
        let mut r = fr;
        let mut n = 0u32;
        while r < self.height && n < cap {
            let k = (r / self.rps) as usize;
            let end = ((k as u32 + 1).saturating_mul(self.rps)).min(self.height);
            n += end - r;
            r = end;
            if r >= self.height || self.strips[k + 1] != self.strips[k] + self.rps as u64 * self.stride {
                break;
            }
        }
        n
    }
}

pub(crate) enum Parsed {
    Fast(Layout),
    /// Not a supported fast-path variant: use the generic decoder.
    Fallback,
}

const HEAD: usize = 8192;

/// Scratch buffers used while parsing.
#[derive(Default)]
pub(crate) struct HdrBufs {
    pub head: Vec<u8>,
    pub extra: Vec<u8>,
}

struct Hdr<'a, S: Source> {
    src: &'a S,
    head: &'a [u8],
    extra: &'a mut Vec<u8>,
}

impl<S: Source> Hdr<'_, S> {
    fn fetch(&mut self, off: u64, len: usize) -> Result<&[u8]> {
        let end = off.checked_add(len as u64).filter(|&e| e <= self.src.len()).ok_or_else(|| truncated("header"))?;
        if end <= self.head.len() as u64 {
            return Ok(&self.head[off as usize..end as usize]);
        }
        if let Some(m) = self.src.as_mem() {
            return Ok(&m[off as usize..end as usize]);
        }
        if self.extra.len() < len {
            self.extra.resize(len, 0);
        }
        self.src.read_at(off, &mut self.extra[..len])?;
        Ok(&self.extra[..len])
    }
}

pub(crate) fn parse<S: Source>(src: &S, bufs: &mut HdrBufs, strips: &mut Vec<u64>) -> Result<Parsed> {
    let hl = (src.len() as usize).min(HEAD);
    let HdrBufs { head, extra } = bufs;
    let head_slice: &[u8] = match src.as_mem() {
        Some(m) => &m[..hl],
        None => {
            if head.len() < HEAD {
                head.resize(HEAD, 0);
            }
            src.read_at(0, &mut head[..hl])?;
            &head[..hl]
        }
    };
    let mut h = Hdr { src, head: head_slice, extra };
    if head_slice.starts_with(b"BM") {
        parse_bmp(&mut h)
    } else if head_slice.len() >= 8 && (head_slice.starts_with(b"II*\0") || head_slice.starts_with(b"MM\0*")) {
        parse_tiff(&mut h, strips)
    } else {
        Ok(Parsed::Fallback)
    }
}

fn le16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

const MAX_DIM: u32 = 1 << 24;

fn parse_bmp<S: Source>(h: &mut Hdr<'_, S>) -> Result<Parsed> {
    let len = h.src.len();
    let fixed = h.fetch(0, 26.min(len as usize))?.to_vec();
    if fixed.len() < 26 {
        return Err(truncated("BMP header"));
    }
    let data_off = le32(&fixed[10..]) as u64;
    let dib = le32(&fixed[14..]) as usize;
    let (w, hraw, bpp, compression, clr_used, esize) = if dib == 12 {
        (le16(&fixed[18..]) as i64, le16(&fixed[20..]) as i64, le16(&fixed[24..]), 0, 0, 3usize)
    } else if dib >= 40 {
        let d = h.fetch(14, 40)?;
        (le32(&d[4..]) as i32 as i64, le32(&d[8..]) as i32 as i64, le16(&d[14..]), le32(&d[16..]), le32(&d[32..]), 4usize)
    } else {
        return Ok(Parsed::Fallback);
    };
    if compression != 0 || !matches!(bpp, 8 | 24 | 32) {
        return Ok(Parsed::Fallback);
    }
    let bottom_up = hraw > 0;
    let (w, hh) = (w, hraw.unsigned_abs());
    if w <= 0 || hh == 0 || w as u64 > MAX_DIM as u64 || hh > MAX_DIM as u64 {
        return Err(Error::invalid(format!("BMP has invalid size {w}x{hraw}")));
    }
    let (width, height) = (w as u32, hh as u32);
    let stride = (width as u64 * bpp as u64).div_ceil(32) * 4;
    let kind = match bpp {
        8 => {
            let pal_off = 14 + dib as u64;
            let n = if clr_used == 0 { 256 } else { clr_used as usize };
            if n > 256 {
                return Err(Error::invalid("BMP palette larger than 256 entries"));
            }
            let avail = data_off.saturating_sub(pal_off) as usize;
            let n = n.min(avail / esize);
            let mut lut = [0u8; 256];
            if n > 0 {
                let p = h.fetch(pal_off, n * esize)?;
                for (i, e) in p.chunks_exact(esize).enumerate() {
                    lut[i] = luma(e[2], e[1], e[0]);
                }
            }
            if lut.iter().enumerate().all(|(i, &v)| v as usize == i) { Kind::G8 } else { Kind::G8Lut(Box::new(lut)) }
        }
        24 => Kind::Bgr24,
        _ => Kind::Bgra32,
    };
    if data_off < 14 + dib as u64 {
        return Err(Error::invalid("BMP pixel data offset inside header"));
    }
    let row_bytes = width as u64 * (bpp as u64 / 8);
    let min_len = data_off + (height as u64 - 1) * stride + row_bytes;
    Ok(Parsed::Fast(Layout {
        format: SliceFormat::Bmp,
        width,
        height,
        kind,
        bottom_up,
        data_off,
        stride,
        rps: height,
        strips: Vec::new(),
        min_len,
    }))
}

#[inline]
pub(crate) fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((r as u32 * 77 + g as u32 * 150 + b as u32 * 29 + 128) >> 8) as u8
}

struct Entry {
    typ: u16,
    count: u32,
    raw: [u8; 4],
}

fn parse_tiff<S: Source>(h: &mut Hdr<'_, S>, strips: &mut Vec<u64>) -> Result<Parsed> {
    let first = h.fetch(0, 8)?.to_vec();
    let le = first[0] == b'I';
    let r16 = |b: &[u8]| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) };
    let r32 = |b: &[u8]| {
        let a = [b[0], b[1], b[2], b[3]];
        if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) }
    };
    let ifd = r32(&first[4..]) as u64;
    let n = r16(h.fetch(ifd, 2)?) as usize;
    if n == 0 || n > 4096 {
        return Err(Error::invalid("TIFF IFD has an implausible entry count"));
    }
    let ent = h.fetch(ifd + 2, n * 12)?;
    let (mut width, mut height) = (None, None);
    let (mut bits, mut comp, mut photo, mut spp, mut rps_t) = (None, None, None, None, None);
    let mut strip_off: Option<Entry> = None;
    let mut unsupported = false;
    for e in ent.as_chunks::<12>().0 {
        let tag = r16(e);
        let en = Entry { typ: r16(&e[2..]), count: r32(&e[4..]), raw: [e[8], e[9], e[10], e[11]] };
        let scalar = || -> Option<u32> {
            if en.count < 1 {
                return None;
            }
            match en.typ {
                1 => Some(en.raw[0] as u32),
                3 => Some(r16(&en.raw) as u32),
                4 => Some(r32(&en.raw)),
                _ => None,
            }
        };
        match tag {
            256 => width = scalar(),
            257 => height = scalar(),
            258 => {
                bits = scalar();
                unsupported |= en.count != 1;
            }
            259 => comp = scalar(),
            262 => photo = scalar(),
            273 => strip_off = Some(en),
            277 => spp = scalar(),
            278 => rps_t = scalar(),
            322..=325 => unsupported = true, // tiled
            339 => unsupported |= scalar() != Some(1),    // non-integer samples
            _ => {}
        }
    }
    if unsupported
        || comp.unwrap_or(1) != 1
        || spp.unwrap_or(1) != 1
        || !matches!(bits.unwrap_or(1), 8 | 16)
        || !matches!(photo.unwrap_or(1), 0 | 1)
    {
        return Ok(Parsed::Fallback);
    }
    let (Some(width), Some(height), Some(so)) = (width, height, strip_off) else {
        return Err(Error::invalid("TIFF is missing width, height or strip offsets"));
    };
    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
        return Err(Error::invalid(format!("TIFF has invalid size {width}x{height}")));
    }
    let bits = bits.unwrap_or(1);
    let rps = match rps_t {
        Some(0) => return Err(Error::invalid("TIFF RowsPerStrip is zero")),
        Some(r) => r.min(height),
        None => height,
    };
    let nstrips = height.div_ceil(rps) as usize;
    if (so.count as usize) < nstrips || !matches!(so.typ, 3 | 4) {
        return Err(Error::invalid("TIFF strip offsets do not cover the image"));
    }
    let esz = if so.typ == 3 { 2 } else { 4 };
    strips.clear();
    let total = nstrips * esz;
    if so.count as usize * esz <= 4 {
        for i in 0..nstrips {
            let b = &so.raw[i * esz..];
            strips.push(if esz == 2 { r16(b) as u64 } else { r32(b) as u64 });
        }
    } else {
        let arr = h.fetch(r32(&so.raw) as u64, total)?;
        for c in arr.chunks_exact(esz) {
            strips.push(if esz == 2 { r16(c) as u64 } else { r32(c) as u64 });
        }
    }
    let bpp = (bits / 8) as u64;
    let stride = width as u64 * bpp;
    let mut min_len = 0u64;
    for (k, &o) in strips.iter().enumerate() {
        let rows = (height - k as u32 * rps).min(rps) as u64;
        min_len = min_len.max(o + rows * stride);
    }
    let invert = photo == Some(0);
    let kind = if bits == 16 {
        Kind::G16 { be: !le, invert }
    } else if invert {
        let mut lut = [0u8; 256];
        for (i, v) in lut.iter_mut().enumerate() {
            *v = 255 - i as u8;
        }
        Kind::G8Lut(Box::new(lut))
    } else {
        Kind::G8
    };
    Ok(Parsed::Fast(Layout {
        format: SliceFormat::Tiff,
        width,
        height,
        kind,
        bottom_up: false,
        data_off: 0,
        stride,
        rps,
        strips: std::mem::take(strips),
        min_len,
    }))
}
