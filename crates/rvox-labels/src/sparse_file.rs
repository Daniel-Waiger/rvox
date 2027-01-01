//! The file of a [`LabelVolume`] (history is not stored).
//!
//! All numbers are little-endian.
//!
//! | part | content |
//! |---|---|
//! | magic | 8 bytes `RVXLBLS\0` |
//! | version | u32, 1 |
//! | size | u32 x, u32 y, u32 z (voxels) |
//! | chunk edge | u32, 32 |
//! | chunk count | u64 |
//! | per chunk | u32 cx, u32 cy, u32 cz, u32 run count, then the runs |
//! | run | u16 length, u8 label |
//! | checksum | u64, FNV-1a of all bytes before it |
//!
//! Chunks are stored in scan order (z, y, x). Run-length coding: the 32768 cells of a
//! chunk (x fastest) are written as "how many in a row, which label"; the lengths of
//! one chunk add up to 32768. Example: 5 cells without label, then 3 cells of label 2,
//! then the rest empty = (5, 0), (3, 2), (32760, 0).

use crate::fileio::{Checksum, TempFile, bad, check_dims, read_exact, u32_at, u64_at};
use crate::volume::{CHUNK_EDGE, CHUNK_VOXELS, Chunk, Key, LabelVolume, join};
use rvox_core::{Dims, Error, Result};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"RVXLBLS\0";
const VERSION: u32 = 1;
const HEADER_BYTES: usize = 8 + 4 + 12 + 4 + 8;
/// Most chunks a file may have (4 GiB of labels in memory; enough for a completely
/// painted 2000 x 2000 x 1000 volume): a made-up file must not fill the memory.
const MAX_CHUNKS: u64 = 1 << 17;

/// Number of chunks a volume of this size has: `ceil(size / 32)` per axis, multiplied.
fn chunks_of(dims: Dims) -> u64 {
    dims.as_array().iter().map(|&n| n.div_ceil(CHUNK_EDGE) as u64).product()
}

/// Run-length code of one chunk as `(length u16, label u8)` records.
fn encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for run in data.chunk_by(|a, b| a == b) {
        out.extend_from_slice(&(run.len() as u16).to_le_bytes());
        out.push(run[0]);
    }
    out
}

impl LabelVolume {
    /// Save the labels: first to a temporary file in the same folder, then renamed, so
    /// an old file is replaced only by a complete new one.
    pub fn save(&self, path: &Path) -> Result<()> {
        self.save_with_checksum(path).map(|_| ())
    }

    /// Save the labels and return the sparse file's checksum for change detection.
    pub fn save_with_checksum(&self, path: &Path) -> Result<u64> {
        check_dims(self.dims, path)?;
        if self.chunks.len() as u64 > MAX_CHUNKS {
            return Err(bad(path, "too many labelled chunks for a sparse label file"));
        }
        let (temp, file) = TempFile::create(path)?;
        let mut w = BufWriter::new(file);
        let mut sum = Checksum::new();
        let mut put = |bytes: &[u8], w: &mut BufWriter<File>| {
            sum.add(bytes);
            w.write_all(bytes).map_err(|e| Error::io(path, e))
        };
        put(MAGIC, &mut w)?;
        for n in [VERSION, self.dims.x, self.dims.y, self.dims.z, CHUNK_EDGE] {
            put(&n.to_le_bytes(), &mut w)?;
        }
        put(&(self.chunks.len() as u64).to_le_bytes(), &mut w)?;
        for key in self.sorted_keys() {
            let runs = encode(&self.chunks[&key].data);
            for n in [key.2, key.1, key.0, (runs.len() / 3) as u32] {
                put(&n.to_le_bytes(), &mut w)?;
            }
            put(&runs, &mut w)?;
        }
        w.write_all(&sum.0.to_le_bytes()).map_err(|e| Error::io(path, e))?;
        let file = w.into_inner().map_err(|e| Error::io(path, e.into_error()))?;
        temp.commit(file)?;
        Ok(sum.0)
    }

    /// Load a file written by [`LabelVolume::save`]. Truncated or damaged files give an
    /// error.
    pub fn load(path: &Path) -> Result<LabelVolume> {
        Self::load_with_checksum(path).map(|(labels, _)| labels)
    }

    /// Load valid labels and return the verified sparse file checksum.
    pub fn load_with_checksum(path: &Path) -> Result<(LabelVolume, u64)> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let mut r = BufReader::new(file);
        let mut sum = Checksum::new();
        let mut get = |buf: &mut [u8], r: &mut BufReader<File>| {
            read_exact(r, buf, path)?;
            sum.add(buf);
            Ok::<(), Error>(())
        };
        let mut head = [0u8; HEADER_BYTES];
        get(&mut head, &mut r)?;
        if &head[..8] != MAGIC {
            return Err(bad(path, "this is not an RVox sparse label file"));
        }
        let version = u32_at(&head, 8);
        if version != VERSION {
            return Err(Error::unsupported(format!("label file {}: version {version}", path.display())));
        }
        let dims = Dims::new(u32_at(&head, 12), u32_at(&head, 16), u32_at(&head, 20));
        check_dims(dims, path)?;
        if u32_at(&head, 24) != CHUNK_EDGE {
            return Err(bad(path, "unknown chunk size"));
        }
        let count = u64_at(&head, 28);
        if count > chunks_of(dims).min(MAX_CHUNKS) {
            return Err(bad(path, format!("impossible number of chunks ({count})")));
        }

