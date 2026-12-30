//! The working count of one scan as data that can be written and read back: the picks with
//! their voxels, the object tables with the decisions of the user, and where a classifier
//! count came from. Also the limits of a project that the user set.
//!
//! A draft is not a result. It exists so that work that is not saved survives closing the
//! program or a crash.

use crate::{CountSettings, ObjectTable, Picker, ShellSide};
use rvox_core::{Block, Dims, Error, ObjectRecord, Result, VoxelBox};
use rvox_objects::ObjectRules;
use rvox_pick::Region;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Version of the draft format.
pub const DRAFT_VERSION: u32 = 1;

/// One picked or found region. The mask is stored as run lengths: how many voxels are not in
/// the region, how many are, how many are not, and so on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionDraft {
    pub origin: [u32; 3],
    pub size: [u32; 3],
    pub runs: Vec<u64>,
    pub seed: [u32; 3],
    pub seed_value: u32,
    pub hit_limit: bool,
}

impl RegionDraft {
    pub fn of(r: &Region) -> Self {
        let mut runs = Vec::new();
        let (mut inside, mut length) = (false, 0u64);
        for &v in &r.mask.data {
            if (v != 0) != inside {
                runs.push(length);
                (inside, length) = (!inside, 0);
            }
            length += 1;
        }
        runs.push(length);
        Self { origin: r.bbox.origin, size: r.mask.size, runs, seed: r.seed, seed_value: r.seed_value, hit_limit: r.hit_limit }
    }

    /// The region again. Error when the box leaves a volume of `dims` voxels or the runs do not
    /// fill the box exactly.
    pub fn region(&self, dims: Dims) -> Result<Region> {
        let bad = || Error::invalid("the draft has a picked region that does not fit the scan");
        let d = dims.as_array();
        if (0..3).any(|a| self.size[a] == 0 || self.origin[a].checked_add(self.size[a]).is_none_or(|end| end > d[a])) {
            return Err(bad());
        }
        let voxels = self.size.iter().map(|&s| u64::from(s)).product::<u64>();
        let total = self.runs.iter().try_fold(0u64, |sum, &r| sum.checked_add(r)).ok_or_else(bad)?;
        if total != voxels {
            return Err(bad());
        }
        let mut data = Vec::with_capacity(voxels as usize);
        for (i, &length) in self.runs.iter().enumerate() {
            data.resize(data.len() + length as usize, u8::from(i % 2 == 1));
        }
        let selected = data.iter().filter(|&&v| v != 0).count() as u64;
        Ok(Region {
            bbox: VoxelBox::new(self.origin, self.size),
            mask: Block { size: self.size, data },
            voxels: selected,
            seed: self.seed,
            seed_value: self.seed_value,
            hit_limit: self.hit_limit,
        })
    }
}

/// An object table with what cannot be found again from its rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableDraft {
    pub objects: Vec<ObjectRecord>,
    pub checked: bool,
    pub single_volume_um3: Option<f64>,
    pub surface_mm2: Option<f64>,
}

impl TableDraft {
    pub fn of(table: &ObjectTable) -> Self {
        let s = table.summary();
        Self { objects: table.objects().to_vec(), checked: s.checked, single_volume_um3: s.single_volume_um3, surface_mm2: s.surface_mm2 }
    }

    /// The table as it was: the objects keep their classes and states.
    pub fn table(&self, rules: &ObjectRules, method: &str) -> Result<ObjectTable> {
        ObjectTable::restore(self.objects.clone(), rules, method, self.single_volume_um3, self.surface_mm2, self.checked)
    }
}

/// The objects of the picker: the regions and their table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PickDraft {
    pub picked: Vec<RegionDraft>,
    pub found: Vec<RegionDraft>,
    pub table: TableDraft,
}

impl PickDraft {
    pub fn of(picker: &Picker, table: &ObjectTable) -> Self {
        Self {
            picked: picker.picked().iter().map(RegionDraft::of).collect(),
            found: picker.found().iter().map(RegionDraft::of).collect(),
            table: TableDraft::of(table),
        }
    }

    /// The picker with its regions. It has nothing to undo.
    pub fn picker(&self, dims: Dims) -> Result<Picker> {
        let all = |list: &[RegionDraft]| list.iter().map(|r| r.region(dims)).collect::<Result<Vec<_>>>();
        let picker = Picker::from_regions(all(&self.picked)?, all(&self.found)?);
        if self.table.objects.len() != picker.picked().len() + picker.found().len() {
            return Err(Error::invalid("the draft has another number of objects than of regions"));
        }
        Ok(picker)
    }
}

