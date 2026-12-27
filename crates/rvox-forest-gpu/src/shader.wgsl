// Random-forest prediction, one invocation per voxel. The rules are those of
// rvox_core::analysis; the Rust function reference_predict_row does the same for one voxel.

const LEAF: u32 = 0xffffffffu;
const MAX_DEPTH: u32 = 64u;
const MAX_CLASSES: u32 = 32u;

// Same 16 bytes as rvox_core::ForestNode.
struct Node {
    feature: u32,
    threshold: f32,
    left: u32,
    right: u32,
}

struct Params {
    // First voxel of this dispatch and number of voxels in it.
    first: u32,
    count: u32,
    // Invocations in one row of the dispatch (workgroups in x times 64).
    row_width: u32,
    // Voxels of the whole block.
    voxels: u32,
    classes: u32,
    trees: u32,
    pad0: u32,
    pad1: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> nodes: array<Node>;
@group(0) @binding(2) var<storage, read> leaf_probs: array<f32>;
@group(0) @binding(3) var<storage, read> tree_roots: array<u32>;
// f32 values, read as raw bits so that NaN can be recognised reliably.
@group(0) @binding(4) var<storage, read> features: array<u32>;
@group(0) @binding(5) var<storage, read_write> probs: array<f32>;
// One byte per voxel, four voxels in each word. The invocations of one word run at the same
// time, so each one sets its byte with an atomic OR into the word, which starts at zero.
@group(0) @binding(6) var<storage, read_write> labels: array<atomic<u32>>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    // Formula: the dispatch is a 2-D grid because one row cannot be long enough for a large
    // block. Position in the grid -> place in the list of voxels:
    //     local = x + y * row_width        voxel = first + local
    // x, y = position of this invocation, row_width = invocations per row, first = first
    // voxel of this dispatch. Example: row_width 128, x 5, y 2 -> local 261. Invocations
    // past the last voxel (the grid is rounded up) do nothing.
    let local = gid.x + gid.y * params.row_width;
    if (local >= params.count) {
        return;
    }
    let voxel = params.first + local;

    // Starts at zero (WGSL sets local variables to zero).
    var sum: array<f32, 32>;

    for (var t = 0u; t < params.trees; t++) {
        var i = tree_roots[t];
        // MAX_DEPTH splits and then the leaf; the bound makes the loop end in any case.
        for (var step = 0u; step <= MAX_DEPTH; step++) {
            let node = nodes[i];
            if (node.feature == LEAF) {
                // Formula: the leaf rows lie one after the other, `classes` values each:
                // value of class c in row r = leaf_probs[r * classes + c].
                let base = node.left * params.classes;
                for (var c = 0u; c < params.classes; c++) {
                    sum[c] += leaf_probs[base + c];
                }
                break;
            }
            // Formula: the features are stored channel after channel:
            // index = channel * voxels + voxel. With 1000 voxels, channel 2 of voxel 7
            // is at 2007.
            let bits = features[node.feature * params.voxels + voxel];
            // A float is NaN when its bits without the sign are above those of infinity.
            let is_number = (bits & 0x7fffffffu) <= 0x7f800000u;
            // Formula: the split rule. Go left when value <= threshold, else right.
            // NaN goes right.
            if (is_number && bitcast<f32>(bits) <= node.threshold) {
                i = node.left;
            } else {
                i = node.right;
            }
        }
    }

    // Formula: probability of class c = (sum over all trees of the leaf value of c) / trees.
    // Each tree gives one vote split over the classes; the mean says how much of all votes
    // class c got. Example: trees say 1.0 and 0.5 for class c -> (1.0 + 0.5) / 2 = 0.75.
    // Label = 1 + the first class with the largest probability (0 means "no label").
    var best = 0u;
    var best_p = 0.0;
    for (var c = 0u; c < params.classes; c++) {
        let p = sum[c] / f32(params.trees);
        // Formula: the probabilities are stored class after class: index = c * voxels + voxel.
        probs[c * params.voxels + voxel] = p;
        if (c == 0u || p > best_p) {
            best = c;
            best_p = p;
        }
    }
    // Formula: voxel v is byte v % 4 (lowest first) of word v / 4. Example: voxel 6 is byte 2
    // of word 1, so label 3 is OR-ed in as 3 << 16. At most 32 classes, so it fits in a byte.
    atomicOr(&labels[voxel / 4u], (best + 1u) << (8u * (voxel % 4u)));
}
