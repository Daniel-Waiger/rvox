//! Makes a small copy of a scan under a new name: for tutorials, tests and bug reports.
//!
//! ```text
//! cargo run --release -p rvox-app --example reduce_scan -- <scan> <out> [options]
//!   <scan>          folder of slices, a slice file in it, or a volume file (read only)
//!   <out>           new folder (BMP slices and a short log), or a new file *.nrrd
//!   --step N        load each N-th voxel step as the program does it (default 1)
//!   --average M     then average blocks of M x M x M voxels (default 1)
//!   --crop X0,X1,Y0,Y1,Z0,Z1   keep this box, in voxels of the copy (after --step and --average)
//!   --grey LO,HI    stretch the grey values LO..HI of the scan to 0..255 (default: whole range)
//!   --threads N     reader threads (default 1: gentle to the disk)
//!   --use-cache     read the volume from the cache of the program when it is there
//! ```
//!
//! The copy holds the voxels and the voxel size (multiplied by step and average), and nothing
//! else of the scan: no scan name, no folder, no date, no person, no scanner settings. Its name
//! is the name of `<out>`. The program reads the scan one time and writes nothing next to it and
//! nothing into the cache. The copy is always 8-bit.
//!
//! Scans that go into one analysis project need one grey scale. When the reconstructions used
//! different limits, give each scan the `--grey` pair that stands for the same material values.

use anyhow::{Context, Result, bail, ensure};
use rvox_core::{CancelToken, Decimation, Dims, LoadOptions, Progress, Volume};
use std::path::{Path, PathBuf};

/// What to do with one scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Reduce {
    pub scan: PathBuf,
    pub out: PathBuf,
    pub step: u32,
    pub average: u32,
    pub crop: Option<[u32; 6]>,
    pub grey: Option<[f64; 2]>,
    pub threads: usize,
    pub use_cache: bool,
}

const USAGE: &str = "usage: reduce_scan <scan> <out folder or .nrrd> [--step N] [--average M] [--crop X0,X1,Y0,Y1,Z0,Z1] [--grey LO,HI] [--threads N] [--use-cache]";

/// Read the command line (without the program name).
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Reduce> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut r = Reduce { scan: PathBuf::new(), out: PathBuf::new(), step: 1, average: 1, crop: None, grey: None, threads: 1, use_cache: false };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--step" => r.step = value()?.parse()?,
            "--average" => r.average = value()?.parse()?,
            "--threads" => r.threads = value()?.parse()?,
            "--crop" => r.crop = Some(numbers::<u32, 6>(&value()?)?),
            "--grey" => r.grey = Some(numbers::<f64, 2>(&value()?)?),
            "--use-cache" => r.use_cache = true,
            _ if a.starts_with("--") => bail!("unknown option {a}\n{USAGE}"),
            _ => paths.push(a.into()),
        }
    }
    let [scan, out] = <[PathBuf; 2]>::try_from(paths).map_err(|_| anyhow::anyhow!(USAGE))?;
    ensure!(r.step >= 1 && r.average >= 1 && r.threads >= 1, "--step, --average and --threads are 1 or more");
    Ok(Reduce { scan, out, ..r })
}

fn numbers<T: std::str::FromStr, const N: usize>(text: &str) -> Result<[T; N]> {
    let v: Vec<T> = text.split(',').map(|t| t.trim().parse::<T>().ok()).collect::<Option<_>>().with_context(|| format!("{text:?} is not a list of numbers"))?;
    <[T; N]>::try_from(v).map_err(|_| anyhow::anyhow!("{text:?} must have {N} numbers"))
}

