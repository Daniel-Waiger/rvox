// RVox volume ray marcher. See renderer.rs for the uniform layout.

struct U {
    eye: vec4<f32>,       // xyz eye; w = 1 for orthographic
    fwd: vec4<f32>,       // unit forward (world)
    rs: vec4<f32>,        // right * half-extent (persp: tan(fov/2)*aspect)
    us: vec4<f32>,        // up * half-extent
    right: vec4<f32>,     // unit right
    up: vec4<f32>,        // unit up
    world_size: vec4<f32>,
    inv_dims: vec4<f32>,
    clip_min: vec4<f32>,
    clip_max: vec4<f32>,
    plane: vec4<f32>,     // xyz normal, w offset
    light: vec4<f32>,     // xyz dir to a far light (view space), w ambient
    light2: vec4<f32>,    // diffuse, specular, shininess, intensity
    light_pos: vec4<f32>, // xyz point light position (world), w = 1 for a point light
    bg_top: vec4<f32>,    // sRGB
    bg_bot: vec4<f32>,
    p0: vec4<f32>,        // step_world, ref_step, opacity_scale, iso_level
    p1: vec4<f32>,        // win_lo, win_inv_range, lut_len, max_steps
    p2: vec4<u32>,        // mode, jitter, lighting, srgb_target
    p3: vec4<u32>,        // width, height, linear_sampling, flags (1 plane, 2 has volume)
    ov: vec4<f32>,        // x = overlay opacity, y = 1: leave out voxels without a drawn label, z = overlay reduction, w = packed mask
    crop_x: vec4<f32>,    // three rows: volume coordinates to the unit frame of the crop region
    crop_y: vec4<f32>,
    crop_z: vec4<f32>,
    crop_lo: vec4<f32>,   // bounds in the unit frame, w = shape (0 box, 1 cylinder, 2 freeform)
    crop_hi: vec4<f32>,   // w = factor for the opacity outside, 0 = hidden
    crop_eye: vec4<f32>,  // xy = the eye across the view, z = growth from the middle to the far end
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var vol: texture_3d<f32>;
@group(0) @binding(2) var lut: texture_2d<f32>;
@group(0) @binding(3) var samp_lin: sampler;
@group(0) @binding(4) var samp_nn: sampler;
@group(0) @binding(5) var ovl: texture_3d<u32>;        // overlay: one label per voxel, 0 = none
@group(0) @binding(6) var ovl_colors: texture_2d<f32>; // 256 x 1: texel k = colour of label k

@group(0) @binding(7) var crop_mask: texture_2d<f32>;  // outline of a freeform region

// True only in the pipeline that draws the label overlay. In the other pipeline it is false, so
// that no overlay code is left in it and pictures without an overlay cost nothing extra.
override OVERLAY: bool = false;
// The same for the crop region.
override CROP: bool = false;
// Composite mode: the smallest opacity (per voxel edge) of a labelled sample at full strength.
const OVERLAY_MIN_ALPHA: f32 = 0.25;

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let x = select(-1.0, 3.0, vi == 1u);
    let y = select(-1.0, 3.0, vi == 2u);
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = x * 12.92;
    let hi = 1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(hi, lo, x <= vec3<f32>(0.0031308));
}

fn hash2(p: vec2<u32>) -> f32 {
    var s = p.x * 747796405u + p.y * 2891336453u + 12345u;
    s = s * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    let r = (w >> 22u) ^ w;
    return f32(r >> 8u) * (1.0 / 16777216.0);
}

fn sample_raw(p: vec3<f32>) -> f32 {
    if u.p3.z != 0u {
        return textureSampleLevel(vol, samp_lin, p, 0.0).r;
    }
    return textureSampleLevel(vol, samp_nn, p, 0.0).r;
}

fn win(v: f32) -> f32 {
    return clamp((v - u.p1.x) * u.p1.y, 0.0, 1.0);
}

fn sample_win(p: vec3<f32>) -> f32 {
    return win(sample_raw(p));
}

fn lut_lookup(t: f32) -> vec4<f32> {
    let n = u.p1.z;
    let x = (clamp(t, 0.0, 1.0) * (n - 1.0) + 0.5) / n;
    return textureSampleLevel(lut, samp_lin, vec2<f32>(x, 0.5), 0.0);
}

