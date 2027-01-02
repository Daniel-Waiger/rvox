// "Smooth the result" for one tile: the sums of the votes over the neighbourhood, one class at a
// time in three passes (along x, y and z), then the class with the largest sum. It gives the
// classes of `smooth.rs`, voxel for voxel: whole numbers only. The rules are told there.

struct Params {
    size: vec3<u32>,    // voxels of the box that votes
    words: u32,         // words of the votes of one voxel
    off: vec3<u32>,     // the tile within that box
    pitch: u32,         // bytes from one row of labels to the next
    core: vec3<u32>,    // voxels of the tile
    mask_row: u32,      // words per row of the mask, 0 when all voxels vote
    reach: vec3<u32>,   // how far the neighbourhood goes on each axis
    pad: u32,
    mask_size: vec3<u32>,
    pad2: u32,
    mask_off: vec3<u32>,
    pad3: u32,
}

struct Class {
    index: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<uniform> class_now: Class;
@group(0) @binding(2) var<storage, read> votes: array<u32>;
// One bit per voxel, 32 per word, with each row padded to a whole word.
@group(0) @binding(3) var<storage, read> mask: array<u32>;
// `source` is read, `target` is written; the passes take turns with two buffers.
@group(0) @binding(4) var<storage, read> source: array<u32>;
@group(0) @binding(5) var<storage, read_write> target_sums: array<u32>;
// For each voxel of the tile: the largest sum so far, and its class (index + 1).
@group(0) @binding(6) var<storage, read_write> best: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read_write> labels: array<atomic<u32>>;

fn voting(v: vec3<u32>) -> bool {
    if (params.mask_row == 0u) {
        return true;
    }
    let p = v + params.mask_off;
    let word = p.x / 32u + params.mask_row * (p.y + params.mask_size.y * p.z);
    return (mask[word] >> (p.x % 32u) & 1u) != 0u;
}

// The sums along x: for x of the tile, all y and z of the box.
@compute @workgroup_size(8, 8, 1)
fn along_x(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.core.x || gid.y >= params.size.y || gid.z >= params.size.z) {
        return;
    }
    let row = params.size.x * (gid.y + params.size.y * gid.z);
    let x = gid.x + params.off.x;
    let to = min(x + params.reach.x + 1u, params.size.x);
    let byte = class_now.index + 1u;
    var sum = 0u;
    for (var i = x - min(x, params.reach.x); i < to; i++) {
        let v = row + i;
        sum += votes[v * params.words + byte / 4u] >> (8u * (byte % 4u)) & 255u;
    }
    target_sums[gid.x + params.core.x * (gid.y + params.size.y * gid.z)] = sum;
}

// The sums along y: for x and y of the tile, all z of the box.
@compute @workgroup_size(8, 8, 1)
fn along_y(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.core.x || gid.y >= params.core.y || gid.z >= params.size.z) {
        return;
    }
    let y = gid.y + params.off.y;
    let to = min(y + params.reach.y + 1u, params.size.y);
    var sum = 0u;
    for (var j = y - min(y, params.reach.y); j < to; j++) {
        sum += source[gid.x + params.core.x * (j + params.size.y * gid.z)];
    }
    target_sums[gid.x + params.core.x * (gid.y + params.core.y * gid.z)] = sum;
}

// The sums along z, and the class of the largest one so far.
@compute @workgroup_size(8, 8, 1)
fn along_z(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid >= params.core)) {
        return;
    }
    let voxel = gid + params.off;
    if (!voting(voxel)) {
        return;
    }
    let z = voxel.z;
    let to = min(z + params.reach.z + 1u, params.size.z);
    let plane = params.core.x * params.core.y;
    var sum = 0u;
    for (var k = z - min(z, params.reach.z); k < to; k++) {
        sum += source[gid.x + params.core.x * gid.y + plane * k];
    }
    let at = gid.x + params.core.x * gid.y + plane * gid.z;
    let own = votes[(voxel.x + params.size.x * (voxel.y + params.size.y * voxel.z)) * params.words] & 255u;
    let label = class_now.index + 1u;
    if (class_now.index == 0u || sum > best[at].x || (sum == best[at].x && label == own)) {
        best[at] = vec2<u32>(sum, label);
    }
}

// The labels, packed as those of the classifier shader. The buffer starts at zero.
@compute @workgroup_size(8, 8, 1)
fn write_labels(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (any(gid >= params.core)) {
        return;
    }
    let voxel = gid + params.off;
    if (!voting(voxel)) {
        return;
    }
    let label = best[gid.x + params.core.x * (gid.y + params.core.y * gid.z)].y;
    let byte = gid.x + params.pitch * (gid.y + params.core.y * gid.z);
    atomicOr(&labels[byte / 4u], label << (8u * (byte % 4u)));
}
