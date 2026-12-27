//! The whole scan into a label file.

use crate::predictor::Predictor;
use crate::scan::{ScanRequest, ScanRun, classify_scan};
use rvox_core::{CancelToken, Error, Progress, Result, Volume, VoxelBox};
use std::path::{Path, PathBuf};

/// The whole volume into a label file (`DenseWriter<u8>`), with progress: the run of the count
/// and of "Run on all". See [`classify_scan`] for how it runs.
///
/// The file is complete or not there: after a cancel or an error, `out` is as it was before.
/// The folder of `out` must exist. The progress counts tiles.
pub fn classify_volume(
    p: &Predictor,
    volume: &Volume,
    out: &Path,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Result<ScanRun> {
    cancel.check()?;
    // `classify_scan` keeps the part of a cancelled run, so it writes under another name.
    let part = Part(PathBuf::from(format!("{}.part", out.display())));
    let request = ScanRequest { volume, region: VoxelBox::of_dims(volume.dims()), file: Some(&part.0), show: None, focus: None };
    let run = classify_scan(p, request, cancel, progress)?;
    cancel.check()?;
    if !run.complete {
        return Err(Error::Cancelled);
    }
    std::fs::rename(&part.0, out).map_err(|e| Error::io(out, e))?;
    Ok(run)
}

/// An unfinished file: deleted when it is still there at the end.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
