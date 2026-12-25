//! A file with one value per voxel of a whole volume, written and read tile by tile.
//!
//! All numbers are little-endian.
//!
//! | part | content |
//! |---|---|
//! | header | 8 bytes `RVXDENS\0`, u32 version (1), u32 bytes per value (1 or 4), u32 x, y, z |
//! | tile data | for each tile, in the order written: runs of (u32 length, value) |
//! | index | u64 tile count, then per tile: u32 origin x, y, z, u32 size x, y, z, u64 offset, u64 byte length, u64 checksum of the tile data |
//! | footer | u64 index offset, u64 checksum of header and index, 8 bytes `RVXDEND\0` |
//!
//! Run-length coding: the voxels of a tile (x fastest, then y, then z) are written as
//! "how many in a row, which value"; the lengths add up to the voxels of the tile.
//! Voxels that belong to no tile are 0. Checksums are FNV-1a (64 bits).
//!
//! [`DenseReader::open`] checks the header, footer and index (a truncated file fails
//! here). The data of a tile is checked (checksum, run lengths) when it is read;
//! [`DenseReader::verify`] checks all of it.

use crate::fileio::{Checksum, TempFile, bad, check_dims, read_exact, u32_at, u64_at};
use rvox_core::{Block, CancelToken, Dims, Error, Result, VoxelBox};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"RVXDENS\0";
const END_MAGIC: &[u8; 8] = b"RVXDEND\0";
const VERSION: u32 = 1;
const HEADER_BYTES: u64 = 28;
const FOOTER_BYTES: u64 = 24;
const ENTRY_BYTES: u64 = 48;
const MAX_TILES: u64 = 1 << 22;
/// Size of the pieces in which tile data is written and read.
const PIECE: usize = 64 * 1024;
/// Largest box [`DenseReader::read_box`] returns, in voxels.
pub const MAX_READ_VOXELS: u64 = 1 << 31;

mod sealed {
    /// How a value is stored in the file.
    pub trait Codec {
        const BYTES: usize;
        fn put(self, out: &mut Vec<u8>);
        fn take(bytes: &[u8]) -> Self;
        fn to_u32(self) -> u32;
    }
}

/// The value types of a dense file: `u8` (class labels) and `u32` (object ids).
pub trait LabelValue: Copy + Default + PartialEq + Send + Sync + 'static + sealed::Codec {}

impl sealed::Codec for u8 {
    const BYTES: usize = 1;
    fn put(self, out: &mut Vec<u8>) {
        out.push(self);
    }
    fn take(bytes: &[u8]) -> Self {
        bytes[0]
    }
    fn to_u32(self) -> u32 {
        self as u32
    }
}
impl LabelValue for u8 {}

