//! Volume export: raw, NRRD, MetaImage, TIFF stack, BMP stack.

use crate::raw::RawSpec;
use rayon::prelude::*;
use rvox_core::{CancelToken, Dims, Error, Progress, Result, Volume, VoxelType};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use tiff::encoder::{TiffEncoder, colortype};

fn create(path: &Path) -> Result<File> {
    File::create(path).map_err(|e| Error::io(path, e))
}

fn write_all(f: &mut File, path: &Path, bytes: &[u8]) -> Result<()> {
    for c in bytes.chunks(8 << 20) {
        f.write_all(c).map_err(|e| Error::io(path, e))?;
    }
    Ok(())
}

fn raw_spec(v: &Volume) -> RawSpec {
    RawSpec { dims: v.dims(), voxel: v.voxel_type(), big_endian: false, header_bytes: 0, spacing_um: v.spacing_um() }
}

/// Write the voxels as a headerless little-endian raw file.
pub fn write_raw(path: &Path, v: &Volume) -> Result<RawSpec> {
    let mut f = create(path)?;
    write_all(&mut f, path, v.as_bytes())?;
    Ok(raw_spec(v))
}

fn nrrd_header(ty: &str, d: Dims, s: [f64; 3]) -> String {
    format!(
        "NRRD0004\n# written by RVox\ntype: {ty}\ndimension: 3\nspace dimension: 3\nsizes: {} {} {}\n\
         space directions: ({},0,0) (0,{},0) (0,0,{})\nspace units: \"microns\" \"microns\" \"microns\"\n\
         endian: little\nencoding: raw\n\n",
        d.x, d.y, d.z, s[0], s[1], s[2]
    )
}

/// Write an attached, raw, little-endian NRRD with spacings in micrometres.
pub fn write_nrrd(path: &Path, v: &Volume) -> Result<()> {
    let ty = if v.voxel_type() == VoxelType::U8 { "uint8" } else { "uint16" };
    let mut f = create(path)?;
    f.write_all(nrrd_header(ty, v.dims(), v.spacing_um()).as_bytes()).map_err(|e| Error::io(path, e))?;
    write_all(&mut f, path, v.as_bytes())
}

/// Start an 8-bit NRRD file whose voxels the caller appends, `dims.voxels()` bytes in the order
/// x, then y, then z: for a volume that is not in memory as a whole.
pub fn create_nrrd_u8(path: &Path, dims: Dims, spacing_um: [f64; 3]) -> Result<File> {
    create_nrrd_of("uint8", path, dims, spacing_um)
}

/// [`create_nrrd_u8`] for 16-bit voxels: the caller appends them little-endian.
pub fn create_nrrd_u16(path: &Path, dims: Dims, spacing_um: [f64; 3]) -> Result<File> {
    create_nrrd_of("uint16", path, dims, spacing_um)
}

/// [`create_nrrd_u8`] for 32-bit voxels: the caller appends them little-endian.
pub fn create_nrrd_u32(path: &Path, dims: Dims, spacing_um: [f64; 3]) -> Result<File> {
    create_nrrd_of("uint32", path, dims, spacing_um)
}

fn create_nrrd_of(ty: &str, path: &Path, dims: Dims, spacing_um: [f64; 3]) -> Result<File> {
    let mut f = create(path)?;
    f.write_all(nrrd_header(ty, dims, spacing_um).as_bytes()).map_err(|e| Error::io(path, e))?;
    Ok(f)
}

/// Write one uncompressed 8-bit grey TIFF picture, `width * height` bytes row by row.
pub fn write_tiff_gray8(path: &Path, width: u32, height: u32, pixels: &[u8]) -> Result<()> {
    let w = BufWriter::new(create(path)?);
    let terr = |e: tiff::TiffError| Error::other(format!("writing {}: {e}", path.display()));
    let mut enc = TiffEncoder::new(w).map_err(terr)?;
    enc.write_image::<colortype::Gray8>(width, height, pixels).map_err(terr)
}

/// Write one uncompressed 16-bit grey TIFF picture.
pub fn write_tiff_gray16(path: &Path, width: u32, height: u32, pixels: &[u16]) -> Result<()> {
    let w = BufWriter::new(create(path)?);
    let terr = |e: tiff::TiffError| Error::other(format!("writing {}: {e}", path.display()));
    let mut enc = TiffEncoder::new(w).map_err(terr)?;
    enc.write_image::<colortype::Gray16>(width, height, pixels).map_err(terr)
}

/// Write one uncompressed 32-bit unsigned grey TIFF picture.
pub fn write_tiff_gray32(path: &Path, width: u32, height: u32, pixels: &[u32]) -> Result<()> {
    let w = BufWriter::new(create(path)?);
    let terr = |e: tiff::TiffError| Error::other(format!("writing {}: {e}", path.display()));
    let mut enc = TiffEncoder::new(w).map_err(terr)?;
    enc.write_image::<colortype::Gray32>(width, height, pixels).map_err(terr)
}

