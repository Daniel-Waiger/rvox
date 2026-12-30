// The group of every voxel of a tile: that of the nearest centre ("Propose classes"). It has the
// bindings and the output of `forest.wgsl`. CHANNELS and CENTRES are written in front of this text
// by `forest.rs`. `Centres::nearest` in `groups.rs` gives the same groups on the processor.

struct Params {
    size: vec3<u32>,   // voxels of the tile
    first_z: u32,      // first slice of this dispatch
    pitch: u32,        // bytes from one row of labels to the next, a multiple of 4
    slices: u32,       // slices of this dispatch
    masked: u32,
    mask_row: u32,     // words per row of the mask, 0 when all voxels are needed
    from_size: vec3<u32>, // voxels of the box that the image features were computed for
    pad1: u32,
    off: vec3<u32>,    // the tile within that box
    pad2: u32,
    mask_size: vec3<u32>,
    pad3: u32,
    mask_off: vec3<u32>,
    pad4: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
// The weight of each channel, then the centres one after the other.
@group(0) @binding(1) var<storage, read> values: array<f32>;
// The number of the group (1, 2, ...) of each centre.
@group(0) @binding(2) var<storage, read> group_of: array<u32>;
@group(0) @binding(3) var<storage, read> features: array<f32>;
@group(0) @binding(4) var<storage, read_write> labels: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read> mask: array<u32>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let at = vec3<u32>(gid.xy, gid.z + params.first_z);
    if (gid.z >= params.slices || any(at >= params.size)) {
        return;
    }
    if (params.mask_row != 0u) {
        let p = at + params.mask_off;
        let word = p.x / 32u + params.mask_row * (p.y + params.mask_size.y * p.z);
        if ((mask[word] >> (p.x % 32u) & 1u) == 0u) {
            return;
        }
    }
    let from_at = at + params.off;
    let from_voxels = params.from_size.x * params.from_size.y * params.from_size.z;
    let from_voxel = from_at.x + params.from_size.x * (from_at.y + params.from_size.y * from_at.z);
    var sum: array<f32, CENTRES>;
    for (var c = 0u; c < CHANNELS; c++) {
        let v = features[c * from_voxels + from_voxel];
        for (var j = 0u; j < CENTRES; j++) {
            let off = v - values[(j + 1u) * CHANNELS + c];
            sum[j] += values[c] * off * off;
        }
    }
    // At a tie the lower centre, as on the processor.
    var best = 0u;
    for (var j = 1u; j < CENTRES; j++) {
        if (sum[j] < sum[best]) {
            best = j;
        }
    }
    // The buffer starts at zero; byte x of a row, lowest byte of a word first.
    let byte = at.x + params.pitch * (at.y + params.size.y * at.z);
    atomicOr(&labels[byte / 4u], group_of[best] << (8u * (byte % 4u)));
}
