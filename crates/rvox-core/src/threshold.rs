//! The rule of a threshold: which grey values are kept, and the clean-up steps after that.
//!
//! This module is DATA ONLY. The automatic methods and the mask are in `rvox-proc`
//! (`threshold` and `maskops`). A rule can be stored (serde) and run again on another scan.
//!
//! All grey values are RAW stored values (0 to 255 or 0 to 65535).
//!
//! An automatic method gives a rising list of thresholds `t[0] <= t[1] <= ...`. Class `k` holds
//! the values `v` with `t[k-1] < v <= t[k]`: a threshold itself belongs to the class below it.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

/// Version of the stored form of a [`ThresholdRule`].
pub const THRESHOLD_RULE_VERSION: u32 = 2;
/// Smallest and largest number of classes of [`ThresholdMethod::KMeans`].
pub const KMEANS_CLASSES: std::ops::RangeInclusive<u8> = 2..=6;
/// Largest distance of the grow step, in voxels.
pub const MAX_GROW_VOXELS: u32 = 64;

/// A way to find thresholds from the histogram of a scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThresholdMethod {
    Otsu,
    /// Two thresholds, three classes.
    MultiOtsu,
    Triangle,
    Li,
    Yen,
    /// `k` classes, see [`KMEANS_CLASSES`].
    KMeans { k: u8 },
}

impl ThresholdMethod {
    /// Every method, k-means once for each number of classes: the entries of a menu.
    pub const ALL: [ThresholdMethod; 10] = [
        ThresholdMethod::Otsu,
        ThresholdMethod::MultiOtsu,
        ThresholdMethod::Triangle,
        ThresholdMethod::Li,
        ThresholdMethod::Yen,
        ThresholdMethod::KMeans { k: 2 },
        ThresholdMethod::KMeans { k: 3 },
        ThresholdMethod::KMeans { k: 4 },
        ThresholdMethod::KMeans { k: 5 },
        ThresholdMethod::KMeans { k: 6 },
    ];

    pub fn name(self) -> &'static str {
        match self {
            ThresholdMethod::Otsu => "Otsu",
            ThresholdMethod::MultiOtsu => "Otsu, 3 classes",
            ThresholdMethod::Triangle => "Triangle",
            ThresholdMethod::Li => "Li",
            ThresholdMethod::Yen => "Yen",
            ThresholdMethod::KMeans { k } => match k.clamp(*KMEANS_CLASSES.start(), *KMEANS_CLASSES.end()) {
                2 => "k-means, 2 classes",
                3 => "k-means, 3 classes",
                4 => "k-means, 4 classes",
                5 => "k-means, 5 classes",
                _ => "k-means, 6 classes",
            },
        }
    }

    /// Number of thresholds that the method gives.
    pub fn thresholds(self) -> usize {
        match self {
            ThresholdMethod::MultiOtsu => 2,
            ThresholdMethod::KMeans { k } => usize::from(k.clamp(*KMEANS_CLASSES.start(), *KMEANS_CLASSES.end())) - 1,
            _ => 1,
        }
    }
}

/// Which side of the limits is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Keep {
    #[default]
    Above,
    Below,
    Between,
}

/// Where the limits come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThresholdSource {
    /// Fixed limits, both INCLUDED in what is kept: [`Keep::Above`] keeps `v >= lower`,
    /// [`Keep::Below`] keeps `v <= upper`, [`Keep::Between`] keeps `lower <= v <= upper`.
    Manual { lower: u32, upper: u32 },
    /// The method is run again on each scan. `lower` and `upper` are the NUMBERS of thresholds in
    /// its list, from 0: [`Keep::Above`] keeps `v > t[lower]`, [`Keep::Below`] keeps
    /// `v <= t[upper]`, [`Keep::Between`] keeps `t[lower] < v <= t[upper]`.
    Auto { method: ThresholdMethod, lower: u8, upper: u8 },
}

/// The raw values that are kept: `min..=max`. Empty when `min > max`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptRange {
    pub min: u32,
    pub max: u32,
}

impl KeptRange {
    pub const NOTHING: KeptRange = KeptRange { min: 1, max: 0 };

