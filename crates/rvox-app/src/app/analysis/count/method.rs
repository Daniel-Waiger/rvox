//! The method recorded for a saved result. Read the archive once, when the dialog opens.

use super::RvoxApp;
use rvox_core::{Dims, RESULT_SUMMARY_FILE, ResultRef, ReviewStatus, ThresholdRule, ThresholdSource};
use rvox_count::recipe::{MaskPolicy, ModelPin, Recipe, RecordedSource};
use rvox_project::{MASK_NAME, PICKS_NAME, ProjectStore, hash_text};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::path::Path;

const UNKNOWN: &str = "Unknown";
const HIDDEN: &str = "Hidden in blind mode";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Picks,
    Mask,
    Classifier,
    Unknown,
}

fn kind(result: &ResultRef) -> Kind {
    match (result.classifier_name.as_str(), result.classifier_version, result.classifier_hash.as_str()) {
        (PICKS_NAME, 0, "") => Kind::Picks,
        (MASK_NAME, 0, "") => Kind::Mask,
        (name, version, _) if !name.is_empty() && version > 0 => Kind::Classifier,
        _ => Kind::Unknown,
    }
}

fn same_result(a: &ResultRef, b: &ResultRef) -> bool {
    a.dataset_id == b.dataset_id
        && a.classifier_name == b.classifier_name
        && a.classifier_version == b.classifier_version
        && a.classifier_hash == b.classifier_hash
        && a.rules_hash == b.rules_hash
        && a.created == b.created
        && a.mask == b.mask
        && a.mask_source_voxel_um == b.mask_source_voxel_um
        && a.labels_file == b.labels_file
        && a.objects_file == b.objects_file
}

fn saved_result<'a>(results: &'a [ResultRef], scan: &str, displayed: Option<&ResultRef>) -> Option<&'a ResultRef> {
    results.iter().rev().find(|r| r.dataset_id == scan && displayed.is_none_or(|d| same_result(r, d)))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn text<'a>(record: &'a Value, key: &str) -> Option<&'a str> {
    record.get(key)?.as_str()
}

fn matches_provenance(result: &ResultRef, record: &Value) -> bool {
    ProjectStore::result_identity(result, record).is_ok()
        && !result.created.is_empty()
        && text(record, "created") == Some(result.created.as_str())
        && text(record, "dataset_id") == Some(result.dataset_id.as_str())
        && text(record, "classifier_name") == Some(result.classifier_name.as_str())
        && record.get("classifier_version").and_then(Value::as_u64) == Some(result.classifier_version.into())
        && text(record, "classifier_hash") == Some(result.classifier_hash.as_str())
        && text(record, "rules_hash") == Some(result.rules_hash.as_str())
        && text(record, "objects_file").is_none_or(|path| Path::new(path) == result.objects_file.as_path())
        && match record.get("mask") {
            Some(mask) => mask.as_str() == Some(result.mask.as_str()),
            None => result.mask.is_empty(),
        }
}

enum Provenance {
    Matched(Value),
    Unmatched,
    Unavailable,
}

impl Provenance {
    fn load(result: &ResultRef, folder: &Path) -> Self {
        match read_json(&folder.join("provenance.json")) {
            Some(record) if matches_provenance(result, &record) => Self::Matched(record),
            Some(_) => Self::Unmatched,
            None => Self::Unavailable,
        }
    }

    fn record(&self) -> Option<&Value> {
        match self {
            Self::Matched(record) => Some(record),
            Self::Unmatched | Self::Unavailable => None,
        }
    }

    fn verified_rules(&self, result: &ResultRef) -> Option<&str> {
        text(self.record()?, "rules").filter(|t| hash_text(t) == result.rules_hash)
    }
}

