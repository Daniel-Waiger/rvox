//! Running intensity statistics.

#[derive(Clone, Copy, Debug)]
pub(crate) struct Acc {
    pub n: u64,
    sum: u64,
    sumsq: u64,
    min: u32,
    max: u32,
}

impl Default for Acc {
    fn default() -> Self {
        Self { n: 0, sum: 0, sumsq: 0, min: u32::MAX, max: 0 }
    }
}

pub(crate) struct Summary {
    pub mean: f64,
    pub sd: f64,
    pub min: u32,
    pub max: u32,
}

impl Acc {
    #[inline]
    pub fn add(&mut self, v: u32) {
        self.n += 1;
        self.sum += v as u64;
        self.sumsq += (v as u64) * (v as u64);
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }

    /// Mean and POPULATION standard deviation (divide by n); `None` when empty.
    pub fn finish(&self) -> Option<Summary> {
        if self.n == 0 {
            return None;
        }
        let n = self.n as u128;
        let mean = self.sum as f64 / self.n as f64;
        // exact integer variance numerator: n*sumsq - sum^2
        let num = n * self.sumsq as u128 - (self.sum as u128) * (self.sum as u128);
        let var = num as f64 / (n * n) as f64;
        Some(Summary { mean, sd: var.max(0.0).sqrt(), min: self.min, max: self.max })
    }
}
