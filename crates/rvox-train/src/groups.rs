//! A proposal of classes: groups of voxels that look alike, found without painting.
//!
//! [`Proposal`] is what "Propose classes" found and what is stored with a scan: the centres in the
//! space of the features, how the features were brought to one scale, and the table of the groups.
//! [`Centres`] is the rule that comes out of it: each voxel belongs to the group of the nearest
//! centre. `propose.rs` finds the centres.

use crate::samples::write_then_rename;
use rvox_core::{Error, FeatureSet, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Version of the file.
const FORMAT: u32 = 1;

/// Smallest and largest number of groups that can be asked for.
pub const GROUPS: (u32, u32) = (2, 8);

/// The name of a group that the user did not name, from its place in the table (0 = the first).
pub(crate) fn first_name(place: usize) -> String {
    format!("Group {}", place + 1)
}

/// One group of the table: one centre, or several that the user merged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    /// The numbers of its centres.
    pub centres: Vec<u8>,
    /// Its share of the voxels that were looked at, 0 to 1.
    pub share: f32,
    /// Mean grey value of those voxels, as stored in the scan.
    pub grey: f32,
    /// Make a class of it.
    pub ticked: bool,
}

/// The groups that were found in a scan. See the module text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    format: u32,
    /// The number of groups that was asked for, and the seed of all random choices.
    pub k: u32,
    pub seed: u64,
    /// The features, with scales in voxels of `voxel_um` micrometres.
    pub features: FeatureSet,
    pub voxel_um: f64,
    /// Voxels that were looked at.
    pub samples: u32,
    /// Mean of each channel over those voxels, and the width that stands for 1: the standard
    /// deviation, divided by the weight of the channel (see `propose.rs`). 0: the channel does not
    /// count.
    pub mean: Vec<f32>,
    pub width: Vec<f32>,
    /// `k` centres in standardised values, `(value - mean) / width`, centre after centre.
    pub centres: Vec<f32>,
    pub groups: Vec<Group>,
    /// The rule of the mask that the voxels were taken from; `None`: the whole scan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<String>,
}

impl Proposal {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(k: u32, seed: u64, features: FeatureSet, voxel_um: f64, samples: u32, mean: Vec<f32>, width: Vec<f32>, centres: Vec<f32>, groups: Vec<Group>) -> Self {
        Self { format: FORMAT, k, seed, features, voxel_um, samples, mean, width, centres, groups, mask: None }
    }

    /// Merge the groups with these places in the table into the first of them, which keeps its
    /// name. The groups behind them move up, and those that the user did not name are named after
    /// their new place. False when there are not two.
    pub fn merge(&mut self, places: &[usize]) -> bool {
        let mut places: Vec<usize> = places.iter().copied().filter(|&p| p < self.groups.len()).collect();
        places.sort_unstable();
        places.dedup();
        if places.len() < 2 {
            return false;
        }
        let unnamed: Vec<bool> = self.groups.iter().enumerate().map(|(i, g)| g.name == first_name(i)).collect();
        for &p in places[1..].iter().rev() {
            let other = self.groups.remove(p);
            let first = &mut self.groups[places[0]];
            // Formula: grey = (share1 * grey1 + share2 * grey2) / (share1 + share2).
            let share = first.share + other.share;
            if share > 0.0 {
                first.grey = (first.share * first.grey + other.share * other.grey) / share;
            }
            first.share = share;
            first.centres.extend(other.centres);
            first.ticked |= other.ticked;
        }
        self.groups[places[0]].centres.sort_unstable();
        let mut unnamed = unnamed.into_iter().enumerate().filter(|(i, _)| !places[1..].contains(i)).map(|(_, u)| u);
        for (i, g) in self.groups.iter_mut().enumerate() {
            if unnamed.next() == Some(true) {
                g.name = first_name(i);
            }
        }
        true
    }

    /// The same proposal for a scan with voxels of `voxel_um`: the features keep their size in
    /// micrometres. (A scan can get another voxel size in the project later.)
    pub fn at_voxel_size(mut self, voxel_um: f64) -> Self {
        if (self.voxel_um / voxel_um - 1.0).abs() >= 0.01 {
            self.features = self.features.at_voxel_size(self.voxel_um, voxel_um);
            self.voxel_um = voxel_um;
        }
        self
    }

