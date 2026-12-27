//! Picking bright balls that sit on a large dim ball.

use rvox_core::glam::Vec3;
use rvox_core::{CancelToken, Dims, ObjectState, Progress, Volume, VoxelBox};
use rvox_count::{OVERLAY_FOUND, OVERLAY_PICKED, ObjectTable, Picker, picker_overlay};
use rvox_objects::ObjectRules;
use rvox_pick::{Ray, Visibility, WandOptions};

const N: u32 = 64;
/// Six bright balls of radius 4 on the six sides of the dim ball.
const BALLS: [[u32; 3]; 6] = [[13, 32, 32], [51, 32, 32], [32, 13, 32], [32, 51, 32], [32, 32, 13], [32, 32, 51]];
/// Voxels of a ball of radius 4 around a voxel.
const BALL_VOXELS: u64 = 257;

fn in_ball(p: [u32; 3], c: [u32; 3], r: f64) -> bool {
    (0..3).map(|a| (p[a] as f64 - c[a] as f64).powi(2)).sum::<f64>() <= r * r
}

fn volume() -> Volume {
    let mut data = Vec::new();
    for z in 0..N {
        for y in 0..N {
            for x in 0..N {
                let p = [x, y, z];
                let v = if BALLS.iter().any(|&c| in_ball(p, c, 4.0)) {
                    200
                } else if in_ball(p, [32; 3], 15.0) {
                    60
                } else {
                    10
                };
                data.push(v);
            }
        }
    }
    Volume::from_u8(Dims::new(N, N, N), [2.5; 3], data).unwrap()
}

/// A ray along `axis` through the voxel `through`, coming from the low side of the volume.
/// World space: the volume is centred on the origin, the longest edge is 1.0, so the centre
/// of voxel `i` is at `(i + 0.5) / N - 0.5`.
fn ray(axis: usize, through: [u32; 3]) -> Ray {
    let mut origin = Vec3::from_array(through.map(|i| (i as f32 + 0.5) / N as f32 - 0.5));
    origin[axis] = -2.0;
    let mut dir = Vec3::ZERO;
    dir[axis] = 1.0;
    Ray { origin, dir }
}

/// The ray that meets ball `i` first: along the axis on which the ball lies.
fn to_ball(i: usize) -> Ray {
    let mut r = ray(i / 2, BALLS[i]);
    if i % 2 == 1 {
        r.origin[i / 2] = 2.0;
        r.dir = -r.dir;
    }
    r
}

/// Only the bright balls are visible: above 0.4 of 255.
fn vis() -> Visibility<'static> {
    Visibility { window: [0.4, 1.0], ..Default::default() }
}

fn wand() -> WandOptions {
    WandOptions { tolerance: 40, ..Default::default() }
}

