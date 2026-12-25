//! Sizes, limits and the cutting of work into pieces. Pure functions, no device needed.

use bytemuck::{Pod, Zeroable};
use rvox_core::{BlockF32, Error, Result};

/// Invocations of one workgroup; the same number as in the shader.
pub(crate) const WORKGROUP_SIZE: u32 = 64;

/// Storage buffers the shader binds: nodes, leaf rows, roots, features, probabilities, labels.
pub(crate) const STORAGE_BUFFERS: u32 = 6;

/// Node visits of one queue submission. A driver may reset a GPU that is busy with one
/// submission for more than about 2 seconds, so large blocks are sent in several parts.
pub(crate) const NODE_VISITS_PER_SUBMIT: u64 = 1 << 28;

/// Largest piece of `predict_blocks` / `classify_blocks`; bounds the graphics memory used.
pub(crate) const MAX_PIECE_VOXELS: u64 = 1 << 22;

/// The uniform block of the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub(crate) struct Params {
    pub first: u32,
    pub count: u32,
    pub row_width: u32,
    pub voxels: u32,
    pub classes: u32,
    pub trees: u32,
    pub pad0: u32,
    pub pad1: u32,
}

/// Largest number of voxels of one `predict` call for a device with these limits.
///
/// `channels` = feature channels (one `f32` each per voxel in the input), `classes` = classes
/// (one `f32` each per voxel in the output).
pub fn max_voxels_for_limits(max_buffer_size: u64, max_storage_binding: u64, channels: u32, classes: u32) -> u64 {
    // Formula: voxels = min(largest buffer, largest binding) / (4 * values per voxel),
    // where "values per voxel" is the larger of channels and classes, because the input
    // buffer holds `channels` numbers per voxel and the output buffer `classes` numbers,
    // each of 4 bytes. Example: 128 MiB and 32 channels: 134217728 / (4 * 32) = 1048576.
    // The shader also numbers the values with 32 bits, so voxels * values <= 2^32 - 1.
    let per_voxel = channels.max(classes).max(1) as u64;
    let by_bytes = max_buffer_size.min(max_storage_binding) / (4 * per_voxel);
    by_bytes.min(u32::MAX as u64 / per_voxel)
}

/// Check that the device can run the shader and hold the forest (`node_bytes`, `leaf_bytes`,
/// `root_bytes` = sizes of the three forest buffers).
pub(crate) fn check_limits(limits: &wgpu::Limits, node_bytes: u64, leaf_bytes: u64, root_bytes: u64) -> Result<()> {
    if limits.max_storage_buffers_per_shader_stage < STORAGE_BUFFERS {
        return Err(Error::Gpu(format!(
            "this device allows {} storage buffers per shader, {STORAGE_BUFFERS} are needed",
            limits.max_storage_buffers_per_shader_stage
        )));
    }
    if limits.max_compute_workgroup_size_x < WORKGROUP_SIZE
        || limits.max_compute_invocations_per_workgroup < WORKGROUP_SIZE
        || limits.max_compute_workgroups_per_dimension == 0
    {
        return Err(Error::Gpu("this device cannot run the compute shader (workgroup limits)".into()));
    }
    let max = limits.max_buffer_size.min(limits.max_storage_buffer_binding_size);
    for (what, bytes) in [("nodes", node_bytes), ("leaf values", leaf_bytes), ("tree roots", root_bytes)] {
        if bytes > max {
            return Err(Error::Gpu(format!("the forest {what} need {bytes} bytes, this device allows {max}")));
        }
    }
    Ok(())
}

/// Check the arguments of one `predict` call.
pub(crate) fn check_request(num_features: u32, voxels: u32, channels: u32, max_voxels: u64) -> Result<()> {
    if channels != num_features {
        return Err(Error::invalid(format!("got {channels} feature channels, the classifier needs {num_features}")));
    }
    if voxels as u64 > max_voxels {
        return Err(Error::Gpu(format!(
            "{voxels} voxels in one call, this device allows {max_voxels}; use smaller tiles"
        )));
    }
    Ok(())
}