    pub fn contains(self, v: u32) -> bool {
        v >= self.min && v <= self.max
    }
}

/// Physical length of the longest or shortest edge of a component's axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtentMinimum {
    pub um: f64,
    /// True for shortest edge (all three must qualify), false for longest.
    pub all_axes: bool,
}

impl ExtentMinimum {
    pub fn voxels(self, spacing: [f64; 3]) -> Result<[u32; 3]> {
        if !self.um.is_finite() || self.um <= 0.0 || !spacing.iter().all(|s| s.is_finite() && *s > 0.0) {
            return Err(Error::invalid("An extent needs a positive length and calibrated voxel sizes."));
        }
        let n = spacing.map(|s| minimum_count(self.um / s));
        if n.iter().any(|v| !v.is_finite() || *v > f64::from(u32::MAX)) {
            return Err(Error::unsupported("The minimum extent exceeds the supported axis length."));
        }
        Ok(n.map(|v| (v as u32).max(1)))
    }
}

fn minimum_count(n: f64) -> f64 {
    let rounded = n.round();
    if (n - rounded).abs() <= 8.0 * f64::EPSILON * n { rounded } else { n.ceil() }
}

/// A minimum connected volume. Diameter means that of a sphere of equal volume.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PhysicalMinimum {
    VolumeUm3(f64),
    DiameterUm(f64),
}

impl PhysicalMinimum {
    pub fn volume_um3(self) -> f64 {
        match self {
            Self::VolumeUm3(v) => v,
            Self::DiameterUm(d) => std::f64::consts::PI / 6.0 * d.powi(3),
        }
    }

    pub fn diameter_um(self) -> f64 {
        match self {
            Self::DiameterUm(d) => d,
            Self::VolumeUm3(v) => (v * (6.0 / std::f64::consts::PI)).cbrt(),
        }
    }

    pub fn voxels(self, spacing: [f64; 3]) -> Result<u64> {
        let volume = self.volume_um3();
        let voxel = spacing.iter().product::<f64>();
        if !spacing.iter().all(|v| v.is_finite() && *v > 0.0) || !voxel.is_finite() || voxel <= 0.0 {
            return Err(Error::invalid("A physical minimum needs a known voxel size on all three axes."));
        }
        if !volume.is_finite() || volume <= 0.0 {
            return Err(Error::invalid("The minimum object size must be positive and finite."));
        }
        // A round trip through the sphere diameter can move an integer boundary by a few ulps.
        let min = minimum_count(volume / voxel);
        if !min.is_finite() || min > i32::MAX as f64 {
            return Err(Error::unsupported("The object minimum exceeds 2147483647 loaded voxels."));
        }
        Ok((min as u64).max(1))
    }
}

/// A threshold and the clean-up steps. The steps run in the order of the fields.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThresholdRule {
    pub version: u32,
    pub source: ThresholdSource,
    #[serde(default)]
    pub keep: Keep,
    /// Remove objects of fewer voxels than this (26 neighbours). 0 or 1: remove nothing.
    #[serde(default)]
    pub min_object_voxels: u64,
    /// Preserve the input units. A physical rule is resolved anew on every scan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical: Option<PhysicalMinimum>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<ExtentMinimum>,
    /// Fill the holes: background that does not reach the border of the volume.
    #[serde(default)]
    pub fill_holes: bool,
    /// Grow what is left by this distance in voxels. 0: do not grow.
    #[serde(default)]
    pub grow_voxels: u32,
}

impl ThresholdRule {
    /// A rule with fixed limits and no clean-up.
    pub fn manual(keep: Keep, lower: u32, upper: u32) -> Self {
        Self::new(ThresholdSource::Manual { lower, upper }, keep)
    }

    /// A rule with an automatic method and no clean-up. [`Keep::Above`] uses the highest
    /// threshold (the brightest class), [`Keep::Below`] the lowest (the darkest class),
    /// [`Keep::Between`] the lowest and the highest.
    pub fn auto(method: ThresholdMethod, keep: Keep) -> Self {
        let top = (method.thresholds() - 1) as u8;
        let (lower, upper) = match keep {
            Keep::Above => (top, top),
            Keep::Below => (0, 0),
            Keep::Between => (0, top),
        };
        Self::new(ThresholdSource::Auto { method, lower, upper }, keep)
    }