// Intensity gradient in world space (central differences, windowed values).
fn gradient(p: vec3<f32>) -> vec3<f32> {
    let d = u.inv_dims.xyz;
    let gx = sample_win(p + vec3<f32>(d.x, 0.0, 0.0)) - sample_win(p - vec3<f32>(d.x, 0.0, 0.0));
    let gy = sample_win(p + vec3<f32>(0.0, d.y, 0.0)) - sample_win(p - vec3<f32>(0.0, d.y, 0.0));
    let gz = sample_win(p + vec3<f32>(0.0, 0.0, d.z)) - sample_win(p - vec3<f32>(0.0, 0.0, d.z));
    let vox = u.world_size.xyz * d;
    return vec3<f32>(gx, gy, gz) / vox;
}

// A world direction as the viewer sees it: x to the right, y up, z towards the viewer.
fn to_view(w: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(w, u.right.xyz), dot(w, u.up.xyz), -dot(w, u.fwd.xyz));
}

// Unit direction from the sample at p (volume coordinates 0..1) to the light, in view space.
// A far light has parallel rays: the direction is the same for all samples.
// A point light: the sample is at world = (p - 0.5) * world_size (volume centre = 0), and the
// direction is normalize(light_position - world). So two samples on two sides of the light are
// lit from two sides. The brightness does not fall with the distance.
fn light_direction(p: vec3<f32>) -> vec3<f32> {
    if u.light_pos.w < 0.5 {
        return u.light.xyz;
    }
    let to_light = u.light_pos.xyz - (p - vec3<f32>(0.5)) * u.world_size.xyz;
    let len = length(to_light);
    if len < 1e-6 {
        return vec3<f32>(0.0, 0.0, 1.0); // the sample is at the light: light it from the viewer
    }
    return to_view(to_light / len);
}

// Colour of a lit sample:
//   base * (ambient + intensity * diffuse * n_dot_l) + intensity * specular * highlight
// n_dot_l   = cosine of the angle between the surface normal n and the direction l to the light
//             (1 when the surface faces the light, 0.5 at 60 degrees, 0 when it faces away).
// highlight = n_dot_h ^ shininess, h = the direction half way between l and the viewer.
// intensity = brightness of the light source; it does not change the ambient part.
fn shade(base: vec3<f32>, p: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let ambient = u.light.w;
    let diffuse = u.light2.x;
    let spec_k = u.light2.y;
    let shin = u.light2.z;
    let intensity = u.light2.w;
    let g = gradient(p);
    let gl = length(g);
    if gl < 1e-5 {
        // A flat region has no surface normal: use half of the diffuse light.
        return base * (ambient + intensity * 0.5 * diffuse);
    }
    // Normal points towards lower intensity (outwards of a dense object).
    let n_view = to_view(-g / gl);
    let v = -to_view(dir);
    var n = n_view;
    if dot(n, v) < 0.0 {
        n = -n;
    }
    let l = light_direction(p);
    let ndl = max(dot(n, l), 0.0);
    let h = normalize(l + v);
    let spec = select(0.0, pow(max(dot(n, h), 0.0), shin), ndl > 0.0);
    return base * (ambient + intensity * diffuse * ndl) + vec3<f32>(intensity * spec_k * spec);
}

// The colour (linear light, straight alpha) of the label of the voxel that holds p (volume
// coordinates 0..1). The voxel is found as with nearest sampling: index = floor(p * dims), so
// labels are never mixed. Example: 64 voxels, p.x = 0.74 gives floor(47.36) = voxel 47.
// No label, or a label without a colour, gives alpha 0.
fn label_color(p: vec3<f32>) -> vec4<f32> {
    let packed = u.ov.w > 0.5;
    let factor = i32(u.ov.z);
    var n = vec3<i32>(textureDimensions(ovl));
    if packed {
        // The final byte can contain fewer than eight voxels.
        let width = i32(round(1.0 / u.inv_dims.x));
        n.x = (width - 1) / factor + 1;
    }
    var i = vec3<i32>(floor(p * vec3<f32>(n)));
    // Anchor reduced blocks to the original voxel grid. The last block can be smaller.
    if factor > 1 {
        i = vec3<i32>(floor(p / u.inv_dims.xyz)) / vec3<i32>(factor);
    }
    i = clamp(i, vec3<i32>(0), n - vec3<i32>(1));
    var k: u32;
    if packed {
        let texel = textureLoad(ovl, vec3<i32>(i.x / 8, i.y, i.z), 0).r;
        k = (texel >> u32(i.x % 8)) & 1u;
    } else {
        k = textureLoad(ovl, i, 0).r;
    }
    return textureLoad(ovl_colors, vec2<i32>(i32(k), 0), 0); // texel 0 is transparent
}

