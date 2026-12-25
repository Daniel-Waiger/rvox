//! The whole scan into a label file.

use crate::predictor::Predictor;
use rvox_core::{CancelToken, Progress, Result, Volume, VoxelBox};
use rvox_labels::DenseWriter;
use std::path::Path;
use std::time::Instant;

/// What [`classify_volume`] did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeRun {
    /// Number of tiles written.
    pub tiles: u32,
    /// True when every tile was computed on the graphics card.
    pub used_gpu: bool,
    /// Time taken in seconds.
    pub seconds: f32,
}

/// The whole volume, tile by tile, into a label file (`DenseWriter<u8>`), with progress.
///
/// Only one tile is in memory at a time. The file gets its name when all tiles are done:
/// after a cancel or an error, `out` is as it was before. The folder of `out` must exist.
/// The progress counts tiles.
pub fn classify_volume(
    p: &Predictor,
    volume: &Volume,
    out: &Path,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<VolumeRun> {
    let start = Instant::now();
    cancel.check()?;
    // Cubes of this side, x fastest, then y, then z: the volume is done slab by slab.
    let tiles = VoxelBox::tiles(volume.dims(), [p.run_side(); 3]);
    if let Some(progress) = progress {
        progress.set_done(0);
        progress.set_total(tiles.len() as u64);
    }
    let mut writer = DenseWriter::<u8>::create(out, volume.dims())?;
    let mut used_gpu = true;
    for &tile in &tiles {
        // The uncertainty is not stored, so the graphics card need not send it back.
        let prediction = p.run(volume, tile, cancel, false)?;
        used_gpu &= prediction.used_gpu;
        writer.write_tile(tile, &prediction.labels)?;
        if let Some(progress) = progress {
            progress.add(1);
        }
    }
    cancel.check()?;
    writer.finish()?;
    Ok(VolumeRun { tiles: tiles.len() as u32, used_gpu, seconds: start.elapsed().as_secs_f32() })
}