    fn new(source: ThresholdSource, keep: Keep) -> Self {
        Self { version: 1, source, keep, min_object_voxels: 0, physical: None, extent: None, fill_holes: false, grow_voxels: 0 }
    }

    /// Keep legacy voxel rules byte-compatible with old result identifiers.
    pub fn set_physical(&mut self, minimum: PhysicalMinimum) {
        self.version = THRESHOLD_RULE_VERSION;
        self.physical = Some(minimum);
        self.extent = None;
        self.min_object_voxels = 0;
    }

    pub fn set_extent(&mut self, minimum: ExtentMinimum) {
        self.version = THRESHOLD_RULE_VERSION;
        self.extent = Some(minimum);
        self.physical = None;
        self.min_object_voxels = 0;
    }

    pub fn needs_calibration(&self) -> bool {
        self.physical.is_some() || self.extent.is_some()
    }

    /// Make a disposable rule in loaded voxels. Never save this in place of the input rule.
    pub fn resolved(&self, volume: &crate::Volume) -> Result<Self> {
        self.check()?;
        let mut rule = *self;
        if self.needs_calibration() && !volume.meta.spacing_known {
            return Err(Error::invalid("Set the scan voxel size before using a physical object minimum."));
        }
        if let Some(extent) = rule.extent {
            extent.voxels(volume.spacing_um())?;
        }
        if let Some(size) = rule.physical.take() {
            rule.min_object_voxels = size.voxels(volume.spacing_um())?;
        }
        Ok(rule)
    }

    /// Refuse a rule that cannot be run.
    pub fn check(&self) -> Result<()> {
        if self.version == 0 || self.version > THRESHOLD_RULE_VERSION {
            return Err(Error::unsupported(format!(
                "threshold rule of version {} (this program reads up to {THRESHOLD_RULE_VERSION})",
                self.version
            )));
        }
        if let Some(e) = self.extent
            && (self.version < 2 || self.min_object_voxels != 0 || self.physical.is_some() || !e.um.is_finite() || e.um <= 0.0)
        {
            return Err(Error::invalid("Invalid extent minimum or conflicting size units."));
        }
        if let Some(size) = self.physical
            && (self.version < 2 || self.min_object_voxels != 0 || !size.volume_um3().is_finite() || size.volume_um3() <= 0.0)
        {
            return Err(Error::invalid("Invalid physical object minimum or conflicting size units."));
        }
        match self.source {
            ThresholdSource::Manual { lower, upper } => {
                if self.keep == Keep::Between && lower > upper {
                    return Err(Error::invalid(format!("the lower limit {lower} is above the upper limit {upper}")));
                }
            }
            ThresholdSource::Auto { method, lower, upper } => {
                if let ThresholdMethod::KMeans { k } = method
                    && !KMEANS_CLASSES.contains(&k)
                {
                    return Err(Error::invalid(format!("k-means needs 2 to 6 classes, got {k}")));
                }
                let n = method.thresholds();
                let used = match self.keep {
                    Keep::Above => usize::from(lower) < n,
                    Keep::Below => usize::from(upper) < n,
                    Keep::Between => lower < upper && usize::from(upper) < n,
                };
                if !used {
                    return Err(Error::invalid(format!(
                        "{} gives {n} thresholds: the numbers {lower} and {upper} cannot be used to keep {:?}",
                        method.name(),
                        self.keep
                    )));
                }
            }
        }
        if self.grow_voxels > MAX_GROW_VOXELS {
            return Err(Error::invalid(format!(
                "grow by {MAX_GROW_VOXELS} voxels at most, got {}",
                self.grow_voxels
            )));
        }
        Ok(())
    }

