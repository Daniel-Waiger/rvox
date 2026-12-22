//! Store + lookup benchmark. Usage: `cargo run -p rvox-cache --release --example bench_cache [size_mb]`
use rvox_cache::{Cache, CacheKey};
use rvox_core::{CancelToken, Dims, Histogram, Volume, phantom};
use std::time::Instant;

fn main() {
    let mb: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let n = ((mb as f64 * 1048576.0).cbrt()) as u32;
    let dims = Dims::new(n, n, n);
    // Phantom-like data: nearest-neighbour upsample of a 128^3 phantom (fast to build).
    let base = phantom::cube(128);
    let src = base.as_u8().unwrap();
    let mut data = vec![0u8; dims.voxels()];
    for z in 0..n as usize {
        let sz = z * 128 / n as usize;
        for y in 0..n as usize {
            let sy = y * 128 / n as usize;
            let row = &mut data[(z * n as usize + y) * n as usize..][..n as usize];
            for (x, o) in row.iter_mut().enumerate() {
                *o = src[(sz * 128 + sy) * 128 + x * 128 / n as usize];
            }
        }
    }
    let mut hist = Histogram::new(rvox_core::VoxelType::U8);
    data.iter().for_each(|&v| hist.bins[v as usize] += 1);
    let vol = Volume::from_u8(dims, [10.0; 3], data).unwrap();
    let mib = vol.byte_len() as f64 / 1048576.0;

    let td = tempfile::tempdir().unwrap();
    let cache = Cache::new(td.path().join("cache"), u64::MAX).unwrap();
    let key = CacheKey::from_parts(&["bench"]);
    let t = Instant::now();
    cache.store(&key, &vol, &hist, &CancelToken::new()).unwrap();
    let s = t.elapsed().as_secs_f64();
    println!("volume {n}^3 = {mib:.0} MiB; store {s:.2} s = {:.0} MiB/s", mib / s);
    for i in 0..3 {
        let t = Instant::now();
        let hit = cache.lookup(&key).unwrap().unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert!(hit.volume.is_mapped());
        println!("lookup #{i}: {ms:.2} ms");
    }
    let hit = cache.lookup(&key).unwrap().unwrap();
    let t = Instant::now();
    let sum: u64 = hit.volume.as_u8().unwrap().iter().step_by(4096).map(|&b| b as u64).sum();
    println!("touch every page (cold-ish read): {:.1} ms (checksum {sum})", t.elapsed().as_secs_f64() * 1000.0);
}
