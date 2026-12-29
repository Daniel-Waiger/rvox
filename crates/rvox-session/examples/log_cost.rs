//! What one line of the run log costs: `cargo run --release -p rvox-session --example log_cost -- <folder>`.

use rvox_session::runlog::RunFile;
use std::time::Instant;

fn main() {
    let dir = std::env::args().nth(1).expect("a folder for the test file");
    let f = RunFile::create(std::path::Path::new(&dir), "rvox-run_cost.log").expect("the file");
    let line = "2026-01-01 00:00:00.000 STEP  click render.mode \"Mode\" ".repeat(2);
    for (name, keep, wait, n) in [("write", false, false, 2000), ("write, sync asked of the thread", true, false, 2000), ("write and wait for sync_data", false, true, 300)] {
        let mut times: Vec<f64> = (0..n)
            .map(|_| {
                let t = Instant::now();
                f.line(&line, keep);
                if wait {
                    f.sync();
                }
                t.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{name}: median {:.0} us, 99th percentile {:.0} us, slowest {:.0} us ({n} lines)", times[n / 2], times[n * 99 / 100], times[n - 1]);
    }
}
