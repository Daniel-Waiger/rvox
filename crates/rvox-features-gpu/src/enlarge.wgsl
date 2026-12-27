// One channel of the features of a reduced copy, enlarged to the voxels of the tile and
// written into its channel of the output. The same formula as `enlarge` in
// `rvox-features/src/reduced.rs`.

struct Params {
    size: vec3<u32>,    // voxels of the tile
    in_channel: u32,    // channel of the source
    origin: vec3<u32>,  // first voxel of the tile in the volume
    out_channel: u32,   // channel of the output
    inner: vec3<u32>,   // size of the box of the copy that the source holds
    gain: f32,          // factor that turns the values into units of the full volume
    first: vec3<u32>,   // first voxel of that box in the copy
    pad0: u32,
    factor: vec3<u32>,  // reduction factor on each axis
    pad1: u32,
    copy: vec3<u32>,    // voxels of the whole copy
    pad2: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;

// Place in the source box of voxel `i` of the copy, kept inside the copy.
fn local(i: vec3<i32>) -> vec3<u32> {
    let inside = clamp(i, vec3<i32>(0), vec3<i32>(params.copy) - 1);
    return vec3<u32>(clamp(inside - vec3<i32>(params.first), vec3<i32>(0), vec3<i32>(params.inner) - 1));
}

fn value(x: u32, y: u32, z: u32) -> f32 {
    let voxels = params.inner.x * params.inner.y * params.inner.z;
    return src[params.in_channel * voxels + x + params.inner.x * (y + params.inner.y * z)];
}

@compute @workgroup_size(8, 8, 1)
fn enlarge(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.size) {
        return;
    }
    // u = (x + 0.5) / f - 0.5: the place of voxel x of the volume in the copy.
    let u = (vec3<f32>(params.origin + id) + 0.5) / vec3<f32>(params.factor) - 0.5;
    let i = floor(u);
    let t = u - i;
    let a = local(vec3<i32>(i));
    let b = local(vec3<i32>(i) + 1);

    let near0 = value(a.x, a.y, a.z) * (1.0 - t.x) + value(b.x, a.y, a.z) * t.x;
    let near1 = value(a.x, b.y, a.z) * (1.0 - t.x) + value(b.x, b.y, a.z) * t.x;
    let far0 = value(a.x, a.y, b.z) * (1.0 - t.x) + value(b.x, a.y, b.z) * t.x;
    let far1 = value(a.x, b.y, b.z) * (1.0 - t.x) + value(b.x, b.y, b.z) * t.x;
    let near = near0 * (1.0 - t.y) + near1 * t.y;
    let far = far0 * (1.0 - t.y) + far1 * t.y;

    let voxels = params.size.x * params.size.y * params.size.z;
    dst[params.out_channel * voxels + id.x + params.size.x * (id.y + params.size.y * id.z)] =
        params.gain * (near * (1.0 - t.z) + far * t.z);
}