/// Write a MetaImage `.mhd` header plus `<stem>.raw` next to it (spacing in
/// millimetres). Returns the data file path.
pub fn write_mhd(path: &Path, v: &Volume) -> Result<PathBuf> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "volume".into());
    let raw_name = format!("{stem}.raw");
    let raw_path = path.with_file_name(&raw_name);
    let d = v.dims();
    let s = v.spacing_um();
    let ty = if v.voxel_type() == VoxelType::U8 { "MET_UCHAR" } else { "MET_USHORT" };
    let hdr = format!(
        "ObjectType = Image\nNDims = 3\nBinaryData = True\nBinaryDataByteOrderMSB = False\nCompressedData = False\n\
         DimSize = {} {} {}\nElementSpacing = {} {} {}\nElementType = {ty}\nElementDataFile = {raw_name}\n",
        d.x,
        d.y,
        d.z,
        s[0] / 1000.0,
        s[1] / 1000.0,
        s[2] / 1000.0
    );
    std::fs::write(path, hdr).map_err(|e| Error::io(path, e))?;
    write_raw(&raw_path, v)?;
    Ok(raw_path)
}

/// Slice `z` as raw bytes (native endian).
fn slice_bytes(v: &Volume, z: usize) -> &[u8] {
    let n = v.dims().slice_len() * v.voxel_type().bytes();
    &v.as_bytes()[z * n..(z + 1) * n]
}

fn stack_paths(dir: &Path, prefix: &str, z: u32, ext: &str) -> PathBuf {
    dir.join(format!("{prefix}{z:04}.{ext}"))
}

/// Write one uncompressed grey TIFF per z slice (`prefix0000.tif`, ...), in
/// parallel. Returns the written paths in slice order.
pub fn write_tiff_stack(dir: &Path, prefix: &str, v: &Volume, cancel: &CancelToken, progress: &Progress) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let d = v.dims();
    progress.set_total(v.byte_len() as u64);
    progress.set_done(0);
    (0..d.z)
        .into_par_iter()
        .map(|z| {
            cancel.check()?;
            let p = stack_paths(dir, prefix, z, "tif");
            let w = BufWriter::new(create(&p)?);
            let terr = |e: tiff::TiffError| Error::other(format!("writing {}: {e}", p.display()));
            let mut enc = TiffEncoder::new(w).map_err(terr)?;
            match v.voxel_type() {
                VoxelType::U8 => enc.write_image::<colortype::Gray8>(d.x, d.y, slice_bytes(v, z as usize)).map_err(terr)?,
                VoxelType::U16 => {
                    let n = d.slice_len();
                    let all = v.as_u16().ok_or_else(|| Error::other("u16 volume expected"))?;
                    enc.write_image::<colortype::Gray16>(d.x, d.y, &all[z as usize * n..(z as usize + 1) * n]).map_err(terr)?
                }
            }
            progress.add((d.slice_len() * v.voxel_type().bytes()) as u64);
            Ok(p)
        })
        .collect()
}

/// Encode an 8-bit grey image as a paletted (256 grey entries) bottom-up BMP.
pub(crate) fn encode_bmp8(w: u32, h: u32, pixels: &[u8]) -> Vec<u8> {
    let stride = (w as usize + 3) & !3;
    let data_size = stride * h as usize;
    let offset = 14 + 40 + 1024;
    let mut out = Vec::with_capacity(offset + data_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((offset + data_size) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(offset as u32).to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&256u32.to_le_bytes());
    out.extend_from_slice(&256u32.to_le_bytes());
    for i in 0..=255u8 {
        out.extend_from_slice(&[i, i, i, 0]);
    }
    for y in (0..h as usize).rev() {
        out.extend_from_slice(&pixels[y * w as usize..(y + 1) * w as usize]);
        out.resize(out.len() + (stride - w as usize), 0);
    }
    out
}

/// Write one 8-bit paletted grey BMP per z slice (`prefix0000.bmp`, ...), in
/// parallel. 16-bit volumes are rejected with `Unsupported`.
pub fn write_bmp_stack(dir: &Path, prefix: &str, v: &Volume, cancel: &CancelToken, progress: &Progress) -> Result<Vec<PathBuf>> {
    if v.voxel_type() != VoxelType::U8 {
        return Err(Error::unsupported("BMP export needs an 8-bit volume; convert to 8-bit first or use TIFF"));
    }
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let d = v.dims();
    progress.set_total(v.byte_len() as u64);
    progress.set_done(0);
    (0..d.z)
        .into_par_iter()
        .map(|z| {
            cancel.check()?;
            let p = stack_paths(dir, prefix, z, "bmp");
            let bytes = encode_bmp8(d.x, d.y, slice_bytes(v, z as usize));
            std::fs::write(&p, bytes).map_err(|e| Error::io(&p, e))?;
            progress.add(d.slice_len() as u64);
            Ok(p)
        })
        .collect()
}
