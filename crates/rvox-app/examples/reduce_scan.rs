//! Makes a small copy of a scan under a new name: for tutorials, tests and bug reports.
//!
//! ```text
//! cargo run --release -p rvox-app --example reduce_scan -- <scan> <out> [options]
//!   <scan>          folder of slices, a slice file in it, or a volume file (read only)
//!   <out>           new folder (BMP slices and a short log), or a new file *.nrrd
//!   --step N        load each N-th voxel step as the program does it (default 1)
//!   --average M     then average blocks of M x M x M voxels (default 1)
//!   --crop X0,X1,Y0,Y1,Z0,Z1   keep this box, in voxels of the copy (after --step and --average);
//!                   of a folder only the slices of the box are read. With --step 1 and
//!                   --average 1 (the start values) the copy has the full resolution.
//!   --grey LO,HI    stretch the grey values LO..HI of the scan to 0..255 (default: whole range)
//!   --spheres N,DIAMETER_UM,GREY   add N bright test spheres on the surface of the specimen, so
//!                   that a count has a known right answer (every sixth one touches another)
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
//!
//! A copy with test spheres is not the scan any more. Say so wherever it is shown, and give it a
//! name that says it.

use anyhow::{Context, Result, bail, ensure};
use rvox_core::{CancelToken, Decimation, Dims, LoadOptions, Progress, Roi, Volume};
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
    pub spheres: Option<[f64; 3]>,
    pub threads: usize,
    pub use_cache: bool,
}

const USAGE: &str = "usage: reduce_scan <scan> <out folder or .nrrd> [--step N] [--average M] [--crop X0,X1,Y0,Y1,Z0,Z1] [--grey LO,HI] [--spheres N,DIAMETER_UM,GREY] [--threads N] [--use-cache]";

/// Read the command line (without the program name).
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Reduce> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut r = Reduce { scan: PathBuf::new(), out: PathBuf::new(), step: 1, average: 1, crop: None, grey: None, spheres: None, threads: 1, use_cache: false };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--step" => r.step = value()?.parse()?,
            "--average" => r.average = value()?.parse()?,
            "--threads" => r.threads = value()?.parse()?,
            "--crop" => r.crop = Some(numbers::<u32, 6>(&value()?)?),
            "--grey" => r.grey = Some(numbers::<f64, 2>(&value()?)?),
            "--spheres" => r.spheres = Some(numbers::<f64, 3>(&value()?)?),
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
    // Of a folder of slices only the box of the crop is read, so that a small region can be cut
    // out of a scan that does not fit in memory.
    let read_box = r.crop.filter(|_| !r.use_cache && !rvox_formats::is_volume_file(&r.scan));
    let source = load(r, read_box)?;
    let mut copy = reduce(&source, r.average, r.crop.filter(|_| read_box.is_none()), r.grey)?;
    drop(source);
    if let Some([n, diameter_um, grey]) = r.spheres {
        copy = add_spheres(&copy, n as usize, diameter_um, grey)?.0;
    }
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

