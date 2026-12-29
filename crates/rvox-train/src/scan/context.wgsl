// What the forest of a second pass sees besides the image features: the votes of the first pass.
// `forest.rs` puts this behind `forest.wgsl`, with the constants IMAGES (vote images) and SCALES
// (smoothed values of each). The definition is in `rvox_core::SecondPass`; `context.rs` gives the
// same numbers on the processor.

// Channel `image * SCALES + scale` for each voxel of the tile. With a mask the last SCALES
// channels are those of the mask.
@group(0) @binding(5) var<storage, read> smoothed: array<f32>;
// The votes of the first pass for the voxels of the feature box: WORDS words for each voxel.
@group(0) @binding(6) var<storage, read> first_votes: array<u32>;

fn add_context(voxel: u32, voxels: u32, from_voxel: u32, v: ptr<function, array<f32, CHANNELS>>) {
    for (var image = 0u; image < IMAGES; image++) {
        let byte = image + 1u;
        let q = first_votes[from_voxel * WORDS + byte / 4u] >> (8u * (byte % 4u)) & 255u;
        let at = IMAGE_CHANNELS + image * (1u + SCALES);
        (*v)[at] = f32(q) * (1.0 / 255.0);
        for (var scale = 0u; scale < SCALES; scale++) {
            var x = smoothed[(image * SCALES + scale) * voxels + voxel];
            if (params.masked != 0u) {
                // The mean over the voxels of the mask.
                let m = smoothed[(IMAGES * SCALES + scale) * voxels + voxel];
                x = select(0.0, x / m, m > 0.0);
            }
            (*v)[at + 1u + scale] = floor(x * 1024.0 + 0.5) * (1.0 / 1024.0);
        }
    }
}
