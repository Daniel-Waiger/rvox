//! rvox-anim: the "flight recorder", i.e. keyframe animation logic for RVox.
//!
//! Pure maths: no rendering and no I/O. The data types live in
//! [`rvox_core::anim`] ([`Animation`], [`Keyframe`], [`Easing`]); this crate
//! supplies behaviour.
//!
//! # Usage overview
//!
//! * **Sampling**: [`sample`]`(&anim, t)` returns an [`AnimState`] (camera,
//!   clip box, clip plane) or `None` for an empty animation. `t` is clamped to
//!   `[0, duration]`, or wrapped when `anim.looped`. NaN `t` is treated as 0.
//!   Keyframes must be sorted by time (all editing functions keep them so;
//!   call [`sort`] after mutating `keyframes` directly).
//! * **Interpolation**: rotation is a shortest-path slerp; the camera target
//!   follows a Catmull-Rom spline through neighbouring keyframes (chord
//!   tangents at the ends, so a two-keyframe animation is a plain lerp);
//!   distance is interpolated in log space; fov, clip box and plane offset are
//!   lerped; plane normal is slerped. `projection` and `enabled` flags take
//!   the value of the keyframe being left. `Easing::Smooth` applies smoothstep
//!   to the segment parameter of the keyframe being left.
//! * **Editing**: [`insert_keyframe`] (sorted, replaces a keyframe within 1 ms),
//!   [`remove_keyframe`], [`move_keyframe`], [`scale_duration`], [`sort`].
//! * **Playback / export**: [`Player`] (`advance(&mut self, anim, dt)`), or for
//!   offline export [`frame_count`], [`frame_time`] and [`frames`]. A looped
//!   animation omits the duplicate last frame, so the frame after the final
//!   one is the first.
//! * **Generators**: [`turntable`], [`rock`], [`clip_sweep`], and [`append`]
//!   to chain pieces into one animation.
//!
//! ```
//! use rvox_anim::*;
//! use rvox_core::CameraState;
//! use rvox_core::glam::Vec3;
//! let anim = turntable(&CameraState::default(), Vec3::Y, 1.0, 4.0);
//! assert!(anim.looped);
//! let n = frame_count(&anim); // 120 frames at 30 fps
//! assert_eq!(n, 120);
//! let mut player = Player { playing: true, ..Player::default() };
//! let state = player.advance(&anim, 1.0 / 30.0);
//! assert!(state.is_some());
//! ```

use rvox_core::anim::{Animation, Easing, Keyframe};
use rvox_core::glam::{Quat, Vec3};
use rvox_core::{CameraState, ClipBox, ClipPlane, Lighting};

/// Keyframes closer in time than this (seconds) count as the same time.
pub const TIME_EPS: f32 = 1e-3;

/// Everything an animation drives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnimState {
    pub camera: CameraState,
    pub clip_box: ClipBox,
    pub clip_plane: ClipPlane,
    /// The light, or `None` when the animation does not set it (leave the light as it is).
    pub lighting: Option<Lighting>,
}

impl From<&Keyframe> for AnimState {
    fn from(k: &Keyframe) -> Self {
        Self { camera: k.camera, clip_box: k.clip_box, clip_plane: k.clip_plane, lighting: k.lighting }
    }
}

fn keyframe_from(state: &AnimState, time: f32, easing: Easing) -> Keyframe {
    Keyframe {
        time,
        camera: state.camera,
        clip_box: state.clip_box,
        clip_plane: state.clip_plane,
        easing,
        lighting: state.lighting,
    }
}

/// The light between two keyframes, at the share `u` (0..1) of the way from the first to
/// the second.
///
/// Every number of the light (intensity, ambient, diffuse, specular, shininess) moves in a
/// straight line: `value = a + (b - a) * u`. Example: intensity 1.0 and 2.0, a quarter of
/// the way: 1.0 + (2.0 - 1.0) * 0.25 = 1.25. The direction turns along the shortest arc
/// between the two directions, at an even rate.
///
/// What cannot be blended is taken from the first keyframe until the second is reached:
/// on / off, what the light is fixed to (camera or specimen), and far light / point light.
/// When the two keyframes fix the light to different things, the direction also stays that
/// of the first, because the two directions are not in the same space.
///
/// When only one of the keyframes has a light, that light is used; with none, `None`.
fn interp_lighting(a: Option<Lighting>, b: Option<Lighting>, u: f32) -> Option<Lighting> {
    let (a, b) = match (a, b) {
        (None, None) => return None,
        (Some(l), None) | (None, Some(l)) => return Some(l),
        (Some(a), Some(b)) => (a, b),
    };
    Some(Lighting {
        enabled: a.enabled,
        ambient: lerp(a.ambient, b.ambient, u),
        diffuse: lerp(a.diffuse, b.diffuse, u),
        specular: lerp(a.specular, b.specular, u),
        shininess: lerp(a.shininess, b.shininess, u),
        light_dir: if a.space == b.space { slerp_dir(a.light_dir, b.light_dir, u) } else { a.light_dir },
        intensity: lerp(a.intensity, b.intensity, u),
        space: a.space,
        point_distance: match (a.point_distance, b.point_distance) {
            (Some(x), Some(y)) => Some(lerp(x, y, u)),
            _ => a.point_distance,
        },
    })
}