#[test]
fn click_spray_erase_undo_and_find() {
    let v = volume();
    let cancel = CancelToken::new();
    let mut p = Picker::new();
    assert!(p.find_similar(&v, VoxelBox::of_dims(v.dims()), &wand(), 0.5, &cancel, None).is_err());

    assert_eq!(p.click(&v, &to_ball(0), &vis(), &wand(), &cancel).unwrap(), Some(0));
    assert_eq!(p.picked()[0].voxels, BALL_VOXELS);
    assert_eq!(p.click(&v, &to_ball(0), &vis(), &wand(), &cancel).unwrap(), None);
    // A ray past everything.
    assert_eq!(p.click(&v, &ray(0, [0, 2, 2]), &vis(), &wand(), &cancel).unwrap(), None);

    // A stroke over three balls, one of them picked already (and one of them twice).
    let stroke = [to_ball(0), to_ball(2), to_ball(4), to_ball(2), ray(0, [0, 2, 2])];
    assert_eq!(p.spray(&v, &stroke, &vis(), &wand(), &cancel).unwrap(), 2);
    assert_eq!(p.picked().len(), 3);

    assert!(p.erase(&v, &to_ball(0), &vis()));
    assert!(!p.erase(&v, &to_ball(0), &vis()));
    assert_eq!(p.picked().len(), 2);
    assert!(p.undo()); // the erase
    assert_eq!(p.picked().len(), 3);
    assert!(p.picked()[0].contains(BALLS[0]));
    assert!(p.undo()); // the stroke
    assert_eq!(p.picked().len(), 1);
    assert!(p.undo()); // the click
    assert!(p.picked().is_empty() && !p.undo());

    p.click(&v, &to_ball(0), &vis(), &wand(), &cancel).unwrap();
    p.click(&v, &to_ball(1), &vis(), &wand(), &cancel).unwrap();
    let progress = Progress::default();
    let whole = VoxelBox::of_dims(v.dims());
    assert_eq!(p.find_similar(&v, whole, &wand(), 0.5, &cancel, Some(&progress)).unwrap(), 4);
    assert_eq!((p.picked().len(), p.found().len()), (2, 4));
    assert!(progress.total() >= 4 && progress.done() == progress.total());
    // A second search finds nothing new.
    assert_eq!(p.find_similar(&v, whole, &wand(), 0.5, &cancel, None).unwrap(), 0);
    // A click on a found ball picks nothing.
    assert_eq!(p.click(&v, &to_ball(3), &vis(), &wand(), &cancel).unwrap(), None);

    let objects = p.to_objects(&v, &cancel).unwrap();
    assert_eq!(objects.len(), 6);
    assert!(objects.iter().all(|o| o.voxels == BALL_VOXELS && o.mean == 200.0));
    assert_eq!(objects.iter().map(|o| o.id).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
    assert_eq!(objects.iter().filter(|o| o.state == ObjectState::Picked).count(), 2);
    assert!(objects[2..].iter().all(|o| o.state == ObjectState::Found));
    let mut centres: Vec<[u32; 3]> = objects.iter().map(|o| o.centroid_vox.map(|c| c.round() as u32)).collect();
    centres.sort_unstable();
    let mut want = BALLS;
    want.sort_unstable();
    assert_eq!(centres, want);

    // The rules class them: six particles of 20 um.
    let rules = ObjectRules { min_diameter_um: 14.0, max_diameter_um: 25.0, ..Default::default() };
    let table = ObjectTable::new(objects, &rules, "picks");
    assert_eq!((table.summary().total, table.summary().particles), (6, 6), "{:?}", table.objects());

    assert!(p.undo()); // the search (the empty second search is no operation)
    assert_eq!((p.picked().len(), p.found().len()), (2, 0));
    p.clear();
    assert!(p.picked().is_empty() && !p.undo());
}

#[test]
fn the_overlay_marks_exactly_the_selected_voxels() {
    let v = volume();
    let cancel = CancelToken::new();
    let mut p = Picker::new();
    p.click(&v, &to_ball(0), &vis(), &wand(), &cancel).unwrap();
    p.click(&v, &to_ball(1), &vis(), &wand(), &cancel).unwrap();
    p.find_similar(&v, VoxelBox::of_dims(v.dims()), &wand(), 0.5, &cancel, None).unwrap();

    // The whole volume, and a box that cuts some balls.
    for region in [VoxelBox::of_dims(v.dims()), VoxelBox::new([11, 30, 10], [30, 5, 25])] {
        let overlay = picker_overlay(&p, region);
        assert_eq!(overlay.size, region.size);
        for z in 0..region.size[2] {
            for y in 0..region.size[1] {
                for x in 0..region.size[0] {
                    let at = [x + region.origin[0], y + region.origin[1], z + region.origin[2]];
                    let want = if BALLS[..2].iter().any(|&c| in_ball(at, c, 4.0)) {
                        OVERLAY_PICKED
                    } else if BALLS[2..].iter().any(|&c| in_ball(at, c, 4.0)) {
                        OVERLAY_FOUND
                    } else {
                        0
                    };
                    assert_eq!(overlay.get(x, y, z), want, "{at:?}");
                }
            }
        }
    }
    assert!(picker_overlay(&p, VoxelBox::new([0; 3], [5; 3])).data.iter().all(|&v| v == 0));
}

#[test]
fn a_region_that_runs_into_the_specimen_is_not_sprayed() {
    let v = volume();
    let cancel = CancelToken::new();
    // Now the dim ball is visible too. A ray that misses the bright balls hits it.
    let all = Visibility { window: [0.1, 1.0], ..Default::default() };
    let onto_body = ray(0, [0, 38, 38]);
    let small = WandOptions { max_voxels: 1000, ..wand() };
    let mut p = Picker::new();
    assert_eq!(p.spray(&v, &[onto_body, to_ball(0)], &all, &small, &cancel).unwrap(), 1);
    assert_eq!(p.picked()[0].voxels, BALL_VOXELS);
    // A click keeps such a region and says that it reached the limit.
    assert_eq!(p.click(&v, &onto_body, &all, &small, &cancel).unwrap(), Some(1));
    assert!(p.picked()[1].hit_limit);
    cancel.cancel();
    assert!(p.click(&v, &to_ball(1), &all, &small, &cancel).is_err());
}

#[test]
fn a_search_of_what_is_visible_leaves_the_clipped_part() {
    use rvox_core::{ClipBox, glam::Vec3};
    let v = volume();
    let cancel = CancelToken::new();
    let whole = VoxelBox::of_dims(v.dims());
    let search = |clip: ClipBox| {
        // Ball 0 lies at the low x side: it stays visible.
        let mut p = Picker::new();
        p.click(&v, &to_ball(0), &vis(), &wand(), &cancel).unwrap().unwrap();
        let vis = Visibility { window: [0.3, 1.0], clip_box: clip, ..Visibility::default() };
        let n = p.find_similar_visible(&v, whole, Some(&vis), &wand(), 0.5, &cancel, None).unwrap();
        (n, p.found().to_vec())
    };
    // Nothing clipped: the same as the plain search.
    let (all, found) = search(ClipBox::default());
    let mut plain = Picker::new();
    plain.click(&v, &to_ball(0), &vis(), &wand(), &cancel).unwrap().unwrap();
    assert_eq!(all, 5);
    assert_eq!(all, plain.find_similar(&v, whole, &wand(), 0.5, &cancel, None).unwrap());
    // Half of the volume clipped away along x: only objects whose centre is left are found.
    // The box ends at voxel 40 of 64 along x: only the ball at x = 51 is outside.
    let part = ClipBox { min: Vec3::ZERO, max: Vec3::new(40.0 / 64.0, 1.0, 1.0) };
    let (some, kept) = search(part);
    assert_eq!(some, 4, "{found:?}");
    assert!(kept.iter().all(|r| r.centroid_vox()[0] < 40.0));
}

#[test]
fn a_draft_holds_the_picks_and_the_decisions() {
    let v = volume();
    let cancel = CancelToken::new();
    let mut p = Picker::new();
    p.click(&v, &to_ball(0), &vis(), &wand(), &cancel).unwrap().unwrap();
    p.find_similar(&v, VoxelBox::of_dims(v.dims()), &wand(), 0.5, &cancel, None).unwrap();
    let records = p.to_objects(&v, &cancel).unwrap();
    let mut table = ObjectTable::new(records, &ObjectRules::default(), "picks");
    assert!(table.set_state(2, ObjectState::Rejected));
    table.set_checked(true);

    let text = serde_json::to_string(&rvox_count::PickDraft::of(&p, &table)).unwrap();
    let back: rvox_count::PickDraft = serde_json::from_str(&text).unwrap();
    let restored = back.picker(v.dims()).unwrap();
    assert_eq!((restored.picked(), restored.found()), (p.picked(), p.found()));
    assert_eq!(restored.to_objects(&v, &cancel).unwrap(), p.to_objects(&v, &cancel).unwrap());
    let again = back.table.table(&ObjectRules::default(), "picks").unwrap();
    assert_eq!((again.objects(), again.summary()), (table.objects(), table.summary()));
    // A scan of another size cannot take these regions.
    assert!(back.picker(Dims::new(8, 8, 8)).is_err());
}

#[test]
fn the_runs_of_a_region_are_its_voxels() {
    let v = volume();
    let mut p = Picker::new();
    p.click(&v, &to_ball(0), &vis(), &wand(), &CancelToken::new()).unwrap().unwrap();
    let region = &p.picked()[0];
    let runs = rvox_count::region_runs(region);
    let mut n = 0;
    for &[z, y, from, to] in &runs {
        for x in from..to {
            assert!(region.contains([x, y, z]));
            n += 1;
        }
    }
    assert_eq!(n, region.voxels);
}
