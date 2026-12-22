//! Load benchmark.
//!
//! ```text
//! bench_load --generate <dir> <nx> <ny> <nz> [bmp|tif16]
//! bench_load <dir> [--threads N] [--step N] [--no-preview] [--no-cache] [--best] [--sparse]
//! ```
//! The second form loads twice: a cold run (cache miss, writes the cache
//! unless `--no-cache`) and, with the cache enabled, a second run that hits it.
//! Note: files just written by `--generate` sit in the OS page cache, so the
//! numbers measure decode + memory bandwidth + threading, not disk speed.

use rayon::prelude::*;
use rvox_core::{CancelToken, Decimation, Dims, LoadOptions, LoadQuality, Progress, Volume, phantom};
use rvox_loader::{LoadSource, load_blocking};
use std::path::PathBuf;
use std::time::Instant;

fn generate(dir: &str, nx: u32, ny: u32, nz: u32, kind: &str) -> Result<(), String> {
    let dims = Dims::new(nx, ny, nz);
    let t = Instant::now();
    let mut data = vec![0u8; dims.voxels()];
    let (sx, sy) = (nx as usize, ny as usize);
    data.par_chunks_mut(sx * sy).enumerate().for_each(|(z, sl)| {
        let w = (z as f32 + 0.5) / nz as f32;
        for (y, row) in sl.chunks_mut(sx).enumerate() {
            let v = (y as f32 + 0.5) / ny as f32;
            for (x, o) in row.iter_mut().enumerate() {
                *o = phantom::value((x as f32 + 0.5) / nx as f32, v, w);
            }
        }
    });
    println!("phantom computed in {:.2?}", t.elapsed());
    let (cancel, progress) = (CancelToken::new(), Progress::default());
    let dir = PathBuf::from(dir);
    let t = Instant::now();
    let vol = if kind == "tif16" {
        let d16: Vec<u16> = data.par_iter().map(|&v| v as u16 * 257).collect();
        Volume::from_u16(dims, [10.0; 3], d16)
    } else {
        Volume::from_u8(dims, [10.0; 3], data)
    }
    .map_err(|e| e.to_string())?;
    let files = if kind == "tif16" {
        rvox_formats::write_tiff_stack(&dir, "bench_rec", &vol, &cancel, &progress)
    } else {
        rvox_formats::write_bmp_stack(&dir, "bench_rec", &vol, &cancel, &progress)
    }
    .map_err(|e| e.to_string())?;
    // A minimal SkyScan log so the voxel size is known.
    let _ = std::fs::write(dir.join("bench_rec.log"), "[Acquisition]\nImage Pixel Size (um)=10.0\n");
    println!("wrote {} files ({:.1} MB) in {:.2?}", files.len(), vol.byte_len() as f64 / 1e6, t.elapsed());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--generate") {
        if args.len() < 5 {
            eprintln!("usage: bench_load --generate <dir> <nx> <ny> <nz> [bmp|tif16]");
            std::process::exit(2);
        }
        let n = |i: usize| args[i].parse::<u32>().expect("number");
        let kind = args.get(5).map(String::as_str).unwrap_or("bmp");
        if let Err(e) = generate(&args[1], n(2), n(3), n(4), kind) {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }
    let Some(dir) = args.first() else {
        eprintln!("usage: bench_load <dir> [--threads N] [--step N] [--no-preview] [--no-cache] [--best]");
        std::process::exit(2);
    };
    let mut opts = LoadOptions { use_cache: true, ..Default::default() };
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--threads" => {
                i += 1;
                opts.threads = args[i].parse().expect("threads");
            }
            "--step" => {
                i += 1;
                opts.decimation = Decimation::Fixed(args[i].parse().expect("step"));
            }
            "--no-preview" => opts.preview = false,
            "--no-cache" => opts.use_cache = false,
            "--best" => opts.quality = LoadQuality::Best,
            other => {
                eprintln!("unknown option {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let cache_dir = std::env::temp_dir().join("rvox-bench-cache");
    let _ = std::fs::remove_dir_all(&cache_dir);
    let cache = rvox_cache::Cache::new(cache_dir.clone(), 64 << 30).expect("cache dir");
    let source = LoadSource::Path(PathBuf::from(dir));
    let runs = if opts.use_cache { 2 } else { 1 };
    for run in 0..runs {
        let (cancel, progress) = (CancelToken::new(), Progress::default());
        let t = Instant::now();
        let mut t_prev = None;
        let res = load_blocking(&source, &opts, Some(&cache), &cancel, &progress, &mut |v, _| {
            t_prev = Some(t.elapsed());
            println!("  preview {:?} after {:.1?}", v.dims(), t.elapsed());
        });
        let total = t.elapsed();
        match res {
            Ok(l) => {
                let s = &l.stats;
                let vox = l.volume.dims().voxels() as f64;
                println!(
                    "run {}: {} dims {:?} step {} threads {} | preview {} | loaded in {:.3?} (incl. cache write {:.3?}) | {:.0} MB/s source | {:.2} Gvox/s | from_cache={}",
                    run + 1,
                    l.info.name,
                    l.volume.dims(),
                    s.step,
                    s.threads,
                    t_prev.map(|d| format!("{d:.2?}")).unwrap_or_else(|| "none".into()),
                    s.elapsed,
                    total,
                    s.mb_per_s,
                    vox / 1e9 / s.elapsed.as_secs_f64().max(1e-9),
                    s.from_cache
                );
            }
            Err(e) => {
                eprintln!("load failed: {e}");
                std::process::exit(1);
            }
        }
    }
    let _ = std::fs::remove_dir_all(cache_dir);
}