    /// The rule: the group of a voxel from its feature values.
    pub fn rule(&self) -> Centres {
        let d = self.mean.len();
        let mut group = vec![0u8; self.centres.len() / d.max(1)];
        for (g, at) in self.groups.iter().enumerate() {
            for &c in &at.centres {
                group[usize::from(c)] = g as u8 + 1;
            }
        }
        Centres {
            weights: self.width.iter().map(|&s| if s > 0.0 { 1.0 / (s * s) } else { 0.0 }).collect(),
            centres: self.centres.iter().enumerate().map(|(i, c)| self.mean[i % d] + c * self.width[i % d]).collect(),
            group,
        }
    }

    fn check(&self) -> std::result::Result<(), &'static str> {
        let (d, k) = (self.features.channels(), self.k as usize);
        if d == 0 || k == 0 || k > 255 {
            return Err("it has no groups or no features");
        }
        if self.mean.len() != d || self.width.len() != d || self.centres.len() != d * k {
            return Err("the numbers of its centres do not fit its features");
        }
        let numbers = || self.mean.iter().chain(&self.width).chain(&self.centres);
        if !numbers().all(|v| v.is_finite()) || !(self.voxel_um.is_finite() && self.voxel_um > 0.0) {
            return Err("a value is not a finite number");
        }
        let mut centres: Vec<u8> = self.groups.iter().flat_map(|g| g.centres.iter().copied()).collect();
        centres.sort_unstable();
        if !centres.iter().copied().map(usize::from).eq(0..k) || self.groups.iter().any(|g| g.centres.is_empty()) {
            return Err("its table does not name each centre once");
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| Error::other(format!("cannot encode the proposal: {e}")))?;
        write_then_rename(path, &bytes)
    }

    /// Read a file of [`save`](Self::save). One that does not fit together is refused.
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        let bad = |what: &str| Error::invalid(format!("proposal file {}: {what}", path.display()));
        let p: Self = serde_json::from_slice(&bytes).map_err(|e| bad(&e.to_string()))?;
        if p.format != FORMAT {
            return Err(Error::unsupported(format!("proposal file {}: format {}", path.display(), p.format)));
        }
        p.check().map_err(bad)?;
        Ok(p)
    }
}

/// Each voxel belongs to the group of the nearest centre.
///
/// Formula: `distance = sum over the channels of w (v - c)^2`, with the value `v` of the voxel, the
/// centre `c` and `w = 1 / width^2`: the squared distance of the standardised values. A channel
/// that has one value everywhere has the weight 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Centres {
    /// The weight of each channel.
    pub(crate) weights: Vec<f32>,
    /// The centres in the units of the features, centre after centre.
    pub(crate) centres: Vec<f32>,
    /// The number of the group (1, 2, ...) of each centre.
    pub(crate) group: Vec<u8>,
}

impl Centres {
    pub fn channels(&self) -> usize {
        self.weights.len()
    }

    /// The group of a voxel with these feature values (1 = the first group), its squared distance
    /// to the nearest centre of that group, and to the nearest centre of any other group.
    #[inline]
    pub fn nearest(&self, value: impl Fn(usize) -> f32) -> (u8, f32, f32) {
        let d = self.weights.len();
        let (mut best, mut near, mut next) = (0, f32::INFINITY, f32::INFINITY);
        for (c, &group) in self.centres.chunks_exact(d).zip(&self.group) {
            let mut sum = 0.0;
            for a in 0..d {
                let off = value(a) - c[a];
                sum += self.weights[a] * off * off;
            }
            if sum < near {
                if group != best {
                    next = near;
                }
                (best, near) = (group, sum);
            } else if group != best && sum < next {
                next = sum;
            }
        }
        (best, near, next)
    }
}

