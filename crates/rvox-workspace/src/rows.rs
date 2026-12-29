//! One row per scan, and the scans grouped by a factor.

use crate::Workspace;
use rvox_core::{
    BorderNote, CLASS_CLUMP, CLASS_DEBRIS, CLASS_ELONGATED, CLASS_PARTICLE, DatasetEntry, Dims, ObjectRecord,
    ObjectState, RESULT_SUMMARY_FILE, ResolutionCheck, ResultRef, ResultSummary, ReviewStatus, resolution_check,
};
use rvox_project::{MASK_NAME, PICKS_NAME, ResultStatus, SourceStatus};
use std::collections::BTreeMap;

/// The state of one scan, for the scan table.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanRow {
    /// The id in the project (it names files). Show `display`, not this.
    pub id: String,
    pub display: String,
    /// Factor -> level. Empty when the project is blind.
    pub levels: BTreeMap<String, String>,
    pub dims: Dims,
    /// The smallest voxel edge in micrometres.
    pub voxel_um: f64,
    /// How well the smallest object is seen at load step 1. None without a target object or
    /// when the voxel size is not known.
    pub resolution: Option<ResolutionCheck>,
    pub has_labels: bool,
    pub result: ResultStatus,
    /// The numbers of the result; None without a result or when its files cannot be read.
    pub summary: Option<ResultSummary>,
    pub review: ReviewStatus,
    /// The count of a draft: work on the scan that is not saved. It is not a result.
    pub draft: Option<u32>,
    /// Name and version of what made the result ("picks" and 0 for picked objects,
    /// "from the mask" and 0 for those of a mask).
    pub classifier: Option<(String, u32)>,
    pub source: SourceStatus,
}

/// The scans of one level. `level` is "" for scans without one.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeGroup {
    pub level: String,
    pub scans: Vec<ScanRow>,
}

/// Result states already looked up, so that a classifier file is read once and not once per
/// scan. The state depends only on the classifier (name, version, hash), the rules hash and the
/// mask.
pub(crate) type StatusCache = BTreeMap<(String, u32, String, String, String), ResultStatus>;

/// The numbers of an object table, counted as the object rules count them.
fn summary_of(objects: &[ObjectRecord], result: &ResultRef) -> ResultSummary {
    let mut s = ResultSummary { objects: objects.len() as u32, ..Default::default() };
    let mut diameters = 0.0;
    for o in objects {
        if o.state == ObjectState::NeedsReview {
            s.to_review += 1;
        }
        match o.border {
            BorderNote::Inside => {}
            BorderNote::NearBorder => s.near_border += 1,
            BorderNote::Reprocessed => s.reprocessed += 1,
            BorderNote::Piece => s.pieces += 1,
        }
        if o.state == ObjectState::Rejected || o.class == CLASS_ELONGATED || o.class == CLASS_DEBRIS {
            s.rejected += 1;
        } else if o.class == CLASS_PARTICLE {
            s.particles += 1;
            diameters += o.equiv_diameter_um;
        } else if o.class == CLASS_CLUMP {
            s.clumps += 1;
            s.in_clumps = s.in_clumps.saturating_add(o.count);
        }
    }
    // The count: single particles plus the particles that the clumps stand for.
    // Example: 90 particles and 4 clumps of 3 each count 90 + 12 = 102.
    s.total = s.particles.saturating_add(s.in_clumps);
    // Mean diameter = sum of the diameters of the particles / their number.
    // Example: 20, 25 and 30 um give 75 / 3 = 25 um. Clumps are left out: their diameter
    // is that of several particles together.
    s.mean_diameter_um = (s.particles > 0).then(|| diameters / f64::from(s.particles));
    s.method = if result.classifier_name == PICKS_NAME && result.classifier_version == 0 {
        PICKS_NAME.to_string()
    } else if result.classifier_name == MASK_NAME {
        MASK_NAME.to_string()
    } else {
        format!("classifier {} v{}", result.classifier_name, result.classifier_version)
    };
    s
}

