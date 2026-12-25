//! Rules that turn measurements into classes.

use crate::SplitOptions;
use rvox_core::{BorderNote, ObjectRecord, ObjectState};
use std::f64::consts::PI;

// The class names are shared with the other crates through rvox-core.
use rvox_core::{CLASS_CLUMP as CLUMP, CLASS_DEBRIS as DEBRIS, CLASS_ELONGATED as ELONGATED, CLASS_PARTICLE as PARTICLE};

/// Rules that turn measurements into classes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectRules {
    /// Equivalent diameter of one particle, lower limit (um).
    pub min_diameter_um: f64,
    /// Upper limit (um).
    pub max_diameter_um: f64,
    /// Default 0.6: below this an object in the size range is not a single particle.
    pub min_sphericity: f64,
    /// Default 2.5: above this it is "elongated" (a fibre or another long, thin object).
    pub max_elongation: f64,
    /// Default 0.1: relative distance to a limit under which the state is `NeedsReview`.
    pub review_margin: f64,
    /// Default 1.6: an object in the size range whose volume is more than this many times
    /// the volume of one particle is a "clump" too. It catches touching particles that the
    /// split did not separate and that are still inside the diameter limits: two touching
    /// particles have only 1.26 times the diameter of one (the cube root of 2), which a
    /// wide size range does not notice. Infinity (or a value that is not a number) turns
    /// the check off.
    pub clump_volume_factor: f64,
}

impl Default for ObjectRules {
    /// No size limits (0 to infinity); set them for the particles at hand.
    fn default() -> Self {
        Self {
            min_diameter_um: 0.0,
            max_diameter_um: f64::INFINITY,
            min_sphericity: 0.6,
            max_elongation: 2.5,
            review_margin: 0.1,
            clump_volume_factor: 1.6,
        }
    }
}

/// Numbers of [`apply_rules`].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct RulesOutcome {
    /// Objects of class "particle" that are not rejected by the user.
    pub particles: u32,
    /// Objects of class "clump" that are not rejected by the user.
    pub clumps: u32,
    /// Sum of the `count` of those clumps. The total number of particles is
    /// `particles + in_clumps`.
    pub in_clumps: u32,
    /// Objects that count as nothing: class "elongated" or "debris", or state `Rejected`.
    pub rejected: u32,
    /// Objects with state `NeedsReview`.
    pub to_review: u32,
    /// Volume of one particle used for the clump counts; `None` for an empty table or when
    /// there is no particle and the diameter limits give no positive finite volume.
    pub single_volume_um3: Option<f64>,
}

/// Confidence and "close to a limit" for the limits that decide a class.
///
/// For each limit `L` and measured value `v` the relative distance is `r = |v - L| / L`
/// (example: limit 20 um, value 19 um: `r = 0.05`, 5 % away). The confidence is
/// `0.5 + 0.5 * min(r / margin, 1)`, where `margin` is `review_margin`: 1 when the value is
/// at least `margin` away from the limit, falling in a straight line to 0.5 right at the
/// limit (with margin 0.1: 5 % away gives 0.75). The object gets the smallest confidence
/// over its limits, and it is "near" when some `r < margin`. Limits that are 0 or not
/// finite mean "no limit" and are skipped. With a margin of 0 only a value exactly on a
/// limit has confidence 0.5.
fn confidence(margin: f64, limits: &[(f64, f64)]) -> (f32, bool) {
    let mut conf = 1.0f64;
    let mut near = false;
    for &(value, limit) in limits {
        if !(limit.is_finite() && limit > 0.0 && value.is_finite()) {
            continue;
        }
        let r = (value - limit).abs() / limit;
        if r < margin {
            near = true;
            conf = conf.min(0.5 + 0.5 * r / margin);
        } else if r == 0.0 {
            conf = 0.5;
        }
    }
    (conf as f32, near)
}