impl sealed::Codec for u32 {
    const BYTES: usize = 4;
    fn put(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
    fn take(bytes: &[u8]) -> Self {
        u32_at(bytes, 0)
    }
    fn to_u32(self) -> u32 {
        self
    }
}
impl LabelValue for u32 {}

#[derive(Clone, Copy, Debug)]
struct Entry {
    at: VoxelBox,
    offset: u64,
    len: u64,
    checksum: u64,
}

/// Number of voxels of a box in 64 bits.
fn voxels(size: [u32; 3]) -> u64 {
    size.iter().map(|&s| s as u64).product()
}

/// Whether a tile (size not 0) lies completely inside the volume.
fn tile_fits(at: VoxelBox, dims: Dims) -> bool {
    let d = dims.as_array();
    (0..3).all(|a| at.origin[a].checked_add(at.size[a]).is_some_and(|end| end <= d[a]))
}

/// Finds overlapping tiles quickly: space is cut into cubes of 64 voxels and each cube
/// lists the tiles that touch it, so a new tile is compared only with its neighbours.
/// Very large tiles are not listed in cubes (that would need much memory for a few
/// bytes of file); they are compared one by one.
#[derive(Default)]
struct Occupied {
    all: Vec<VoxelBox>,
    large: Vec<VoxelBox>,
    cubes: HashMap<[u32; 3], Vec<VoxelBox>>,
}

impl Occupied {
    /// Add a tile that is inside the volume; false when it overlaps an earlier one.
    fn add(&mut self, at: VoxelBox) -> bool {
        const EDGE: u32 = 64;
        const MAX_CUBES: u64 = 64;
        let meets = |list: &[VoxelBox]| list.iter().any(|b| !b.intersect(&at).is_empty());
        // Cube number of the first and of the last voxel of the tile: position / 64.
        let first = at.origin.map(|o| o / EDGE);
        let last = [0, 1, 2].map(|a| (at.end()[a] - 1) / EDGE);
        // Cubes touched = (last - first + 1) on each axis, multiplied.
        if voxels([0, 1, 2].map(|a| last[a] - first[a] + 1)) > MAX_CUBES {
            if meets(&self.all) {
                return false;
            }
            self.large.push(at);
        } else {
            let mut cubes = Vec::new();
            for z in first[2]..=last[2] {
                for y in first[1]..=last[1] {
                    for x in first[0]..=last[0] {
                        cubes.push([x, y, z]);
                    }
                }
            }
            if meets(&self.large) || cubes.iter().any(|c| self.cubes.get(c).is_some_and(|l| meets(l))) {
                return false;
            }
            for c in cubes {
                self.cubes.entry(c).or_default().push(at);
            }
        }
        self.all.push(at);
        true
    }
}

fn header<T: LabelValue>(dims: Dims) -> Vec<u8> {
    let mut h = MAGIC.to_vec();
    for n in [VERSION, T::BYTES as u32, dims.x, dims.y, dims.z] {
        h.extend_from_slice(&n.to_le_bytes());
    }
    h
}

/// Writer of a dense file, tile by tile.
pub struct DenseWriter<T: LabelValue> {
    // `file` is before `temp`: it is closed before an unfinished file is removed.
    file: BufWriter<File>,
    temp: TempFile,
    dims: Dims,
    offset: u64,
    entries: Vec<Entry>,
    occupied: Occupied,
    /// Set after a write error: the file content is then unknown.
    failed: bool,
    value: PhantomData<T>,
}

impl<T: LabelValue> DenseWriter<T> {
    /// Start a file of size `dims`. The data goes to a temporary file next to `path`
    /// until [`DenseWriter::finish`].
    pub fn create(path: &Path, dims: Dims) -> Result<Self> {
        check_dims(dims, path)?;
        let (temp, file) = TempFile::create(path)?;
        let mut file = BufWriter::new(file);
        file.write_all(&header::<T>(dims)).map_err(|e| Error::io(path, e))?;
        Ok(Self {
            file,
            temp,
            dims,
            offset: HEADER_BYTES,
            entries: Vec::new(),
            occupied: Occupied::default(),
            failed: false,
            value: PhantomData,
        })
    }

    /// Store one tile. Tiles may come in any order and must not overlap; `block.size`
    /// must equal `at.size`. An empty tile is ignored.
    pub fn write_tile(&mut self, at: VoxelBox, block: &Block<T>) -> Result<()> {
        let path = &self.temp.target;
        if block.size != at.size || block.data.len() as u64 != voxels(at.size) {
            return Err(bad(path, format!("tile data of size {:?} does not match the box {:?}", block.size, at.size)));
        }
        if at.is_empty() {
            return Ok(());
        }
        if !tile_fits(at, self.dims) {
            return Err(bad(path, format!("tile {at:?} is outside the volume {:?}", self.dims)));
        }
        if self.failed || self.entries.len() as u64 >= MAX_TILES {
            return Err(bad(path, "no more tiles can be written"));
        }
        if !self.occupied.add(at) {
            return Err(bad(path, format!("tile {at:?} overlaps an earlier tile")));
        }
        match self.write_runs(&block.data) {
            Ok((len, checksum)) => {
                self.entries.push(Entry { at, offset: self.offset, len, checksum });
                self.offset += len;
                Ok(())
            }
            Err(e) => {
                self.failed = true;
                Err(Error::io(&self.temp.target, e))
            }
        }
    }

