use crate::dataset::Roi;
use crate::volume::Dims;
use serde::{Deserialize, Serialize};

/// How much to shrink the data while loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decimation {
    /// Smallest step (1, 2, 3, ...) that satisfies `max_bytes` and `max_dim`.
    Auto,
    /// Fixed step on every axis (1 = full resolution).
    Fixed(u32),
}

/// Speed / quality trade-off when decimating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadQuality {
    /// Box-average in x/y, read only every `step`-th slice file (fastest).
    Fast,
    /// Box-average on all three axes (reads every file).
    Best,
}

/// Options controlling how a dataset is loaded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadOptions {
    pub decimation: Decimation,
    pub quality: LoadQuality,
    /// Memory budget for the loaded volume in bytes (used by `Decimation::Auto`).
    pub max_bytes: u64,
    /// Largest allowed dimension in voxels (GPU 3-D texture limit).
    pub max_dim: u32,
    /// Optional region of interest in source voxel coordinates.
    pub roi: Option<Roi>,
    /// Emit a coarse preview volume first, so the user sees data immediately.
    pub preview: bool,
    /// Longest edge of the preview volume in voxels.
    pub preview_max_dim: u32,
    /// Read from / write to the on-disk volume cache.
    pub use_cache: bool,
    /// Worker threads for reading + decoding (0 = choose automatically).
    pub threads: usize,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            decimation: Decimation::Auto,
            quality: LoadQuality::Fast,
            max_bytes: 4 << 30,
            max_dim: 2048,
            roi: None,
            preview: true,
            preview_max_dim: 192,
            use_cache: true,
            threads: 0,
        }
    }
}

impl LoadOptions {
    /// Decimation step to use for a source region of `dims` with
    /// `bytes_per_voxel`. This is THE rule; loader, cache and UI all call it.
    pub fn resolve_step(&self, dims: Dims, bytes_per_voxel: usize) -> u32 {
        match self.decimation {
            Decimation::Fixed(s) => s.max(1),
            Decimation::Auto => {
                let mut step = 1u32;
                loop {
                    let d = dims.decimated(step);
                    let bytes = d.voxels() as u64 * bytes_per_voxel as u64;
                    if (bytes <= self.max_bytes.max(1) && d.max_dim() <= self.max_dim.max(1)) || step >= 64 {
                        return step;
                    }
                    step += 1;
                }
            }
        }
    }
    /// Decimation step for the preview pass (always >= the final step).
    pub fn resolve_preview_step(&self, dims: Dims, bytes_per_voxel: usize) -> u32 {
        let final_step = self.resolve_step(dims, bytes_per_voxel);
        let want = dims.max_dim().div_ceil(self.preview_max_dim.max(1)).max(1);
        want.max(final_step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_step_respects_limits() {
        let o = LoadOptions { max_bytes: 1 << 30, max_dim: 2048, ..Default::default() };
        assert_eq!(o.resolve_step(Dims::new(1000, 1000, 1000), 1), 1);
        assert_eq!(o.resolve_step(Dims::new(4000, 4000, 2000), 1), 4);
        assert_eq!(o.resolve_step(Dims::new(2000, 2000, 2000), 1), 2);
        let f = LoadOptions { decimation: Decimation::Fixed(0), ..Default::default() };
        assert_eq!(f.resolve_step(Dims::new(10, 10, 10), 1), 1);
        assert_eq!(o.resolve_preview_step(Dims::new(1920, 1920, 960), 1), 10);
    }
}
