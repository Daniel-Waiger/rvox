//! The rules of the 3-D prediction, without a window or a graphics card: which colours the 3D
//! view draws, which classes are shown, and whether a prediction is current.

use rvox_core::glam::Vec3;
use rvox_core::{CameraState, ClassDef, ClipBox, Dims, Projection, VoxelBox};
use rvox_ui_analysis::OverlayChoice;
use std::collections::BTreeMap;

/// Which colours the 3D view draws. The renderer has room for one overlay, the counted objects
/// or the prediction. The newest action wins, and the user can choose.
#[derive(Debug, Default)]
pub struct Chooser {
    choice: OverlayChoice,
    /// The last seen revision of the object table.
    objects_rev: Option<u64>,
    /// A pick tool was on at the last look.
    picking: bool,
}

impl Chooser {
    /// The user chose.
    pub fn choose(&mut self, choice: OverlayChoice) {
        self.choice = choice;
        if choice != OverlayChoice::Objects {
            // The caller switches the pick tool off.
            self.picking = false;
        }
    }

    /// A prediction was made: it is shown.
    pub fn prediction_made(&mut self) {
        self.choose(OverlayChoice::Prediction);
    }

    /// Once per frame. `rev` changes when the objects or their colours change, `objects`: there
    /// are objects, `pick_tool`: a tool that picks objects is on. New or changed objects, and a
    /// pick tool that was taken up, show the objects.
    pub fn watch(&mut self, rev: u64, objects: bool, pick_tool: bool) {
        let changed = self.objects_rev.replace(rev) != Some(rev);
        if (changed && objects) || (pick_tool && !self.picking) {
            self.choice = OverlayChoice::Objects;
        }
        self.picking = pick_tool;
    }

    /// What the view draws. Without a prediction there are only the objects.
    pub fn layer(&self, has_prediction: bool) -> OverlayChoice {
        if has_prediction { self.choice } else { OverlayChoice::Objects }
    }
}

/// A prediction is current while the classifier that made it is still the one in force.
/// `made` and `now` count the classifiers of the training screen.
pub fn is_current(made: u64, now: u64, have_classifier: bool) -> bool {
    have_classifier && made == now
}

/// Which voxels of a prediction have a class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coverage {
    /// Every voxel of the scan.
    Whole,
    /// Every voxel of a box, and none outside: the user asked for the clip box only.
    Box(VoxelBox),
    /// The run was stopped: this share of the scan, 0 to 1, in no simple shape.
    Stopped(f32),
}

/// A share in whole percent. It is cut, not rounded, so that 100 means all.
pub fn percent(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 100.0).floor() as u32
}

fn share_of(b: VoxelBox, dims: Dims) -> f32 {
    (b.voxels() as f64 / dims.voxels().max(1) as f64) as f32
}

/// "x 10 to 200, y 0 to 300, z 5 to 50": the first and the last voxel on each axis.
fn box_text(b: VoxelBox) -> String {
    let end = b.end();
    ["x", "y", "z"].iter().enumerate().map(|(a, n)| format!("{n} {} to {}", b.origin[a], end[a].saturating_sub(1))).collect::<Vec<_>>().join(", ")
}

impl Coverage {
    /// The part of the scan that has a class, in words. `None`: the whole scan.
    pub fn text(&self, dims: Dims) -> Option<String> {
        match self {
            Coverage::Whole => None,
            Coverage::Box(b) => {
                let share = share_of(*b, dims);
                let share = if share < 0.01 { "less than 1".to_string() } else { percent(share).to_string() };
                Some(format!("Only the box {} has classes ({share} % of the scan).", box_text(*b)))
            }
            Coverage::Stopped(share) => {
                Some(format!("Not complete: {} % of the scan has a class. To export it, make the prediction again.", percent(*share)))
            }
        }
    }

    /// The result can be exported: it holds all that the user asked for.
    pub fn is_finished(&self) -> bool {
        !matches!(self, Coverage::Stopped(_))
    }
}

/// The voxels that the clip box shows, at least one. The renderer shows voxel
/// `floor(u * size)` at the place `u`. Example: u from 0.26 to 0.5 of 10 voxels are the voxels
/// 2 to 4.
pub fn clip_voxels(clip: &ClipBox, dims: Dims) -> VoxelBox {
    let clip = clip.normalized();
    let (min, max, d) = (clip.min.to_array(), clip.max.to_array(), dims.as_array());
    let origin = [0, 1, 2].map(|a| ((f64::from(min[a]) * f64::from(d[a])).floor() as u32).min(d[a].saturating_sub(1)));
    let size = [0, 1, 2].map(|a| (((f64::from(max[a]) * f64::from(d[a])).ceil() as u32).min(d[a])).saturating_sub(origin[a]).max(1));
    VoxelBox::new(origin, size)
}