    /// Write the run-length code of a tile; returns its byte length and checksum.
    fn write_runs(&mut self, data: &[T]) -> std::io::Result<(u64, u64)> {
        let mut sum = Checksum::new();
        let mut len = 0u64;
        let mut piece = Vec::with_capacity(PIECE + 8);
        for same in data.chunk_by(|a, b| a == b) {
            // A run longer than a u32 can say is written as several runs.
            for part in same.chunks(u32::MAX as usize) {
                piece.extend_from_slice(&(part.len() as u32).to_le_bytes());
                part[0].put(&mut piece);
                if piece.len() >= PIECE {
                    sum.add(&piece);
                    len += piece.len() as u64;
                    self.file.write_all(&piece)?;
                    piece.clear();
                }
            }
        }
        sum.add(&piece);
        len += piece.len() as u64;
        self.file.write_all(&piece)?;
        Ok((len, sum.0))
    }

    /// Write the index and give the file its real name. Voxels never written are 0.
    pub fn finish(mut self) -> Result<()> {
        let path = self.temp.target.clone();
        if self.failed {
            return Err(bad(&path, "an earlier write failed"));
        }
        let mut index = (self.entries.len() as u64).to_le_bytes().to_vec();
        for e in &self.entries {
            for n in e.at.origin.iter().chain(&e.at.size) {
                index.extend_from_slice(&n.to_le_bytes());
            }
            for n in [e.offset, e.len, e.checksum] {
                index.extend_from_slice(&n.to_le_bytes());
            }
        }
        let mut sum = Checksum::new();
        sum.add(&header::<T>(self.dims));
        sum.add(&index);
        index.extend_from_slice(&self.offset.to_le_bytes());
        index.extend_from_slice(&sum.0.to_le_bytes());
        index.extend_from_slice(END_MAGIC);
        self.file.write_all(&index).map_err(|e| Error::io(&path, e))?;
        let file = self.file.into_inner().map_err(|e| Error::io(&path, e.into_error()))?;
        self.temp.commit(file)
    }
}

/// Reader of a dense file.
pub struct DenseReader<T: LabelValue> {
    file: File,
    path: PathBuf,
    dims: Dims,
    entries: Vec<Entry>,
    value: PhantomData<T>,
}

impl<T: LabelValue> DenseReader<T> {
    /// Open a file and check its header, footer and tile list.
    pub fn open(path: &Path) -> Result<Self> {
        let io = |e| Error::io(path, e);
        let mut file = File::open(path).map_err(io)?;
        let file_len = file.metadata().map_err(io)?.len();
        let mut head = [0u8; HEADER_BYTES as usize];
        read_exact(&mut file, &mut head, path)?;
        if &head[..8] != MAGIC {
            return Err(bad(path, "this is not an RVox dense label file"));
        }
        let version = u32_at(&head, 8);
        if version != VERSION {
            return Err(Error::unsupported(format!("label file {}: version {version}", path.display())));
        }
        if u32_at(&head, 12) != T::BYTES as u32 {
            return Err(bad(path, format!("it has {} bytes per value, {} expected", u32_at(&head, 12), T::BYTES)));
        }
        let dims = Dims::new(u32_at(&head, 16), u32_at(&head, 20), u32_at(&head, 24));
        check_dims(dims, path)?;

        if file_len < HEADER_BYTES + 8 + FOOTER_BYTES {
            return Err(bad(path, "the file is truncated"));
        }
        let mut foot = [0u8; FOOTER_BYTES as usize];
        file.seek(SeekFrom::Start(file_len - FOOTER_BYTES)).map_err(io)?;
        read_exact(&mut file, &mut foot, path)?;
        if &foot[16..] != END_MAGIC {
            return Err(bad(path, "the end mark is missing, the file is truncated or damaged"));
        }
        let index_at = u64_at(&foot, 0);
        // The index must fill the space between `index_at` and the footer exactly: 8
        // bytes for the tile count and 48 bytes for each tile, so tiles =
        // (length - 8) / 48. This also limits the memory to what is really in the file.
        let index_len = (file_len - FOOTER_BYTES).checked_sub(index_at).filter(|_| index_at >= HEADER_BYTES);
        let Some(index_len) = index_len.filter(|&n| n >= 8 && (n - 8) % ENTRY_BYTES == 0 && (n - 8) / ENTRY_BYTES <= MAX_TILES)
        else {
            return Err(bad(path, "the tile list has an impossible place or length"));
        };
        let mut index = vec![0u8; index_len as usize];
        file.seek(SeekFrom::Start(index_at)).map_err(io)?;
        read_exact(&mut file, &mut index, path)?;
        let mut sum = Checksum::new();
        sum.add(&head);
        sum.add(&index);
        if sum.0 != u64_at(&foot, 8) {
            return Err(bad(path, "checksum does not match, the file is damaged"));
        }
        if u64_at(&index, 0) != (index_len - 8) / ENTRY_BYTES {
            return Err(bad(path, "wrong number of tiles"));
        }

        let mut entries = Vec::new();
        let mut occupied = Occupied::default();
        let mut next = HEADER_BYTES;
        for b in index[8..].as_chunks::<{ ENTRY_BYTES as usize }>().0 {
            let at = VoxelBox::new(
                [u32_at(b, 0), u32_at(b, 4), u32_at(b, 8)],
                [u32_at(b, 12), u32_at(b, 16), u32_at(b, 20)],
            );
            let e = Entry { at, offset: u64_at(b, 24), len: u64_at(b, 32), checksum: u64_at(b, 40) };
            if at.is_empty() || !tile_fits(at, dims) || !occupied.add(at) {
                return Err(bad(path, "a tile is empty, outside the volume or overlaps another"));
            }
            // Tile data lies one after the other, from the header to the tile list.
            let record = 4 + T::BYTES as u64;
            if e.offset != next || e.len == 0 || !e.len.is_multiple_of(record) || e.len > index_at - next {
                return Err(bad(path, "the tile data has a wrong place or length"));
            }
            next += e.len;
            entries.push(e);
        }
        if next != index_at {
            return Err(bad(path, "there are bytes that belong to no tile"));
        }
        Ok(Self { file, path: path.to_path_buf(), dims, entries, value: PhantomData })
    }