fn clean_time(t: f32) -> f32 {
    if t.is_finite() { t.max(0.0) } else { 0.0 }
}

fn norm_quat(q: Quat) -> Quat {
    let l2 = q.length_squared();
    if l2.is_finite() && l2 > 1e-12 { q * l2.sqrt().recip() } else { Quat::IDENTITY }
}

fn norm_or(v: Vec3, fallback: Vec3) -> Vec3 {
    let l2 = v.length_squared();
    if l2.is_finite() && l2 > 1e-12 { v * l2.sqrt().recip() } else { fallback }
}

fn lerp(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

fn smoothstep(u: f32) -> f32 {
    u * u * (3.0 - 2.0 * u)
}

/// Shortest-path, normalised, sign-corrected slerp.
fn slerp_quat(a: Quat, b: Quat, u: f32) -> Quat {
    let a = norm_quat(a);
    let mut b = norm_quat(b);
    let mut d = a.dot(b);
    if d < 0.0 {
        b = -b;
        d = -d;
    }
    if d > 0.9995 {
        return norm_quat(a * (1.0 - u) + b * u);
    }
    let theta = d.clamp(-1.0, 1.0).acos();
    let s = theta.sin();
    if s.abs() < 1e-6 {
        return a;
    }
    norm_quat(a * (((1.0 - u) * theta).sin() / s) + b * ((u * theta).sin() / s))
}

/// Slerp of two direction vectors (nlerp when nearly parallel).
fn slerp_dir(a: Vec3, b: Vec3, u: f32) -> Vec3 {
    let a = norm_or(a, Vec3::Z);
    let b = norm_or(b, Vec3::Z);
    let d = a.dot(b).clamp(-1.0, 1.0);
    if d > 0.9995 {
        return norm_or(a * (1.0 - u) + b * u, a);
    }
    if d < -0.9995 {
        return if u < 0.5 { a } else { b };
    }
    let theta = d.acos();
    let s = theta.sin();
    norm_or(a * (((1.0 - u) * theta).sin() / s) + b * ((u * theta).sin() / s), a)
}

fn hermite(p1: Vec3, m1: Vec3, p2: Vec3, m2: Vec3, u: f32) -> Vec3 {
    let u2 = u * u;
    let u3 = u2 * u;
    p1 * (2.0 * u3 - 3.0 * u2 + 1.0) + m1 * (u3 - 2.0 * u2 + u) + p2 * (-2.0 * u3 + 3.0 * u2) + m2 * (u3 - u2)
}

fn interp_segment(prev: Option<&Keyframe>, k0: &Keyframe, k1: &Keyframe, next: Option<&Keyframe>, u: f32) -> AnimState {
    let u = if u.is_finite() { u.clamp(0.0, 1.0) } else { 0.0 };
    if u <= 0.0 {
        return AnimState::from(k0);
    }
    let u = match k0.easing {
        Easing::Linear => u,
        Easing::Smooth => smoothstep(u),
    };
    let (c0, c1) = (&k0.camera, &k1.camera);

    let chord = c1.target - c0.target;
    let m0 = prev.map_or(chord, |p| (c1.target - p.camera.target) * 0.5);
    let m1 = next.map_or(chord, |n| (n.camera.target - c0.target) * 0.5);
    let mut target = hermite(c0.target, m0, c1.target, m1, u);
    if !target.is_finite() {
        target = c0.target.lerp(c1.target, u);
    }

    let distance = if c0.distance > 0.0 && c1.distance > 0.0 && c0.distance.is_finite() && c1.distance.is_finite() {
        lerp(c0.distance.ln(), c1.distance.ln(), u).exp()
    } else {
        lerp(c0.distance, c1.distance, u)
    };

    let camera = CameraState {
        target,
        rotation: slerp_quat(c0.rotation, c1.rotation, u),
        distance,
        fov_y_deg: lerp(c0.fov_y_deg, c1.fov_y_deg, u),
        projection: c0.projection,
    };
    let clip_box = ClipBox { min: k0.clip_box.min.lerp(k1.clip_box.min, u), max: k0.clip_box.max.lerp(k1.clip_box.max, u) };
    let clip_plane = ClipPlane {
        enabled: k0.clip_plane.enabled,
        normal: slerp_dir(k0.clip_plane.normal, k1.clip_plane.normal, u),
        offset: lerp(k0.clip_plane.offset, k1.clip_plane.offset, u),
    };
    AnimState { camera, clip_box, clip_plane, lighting: interp_lighting(k0.lighting, k1.lighting, u) }
}

/// Sample the animation at time `t` seconds. See the crate docs.
pub fn sample(anim: &Animation, t: f32) -> Option<AnimState> {
    let ks = &anim.keyframes;
    let first = ks.first()?;
    if ks.len() == 1 {
        return Some(AnimState::from(first));
    }
    let dur = anim.duration();
    let mut t = if t.is_finite() { t } else { 0.0 };
    if anim.looped && dur > 0.0 {
        t = t.rem_euclid(dur);
    }
    let t = t.clamp(0.0, dur);
    if t <= first.time {
        return Some(AnimState::from(first));
    }
    // Index of the last keyframe with time <= t (>= 0 because t > first.time).
    let i = ks.partition_point(|k| k.time <= t).saturating_sub(1);
    if i + 1 >= ks.len() {
        return ks.last().map(AnimState::from);
    }
    let (k0, k1) = (&ks[i], &ks[i + 1]);
    let dt = k1.time - k0.time;
    let u = if dt > 1e-9 { (t - k0.time) / dt } else { 1.0 };
    let prev = if i > 0 { Some(&ks[i - 1]) } else { None };
    Some(interp_segment(prev, k0, k1, ks.get(i + 2), u))
}

// ---------------------------------------------------------------- editing

/// Sort keyframes by time (stable).
pub fn sort(anim: &mut Animation) {
    anim.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
}

/// Insert a keyframe keeping time order. A keyframe within 1 ms of `kf.time`
/// is replaced. Returns the index of the inserted keyframe.
pub fn insert_keyframe(anim: &mut Animation, mut kf: Keyframe) -> usize {
    kf.time = clean_time(kf.time);
    if let Some(i) = anim.keyframes.iter().position(|k| (k.time - kf.time).abs() < TIME_EPS) {
        anim.keyframes[i] = kf;
        return i;
    }
    let i = anim.keyframes.partition_point(|k| k.time <= kf.time);
    anim.keyframes.insert(i, kf);
    i
}

/// Remove keyframe `index`. Returns false when out of range.
pub fn remove_keyframe(anim: &mut Animation, index: usize) -> bool {
    if index < anim.keyframes.len() {
        anim.keyframes.remove(index);
        true
    } else {
        false
    }
}

/// Move keyframe `index` to `new_time` (clamped to >= 0), re-sorting.
/// Returns its new index (replacing any keyframe within 1 ms of the new time).
/// An out-of-range index changes nothing and is returned unchanged.
pub fn move_keyframe(anim: &mut Animation, index: usize, new_time: f32) -> usize {
    if index >= anim.keyframes.len() {
        return index;
    }
    let mut kf = anim.keyframes.remove(index);
    kf.time = new_time;
    insert_keyframe(anim, kf)
}

/// Rescale all keyframe times so the duration becomes `new_duration`.
/// No-op when the current duration is zero or `new_duration` is invalid/negative.
pub fn scale_duration(anim: &mut Animation, new_duration: f32) {
    let old = anim.duration();
    if old.is_nan() || old <= 0.0 || !new_duration.is_finite() || new_duration < 0.0 {
        return;
    }
    let f = new_duration / old;
    for k in &mut anim.keyframes {
        k.time *= f;
    }
    if let Some(last) = anim.keyframes.iter_mut().max_by(|a, b| a.time.total_cmp(&b.time)) {
        last.time = new_duration;
    }
}

// ----------------------------------------------------------------- frames

fn valid_fps(anim: &Animation) -> Option<f32> {
    (anim.fps.is_finite() && anim.fps > 0.0).then_some(anim.fps)
}

/// Number of frames: `floor(duration * fps) + 1`, 0 when empty. A looped
/// animation omits the duplicate last frame (at least one frame remains).
/// Invalid fps gives a single frame.
pub fn frame_count(anim: &Animation) -> usize {
    if anim.keyframes.is_empty() {
        return 0;
    }
    let Some(fps) = valid_fps(anim) else { return 1 };
    let steps = (anim.duration() * fps + 1e-3).floor();
    let steps = if steps.is_finite() && steps > 0.0 { steps as usize } else { 0 };
    if anim.looped { steps.max(1) } else { steps + 1 }
}

/// Time in seconds of frame `i` (clamped to the duration).
pub fn frame_time(anim: &Animation, i: usize) -> f32 {
    match valid_fps(anim) {
        Some(fps) => (i as f32 / fps).min(anim.duration()),
        None => 0.0,
    }
}

/// Iterate over the state of every frame.
pub fn frames(anim: &Animation) -> impl Iterator<Item = AnimState> + '_ {
    (0..frame_count(anim)).filter_map(move |i| sample(anim, frame_time(anim, i)))
}

