// One axis of the separable Gaussian filter G(sigma), over the whole input block.
//
// A 3-D Gaussian blur gives the same result as three 1-D blurs along x, y and z, and is
// much cheaper, so this shader is run once per axis.

struct Params {
    size: vec3<u32>,   // size of the block in voxels
    dims: u32,         // used by the other shader only
    core: vec3<u32>,   // used by the other shader only
    out_offset: u32,   // used by the other shader only
    halo: vec3<u32>,   // used by the other shader only
    scale: f32,        // used by the other shader only
    pair: vec2<u32>,   // used by the other shader only
    axis: u32,         // 0 = x, 1 = y, 2 = z
    radius: u32,       // ceil(3 * sigma)
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;
@group(0) @binding(3) var<storage, read> weights: array<f32>;  // 2 * radius + 1 values

@compute @workgroup_size(8, 8, 1)
fn blur(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.size) {
        return;
    }
    let n = params.size;
    // Buffer position of voxel (x, y, z): x + nx * (y + ny * z). One step along an axis
    // moves by `stride` positions: 1 along x, nx along y, nx * ny along z. The line through
    // this voxel along the filter axis therefore starts at here - pos * stride.
    let stride = vec3<u32>(1u, n.x, n.x * n.y);
    let here = id.x + n.x * (id.y + n.y * id.z);
    let len = n[params.axis];
    let step = stride[params.axis];
    let pos = id[params.axis];
    let line_start = here - pos * step;
    let r = params.radius;

    // Formula: out(p) = sum over k = -r..r of w(k) * in(p + k).
    // w(k) is the Gaussian weight (all weights add up to 1), p the position on the line.
    // It is a weighted mean of the neighbours on the line, near ones counting more; this
    // removes noise. Example with weights 0.25, 0.5, 0.25 and values 0, 4, 8:
    // 0.25 * 0 + 0.5 * 4 + 0.25 * 8 = 4.
    // Outside the block the edge voxel is repeated (the position is clamped to 0..len-1).
    var sum = 0.0;
    for (var k = 0u; k <= 2u * r; k++) {
        let q = min(max(pos + k, r) - r, len - 1u);
        sum += weights[k] * src[line_start + q * step];
    }
    dst[here] = sum;
}