impl Workspace {
    /// The newest result of a scan: of `classifier`, or of any method when None.
    pub(crate) fn shown_result(&self, scan_id: &str, classifier: Option<&str>) -> Option<&ResultRef> {
        self.store()
            .project()
            .results
            .iter()
            .rev()
            .find(|r| r.dataset_id == scan_id && classifier.is_none_or(|c| r.classifier_name == c))
    }

    pub(crate) fn status_of_result(&self, r: &ResultRef, rules_text: &str, cache: &mut StatusCache) -> ResultStatus {
        let key = (r.classifier_name.clone(), r.classifier_version, r.classifier_hash.clone(), r.rules_hash.clone(), r.mask.clone());
        cache
            .entry(key)
            .or_insert_with(|| self.store().result_status(&r.dataset_id, &r.classifier_name, rules_text))
            .clone()
    }

    /// `summary.json` of a result, or the same numbers from `objects.csv` when that file is
    /// missing. None (and a log line) when the files cannot be read.
    pub(crate) fn summary_of_result(&self, result: &ResultRef) -> Option<ResultSummary> {
        let read = || -> rvox_core::Result<ResultSummary> {
            let objects = self.store().resolve_file(&result.objects_file)?;
            let file = objects.with_file_name(RESULT_SUMMARY_FILE);
            match std::fs::read(&file) {
                Ok(bytes) => serde_json::from_slice(&bytes)
                    .map_err(|e| rvox_core::Error::invalid(format!("{}: {e}", file.display()))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    Ok(summary_of(&rvox_objects::load_objects_csv(&objects)?, result))
                }
                Err(e) => Err(rvox_core::Error::io(&file, e)),
            }
        };
        read().map_err(|e| log::warn!("result of scan {:?}: {e}", result.dataset_id)).ok()
    }

    fn row(
        &self,
        d: &DatasetEntry,
        display: String,
        classifier: Option<&str>,
        rules_text: &str,
        cache: &mut StatusCache,
    ) -> ScanRow {
        let project = self.store().project();
        // The smallest voxel edge is the best case when the voxels are not cubes.
        let voxel_um = d.voxel_um.iter().copied().fold(f64::INFINITY, f64::min);
        let resolution = project
            .target
            .filter(|_| self.voxel_size_known(&d.id))
            .map(|t| resolution_check(t.diameter_um, voxel_um, 1));
        let result = self.shown_result(&d.id, classifier);
        let source = self.store().check_source(&d.id).unwrap_or_else(|e| {
            log::warn!("{}: {e}", d.id);
            SourceStatus::Missing
        });
        ScanRow {
            id: d.id.clone(),
            display,
            levels: if project.blind { BTreeMap::new() } else { d.levels.clone() },
            dims: d.dims,
            voxel_um,
            resolution,
            has_labels: self.store().has_labels(&d.id),
            result: result.map_or(ResultStatus::None, |r| self.status_of_result(r, rules_text, cache)),
            summary: result.and_then(|r| self.summary_of_result(r)),
            review: result.map_or(ReviewStatus::NotStarted, |r| r.review),
            draft: self.store().draft_count(&d.id),
            classifier: result.map(|r| (r.classifier_name.clone(), r.classifier_version)),
            source,
        }
    }

    /// One row per scan for the table, in the order in which they were added (blind: in the
    /// order of the blind names). `classifier`: only results of this classifier count, and
    /// the newest of them is shown; None: the newest result of any method. `rules_text`: the
    /// object rules in force.
    pub fn rows(&self, classifier: Option<&str>, rules_text: &str) -> Vec<ScanRow> {
        let project = self.store().project();
        let names = if project.blind { self.store().blind_names() } else { BTreeMap::new() };
        let mut cache = StatusCache::new();
        let mut rows: Vec<ScanRow> = project
            .datasets
            .iter()
            .map(|d| {
                let display = names.get(&d.id).unwrap_or(&d.id).clone();
                self.row(d, display, classifier, rules_text, &mut cache)
            })
            .collect();
        if project.blind {
            rows.sort_by(|a, b| a.display.cmp(&b.display));
        }
        rows
    }