/// Make the copy. Returns its volume (as it is on the disk).
pub fn run(r: &Reduce) -> Result<Volume> {
    let name = r.out.file_stem().context("the output needs a name")?.to_string_lossy().into_owned();
    let nrrd = r.out.extension().is_some_and(|e| e.eq_ignore_ascii_case("nrrd"));
    ensure!(!r.out.exists(), "{} exists already", r.out.display());
    let source = load(r)?;
    let copy = reduce(&source, r.average, r.crop, r.grey)?;
    drop(source);
    if nrrd {
        rvox_formats::write_nrrd(&r.out, &copy)?;
    } else {
        std::fs::create_dir_all(&r.out)?;
        rvox_formats::write_bmp_stack(&r.out, &format!("{name}_rec"), &copy, &CancelToken::new(), &Progress::default())?;
        // The least that gives the loader the voxel size.
        std::fs::write(r.out.join(format!("{name}_rec.log")), format!("[Reconstruction]\nPixel Size (um)={:.6}\n", copy.spacing_um()[0]))?;
    }
    Ok(copy)
}

fn load(r: &Reduce) -> Result<Volume> {
    let opts = LoadOptions { decimation: Decimation::Fixed(r.step), preview: false, threads: r.threads, use_cache: false, max_dim: u32::MAX, ..Default::default() };
    if r.use_cache && r.scan.is_dir() {
        let stack = rvox_dataset::open_stack(&r.scan)?;
        let dir = rvox_cache::Cache::default_dir().context("no cache folder")?;
        let cache = rvox_cache::Cache::new(dir, u64::MAX)?;
        if let Some(hit) = cache.lookup(&rvox_cache::CacheKey::for_stack(&stack, &opts, r.step)?)? {
            println!("read from the cache");
            return Ok(hit.volume);
        }
    }
    let loaded = rvox_loader::load_blocking(&rvox_loader::LoadSource::Path(r.scan.clone()), &opts, None, &CancelToken::new(), &Progress::default(), &mut |_, _| {})?;
    Ok(loaded.volume)
}

/// Average blocks, crop, stretch the grey values: one pass, rounded one time at the end.
pub fn reduce(v: &Volume, average: u32, crop: Option<[u32; 6]>, grey: Option<[f64; 2]>) -> Result<Volume> {
    let (src, m) = (v.dims(), average.max(1));
    let small = src.decimated(m);
    let [x0, x1, y0, y1, z0, z1] = crop.unwrap_or([0, small.x, 0, small.y, 0, small.z]);
    ensure!(x0 < x1 && x1 <= small.x && y0 < y1 && y1 <= small.y && z0 < z1 && z1 <= small.z, "the crop is not inside {} x {} x {} voxels", small.x, small.y, small.z);
    let full = if v.as_u8().is_some() { 255.0 } else { 65535.0 };
    let [lo, hi] = grey.unwrap_or([0.0, full]);
    ensure!(lo < hi, "--grey: the first value must be smaller than the second");
    let out = Dims::new(x1 - x0, y1 - y0, z1 - z0);
    let mut data = Vec::with_capacity(out.voxels());
    let (mut sum, mut count) = (vec![0u64; out.slice_len()], vec![0u32; out.slice_len()]);
    for z in z0..z1 {
        sum.fill(0);
        count.fill(0);
        for sz in z * m..((z + 1) * m).min(src.z) {
            for sy in y0 * m..(y1 * m).min(src.y) {
                let row = (sy / m - y0) as usize * out.x as usize;
                for sx in x0 * m..(x1 * m).min(src.x) {
                    let i = row + (sx / m - x0) as usize;
                    sum[i] += v.get(sx, sy, sz) as u64;
                    count[i] += 1;
                }
            }
        }
        data.extend(sum.iter().zip(&count).map(|(&s, &n)| (((s as f64 / n as f64) - lo) / (hi - lo) * 255.0).round().clamp(0.0, 255.0) as u8));
    }
    Ok(Volume::from_u8(out, v.spacing_um().map(|s| s * m as f64), data)?)
}

/// The smallest facts to check the copy by eye.
fn describe(v: &Volume, out: &Path) -> String {
    let d = v.dims();
    format!("{}: {} x {} x {} voxels, {:.3} um, {} MB", out.display(), d.x, d.y, d.z, v.spacing_um()[0], v.byte_len() / 1_000_000)
}

#[allow(dead_code)] // the test includes this file as a module
fn main() -> Result<()> {
    let r = parse(std::env::args().skip(1))?;
    println!("{}", describe(&run(&r)?, &r.out));
    Ok(())
}