type Rows = Vec<(&'static str, String)>;

#[derive(Debug, PartialEq)]
struct Summary {
    sections: Vec<(&'static str, Rows)>,
    archive_note: Option<&'static str>,
    recipe: Option<Recipe>,
}

/// Show only known scalar fields and names. Never show raw archive text, paths or errors.
fn name(value: Option<&str>) -> &str {
    value
        .filter(|value| !value.trim().is_empty() && !value.contains(['/', '\\']) && !value.chars().any(char::is_control))
        .unwrap_or(UNKNOWN)
}

fn hash(value: Option<&str>) -> &str {
    value.filter(|value| value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or(UNKNOWN)
}

fn spacing(value: Option<[f64; 3]>) -> String {
    match value {
        Some([x, y, z]) if [x, y, z].into_iter().all(|v| v.is_finite() && v > 0.0) => {
            format!("{x} × {y} × {z} µm")
        }
        _ => UNKNOWN.into(),
    }
}

fn archived_field<T: DeserializeOwned>(record: Option<&Value>, key: &str) -> Option<T> {
    serde_json::from_value(record?.get(key)?.clone()).ok()
}

fn number(value: Option<&str>, unit: &str, infinity: &str) -> String {
    match value.and_then(|v| v.parse::<f64>().ok()) {
        Some(v) if v.is_finite() => format!("{v}{unit}"),
        Some(v) if v == f64::INFINITY => infinity.into(),
        _ => UNKNOWN.into(),
    }
}

fn field<'a>(rules: Option<&'a str>, key: &str) -> Option<&'a str> {
    rules?.lines().find_map(|line| {
        let (found, value) = line.split_once('=')?;
        (found == key).then_some(value)
    })
}

fn count_rows(rules: Option<&str>, kind: Kind) -> Rows {
    // This is the archived CountSettings text. Missing fields in older versions have no
    // historical value. In version 1, an absent shell side means Near when enabled.
    let field = |key| field(rules, key);
    let mut rows = vec![
        ("Minimum equivalent diameter", number(field("min_diameter_um"), " µm", UNKNOWN)),
        ("Maximum equivalent diameter", number(field("max_diameter_um"), " µm", "No limit")),
        ("Minimum sphericity", number(field("min_sphericity"), "", UNKNOWN)),
        ("Maximum elongation", number(field("max_elongation"), "", "No limit")),
        ("Review margin", number(field("review_margin"), "", UNKNOWN)),
        ("Clump volume factor", number(field("clump_volume_factor"), "", "Off")),
    ];
    if matches!(kind, Kind::Mask | Kind::Classifier) {
        let neighbours = match field("connectivity") {
            Some("6") => "6 neighbours",
            Some("26") => "26 neighbours",
            _ => UNKNOWN,
        };
        let max = field("max_object_voxels").and_then(|v| v.parse::<u64>().ok()).map_or_else(|| UNKNOWN.into(), |v| format!("{v} voxels"));
        let split = match field("split") {
            Some("watershed") => format!(
                "Watershed · 26 neighbours · depth {} · smoothing {}",
                number(field("min_depth_um"), " µm", UNKNOWN),
                number(field("smooth_vox"), " voxels", UNKNOWN),
            ),
            Some("none") => "Off".into(),
            _ => UNKNOWN.into(),
        };
        rows.extend([("Connectivity setting", neighbours.into()), ("Maximum reprocessed box", max), ("Splitting", split)]);
    }
    if kind == Kind::Classifier {
        let shell = match (field("shell_um"), field("shell_side")) {
            (Some("none"), _) => "Off".into(),
            (Some(um), side) => match (um.parse::<f64>().ok().filter(|v| v.is_finite()), side) {
                (Some(um), Some("away")) => format!("Farther than {um} µm"),
                (Some(um), Some("near")) => format!("Within {um} µm"),
                (Some(um), None) if rules.is_some_and(|t| t.starts_with("count-settings 1\n")) => {
                    format!("Within {um} µm")
                }
                _ => UNKNOWN.into(),
            },
            (None, _) => UNKNOWN.into(),
        };
        rows.push(("Specimen surface rule", shell));
    }
    rows
}

fn mask_rows(result: &ResultRef, origin: &Provenance, rules: Option<&str>) -> Rows {
    let rule = (!matches!(origin, Provenance::Unmatched)).then(|| ThresholdRule::from_text(&result.mask)).flatten();
    let Some(rule) = rule.filter(|r| r.check().is_ok()) else {
        let known_unmasked =
            kind(result) == Kind::Classifier && result.mask.is_empty() && rules.is_some_and(|t| t.starts_with("count-settings 1\n"));
        return vec![("Threshold and cleanup", if known_unmasked { "No mask" } else { UNKNOWN }.into())];
    };
    let mut rows = vec![
        (
            "Threshold policy",
            match rule.source {
                ThresholdSource::Manual { .. } => "Fixed raw values".into(),
                ThresholdSource::Auto { .. } => "Calculated for each scan".into(),
            },
        ),
        ("Threshold and cleanup", rule.words()),
    ];
    if matches!(rule.source, ThresholdSource::Auto { .. }) {
        rows.push(("Calculated raw thresholds", UNKNOWN.into()));
    }
    if !rule.has_clean_up() {
        rows.push(("Cleanup", "None".into()));
    }
    if rule.needs_calibration() {
        let used = result.mask_source_voxel_um.or_else(|| archived_field(origin.record(), "mask_source_voxel_um"));
        rows.push(("Source voxel size used by cleanup", spacing(used)));
    }
    rows
}

fn recipe_from_saved(result: &ResultRef, origin: &Provenance, rules: Option<&str>) -> Option<Recipe> {
    let source = match kind(result) {
        Kind::Mask => RecordedSource::Mask,
        Kind::Classifier => RecordedSource::Classifier { model: ModelPin::new(result.classifier_version, &result.classifier_hash).ok() },
        Kind::Picks | Kind::Unknown => return None,
    };
    let mask = if matches!(origin, Provenance::Unmatched) {
        None
    } else if result.mask.is_empty() && kind(result) == Kind::Classifier && rules.is_some_and(|t| t.starts_with("count-settings 1\n")) {
        Some(MaskPolicy::Unmasked {})
    } else {
        ThresholdRule::from_text(&result.mask).and_then(|rule| MaskPolicy::from_rule(rule).ok())
    };
    Recipe::from_archive("Saved method".into(), source, mask, rules).ok()
}

impl Summary {
    fn load(store: &ProjectStore, result: &ResultRef, display_name: &str, blind: bool) -> Self {
        let Some(folder) = store.resolve_file(&result.objects_file).ok().and_then(|file| file.parent().map(Path::to_path_buf)) else {
            return Self::new(result, display_name, blind, &Provenance::Unavailable, None);
        };
        let origin = Provenance::load(result, &folder);
        let summary = (origin.record().is_some() && kind(result) == Kind::Classifier && !blind)
            .then(|| read_json::<Value>(&folder.join(RESULT_SUMMARY_FILE)))
            .flatten();
        Self::new(result, display_name, blind, &origin, summary.as_ref())
    }

    fn new(result: &ResultRef, display_name: &str, blind: bool, origin: &Provenance, summary: Option<&Value>) -> Self {
        let kind = kind(result);
        let saved_review = match result.review {
            ReviewStatus::NotStarted => "Not started",
            ReviewStatus::InReview => "In review",
            ReviewStatus::Reviewed => "Reviewed",
        };
        let archived = origin.record();
        let rules = origin.verified_rules(result);
        let method = match kind {
            Kind::Picks => "Picked by hand",
            Kind::Mask => "Counted from the mask",
            Kind::Classifier => "Counted with a classifier",
            Kind::Unknown => UNKNOWN,
        };
        let mut result_rows = vec![
            ("Method", method.into()),
            ("Saved review", saved_review.into()),
            ("RVox version", name(Some(&result.app_version)).into()),
            ("Saved at (UTC)", name(Some(&result.created)).into()),
        ];
        match kind {
            Kind::Classifier => {
                let model = if blind { HIDDEN } else { name(Some(&result.classifier_name)) };
                let expected = format!("classifier {} v{}", result.classifier_name, result.classifier_version);
                let class = summary
                    .filter(|s| archived.is_some() && text(s, "method") == Some(expected.as_str()))
                    .and_then(|s| text(s, "counted_class"));
                let index = rules.and_then(super::class_in_text).filter(|&v| v < u8::MAX);
                result_rows.extend([
                    ("Classifier", model.into()),
                    ("Classifier version", result.classifier_version.to_string()),
                    ("Classifier hash", hash(Some(&result.classifier_hash)).into()),
                    ("Counted class", if blind { HIDDEN } else { name(class) }.into()),
                    ("Counted class index", index.map_or_else(|| UNKNOWN.into(), |v| v.to_string())),
                ]);
            }
            Kind::Mask => result_rows.push(("Counted class", "Mask foreground".into())),
            Kind::Picks => result_rows.extend([
                ("Manual selections", "Made in the 3D view. An automated count cannot reproduce these selections.".into()),
                ("Picking settings", UNKNOWN.into()),
            ]),
            Kind::Unknown => (),
        }

        let dims = archived_field::<Dims>(archived, "dims")
            .filter(|d| !d.as_array().contains(&0))
            .map_or_else(|| UNKNOWN.into(), |d| format!("{} × {} × {} voxels", d.x, d.y, d.z));
        let mut scan_rows = vec![("Scan", name(Some(display_name)).into())];
        if !blind {
            scan_rows.push(("Saved source fingerprint (sampled)", hash(archived.and_then(|a| text(a, "dataset_fingerprint"))).into()));
        }
        // The provenance grid describes the source, not the grid that was counted. The
        // associated labels file can be overwritten by an interactive count before it is saved.
        scan_rows.extend([
            ("Recorded source dimensions", dims),
            ("Recorded source voxel size", spacing(archived_field(archived, "voxel_um"))),
            // The project uses a placeholder spacing for uncalibrated scans. Provenance
            // records the numeric spacing only, so it cannot establish calibration status.
            ("Source calibration status", UNKNOWN.into()),
            ("Loaded grid, voxel size, step and crop", UNKNOWN.into()),
        ]);

        let mut sections = vec![("Saved result", result_rows), ("Scan geometry", scan_rows)];
        if matches!(kind, Kind::Mask | Kind::Classifier) {
            sections.push(("Mask", mask_rows(result, origin, rules)));
        }
        sections.push(("Object rules", count_rows(rules, kind)));
        let archive_note = match origin {
            Provenance::Matched(_) if rules.is_none() => Some("Archived object rules are unavailable or could not be verified."),
            Provenance::Matched(_) => None,
            Provenance::Unmatched => Some("The provenance file does not match the saved result."),
            Provenance::Unavailable => Some("The saved result has no readable provenance file."),
        };
        Self { sections, archive_note, recipe: recipe_from_saved(result, origin, rules) }
    }
}

pub(super) struct Dialog {
    scan: String,
    blind: bool,
    summary: Option<Summary>,
}

pub(super) fn control(app: &mut RvoxApp, ui: &mut egui::Ui) {
    let (Some(scan), Some(workspace)) = (app.analysis.scan.as_deref(), app.analysis.workspace.as_ref()) else {
        return;
    };
    let count = &app.analysis.count;
    let store = workspace.store();
    let displayed = count.displayed_result();
    let available = displayed.is_some() || store.newest_result(scan).is_some();
    let has_table = count.table().is_some();
    let button = ui.add_enabled(available, egui::Button::new("Show method"));
    if rvox_ui_help::tip(button, "count.review.method").clicked() {
        let blind = store.project().blind;
        // Open the persisted project to exclude failed saves and honour backup recovery.
        let summary = ProjectStore::open_read_only(store.folder()).ok().and_then(|saved| {
            let result = saved_result(&saved.project().results, scan, displayed)?;
            let display =
                if blind { store.blind_names().remove(scan).unwrap_or_else(|| "Blind scan".into()) } else { workspace.display_name(scan) };
            Some(Summary::load(&saved, result, &display, blind))
        });
        app.analysis.count.method_dialog = Some(Dialog { scan: scan.to_string(), blind, summary });
    }
    if !available && has_table {
        ui.label("Save the result to see its recorded method.");
    }
}

pub(super) fn window(app: &mut RvoxApp, ctx: &egui::Context) {
    let count = &mut app.analysis.count;
    let Some(dialog) = &count.method_dialog else {
        return;
    };
    let blind = app.analysis.workspace.as_ref().map(|w| w.store().project().blind);
    if app.analysis.scan.as_deref() != Some(dialog.scan.as_str()) || blind != Some(dialog.blind) {
        count.method_dialog = None;
        return;
    }
    let mut open = true;
    let mut recipe = None;
    egui::Window::new("Saved result method").open(&mut open).default_width(480.0).vscroll(true).show(ctx, |ui| {
        ui.label("Saved settings and review state. The Review table may use different limits.");
        if count.table().is_some() {
            if count.displayed_result().is_some() && count.changed(count.shown) {
                ui.label("The objects on screen include unsaved changes.");
            } else if count.displayed_result().is_none() && dialog.summary.is_some() {
                ui.label("The objects on screen are unsaved. This method describes the latest saved result for this scan.");
            }
        }
        let Some(summary) = &dialog.summary else {
            ui.label("The saved result is unavailable.");
            return;
        };
        if let Some(template) = &summary.recipe
            && rvox_ui_help::tip(ui.button("Create recipe..."), "count.review.recipe").clicked()
        {
            recipe = Some(template.clone());
        }
        if let Some(note) = summary.archive_note {
            ui.label(note);
        }
        for (heading, rows) in &summary.sections {
            ui.separator();
            ui.strong(*heading);
            egui::Grid::new(*heading).num_columns(2).max_col_width(245.0).show(ui, |ui| {
                for (label, value) in rows {
                    ui.label(*label);
                    ui.add(egui::Label::new(value).wrap());
                    ui.end_row();
                }
            });
        }
    });
    if !open || recipe.is_some() {
        count.method_dialog = None;
    }
    if let Some(recipe) = recipe {
        app.analysis.recipe.seed(recipe);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Other, Screen, Shown};
    use super::*;
    use rvox_core::{ForEachScan, Keep, MaskRule, PhysicalMinimum, ThresholdMethod};
    use rvox_count::{CountLimits, CountSettings};
    use serde_json::json;

    fn result(rules: &str) -> ResultRef {
        ResultRef {
            dataset_id: "example_group".into(),
            classifier_name: "Example model".into(),
            classifier_version: 3,
            classifier_hash: hash_text("example model hash"),
            rules_hash: hash_text(rules),
            mask: String::new(),
            mask_source_voxel_um: None,
            labels_file: "results/example_group/example-v3/labels.rvseg".into(),
            objects_file: "results/example_group/example-v3/objects.csv".into(),
            review: ReviewStatus::InReview,
            app_version: "0.4.0".into(),
            created: "2026-12-20T15:35:00Z".into(),
        }
    }

    fn value<'a>(summary: &'a Summary, label: &str) -> Option<&'a str> {
        summary.sections.iter().flat_map(|(_, rows)| rows).find(|(key, _)| *key == label).map(|(_, v)| v.as_str())
    }

    #[test]
    fn legacy_result_explains_missing_evidence_without_live_defaults() {
        // Legacy fixture has a verified fragment of object rules and no counted class index,
        // source calibration, mask evidence, loaded geometry or readable summary file.
        let rules = "object-rules 1\nmin_diameter_um=4\n";
        let result = result(rules);
        let legacy = json!({
            "dataset_id": "example_group",
            "dataset_path": "C:/example/private-scan.raw",
            "classifier_name": "Example model",
            "classifier_version": 3,
            "classifier_hash": result.classifier_hash,
            "rules_hash": result.rules_hash,
            "rules": rules,
            "created": "2026-12-20T15:35:00Z"
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("provenance.json"), serde_json::to_vec(&legacy).unwrap()).unwrap();
        let origin = Provenance::load(&result, dir.path());
        let summary = Summary::new(&result, "example_group", false, &origin, None);
        assert_eq!(value(&summary, "Saved review"), Some("In review"));
        assert_eq!(value(&summary, "Minimum equivalent diameter"), Some("4 µm"));
        for label in [
            "Counted class",
            "Counted class index",
            "Maximum equivalent diameter",
            "Recorded source dimensions",
            "Recorded source voxel size",
            "Source calibration status",
            "Loaded grid, voxel size, step and crop",
            "Threshold and cleanup",
        ] {
            assert_eq!(value(&summary, label), Some(UNKNOWN), "{label}");
        }
        assert!(!format!("{summary:?}").contains("private-scan.raw"));
    }

    #[test]
    fn saved_mask_survives_changes_to_current_source_mask_limits_and_review() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ProjectStore::create(&dir.path().join("example.rvoxproj"), "Example").unwrap();
        let source = dir.path().join("example.raw");
        std::fs::write(&source, [0, 1, 2, 3]).unwrap();
        let scan = store.add_dataset(&source, Dims::new(12, 14, 15), [2.5, 3.0, 3.5]).unwrap();
        let mut rule = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
        rule.set_physical(PhysicalMinimum::VolumeUm3(30.0));
        rule.fill_holes = true;
        rule.grow_voxels = 2;
        let mut settings = CountSettings::for_object(20.0, 2.5, 3);
        let result = store.begin_mask_result(&scan, &rvox_project::with_mask(&settings.text(), &rule.text())).unwrap();
        store.commit_result(result).unwrap();
        store.set_review(&scan, ReviewStatus::Reviewed).unwrap();
        store.save().unwrap();
        let saved = store.newest_result(&scan).unwrap().clone();
        let before = Summary::load(&store, &saved, &scan, false);
        assert_eq!(value(&before, "Saved review"), Some("Reviewed"));
        assert_eq!(value(&before, "Method"), Some("Counted from the mask"));
        assert_eq!(value(&before, "Counted class"), Some("Mask foreground"));
        assert_eq!(value(&before, "Threshold policy"), Some("Calculated for each scan"));
        assert_eq!(value(&before, "Threshold and cleanup"), Some("Otsu, above, minimum volume 30 µm³, holes filled, grown by 2 voxels"));
        assert_eq!(value(&before, "Calculated raw thresholds"), Some(UNKNOWN));
        assert_eq!(value(&before, "Source voxel size used by cleanup"), Some("2.5 × 3 × 3.5 µm"));
        assert_eq!(value(&before, "Recorded source dimensions"), Some("12 × 14 × 15 voxels"));
        assert_eq!(value(&before, "Minimum equivalent diameter"), Some("14 µm"));

        store.project_mut().datasets[0].dims = Dims::new(13, 17, 19);
        store.project_mut().datasets[0].voxel_um = [4.0; 3];
        store.project_mut().mask =
            Some(MaskRule { rule: ThresholdRule::manual(Keep::Below, 0, 61), each: ForEachScan::SameNumbers, lower: 0, upper: 61 });
        settings.rules.min_diameter_um = 55.0;
        store.write_count_limits(&CountLimits::of(&settings, 20.0).text().unwrap()).unwrap();
        store.set_review(&scan, ReviewStatus::NotStarted).unwrap();
        let reopened = ProjectStore::open_read_only(store.folder()).unwrap();
        let selected = saved_result(&reopened.project().results, &scan, Some(&saved)).unwrap();
        assert_eq!(Summary::load(&reopened, selected, &scan, false), before);
    }

    #[test]
    fn classifier_uses_verified_class_and_rules_and_hides_names_in_blind_mode() {
        let rules = "count-settings 1\nparticle_class=3\nmin_diameter_um=14\nshell_um=6\n";
        let result = result(rules);
        let origin = json!({
            "dataset_id": result.dataset_id, "dataset_fingerprint": hash_text("sample fingerprint"),
            "classifier_name": result.classifier_name, "classifier_version": result.classifier_version,
            "classifier_hash": result.classifier_hash, "rules_hash": result.rules_hash,
            "rules": rules, "created": result.created,
        });
        let stored = json!({"method": "classifier Example model v3", "counted_class": "Example class"});
        assert!(matches_provenance(&result, &origin));
        let summary = Summary::new(&result, "example_group", false, &Provenance::Matched(origin.clone()), Some(&stored));
        assert_eq!(value(&summary, "Counted class"), Some("Example class"));
        assert_eq!(value(&summary, "Counted class index"), Some("3"));
        assert_eq!(value(&summary, "Specimen surface rule"), Some("Within 6 µm"));
        assert_eq!(value(&summary, "Threshold and cleanup"), Some("No mask"));

        let blind = Summary::new(&result, "Scan 01", true, &Provenance::Matched(origin.clone()), Some(&stored));
        let rendered = format!("{blind:?}");
        for hidden in ["Example class", "Example model", "example_group", &hash_text("sample fingerprint")] {
            assert!(!rendered.contains(hidden), "exposed {hidden}");
        }
        assert_eq!(value(&blind, "Scan"), Some("Scan 01"));

        let mut conflict = origin.clone();
        conflict["mask"] = json!(ThresholdRule::manual(Keep::Below, 0, 61).text());
        assert!(!matches_provenance(&result, &conflict));
        let mut masked = result.clone();
        masked.mask = conflict["mask"].as_str().unwrap().to_string();
        assert!(!matches_provenance(&masked, &origin));
        assert!(matches_provenance(&masked, &conflict));
        let fixed = Summary::new(&masked, "example_group", false, &Provenance::Matched(conflict.clone()), Some(&stored));
        assert_eq!(value(&fixed, "Threshold policy"), Some("Fixed raw values"));
        assert_eq!(value(&fixed, "Threshold and cleanup"), Some("Manual, to 61"));
        let unmatched = Summary::new(&masked, "example_group", false, &Provenance::Unmatched, Some(&stored));
        assert_eq!(value(&unmatched, "Counted class"), Some(UNKNOWN));
        assert_eq!(value(&unmatched, "Counted class index"), Some(UNKNOWN));
        assert_eq!(value(&unmatched, "Threshold and cleanup"), Some(UNKNOWN));
        conflict["rules"] = json!("count-settings 1\nparticle_class=5\n");
        assert!(Provenance::Matched(conflict).verified_rules(&masked).is_none());
    }

    #[test]
    fn provenance_rejects_invalid_identity_markers() {
        let result = result("example rules");
        let mut record = json!({
            "dataset_id": result.dataset_id,
            "classifier_name": result.classifier_name,
            "classifier_version": result.classifier_version,
            "classifier_hash": result.classifier_hash,
            "rules_hash": result.rules_hash,
            "created": result.created,
        });
        assert!(matches_provenance(&result, &record));

        for invalid in [json!("forged"), Value::Null] {
            record["result_id"] = invalid;
            assert!(!matches_provenance(&result, &record));
        }
    }

    #[test]
    fn picks_are_manual_and_an_unmatched_displayed_result_does_not_select_a_newer_run() {
        let classifier = result("rules");
        let mut picks = classifier.clone();
        picks.classifier_name = PICKS_NAME.into();
        picks.classifier_version = 0;
        picks.classifier_hash.clear();
        let summary = Summary::new(&picks, "example_group", false, &Provenance::Unavailable, None);
        assert_eq!(value(&summary, "Method"), Some("Picked by hand"));
        assert!(value(&summary, "Manual selections").unwrap().contains("cannot reproduce"));
        assert_eq!(value(&summary, "Classifier"), None);

        let scan = classifier.dataset_id.as_str();
        let saved = [classifier.clone(), picks];
        assert_eq!(saved_result(&saved, scan, Some(&classifier)), saved.first());
        assert_eq!(saved_result(&saved, scan, None), saved.last());
        let mut overwritten = classifier.clone();
        overwritten.created = "2026-12-20T15:40:00Z".into();
        assert_eq!(saved_result(&[overwritten], scan, Some(&classifier)), None);
    }

    #[test]
    fn returning_from_picks_keeps_the_original_automated_result() {
        let original = result("original rules");
        let mut picks = result("pick rules");
        picks.classifier_name = PICKS_NAME.into();
        picks.classifier_version = 0;
        picks.classifier_hash.clear();
        let mut screen = Screen {
            shown: Shown::Other,
            other: Some(Other {
                table: rvox_count::ObjectTable::new(Vec::new(), &Default::default(), "classifier"),
                saved_result: Some(original.clone()),
                labels: None,
                scratch: None,
                unusable_draft_labels: None,
                particle: 1,
                tiling_line: String::new(),
                method: None,
                model: None,
                mask: String::new(),
                stored: true,
                changed: false,
                surface: (None, rvox_count::ShellSide::Near),
                dropped: Vec::new(),
                decided: Default::default(),
            }),
            ..Default::default()
        };

        screen.picks = Some(rvox_count::ObjectTable::new(Vec::new(), &Default::default(), "picks"));
        screen.show(Shown::Picks);
        assert_eq!(screen.displayed_result(), None);
        screen.picks_result = Some(picks.clone());
        assert_eq!(screen.displayed_result(), Some(&picks));

        screen.picks = None;
        screen.picks_result = None;
        screen.show(Shown::Other);
        assert_eq!(screen.displayed_result(), Some(&original));
        let archived = [original.clone(), picks];
        assert_eq!(saved_result(&archived, &original.dataset_id, screen.displayed_result()), Some(&original));
        assert_eq!(saved_result(&archived[1..], &original.dataset_id, screen.displayed_result()), None);
    }
}
