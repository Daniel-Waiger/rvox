// What the neighbours changed in a tile: the votes of the first pass (byte 0 of a voxel is its class,
// index + 1) against the labels of the tile. Both are on the card already.
//
// `count` adds up the voxels for each pair of classes and the changed voxels of each slice of the
// tile; `Changes::add_box` in `changes.rs` counts the same on the processor. `first` writes the
// classes of the first pass as labels.
//
// One invocation walks one row along x. It adds to the shared numbers at the end of a run of equal
// pairs only, so that the invocations do not wait for each other at every voxel.
//
// CLASSES is written in front of this text.

struct Params {
    from_size: vec3<u32>, // voxels of the box of the votes
    words: u32,           // words of 4 bytes of the votes of a voxel
    off: vec3<u32>,       // the tile within that box
    pitch: u32,           // bytes from one row of labels to the next, a multiple of 4
    size: vec3<u32>,      // voxels of the tile
    masked: u32,          // 1: voxels whose bit in `mask` is 0 do not count
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> votes: array<u32>;
@group(0) @binding(2) var<storage, read> labels: array<u32>;
@group(0) @binding(3) var<storage, read> mask: array<u32>;
// CLASSES * CLASSES numbers of voxels, then one for each slice along x, y and z.
@group(0) @binding(4) var<storage, read_write> counts: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read_write> first_labels: array<u32>;

fn first_class(x: u32, y: u32, z: u32) -> u32 {
    let at = vec3<u32>(x, y, z) + params.off;
    return votes[(at.x + params.from_size.x * (at.y + params.from_size.y * at.z)) * params.words] & 0xffu;
}

@compute @workgroup_size(8, 8)
fn count(@builtin(global_invocation_id) gid: vec3<u32>) {
    let y = gid.x;
    let z = gid.y;
    let size = params.size;
    if (y >= size.y || z >= size.z) {
        return;
    }
    let row = y + size.y * z;
    let slices = CLASSES * CLASSES;
    var kept: array<u32, CLASSES>;
    var changed = 0u;
    var pair = 0u;
    var run = 0u;
    for (var x = 0u; x < size.x; x++) {
        let voxel = x + size.x * row;
        if (params.masked != 0u && ((mask[voxel / 32u] >> (voxel % 32u)) & 1u) == 0u) {
            continue;
        }
        let byte = x + params.pitch * row;
        let last = (labels[byte / 4u] >> (8u * (byte % 4u))) & 0xffu;
        let first = first_class(x, y, z);
        if (last == 0u || first == 0u) {
            continue;
        }
        if (first == last) {
            kept[first - 1u] += 1u;
            continue;
        }
        changed += 1u;
        atomicAdd(&counts[slices + x], 1u);
        let now = (first - 1u) * CLASSES + last - 1u;
        if (now != pair) {
            if (run > 0u) {
                atomicAdd(&counts[pair], run);
            }
            pair = now;
            run = 0u;
        }
        run += 1u;
    }
    if (run > 0u) {
        atomicAdd(&counts[pair], run);
    }
    for (var c = 0u; c < CLASSES; c++) {
        if (kept[c] > 0u) {
            atomicAdd(&counts[c * CLASSES + c], kept[c]);
        }
    }
    if (changed > 0u) {
        atomicAdd(&counts[slices + size.x + y], changed);
        atomicAdd(&counts[slices + size.x + size.y + z], changed);
    }
}

@compute @workgroup_size(8, 8)
fn first(@builtin(global_invocation_id) gid: vec3<u32>) {
    let y = gid.x;
    let z = gid.y;
    if (y >= params.size.y || z >= params.size.z) {
        return;
    }
    // A row starts at a whole word, so no other invocation writes to its words.
    let start = params.pitch * (y + params.size.y * z) / 4u;
    var word = 0u;
    for (var x = 0u; x < params.size.x; x++) {
        word |= first_class(x, y, z) << (8u * (x % 4u));
        if (x % 4u == 3u || x + 1u == params.size.x) {
            first_labels[start + x / 4u] = word;
            word = 0u;
        }
    }
}