/// Class, confidence and "near a limit" from size and shape.
fn classify(o: &ObjectRecord, rules: &ObjectRules) -> (&'static str, f32, bool) {
    let (d, s, e) = (o.equiv_diameter_um, o.sphericity, o.elongation);
    if !(d.is_finite() && s.is_finite() && e.is_finite()) {
        // Nothing sensible can be said: let a person look.
        return (DEBRIS, 0.5, true);
    }
    let low = (d, rules.min_diameter_um);
    let high = (d, rules.max_diameter_um);
    let round = (s, rules.min_sphericity);
    let long = (e, rules.max_elongation);
    let margin = rules.review_margin;
    let (class, (conf, near)) = if d < rules.min_diameter_um {
        (DEBRIS, confidence(margin, &[low]))
    } else if e > rules.max_elongation {
        (ELONGATED, confidence(margin, &[long, low]))
    } else if d > rules.max_diameter_um {
        (CLUMP, confidence(margin, &[high, long]))
    } else if s < rules.min_sphericity {
        (DEBRIS, confidence(margin, &[round, high, long]))
    } else {
        (PARTICLE, confidence(margin, &[low, high, round, long]))
    };
    (class, conf, near)
}

/// The volume one particle is taken to have.
fn single_volume(objects: &[ObjectRecord], rules: &ObjectRules) -> Option<f64> {
    if objects.is_empty() {
        return None;
    }
    let mut v: Vec<f64> = objects
        .iter()
        .filter(|o| o.class == PARTICLE && o.state != ObjectState::Rejected)
        .map(|o| o.volume_um3)
        .filter(|v| v.is_finite() && *v > 0.0)
        .collect();
    if v.is_empty() {
        // No particle to learn from: the ball with the middle diameter of the size range,
        // V = pi d^3 / 6 with d = (min + max) / 2. Example: limits 16 and 24 um: d = 20 um,
        // V = 4189 um^3.
        let d = 0.5 * (rules.min_diameter_um + rules.max_diameter_um);
        let ball = PI * d * d * d / 6.0;
        return (ball.is_finite() && ball > 0.0).then_some(ball);
    }
    // Median = the middle value of the sorted volumes (mean of the two middle ones for an
    // even number). Half the particles are smaller, half larger; a few odd ones do not move it.
    v.sort_unstable_by(f64::total_cmp);
    let mid = v.len() / 2;
    Some(if v.len() % 2 == 1 { v[mid] } else { 0.5 * (v[mid - 1] + v[mid]) })
}

/// Sets class, count, confidence and state of every record.
///
/// Records with state `Picked`, `Accepted` or `Rejected` were decided by the user: they keep
/// their state and class (also an empty class), and get confidence 1. Their count is kept
/// too, except for a "clump" whose count is still below 2, which is estimated.
///
/// All other records get, from the first line that applies:
/// 1. diameter below `min_diameter_um`: "debris";
/// 2. elongation above `max_elongation`: "elongated" (a fibre or another long, thin object);
/// 3. diameter above `max_diameter_um`: "clump", with
///    `count = round(object volume / single volume)`, at least 2 (how many particles of
///    typical size fit in it: 2.8 times the volume counts as 3). The single volume is the
///    median volume of the "particle" objects, or the volume of a ball of the mean of the two
///    diameter limits when there is none;
/// 4. sphericity below `min_sphericity`: "debris" (in the size range but not round);
/// 5. otherwise "particle".
///
/// Then every "particle" whose volume is more than `clump_volume_factor` times the single
/// volume becomes a "clump" as well, with the same count rule and confidence 0.5.
/// Example: single volume 2500 um^3, factor 1.6: an object of 6900 um^3 is above
/// 4000 um^3, so it is a clump of round(6900 / 2500) = 3.
///
/// A record with [`BorderNote::Piece`] is a part of an object that was too large to process
/// whole (tiled run). Its size and shape say nothing about single particles, so it skips the
/// rules above: it is always a "clump" with state `NeedsReview` and confidence 0.5, and its
/// count is `round(piece volume / single volume)` with NO minimum, so that the counts of the
/// pieces of one object add up to about the right number (a small piece counts 0 or 1).
/// Without a single volume its count is 1. A piece that the user decided keeps state,
/// class and count.
///
/// State: `NeedsReview` for every clump and for objects closer than `review_margin` to a limit
/// that decides their class, else `Found`.
///
/// Confidence: `0.5 + 0.5 * min(r / review_margin, 1)` with `r = |value - limit| / limit`,
/// the smallest over the limits that decide the class: 1 at least `review_margin` away from
/// every limit, falling in a straight line to 0.5 at a limit.
pub fn apply_rules(objects: &mut [ObjectRecord], rules: &ObjectRules) -> RulesOutcome {
    let decided =
        |s: ObjectState| matches!(s, ObjectState::Picked | ObjectState::Accepted | ObjectState::Rejected);
    for o in objects.iter_mut() {
        if decided(o.state) {
            o.confidence = 1.0;
            continue;
        }
        let (class, conf, near) =
            if o.border == BorderNote::Piece { (CLUMP, 0.5, true) } else { classify(o, rules) };
        o.class.clear();
        o.class.push_str(class);
        o.confidence = conf;
        o.count = 1;
        o.state = if near || class == CLUMP { ObjectState::NeedsReview } else { ObjectState::Found };
    }

    let single = single_volume(objects, rules);
    let mut out = RulesOutcome { single_volume_um3: single, ..Default::default() };
    // Volume check: too much volume for one particle means several particles in one object.
    if let Some(v) = single.filter(|_| rules.clump_volume_factor.is_finite() && rules.clump_volume_factor > 0.0) {
        for o in objects.iter_mut() {
            if !decided(o.state) && o.class == PARTICLE && o.volume_um3 > rules.clump_volume_factor * v {
                o.class.clear();
                o.class.push_str(CLUMP);
                o.confidence = 0.5;
                o.state = ObjectState::NeedsReview;
            }
        }
    }
    for o in objects.iter_mut() {
        if o.border == BorderNote::Piece {
            if !decided(o.state) {
                // count = volume of this piece / volume of one particle, rounded. No minimum:
                // one object is cut into several pieces and each counts its own share.
                // Example: single volume 100 um^3, pieces of 260, 130 and 40 um^3 count
                // 3 + 1 + 0 = 4, close to 430 / 100.
                o.count = single.map_or(1, |v| (o.volume_um3 / v).round() as u32);
            }
        } else if o.class == CLUMP && (!decided(o.state) || o.count < 2) {
            // count = volume of the clump / volume of one particle, rounded, at least 2.
            // (`as u32` turns a value that is not a number into 0 and caps very large ones.)
            o.count = single.map_or(2, |v| ((o.volume_um3 / v).round() as u32).max(2));
        }
        if o.state == ObjectState::NeedsReview {
            out.to_review += 1;
        }
        if o.state == ObjectState::Rejected || o.class == ELONGATED || o.class == DEBRIS {
            out.rejected += 1;
        } else if o.class == PARTICLE {
            out.particles += 1;
        } else if o.class == CLUMP {
            out.clumps += 1;
            out.in_clumps = out.in_clumps.saturating_add(o.count);
        }
    }
    log::debug!("apply_rules: {out:?}");
    out
}

