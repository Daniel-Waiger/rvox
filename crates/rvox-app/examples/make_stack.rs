//! Writes the built-in phantom as a BMP slice stack (plus a SkyScan-style log)
//! so the loader, the GUI and the headless commands can be tried without data.
//!
//! `cargo run -p rvox-app --example make_stack -- <folder> [size]`

use rvox_core::{CancelToken, Progress};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("usage: make_stack <folder> [size]")?);
    let n: u32 = args.next().map(|s| s.parse()).transpose()?.unwrap_or(128);
    let v = rvox_core::phantom::cube(n);
    let files = rvox_formats::write_bmp_stack(&dir, "phantom_rec", &v, &CancelToken::new(), &Progress::default())?;
    std::fs::write(dir.join("phantom_rec.log"), "[Reconstruction]\nPixel Size (um)=10.0\n[System]\nScanner=RVox phantom\n")?;
    println!("wrote {} slices of {n}x{n} to {}", files.len(), dir.display());
    Ok(())
}