/// The size of the clip box in words. `None` when it is the whole scan.
pub fn clip_text(clip: &ClipBox, dims: Dims) -> Option<String> {
    let b = clip_voxels(clip, dims);
    (b != VoxelBox::of_dims(dims)).then(|| {
        let [x, y, z] = b.size;
        let share = share_of(b, dims);
        let share = if share < 0.01 { "less than 1".to_string() } else { percent(share).to_string() };
        format!("{x} x {y} x {z} voxels, {share} % of the scan.")
    })
}

/// Where the middle of the picture meets the clip box, in voxels: the tiles near it are
/// classified first. The middle of the box when the middle of the picture misses it.
///
/// Formula: with `p = eye + t * direction` in the coordinates 0 to 1 of the volume, the ray is
/// inside between the largest entry and the smallest exit of the three axes. `t` is at least 0,
/// so a camera inside the box starts at itself.
pub fn look_at(camera: &CameraState, clip: &ClipBox, world: Vec3, dims: Dims) -> [f32; 3] {
    let clip = clip.normalized();
    let forward = camera.forward();
    // An orthographic picture has no eye: start far in front.
    let eye = if camera.projection == Projection::Orthographic { camera.target - forward * 10.0 } else { camera.eye() };
    let start = eye / world + 0.5;
    let step = forward / world;
    let (mut enter, mut exit) = (0.0f32, f32::INFINITY);
    for a in 0..3 {
        if step[a].abs() < 1e-9 {
            if start[a] < clip.min[a] || start[a] > clip.max[a] {
                exit = -1.0;
            }
            continue;
        }
        let (t0, t1) = ((clip.min[a] - start[a]) / step[a], (clip.max[a] - start[a]) / step[a]);
        enter = enter.max(t0.min(t1));
        exit = exit.min(t0.max(t1));
    }
    let hit = if enter <= exit { start + step * enter } else { (clip.min + clip.max) / 2.0 };
    let d = dims.as_array();
    [0, 1, 2].map(|a| hit[a] * d[a] as f32)
}

/// A class whose name says that it stands for what is around the data: its colour would fill
/// the whole box and hide everything else.
pub fn background_like(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("background") || name.split(|c: char| !c.is_alphanumeric()).any(|word| word == "air")
}

/// Which classes have their colour drawn. A choice of the user is kept by the class name, so
/// that it holds for the next prediction too.
#[derive(Debug, Default)]
pub struct Visibility {
    chosen: BTreeMap<String, bool>,
}

impl Visibility {
    pub fn is_shown(&self, name: &str) -> bool {
        self.chosen.get(name).copied().unwrap_or_else(|| !background_like(name))
    }

    pub fn set(&mut self, name: &str, shown: bool) {
        self.chosen.insert(name.to_string(), shown);
    }

    /// The colour table of the renderer: entry `k - 1` is the colour of the class with number
    /// `k`; a hidden class has alpha 0 and is not drawn.
    pub fn colors(&self, classes: &[ClassDef]) -> Vec<[u8; 4]> {
        classes
            .iter()
            .map(|c| [c.color[0], c.color[1], c.color[2], if self.is_shown(&c.name) { 255 } else { 0 }])
            .collect()
    }
}

