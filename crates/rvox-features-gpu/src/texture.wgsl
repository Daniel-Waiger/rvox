// The input block of a tile, read from the volume that is on the graphics card already as a
// 3-D texture (the one the 3-D picture is drawn from). It writes the same floats, bit for bit,
// as the way over the processor: `unpack.wgsl` for the full volume, and `reduced_block` of
// `rvox-features` for a reduced copy.

struct Params {
    size: vec3<u32>,    // voxels of the block
    max: f32,           // largest raw value: 255 (8 bit) or 65535 (16 bit)
    origin: vec3<i32>,  // first voxel of the block, in voxels of the copy; may lie outside
    share: f32,         // 1 / number of voxels that one voxel of the copy stands for
    factor: vec3<u32>,  // reduction factor on each axis; 1 = the full volume
    pad0: u32,
    dims: vec3<u32>,    // voxels of the volume
    pad1: u32,
    copy: vec3<u32>,    // voxels of the copy
    pad2: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var volume: texture_3d<f32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;
// The float value of every possible raw value, made on the CPU.
@group(0) @binding(3) var<storage, read> table: array<f32>;

// Formula: raw = round(stored * max). The texture gives raw / max with an error far below half
// a step (24 bits of precision against at most 16 bits of data), so rounding gives back the
// whole number exactly. Example, 8 bit: 0.50196 * 255 = 127.9998 -> 128.
fn value(at: vec3<u32>) -> f32 {
    return table[u32(round(textureLoad(volume, at, 0).r * params.max))];
}

@compute @workgroup_size(8, 8, 1)
fn texture_input(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.size) {
        return;
    }
    // Past an edge the nearest voxel of the copy is repeated.
    let at = vec3<u32>(clamp(params.origin + vec3<i32>(id), vec3<i32>(0), vec3<i32>(params.copy) - 1)) * params.factor;
    let last = params.dims - 1u;
    // Formula: mean = sum of the values / number of voxels. The sum runs over z, then y, then x
    // with x fastest, the order of the CPU, so that it is rounded alike. The number is a power
    // of 2, so `* share` is exact. With factor 1 this is the value itself.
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
