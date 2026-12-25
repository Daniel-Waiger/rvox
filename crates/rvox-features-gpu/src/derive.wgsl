// Feature passes that follow the Gaussian smoothing: copy, derivatives, structure tensor
// and eigenvalues. Results go straight into their channel of the output buffer.
//
// "Core" is the part of the block that gets a result; the halo around it only supplies
// neighbours. A core pass is dispatched over the core size, `product` over the whole block.

struct Params {
    size: vec3<u32>,   // size of the input block (core + halo on both sides)
    dims: u32,         // 2 = x and y only (each slice alone), 3 = x, y and z
    core: vec3<u32>,   // size of the core
    out_offset: u32,   // first element of dst that receives the result
    halo: vec3<u32>,   // extra voxels on each side of the core
    scale: f32,        // sigma^2 for laplacian and hessian
    pair: vec2<u32>,   // product: the two derivative directions
    axis: u32,         // used by the blur shader only
    radius: u32,       // used by the blur shader only
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;

// Position of a voxel of the input block in its buffer: x + sx * (y + sy * z), where x, y, z
// are the voxel coordinates and sx, sy the block width and height (x runs fastest, then y,
// then z). Example: voxel (1, 2, 0) of a block 10 wide is number 21.
fn block_index(p: vec3<u32>) -> u32 {
    return p.x + params.size.x * (p.y + params.size.y * p.z);
}

// Position of a core voxel in a core-sized buffer: the same rule with the core width and
// height. The voxel at core position p sits at p + halo in the input block.
fn core_index(p: vec3<u32>) -> u32 {
    return p.x + params.core.x * (p.y + params.core.y * p.z);
}

fn core_voxels() -> u32 {
    return params.core.x * params.core.y * params.core.z;
}

// Value of the input block; outside the block the nearest voxel is repeated.
fn at(p: vec3<i32>) -> f32 {
    let q = clamp(p, vec3<i32>(0), vec3<i32>(params.size) - vec3<i32>(1));
    return src[block_index(vec3<u32>(q))];
}

// One step of one voxel along axis a (0 = x, 1 = y, 2 = z).
fn unit(a: u32) -> vec3<i32> {
    return vec3<i32>(i32(a == 0u), i32(a == 1u), i32(a == 2u));
}

// First derivative along axis a: (f[i+1] - f[i-1]) / 2.
// f[i] is the value at voxel i. It is the change of grey value per voxel, measured over the
// two neighbours. Example: neighbours 2 and 6 give (6 - 2) / 2 = 2 grey units per voxel.
fn first(p: vec3<i32>, a: u32) -> f32 {
    let e = unit(a);
    return (at(p + e) - at(p - e)) * 0.5;
}

// Second derivative along axis a: f[i+1] - 2 f[i] + f[i-1].
// It says how the slope changes, so it is negative on top of a bright spot and positive in
// a dark dip. Example: values 1, 5, 1 give 1 - 10 + 1 = -8.
fn second(p: vec3<i32>, a: u32) -> f32 {
    let e = unit(a);
    return at(p + e) - 2.0 * at(p) + at(p - e);
}

// Mixed derivative along axes a and b:
// (f[a+1,b+1] - f[a+1,b-1] - f[a-1,b+1] + f[a-1,b-1]) / 4.
// It says how the slope along a changes when one moves along b; it is not zero for
// structures that lie at an angle to the axes. Example: f = x * y gives
// (1 - (-1) - (-1) + 1) / 4 = 1.
fn mixed(p: vec3<i32>, a: u32, b: u32) -> f32 {
    let ea = unit(a);
    let eb = unit(b);
    return (at(p + ea + eb) - at(p + ea - eb) - at(p - ea + eb) + at(p - ea - eb)) * 0.25;
}

// Eigenvalues of the symmetric 2x2 matrix [[a, b], [b, c]], largest first.
// Formula: m = (a + c) / 2, d = sqrt(((a - c) / 2)^2 + b^2), the answers are m + d, m - d.
// The eigenvalues are the strengths along the two main directions of the structure, whatever
// way it is turned. Example: a = 2, b = 1, c = 2 gives m = 2, d = 1: the values 3 and 1.
fn eigen2(a: f32, b: f32, c: f32) -> vec2<f32> {
    let m = 0.5 * (a + c);
    let h = 0.5 * (a - c);
    let d = sqrt(h * h + b * b);
    return vec2<f32>(m + d, m - d);
}

// Eigenvalues of the symmetric 3x3 matrix A = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]],
// largest first. The eigenvalues are the strengths along the three natural directions of
// the local structure, however it is turned; a tube, a plate and a blob give different
// patterns. Closed-form trigonometric method, the same steps as `eigenvalues_sym3` of the
// CPU crate (Rust twin with the same f32 rounding: eigen.rs).
//
// Formula:
//   q = (xx + yy + zz) / 3                               mean of the diagonal
//   p = sqrt(sum of squares of the 9 entries of (A - q I) / 6)    spread around q
//   B = (A - q I) / p,  r = det(B) / 2,  phi = acos(r) / 3
//   l1 = q + 2 p cos(phi),  l3 = q + 2 p cos(phi + 2 pi / 3),  l2 = 3 q - l1 - l3
// I is the identity matrix, det the determinant, l1 >= l2 >= l3 the answers.
// Example: the diagonal matrix 1, 3, 2 gives q = 2, p = 0.577, r = 0, so 3, 2, 1.
//
// The entries are first divided by the largest one (`big`) so that the squares of tiny
// numbers do not vanish. A zero matrix gives 0, 0, 0 (also when `big` is below the smallest
// normal 32-bit number, 1.2e-38); a multiple of the identity gives q three times.
fn eigen3(xx0: f32, yy0: f32, zz0: f32, xy0: f32, xz0: f32, yz0: f32) -> vec3<f32> {
    let big = max(max(max(abs(xx0), abs(yy0)), abs(zz0)), max(max(abs(xy0), abs(xz0)), abs(yz0)));
    if big < 1.2e-38 {
        return vec3<f32>(0.0);
    }
    let xx = xx0 / big;
    let yy = yy0 / big;
    let zz = zz0 / big;
    let xy = xy0 / big;
    let xz = xz0 / big;
    let yz = yz0 / big;
    let q = (xx + yy + zz) / 3.0;
    let dx = xx - q;
    let dy = yy - q;
    let dz = zz - q;
    let p = sqrt((dx * dx + dy * dy + dz * dz + 2.0 * (xy * xy + xz * xz + yz * yz)) / 6.0);
    if p == 0.0 {
        return vec3<f32>(q * big);
    }
    let bxx = dx / p;
    let byy = dy / p;
    let bzz = dz / p;
    let bxy = xy / p;
    let bxz = xz / p;
    let byz = yz / p;
    // Determinant of B (rule for 3x3 matrices, first row expansion).
    let det = bxx * (byy * bzz - byz * byz) - bxy * (bxy * bzz - byz * bxz) + bxz * (bxy * byz - byy * bxz);
    // Rounding can push det / 2 a little outside -1..1, where acos is not defined.
    let phi = acos(clamp(det / 2.0, -1.0, 1.0)) / 3.0;
    let l1 = q + 2.0 * p * cos(phi);
    let l3 = q + 2.0 * p * cos(phi + 2.0943951023931953);
    // The three add up to 3 q. Rounding can put the middle one slightly outside the others.
    let l2 = max(min(3.0 * q - l1 - l3, l1), l3);
    return vec3<f32>(l1, l2, l3) * big;
}

// Write the eigenvalues of one core voxel into its 2 or 3 channels. The channels are stored
// one after the other, each n = core-voxel-count values long, so eigenvalue number c of voxel
// i is at out_offset + c * n + i. Example with n = 100: the 2nd value of voxel 7 is at
// out_offset + 107.
fn store_eigen(i: u32, l: vec3<f32>) {
    let n = core_voxels();
    dst[params.out_offset + i] = l.x;
    dst[params.out_offset + n + i] = l.y;
    if params.dims == 3u {
        dst[params.out_offset + 2u * n + i] = l.z;
    }
}

// Smoothed feature, and each blurred tensor component: take the core out of the block.
@compute @workgroup_size(8, 8, 1)
fn copy_core(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.core) {
        return;
    }
    dst[params.out_offset + core_index(id)] = src[block_index(id + params.halo)];
}

