//! Shared low-level helpers: chunked parallel payload reads, text headers,
//! volume assembly.

use rayon::prelude::*;
use rvox_core::{CancelToken, Dims, Error, Progress, Result, Volume, VolumeMeta, VoxelType};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Bytes per parallel read task.
const CHUNK: usize = 8 << 20;
/// Longest text header we accept.
const MAX_HEADER: usize = 4 << 20;

pub(crate) enum Samples {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

/// Total payload size in bytes, with overflow and zero checks.
pub(crate) fn payload_bytes(dims: Dims, voxel: VoxelType) -> Result<u64> {
    if dims.x == 0 || dims.y == 0 || dims.z == 0 {
        return Err(Error::invalid(format!("volume dimensions must be non-zero, got {dims:?}")));
    }
    let n = dims.x as u128 * dims.y as u128 * dims.z as u128 * voxel.bytes() as u128;
    if n > (isize::MAX as u128) / 2 {
        return Err(Error::invalid(format!("volume dimensions {dims:?} are too large")));
    }
    Ok(n as u64)
}

pub(crate) fn file_len(path: &Path) -> Result<u64> {
    std::fs::metadata(path).map(|m| m.len()).map_err(|e| Error::io(path, e))
}

fn read_err(path: &Path, e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::UnexpectedEof {
        Error::invalid(format!("{} is truncated", path.display()))
    } else {
        Error::io(path, e)
    }
}

fn fill(path: &Path, offset: u64, buf: &mut [u8], cancel: &CancelToken, progress: &Progress) -> Result<()> {
    buf.par_chunks_mut(CHUNK).enumerate().try_for_each_init(
        || None::<File>,
        |slot, (i, chunk)| {
            cancel.check()?;
            if slot.is_none() {
                *slot = Some(File::open(path).map_err(|e| Error::io(path, e))?);
            }
            let f = slot.as_mut().expect("opened above");
            f.seek(SeekFrom::Start(offset + (i * CHUNK) as u64)).map_err(|e| Error::io(path, e))?;
            f.read_exact(chunk).map_err(|e| read_err(path, e))?;
            progress.add(chunk.len() as u64);
            Ok(())
        },
    )
}

/// Read `dims` voxels starting at byte `offset`; big-endian 16-bit data is
/// swapped to native order. Fails with `Invalid` when the file is too short.
pub(crate) fn read_samples(
    path: &Path,
    offset: u64,
    dims: Dims,
    voxel: VoxelType,
    big_endian: bool,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Samples> {
    let bytes = payload_bytes(dims, voxel)?;
    let len = file_len(path)?;
    if len < offset.saturating_add(bytes) {
        return Err(Error::invalid(format!(
            "{} is truncated: {} bytes expected (offset {} + {} voxel bytes) but the file has {}",
            path.display(),
            offset + bytes,
            offset,
            bytes,
            len
        )));
    }
    progress.set_total(bytes);
    progress.set_done(0);
    cancel.check()?;
    let n = dims.voxels();
    match voxel {
        VoxelType::U8 => {
            let mut v = vec![0u8; n];
            fill(path, offset, &mut v, cancel, progress)?;
            Ok(Samples::U8(v))
        }
        VoxelType::U16 => {
            let mut v = vec![0u16; n];
            fill(path, offset, bytemuck::cast_slice_mut(&mut v), cancel, progress)?;
            if big_endian {
                v.par_chunks_mut(1 << 20).for_each(|c| c.iter_mut().for_each(|x| *x = x.swap_bytes()));
            }
            Ok(Samples::U16(v))
        }
    }
}

/// Assemble a `Volume` with standard metadata.
pub(crate) fn build_volume(
    samples: Samples,
    dims: Dims,
    spacing_um: [f64; 3],
    spacing_known: bool,
    path: &Path,
) -> Result<Volume> {
    let v = match samples {
        Samples::U8(d) => Volume::from_u8(dims, spacing_um, d)?,
        Samples::U16(d) => Volume::from_u16(dims, spacing_um, d)?,
    };
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(v.with_meta(VolumeMeta {
        name,
        source: Some(path.to_path_buf()),
        source_dims: Some(dims),
        decimation: 1,
        spacing_known,
        ..Default::default()
    }))
}

pub(crate) enum HeaderEnd {
    /// NRRD: header ends at the first empty line (or EOF).
    BlankLine,
    /// MetaImage: header ends after the `ElementDataFile` line.
    ElementDataFile,
}

/// Read text header lines; returns the lines and the byte offset just past
/// the header.
pub(crate) fn read_header(path: &Path, end: HeaderEnd) -> Result<(Vec<String>, u64)> {
    let f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut r = BufReader::with_capacity(64 << 10, f);
    let mut lines = Vec::new();
    let mut pos = 0u64;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = r.read_until(b'\n', &mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        pos += n as u64;
        if pos as usize > MAX_HEADER {
            return Err(Error::invalid(format!("{}: header too large; not a text header", path.display())));
        }
        let line = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
        match end {
            HeaderEnd::BlankLine => {
                if line.is_empty() && !lines.is_empty() {
                    break;
                }
                lines.push(line);
            }
            HeaderEnd::ElementDataFile => {
                let hit = line.split('=').next().is_some_and(|k| k.trim().eq_ignore_ascii_case("ElementDataFile"));
                lines.push(line);
                if hit {
                    break;
                }
            }
        }
    }
    Ok((lines, pos))
}

pub(crate) fn parse_nums<T: std::str::FromStr>(s: &str, what: &str) -> Result<Vec<T>> {
    s.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .map(|t| t.parse::<T>().map_err(|_| Error::invalid(format!("bad number {t:?} in {what}"))))
        .collect()
}

pub(crate) fn valid_spacing(s: [f64; 3]) -> bool {
    s.iter().all(|v| v.is_finite() && *v > 0.0)
}