// ------------------------------------------------------------- generators

fn rotated(base: &CameraState, axis: Vec3, angle: f32) -> CameraState {
    let q = Quat::from_axis_angle(axis, angle);
    CameraState { rotation: norm_quat(q * base.rotation), ..*base }
}

fn finite_duration(d: f32) -> f32 {
    if d.is_finite() { d.max(0.0) } else { 0.0 }
}

fn kf_at_camera(camera: CameraState, time: f32) -> Keyframe {
    Keyframe {
        time,
        camera,
        clip_box: ClipBox::default(),
        clip_plane: ClipPlane::default(),
        easing: Easing::Linear,
        lighting: None,
    }
}

/// Orbit the camera around `axis_world` through `base.target` by exactly
/// `turns * 360` degrees at constant angular speed (Linear easing, keyframes
/// at most 60 degrees apart). Looped when `turns` is a whole number.
pub fn turntable(base: &CameraState, axis_world: Vec3, turns: f32, duration: f32) -> Animation {
    let axis = norm_or(axis_world, Vec3::Y);
    let turns = if turns.is_finite() { turns } else { 0.0 };
    let duration = finite_duration(duration);
    let total = turns * std::f32::consts::TAU;
    let n = ((turns.abs() * 6.0 - 1e-4).ceil().max(1.0)) as usize;
    let keyframes = (0..=n)
        .map(|k| {
            let s = k as f32 / n as f32;
            kf_at_camera(rotated(base, axis, total * s), duration * s)
        })
        .collect();
    Animation { keyframes, looped: turns != 0.0 && turns.fract() == 0.0, ..Animation::default() }
}