// True when the point p (volume coordinates) is not cut away by the clip box or the clip plane.
fn kept(p: vec3<f32>) -> bool {
    if any(p < u.clip_min.xyz) || any(p > u.clip_max.xyz) {
        return false;
    }
    if (u.p3.w & 1u) == 0u {
        return true;
    }
    return dot(u.plane.xyz, (p - vec3<f32>(0.5)) * u.world_size.xyz) <= u.plane.w;
}

// The place of p (volume coordinates) in the unit frame of the crop region: -1..1 on each axis.
fn crop_place(p: vec3<f32>) -> vec3<f32> {
    let h = vec4<f32>(p, 1.0);
    return vec3<f32>(dot(u.crop_x, h), dot(u.crop_y, h), dot(u.crop_z, h));
}

// True when p is in the crop region.
fn in_crop(p: vec3<f32>) -> bool {
    let q = crop_place(p);
    if abs(q.z) > 1.0 {
        return false;
    }
    if u.crop_lo.w < 0.5 {
        return abs(q.x) <= 1.0 && abs(q.y) <= 1.0;
    }
    if u.crop_lo.w < 1.5 {
        return dot(q.xy, q.xy) <= 1.0;
    }
    // Along the line of sight into the plane of the outline (see rvox-core/src/crop.rs).
    let m = u.crop_eye.xy + (q.xy - u.crop_eye.xy) / (1.0 + q.z * u.crop_eye.z);
    if abs(m.x) > 1.0 || abs(m.y) > 1.0 {
        return false;
    }
    return textureSampleLevel(crop_mask, samp_lin, m * 0.5 + vec2<f32>(0.5), 0.0).r >= 0.5;
}

// The outside of the crop region is hidden (and not only dimmed).
fn crop_hides() -> bool {
    return u.crop_hi.w <= 0.0;
}

// With a hidden outside the ray is cut to the box or the cylinder before it starts, so that only
// a freeform region needs a test for each sample.
fn cropped(p: vec3<f32>) -> bool {
    return crop_hides() && u.crop_lo.w > 1.5 && !in_crop(p);
}

// The part of the ray o + t * d (volume coordinates) that can be in the crop region.
fn crop_range(o: vec3<f32>, d: vec3<f32>) -> vec2<f32> {
    let a = crop_place(o);
    var b = crop_place(o + d) - a;
    b = select(b, vec3<f32>(1e-8), abs(b) < vec3<f32>(1e-8));
    let p = (u.crop_lo.xyz - a) / b;
    let q = (u.crop_hi.xyz - a) / b;
    let lo = min(p, q);
    let hi = max(p, q);
    var r = vec2<f32>(max(max(lo.x, lo.y), lo.z), min(min(hi.x, hi.y), hi.z));
    if u.crop_lo.w > 0.5 && u.crop_lo.w < 1.5 {
        // |a.xy + t * b.xy| = 1
        let aa = max(dot(b.xy, b.xy), 1e-12);
        let bb = dot(a.xy, b.xy);
        let root = bb * bb - aa * (dot(a.xy, a.xy) - 1.0);
        if root < 0.0 {
            return vec2<f32>(1.0, 0.0);
        }
        r = vec2<f32>(max(r.x, (-bb - sqrt(root)) / aa), min(r.y, (-bb + sqrt(root)) / aa));
    }
    return r;
}

// With "labelled only" (u.ov.y = 1) a voxel whose label is not drawn is left out of the picture.
fn left_out(p: vec3<f32>) -> bool {
    return u.ov.y > 0.5 && label_color(p).a == 0.0;
}

// Label colour of an isosurface at the hit point p. The surface lies between voxel centres, so p
// can be in the unlabelled voxel just outside a labelled object. Then look one voxel inwards:
//   q = p + normalize(g) / dims
// g = change of the intensity over one voxel along x, y and z (it points into a dense object),
// dims = number of voxels, so q is one voxel from p, measured in voxels.
// Example: a surface that faces +x has normalize(g) = (-1, 0, 0): q is one voxel towards -x.
fn surface_label(p: vec3<f32>) -> vec4<f32> {
    let here = label_color(p);
    if here.a > 0.0 {
        return here;
    }
    let g = gradient(p) * (u.world_size.xyz * u.inv_dims.xyz); // per voxel instead of per world unit
    if length(g) < 1e-5 {
        return here;
    }
    let q = p + normalize(g) * u.inv_dims.xyz;
    if !kept(q) {
        return here;
    }
    return label_color(q);
}