// Length of the first-derivative vector: sqrt(gx^2 + gy^2 + gz^2) (no gz in 2-D).
// gx, gy, gz are the first derivatives of the smoothed input. It is large on edges, whatever
// their direction. Example: gx = 3, gy = 4 gives 5.
@compute @workgroup_size(8, 8, 1)
fn gradient(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.core) {
        return;
    }
    let p = vec3<i32>(id + params.halo);
    let gx = first(p, 0u);
    let gy = first(p, 1u);
    var sum = gx * gx + gy * gy;
    if params.dims == 3u {
        let gz = first(p, 2u);
        sum += gz * gz;
    }
    dst[params.out_offset + core_index(id)] = sqrt(sum);
}

// Laplacian of Gaussian: sigma^2 * (dxx + dyy + dzz) (no dzz in 2-D).
// dxx.. are second derivatives of the smoothed input. It finds blobs: a bright blob of
// radius about sigma * sqrt(dims) gives a strongly negative value. sigma^2 (params.scale)
// makes the answers of different sigmas comparable.
@compute @workgroup_size(8, 8, 1)
fn laplacian(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.core) {
        return;
    }
    let p = vec3<i32>(id + params.halo);
    var sum = second(p, 0u) + second(p, 1u);
    if params.dims == 3u {
        sum += second(p, 2u);
    }
    dst[params.out_offset + core_index(id)] = params.scale * sum;
}