/// Check the input of `predict_blocks` and return the common block size.
pub(crate) fn check_blocks(features: &[BlockF32], num_features: u32) -> Result<[u32; 3]> {
    if features.len() != num_features as usize {
        return Err(Error::invalid(format!(
            "got {} feature channels, the classifier needs {num_features}",
            features.len()
        )));
    }
    let Some(first) = features.first() else {
        return Err(Error::invalid("no feature channels"));
    };
    let size = first.size;
    let voxels = size.iter().try_fold(1usize, |n, &s| n.checked_mul(s as usize));
    let Some(voxels) = voxels else {
        return Err(Error::invalid(format!("block size {size:?} is too large")));
    };
    for (i, b) in features.iter().enumerate() {
        if b.size != size {
            return Err(Error::invalid(format!("feature block {i} has size {:?}, block 0 has {size:?}", b.size)));
        }
        if b.data.len() != voxels {
            return Err(Error::invalid(format!("feature block {i} has {} values for size {size:?}", b.data.len())));
        }
    }
    Ok(size)
}

/// Cut `total` voxels into runs of at most `piece` voxels: `(start, length)`.
pub(crate) fn pieces(total: usize, piece: usize) -> impl Iterator<Item = (usize, usize)> {
    let piece = piece.max(1);
    (0..total).step_by(piece).map(move |start| (start, piece.min(total - start)))
}

/// One queue submission: voxels `first .. first + count` as `groups_x * groups_y` workgroups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dispatch {
    pub first: u32,
    pub count: u32,
    pub groups_x: u32,
    pub groups_y: u32,
}

