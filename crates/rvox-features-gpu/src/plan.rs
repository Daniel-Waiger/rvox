//! Everything that can be decided without a GPU: filter weights, the list of compute
//! passes for a feature set, the buffer sizes and the tile-size limit.
//!
//! All functions here are pure, so they are tested on machines without a graphics card.

use rvox_core::{Error, FeatureKind, FeatureSet, Neighbourhood, Result, gaussian_radius};

/// Largest accepted `sigma_vox`, the same as in the CPU crate. Real tiles hit the buffer
/// limits of the device long before this value.
pub(crate) const MAX_SIGMA: f32 = 10_000.0;

/// Side of the square workgroup of every compute shader (`@workgroup_size(8, 8, 1)`).
pub(crate) const WORKGROUP_XY: u32 = 8;

/// Weights of the Gaussian filter `G(sigma)`, for offsets `-r ..= r` with `r = ceil(3 sigma)`.
///
/// Formula: `w(i) = exp(-i*i / (2 sigma^2))`, then every weight is divided by the sum of all
/// weights. `i` is the distance in voxels from the centre voxel, `sigma` is the width of the
/// bell curve in voxels. It is used to smooth away noise: each voxel becomes a weighted mean
/// of its neighbours, near ones counting more. Dividing by the sum keeps the grey level: a
/// flat area stays at the same value.
///
/// Example, `sigma = 1`: `r = 3`, raw weights for `i = 0, 1, 2, 3` are
/// `1, 0.607, 0.135, 0.011`; their sum over `-3..=3` is `2.506`, so the centre weight is
/// `1 / 2.506 = 0.399`.
pub(crate) fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let r = gaussian_radius(sigma) as i64;
    let s = sigma as f64;
    let raw: Vec<f64> = (-r..=r)
        .map(|i| {
            // exp(-i^2 / (2 sigma^2)): 1 at the centre, smaller further away.
            let d = i as f64;
            (-(d * d) / (2.0 * s * s)).exp()
        })
        .collect();
    let sum: f64 = raw.iter().sum();
    // Divide by the sum so that the weights add up to 1.
    raw.iter().map(|w| (w / sum) as f32).collect()
}

/// A storage buffer used by a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    /// The float input block: uploaded as it is, or filled by the unpack pass before the
    /// passes of the plan. The passes of the plan only read it.
    Input,
    /// Work buffers of the size of the input block.
    A,
    B,
    C,
    /// The blurred structure-tensor components, core voxels only.
    Tensor,
    /// The result: `channels * core voxels`.
    Output,
}

/// The shader entry point of a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    /// One axis of the Gaussian filter.
    Blur,
    /// Copy the core region (smoothed feature, or one tensor component).
    CopyCore,
    Gradient,
    Laplacian,
    Hessian,
    /// Product of two first derivatives, over the whole block.
    Product,
    /// Eigenvalues of the blurred structure tensor.
    TensorEigen,
    /// Raw 8-bit or 16-bit values to the float input block. It fills [`Slot::Input`] before
    /// the passes of a plan run, so it is in no pass list.
    Unpack,
}

impl Entry {
    pub(crate) const ALL: [Entry; 8] = [
        Entry::Blur,
        Entry::CopyCore,
        Entry::Gradient,
        Entry::Laplacian,
        Entry::Hessian,
        Entry::Product,
        Entry::TensorEigen,
        Entry::Unpack,
    ];

    /// Name of the function in the WGSL source.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Entry::Blur => "blur",
            Entry::CopyCore => "copy_core",
            Entry::Gradient => "gradient",
            Entry::Laplacian => "laplacian",
            Entry::Hessian => "hessian",
            Entry::Product => "product",
            Entry::TensorEigen => "tensor_eigen",
            Entry::Unpack => "unpack",
        }
    }

    /// True when the pass runs over the whole input block, false when over the core only.
    pub(crate) fn whole_block(self) -> bool {
        matches!(self, Entry::Blur | Entry::Product | Entry::Unpack)
    }
}