    /// The scans grouped by the levels of `factor`, in level order; a level without scans is
    /// there with an empty list; scans without a level come last under "". When the project
    /// is blind, or has no such factor, all scans are in one group "".
    pub fn tree(&self, factor: &str, classifier: Option<&str>, rules_text: &str) -> Vec<TreeGroup> {
        let mut rows = self.rows(classifier, rules_text);
        let groups = if self.store().project().blind { Vec::new() } else { self.store().groups(factor) };
        if groups.is_empty() {
            return if rows.is_empty() { Vec::new() } else { vec![TreeGroup { level: String::new(), scans: rows }] };
        }
        groups
            .into_iter()
            .map(|(level, ids)| {
                let scans = ids.iter().filter_map(|id| rows.iter().position(|r| &r.id == id).map(|i| rows.remove(i))).collect();
                TreeGroup { level, scans }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{add_result, classifier, review, summary, workspace};
    use rvox_core::{ResolutionLevel, VoxelBox};
    use rvox_project::StaleReason;

    fn object(id: u32, class: &str, state: ObjectState, d: f64, count: u32, border: BorderNote) -> ObjectRecord {
        ObjectRecord {
            id,
            class: class.into(),
            state,
            voxels: 1,
            volume_um3: 1.0,
            bbox: VoxelBox::default(),
            centroid_vox: [0.0; 3],
            centroid_um: [0.0; 3],
            equiv_diameter_um: d,
            sphericity: 1.0,
            elongation: 1.0,
            mean: 0.0,
            min: 0,
            max: 0,
            confidence: 1.0,
            count,
            region: String::new(),
            border,
        }
    }

    #[test]
    fn rows_without_and_with_results() {
        let (dir, mut w) = workspace(&["a", "b", "c", "d"]);
        let rows = w.rows(None, "r");
        assert_eq!(rows.len(), 4);
        let a = &rows[0];
        assert_eq!((a.id.as_str(), a.display.as_str(), a.voxel_um, a.dims), ("a", "a", 2.5, Dims::new(6, 5, 3)));
        // 25 um object, 2.5 um voxels: 10 voxels across
        assert_eq!(a.resolution.map(|r| (r.voxels_across, r.level)), Some((10.0, ResolutionLevel::Good)));
        assert_eq!((a.result.clone(), a.summary.clone(), a.classifier.clone()), (ResultStatus::None, None, None));
        assert_eq!((a.review, a.has_labels, a.source), (ReviewStatus::NotStarted, false, SourceStatus::Found));

        let v1 = classifier(&mut w, "c");
        add_result(&mut w, "a", Some(&v1), Some(&summary(214)));
        review(&mut w, "a");
        std::fs::write(w.store().labels_path("a"), "x").unwrap();
        // only objects.csv
        let r = add_result(&mut w, "b", Some(&v1), None);
        use ObjectState::{Accepted, Found, NeedsReview, Rejected};
        let table = [
            object(1, "particle", Found, 20.0, 1, BorderNote::Inside),
            object(2, "particle", Accepted, 30.0, 1, BorderNote::NearBorder),
            object(3, "particle", Rejected, 99.0, 1, BorderNote::Inside),
            object(4, "clump", NeedsReview, 40.0, 3, BorderNote::Reprocessed),
            object(5, "debris", Found, 5.0, 1, BorderNote::Piece),
            object(6, "elongated", Found, 5.0, 1, BorderNote::Inside),
        ];
        rvox_objects::save_objects_csv(&w.store().resolve_file(&r.objects_file).unwrap(), &table).unwrap();
        // broken summary file
        let broken = add_result(&mut w, "c", Some(&v1), Some(&summary(1)));
        let file = w.store().resolve_file(&broken.objects_file).unwrap().with_file_name(RESULT_SUMMARY_FILE);
        std::fs::write(file, "{ not json").unwrap();
        // no files at all
        add_result(&mut w, "d", Some(&v1), None);
        std::fs::remove_dir_all(dir.path().join("scans").join("d")).unwrap();

        let rows = w.rows(Some("c"), "r");
        assert_eq!(rows[0].summary.as_ref().unwrap().total, 214);
        assert_eq!((rows[0].result.clone(), rows[0].review, rows[0].has_labels), (ResultStatus::Current, ReviewStatus::Reviewed, true));
        assert_eq!(rows[0].classifier, Some(("c".to_string(), 1)));
        let s = rows[1].summary.clone().unwrap();
        assert_eq!((s.objects, s.particles, s.clumps, s.in_clumps, s.total, s.rejected, s.to_review), (6, 2, 1, 3, 5, 3, 1));
        assert_eq!((s.mean_diameter_um, s.surface_mm2, s.near_border, s.reprocessed, s.pieces), (Some(25.0), None, 1, 1, 1));
        assert_eq!(s.method, "classifier c v1");
        assert_eq!((rows[2].summary.clone(), rows[2].result.clone()), (None, ResultStatus::Current));
        assert_eq!((rows[3].summary.clone(), rows[3].source), (None, SourceStatus::Missing));

        // changed rules, newer classifier, another classifier
        assert!(w.rows(None, "new rules").iter().all(|r| r.result == ResultStatus::Stale(StaleReason::RulesChanged)));
        classifier(&mut w, "c");
        assert!(matches!(w.rows(None, "r")[0].result, ResultStatus::Stale(StaleReason::OlderClassifier { used: 1, latest: 2 })));
        assert!(w.rows(Some("other"), "r").iter().all(|r| r.result == ResultStatus::None && r.summary.is_none()));
        // a pick result is the newest of any method, and is not one of the classifier "c"
        add_result(&mut w, "a", None, Some(&summary(7)));
        let any = w.rows(None, "r");
        assert_eq!((any[0].classifier.clone(), any[0].result.clone()), (Some(("picks".into(), 0)), ResultStatus::Current));
        assert_eq!(any[0].summary.as_ref().unwrap().total, 7);
        assert_eq!(w.rows(Some("c"), "r")[0].summary.as_ref().unwrap().total, 214);
    }

    #[test]
    fn no_resolution_without_target_or_voxel_size() {
        let (dir, mut w) = workspace(&["a"]);
        w.set_target_diameter(None).unwrap();
        assert!(w.rows(None, "")[0].resolution.is_none());
        w.set_target_diameter(Some(25.0)).unwrap();
        let plain = dir.path().join("plain");
        crate::testutil::make_slices(&plain, "p_", 2, None);
        w.add_scan(&plain).unwrap();
        let rows = w.rows(None, "");
        assert!(rows[0].resolution.is_some() && rows[1].resolution.is_none());
    }

    #[test]
    fn tree_order_and_blind() {
        let (_d, mut w) = workspace(&["a", "b", "c", "d"]);
        w.add_level("Group", "Z").unwrap();
        w.add_level("Group", "empty").unwrap();
        w.set_level("c", "Group", "Z").unwrap();
        w.set_level("b", "Group", "Y").unwrap();
        w.set_level("a", "Group", "Z").unwrap();
        let shape = |t: &[TreeGroup]| {
            t.iter()
                .map(|g| (g.level.clone(), g.scans.iter().map(|r| r.id.clone()).collect::<Vec<_>>().join("")))
                .collect::<Vec<_>>()
        };
        let pair = |l: &str, s: &str| (l.to_string(), s.to_string());
        assert_eq!(
            shape(&w.tree("Group", None, "")),
            [pair("Z", "ac"), pair("empty", ""), pair("Y", "b"), pair("", "d")]
        );
        assert_eq!(shape(&w.tree("Nope", None, "")), [pair("", "abcd")]);
        assert_eq!(w.rows(None, "")[0].levels.get("Group").map(String::as_str), Some("Z"));

        w.set_blind(true);
        let rows = w.rows(None, "");
        assert!(rows.iter().all(|r| r.levels.is_empty() && r.display.starts_with("Scan ")));
        assert!(rows.windows(2).all(|p| p[0].display < p[1].display));
        assert!(rows.iter().all(|r| r.display == w.display_name(&r.id)));
        let tree = w.tree("Group", None, "");
        assert_eq!((tree.len(), tree[0].level.as_str()), (1, ""));
        assert_eq!(tree[0].scans, rows);
    }
}