/// A count from a classifier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassifiedDraft {
    /// Name and version of the saved classifier; `None` = it was not saved.
    pub classifier: Option<(String, u32)>,
    /// The label file of the count, relative to the project folder; `None` when it was a
    /// temporary file.
    pub labels_file: Option<PathBuf>,
    /// Label value of the class that was counted.
    pub particle: u8,
    /// The name of that class; empty in a draft of a program version that did not record it.
    #[serde(default)]
    pub counted_class: String,
    /// Radius of "Smooth the result" of the classes; 0: not smoothed.
    #[serde(default)]
    pub smoothing: u32,
    /// The classes were made with a second pass.
    #[serde(default)]
    pub second_pass: bool,
    /// What the neighbours changed: the share, and the largest change in words.
    #[serde(default)]
    pub changed: Option<f64>,
    #[serde(default)]
    pub changed_most: String,
    pub tiling_line: String,
    pub table: TableDraft,
    /// Objects that the surface rule left out.
    pub dropped: Vec<ObjectRecord>,
    /// The surface rule that the objects were made with: the distance, and whether it keeps
    /// the objects away from the specimen.
    pub surface_um: Option<f64>,
    pub surface_away: bool,
    /// The objects are those of a mask, counted without a classifier.
    #[serde(default)]
    pub from_mask: bool,
    /// The text of the rule of the mask that the count was made with; empty without one.
    #[serde(default)]
    pub mask: String,
}

/// The working count of one scan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub version: u32,
    /// Size and voxel size of the volume as it was loaded: the voxels of the draft are those.
    pub dims: Dims,
    pub voxel_um: [f64; 3],
    /// The count of the table that was on the screen, for the project screens.
    pub total: u32,
    /// The table on the screen was that of the picks.
    pub shows_picks: bool,
    pub picks: Option<PickDraft>,
    pub classified: Option<ClassifiedDraft>,
    /// [`CountSettings::text`] of the settings that the tables were made with.
    pub settings: String,
}

impl Draft {
    pub fn text(&self) -> Result<String> {
        serde_json::to_string(self).map_err(|e| Error::other(format!("the draft cannot be written: {e}")))
    }

    pub fn read(text: &str) -> Result<Self> {
        let draft: Self = serde_json::from_str(text).map_err(|e| Error::invalid(format!("the draft cannot be read: {e}")))?;
        if draft.version != DRAFT_VERSION {
            return Err(Error::invalid(format!("the draft has the version {}, which this program does not know", draft.version)));
        }
        Ok(draft)
    }

    /// Was the draft made on a volume of this size?
    pub fn fits(&self, dims: Dims, voxel_um: [f64; 3]) -> bool {
        if self.classified.as_ref().and_then(|c| rvox_core::ThresholdRule::from_text(&c.mask)).is_some_and(|r| r.needs_calibration()) {
            return self.dims == dims && self.voxel_um == voxel_um;
        }
        self.dims == dims && (0..3).all(|a| (self.voxel_um[a] - voxel_um[a]).abs() <= 1e-6 * voxel_um[a].abs())
    }
}

/// The limits of the counts of a project that the user set. They belong to the smallest object
/// of the project: when that changes, the limits start anew.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CountLimits {
    pub diameter_um: f64,
    pub min_diameter_um: f64,
    /// `None` = no upper limit.
    pub max_diameter_um: Option<f64>,
    pub min_sphericity: f64,
    pub max_elongation: Option<f64>,
    pub split: bool,
    /// The surface rule: the distance, and whether it keeps the objects away from the specimen.
    pub surface_um: Option<f64>,
    pub surface_away: bool,
    /// The rule for clumps of one-particle size. Files of version 0.3 do not have it: on.
    #[serde(default = "rule_on")]
    pub clump_rule: bool,
}

fn rule_on() -> bool {
    true
}

impl CountLimits {
    pub fn of(s: &CountSettings, diameter_um: f64) -> Self {
        let finite = |v: f64| v.is_finite().then_some(v);
        Self {
            diameter_um,
            min_diameter_um: s.rules.min_diameter_um,
            max_diameter_um: finite(s.rules.max_diameter_um),
            min_sphericity: s.rules.min_sphericity,
            max_elongation: finite(s.rules.max_elongation),
            split: s.split.is_some(),
            surface_um: s.shell_um,
            surface_away: s.shell_side == ShellSide::Away,
            clump_rule: s.clump_rule(),
        }
    }

    pub fn text(&self) -> Result<String> {
        serde_json::to_string_pretty(self).map_err(|e| Error::other(e.to_string()))
    }

    /// `None` for a text that cannot be read or that belongs to another smallest object.
    pub fn read(text: &str, diameter_um: f64) -> Option<Self> {
        let limits: Self = serde_json::from_str(text).ok()?;
        ((limits.diameter_um - diameter_um).abs() <= 1e-9 * diameter_um.abs()).then_some(limits)
    }

