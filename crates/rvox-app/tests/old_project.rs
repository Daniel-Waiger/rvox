//! A project of version 0.3.0 opens unchanged, and gets a mask rule only when the user makes one.

#[path = "../examples/make_analysis_demo.rs"]
#[allow(dead_code)]
mod demo;

use rvox_core::{ForEachScan, Keep, MaskRule, ThresholdMethod, ThresholdRule};
use rvox_project::{ResultStatus, with_mask};
use rvox_workspace::Workspace;

#[test]
fn a_project_without_a_mask_rule_opens_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    demo::run([dir.path().as_os_str().to_owned()].into_iter()).unwrap();
    let folder = dir.path().join("demo.rvoxproj");
    let file = folder.join("project.json");
    let text = std::fs::read_to_string(&file).unwrap();
    // The demo has no mask, so its file is one of version 0.3.0: no new field is in it.
    assert!(!text.contains("mask"), "{text}");
    let old: serde_json::Value = serde_json::from_str(&text).unwrap();
    let known = ["version", "name", "factors", "datasets", "classifiers", "results", "target", "blind", "count_classes"];
    assert!(old.as_object().unwrap().keys().all(|k| known.contains(&k.as_str())), "{:?}", old.as_object().unwrap().keys());

    let mut w = Workspace::open(&folder).unwrap();
    assert_eq!(w.store().project().mask, None);
    let provenance = |w: &Workspace| {
        let r = w.store().project().results[0].clone();
        let f = w.store().resolve_file(&r.objects_file).unwrap().with_file_name("provenance.json");
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(f).unwrap()).unwrap()
    };
    let rules = provenance(&w)["rules"].as_str().unwrap().to_string();
    let current = |w: &Workspace, text: &str| w.rows(None, text).iter().filter(|r| r.result == ResultStatus::Current).count();
    assert_eq!(current(&w, &rules), 10, "the stored results are current as before");
    w.save().unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap(), old, "saving adds nothing");

    // A rule is kept, and the results that were made without it are not current while it is there.
    let rule = ThresholdRule::auto(ThresholdMethod::Otsu, Keep::Above);
    let mask = MaskRule { rule, each: ForEachScan::MethodAgain, lower: 97, upper: 255 };
    w.store_mut().project_mut().mask = Some(mask);
    w.save().unwrap();
    let mut w = Workspace::open(&folder).unwrap();
    assert_eq!(w.store().project().mask, Some(mask));
    assert_eq!(current(&w, &with_mask(&rules, &mask.for_scan().text())), 0);
    w.store_mut().project_mut().mask = None;
    w.save().unwrap();
    assert_eq!(current(&w, &rules), 10);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("mask"));
}