    pub fn dims(&self) -> Dims {
        self.dims
    }

    /// Read the data of one tile, check it and call `run(start, length, value)` for each
    /// run (`start` = voxel number inside the tile).
    fn runs(&mut self, e: Entry, mut run: impl FnMut(u64, u64, T)) -> Result<()> {
        let path = &self.path;
        self.file.seek(SeekFrom::Start(e.offset)).map_err(|err| Error::io(path, err))?;
        let record = 4 + T::BYTES;
        let total = voxels(e.at.size);
        let mut piece = vec![0u8; (PIECE / record * record).min(e.len as usize)];
        let (mut left, mut start) = (e.len, 0u64);
        let mut sum = Checksum::new();
        while left > 0 {
            let n = (piece.len() as u64).min(left) as usize;
            read_exact(&mut self.file, &mut piece[..n], path)?;
            sum.add(&piece[..n]);
            for r in piece[..n].chunks_exact(record) {
                let len = u32_at(r, 0) as u64;
                if len == 0 || len > total - start {
                    return Err(bad(path, "run lengths do not fit the tile"));
                }
                run(start, len, T::take(&r[4..]));
                start += len;
            }
            left -= n as u64;
        }
        if start != total {
            return Err(bad(path, "run lengths do not add up to the tile"));
        }
        if sum.0 != e.checksum {
            return Err(bad(path, "checksum of a tile does not match, the file is damaged"));
        }
        Ok(())
    }

