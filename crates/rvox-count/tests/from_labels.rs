//! Counting from a label file.

mod common;

use common::{SPECIMEN_R, VOXEL_UM, scene_labels, scene_volume, settings, write_labels};
use rvox_core::{BorderNote, CancelToken, Error, ObjectRecord, Progress, Volume};
use rvox_count::{CountResult, CountSettings, ShellSide, count_from_labels, object_voxels};
use rvox_objects::TilingOptions;
use std::path::PathBuf;

struct Scene {
    _dir: tempfile::TempDir,
    labels: PathBuf,
    volume: Volume,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let labels = dir.path().join("labels.rvseg");
    let block = scene_labels();
    write_labels(&labels, &block);
    Scene { labels, volume: scene_volume(&block), _dir: dir }
}

fn count(scene: &Scene, settings: &CountSettings) -> CountResult {
    count_from_labels(&scene.labels, &scene.volume, settings, &CancelToken::new(), None).unwrap()
}

/// The objects without the note about the block borders.
fn plain(objects: &[ObjectRecord]) -> Vec<ObjectRecord> {
    objects.iter().map(|o| ObjectRecord { border: BorderNote::Inside, ..o.clone() }).collect()
}

#[test]
fn the_count_is_known() {
    let scene = scene();
    let progress = Progress::default();
    let out =
        count_from_labels(&scene.labels, &scene.volume, &settings(None), &CancelToken::new(), Some(&progress)).unwrap();
    let s = out.table.summary();
    assert_eq!((s.total, s.particles, s.clumps, s.rejected), (9, 9, 0, 1), "{:?}", out.table.objects());
    assert_eq!(s.objects, 10);
    assert_eq!(s.method, "classifier");
    assert!(progress.total() > 0 && progress.done() == progress.total());
    assert!(out.tiling_line.contains("pieces of too large objects"));
    let rod = out.table.objects().iter().find(|o| o.class == "elongated").unwrap();
    assert!(rod.elongation > 2.5);
    // Particles of 8 voxels = 20 um across.
    assert!((s.mean_diameter_um.unwrap() - 20.0).abs() < 1.5, "{s:?}");
}

#[test]
fn the_shell_rule_drops_what_is_far_from_the_specimen() {
    let scene = scene();
    let all = count(&scene, &settings(None));
    // The far particle floats at (55.5, 55.5, 55.5) in voxel indices.
    let far = |o: &ObjectRecord| o.centroid_vox.iter().all(|&c| (c - 55.5).abs() < 1.0);
    assert!(all.table.objects().iter().any(far));

    let wide = count(&scene, &settings(Some(10.0)));
    assert_eq!(wide.table.summary().total, 8, "{:?}", wide.table.objects());
    assert!(!wide.table.objects().iter().any(far));
    assert_eq!(wide.table.summary().rejected, 1);
    // A kept object is kept whole: the records are those of the run without the rule.
    for o in wide.table.objects() {
        assert!(all.table.objects().iter().any(|a| a.voxels == o.voxels && a.centroid_vox == o.centroid_vox));
    }
    let ids: Vec<u32> = wide.table.objects().iter().map(|o| o.id).collect();
    assert_eq!(ids, (1..=9).collect::<Vec<_>>());

    // 5 um also drops the particle 3 voxels above the surface.
    let narrow = count(&scene, &settings(Some(5.0)));
    assert_eq!(narrow.table.summary().total, 7, "{:?}", narrow.table.objects());

    // Without a specimen class there is no shell rule and no area.
    let no_class = count(&scene, &CountSettings { specimen_class: None, ..settings(Some(5.0)) });
    assert_eq!(no_class.table.summary().total, 9);
    assert_eq!(no_class.table.summary().surface_mm2, None);

    // Without the split the two touching particles are one clump of 2; the count stays.
    let unsplit = count(&scene, &CountSettings { split: None, ..settings(Some(5.0)) });
    let s = unsplit.table.summary();
    assert_eq!((s.total, s.particles, s.clumps, s.in_clumps), (7, 5, 1, 2));
}