/// One compute pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pass {
    pub entry: Entry,
    pub src: Slot,
    pub dst: Slot,
    /// Blur: filter axis (0 = x, 1 = y, 2 = z).
    pub axis: u32,
    /// Blur: width of the Gaussian. Other entries: 0.
    pub sigma: f32,
    /// Laplacian and Hessian: the factor `sigma^2`. Other entries: 1.
    pub scale: f32,
    /// First element of `dst` that receives the result (core passes).
    pub out_offset: u32,
    /// Product: the two derivative directions (0 = x, 1 = y, 2 = z).
    pub pair: [u32; 2],
}

/// The passes for one input block and feature set, and the sizes they need.
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub input: [u32; 3],
    pub core: [u32; 3],
    pub halo: [u32; 3],
    /// 2 ([`Neighbourhood::Slice2D`]) or 3.
    pub dims: u32,
    pub channels: u32,
    pub passes: Vec<Pass>,
}

impl Plan {
    pub(crate) fn input_voxels(&self) -> u64 {
        self.input.iter().map(|&v| v as u64).product()
    }

    pub(crate) fn core_voxels(&self) -> u64 {
        self.core.iter().map(|&v| v as u64).product()
    }

    pub(crate) fn uses(&self, slot: Slot) -> bool {
        self.passes.iter().any(|p| p.src == slot || p.dst == slot)
    }

    /// Number of structure-tensor components: 3 in 2-D (xx, xy, yy), 6 in 3-D.
    pub(crate) fn tensor_components(&self) -> u32 {
        tensor_pairs(self.dims).len() as u32
    }

    /// Size in bytes of the buffer behind `slot` = number of values * 4 (bytes of an `f32`).
    /// Input and work buffers hold one value per input voxel, the tensor buffer one per core
    /// voxel and component, the output one per core voxel and channel.
    pub(crate) fn slot_bytes(&self, slot: Slot) -> u64 {
        let values = match slot {
            Slot::Input | Slot::A | Slot::B | Slot::C => self.input_voxels(),
            Slot::Tensor => self.core_voxels().saturating_mul(self.tensor_components() as u64),
            Slot::Output => self.core_voxels().saturating_mul(self.channels as u64),
        };
        values.saturating_mul(4)
    }

    /// Fail with a clear message when a buffer of this plan is larger than the device allows.
    pub(crate) fn check_limits(&self, max_buffer_size: u64, max_storage_binding: u64, max_dispatch: u32) -> Result<()> {
        let limit = max_buffer_size.min(max_storage_binding);
        for slot in [Slot::Input, Slot::Tensor, Slot::Output] {
            if slot != Slot::Input && !self.uses(slot) {
                continue;
            }
            let bytes = self.slot_bytes(slot);
            if bytes > limit {
                return Err(Error::Gpu(format!(
                    "tile too large for this GPU: a buffer of {bytes} bytes is needed, the limit is {limit} bytes \
                     (core {:?}, halo {:?}, {} channels); use smaller tiles",
                    self.core, self.halo, self.channels
                )));
            }
        }
        for domain in [self.input, self.core] {
            let n = dispatch_counts(domain);
            if n.iter().any(|&c| c > max_dispatch) {
                return Err(Error::Gpu(format!(
                    "tile too large for this GPU: {n:?} workgroups needed, the limit is {max_dispatch} per axis"
                )));
            }
        }
        Ok(())
    }
}

/// Number of workgroups per axis for a pass over `domain` voxels.
///
/// Formula: `ceil(x / 8)`, `ceil(y / 8)`, `z`. A workgroup handles a patch of 8 x 8 voxels of
/// one slice, so `x` and `y` are divided by 8 and rounded up (20 voxels need 3 patches).
pub(crate) fn dispatch_counts(domain: [u32; 3]) -> [u32; 3] {
    [domain[0].div_ceil(WORKGROUP_XY), domain[1].div_ceil(WORKGROUP_XY), domain[2]]
}

/// The pairs `(i, j)` of the symmetric tensor. The order is the order the eigenvalue shader
/// reads (the same as in the CPU crate): 2-D `xx, yy, xy`; 3-D `xx, yy, zz, xy, xz, yz`.
pub(crate) fn tensor_pairs(dims: u32) -> &'static [[u32; 2]] {
    if dims == 2 { &[[0, 0], [1, 1], [0, 1]] } else { &[[0, 0], [1, 1], [2, 2], [0, 1], [0, 2], [1, 2]] }
}