// Eigenvalues of sigma^2 times the Hessian, the matrix of all second and mixed derivatives
// of the smoothed input. They describe the local shape: ridge, plate or blob.
@compute @workgroup_size(8, 8, 1)
fn hessian(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.core) {
        return;
    }
    let p = vec3<i32>(id + params.halo);
    let s = params.scale;
    let xx = s * second(p, 0u);
    let yy = s * second(p, 1u);
    let xy = s * mixed(p, 0u, 1u);
    var l: vec3<f32>;
    if params.dims == 3u {
        let zz = s * second(p, 2u);
        let xz = s * mixed(p, 0u, 2u);
        let yz = s * mixed(p, 1u, 2u);
        l = eigen3(xx, yy, zz, xy, xz, yz);
    } else {
        l = vec3<f32>(eigen2(xx, xy, yy), 0.0);
    }
    store_eigen(core_index(id), l);
}

// One entry of the structure tensor before smoothing: g_i * g_j, where g is the
// first-derivative vector of the lightly smoothed input and i, j are params.pair.
// Over the whole block, because the next blur needs the neighbours of the core.
@compute @workgroup_size(8, 8, 1)
fn product(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.size) {
        return;
    }
    let p = vec3<i32>(id);
    dst[block_index(id)] = first(p, params.pair.x) * first(p, params.pair.y);
}

// Eigenvalues of the smoothed structure tensor G(sigma) * (g_i * g_j). They tell how the
// edge directions vary around a voxel: one large value = one direction (a surface), several
// large values = many directions (texture, corners). `src` holds the components one after
// the other, core voxels each, in the order xx, yy, xy (2-D) or xx, yy, zz, xy, xz, yz.
@compute @workgroup_size(8, 8, 1)
fn tensor_eigen(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id >= params.core) {
        return;
    }
    let i = core_index(id);
    let n = core_voxels();
    var l: vec3<f32>;
    if params.dims == 3u {
        l = eigen3(src[i], src[n + i], src[2u * n + i], src[3u * n + i], src[4u * n + i], src[5u * n + i]);
    } else {
        l = vec3<f32>(eigen2(src[i], src[2u * n + i], src[n + i]), 0.0);
    }
    store_eigen(i, l);
}