/// The names and colours to show for a prediction that was made with the classes `made`, when
/// the training screen has the classes `now`. A current prediction has the classes at the same
/// places (they may have new names or colours). An older one is matched by name, because
/// classes may have been removed since.
pub fn classes_to_show(made: &[ClassDef], now: &[ClassDef], current: bool) -> Vec<ClassDef> {
    made.iter()
        .enumerate()
        .map(|(i, m)| {
            let found = if current { now.get(i) } else { now.iter().find(|c| c.name == m.name) };
            found.unwrap_or(m).clone()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(name: &str, red: u8) -> ClassDef {
        ClassDef { name: name.into(), color: [red, 0, 0] }
    }

    #[test]
    fn the_newest_action_wins_and_the_user_can_choose() {
        let mut c = Chooser::default();
        assert_eq!(c.layer(false), OverlayChoice::Objects);
        c.watch(1, false, false);
        c.prediction_made();
        c.watch(1, false, false);
        assert_eq!(c.layer(true), OverlayChoice::Prediction);
        assert_eq!(c.layer(false), OverlayChoice::Objects, "no prediction, nothing to show of it");
        // The table changed but is empty (cleared): the prediction stays.
        c.watch(2, false, false);
        assert_eq!(c.layer(true), OverlayChoice::Prediction);
        // New objects show the objects.
        c.watch(3, true, false);
        assert_eq!(c.layer(true), OverlayChoice::Objects);
        // The user goes back.
        c.choose(OverlayChoice::Prediction);
        c.watch(3, true, false);
        assert_eq!(c.layer(true), OverlayChoice::Prediction);
        // Taking up a pick tool shows the objects, once.
        c.watch(3, true, true);
        assert_eq!(c.layer(true), OverlayChoice::Objects);
        c.choose(OverlayChoice::Off);
        c.watch(3, true, false);
        assert_eq!(c.layer(true), OverlayChoice::Off);
        c.watch(3, true, true);
        assert_eq!(c.layer(true), OverlayChoice::Objects);
    }

    #[test]
    fn a_part_is_never_called_the_whole() {
        let dims = Dims::new(100, 100, 100);
        assert_eq!(Coverage::Whole.text(dims), None);
        let b = Coverage::Box(VoxelBox::new([10, 0, 5], [50, 100, 20]));
        assert_eq!(b.text(dims).unwrap(), "Only the box x 10 to 59, y 0 to 99, z 5 to 24 has classes (10 % of the scan).");
        assert!(b.is_finished() && Coverage::Whole.is_finished());
        let s = Coverage::Stopped(0.9999);
        assert!(!s.is_finished());
        assert!(s.text(dims).unwrap().starts_with("Not complete: 99 %"), "not 100");
        assert_eq!((percent(0.379), percent(1.0), percent(-1.0), percent(7.0)), (37, 100, 0, 100));
    }

    #[test]
    fn the_clip_box_in_voxels() {
        let dims = Dims::new(10, 20, 30);
        let clip = |min: [f32; 3], max: [f32; 3]| ClipBox { min: min.into(), max: max.into() };
        assert_eq!(clip_voxels(&ClipBox::default(), dims), VoxelBox::of_dims(dims));
        assert_eq!(clip_text(&ClipBox::default(), dims), None);
        let half = clip([0.26, 0.0, 0.5], [0.5, 1.0, 1.0]);
        assert_eq!(clip_voxels(&half, dims), VoxelBox::new([2, 0, 15], [3, 20, 15]));
        assert_eq!(clip_text(&half, dims).unwrap(), "3 x 20 x 15 voxels, 15 % of the scan.");
        // Handles that crossed, and a box without a thickness.
        assert_eq!(clip_voxels(&clip([1.0, 1.0, 1.0], [1.0, 0.0, 0.0]), dims), VoxelBox::new([9, 0, 0], [1, 20, 30]));
    }

    #[test]
    fn the_front_of_the_picture_comes_first() {
        let dims = Dims::new(100, 100, 50);
        let world = Vec3::new(1.0, 1.0, 0.5);
        // The camera looks down -Z from the +Z side.
        let mut camera = CameraState { rotation: rvox_core::glam::Quat::IDENTITY, ..CameraState::default() };
        let near = |p: [f32; 3], want: [f32; 3]| p.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01);
        let full = ClipBox::default();
        assert!(near(look_at(&camera, &full, world, dims), [50.0, 50.0, 50.0]));
        let carved = ClipBox { max: Vec3::new(1.0, 1.0, 0.4), ..full };
        assert!(near(look_at(&camera, &carved, world, dims), [50.0, 50.0, 20.0]));
        camera.projection = Projection::Orthographic;
        assert!(near(look_at(&camera, &carved, world, dims), [50.0, 50.0, 20.0]));
        // The middle of the picture is beside the box: its middle.
        camera.target = Vec3::new(5.0, 0.0, 0.0);
        assert!(near(look_at(&camera, &carved, world, dims), [50.0, 50.0, 10.0]));
    }

    #[test]
    fn a_new_classifier_makes_the_prediction_old() {
        assert!(is_current(3, 3, true));
        assert!(!is_current(3, 4, true), "trained again");
        assert!(!is_current(3, 3, false), "the classifier is gone");
    }

    #[test]
    fn background_classes_start_hidden() {
        for name in ["Background", "background 2", "Air", "air gap", "outer_air"] {
            assert!(background_like(name), "{name}");
        }
        for name in ["Particle", "Specimen", "Class 3", "Hair", "Pair"] {
            assert!(!background_like(name), "{name}");
        }
        let classes = [class("Particle", 1), class("Specimen", 2), class("Background", 3)];
        let mut v = Visibility::default();
        assert_eq!(v.colors(&classes).iter().map(|c| c[3]).collect::<Vec<_>>(), [255, 255, 0]);
        v.set("Background", true);
        v.set("Specimen", false);
        assert_eq!(v.colors(&classes).iter().map(|c| c[3]).collect::<Vec<_>>(), [255, 0, 255]);
        assert_eq!(v.colors(&classes)[0], [1, 0, 0, 255]);
    }

    #[test]
    fn an_older_prediction_keeps_its_classes() {
        let made = [class("a", 1), class("b", 2), class("c", 3)];
        // Current: the same places, a new name and colour are taken.
        let now = [class("a", 1), class("B", 9), class("c", 3), class("d", 4)];
        assert_eq!(classes_to_show(&made, &now, true), [class("a", 1), class("B", 9), class("c", 3)]);
        // "b" was removed: its voxels keep the name and colour that they had.
        let now = [class("a", 1), class("c", 7)];
        assert_eq!(classes_to_show(&made, &now, false), [class("a", 1), class("b", 2), class("c", 7)]);
    }
}