/// Check the feature set alone (not empty, every sigma usable).
pub(crate) fn check_set(set: &FeatureSet) -> Result<()> {
    if set.features.is_empty() {
        return Err(Error::invalid("the feature set is empty"));
    }
    // A plan computes every feature on the block that it gets: never do that for a set
    // that wants a reduced copy.
    if set.is_reduced() {
        return Err(Error::invalid("this feature set uses a reduced copy of the volume: compute it in levels"));
    }
    for f in &set.features {
        if !(f.sigma_vox.is_finite() && f.sigma_vox > 0.0 && f.sigma_vox <= MAX_SIGMA) {
            return Err(Error::invalid(format!(
                "sigma must be above 0 and at most {MAX_SIGMA} voxels, got {}",
                f.sigma_vox
            )));
        }
    }
    Ok(())
}

/// [`plan`] for a real block of size `size` that holds `values` values; also fails when the
/// two do not match.
pub(crate) fn plan_for_block(size: [u32; 3], values: usize, set: &FeatureSet) -> Result<Plan> {
    let plan = plan(size, set)?;
    if plan.input_voxels() != values as u64 {
        return Err(Error::invalid(format!("input block {size:?} has {values} values")));
    }
    Ok(plan)
}

/// Build the pass list for an input block of size `input` (core plus halo).
pub(crate) fn plan(input: [u32; 3], set: &FeatureSet) -> Result<Plan> {
    check_set(set)?;
    let halo = set.halo();
    let dims: u32 = match set.neighbourhood {
        Neighbourhood::Slice2D => 2,
        Neighbourhood::Volume3D => 3,
    };

    // Core size = input size - 2 * halo on each axis (one halo is cut off on each side).
    // Example: 40 voxels of input with a halo of 4 leave a core of 32.
    let mut core = [0u32; 3];
    for a in 0..3 {
        core[a] = input[a].saturating_sub(2 * halo[a]);
        if core[a] == 0 {
            return Err(Error::invalid(format!(
                "input block {input:?} is too small for the halo {halo:?}: no core voxel is left"
            )));
        }
    }

    // Voxel and value indices are 32-bit numbers in the shaders.
    let too_large = || Error::invalid(format!("input block {input:?} is too large"));
    let input_voxels = input.iter().try_fold(1u64, |n, &v| n.checked_mul(v as u64)).ok_or_else(too_large)?;
    let core_voxels: u64 = core.iter().map(|&v| v as u64).product();
    let channels = u32::try_from(set.channels()).map_err(|_| Error::invalid("too many feature channels"))?;
    let values = core_voxels.checked_mul(channels.max(6) as u64).ok_or_else(too_large)?;
    if input_voxels > u32::MAX as u64 || values > u32::MAX as u64 {
        return Err(too_large());
    }
    let core_voxels = core_voxels as u32;

    // First output element of each feature = (channels of all earlier features in the list)
    // * core voxels, because every channel is core_voxels values long.
    let mut offsets = Vec::with_capacity(set.features.len());
    let mut next = 0u32;
    for f in &set.features {
        offsets.push(next * core_voxels);
        next += f.kind.channels(set.neighbourhood) as u32;
    }

    let mut passes = Vec::new();
    let is_texture = |k: FeatureKind| k == FeatureKind::StructureTensorEigenvalues;

    // Features that start from G(sigma) * input share that smoothing when sigma is equal.
    let mut sigmas: Vec<f32> = Vec::new();
    for f in set.features.iter().filter(|f| !is_texture(f.kind)) {
        if !sigmas.contains(&f.sigma_vox) {
            sigmas.push(f.sigma_vox);
        }
    }
    for &sigma in &sigmas {
        let smoothed = push_blur(&mut passes, dims, sigma, Slot::Input, [Slot::A, Slot::B]);
        for (f, &offset) in set.features.iter().zip(&offsets) {
            if f.sigma_vox != sigma || is_texture(f.kind) {
                continue;
            }
            let entry = match f.kind {
                FeatureKind::Smoothed => Entry::CopyCore,
                FeatureKind::GradientMagnitude => Entry::Gradient,
                FeatureKind::LaplacianOfGaussian => Entry::Laplacian,
                FeatureKind::HessianEigenvalues => Entry::Hessian,
                FeatureKind::StructureTensorEigenvalues => continue,
            };
            // sigma^2 makes answers of different sigmas comparable: smoothing with a wide
            // Gaussian flattens the grey values, and this factor compensates for it.
            let scale = match entry {
                Entry::Laplacian | Entry::Hessian => sigma * sigma,
                _ => 1.0,
            };
            passes.push(Pass { scale, out_offset: offset, ..core_pass(entry, smoothed, Slot::Output) });
        }
    }

    // Structure tensor: smooth a little, multiply derivatives in pairs, smooth the products.
    for (f, &offset) in set.features.iter().zip(&offsets) {
        if !is_texture(f.kind) {
            continue;
        }
        let smoothed = push_blur(&mut passes, dims, f.inner_sigma(), Slot::Input, [Slot::A, Slot::B]);
        // The two work buffers that do not hold the smoothed block.
        let free = if smoothed == Slot::A { [Slot::B, Slot::C] } else { [Slot::A, Slot::C] };
        for (k, &pair) in tensor_pairs(dims).iter().enumerate() {
            passes.push(Pass { pair, ..core_pass(Entry::Product, smoothed, free[0]) });
            // The product is in free[0], so the blur writes to free[1] first, then back.
            let blurred = push_blur(&mut passes, dims, f.sigma_vox, free[0], [free[1], free[0]]);
            passes.push(Pass { out_offset: k as u32 * core_voxels, ..core_pass(Entry::CopyCore, blurred, Slot::Tensor) });
        }
        passes.push(Pass { out_offset: offset, ..core_pass(Entry::TensorEigen, Slot::Tensor, Slot::Output) });
    }

    Ok(Plan { input, core, halo, dims, channels, passes })
}

