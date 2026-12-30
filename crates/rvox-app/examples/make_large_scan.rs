//! Make a scan with many voxels that is small on the disk: PNG slices of a cylinder with even grey
//! values. For the tour `docs/dev/tours/load-limits.tour` and for tries with large loads. No
//! window and no GPU.
//!
//! ```sh
//! cargo run --release -p rvox-app --example make_large_scan -- <folder> [width height slices]
//! ```
//!
//! Without numbers: 3712 x 3712 x 2511 voxels, 34.6 billion bytes when loaded, some 100 MB of
//! files. All slices of one kind are the same, so only four of them are packed.

use anyhow::Context;
use image::{ExtendedColorType, ImageEncoder};
use std::path::PathBuf;

fn slice(w: u32, h: u32, kind: u32) -> Vec<u8> {
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let r = cx.min(cy) * 0.9;
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / r;
            match kind {
                _ if d > 1.0 => 12,
                0 => 90,
                1 if d < 0.8 => 90,
                2 if d < 0.4 => 200,
                3 if (0.45..0.7).contains(&d) => 30,
                _ => 140,
            }
        })
        .collect()
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().context("give a folder")?);
    let sizes: Vec<u32> = args.map(|a| a.parse().context("a size is a whole number")).collect::<Result<_, _>>()?;
    let [w, h, n] = sizes.as_slice().try_into().unwrap_or([3712, 3712, 2511]);
    std::fs::create_dir_all(&folder)?;
    let packed: Vec<Vec<u8>> = (0..4)
        .map(|kind| {
            let mut out = Vec::new();
            image::codecs::png::PngEncoder::new(&mut out).write_image(&slice(w, h, kind), w, h, ExtendedColorType::L8)?;
            Ok::<_, image::ImageError>(out)
        })
        .collect::<Result<_, _>>()?;
    for z in 0..n {
        let kind = if z < n / 20 || z >= n - n / 20 { 0 } else { 1 + (z / (n / 12).max(1)) % 3 };
        std::fs::write(folder.join(format!("large_{z:05}.png")), &packed[kind as usize])?;
    }
    std::fs::write(folder.join("large_rec.log"), "[Reconstruction]\r\nPixel Size (um)=3\r\n")?;
    println!("{w} x {h} x {n} voxels in {}", folder.display());
    Ok(())
}
