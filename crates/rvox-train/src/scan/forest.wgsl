// The class of every voxel of a tile, for a run over a whole scan: only the labels, no
// probabilities. It gives the labels of `rvox-forest-gpu` (the reference shader) and of the
// processor, voxel for voxel; it is faster because
// * a node has 8 bytes and lies near its children (see `forest.rs`),
// * a workgroup is a block of 4 x 4 x 4 neighbours, which walk down the trees alike,
// * a voxel stops when the trees that are left cannot change its class any more.
//
// CHANNELS, IMAGE_CHANNELS, CLASSES, TREES, VOTES and WORDS are written in front of this text by
// `forest.rs`, and the functions `add_context` and `inside_mask` behind it.
// IMAGE_CHANNELS of the CHANNELS are image features.
//
// With VOTES (for "Smooth the result") the result is not one class but the votes of each voxel:
// WORDS words of 4 bytes, byte 0 the class of the voxel (index + 1), byte 1 + c the share of
// class c among the trees that were asked, out of 255. See `tree_votes` in `smooth.rs`, which
// gives the same bytes on the processor.

struct Params {
    size: vec3<u32>,   // voxels of the tile
    first_z: u32,      // first slice of this dispatch
    pitch: u32,        // bytes from one row of labels to the next, a multiple of 4
    slices: u32,       // slices of this dispatch
    masked: u32,       // 1: the context has the channels of a mask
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

// x: feature channel in the high 8 bits, 255 = leaf. The low 24 bits: the left child (the
// right child is the next node), for a leaf its row, or its class when y is not 0.
// y: bits of the threshold; for a leaf 1 = all trees' weight on one class.
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> nodes: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read> leaf_probs: array<f32>;
@group(0) @binding(3) var<storage, read> features: array<u32>;
@group(0) @binding(4) var<storage, read_write> labels: array<atomic<u32>>;

const LEAF: u32 = 255u;
const MAX_STEPS: u32 = 65u;
// Trees between two looks at the lead.
const LOOK: u32 = 4u;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let at = vec3<u32>(gid.xy, gid.z + params.first_z);
    if (gid.z >= params.slices || any(at >= params.size)) {
        return;
    }
    let voxels = params.size.x * params.size.y * params.size.z;
    let voxel = at.x + params.size.x * (at.y + params.size.y * at.z);

    // The values of this voxel, one of each channel. A value that is not a number becomes
    // infinite: then `value <= threshold` is false for every finite threshold, the rule for it.
    let from_at = at + params.off;
    let from_voxels = params.from_size.x * params.from_size.y * params.from_size.z;
    let from_voxel = from_at.x + params.from_size.x * (from_at.y + params.from_size.y * from_at.z);
    if (params.mask_row != 0u && !inside_mask(at, from_voxel)) {
        return;
    }
    var v: array<f32, CHANNELS>;
    for (var c = 0u; c < IMAGE_CHANNELS; c++) {
        let bits = features[c * from_voxels + from_voxel];
        v[c] = bitcast<f32>(select(bits, 0x7f800000u, (bits & 0x7fffffffu) > 0x7f800000u));
    }
    add_context(voxel, voxels, from_voxel, &v);

    var sum: array<f32, CLASSES>;
    var best = 0u;
    var t = 0u;
    var clear = false;
    while (t < TREES && !clear) {
        let stop = min(t + LOOK, TREES);
        for (; t < stop; t++) {
            // The root of tree t is node t.
            var node = nodes[t];
            for (var step = 0u; step < MAX_STEPS; step++) {
                let channel = node.x >> 24u;
                if (channel == LEAF) {
                    break;
                }
                let right = select(1u, 0u, v[channel] <= bitcast<f32>(node.y));
                node = nodes[(node.x & 0xffffffu) + right];
            }
            let row = node.x & 0xffffffu;
            if (node.y != 0u) {
                sum[row] += 1.0;
            } else {
                for (var c = 0u; c < CLASSES; c++) {
                    sum[c] += leaf_probs[row * CLASSES + c];
                }
            }
        }
        // Formula: lead = best sum - second best sum. A tree adds at most 1 (its leaf row sums
        // to 1 with an error of at most 0.001) to one class, so the trees that are left can
        // close a lead of at most `left * 1.002`. With a larger lead (and 0.05 for the
        // rounding of the sums) the class cannot change. Example: 60 of 100 trees done, sums
        // 52 and 8: the lead 44 is more than 40 * 1.002 + 0.05 = 40.13, so 40 trees are saved.
        best = 0u;
        var first = sum[0];
        var second = -1.0;
        for (var c = 1u; c < CLASSES; c++) {
            if (sum[c] > first) {
                second = first;
                first = sum[c];
                best = c;
            } else if (sum[c] > second) {
                second = sum[c];
            }
        }
        clear = first - max(second, 0.0) > f32(TREES - t) * 1.002 + 0.05;
    }
    if (!clear) {
        // Two classes are nearly equal: decide with the same division as the reference.
        best = 0u;
        var best_p = sum[0] / f32(TREES);
        for (var c = 1u; c < CLASSES; c++) {
            let p = sum[c] / f32(TREES);
            if (p > best_p) {
                best = c;
                best_p = p;
            }
        }
    }
    if (VOTES) {
        var word = best + 1u;
        var at_word = voxel * WORDS;
        for (var c = 0u; c < CLASSES; c++) {
            let byte = (c + 1u) % 4u;
            if (byte == 0u) {
                atomicStore(&labels[at_word], word);
                at_word++;
                word = 0u;
            }
            // Whole numbers after this line, so that the processor gets the same byte:
            // sixteenths of the sum, then `round(255 * sum / t)` with `t` trees asked.
            let sixteenths = u32(sum[c] * 16.0 + 0.5);
            word |= min((sixteenths * 510u + 16u * t) / (32u * t), 255u) << (8u * byte);
        }
        atomicStore(&labels[at_word], word);
        return;
    }
    // The buffer starts at zero; byte x of a row, lowest byte of a word first.
    let byte = at.x + params.pitch * (at.y + params.size.y * at.z);
    atomicOr(&labels[byte / 4u], (best + 1u) << (8u * (byte % 4u)));
}
