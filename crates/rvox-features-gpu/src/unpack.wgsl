// Turns a raw tile (8-bit or 16-bit grey values, packed into 32-bit words) into the float
// block that the other shaders read. Rust twin of this file: `raw.rs` (tests only).

struct Unpack {
    size: vec3<u32>,   // size of the block in voxels
    per_word: u32,     // values in one 32-bit word: 4 (8 bit) or 2 (16 bit)
}

@group(0) @binding(0) var<uniform> params: Unpack;
@group(0) @binding(1) var<storage, read> packed: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;
// The float value of every possible raw value (256 or 65536 numbers), made on the CPU.
@group(0) @binding(3) var<storage, read> table: array<f32>;

// The raw grey value of voxel number i.
// Formula: word = i / per_word, place = i % per_word, bits = 32 / per_word,
// value = (packed[word] >> (place * bits)) and the lowest `bits` bits.
// A word holds 4 values of 8 bit or 2 values of 16 bit; the first value is in the lowest
// bits. Example, 8 bit: voxel 6 is in word 1, place 2, so in bits 16..23; the word
// 0x0A141E28 holds the values 40, 30, 20, 10, and place 2 gives 20.
fn raw_value(i: u32) -> u32 {
    let bits = 32u / params.per_word;
    let shift = (i % params.per_word) * bits;
    return (packed[i / params.per_word] >> shift) & ((1u << bits) - 1u);
}

// Normalisation and window: table[raw].
// The CPU fills the table with window(raw / max_value) for every raw value:
//   raw / max_value puts the value between 0 and 1 for both bit depths (max is 255 or 65535);
//   the window, clamp((v - lo) / (hi - lo), 0, 1), stretches the grey range lo..hi to 0..1,
//   so that scans with different grey scales can be compared.
// Example: raw 128 of 255 is 0.502; with lo 0.2 and hi 0.6 the table holds 0.755 at 128.
// The card only looks the number up. So it does no division of its own, and the float block
// is bit for bit the one the CPU path uses, on every graphics card.
fn normalise(raw: u32) -> f32 {
    return table[raw];
}

@compute @workgroup_size(8, 8, 1)
fn unpack(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.size) {
        return;
    }
    // Position of the voxel in the block: x + sx * (y + sy * z), as in the other shaders.
    let i = id.x + params.size.x * (id.y + params.size.y * id.z);
    dst[i] = normalise(raw_value(i));
}