    /// The raw values that this rule keeps in a scan whose largest possible value is
    /// `max_value`. `thresholds` is the list of the method of an automatic rule (not read for a
    /// manual rule). A number past the end of the list takes the last threshold.
    pub fn kept_range(&self, thresholds: &[u32], max_value: u32) -> KeptRange {
        let at = |i: u8| thresholds.get(usize::from(i)).or_else(|| thresholds.last()).copied();
        let (min, max) = match self.source {
            ThresholdSource::Manual { lower, upper } => match self.keep {
                Keep::Above => (lower, max_value),
                Keep::Below => (0, upper),
                Keep::Between => (lower, upper),
            },
            ThresholdSource::Auto { lower, upper, .. } => {
                let (Some(low), Some(high)) = (at(lower), at(upper)) else { return KeptRange::NOTHING };
                match self.keep {
                    Keep::Above => (low.saturating_add(1), max_value),
                    Keep::Below => (0, high),
                    Keep::Between => (low.saturating_add(1), high),
                }
            }
        };
        let max = max.min(max_value);
        if min > max { KeptRange::NOTHING } else { KeptRange { min, max } }
    }
}

/// What each scan of a project gets from the stored rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForEachScan {
    /// The method is run again, so each scan gets its own numbers.
    #[default]
    MethodAgain,
    /// The limits of the scan where the rule was made.
    SameNumbers,
}

/// The mask of an analysis project: the rule, not the voxels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaskRule {
    /// The rule as the user made it.
    pub rule: ThresholdRule,
    #[serde(default)]
    pub each: ForEachScan,
    /// The raw values that the rule kept in the scan where it was made, both included.
    pub lower: u32,
    pub upper: u32,
}

impl MaskRule {
    /// The rule that a scan gets.
    pub fn for_scan(&self) -> ThresholdRule {
        match self.each {
            ForEachScan::MethodAgain => self.rule,
            ForEachScan::SameNumbers => {
                ThresholdRule { source: ThresholdSource::Manual { lower: self.lower, upper: self.upper }, ..self.rule }
            }
        }
    }
}