/// Rock the camera back and forth: rotation angle
/// `amplitude_deg * sin(2 pi cycles s)` about `axis_world`. Looped when
/// `cycles` is a whole number.
pub fn rock(base: &CameraState, axis_world: Vec3, amplitude_deg: f32, cycles: f32, duration: f32) -> Animation {
    let axis = norm_or(axis_world, Vec3::Y);
    let amp = if amplitude_deg.is_finite() { amplitude_deg.clamp(-180.0, 180.0).to_radians() } else { 0.0 };
    let cycles = if cycles.is_finite() { cycles.max(0.0) } else { 0.0 };
    let duration = finite_duration(duration);
    let n = ((cycles * 32.0).ceil().max(1.0)) as usize;
    let keyframes = (0..=n)
        .map(|k| {
            let s = k as f32 / n as f32;
            let angle = amp * (std::f32::consts::TAU * cycles * s).sin();
            kf_at_camera(rotated(base, axis, angle), duration * s)
        })
        .collect();
    Animation { keyframes, looped: cycles > 0.0 && cycles.fract() == 0.0, ..Animation::default() }
}

/// Sweep the clip box's *min* face on `axis` (0=x, 1=y, 2=z; larger values are
/// treated as 2) from `from` to `to` over `duration`, everything else held at `base`.
pub fn clip_sweep(base: &AnimState, axis: usize, from: f32, to: f32, duration: f32) -> Animation {
    let axis = axis.min(2);
    let clean = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let make = |time: f32, v: f32| {
        let mut st = *base;
        st.clip_box.min[axis] = v;
        keyframe_from(&st, time, Easing::Linear)
    };
    Animation {
        keyframes: vec![make(0.0, clean(from)), make(finite_duration(duration), clean(to))],
        ..Animation::default()
    }
}

/// Append `b` after `a`: `b`'s keyframe times are offset by `a`'s duration.
/// If `b`'s first keyframe lands within 1 ms of `a`'s last, it replaces it.
/// `a`'s fps and looped flag are kept.
pub fn append(a: &mut Animation, b: &Animation) {
    let offset = a.duration();
    for k in &b.keyframes {
        let mut k = *k;
        k.time = clean_time(k.time) + offset;
        insert_keyframe(a, k);
    }
}

// ----------------------------------------------------------------- player

/// Simple playback clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub playing: bool,
    /// Current time in seconds.
    pub time: f32,
    /// Playback speed multiplier (negative plays backwards).
    pub speed: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self { playing: false, time: 0.0, speed: 1.0 }
    }
}