/// How clearly a voxel belongs to its group.
///
/// Formula: `clear = 1 - sqrt(own) / sqrt(next)`, with the squared distances to the nearest centre
/// of its own group and of any other group. 1: it lies on its centre. 0: half way between two
/// groups, or far from all of them. Example: distances 1 and 4 give 1 - 1/4 = 0.75.
pub fn clearness(own: f32, next: f32) -> f32 {
    if next > 0.0 { 1.0 - (own / next).max(0.0).sqrt() } else { 0.0 }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rvox_core::{FeatureKind, FeatureSpec, Neighbourhood};

    pub(crate) fn proposal() -> Proposal {
        let f = |sigma_vox| FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox };
        let features = FeatureSet { version: 1, neighbourhood: Neighbourhood::Volume3D, features: vec![f(1.0), f(2.0)] };
        let group = |i: u8, share, grey| Group { name: format!("Group {}", i + 1), centres: vec![i], share, grey, ticked: true };
        let groups = vec![group(0, 0.5, 10.0), group(1, 0.3, 100.0), group(2, 0.2, 200.0)];
        // Standardised centres at 0, 1 and 3 on both channels.
        Proposal::new(3, 1, features, 2.0, 1000, vec![0.5, 0.4], vec![0.1, 0.2], vec![0.0, 0.0, 1.0, 1.0, 3.0, 3.0], groups)
    }

    #[test]
    fn the_rule_is_the_distance_of_standardised_values() {
        let mut p = proposal();
        let rule = p.rule();
        // Standardised (0.4, 0.4): 0.32 from the first centre, 0.72 from the second.
        let v = [0.54, 0.48];
        let (group, own, next) = rule.nearest(|a| v[a]);
        assert_eq!(group, 1);
        assert!((own - 0.32).abs() < 1e-4 && (next - 0.72).abs() < 1e-4, "{own} {next}");
        assert!((clearness(own, next) - (1.0 - (0.32f32 / 0.72).sqrt())).abs() < 1e-3);
        // Merged with the second one: the next group is the third, at 2 * 2.6^2.
        assert!(p.merge(&[1, 0]));
        let (group, own, next) = p.rule().nearest(|a| v[a]);
        assert_eq!((group, p.groups.len()), (1, 2));
        assert!((own - 0.32).abs() < 1e-4 && (next - 13.52).abs() < 1e-3, "{own} {next}");
        assert_eq!(p.groups[0].name, "Group 1");
        assert!((p.groups[0].share - 0.8).abs() < 1e-6 && (p.groups[0].grey - 43.75).abs() < 1e-3);
        assert_eq!(p.groups[1].name, "Group 2", "named after its new place");
        assert!(!p.merge(&[1]) && !p.merge(&[1, 1]) && !p.merge(&[0, 9]));
        // A channel without any spread does not count.
        p.width[1] = 0.0;
        assert_eq!(p.rule().weights[1], 0.0);
        assert_eq!((clearness(0.0, 4.0), clearness(4.0, 4.0), clearness(0.0, 0.0)), (1.0, 0.0, 0.0));
    }

    #[test]
    fn the_file_comes_back_and_a_broken_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.proposal.json");
        let mut p = proposal();
        p.mask = Some("from 20".into());
        p.save(&path).unwrap();
        assert_eq!(Proposal::load(&path).unwrap(), p);
        for (from, to) in [("\"format\": 1", "\"format\": 9"), ("\"k\": 3", "\"k\": 4"), ("\"voxel_um\": 2.0", "\"voxel_um\": 0.0")] {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(from), "{text}");
            let broken = dir.path().join("b.json");
            std::fs::write(&broken, text.replace(from, to)).unwrap();
            assert!(Proposal::load(&broken).is_err(), "{to}");
        }
        p.groups[1].centres = vec![0];
        p.save(&path).unwrap();
        assert!(Proposal::load(&path).is_err());
    }

    #[test]
    fn features_keep_their_physical_size() {
        let p = proposal().at_voxel_size(4.0);
        assert_eq!(p.features.features.iter().map(|f| f.sigma_vox).collect::<Vec<_>>(), [0.5, 1.0]);
        assert_eq!(p.voxel_um, 4.0);
        assert_eq!(proposal().at_voxel_size(2.01), proposal());
    }
}