    /// Copy of a box; voxels of no tile and outside the volume are 0. Only the tiles
    /// that meet the box are read. At most [`MAX_READ_VOXELS`] voxels.
    pub fn read_box(&mut self, b: VoxelBox) -> Result<Block<T>> {
        let too_big = || bad(&self.path, format!("box {:?} is too large to read", b.size));
        let n = b.size.iter().try_fold(1u64, |n, &s| n.checked_mul(s as u64));
        let n = n.filter(|&n| n <= MAX_READ_VOXELS).ok_or_else(too_big)?;
        let mut data: Vec<T> = Vec::new();
        data.try_reserve_exact(n as usize).map_err(|_| too_big())?;
        data.resize(n as usize, T::default());
        let mut out = Block { size: b.size, data };
        if n == 0 {
            return Ok(out);
        }
        // The part of the box inside the volume (also keeps `intersect` from overflow).
        let d = self.dims.as_array();
        let inside = VoxelBox::new(b.origin, [0, 1, 2].map(|a| b.size[a].min(d[a].saturating_sub(b.origin[a]))));
        if inside.is_empty() {
            return Ok(out);
        }
        for i in 0..self.entries.len() {
            let e = self.entries[i];
            let common = e.at.intersect(&inside);
            if common.is_empty() {
                continue;
            }
            let (from, to) = (common.origin, common.end());
            let (sx, sy) = (e.at.size[0] as u64, e.at.size[1] as u64);
            self.runs(e, |mut start, mut len, value| {
                if value == T::default() {
                    return;
                }
                // Cut the run into rows of the tile. Voxel number k of a tile of width
                // sx and height sy is at x = k % sx, y = (k / sx) % sy, z = k / sx / sy.
                while len > 0 {
                    let (x, row) = (start % sx, start / sx);
                    let part = len.min(sx - x);
                    let y = e.at.origin[1] + (row % sy) as u32;
                    let z = e.at.origin[2] + (row / sy) as u32;
                    if (from[1]..to[1]).contains(&y) && (from[2]..to[2]).contains(&z) {
                        let x0 = (e.at.origin[0] + x as u32).max(from[0]);
                        let x1 = (e.at.origin[0] + (x + part) as u32).min(to[0]);
                        if x0 < x1 {
                            let at = out.index(x0 - b.origin[0], y - b.origin[1], z - b.origin[2]);
                            out.data[at..at + (x1 - x0) as usize].fill(value);
                        }
                    }
                    start += part;
                    len -= part;
                }
            })?;
        }
        Ok(out)
    }

    /// Number of voxels of each value in the whole volume (unwritten voxels count as 0).
    /// For `u8` the map has all 256 values (0 to 255), also those with count 0. For
    /// `u32` it has only the values that occur.
    pub fn histogram(&mut self) -> Result<BTreeMap<u32, u64>> {
        let mut map = BTreeMap::new();
        if T::BYTES == 1 {
            map.extend((0..256).map(|v| (v, 0u64)));
        }
        let mut written = 0u64;
        for i in 0..self.entries.len() {
            let e = self.entries[i];
            written += voxels(e.at.size);
            self.runs(e, |_, len, value| *map.entry(value.to_u32()).or_insert(0) += len)?;
        }
        // Voxels of no tile = all voxels of the volume - voxels of the tiles.
        let missing = voxels(self.dims.as_array()) - written;
        if missing > 0 {
            *map.entry(0).or_insert(0) += missing;
        }
        Ok(map)
    }