impl Player {
    /// Advance by `dt` real seconds (when playing) and return the state at the
    /// new time. Looped animations wrap; others stop (`playing = false`) at
    /// either end. `None` for an empty animation.
    pub fn advance(&mut self, anim: &Animation, dt: f32) -> Option<AnimState> {
        if !self.time.is_finite() {
            self.time = 0.0;
        }
        if self.playing && dt.is_finite() && self.speed.is_finite() {
            let dur = anim.duration();
            let t = self.time + dt * self.speed;
            if anim.looped && dur > 0.0 {
                self.time = t.rem_euclid(dur);
            } else if t >= dur {
                self.time = dur;
                self.playing = false;
            } else if t <= 0.0 {
                self.time = 0.0;
                self.playing = false;
            } else {
                self.time = t;
            }
        }
        sample(anim, self.time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Projection;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
        fn vec(&mut self, s: f32) -> Vec3 {
            Vec3::new(self.next() - 0.5, self.next() - 0.5, self.next() - 0.5) * s
        }
        fn quat(&mut self) -> Quat {
            norm_quat(Quat::from_xyzw(self.next() - 0.5, self.next() - 0.5, self.next() - 0.5, self.next() - 0.5))
        }
    }

    fn kf(time: f32, rng: &mut Rng) -> Keyframe {
        let camera = CameraState {
            target: rng.vec(2.0),
            rotation: rng.quat(),
            distance: 1.0 + rng.next() * 3.0,
            fov_y_deg: 20.0 + rng.next() * 30.0,
            projection: Projection::Perspective,
        };
        let a = rng.vec(0.5) + Vec3::splat(0.5);
        let clip_box = ClipBox { min: a * 0.5, max: a * 0.5 + Vec3::splat(0.5) };
        let clip_plane = ClipPlane { enabled: true, normal: norm_or(rng.vec(2.0), Vec3::Z), offset: rng.next() };
        Keyframe { time, camera, clip_box, clip_plane, easing: Easing::Smooth, lighting: None }
    }

    fn random_anim(seed: u64, n: usize) -> Animation {
        let mut rng = Rng(seed);
        let mut t = 0.0;
        let mut keyframes = Vec::new();
        for _ in 0..n {
            keyframes.push(kf(t, &mut rng));
            t += 1.0 + rng.next();
        }
        Animation { keyframes, fps: 30.0, looped: false }
    }

    fn finite(s: &AnimState) -> bool {
        let c = &s.camera;
        c.target.is_finite()
            && c.rotation.is_finite()
            && c.distance.is_finite()
            && c.fov_y_deg.is_finite()
            && s.clip_box.min.is_finite()
            && s.clip_box.max.is_finite()
            && s.clip_plane.normal.is_finite()
            && s.clip_plane.offset.is_finite()
    }

    #[test]
    fn empty_and_single() {
        let mut a = Animation::default();
        assert!(sample(&a, 1.0).is_none());
        assert_eq!(frame_count(&a), 0);
        assert_eq!(frames(&a).count(), 0);
        let k = kf(0.0, &mut Rng(1));
        a.keyframes.push(k);
        assert_eq!(sample(&a, 5.0).unwrap().camera, k.camera);
        assert_eq!(frame_count(&a), 1);
    }

    #[test]
    fn exact_at_keyframes() {
        let a = random_anim(7, 6);
        for k in &a.keyframes {
            let s = sample(&a, k.time).unwrap();
            assert!((s.camera.target - k.camera.target).length() < 1e-5);
            assert!((s.camera.distance - k.camera.distance).abs() < 1e-5);
            assert!(s.camera.rotation.angle_between(k.camera.rotation) < 1e-3);
            assert_eq!(s.clip_box, k.clip_box);
        }
        // Clamping outside the range.
        assert_eq!(sample(&a, -3.0).unwrap().camera.target, a.keyframes[0].camera.target);
        assert_eq!(sample(&a, 1e9).unwrap().camera.target, a.keyframes[5].camera.target);
    }

    #[test]
    fn continuity_random() {
        for seed in 1..40u64 {
            let a = random_anim(seed * 977, 2 + (seed as usize % 6));
            let dur = a.duration();
            let mut prev = sample(&a, 0.0).unwrap();
            let mut t = 0.0;
            while t < dur {
                t += 0.01;
                let s = sample(&a, t).unwrap();
                assert!(finite(&s));
                assert!((s.camera.target - prev.camera.target).length() < 0.2, "seed {seed} t {t}");
                assert!(s.camera.rotation.angle_between(prev.camera.rotation) < 0.1, "seed {seed} t {t}");
                assert!((s.camera.distance - prev.camera.distance).abs() < 0.2);
                assert!((s.clip_box.min - prev.clip_box.min).length() < 0.1);
                prev = s;
            }
        }
    }

    #[test]
    fn rotation_takes_short_way_with_sign_flip() {
        let q0 = Quat::from_rotation_y(0.1);
        let q1 = -Quat::from_rotation_y(0.3); // same rotation, flipped sign
        let mut rng = Rng(3);
        let mut k0 = kf(0.0, &mut rng);
        let mut k1 = kf(1.0, &mut rng);
        k0.camera.rotation = q0;
        k1.camera.rotation = q1;
        k0.easing = Easing::Linear;
        let a = Animation { keyframes: vec![k0, k1], ..Animation::default() };
        let mid = sample(&a, 0.5).unwrap().camera.rotation;
        assert!(mid.angle_between(Quat::from_rotation_y(0.2)) < 1e-4);
    }

    #[test]
    fn coincident_keyframes_no_blowup() {
        let mut rng = Rng(5);
        let mut base = kf(0.0, &mut rng);
        base.camera.target = Vec3::ONE;
        let mut keyframes = vec![base];
        for i in 1..4 {
            let mut k = base;
            k.time = i as f32;
            keyframes.push(k);
        }
        let a = Animation { keyframes, ..Animation::default() };
        for i in 0..=300 {
            let s = sample(&a, i as f32 * 0.01).unwrap();
            assert!((s.camera.target - Vec3::ONE).length() < 1e-5);
        }
    }

    #[test]
    fn easing_and_flags() {
        let mut rng = Rng(9);
        let mut k0 = kf(0.0, &mut rng);
        let mut k1 = kf(2.0, &mut rng);
        k0.camera.projection = Projection::Orthographic;
        k1.camera.projection = Projection::Perspective;
        k0.clip_plane.enabled = false;
        k1.clip_plane.enabled = true;
        k0.camera.target = Vec3::ZERO;
        k1.camera.target = Vec3::X * 2.0;
        k0.easing = Easing::Linear;
        let a = Animation { keyframes: vec![k0, k1], ..Animation::default() };
        let s = sample(&a, 0.5).unwrap();
        assert_eq!(s.camera.projection, Projection::Orthographic);
        assert!(!s.clip_plane.enabled);
        assert!((s.camera.target.x - 0.5).abs() < 1e-5);
        let mut b = a.clone();
        b.keyframes[0].easing = Easing::Smooth;
        // smoothstep(0.25) = 0.15625
        assert!((sample(&b, 0.5).unwrap().camera.target.x - 0.3125).abs() < 1e-5);
        assert_eq!(sample(&b, 2.0).unwrap().camera.projection, Projection::Perspective);
    }

    #[test]
    fn degenerate_inputs() {
        let mut a = random_anim(11, 4);
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
            assert!(finite(&sample(&a, t).unwrap()));
        }
        // duplicate times
        a.keyframes[1].time = a.keyframes[0].time;
        a.keyframes[2].time = a.keyframes[0].time;
        for i in 0..100 {
            assert!(finite(&sample(&a, i as f32 * 0.05).unwrap()));
        }
        // zero duration
        let mut z = a.clone();
        for k in &mut z.keyframes {
            k.time = 0.0;
        }
        z.looped = true;
        assert!(finite(&sample(&z, 3.0).unwrap()));
        assert_eq!(frame_count(&z), 1);
        // zero / NaN fps
        for fps in [0.0, f32::NAN, -5.0] {
            let mut f = a.clone();
            f.fps = fps;
            assert_eq!(frame_count(&f), 1);
            assert_eq!(frame_time(&f, 4), 0.0);
            assert_eq!(frames(&f).count(), 1);
        }
        // generators with junk
        let t = turntable(&CameraState::default(), Vec3::ZERO, f32::NAN, f32::NAN);
        assert!(!t.keyframes.is_empty());
        assert!(finite(&sample(&t, 1.0).unwrap()));
        let r = rock(&CameraState::default(), Vec3::ZERO, f32::NAN, -1.0, -2.0);
        assert!(finite(&sample(&r, 1.0).unwrap()));
    }

