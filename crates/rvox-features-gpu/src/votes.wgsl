// The input block of a tile, read from the votes of the first pass of a classifier, which are in
// a buffer on the graphics card: the same as `texture.wgsl`, with a byte of the votes in place of
// a voxel of the volume.

struct Params {
    size: vec3<u32>,    // voxels of the block
    words: u32,         // words of the votes of one voxel
    origin: vec3<i32>,  // first voxel of the block, in voxels of the copy; may lie outside
    share: f32,         // 1 / number of voxels that one voxel of the copy stands for
    factor: vec3<u32>,  // reduction factor on each axis; 1 = the full volume
    byte: u32,          // the byte of the votes of a voxel; NO_BYTE: the image of the mask
    dims: vec3<u32>,    // voxels of the scan
    row: u32,           // words of one row of the mask; 0: no mask
    copy: vec3<u32>,    // voxels of the copy
    pad0: u32,
    first: vec3<u32>,   // first voxel of the box that has votes
    pad1: u32,
    box_size: vec3<u32>,// voxels of that box
    pad2: u32,
}

const NO_BYTE: u32 = 0xffffffffu;

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> votes: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;
// The float value of every byte, made on the CPU.
@group(0) @binding(3) var<storage, read> table: array<f32>;
// One bit for each voxel of the box, `row` words for each row along x.
@group(0) @binding(4) var<storage, read> mask: array<u32>;

fn value(at: vec3<u32>) -> f32 {
    // The box holds every voxel that is asked for; the clamp only keeps the reads inside.
    let p = min(at - params.first, params.box_size - 1u);
    if (params.row != 0u) {
        let word = mask[p.x / 32u + params.row * (p.y + params.box_size.y * p.z)];
        if ((word >> (p.x % 32u) & 1u) == 0u) {
            return 0.0;
        }
    }
    if (params.byte == NO_BYTE) {
        return 1.0;
    }
    let voxel = p.x + params.box_size.x * (p.y + params.box_size.y * p.z);
    return table[votes[voxel * params.words + params.byte / 4u] >> (8u * (params.byte % 4u)) & 255u];
}

@compute @workgroup_size(8, 8, 1)
fn votes_input(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= params.size)) {
        return;
    }
    // Past an edge the nearest voxel of the copy is repeated.
    let at = vec3<u32>(clamp(params.origin + vec3<i32>(id), vec3<i32>(0), vec3<i32>(params.copy) - 1)) * params.factor;
    let last = params.dims - 1u;
    var sum = 0.0;
    for (var z = 0u; z < params.factor.z; z++) {
        for (var y = 0u; y < params.factor.y; y++) {
            for (var x = 0u; x < params.factor.x; x++) {
                sum += value(min(at + vec3<u32>(x, y, z), last));
            }
        }
    }
    dst[id.x + params.size.x * (id.y + params.size.y * id.z)] = sum * params.share;
}
