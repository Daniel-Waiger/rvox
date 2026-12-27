//! The object table: summary, decisions, review and files.

use rvox_core::{BorderNote, ObjectRecord, ObjectState, ReviewStatus, VoxelBox};
use rvox_count::ObjectTable;
use rvox_objects::ObjectRules;
use std::f64::consts::PI;

/// A record with the volume of the ball of diameter `d`.
fn record(id: u32, d: f64, sphericity: f64, elongation: f64) -> ObjectRecord {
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

/// Two particles of 30 um, a clump of 3, a rod, a small piece of debris, two objects near
/// the limits (one near the lower, one near the upper).
fn table() -> ObjectTable {
    let mut clump = record(3, 30.0 * 3f64.cbrt(), 0.7, 1.8);
    clump.border = BorderNote::NearBorder;
    let records = vec![
        record(1, 30.0, 0.95, 1.1),
        record(2, 30.0, 0.95, 1.1),
        clump,
        record(4, 25.0, 0.5, 6.0),
        record(5, 8.0, 0.9, 1.1),
        record(6, 20.4, 0.9, 1.0),
        record(7, 39.2, 0.9, 1.0),
    ];
    ObjectTable::new(records, &rules(), "picks")
}

#[test]
fn summary_by_hand() {
    let mut t = table();
    let s = t.summary().clone();
    // Object 6 is close to the lower limit: a particle that waits for a look. Object 7 is
    // inside the limits but has (39.2 / 30)^3 = 2.2 times the volume of one particle (the
    // median): a clump of 2. Object 3 is above the upper limit: a clump of 3.
    assert_eq!((s.objects, s.particles, s.clumps, s.in_clumps), (7, 3, 2, 5));
    assert_eq!((s.total, s.rejected, s.to_review), (8, 2, 3));
    assert_eq!((s.near_border, s.reprocessed, s.pieces), (1, 0, 0));
    assert!((s.mean_diameter_um.unwrap() - (30.0 + 30.0 + 20.4) / 3.0).abs() < 1e-9);
    assert_eq!(s.single_volume_um3, Some(PI * 30f64.powi(3) / 6.0));
    assert_eq!((s.surface_mm2, s.method.as_str()), (None, "picks"));
    t.set_surface_mm2(Some(1.5));
    assert_eq!(t.summary().surface_mm2, Some(1.5));
    t.set_surface_mm2(Some(f64::NAN));
    assert_eq!(t.summary().surface_mm2, None);
}

#[test]
fn review_queue_status_and_decisions() {
    let mut t = table();
    // Least certain first: the clump of the rules (confidence 1) comes last.
    let queue = t.review_queue();
    assert_eq!(queue, [7, 6, 3]);
    let conf = |t: &ObjectTable, id| t.get(id).unwrap().confidence;
    assert!(queue.windows(2).all(|w| conf(&t, w[0]) <= conf(&t, w[1])));
    assert_eq!(t.review_status(), ReviewStatus::NotStarted);

    assert!(t.set_state(6, ObjectState::Accepted));
    assert_eq!((t.summary().particles, t.summary().total, t.summary().to_review), (3, 8, 2));
    assert_eq!(t.review_status(), ReviewStatus::InReview);
    assert!(t.set_state(1, ObjectState::Rejected));
    assert_eq!((t.summary().particles, t.summary().total, t.summary().rejected), (2, 7, 3));
    // Back again.
    assert!(t.set_state(1, ObjectState::Accepted));
    assert_eq!(t.summary().total, 8);

    // The clump is really one particle; the other clump holds 4.
    assert!(t.set_class(7, "particle", 9));
    assert_eq!((t.get(7).unwrap().count, t.get(7).unwrap().state), (1, ObjectState::Accepted));
    assert!(t.set_class(3, "clump", 4));
    let s = t.summary();
    assert_eq!((s.particles, s.clumps, s.in_clumps, s.total, s.to_review), (4, 1, 4, 8, 0));
    assert_eq!(t.review_status(), ReviewStatus::Reviewed);
    assert!(!t.set_class(3, "flake", 1));
    assert!(!t.set_class(99, "particle", 1));
    assert!(!t.set_state(99, ObjectState::Accepted));
    assert!(t.get(99).is_none());

    // New rules class the undecided objects again; decisions stay.
    let strict = ObjectRules { min_diameter_um: 31.0, max_diameter_um: 45.0, ..rules() };
    t.apply_rules(&strict);
    assert_eq!(t.rules(), &strict);
    assert_eq!(t.get(2).unwrap().class, "debris");
    for id in [1, 6, 7] {
        assert_eq!((t.get(id).unwrap().class.as_str(), t.get(id).unwrap().state), ("particle", ObjectState::Accepted));
    }
    assert_eq!((t.get(3).unwrap().class.as_str(), t.get(3).unwrap().count), ("clump", 4));
    assert_eq!((t.summary().particles, t.summary().in_clumps, t.summary().rejected), (3, 4, 3));

    // A count below 2 that the user set stays too.
    assert!(t.set_class(3, "clump", 1));
    t.apply_rules(&rules());
    assert_eq!(t.get(3).unwrap().count, 1);

    assert_eq!(ObjectTable::new(Vec::new(), &rules(), "picks").review_status(), ReviewStatus::NotStarted);
}

#[test]
fn picked_objects_count_whatever_the_rules_say() {
    let picked = |mut o: ObjectRecord| {
        o.state = ObjectState::Picked;
        o
    };
    // A small one and a long one, and one as large as two particles.
    let records = vec![
        picked(record(1, 30.0, 0.95, 1.0)),
        picked(record(2, 8.0, 0.9, 1.0)),
        picked(record(3, 25.0, 0.5, 6.0)),
        picked(record(4, 30.0 * 2f64.cbrt(), 0.8, 1.6)),
        picked(record(5, 30.0, 0.95, 1.0)),
    ];
    let mut t = ObjectTable::new(records, &rules(), "picks");
    assert_eq!((t.summary().particles, t.summary().clumps, t.summary().in_clumps), (4, 1, 2));
    assert!(t.objects().iter().all(|o| o.state == ObjectState::Picked && o.confidence == 1.0));
    assert!(t.review_queue().is_empty());
    assert_eq!(t.review_status(), ReviewStatus::Reviewed);
    // With wider limits the large one is a single particle again.
    t.apply_rules(&ObjectRules { max_diameter_um: 60.0, clump_volume_factor: f64::INFINITY, ..rules() });
    assert_eq!((t.summary().total, t.summary().clumps), (5, 0));
}

#[test]
fn an_object_without_a_class_is_classed_whatever_its_state() {
    let with_state = |id, d: f64, state| {
        let mut o = record(id, d, 0.9, 1.0);
        o.state = state;
        o
    };
    let records = vec![
        with_state(1, 30.0, ObjectState::Accepted),
        with_state(2, 8.0, ObjectState::Accepted),
        with_state(3, 8.0, ObjectState::Rejected),
        with_state(4, 30.0, ObjectState::NeedsReview),
    ];
    let t = ObjectTable::new(records, &rules(), "picks");
    let classes: Vec<&str> = t.objects().iter().map(|o| o.class.as_str()).collect();
    assert_eq!(classes, ["particle", "particle", "debris", "particle"]);
    assert_eq!(t.get(2).unwrap().state, ObjectState::Accepted);
    assert_eq!(t.get(3).unwrap().state, ObjectState::Rejected);
    assert_eq!((t.summary().total, t.summary().rejected), (3, 1));
}

#[test]
fn add_and_remove() {
    let mut t = table();
    assert!(t.remove(7));
    assert!(!t.remove(7));
    assert_eq!((t.summary().objects, t.summary().total), (6, 6));
    let ids = t.add(vec![record(1, 30.0, 0.95, 1.0), record(1, 30.0, 0.95, 1.0)]);
    assert_eq!(ids, [8, 9]); // the id of a removed object is not used again
    assert_eq!((t.summary().objects, t.summary().total), (8, 8));
    assert_eq!(t.get(9).unwrap().class, "particle");
    assert!(t.add(Vec::new()).is_empty());
    // Ids that cannot be used are replaced.
    let t = ObjectTable::new(vec![record(0, 30.0, 0.9, 1.0), record(0, 30.0, 0.9, 1.0)], &rules(), "picks");
    assert_eq!(t.objects().iter().map(|o| o.id).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn size_histogram_by_hand() {
    let records = [10.0, 24.0, 25.0, 29.0, 40.0].iter().zip(1..).map(|(&d, id)| record(id, d, 0.9, 1.0)).collect();
    let t = ObjectTable::new(records, &rules(), "picks");
    // Largest 40, 4 bins of 10. Every object is in it, also the debris of 10 um.
    assert_eq!(t.size_histogram(4), [(0.0, 10.0, 0), (10.0, 20.0, 1), (20.0, 30.0, 3), (30.0, 40.0, 1)]);
    assert!(t.size_histogram(0).is_empty());
    assert!(ObjectTable::new(Vec::new(), &rules(), "picks").size_histogram(4).is_empty());
}

#[test]
fn save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("result");
    let mut t = table();
    t.set_surface_mm2(Some(0.125));
    t.set_state(6, ObjectState::Accepted);
    t.set_class(3, "clump", 5);
    t.save(&folder).unwrap();
    assert!(folder.join("objects.csv").is_file() && folder.join("summary.json").is_file());
    let names: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 2, "no temporary files stay: {names:?}");

    let back = ObjectTable::load(&folder, &rules()).unwrap();
    assert_eq!(back, t);

    // A summary that does not match is replaced by the numbers of the rows.
    let summary = folder.join("summary.json");
    let text = std::fs::read_to_string(&summary).unwrap();
    std::fs::write(&summary, text.replace("\"total\": 10", "\"total\": 99")).unwrap();
    assert_eq!(ObjectTable::load(&folder, &rules()).unwrap().summary().total, t.summary().total);

    std::fs::write(&summary, "{ not json").unwrap();
    assert!(ObjectTable::load(&folder, &rules()).is_err());
    std::fs::write(&summary, &text).unwrap();

    let csv = folder.join("objects.csv");
    let good = std::fs::read_to_string(&csv).unwrap();
    std::fs::write(&csv, &good[..good.len() - 30]).unwrap();
    assert!(ObjectTable::load(&folder, &rules()).is_err());
    // The same row twice.
    let row = good.lines().nth(1).unwrap();
    std::fs::write(&csv, format!("{good}{row}\n")).unwrap();
    assert!(ObjectTable::load(&folder, &rules()).is_err());
    std::fs::remove_file(&csv).unwrap();
    assert!(ObjectTable::load(&folder, &rules()).is_err());
}

#[test]
fn a_count_that_nobody_looked_at_is_not_reviewed() {
    // Two clear particles found by the program: nothing waits, but nobody decided anything.
    let records = vec![record(1, 30.0, 0.95, 1.0), record(2, 30.0, 0.95, 1.0)];
    let mut t = ObjectTable::new(records, &rules(), "classifier");
    assert!(t.review_queue().is_empty());
    assert_eq!(t.review_status(), ReviewStatus::NotStarted);
    // One decision by a person, and nothing left to look at: reviewed.
    assert!(t.set_state(1, ObjectState::Accepted));
    assert_eq!(t.review_status(), ReviewStatus::Reviewed);
}

#[test]
fn a_person_can_mark_a_whole_count_as_checked() {
    let folder = std::env::temp_dir().join(format!("rvox-count-checked-{}", std::process::id()));
    let records = vec![record(1, 30.0, 0.95, 1.0), record(2, 30.0, 0.95, 1.0)];
    let mut t = ObjectTable::new(records, &rules(), "classifier");
    assert_eq!(t.review_status(), ReviewStatus::NotStarted);
    t.set_checked(true);
    assert_eq!(t.review_status(), ReviewStatus::Reviewed);
    // The mark is stored with the result and read back.
    t.save(&folder).unwrap();
    let mut back = ObjectTable::load(&folder, &rules()).unwrap();
    assert!(back.summary().checked);
    assert_eq!(back.review_status(), ReviewStatus::Reviewed);
    // Other rules make another count: the mark goes away.
    back.apply_rules(&rules());
    assert!(!back.summary().checked);
    assert_eq!(back.review_status(), ReviewStatus::NotStarted);
    // Taking the mark back works too.
    t.set_checked(false);
    assert_eq!(t.review_status(), ReviewStatus::NotStarted);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn shape_histograms_and_what_the_limits_take_out() {
    let mut t = table();
    // Sphericities 0.95, 0.95, 0.7, 0.5, 0.9, 0.9, 0.9 in bins of 0.25 from 0 to 1.
    let bins = t.histogram(|o| o.sphericity, 0.0, 1.0, 4);
    assert_eq!(bins.iter().map(|b| b.2).collect::<Vec<_>>(), [0, 0, 2, 5]);
    assert_eq!((bins[2].0, bins[2].1), (0.5, 0.75));
    // Elongations from 1 to 6: a value above the range goes into the last bin.
    let bins = t.histogram(|o| o.elongation, 1.0, 3.0, 2);
    assert_eq!(bins.iter().map(|b| b.2).collect::<Vec<_>>(), [6, 1]);
    assert!(t.histogram(|o| o.elongation, 2.0, 2.0, 4).is_empty() && t.histogram(|o| o.elongation, 0.0, 1.0, 0).is_empty());

    // With the start limits one object is long and thin; no object is out by sphericity
    // alone (object 4 is taken by its elongation, object 5 by its size).
    assert_eq!(t.out_by_shape(), (0, 1));
    // A strict sphericity limit takes the two particles of 30 um and both near the limits.
    t.apply_rules(&ObjectRules { min_sphericity: 0.96, max_elongation: 10.0, ..rules() });
    let (round, long) = t.out_by_shape();
    assert_eq!(long, 0);
    assert!(round >= 4, "{round}");
    assert_eq!(t.summary().particles, 0);
}