    #[test]
    fn turntable_properties() {
        let base = CameraState::default();
        for &(turns, dur) in &[(1.0f32, 4.0f32), (2.0, 8.0), (0.5, 2.0), (2.5, 5.0), (-1.0, 4.0)] {
            let axis = Vec3::new(0.2, 1.0, 0.1);
            let a = turntable(&base, axis, turns, dur);
            assert_eq!(a.looped, turns.fract() == 0.0);
            let mut total = 0.0;
            let mut prev: Option<AnimState> = None;
            for s in frames(&a) {
                assert!((s.camera.distance - base.distance).abs() < 1e-4);
                assert!((s.camera.eye() - s.camera.target).length() - base.distance < 1e-4);
                assert_eq!(s.camera.target, base.target);
                if let Some(p) = prev {
                    total += s.camera.rotation.angle_between(p.camera.rotation);
                }
                prev = Some(s);
            }
            // Add the closing step (to the end pose) for whole/looped or ending frame.
            let end = sample(&a, dur).unwrap();
            total += end.camera.rotation.angle_between(prev.unwrap().camera.rotation);
            let expected = turns.abs() * std::f32::consts::TAU;
            assert!((total - expected).abs() < 1e-2, "turns {turns}: {total} vs {expected}");
        }
    }

    #[test]
    fn turntable_loop_closure() {
        let a = turntable(&CameraState::default(), Vec3::Y, 1.0, 4.0);
        assert_eq!(frame_count(&a), 120);
        let fs: Vec<_> = frames(&a).collect();
        let first = fs[0].camera.rotation;
        let last = fs[119].camera.rotation;
        let step = fs[1].camera.rotation.angle_between(first);
        assert!((step - std::f32::consts::TAU / 120.0).abs() < 1e-3);
        assert!((last.angle_between(first) - step).abs() < 1e-3);
        // constant angular speed
        for w in fs.windows(2) {
            let d = w[1].camera.rotation.angle_between(w[0].camera.rotation);
            assert!((d - step).abs() < 1e-3);
        }
    }