fn core_pass(entry: Entry, src: Slot, dst: Slot) -> Pass {
    Pass { entry, src, dst, axis: 0, sigma: 0.0, scale: 1.0, out_offset: 0, pair: [0; 2] }
}

/// Add the 1-D filter passes (x, y and in 3-D z). `work` are the two buffers used in turn,
/// the first one is written first. Returns the buffer that holds the result.
fn push_blur(passes: &mut Vec<Pass>, dims: u32, sigma: f32, from: Slot, work: [Slot; 2]) -> Slot {
    let mut src = from;
    for axis in 0..dims {
        let dst = work[(axis % 2) as usize];
        passes.push(Pass { axis, sigma, ..core_pass(Entry::Blur, src, dst) });
        src = dst;
    }
    src
}

/// Largest number of core voxels of one roughly cubic tile, for a device with these limits.
///
/// The answer is `c^3` where `c` is the largest cube side for which both buffers fit:
/// * the input block, `(c + 2 hx) * (c + 2 hy) * (c + 2 hz)` values (`h` = halo per axis),
/// * the result, `max(channels, 6) * c^3` values (6 = the structure-tensor work buffer).
///
/// Each value takes 4 bytes and a buffer must fit in both `max_buffer_size` and
/// `max_storage_binding`. Indices are 32-bit, so more than `2^32 - 1` values never fit.
///
/// Example: 128 MiB hold 33 554 432 values; with 32 channels `c^3 <= 1 048 576`, so
/// `c = 101` and the answer is `101^3 = 1 030 301`. Returns 0 when not even one voxel fits.
///
/// Use `c = cbrt(answer)` as the tile side. A very flat tile with the same number of voxels
/// has more halo and can still be rejected.
pub fn max_core_voxels_for_limits(max_buffer_size: u64, max_storage_binding: u64, channels: u32, halo: [u32; 3]) -> u64 {
    // Number of 4-byte values that fit in one buffer.
    let values = (max_buffer_size.min(max_storage_binding) / 4).min(u32::MAX as u64) as u128;
    let per_voxel = channels.max(6) as u128;
    let fits = |c: u64| {
        // Side of the input block along each axis: core + halo on both sides.
        let input: u128 = halo.iter().map(|&h| c as u128 + 2 * h as u128).product();
        input <= values && per_voxel * (c as u128).pow(3) <= values
    };
    // Binary search for the largest side. 1626^3 is already above 2^32.
    let (mut lo, mut hi) = (0u64, 1626u64);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo.pow(3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::FeatureSpec;

    fn set(n: Neighbourhood, features: &[(FeatureKind, f32)]) -> FeatureSet {
        FeatureSet { version: 0, neighbourhood: n, features: features.iter().map(|&(kind, sigma_vox)| FeatureSpec { kind, sigma_vox }).collect() }
    }

    /// Input size that leaves a core of `core` voxels.
    fn input_for(s: &FeatureSet, core: [u32; 3]) -> [u32; 3] {
        let h = s.halo();
        [core[0] + 2 * h[0], core[1] + 2 * h[1], core[2] + 2 * h[2]]
    }

    #[test]
    fn kernel_weights_match_hand_values() {
        let k = gaussian_kernel(1.0);
        assert_eq!(k.len(), 7);
        let raw: [f64; 4] = [1.0, (-0.5f64).exp(), (-2.0f64).exp(), (-4.5f64).exp()];
        let sum = raw[0] + 2.0 * (raw[1] + raw[2] + raw[3]);
        for i in 0..4 {
            assert!((k[3 + i] as f64 - raw[i] / sum).abs() < 1e-7);
            assert_eq!(k[3 + i], k[3 - i]);
        }
        assert!((k[3] - 0.399).abs() < 1e-3);
    }

    #[test]
    fn kernel_sum_is_one_and_radius_follows_contract() {
        for sigma in [0.3f32, 0.5, 0.7, 1.0, 1.6, 3.5, 10.0, 64.0] {
            let k = gaussian_kernel(sigma);
            assert_eq!(k.len() as u32, 2 * gaussian_radius(sigma) + 1, "sigma {sigma}");
            let sum: f32 = k.iter().sum();
            assert!((sum - 1.0).abs() < 1e-5, "sigma {sigma} sum {sum}");
            assert!(k.iter().all(|w| w.is_finite() && *w >= 0.0));
        }
        // A very small sigma still gives a usable filter: almost all weight in the centre.
        let k = gaussian_kernel(1e-3);
        assert_eq!(k.len(), 3);
        assert!((k[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn plan_counts_and_offsets_in_3d() {
        let s = set(
            Neighbourhood::Volume3D,
            &[
                (FeatureKind::Smoothed, 1.0),
                (FeatureKind::HessianEigenvalues, 2.0),
                (FeatureKind::GradientMagnitude, 1.0),
                (FeatureKind::StructureTensorEigenvalues, 1.0),
                (FeatureKind::LaplacianOfGaussian, 2.0),
            ],
        );
        let p = plan(input_for(&s, [5, 4, 3]), &s).unwrap();
        assert_eq!(p.core, [5, 4, 3]);
        assert_eq!(p.dims, 3);
        assert_eq!(p.channels as usize, s.channels());
        assert_eq!(p.channels, 1 + 3 + 1 + 3 + 1);
        // Two shared smoothings (sigma 1 and 2) with 3 passes each and 4 feature passes;
        // texture: 3 smoothing + 6 * (product + 3 blur + copy) + 1 eigenvalue pass.
        assert_eq!(p.passes.len(), 2 * 3 + 4 + 3 + 6 * 5 + 1);
        assert_eq!(p.passes.iter().filter(|x| x.entry == Entry::Blur).count(), 3 + 3 + 3 + 6 * 3);

        let v = 60;
        let out: Vec<(Entry, u32, f32)> = p
            .passes
            .iter()
            .filter(|x| x.dst == Slot::Output)
            .map(|x| (x.entry, x.out_offset, x.scale))
            .collect();
        assert_eq!(
            out,
            vec![
                (Entry::CopyCore, 0, 1.0),
                (Entry::Gradient, 4 * v, 1.0),
                (Entry::Hessian, v, 4.0),
                (Entry::Laplacian, 8 * v, 4.0),
                (Entry::TensorEigen, 5 * v, 1.0),
            ]
        );
        // The tensor components are stored one after the other.
        let tensor: Vec<u32> = p.passes.iter().filter(|x| x.dst == Slot::Tensor).map(|x| x.out_offset).collect();
        assert_eq!(tensor, (0..6).map(|k| k * v).collect::<Vec<_>>());
        let pairs: Vec<[u32; 2]> = p.passes.iter().filter(|x| x.entry == Entry::Product).map(|x| x.pair).collect();
        assert_eq!(pairs, vec![[0, 0], [1, 1], [2, 2], [0, 1], [0, 2], [1, 2]]);
    }

    #[test]
    fn plan_in_2d_has_no_z_passes() {
        let s = set(Neighbourhood::Slice2D, &[(FeatureKind::StructureTensorEigenvalues, 2.0), (FeatureKind::HessianEigenvalues, 1.0)]);
        let p = plan(input_for(&s, [6, 5, 4]), &s).unwrap();
        assert_eq!(p.halo[2], 0);
        assert_eq!(p.core, [6, 5, 4]);
        assert_eq!(p.channels, 4);
        assert_eq!(p.tensor_components(), 3);
        assert!(p.passes.iter().all(|x| x.axis < 2));
        // Hessian: 2 blur + 1; texture: 2 blur + 3 * (product + 2 blur + copy) + 1.
        assert_eq!(p.passes.len(), 3 + 2 + 3 * 4 + 1);
    }

    #[test]
    fn no_pass_reads_and_writes_the_same_buffer_and_data_flows() {
        for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
            let s = set(n, &FeatureKind::ALL.map(|k| (k, 1.3)));
            let p = plan(input_for(&s, [3, 3, 3]), &s).unwrap();
            let mut written = vec![Slot::Input];
            for pass in &p.passes {
                assert_ne!(pass.src, pass.dst, "{pass:?}");
                assert!(written.contains(&pass.src), "reads a buffer nobody wrote: {pass:?}");
                assert_ne!(pass.dst, Slot::Input);
                written.push(pass.dst);
            }
        }
    }

    /// The smoothed block must stay intact while the products are made from it.
    #[test]
    fn texture_work_buffers_do_not_overwrite_the_smoothed_block() {
        for n in [Neighbourhood::Slice2D, Neighbourhood::Volume3D] {
            let s = set(n, &[(FeatureKind::StructureTensorEigenvalues, 1.0)]);
            let p = plan(input_for(&s, [3, 3, 3]), &s).unwrap();
            let smoothed = p.passes.iter().find(|x| x.entry == Entry::Product).unwrap().src;
            let first = p.passes.iter().position(|x| x.entry == Entry::Product).unwrap();
            for pass in &p.passes[first..] {
                assert_ne!(pass.dst, smoothed, "{pass:?}");
                if pass.entry == Entry::Product {
                    assert_eq!(pass.src, smoothed);
                }
            }
        }
    }

    #[test]
    fn plan_rejects_bad_input() {
        let s = set(Neighbourhood::Volume3D, &[(FeatureKind::Smoothed, 1.0)]);
        assert!(plan([7, 7, 7], &s).is_ok());
        assert!(plan([6, 7, 7], &s).is_err(), "no core left in x");
        assert!(plan([7, 7, 2], &s).is_err(), "smaller than the halo");
        assert!(plan([0, 0, 0], &s).is_err());
        assert!(plan([u32::MAX, u32::MAX, u32::MAX], &s).is_err());
        assert!(plan([2000, 2000, 2000], &s).is_err(), "more than 2^32 voxels");
        assert!(plan([7, 7, 7], &set(Neighbourhood::Volume3D, &[])).is_err(), "empty set");
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, MAX_SIGMA * 2.0] {
            let s = set(Neighbourhood::Volume3D, &[(FeatureKind::Smoothed, bad)]);
            assert!(plan([4000, 4000, 1], &s).is_err(), "sigma {bad}");
        }
    }

    #[test]
    fn block_data_must_match_its_size() {
        let s = set(Neighbourhood::Volume3D, &[(FeatureKind::Smoothed, 1.0)]);
        assert!(plan_for_block([8, 8, 8], 512, &s).is_ok());
        assert!(plan_for_block([8, 8, 8], 511, &s).is_err());
        assert!(plan_for_block([8, 8, 8], 513, &s).is_err());
        assert!(plan_for_block([0, 0, 0], 0, &s).is_err());
    }

    #[test]
    fn kernel_is_the_same_as_on_the_cpu() {
        for sigma in [0.3f32, 0.7, 1.0, 1.6, 3.5, 10.0] {
            assert_eq!(gaussian_kernel(sigma), rvox_features::gaussian_kernel(sigma));
        }
    }

    #[test]
    fn buffer_sizes_and_limit_check() {
        let s = set(Neighbourhood::Volume3D, &[(FeatureKind::HessianEigenvalues, 1.0)]);
        let p = plan([18, 18, 18], &s).unwrap(); // halo 4, core 10^3
        assert_eq!(p.slot_bytes(Slot::Input), 18 * 18 * 18 * 4);
        assert_eq!(p.slot_bytes(Slot::Output), 3 * 1000 * 4);
        assert!(!p.uses(Slot::Tensor) && !p.uses(Slot::C));
        assert!(p.check_limits(1 << 20, 1 << 20, 65535).is_ok());
        assert!(p.check_limits(1 << 20, 10_000, 65535).is_err());
        assert!(p.check_limits(10_000, 1 << 20, 65535).is_err());
        assert!(p.check_limits(1 << 20, 1 << 20, 2).is_err(), "18 voxels need 3 workgroups");
    }

    #[test]
    fn dispatch_counts_round_up() {
        assert_eq!(dispatch_counts([20, 8, 5]), [3, 1, 5]);
        assert_eq!(dispatch_counts([1, 9, 1]), [1, 2, 1]);
        assert_eq!(dispatch_counts([0, 0, 0]), [0, 0, 0]);
    }

    #[test]
    fn max_core_voxels_hand_values() {
        let mib128 = 128u64 << 20; // 33 554 432 values
        assert_eq!(max_core_voxels_for_limits(mib128, mib128, 32, [4, 4, 4]), 101 * 101 * 101);
        // Few channels: the 6-component work buffer decides (177^3 * 6 <= 33 554 432).
        assert_eq!(max_core_voxels_for_limits(mib128, mib128, 1, [0, 0, 0]), 177 * 177 * 177);
        // A wide halo: the input block decides, (c + 300)^3 <= 33 554 432 gives c = 22.
        assert_eq!(max_core_voxels_for_limits(mib128, mib128, 1, [150, 150, 150]), 22 * 22 * 22);
        // The smaller of the two limits counts.
        assert_eq!(max_core_voxels_for_limits(u64::MAX, mib128, 32, [4; 3]), max_core_voxels_for_limits(mib128, u64::MAX, 32, [4; 3]));
    }

    #[test]
    fn max_core_voxels_edges() {
        assert_eq!(max_core_voxels_for_limits(0, 0, 1, [0; 3]), 0);
        assert_eq!(max_core_voxels_for_limits(1 << 20, 1 << 20, 1, [u32::MAX; 3]), 0);
        assert_eq!(max_core_voxels_for_limits(24, 24, 0, [0; 3]), 1);
        // Never more values than a 32-bit index can address.
        let n = max_core_voxels_for_limits(u64::MAX, u64::MAX, 1, [0; 3]);
        assert!(n > 0 && 6 * n <= u32::MAX as u64);
        assert_eq!(max_core_voxels_for_limits(u64::MAX, u64::MAX, u32::MAX, [0; 3]), 1);
    }

    /// Every plan that respects the returned size must pass the limit check.
    #[test]
    fn max_core_voxels_is_accepted_by_the_plan() {
        let s = set(Neighbourhood::Volume3D, &FeatureKind::ALL.map(|k| (k, 1.0)));
        let limit = 4u64 << 20;
        let n = max_core_voxels_for_limits(limit, limit, s.channels() as u32, s.halo());
        let c = (n as f64).cbrt().round() as u32;
        assert!(c > 0);
        let p = plan(input_for(&s, [c; 3]), &s).unwrap();
        assert!(p.check_limits(limit, limit, 65535).is_ok());
        let p = plan(input_for(&s, [c + 1; 3]), &s).unwrap();
        assert!(p.check_limits(limit, limit, 65535).is_err());
    }
}