impl ThresholdRule {
    /// A stable text of the rule, for the origin of a result: two scans have equal texts when
    /// they had the same rule.
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The rule of a [`text`](Self::text).
    pub fn from_text(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// There is a step after the threshold.
    pub fn has_clean_up(&self) -> bool {
        self.needs_calibration() || self.min_object_voxels > 1 || self.fill_holes || self.grow_voxels > 0
    }

    /// The method in words: "Manual", "Otsu", "2 levels", "Clusters 3".
    pub fn method_words(&self) -> String {
        match self.source {
            ThresholdSource::Manual { .. } => "Manual".into(),
            ThresholdSource::Auto { method: ThresholdMethod::MultiOtsu, .. } => "2 levels".into(),
            ThresholdSource::Auto { method: ThresholdMethod::KMeans { k }, .. } => format!("Clusters {k}"),
            ThresholdSource::Auto { method, .. } => method.name().into(),
        }
    }

    /// The kept values in words, with the words of the fields "Grey values from ... to ...":
    /// "from 97", "to 96", "from 20 to 90". Both numbers are kept.
    pub fn range_words(&self, range: KeptRange) -> String {
        if range.min > range.max {
            return "nothing".into();
        }
        match self.keep {
            Keep::Above if range.min == 0 => "all values".into(),
            Keep::Above => format!("from {}", range.min),
            Keep::Below => format!("to {}", range.max),
            Keep::Between => format!("from {} to {}", range.min, range.max),
        }
    }

    /// The whole rule in words, without the numbers of an automatic method, for the origin of a
    /// result: "Otsu, above, specks under 20 voxels removed".
    pub fn words(&self) -> String {
        let mut text = match self.source {
            ThresholdSource::Manual { lower, upper } => {
                format!("Manual, {}", self.range_words(KeptRange {
                    min: if self.keep == Keep::Below { 0 } else { lower },
                    max: if self.keep == Keep::Above { u32::MAX } else { upper },
                }))
            }
            ThresholdSource::Auto { method, lower, upper } => {
                let side = match self.keep {
                    Keep::Above => "above",
                    Keep::Below => "below",
                    Keep::Between => "between",
                };
                // Class 1 is the darkest; threshold number i ends class i + 1.
                let some = |a: usize, b: usize| if a == b { format!(", class {a}") } else { format!(", classes {a} to {b}") };
                let classes = match (method.thresholds(), self.keep) {
                    (1, _) => String::new(),
                    (n, Keep::Above) => some(usize::from(lower) + 2, n + 1),
                    (_, Keep::Below) => some(1, usize::from(upper) + 1),
                    (_, Keep::Between) => some(usize::from(lower) + 2, usize::from(upper) + 1),
                };
                format!("{}, {side}{classes}", self.method_words())
            }
        };
        if let Some(e) = self.extent {
            let which = if e.all_axes { "shortest" } else { "longest" };
            text.push_str(&format!(", minimum {which} box edge {} \u{b5}m", e.um));
        } else if let Some(size) = self.physical {
            match size {
                PhysicalMinimum::VolumeUm3(v) => text.push_str(&format!(", minimum volume {v} \u{b5}m\u{b3}")),
                PhysicalMinimum::DiameterUm(d) => text.push_str(&format!(", minimum equivalent diameter {d} \u{b5}m")),
            }
        } else if self.min_object_voxels > 1 {
            text.push_str(&format!(", specks under {} voxels removed", self.min_object_voxels));
        }
        if self.fill_holes {
            text.push_str(", holes filled");
        }
        if self.grow_voxels > 0 {
            text.push_str(&format!(", grown by {} voxels", self.grow_voxels));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn physical_cutoff_uses_loaded_spacing_and_preserves_input() {
        use PhysicalMinimum::*;
        let extent = ExtentMinimum { um: 12.0, all_axes: false };
        assert_eq!(extent.voxels([1.0, 2.0, 5.0]).unwrap(), [12, 6, 3]);
        let size = DiameterUm(20.0);
        assert_eq!(size.voxels([6.6794; 3]).unwrap(), 15);
        assert_eq!(size.voxels([13.3588; 3]).unwrap(), 2);
        assert_eq!(VolumeUm3(48.0).voxels([2.0, 3.0, 4.0]).unwrap(), 2);
        assert_eq!(VolumeUm3(48.001).voxels([2.0, 3.0, 4.0]).unwrap(), 3);
        assert!(size.voxels([0.0; 3]).is_err());
        assert!(DiameterUm(f64::NAN).voxels([1.0; 3]).is_err());
        assert!(VolumeUm3(1e30).voxels([1.0; 3]).is_err());
        let mut rule = ThresholdRule::manual(Keep::Between, 70, 254);
        let old = rule.text();
        assert!(!old.contains("physical"));
        assert_eq!(ThresholdRule::from_text(&old).unwrap().text(), old);
        rule.set_physical(size);
        let mut v = crate::Volume::from_u8(crate::Dims::new(1,1,1), [6.6794;3], vec![70]).unwrap();
        assert!(rule.resolved(&v).is_err());
        v.meta.spacing_known = true;
        assert_eq!(rule.resolved(&v).unwrap().min_object_voxels, 15);
        v.set_spacing_um([13.3588;3]).unwrap();
        assert_eq!(rule.resolved(&v).unwrap().min_object_voxels, 2);
        assert_eq!(ThresholdRule::from_text(&rule.text()).unwrap().physical, Some(size));
    }

    use super::*;

    #[test]
    fn stored_form_comes_back() {
        let mut rule = ThresholdRule::auto(ThresholdMethod::KMeans { k: 4 }, Keep::Between);
        rule.min_object_voxels = 30;
        rule.fill_holes = true;
        rule.grow_voxels = 2;
        for r in [rule, ThresholdRule::manual(Keep::Below, 0, 90)] {
            let text = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<ThresholdRule>(&text).unwrap(), r, "{text}");
        }
        // Fields that may be missing take their defaults.
        let short = r#"{"version":1,"source":{"Manual":{"lower":7,"upper":9}}}"#;
        assert_eq!(serde_json::from_str::<ThresholdRule>(short).unwrap(), ThresholdRule::manual(Keep::Above, 7, 9));
    }

    #[test]
    fn the_rule_of_a_project_gives_each_scan_its_rule() {
        let mut rule = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
        rule.fill_holes = true;
        let mut m = MaskRule { rule, each: ForEachScan::MethodAgain, lower: 97, upper: 255 };
        assert_eq!(m.for_scan(), rule);
        m.each = ForEachScan::SameNumbers;
        let same = m.for_scan();
        assert_eq!((same.source, same.keep, same.fill_holes), (ThresholdSource::Manual { lower: 97, upper: 255 }, Keep::Above, true));
        assert_eq!(serde_json::from_str::<MaskRule>(&serde_json::to_string(&m).unwrap()).unwrap(), m);
        assert_eq!(ThresholdRule::from_text(&same.text()), Some(same));
        assert_eq!(ThresholdRule::from_text(""), None);
    }

    #[test]
    fn rules_in_words() {
        let otsu = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
        assert_eq!((otsu.method_words(), otsu.range_words(KeptRange { min: 97, max: 255 }), otsu.words()), ("Otsu".into(), "from 97".into(), "Otsu, above".into()));
        let mut k = ThresholdRule::auto(ThresholdMethod::KMeans { k: 4 }, Keep::Between);
        assert_eq!(k.words(), "Clusters 4, between, classes 2 to 3");
        (k.min_object_voxels, k.grow_voxels) = (20, 2);
        assert_eq!(k.words(), "Clusters 4, between, classes 2 to 3, specks under 20 voxels removed, grown by 2 voxels");
        assert_eq!(ThresholdRule::auto(ThresholdMethod::MultiOtsu, Keep::Above).words(), "2 levels, above, class 3");
        assert_eq!(ThresholdRule::manual(Keep::Above, 10, 20).words(), "Manual, from 10");
        assert_eq!(ThresholdRule::manual(Keep::Below, 10, 20).words(), "Manual, to 20");
        assert_eq!(ThresholdRule::manual(Keep::Between, 10, 20).words(), "Manual, from 10 to 20");
        assert_eq!(otsu.range_words(KeptRange::NOTHING), "nothing");
        assert!(!otsu.has_clean_up() && k.has_clean_up());
    }

    #[test]
    fn kept_ranges() {
        let r = |keep| ThresholdRule::manual(keep, 10, 20).kept_range(&[], 255);
        assert_eq!(r(Keep::Above), KeptRange { min: 10, max: 255 });
        assert_eq!(r(Keep::Below), KeptRange { min: 0, max: 20 });
        assert_eq!(r(Keep::Between), KeptRange { min: 10, max: 20 });
        let a = |keep| ThresholdRule::auto(ThresholdMethod::MultiOtsu, keep).kept_range(&[50, 100], 255);
        assert_eq!(a(Keep::Above), KeptRange { min: 101, max: 255 });
        assert_eq!(a(Keep::Below), KeptRange { min: 0, max: 50 });
        assert_eq!(a(Keep::Between), KeptRange { min: 51, max: 100 });
        // Above the largest value: nothing.
        let top = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above).kept_range(&[255], 255);
        assert_eq!(top, KeptRange::NOTHING);
        assert!(!top.contains(255) && !top.contains(0));
        assert_eq!(ThresholdRule::manual(Keep::Above, 300, 0).kept_range(&[], 255), KeptRange::NOTHING);
    }

    #[test]
    fn bad_rules_are_refused() {
        ThresholdRule::manual(Keep::Above, 9, 0).check().unwrap();
        assert!(ThresholdRule::manual(Keep::Between, 9, 0).check().is_err());
        assert!(ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Between).check().is_err());
        assert!(ThresholdRule::auto(ThresholdMethod::KMeans { k: 7 }, Keep::Above).check().is_err());
        ThresholdRule::auto(ThresholdMethod::MultiOtsu, Keep::Between).check().unwrap();
        let mut r = ThresholdRule::manual(Keep::Above, 1, 1);
        r.grow_voxels = MAX_GROW_VOXELS + 1;
        assert!(r.check().is_err());
        r.grow_voxels = 0;
        r.version = THRESHOLD_RULE_VERSION + 1;
        assert!(r.check().is_err());
        assert_eq!(ThresholdMethod::ALL.map(|m| m.thresholds()), [1, 2, 1, 1, 1, 1, 2, 3, 4, 5]);
    }
}