    /// Put the limits into settings that were made for the same smallest object.
    pub fn apply(&self, s: &mut CountSettings) {
        s.rules.min_diameter_um = self.min_diameter_um;
        s.rules.max_diameter_um = self.max_diameter_um.unwrap_or(f64::INFINITY);
        s.rules.min_sphericity = self.min_sphericity;
        s.rules.max_elongation = self.max_elongation.unwrap_or(f64::INFINITY);
        if !self.split {
            s.split = None;
        }
        s.set_clump_rule(self.clump_rule);
        // Also before the classifier is loaded (no specimen class yet): the count itself takes
        // the rule away when there is no specimen class.
        s.shell_um = self.surface_um;
        s.shell_side = if self.surface_away { ShellSide::Away } else { ShellSide::Near };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region() -> Region {
        // A box of 3 x 2 x 1 voxels with the voxels 0, 1 and 5 selected.
        Region {
            bbox: VoxelBox::new([4, 5, 6], [3, 2, 1]),
            mask: Block { size: [3, 2, 1], data: vec![1, 1, 0, 0, 0, 1] },
            voxels: 3,
            seed: [4, 5, 6],
            seed_value: 200,
            hit_limit: false,
        }
    }

    #[test]
    fn a_region_comes_back() {
        let r = region();
        let d = RegionDraft::of(&r);
        assert_eq!(d.runs, [0, 2, 3, 1]);
        assert_eq!(d.region(Dims::new(10, 10, 10)).unwrap(), r);
        // A volume that is too small, runs that do not fill the box, an empty box.
        assert!(d.region(Dims::new(6, 10, 10)).is_err());
        assert!(RegionDraft { runs: vec![0, 2], ..d.clone() }.region(Dims::new(10, 10, 10)).is_err());
        assert!(RegionDraft { runs: vec![u64::MAX, 2], ..d.clone() }.region(Dims::new(10, 10, 10)).is_err());
        assert!(RegionDraft { size: [0, 2, 1], runs: vec![0], ..d }.region(Dims::new(10, 10, 10)).is_err());
    }

    #[test]
    fn a_draft_is_read_back() {
        let draft = Draft {
            version: DRAFT_VERSION,
            dims: Dims::new(8, 9, 10),
            voxel_um: [2.5; 3],
            total: 7,
            shows_picks: false,
            picks: None,
            classified: Some(ClassifiedDraft {
                classifier: Some(("demo".into(), 2)),
                labels_file: Some(PathBuf::from("results/a/demo-v2/labels.rvseg")),
                particle: 2,
                counted_class: "b".into(),
                smoothing: 1,
                second_pass: true,
                changed: Some(0.25),
                changed_most: "a → b 20 %".into(),
                tiling_line: String::new(),
                table: TableDraft { objects: Vec::new(), checked: true, single_volume_um3: None, surface_mm2: Some(0.5) },
                dropped: Vec::new(),
                surface_um: Some(30.0),
                from_mask: true,
                mask: "rule".into(),
                surface_away: true,
            }),
            settings: "count-settings 1".into(),
        };
        let text = draft.text().unwrap();
        assert_eq!(Draft::read(&text).unwrap(), draft);
        assert!(draft.fits(Dims::new(8, 9, 10), [2.5; 3]));
        assert!(!draft.fits(Dims::new(8, 9, 10), [5.0; 3]) && !draft.fits(Dims::new(4, 9, 10), [2.5; 3]));
        let almost = [2.500000001; 3];
        assert!(draft.fits(draft.dims, almost));
        let mut physical = draft.clone();
        let mut rule = rvox_core::ThresholdRule::manual(rvox_core::Keep::Above, 70, 255);
        rule.set_extent(rvox_core::ExtentMinimum { um: 2.5000000005, all_axes: false });
        physical.classified.as_mut().unwrap().mask = rule.text();
        assert!(physical.fits(draft.dims, draft.voxel_um));
        assert!(!physical.fits(draft.dims, almost));
        // A calibrated volume loaded at step three must survive the JSON round trip exactly.
        physical.voxel_um = [0.15 * 3.0; 3];
        let reopened = Draft::read(&physical.text().unwrap()).unwrap();
        assert!(reopened.fits(draft.dims, physical.voxel_um));
        assert!(!reopened.fits(draft.dims, [0.45; 3]));
        assert!(Draft::read("{}").is_err());
        assert!(Draft::read(&text.replace("\"version\":1", "\"version\":9")).is_err());
    }

    #[test]
    fn limits_are_kept_for_their_object() {
        let mut s = CountSettings { specimen_class: Some(0), ..CountSettings::for_object(20.0, 2.5, 1) };
        s.rules.min_sphericity = 0.75;
        s.rules.max_elongation = f64::INFINITY;
        s.split = None;
        (s.shell_um, s.shell_side) = (Some(30.0), ShellSide::Away);
        let text = CountLimits::of(&s, 20.0).text().unwrap();
        assert!(CountLimits::read(&text, 25.0).is_none() && CountLimits::read("{}", 20.0).is_none());
        let mut fresh = CountSettings { specimen_class: Some(0), ..CountSettings::for_object(20.0, 2.5, 1) };
        CountLimits::read(&text, 20.0).unwrap().apply(&mut fresh);
        assert_eq!(fresh, s);
    }
}