        let mut volume = LabelVolume::new(dims);
        let mut previous: Option<Key> = None;
        let mut runs = Vec::new();
        for _ in 0..count {
            let mut h = [0u8; 16];
            get(&mut h, &mut r)?;
            let (cx, cy, cz, n) = (u32_at(&h, 0), u32_at(&h, 4), u32_at(&h, 8), u32_at(&h, 12));
            let key = (cz, cy, cx);
            let inside = cx < dims.x.div_ceil(CHUNK_EDGE) && cy < dims.y.div_ceil(CHUNK_EDGE) && cz < dims.z.div_ceil(CHUNK_EDGE);
            if !inside || previous.is_some_and(|p| p >= key) {
                return Err(bad(path, "a chunk is outside the volume or out of order"));
            }
            previous = Some(key);
            if n == 0 || n as usize > CHUNK_VOXELS {
                return Err(bad(path, format!("impossible number of runs ({n})")));
            }
            runs.resize(n as usize * 3, 0);
            get(&mut runs, &mut r)?;
            let mut chunk = Chunk::empty();
            let mut at = 0usize;
            for run in runs.as_chunks::<3>().0 {
                let len = u16::from_le_bytes([run[0], run[1]]) as usize;
                let label = run[2];
                if len == 0 || len > CHUNK_VOXELS - at {
                    return Err(bad(path, "run lengths do not fit the chunk"));
                }
                if label != 0 {
                    for local in at..at + len {
                        let p = join(key, local);
                        if !volume.inside(p[0], p[1], p[2]) {
                            return Err(bad(path, "a label lies outside the volume"));
                        }
                        chunk.write(local, label, &mut volume.counts);
                    }
                }
                at += len;
            }
            if at != CHUNK_VOXELS {
                return Err(bad(path, "run lengths do not add up to one chunk"));
            }
            if chunk.used > 0 {
                volume.chunks.insert(key, chunk);
            }
        }
        let expected = sum.0;
        let mut tail = [0u8; 8];
        read_exact(&mut r, &mut tail, path)?;
        if u64::from_le_bytes(tail) != expected {
            return Err(bad(path, "checksum does not match, the file is damaged"));
        }
        if r.read(&mut tail).map_err(|e| Error::io(path, e))? != 0 {
            return Err(bad(path, "extra bytes after the end"));
        }
        Ok((volume, expected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SliceAxis;

    fn painted() -> LabelVolume {
        let mut v = LabelVolume::new(Dims::new(40, 36, 34));
        v.paint_disc(SliceAxis::Z, 3, 31.5, 31.5, 6.0, 1);
        v.paint_ball([5.0, 5.0, 33.0], 3.0, 200);
        v.set(39, 35, 33, 2);
        v
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("labels with space.rvl");
        for v in [painted(), LabelVolume::new(Dims::new(5, 5, 5))] {
            v.save(&path).unwrap();
            let w = LabelVolume::load(&path).unwrap();
            assert_eq!(w.dims(), v.dims());
            assert_eq!(w.labelled(), v.labelled());
            assert_eq!(w.counts(), v.counts());
            assert!(!w.can_undo());
        }
        // Saving again replaces the file and leaves no temporary file.
        painted().save(&path).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn save_errors() {
        let dir = tempfile::tempdir().unwrap();
        assert!(painted().save(&dir.path().join("no").join("x")).is_err());
        assert!(LabelVolume::new(Dims::new(0, 5, 5)).save(&dir.path().join("x")).is_err());
        assert!(LabelVolume::load(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn damaged_files_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("l.rvl");
        painted().save(&path).unwrap();
        let good = std::fs::read(&path).unwrap();
        let load = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            LabelVolume::load(&path)
        };
        assert!(load(&good).is_ok());
        for n in [0, 5, HEADER_BYTES - 1, HEADER_BYTES, HEADER_BYTES + 7, good.len() / 2, good.len() - 9, good.len() - 1] {
            assert!(load(&good[..n]).is_err(), "truncated at {n}");
        }
        let mut longer = good.clone();
        longer.push(0);
        assert!(load(&longer).is_err());
        // Change one byte anywhere: magic, version, sizes, counts, data, checksum.
        for at in (0..HEADER_BYTES + 20).chain([good.len() / 2, good.len() - 1]) {
            let mut b = good.clone();
            b[at] ^= 0x41;
            assert!(load(&b).is_err(), "changed byte {at}");
        }
        // Huge length fields: chunk count and run count.
        let mut b = good.clone();
        b[28..36].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(load(&b).unwrap_err().to_string().contains("number of chunks"));
        let mut b = good.clone();
        b[HEADER_BYTES + 12..HEADER_BYTES + 16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(load(&b).unwrap_err().to_string().contains("number of runs"));
        let mut b = good.clone();
        b[12..24].fill(0xFF);
        assert!(load(&b).is_err());
    }

    #[test]
    fn run_length_code() {
        let mut data = vec![0u8; CHUNK_VOXELS];
        data[5..8].fill(2);
        let e = encode(&data);
        assert_eq!(e, [5, 0, 0, 3, 0, 2, 0xF8, 0x7F, 0]);
        assert_eq!(encode(&vec![1u8; CHUNK_VOXELS]), [0, 0x80, 1]);
    }
}