/// Stable text of the rules for provenance (the project crate hashes it). One `name=value`
/// per line in a fixed order; numbers are written so that they read back exactly.
pub fn rules_text(rules: &ObjectRules, split: Option<&SplitOptions>) -> String {
    let mut text = format!(
        "object-rules 2\nmin_diameter_um={}\nmax_diameter_um={}\nmin_sphericity={}\nmax_elongation={}\nreview_margin={}\nclump_volume_factor={}\n",
        rules.min_diameter_um,
        rules.max_diameter_um,
        rules.min_sphericity,
        rules.max_elongation,
        rules.review_margin,
        rules.clump_volume_factor
    );
    match split {
        Some(s) => text.push_str(&format!("split=watershed\nmin_depth_um={}\nsmooth_vox={}\n", s.min_depth_um, s.smooth_vox)),
        None => text.push_str("split=none\n"),
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::VoxelBox;

    fn rec(id: u32, d: f64, sphericity: f64, elongation: f64) -> ObjectRecord {
        ObjectRecord {
            id,
            class: String::new(),
            state: ObjectState::Found,
            voxels: 1,
            volume_um3: PI * d * d * d / 6.0,
            bbox: VoxelBox::default(),
            centroid_vox: [0.0; 3],
            centroid_um: [0.0; 3],
            equiv_diameter_um: d,
            sphericity,
            elongation,
            mean: 0.0,
            min: 0,
            max: 0,
            confidence: 0.0,
            count: 1,
            region: String::new(),
            border: BorderNote::Inside,
        }
    }

    fn rules() -> ObjectRules {
        ObjectRules { min_diameter_um: 20.0, max_diameter_um: 40.0, ..Default::default() }
    }

    #[test]
    fn hand_made_table() {
        let single = PI * 30f64.powi(3) / 6.0;
        let mut clump = rec(3, 30.0 * 3f64.cbrt(), 0.7, 1.8); // volume of 3 particles
        clump.equiv_diameter_um = 43.3;
        let mut picked = rec(7, 5.0, 0.1, 9.0);
        picked.state = ObjectState::Picked;
        picked.class = "particle".into();
        picked.volume_um3 = single;
        let mut t = vec![
            rec(1, 30.0, 0.95, 1.1),
            rec(2, 30.0, 0.9, 1.2),
            clump,
            rec(4, 25.0, 0.5, 6.0),
            rec(5, 8.0, 0.9, 1.1),
            rec(6, 20.5, 0.9, 1.2),
            picked,
        ];
        t[5].volume_um3 = single;
        let out = apply_rules(&mut t, &rules());
        let classes: Vec<&str> = t.iter().map(|o| o.class.as_str()).collect();
        assert_eq!(classes, ["particle", "particle", "clump", "elongated", "debris", "particle", "particle"]);
        use ObjectState::{Found, NeedsReview, Picked};
        let states: Vec<ObjectState> = t.iter().map(|o| o.state).collect();
        assert_eq!(states, [Found, Found, NeedsReview, Found, Found, NeedsReview, Picked]);
        let counts: Vec<u32> = t.iter().map(|o| o.count).collect();
        assert_eq!(counts, [1, 1, 3, 1, 1, 1, 1]);
        assert_eq!(t[0].confidence, 1.0);
        // 20.5 is 2.5 % above the lower limit of 20: 0.5 + 0.5 * 0.25.
        assert!((t[5].confidence - 0.625).abs() < 1e-6, "{}", t[5].confidence);
        assert_eq!(t[6].confidence, 1.0);
        assert_eq!(
            out,
            RulesOutcome {
                particles: 4,
                clumps: 1,
                in_clumps: 3,
                rejected: 2,
                to_review: 2,
                single_volume_um3: Some(single),
            }
        );
        // Running the rules again changes nothing.
        let before = t.clone();
        assert_eq!(apply_rules(&mut t, &rules()), out);
        assert_eq!(t, before);
    }

    #[test]
    fn user_decisions_are_kept() {
        let mut t = vec![rec(1, 50.0, 0.8, 1.1), rec(2, 50.0, 0.8, 1.1), rec(3, 30.0, 0.9, 1.0), rec(4, 30.0, 0.9, 1.0)];
        t[0].state = ObjectState::Accepted;
        t[0].class = "clump".into();
        t[0].count = 7; // corrected by the user
        t[1].state = ObjectState::Accepted;
        t[1].class = "clump".into(); // never estimated
        t[2].state = ObjectState::Rejected;
        t[2].class = "particle".into();
        t[3].state = ObjectState::Picked; // no class yet
        let out = apply_rules(&mut t, &rules());
        // No particle left to learn from: ball of 30 um. (50 / 30)^3 = 4.6.
        assert_eq!((t[0].count, t[1].count), (7, 5));
        assert!(t[3].class.is_empty());
        assert_eq!((out.particles, out.clumps, out.in_clumps, out.rejected, out.to_review), (0, 2, 12, 1, 0));
        assert_eq!(out.single_volume_um3, Some(PI * 30f64.powi(3) / 6.0));
    }

    #[test]
    fn clump_counts_at_least_two_and_median() {
        let mut t = vec![rec(1, 24.0, 0.9, 1.0), rec(2, 30.0, 0.9, 1.0), rec(3, 36.0, 0.9, 1.0), rec(4, 41.0, 0.9, 1.0)];
        let median = t[1].volume_um3;
        let out = apply_rules(&mut t, &rules());
        assert_eq!(out.single_volume_um3, Some(median));
        assert_eq!(t[3].class, "clump");
        assert_eq!(t[3].count, 3); // (41 / 30)^3 = 2.55
        let mut t = vec![rec(1, 39.0, 0.9, 1.0), rec(2, 41.0, 0.9, 1.0)];
        apply_rules(&mut t, &rules());
        assert_eq!((t[1].class.as_str(), t[1].count), ("clump", 2));
        // Even number of particles: mean of the two middle volumes.
        let mut t = vec![rec(1, 24.0, 0.9, 1.0), rec(2, 30.0, 0.9, 1.0)];
        let want = 0.5 * (t[0].volume_um3 + t[1].volume_um3);
        assert_eq!(apply_rules(&mut t, &rules()).single_volume_um3, Some(want));
    }

    #[test]
    fn not_round_and_odd_input() {
        let mut t = vec![rec(1, 30.0, 0.4, 1.5), rec(2, f64::NAN, 0.9, 1.0), rec(3, 30.0, 0.62, 1.0)];
        let out = apply_rules(&mut t, &rules());
        assert_eq!(t[0].class, "debris");
        assert_eq!(t[0].state, ObjectState::Found);
        assert_eq!((t[1].class.as_str(), t[1].state), ("debris", ObjectState::NeedsReview));
        assert_eq!((t[2].class.as_str(), t[2].state), ("particle", ObjectState::NeedsReview));
        assert_eq!((out.particles, out.rejected), (1, 2));

        assert_eq!(apply_rules(&mut [], &rules()), RulesOutcome::default());
        // No size limits: everything round is a particle.
        let mut t = vec![rec(1, 1000.0, 0.9, 1.0)];
        assert_eq!(apply_rules(&mut t, &ObjectRules::default()).particles, 1);
        assert_eq!(t[0].confidence, 1.0);
        // Limits that are not numbers do not panic.
        let odd = ObjectRules { min_diameter_um: f64::NAN, max_diameter_um: f64::NAN, review_margin: f64::NAN, ..rules() };
        let mut t = vec![rec(1, 30.0, 0.9, 1.0)];
        assert_eq!(apply_rules(&mut t, &odd).particles, 1);
        // Margin 0: only exactly on a limit is less than sure.
        let exact = ObjectRules { review_margin: 0.0, ..rules() };
        let mut t = vec![rec(1, 20.0, 0.9, 1.0)];
        apply_rules(&mut t, &exact);
        assert_eq!((t[0].confidence, t[0].state), (0.5, ObjectState::Found));
    }

    #[test]
    fn pieces_are_clumps_without_a_minimum_count() {
        let single = PI * 30f64.powi(3) / 6.0;
        let piece = |id, share: f64| {
            let mut o = rec(id, 30.0, 0.95, 1.0);
            o.border = BorderNote::Piece;
            o.volume_um3 = share * single;
            o
        };
        // The pieces look like particles (or like debris), and are clumps all the same.
        let mut t = vec![rec(1, 30.0, 0.95, 1.0), piece(2, 2.6), piece(3, 1.3), piece(4, 0.4), piece(5, 0.0)];
        t[4].equiv_diameter_um = 0.0;
        let out = apply_rules(&mut t, &rules());
        assert_eq!(t.iter().map(|o| o.count).collect::<Vec<_>>(), [1, 3, 1, 0, 0]);
        for o in &t[1..] {
            assert_eq!((o.class.as_str(), o.state, o.confidence), ("clump", ObjectState::NeedsReview, 0.5));
        }
        // The pieces do not take part in the single volume; 2.6 + 1.3 + 0.4 = 4.3 particles.
        assert_eq!(out.single_volume_um3, Some(single));
        assert_eq!((out.particles, out.clumps, out.in_clumps, out.to_review, out.rejected), (1, 4, 4, 4, 0));
        let before = t.clone();
        assert_eq!(apply_rules(&mut t, &rules()), out);
        assert_eq!(t, before);

        // What the user decided stays, also a count below 2.
        t[1].state = ObjectState::Accepted;
        t[1].count = 1;
        t[2].state = ObjectState::Rejected;
        let out = apply_rules(&mut t, &rules());
        assert_eq!((t[1].class.as_str(), t[1].count, t[1].confidence), ("clump", 1, 1.0));
        assert_eq!((t[2].state, t[2].count), (ObjectState::Rejected, 1));
        assert_eq!((out.clumps, out.in_clumps, out.rejected), (3, 1, 1));

        // No particle and no size limits: nothing to divide by.
        let mut t = vec![piece(1, 7.0)];
        assert_eq!(apply_rules(&mut t, &ObjectRules::default()).in_clumps, 1);
    }

    #[test]
    fn text_is_stable() {
        let split = SplitOptions { min_depth_um: 5.0, smooth_vox: 1.5 };
        assert_eq!(
            rules_text(&rules(), Some(&split)),
            "object-rules 2\nmin_diameter_um=20\nmax_diameter_um=40\nmin_sphericity=0.6\nmax_elongation=2.5\n\
             review_margin=0.1\nclump_volume_factor=1.6\nsplit=watershed\nmin_depth_um=5\nsmooth_vox=1.5\n"
        );
        assert!(rules_text(&rules(), None).ends_with("review_margin=0.1\nclump_volume_factor=1.6\nsplit=none\n"));
        assert!(rules_text(&ObjectRules::default(), None).contains("max_diameter_um=inf\n"));
    }
}