/// Cut a block into dispatches. `trees` and `depth` (longest path) say how much work one
/// voxel is, `max_groups` is the device limit of workgroups in one direction.
pub(crate) fn plan_dispatches(voxels: u32, trees: u32, depth: u32, max_groups: u32) -> Vec<Dispatch> {
    let max_groups = max_groups.max(1) as u64;
    let group = WORKGROUP_SIZE as u64;
    // Formula: voxels per submission = node visits per submission / node visits per voxel,
    // with node visits per voxel = trees * (depth + 1) (at worst every tree is walked down
    // to its deepest leaf). Example: 100 trees of depth 19 are 2000 visits per voxel, so
    // one submission takes 2^28 / 2000 = 134217 voxels, rounded down to whole workgroups.
    let per_voxel = (trees.max(1) as u64).saturating_mul(depth as u64 + 1);
    let most = max_groups.saturating_mul(max_groups).saturating_mul(group);
    let per_submit = (NODE_VISITS_PER_SUBMIT / per_voxel).min(most);
    let per_submit = (per_submit / group * group).max(group);

    let mut out = Vec::new();
    let mut first = 0u64;
    while first < voxels as u64 {
        let count = per_submit.min(voxels as u64 - first);
        // Formula: workgroups = voxels / 64 rounded up, laid out as a rectangle of at most
        // `max_groups` in x: groups_x = min(workgroups, max_groups), groups_y =
        // workgroups / groups_x rounded up. Example: 1000 voxels are 16 workgroups; with at
        // most 10 per direction that is 10 x 2.
        let groups = count.div_ceil(group);
        let groups_x = groups.min(max_groups);
        out.push(Dispatch {
            first: first as u32,
            count: count as u32,
            groups_x: groups_x as u32,
            groups_y: groups.div_ceil(groups_x) as u32,
        });
        first += count;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voxel_limit() {
        let mib = 1u64 << 20;
        assert_eq!(max_voxels_for_limits(256 * mib, 128 * mib, 32, 3), 1_048_576);
        // The smaller of the two byte limits counts.
        assert_eq!(max_voxels_for_limits(64 * mib, 128 * mib, 32, 3), 524_288);
        // More classes than channels: the output buffer is the larger one.
        assert_eq!(max_voxels_for_limits(mib, mib, 2, 4), mib / 16);
        // No channels and no classes still leaves the label buffer.
        assert_eq!(max_voxels_for_limits(mib, mib, 0, 0), mib / 4);
        // 32-bit numbering in the shader.
        assert_eq!(max_voxels_for_limits(u64::MAX, u64::MAX, 4, 2), u32::MAX as u64 / 4);
        assert_eq!(max_voxels_for_limits(u64::MAX, u64::MAX, u32::MAX, 1), 1);
        assert_eq!(max_voxels_for_limits(3, 3, 1, 1), 0);
    }

    #[test]
    fn device_limits() {
        let ok = wgpu::Limits::default();
        check_limits(&ok, 1024, 1024, 16).unwrap();
        let mut few = ok.clone();
        few.max_storage_buffers_per_shader_stage = 4;
        assert!(check_limits(&few, 16, 16, 4).unwrap_err().to_string().contains("storage buffers"));
        assert!(check_limits(&wgpu::Limits::downlevel_webgl2_defaults(), 16, 16, 4).is_err());
        let mut none = ok.clone();
        none.max_compute_workgroup_size_x = 32;
        assert!(check_limits(&none, 16, 16, 4).is_err());
        let big = ok.max_storage_buffer_binding_size + 16;
        for (n, l, r) in [(big, 4, 4), (16, big, 4), (16, 4, big)] {
            assert!(matches!(check_limits(&ok, n, l, r), Err(Error::Gpu(_))));
        }
    }

    #[test]
    fn request_checks() {
        check_request(3, 100, 3, 100).unwrap();
        check_request(3, 0, 3, 100).unwrap();
        assert!(check_request(3, 100, 2, 100).unwrap_err().to_string().contains("needs 3"));
        assert!(check_request(3, 101, 3, 100).unwrap_err().to_string().contains("smaller tiles"));
    }

    #[test]
    fn block_checks() {
        let b = BlockF32::new([2, 3, 4]);
        assert_eq!(check_blocks(&[b.clone(), b.clone()], 2).unwrap(), [2, 3, 4]);
        assert!(check_blocks(std::slice::from_ref(&b), 2).is_err());
        assert!(check_blocks(&[], 0).is_err());
        assert!(check_blocks(&[b.clone(), BlockF32::new([4, 3, 2])], 2).is_err());
        let mut short = b.clone();
        short.data.pop();
        assert!(check_blocks(&[b.clone(), short], 2).is_err());
        let huge = BlockF32 { size: [u32::MAX; 3], data: Vec::new() };
        assert!(check_blocks(&[huge], 1).is_err());
        assert_eq!(check_blocks(&[BlockF32::new([0, 3, 4])], 1).unwrap(), [0, 3, 4]);
    }

    #[test]
    fn piece_cutting() {
        assert_eq!(pieces(10, 4).collect::<Vec<_>>(), [(0, 4), (4, 4), (8, 2)]);
        assert_eq!(pieces(4, 4).collect::<Vec<_>>(), [(0, 4)]);
        assert_eq!(pieces(0, 4).count(), 0);
        assert_eq!(pieces(2, 0).count(), 2);
    }

    /// The dispatches cover every voxel once, stay inside the device limit and the shader's
    /// index `x + y * row_width` fits in 32 bits.
    fn check_plan(voxels: u32, trees: u32, depth: u32, max_groups: u32) -> Vec<Dispatch> {
        let plan = plan_dispatches(voxels, trees, depth, max_groups);
        let mut next = 0u64;
        for d in &plan {
            assert_eq!(d.first as u64, next);
            assert!(d.count > 0);
            assert!(d.groups_x <= max_groups && d.groups_y <= max_groups);
            let cells = d.groups_x as u64 * d.groups_y as u64 * WORKGROUP_SIZE as u64;
            assert!(cells >= d.count as u64 && cells <= u32::MAX as u64);
            next += d.count as u64;
        }
        assert_eq!(next, voxels as u64);
        plan
    }

    #[test]
    fn dispatch_planning() {
        assert!(check_plan(0, 10, 10, 65535).is_empty());
        assert_eq!(check_plan(1, 1, 0, 65535), [Dispatch { first: 0, count: 1, groups_x: 1, groups_y: 1 }]);
        assert_eq!(check_plan(1000, 1, 0, 10), [Dispatch { first: 0, count: 1000, groups_x: 10, groups_y: 2 }]);
        // 2000 node visits per voxel: 134217 voxels, rounded down to 134208.
        let p = check_plan(300_000, 100, 19, 65535);
        assert_eq!(p.iter().map(|d| d.count).collect::<Vec<_>>(), [134_208, 134_208, 31_584]);
        // Very heavy forests still make progress, one workgroup at a time.
        assert_eq!(check_plan(200, u32::MAX, 64, 65535).len(), 4);
        // A light forest on a large block needs two dimensions.
        let p = check_plan(100_000_000, 1, 0, 65535);
        assert!(p[0].groups_y > 1);
        // A tiny device limit cuts the block.
        assert_eq!(check_plan(1000, 1, 0, 2).len(), 4);
        check_plan(u32::MAX, 1, 0, 65535);
    }
}