    /// Read every tile and check its checksum and run lengths.
    pub fn verify(&mut self, cancel: &CancelToken) -> Result<()> {
        for i in 0..self.entries.len() {
            cancel.check()?;
            self.runs(self.entries[i], |_, _, _| {})?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIMS: Dims = Dims::new(20, 13, 9);

    /// A test pattern with runs and single values.
    fn value(x: u32, y: u32, z: u32) -> u32 {
        if z < 2 { 7 } else { (x / 3 + y + 11 * z) % 250 }
    }

    fn tile_of<T: LabelValue>(at: VoxelBox, f: impl Fn(u32, u32, u32) -> T) -> Block<T> {
        let mut b: Block<T> = Block::new(at.size);
        for z in 0..at.size[2] {
            for y in 0..at.size[1] {
                for x in 0..at.size[0] {
                    b.set(x, y, z, f(at.origin[0] + x, at.origin[1] + y, at.origin[2] + z));
                }
            }
        }
        b
    }

    fn round_trip<T: LabelValue + std::fmt::Debug>(f: impl Fn(u32, u32, u32) -> T + Copy) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.rvd");
        let mut tiles = VoxelBox::tiles(DIMS, [8, 8, 4]);
        let skipped = tiles.remove(4);
        // Mixed order: from both ends towards the middle.
        tiles.reverse();
        tiles.rotate_left(5);
        let mut w = DenseWriter::<T>::create(&path, DIMS).unwrap();
        for &t in &tiles {
            w.write_tile(t, &tile_of(t, f)).unwrap();
        }
        assert!(!path.exists());
        w.finish().unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        let expect = |x, y, z| {
            if x >= DIMS.x || y >= DIMS.y || z >= DIMS.z || skipped.contains([x, y, z]) { T::default() } else { f(x, y, z) }
        };
        let mut r = DenseReader::<T>::open(&path).unwrap();
        assert_eq!(r.dims(), DIMS);
        r.verify(&CancelToken::new()).unwrap();
        let stop = CancelToken::new();
        stop.cancel();
        assert!(matches!(r.verify(&stop), Err(Error::Cancelled)));
        for b in [
            VoxelBox::of_dims(DIMS),
            VoxelBox::new([5, 5, 1], [9, 7, 6]),
            VoxelBox::new([19, 12, 8], [1, 1, 1]),
            VoxelBox::new([15, 10, 7], [10, 10, 10]),
            VoxelBox::new([100, 0, 0], [2, 2, 2]),
        ] {
            assert_eq!(r.read_box(b).unwrap(), tile_of(b, expect), "{b:?}");
        }
        assert!(r.read_box(VoxelBox::new([0; 3], [0, 1, 1])).unwrap().data.is_empty());
        assert!(r.read_box(VoxelBox::new([0; 3], [u32::MAX; 3])).is_err());

        let all = tile_of(VoxelBox::of_dims(DIMS), expect);
        let hist = r.histogram().unwrap();
        assert_eq!(hist.values().sum::<u64>(), DIMS.voxels() as u64);
        for (&v, &n) in &hist {
            assert_eq!(all.data.iter().filter(|x| sealed::Codec::to_u32(**x) == v).count() as u64, n, "value {v}");
        }
        assert_eq!(hist.len() == 256, T::BYTES == 1);
    }

    #[test]
    fn round_trip_u8() {
        round_trip::<u8>(|x, y, z| value(x, y, z) as u8);
    }

    #[test]
    fn round_trip_u32() {
        round_trip::<u32>(|x, y, z| value(x, y, z) * 100_003);
    }

    #[test]
    fn overlap_of_large_and_small_tiles() {
        let small = VoxelBox::new([300, 0, 0], [8, 8, 8]);
        let large = VoxelBox::new([0, 0, 0], [320, 320, 320]);
        let mut o = Occupied::default();
        assert!(o.add(small));
        assert!(!o.add(large), "large over small");
        assert!(o.add(VoxelBox::new([0, 400, 0], [320, 320, 320])));
        assert!(!o.add(VoxelBox::new([10, 410, 10], [2, 2, 2])), "small over large");
        assert!(o.add(VoxelBox::new([308, 0, 0], [8, 8, 8])), "neighbours");
        assert!(!o.add(VoxelBox::new([315, 7, 7], [2, 2, 2])), "small over small");
    }

    #[test]
    fn large_tile_crosses_read_pieces_and_empty_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.rvd");
        // Every voxel is its own run: more than 64 KiB of tile data.
        let at = VoxelBox::new([0; 3], [32, 32, 16]);
        let block = tile_of(at, |x, y, z| x + 32 * (y + 32 * z));
        let mut w = DenseWriter::<u32>::create(&path, Dims::new(32, 32, 16)).unwrap();
        w.write_tile(at, &block).unwrap();
        w.finish().unwrap();
        let mut r = DenseReader::<u32>::open(&path).unwrap();
        assert_eq!(r.read_box(at).unwrap(), block);

        DenseWriter::<u8>::create(&path, DIMS).unwrap().finish().unwrap();
        let mut r = DenseReader::<u8>::open(&path).unwrap();
        assert_eq!(r.histogram().unwrap()[&0], DIMS.voxels() as u64);
    }