// MIP, minimum and average: tint the grey result c of a ray with the colour of the first
// labelled voxel on that ray (mark; alpha 0 when there was none).
//   result = c + s * (label - c),   s = overlay opacity * alpha of the label colour
// s = 0 keeps the grey picture, s = 1 shows the plain label colour. Example: s = 0.5, grey 0.2,
// label red (1, 0, 0) gives (0.6, 0.1, 0.1).
fn tint(c: vec3<f32>, mark: vec4<f32>) -> vec3<f32> {
    if OVERLAY {
        return mix(c, mark.rgb, u.ov.x * mark.a);
    }
    return c;
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let w = f32(u.p3.x);
    let h = f32(u.p3.y);
    let fy = clamp(frag.y / h, 0.0, 1.0);
    let bg = srgb_to_linear(mix(u.bg_top.xyz, u.bg_bot.xyz, fy));
    var out_c = bg;

    if (u.p3.w & 2u) != 0u {
        let ndc = vec2<f32>(2.0 * frag.x / w - 1.0, 1.0 - 2.0 * frag.y / h);
        var o: vec3<f32>;
        var d: vec3<f32>;
        if u.eye.w > 0.5 {
            o = u.eye.xyz + ndc.x * u.rs.xyz + ndc.y * u.us.xyz;
            d = u.fwd.xyz;
        } else {
            o = u.eye.xyz;
            d = normalize(u.fwd.xyz + ndc.x * u.rs.xyz + ndc.y * u.us.xyz);
        }
        out_c = trace(o, d, bg, vec2<u32>(u32(frag.x), u32(frag.y)));
    }

    if u.p2.w != 0u {
        out_c = linear_to_srgb(out_c);
    }
    return vec4<f32>(clamp(out_c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

fn trace(o: vec3<f32>, d: vec3<f32>, bg: vec3<f32>, pix: vec2<u32>) -> vec3<f32> {
    let size = u.world_size.xyz;
    let o_uvw = o / size + vec3<f32>(0.5);
    var d_uvw = d / size;
    d_uvw = select(d_uvw, vec3<f32>(1e-8), abs(d_uvw) < vec3<f32>(1e-8));
    let inv = 1.0 / d_uvw;
    let ta = (u.clip_min.xyz - o_uvw) * inv;
    let tb = (u.clip_max.xyz - o_uvw) * inv;
    let tmn = min(ta, tb);
    let tmx = max(ta, tb);
    var t0 = max(max(tmn.x, tmn.y), max(tmn.z, 0.0));
    var t1 = min(min(tmx.x, tmx.y), tmx.z);

    if (u.p3.w & 1u) != 0u {
        let n = u.plane.xyz;
        let dn = dot(n, d);
        let dof = dot(n, o) - u.plane.w; // keep dof + t*dn <= 0
        if abs(dn) < 1e-7 {
            if dof > 0.0 { t1 = t0 - 1.0; }
        } else {
            let tc = -dof / dn;
            if dn > 0.0 { t1 = min(t1, tc); } else { t0 = max(t0, tc); }
        }
    }
    if CROP {
        if crop_hides() {
            let r = crop_range(o_uvw, d_uvw);
            t0 = max(t0, r.x);
            t1 = min(t1, r.y);
        }
    }
    if !(t1 > t0) {
        return bg;
    }

    let step_w = u.p0.x;
    let ref_step = u.p0.y;
    let opacity_scale = u.p0.z;
    let iso = u.p0.w;
    let max_steps = i32(u.p1.w);
    let mode = u.p2.x;
    let lighting = u.p2.z != 0u;

    let dt = max(step_w, (t1 - t0) / u.p1.w);
    let jit = select(0.5, hash2(pix), u.p2.y != 0u);
    var t = t0 + jit * dt;

    if mode == 0u {
        var col = vec3<f32>(0.0);
        var acc = 0.0;
        let ratio = dt / ref_step;
        for (var i = 0; i < max_steps; i++) {
            if t >= t1 { break; }
            let p = o_uvw + d_uvw * t;
            let l = lut_lookup(sample_win(p));
            var a = clamp(l.a * opacity_scale, 0.0, 1.0);
            var rgb = l.rgb;
            if OVERLAY {
                // A labelled sample takes the label colour, and is at least faintly opaque:
                //   s      = overlay opacity * alpha of the label colour   (the strength, 0..1)
                //   colour = tf + s * (label - tf)
                //   a      = a_tf + s * (max(a_tf, 0.25) - a_tf)
                // tf and a_tf are the colour and opacity of the transfer function, so that a
                // labelled object shows where the data is dim. Example: a_tf = 0.05 and s = 1
                // give a = 0.25; after 4 such voxels 1 - 0.75^4 = 68 % of the light is label.
                let label = label_color(p);
                let s = u.ov.x * label.a;
                rgb = mix(rgb, label.rgb, s);
                a = mix(a, max(a, OVERLAY_MIN_ALPHA), s);
                if u.ov.y > 0.5 && label.a == 0.0 { a = 0.0; }
            }
            if CROP {
                if u.crop_hi.w > 0.0 {
                    if !in_crop(p) { a *= u.crop_hi.w; }
                } else if cropped(p) {
                    a = 0.0;
                }
            }
            if a > 0.002 {
                let ac = 1.0 - pow(max(1.0 - a, 1e-6), ratio);
                var c = rgb;
                if lighting { c = shade(c, p, d); }
                col += (1.0 - acc) * ac * c;
                acc += (1.0 - acc) * ac;
                if acc > 0.99 { break; }
            }
            t += dt;
        }
        return col + (1.0 - acc) * bg;
    } else if mode == 1u || mode == 2u {
        var best = select(2.0, -1.0, mode == 1u);
        var mark = vec4<f32>(0.0);
        for (var i = 0; i < max_steps; i++) {
            if t >= t1 { break; }
            let p = o_uvw + d_uvw * t;
            if OVERLAY {
                if left_out(p) { t += dt; continue; }
            }
            if CROP {
                if cropped(p) { t += dt; continue; }
            }
            let v = sample_raw(p);
            if OVERLAY {
                if mark.a == 0.0 { mark = label_color(p); }
            }
            best = select(min(best, v), max(best, v), mode == 1u);
            t += dt;
        }
        if best < -0.5 || best > 1.5 { return bg; }
        let tw = win(best);
        if mode == 2u { return tint(lut_lookup(tw).rgb, mark); }
        // Air (below the window) shows the background instead of an opaque box.
        return tint(mix(bg, lut_lookup(tw).rgb, smoothstep(0.0, 0.03, tw)), mark);
    } else if mode == 3u {
        var sum = 0.0;
        var cnt = 0.0;
        var mark = vec4<f32>(0.0);
        for (var i = 0; i < max_steps; i++) {
            if t >= t1 { break; }
            let p = o_uvw + d_uvw * t;
            if OVERLAY {
                if left_out(p) { t += dt; continue; }
            }
            if CROP {
                if cropped(p) { t += dt; continue; }
            }
            sum += sample_raw(p);
            if OVERLAY {
                if mark.a == 0.0 { mark = label_color(p); }
            }
            cnt += 1.0;
            t += dt;
        }
        if cnt < 0.5 { return bg; }
        let ta = win(sum / cnt);
        return tint(mix(bg, lut_lookup(ta).rgb, smoothstep(0.0, 0.03, ta)), mark);
    } else {
        for (var i = 0; i < max_steps; i++) {
            if t >= t1 { break; }
            let v = sample_win(o_uvw + d_uvw * t);
            var hit = v >= iso;
            if OVERLAY {
                if hit && u.ov.y > 0.5 { hit = surface_label(o_uvw + d_uvw * t).a > 0.0; }
            }
            if CROP {
                if hit && cropped(o_uvw + d_uvw * t) { hit = false; }
            }
            if hit {
                var lo = max(t - dt, t0);
                var hi = t;
                // No refinement when the step before is above the level too: then the surface
                // is where the drawn labels begin, inside voxels that are left out.
                var refine = i > 0;
                if OVERLAY {
                    if refine && u.ov.y > 0.5 { refine = sample_win(o_uvw + d_uvw * lo) < iso; }
                }
                if CROP {
                    if refine && cropped(o_uvw + d_uvw * lo) { refine = false; }
                }
                if refine {
                    for (var k = 0; k < 6; k++) {
                        let m = 0.5 * (lo + hi);
                        if sample_win(o_uvw + d_uvw * m) >= iso { hi = m; } else { lo = m; }
                    }
                }
                let p = o_uvw + d_uvw * hi;
                var c = lut_lookup(iso).rgb;
                if OVERLAY {
                    let label = surface_label(p);
                    c = mix(c, label.rgb, u.ov.x * label.a);
                }
                if lighting { c = shade(c, p, d); }
                return c;
            }
            t += dt;
        }
        return bg;
    }
}
