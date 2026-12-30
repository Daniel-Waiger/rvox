//! Make two small scans of hollow objects whose shells look the same and differ only in what is
//! inside: a bright core or a dark one. For the second pass of "Use the neighbours" and its tour,
//! `docs/dev/tours/analysis-second-pass.tour`. No window and no GPU.
//!
//! ```sh
//! cargo run --release -p rvox-app --example make_shells_scan -- <folder>
//! ```
//!
//! With `hairs` behind the folder it writes one scan `<folder>/hairs_01` in place of them: rows of thin
//! hairs with gaps, for the tour `docs/dev/tours/analysis-check-changed.tour`.
//!
//! It writes `<folder>/shells_01` and `<folder>/shells_02`: 240 x 240 x 80 voxels, PNG slices and a
//! small log with the voxel size of 5 um. It prints where the objects are on slice 20, to write a
//! tour. The numbers are the same on every run.

#[path = "../../rvox-train/examples/common/mod.rs"]
mod synthetic;

use anyhow::Context;
use rvox_core::{Dims, Volume};
use std::path::{Path, PathBuf};

const SIZE: Dims = Dims { x: 240, y: 240, z: 80 };

/// The slices and the log of a scan.
fn write(scan: &Path, volume: &Volume) -> anyhow::Result<()> {
    std::fs::create_dir_all(scan).with_context(|| format!("make {}", scan.display()))?;
    let data = volume.as_u8().context("8 bit")?;
    for (z, slice) in data.chunks(SIZE.slice_len()).enumerate() {
        let picture = image::GrayImage::from_raw(SIZE.x, SIZE.y, slice.to_vec()).context("slice size")?;
        picture.save(scan.join(format!("slice_{z:04}.png"))).with_context(|| format!("write slice {z}"))?;
    }
    std::fs::write(scan.join("slice_rec.log"), "[Reconstruction]\r\nPixel Size (um)=5\r\n").context("write the log")
}

fn main() -> anyhow::Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).context("give a folder")?);
    if std::env::args().nth(2).as_deref() == Some("hairs") {
        return write(&folder.join("hairs_01"), &synthetic::hairs(SIZE, 20).0);
    }
    for seed in 0..2 {
        let scan = folder.join(format!("shells_{:02}", seed + 1));
        write(&scan, &synthetic::shells(SIZE, 20, seed).0)?;
        for y in 0..SIZE.y / synthetic::SHELL_CELL {
            for x in 0..SIZE.x / synthetic::SHELL_CELL {
                let (m, bright) = synthetic::shell_object([x, y, 0], seed);
                println!("{} {:.0} {:.0} {:.0} {}", scan.display(), m[0], m[1], m[2], if bright { "bright" } else { "dark" });
            }
        }
    }
    Ok(())
}