fn load(r: &Reduce, read_box: Option<[u32; 6]>) -> Result<Volume> {
    // The crop is in voxels of the copy: one of them is step x average voxels of the scan.
    let m = r.step * r.average;
    let roi = read_box.map(|c| c.map(|v| v.saturating_mul(m))).map(|[x0, x1, y0, y1, z0, z1]| Roi { x0, y0, z0, x1, y1, z1 });
    let opts = LoadOptions { roi, decimation: Decimation::Fixed(r.step), preview: false, threads: r.threads, use_cache: false, max_dim: u32::MAX, ..Default::default() };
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
    if let Some([x0, x1, y0, y1, z0, z1]) = read_box {
        let (have, want) = (loaded.volume.dims().decimated(r.average), [x1.saturating_sub(x0), y1.saturating_sub(y0), z1.saturating_sub(z0)]);
        ensure!(have.as_array() == want, "the crop is not inside the scan");
    }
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

/// Grey value (0..255) above which a voxel, averaged with its neighbours, is specimen.
const SPECIMEN_ABOVE: f64 = 45.0;

/// Put `n` spheres on the surface of the specimen of an 8-bit volume. Returns the new volume and
/// the centres in voxels. The places look random but are the same on every run.
///
/// Each sphere sinks into the specimen with 10 to 30 percent of its volume. Every sixth sphere
/// touches the one before it; all others keep a gap. The edge is blurred over one voxel and the
/// grey value has noise, as in a scan.
pub fn add_spheres(v: &Volume, n: usize, diameter_um: f64, grey: f64) -> Result<(Volume, Vec<[f64; 3]>)> {
    let d = v.dims();
    let r = diameter_um / v.spacing_um()[0] / 2.0;
    ensure!(r >= 1.0 && d.as_array().iter().all(|&a| f64::from(a) > 4.0 * r + 4.0), "spheres of {diameter_um} um do not fit this volume");
    let mut data = v.as_u8().context("test spheres need an 8-bit copy")?.to_vec();
    // Share of a sphere at `c` that lies in the specimen, from about 500 points inside it.
    let inside = |c: [f64; 3]| {
        let (mut hits, mut all) = (0u32, 0u32);
        for i in 0..1000 {
            let p: [f64; 3] = std::array::from_fn(|a| (i / 10usize.pow(a as u32) % 10) as f64 / 4.5 - 1.0);
            if p.iter().map(|x| x * x).sum::<f64>() <= 1.0 {
                let q: [u32; 3] = std::array::from_fn(|a| (c[a] + p[a] * r) as u32);
                let near = (0..8u32).map(|k| f64::from(v.get(q[0] + (k & 1), q[1] + (k >> 1 & 1), q[2] + (k >> 2)))).sum::<f64>() / 8.0;
                all += 1;
                hits += u32::from(near > SPECIMEN_ABOVE);
            }
        }
        f64::from(hits) / f64::from(all)
    };
    let distance = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
    let mut seed = 1u64;
    // splitmix64, as a number from 0 to 1.
    let mut random = || {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut centres: Vec<[f64; 3]> = Vec::new();
    let mut tries = 0;
    while centres.len() < n {
        tries += 1;
        ensure!(tries < 5_000_000, "only {} of {n} spheres found a place on the specimen", centres.len());
        let i = centres.len();
        let c: [f64; 3] = if i % 6 == 5 {
            let step: [f64; 3] = std::array::from_fn(|_| random() - 0.5);
            let len = step.iter().map(|s| s * s).sum::<f64>().sqrt().max(1e-6);
            std::array::from_fn(|a| centres[i - 1][a] + step[a] / len * 1.9 * r)
        } else {
            std::array::from_fn(|a| r + 2.0 + random() * (f64::from(d.as_array()[a]) - 2.0 * r - 5.0))
        };
        let in_volume = (0..3).all(|a| c[a] > r + 1.0 && c[a] < f64::from(d.as_array()[a]) - r - 2.0);
        let gap = |j: usize| if i % 6 == 5 && j == i - 1 { 0.0 } else { 3.0 * r };
        if in_volume && centres.iter().enumerate().all(|(j, &o)| distance(c, o) >= gap(j)) && (0.1..0.3).contains(&inside(c)) {
            centres.push(c);
        }
    }
    for &c in &centres {
        let range = |a: usize| (c[a] - r - 1.0) as u32..=(c[a] + r + 1.0) as u32;
        for z in range(2) {
            for y in range(1) {
                for x in range(0) {
                    let cover = (r + 0.5 - distance(c, [f64::from(x), f64::from(y), f64::from(z)])).clamp(0.0, 1.0);
                    if cover > 0.0 {
                        let voxel = &mut data[d.index(x, y, z)];
                        let new = grey + (random() - 0.5) * 40.0;
                        *voxel = (f64::from(*voxel) * (1.0 - cover) + new * cover).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
    Ok((Volume::from_u8(d, v.spacing_um(), data)?, centres))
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