#[test]
fn the_shell_rule_the_other_way_keeps_what_is_far() {
    let scene = scene();
    let near = count(&scene, &settings(Some(5.0)));
    let away = count(&scene, &CountSettings { shell_side: ShellSide::Away, ..settings(Some(5.0)) });
    // The two ways split the objects of the run without the rule: none twice, none lost.
    let all = count(&scene, &settings(None));
    assert_eq!(near.table.objects().len() + away.table.objects().len(), all.table.objects().len());
    assert_eq!(away.table.summary().total, 2, "{:?}", away.table.objects());
    // What one way keeps, the other lists as left out, with ids after those of the table.
    let key = |o: &ObjectRecord| (o.bbox.origin, o.voxels);
    let mut left: Vec<_> = near.dropped.iter().map(key).collect();
    let mut kept: Vec<_> = away.table.objects().iter().map(key).collect();
    left.sort_unstable();
    kept.sort_unstable();
    assert_eq!(left, kept);
    let first = near.table.objects().len() as u32 + 1;
    assert_eq!(near.dropped.iter().map(|o| o.id).collect::<Vec<_>>(), [first, first + 1]);
    assert!(all.dropped.is_empty());
}

#[test]
fn the_voxels_of_the_counted_objects_are_found_again() {
    let scene = scene();
    for settings in [settings(None), settings(Some(5.0))] {
        let out = count(&scene, &settings);
        let objects = out.table.objects();
        let cancel = CancelToken::new();
        let runs = object_voxels(&scene.labels, &scene.volume, &settings, objects, &cancel, None).unwrap();
        assert_eq!(runs.len(), objects.len());
        for (o, runs) in objects.iter().zip(&runs) {
            let n: u64 = runs.iter().map(|r| u64::from(r[3] - r[2])).sum();
            assert_eq!(n, o.voxels, "{o:?}");
        }
        // Other settings give other objects: the table is not matched by guess.
        let unsplit = CountSettings { split: None, ..settings };
        assert!(object_voxels(&scene.labels, &scene.volume, &unsplit, objects, &cancel, None).is_err());
    }
}

#[test]
fn blocks_do_not_change_the_result() {
    let scene = scene();
    for shell in [None, Some(5.0), Some(10.0)] {
        let tiling = |block: u32, margin: u32| CountSettings {
            tiling: TilingOptions { block: [block; 3], margin, ..Default::default() },
            ..settings(shell)
        };
        let whole = count(&scene, &tiling(1000, 8));
        assert_eq!(whole.table.summary().near_border, 0);
        for (block, margin) in [(16, 12), (20, 3), (32, 6)] {
            let parts = count(&scene, &tiling(block, margin));
            assert_eq!(plain(parts.table.objects()), plain(whole.table.objects()), "block {block} margin {margin}");
            let s = parts.table.summary();
            assert!(s.near_border + s.reprocessed > 0 && s.pieces == 0, "{s:?}");
            assert_eq!((s.total, s.surface_mm2), (whole.table.summary().total, whole.table.summary().surface_mm2));
        }
    }
}

#[test]
fn surface_area_of_the_specimen() {
    let scene = scene();
    let area = count(&scene, &settings(None)).table.summary().surface_mm2.unwrap();
    let radius = SPECIMEN_R * VOXEL_UM;
    let ball = 4.0 * std::f64::consts::PI * radius * radius / 1e6;
    // The particle voxels count as not specimen, so the faces towards the particles that sit
    // on the ball are part of the area; they take a little of the ball away and add a little.
    eprintln!("specimen area {area:.5} mm2, ball {ball:.5} mm2, ratio {:.3}", area / ball);
    assert!((area / ball - 1.0).abs() < 0.1, "{area} against {ball}");
}

#[test]
fn bad_input_and_cancel() {
    let scene = scene();
    let small = Volume::from_u8(rvox_core::Dims::new(8, 8, 8), [VOXEL_UM; 3], vec![0; 512]).unwrap();
    let cancel = CancelToken::new();
    assert!(count_from_labels(&scene.labels, &small, &settings(None), &cancel, None).is_err());
    assert!(
        count_from_labels(&scene.labels.with_extension("none"), &scene.volume, &settings(None), &cancel, None).is_err()
    );
    let bad = CountSettings { specimen_class: Some(1), ..settings(None) };
    assert!(count_from_labels(&scene.labels, &scene.volume, &bad, &cancel, None).is_err());
    cancel.cancel();
    let out = count_from_labels(&scene.labels, &scene.volume, &settings(None), &cancel, None);
    assert!(matches!(out, Err(Error::Cancelled)));
}