    #[test]
    fn rock_stays_within_amplitude() {
        let base = CameraState::default();
        let a = rock(&base, Vec3::Y, 30.0, 2.0, 4.0);
        assert!(a.looped);
        for s in frames(&a) {
            assert!(s.camera.rotation.angle_between(base.rotation) <= 30f32.to_radians() + 1e-3);
        }
    }

    #[test]
    fn clip_sweep_and_append() {
        let base = AnimState::default();
        let mut a = clip_sweep(&base, 1, 0.0, 0.8, 2.0);
        let mid = sample(&a, 1.0).unwrap();
        assert!((mid.clip_box.min.y - 0.4).abs() < 1e-5);
        assert_eq!(mid.clip_box.min.x, 0.0);
        let b = turntable(&base.camera, Vec3::Y, 1.0, 3.0);
        append(&mut a, &b);
        assert!((a.duration() - 5.0).abs() < 1e-4);
        assert!(a.keyframes.windows(2).all(|w| w[0].time <= w[1].time));
        assert!(sample(&clip_sweep(&base, 9, 0.0, 1.0, 1.0), 0.5).is_some());
    }

    #[test]
    fn editing_invariants() {
        let mut rng = Rng(21);
        let mut a = Animation::default();
        for t in [3.0, 1.0, 2.0, 0.0, 2.0005] {
            insert_keyframe(&mut a, kf(t, &mut rng));
        }
        assert_eq!(a.keyframes.len(), 4); // 2.0005 replaced 2.0
        assert!(a.keyframes.windows(2).all(|w| w[0].time < w[1].time));
        let i = move_keyframe(&mut a, 0, 5.0);
        assert_eq!(i, 3);
        assert_eq!(a.keyframes[3].time, 5.0);
        assert!(a.keyframes.windows(2).all(|w| w[0].time <= w[1].time));
        assert_eq!(move_keyframe(&mut a, 99, 1.0), 99);
        assert!(remove_keyframe(&mut a, 0));
        assert!(!remove_keyframe(&mut a, 10));
        scale_duration(&mut a, 10.0);
        assert_eq!(a.duration(), 10.0);
        scale_duration(&mut a, f32::NAN);
        scale_duration(&mut a, -1.0);
        assert_eq!(a.duration(), 10.0);
        a.keyframes.reverse();
        sort(&mut a);
        assert!(a.keyframes.windows(2).all(|w| w[0].time <= w[1].time));
        let n = insert_keyframe(&mut a, kf(f32::NAN, &mut rng));
        assert!(a.keyframes[n].time == 0.0);
    }

    #[test]
    fn frame_counts() {
        let mut a = random_anim(2, 2);
        a.keyframes[1].time = 2.0;
        a.fps = 30.0;
        assert_eq!(frame_count(&a), 61);
        assert_eq!(frame_time(&a, 60), 2.0);
        assert_eq!(frame_time(&a, 1000), 2.0);
        a.looped = true;
        assert_eq!(frame_count(&a), 60);
        assert_eq!(frames(&a).count(), 60);
    }

