use crate::volume::VoxelType;
use serde::{Deserialize, Serialize};

/// Intensity histogram: one bin per raw value (256 bins for `U8`,
/// 65536 for `U16`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Histogram {
    pub voxel: VoxelType,
    pub bins: Vec<u64>,
}

impl Histogram {
    pub fn new(voxel: VoxelType) -> Self {
        Self { voxel, bins: vec![0; voxel.max_value() as usize + 1] }
    }
    pub fn total(&self) -> u64 {
        self.bins.iter().sum()
    }
    /// Add another histogram of the same voxel type bin by bin.
    pub fn merge(&mut self, other: &Histogram) {
        assert_eq!(self.voxel, other.voxel, "histogram voxel types differ");
        for (a, b) in self.bins.iter_mut().zip(&other.bins) {
            *a += *b;
        }
    }
    /// Sum neighbouring bins down to `n` bins (for display). `n` must divide
    /// the bin count, otherwise the nearest smaller power of two is used.
    pub fn rebinned(&self, n: usize) -> Vec<u64> {
        let len = self.bins.len();
        let mut n = n.clamp(1, len);
        while !len.is_multiple_of(n) {
            n -= 1;
        }
        let k = len / n;
        self.bins.chunks(k).map(|c| c.iter().sum()).collect()
    }
}