    #[test]
    fn write_errors_and_abandoned_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.rvd");
        assert!(DenseWriter::<u8>::create(&path, Dims::new(0, 1, 1)).is_err());
        assert!(DenseWriter::<u8>::create(&dir.path().join("no").join("d"), DIMS).is_err());
        let mut w = DenseWriter::<u8>::create(&path, DIMS).unwrap();
        let t = VoxelBox::new([0; 3], [4, 4, 4]);
        w.write_tile(t, &Block::new([4, 4, 4])).unwrap();
        assert!(w.write_tile(t, &Block::new([4, 4, 4])).is_err(), "same tile again");
        assert!(w.write_tile(VoxelBox::new([3, 3, 3], [4, 4, 4]), &Block::new([4, 4, 4])).is_err(), "overlap");
        assert!(w.write_tile(VoxelBox::new([4, 0, 0], [4, 4, 4]), &Block::new([4, 4, 3])).is_err(), "size");
        let short = Block { size: [4, 4, 4], data: vec![0u8; 3] };
        assert!(w.write_tile(VoxelBox::new([4, 0, 0], [4, 4, 4]), &short).is_err(), "data length");
        assert!(w.write_tile(VoxelBox::new([18, 0, 0], [4, 4, 4]), &Block::new([4, 4, 4])).is_err(), "outside");
        assert!(w.write_tile(VoxelBox::new([u32::MAX, 0, 0], [4, 4, 4]), &Block::new([4, 4, 4])).is_err());
        w.write_tile(VoxelBox::new([0; 3], [0; 3]), &Block::new([0; 3])).unwrap();
        w.write_tile(VoxelBox::new([4, 0, 0], [4, 4, 4]), &Block::new([4, 4, 4])).unwrap();
        drop(w);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn damaged_files_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.rvd");
        let mut w = DenseWriter::<u8>::create(&path, DIMS).unwrap();
        for t in VoxelBox::tiles(DIMS, [10, 13, 9]) {
            w.write_tile(t, &tile_of(t, |x, y, z| value(x, y, z) as u8)).unwrap();
        }
        w.finish().unwrap();
        let good = std::fs::read(&path).unwrap();
        let check = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            DenseReader::<u8>::open(&path).and_then(|mut r| r.verify(&CancelToken::new()))
        };
        assert!(check(&good).is_ok());
        assert!(DenseReader::<u32>::open(&path).is_err(), "wrong value type");
        assert!(DenseReader::<u8>::open(&dir.path().join("missing")).is_err());
        let n = good.len();
        for cut in [0, 7, 27, 28, 40, n / 2, n - 25, n - 8, n - 1] {
            assert!(check(&good[..cut]).is_err(), "truncated at {cut}");
        }
        let index_at = u64_at(&good, n - 24) as usize;
        for at in [0, 8, 12, 16, 28, 29, 32, index_at, index_at + 8, index_at + 32, n - 24, n - 16, n - 1] {
            let mut b = good.clone();
            b[at] ^= 0x41;
            assert!(check(&b).is_err(), "changed byte {at}");
        }
        // Huge numbers in the footer and the tile count.
        let mut b = good.clone();
        b[n - 24..n - 16].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(check(&b).is_err());
        let mut b = good.clone();
        b[index_at..index_at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(check(&b).is_err());
    }
}