    #[test]
    fn player_loop_and_stop() {
        let mut a = random_anim(4, 2);
        a.keyframes[1].time = 2.0;
        let mut p = Player { playing: true, ..Player::default() };
        assert!(p.advance(&a, 1.5).is_some());
        assert!(p.playing);
        p.advance(&a, 1.0);
        assert_eq!(p.time, 2.0);
        assert!(!p.playing);
        // paused: time unchanged
        p.time = 1.0;
        p.advance(&a, 1.0);
        assert_eq!(p.time, 1.0);
        a.looped = true;
        p.playing = true;
        p.advance(&a, 1.5);
        assert!((p.time - 0.5).abs() < 1e-5);
        assert!(p.playing);
        p.speed = -1.0;
        p.advance(&a, 1.0);
        assert!((p.time - 1.5).abs() < 1e-5);
        // reverse stop on non-looped
        a.looped = false;
        p.time = 0.5;
        p.advance(&a, 1.0);
        assert_eq!(p.time, 0.0);
        assert!(!p.playing);
        // empty / NaN
        assert!(Player::default().advance(&Animation::default(), f32::NAN).is_none());
        let mut q = Player { playing: true, time: f32::NAN, speed: 1.0 };
        assert!(finite(&q.advance(&a, f32::NAN).unwrap()));
    }

    fn lit(time: f32, lighting: Option<Lighting>) -> Keyframe {
        Keyframe { lighting, ..kf_at_camera(CameraState::default(), time) }
    }

    #[test]
    fn the_light_moves_between_keyframes() {
        use rvox_core::LightSpace;
        let a = Lighting { intensity: 1.0, ambient: 0.2, light_dir: Vec3::X, ..Lighting::default() };
        let b = Lighting { intensity: 2.0, ambient: 0.6, light_dir: Vec3::Y, ..Lighting::default() };
        let anim = Animation { keyframes: vec![lit(0.0, Some(a)), lit(4.0, Some(b))], ..Animation::default() };
        assert_eq!(sample(&anim, 0.0).unwrap().lighting, Some(a));
        assert_eq!(sample(&anim, 4.0).unwrap().lighting, Some(b));
        // A quarter of the way (linear easing): 1.0 + (2.0 - 1.0) * 0.25 = 1.25.
        let q = sample(&anim, 1.0).unwrap().lighting.unwrap();
        assert!((q.intensity - 1.25).abs() < 1e-6 && (q.ambient - 0.3).abs() < 1e-6);
        // Half way the direction is half way round the arc from +X to +Y, and of length 1.
        let h = sample(&anim, 2.0).unwrap().lighting.unwrap();
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert!((h.light_dir - Vec3::new(s, s, 0.0)).length() < 1e-5);

        // What cannot be blended comes from the first keyframe until the second is reached.
        let c = Lighting { enabled: false, space: LightSpace::Specimen, point_distance: Some(2.0), light_dir: Vec3::Z, ..b };
        let anim = Animation { keyframes: vec![lit(0.0, Some(a)), lit(4.0, Some(c))], ..Animation::default() };
        let m = sample(&anim, 2.0).unwrap().lighting.unwrap();
        assert_eq!((m.enabled, m.space, m.point_distance, m.light_dir), (true, LightSpace::Camera, None, Vec3::X));
        assert!((m.intensity - 1.5).abs() < 1e-6);
        assert_eq!(sample(&anim, 4.0).unwrap().lighting, Some(c));
        // Two point lights: the distance moves too.
        let d = Lighting { point_distance: Some(4.0), ..c };
        let anim = Animation { keyframes: vec![lit(0.0, Some(c)), lit(2.0, Some(d))], ..Animation::default() };
        assert_eq!(sample(&anim, 1.0).unwrap().lighting.unwrap().point_distance, Some(3.0));
    }

    #[test]
    fn keyframes_without_a_light_leave_it_alone() {
        let a = Lighting { intensity: 2.5, ..Lighting::default() };
        // None at all: nothing is set, at a keyframe and between two.
        let anim = Animation { keyframes: vec![lit(0.0, None), lit(2.0, None)], ..Animation::default() };
        assert!((0..=4).all(|i| sample(&anim, i as f32 * 0.5).unwrap().lighting.is_none()));
        assert!(turntable(&CameraState::default(), Vec3::Y, 1.0, 3.0).keyframes.iter().all(|k| k.lighting.is_none()));
        // Only one of the two has a light: that light is used between them.
        let anim = Animation { keyframes: vec![lit(0.0, Some(a)), lit(2.0, None)], ..Animation::default() };
        assert_eq!(sample(&anim, 1.0).unwrap().lighting, Some(a));
        let anim = Animation { keyframes: vec![lit(0.0, None), lit(2.0, Some(a))], ..Animation::default() };
        assert_eq!(sample(&anim, 1.0).unwrap().lighting, Some(a));
        // The light travels with a keyframe through the editing functions.
        let mut anim = Animation::default();
        insert_keyframe(&mut anim, lit(1.0, Some(a)));
        move_keyframe(&mut anim, 0, 3.0);
        assert_eq!(anim.keyframes[0].lighting, Some(a));
    }
}
