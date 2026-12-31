//! The work of the counting screen that runs away from the window: one picking step, and the
//! count from a classifier. No egui and no GPU handles of the window here, so it can be tested.

use rvox_core::{
    BitMask, CancelToken, ClipBox, ClipPlane, Dims, ObjectRecord, PixelClassifier, Progress, RenderMode,
    RenderSettings, Result, TfLut, Volume, VoxelBox,
};
use crate::app::analysis::train::setup::{at_voxel_size, feature_window};
use rvox_count::{CountResult, CountSettings, Picker, ShellSide, count_from_labels, count_from_mask, write_mask_labels};
use rvox_pick::{Ray, Visibility, WandOptions};
use rvox_train::{Compute, Inside, Predictor, classify_volume_inside};
use rvox_ui_analysis::size_text;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// Largest number of rays of the spray brush in one step; more wait for the next one.
pub const MAX_RAYS: usize = 3000;
/// "Find all like these": a candidate must be at least this strong compared with the weakest
/// pick (0..1).
const MIN_SCORE: f32 = 0.5;
/// Largest distance of the wand from the clicked voxel when no particle size is known yet.
const FREE_RADIUS_VOX: f32 = 40.0;
/// Largest size of one picked region when no particle size is known yet.
const FREE_MAX_VOXELS: u64 = 200_000;

/// What the user can see, owned, so that a thread can hold it.
#[derive(Clone, Debug)]
pub struct Sight {
    window: [f32; 2],
    lut: Option<Arc<TfLut>>,
    clip_box: ClipBox,
    clip_plane: Option<ClipPlane>,
    /// "Pick and find only what I can see".
    visible_only: bool,
}

impl Sight {
    /// The visibility that matches the picture of the render settings. With `visible_only` off
    /// only the intensity window counts (no table, no clipping).
    pub fn new(render: &RenderSettings, lut: &Arc<TfLut>, visible_only: bool) -> Self {
        let [lo, hi] = render.window;
        if !visible_only {
            return Self { window: [lo, hi], lut: None, clip_box: ClipBox::default(), clip_plane: None, visible_only };
        }
        let (window, lut) = match render.mode {
            RenderMode::Composite => ([lo, hi], Some(lut.clone())),
            // The surface view shows the first place where the windowed value reaches the
            // iso level. In raw terms that is value = lo + iso * (hi - lo): everything above it
            // counts as visible. Example: window 0.3..1.0 and level 0.5 give 0.65.
            RenderMode::Isosurface => ([lo + render.iso_level * (hi - lo), hi], None),
            RenderMode::Mip | RenderMode::MinIp | RenderMode::Average => ([lo, hi], None),
        };
        Self {
            window,
            lut,
            clip_box: render.clip_box,
            clip_plane: render.clip_plane.enabled.then_some(render.clip_plane),
            visible_only,
        }
    }

    /// The part of the volume that "Find all like these" looks through: the clip box when only
    /// what can be seen counts, else everything.
    pub fn search_box(&self, dims: Dims) -> VoxelBox {
        let all = VoxelBox::of_dims(dims);
        if !self.visible_only {
            return all;
        }
        let clip = self.clip_box.normalized();
        let n = dims.as_array();
        // Voxel range of the box = from floor(min * n) up to ceil(max * n). Example: the box
        // from 0.25 to 0.6 of 100 voxels holds the voxels 25 to 59. The small amount keeps the
        // rounding of the numbers (0.6 x 100 = 60.000004) from adding a voxel.
        let origin: [u32; 3] =
            std::array::from_fn(|a| (clip.min[a] * n[a] as f32 + 1e-3).floor().clamp(0.0, n[a] as f32) as u32);
        let end: [u32; 3] =
            std::array::from_fn(|a| (clip.max[a] * n[a] as f32 - 1e-3).ceil().clamp(0.0, n[a] as f32) as u32);
        VoxelBox::new(origin, std::array::from_fn(|a| end[a].saturating_sub(origin[a])))
    }

    /// Where "Find all like these" looks, in words for the status line.
    pub fn region_words(&self) -> &'static str {
        if !self.visible_only {
            return "in the whole scan, also in hidden parts";
        }
        let boxed = self.clip_box.normalized() != ClipBox::default();
        match (boxed, self.clip_plane.is_some()) {
            (true, true) => "inside the clip box and in front of the cutting plane",
            (true, false) => "inside the clip box",
            (false, true) => "in front of the cutting plane",
            (false, false) => "in the whole scan (nothing is clipped away)",
        }
    }

    pub fn visibility(&self) -> Visibility<'_> {
        Visibility {
            window: self.window,
            lut: self.lut.as_deref(),
            clip_box: self.clip_box,
            clip_plane: self.clip_plane,
            ..Visibility::default()
        }
    }
}

/// The diameter of one particle that the settings stand for, micrometres. The size limits of
/// `CountSettings::for_object` are 0.7 d and 1.25 d, so d = upper limit / 1.25.
pub fn target_um(s: &CountSettings) -> Option<f64> {
    let (min, max) = (s.rules.min_diameter_um, s.rules.max_diameter_um);
    let d = if max.is_finite() { max / 1.25 } else { min / 0.7 };
    (d.is_finite() && d > 0.0).then_some(d)
}

/// The wand for one scan: tolerance in raw values, size limits from the particle size.
pub fn wand_options(volume: &Volume, tolerance: u32, brighter_too: bool, diameter_um: Option<f64>) -> WandOptions {
    let voxel = volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    let max_value = volume.voxel_type().max_value();
    let (max_radius_vox, max_voxels) = match diameter_um.map(|d| d / voxel).filter(|d| d.is_finite() && *d > 0.0) {
        // d = particle diameter in voxels. The wand may reach 1.5 d from the clicked voxel
        // (enough for a particle clicked at its edge, and for a small clump).
        // It may take at most 8 times the volume of a ball of that diameter:
        // 8 * pi / 6 * d^3 voxels. Example: d = 10 gives a radius of 15 and 4 188 voxels.
        Some(d) => ((1.5 * d) as f32, (8.0 * std::f64::consts::PI / 6.0 * d.powi(3)).ceil().max(64.0) as u64),
        None => (FREE_RADIUS_VOX, FREE_MAX_VOXELS),
    };
    WandOptions {
        tolerance,
        brighter_too,
        max_radius_vox,
        max_voxels,
        // The drop that ends the walk behind the surface is 8 grey steps of 8-bit data.
        seed_drop: 8 * max_value / 255,
        ..WandOptions::default()
    }
}

/// Middle value of the positive diameters.
pub fn median_diameter(objects: &[ObjectRecord], least_um: f64) -> Option<f64> {
    let mut d: Vec<f64> =
        objects.iter().map(|o| o.equiv_diameter_um).filter(|d| d.is_finite() && *d > least_um.max(0.0)).collect();
    d.sort_by(f64::total_cmp);
    let m = d.len() / 2;
    match d.len() {
        0 => None,
        n if n % 2 == 1 => Some(d[m]),
        _ => Some(0.5 * (d[m - 1] + d[m])),
    }
}

/// New settings for particles of about `diameter_um`.
pub fn settings_for(volume: &Volume, diameter_um: f64, (particle, specimen): (u8, Option<u8>), split: bool) -> CountSettings {
    let voxel = volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    let mut s = CountSettings { specimen_class: specimen, ..CountSettings::for_object(diameter_um, voxel, particle) };
    if !split {
        s.split = None;
    }
    s
}

// ------------------------------------------------------------- picking

/// One picking step.
#[derive(Clone, Debug)]
pub enum PickOp {
    Click(Ray),
    /// Rays of the brush; `stroke` numbers the drag, so that one drag is one undo step.
    Spray { rays: Vec<Ray>, stroke: u64 },
    Erase(Ray),
    /// Take back the last operation of the user.
    Undo,
    Clear,
    FindSimilar,
}

/// The words for a step in the run log.
pub fn op_name(op: &PickOp) -> &'static str {
    match op {
        PickOp::Click(_) => "click",
        PickOp::Spray { .. } => "spray",
        PickOp::Erase(_) => "erase",
        PickOp::Undo => "undo",
        PickOp::Clear => "clear",
        PickOp::FindSimilar => "find all like these",
    }
}

impl CountInput {
    /// What is counted, for the run log.
    pub fn words(&self) -> String {
        let d = self.volume.dims();
        let from = match (&self.classifier, &self.mask) {
            (Some(_), Some(_)) => "classifier inside the mask",
            (Some(_), None) => "classifier",
            (None, Some(_)) => "mask",
            (None, None) => "stored classes",
        };
        format!("{from}, {} x {} x {} voxels", d.x, d.y, d.z)
    }
}

/// What a step did.
#[derive(Debug)]
pub enum Outcome {
    /// The number of new objects, and whether the wand stopped at its size limit on one of
    /// them.
    Added { new: usize, hit_limit: bool },
    Removed,
    /// A click that gave nothing new.
    Nothing,
    Undone,
    Cleared,
    /// The number of objects that the search found, and where it looked.
    Found(usize, &'static str),
    Cancelled,
    Failed(String),
}

/// What a step gives back: the picker, what happened and the objects measured again.
pub struct PickDone {
    pub picker: Picker,
    pub op: PickOp,
    pub outcome: Outcome,
    /// `None` when nothing changed.
    pub records: Option<Vec<ObjectRecord>>,
    /// The seed voxel of every region, picked then found: the identity of an object.
    pub keys: Vec<[u32; 3]>,
}

/// Everything a step needs. `undo_steps` is the number of picker steps of the operation that
/// "Undo" takes back.
pub struct PickInput {
    pub picker: Picker,
    pub volume: Volume,
    pub op: PickOp,
    pub sight: Sight,
    pub wand: WandOptions,
    pub undo_steps: u32,
}

fn sizes(p: &Picker) -> (usize, usize) {
    (p.picked().len(), p.found().len())
}

/// Rays of the brush that do not already point at a selected object. (The wand would grow
/// that object again only to find that it is there.)
fn new_rays(picker: &Picker, volume: &Volume, rays: &[Ray], sight: &Sight, wand: &WandOptions) -> Vec<Ray> {
    let vis = sight.visibility();
    rays.iter()
        .filter(|ray| {
            rvox_pick::pick_peak(volume, ray, &vis, wand.seed_depth_vox, wand.seed_drop).is_some_and(|hit| {
                !picker.picked().iter().chain(picker.found()).any(|r| r.contains(hit.voxel))
            })
        })
        .copied()
        .collect()
}

pub fn run_pick(input: PickInput, cancel: &CancelToken, progress: &Progress) -> PickDone {
    let PickInput { mut picker, volume, op, sight, wand, undo_steps } = input;
    let vis = sight.visibility();
    let before = sizes(&picker);
    let result: Result<Outcome> = (|| {
        Ok(match &op {
            PickOp::Click(ray) => match picker.click(&volume, ray, &vis, &wand, cancel)? {
                Some(i) => Outcome::Added { new: 1, hit_limit: picker.picked()[i].hit_limit },
                None => Outcome::Nothing,
            },
            PickOp::Spray { rays, .. } => {
                let rays = new_rays(&picker, &volume, rays, &sight, &wand);
                let new = if rays.is_empty() { 0 } else { picker.spray(&volume, &rays, &vis, &wand, cancel)? };
                // The new regions are the last ones picked.
                let hit_limit = picker.picked().iter().rev().take(new).any(|r| r.hit_limit);
                if new > 0 { Outcome::Added { new, hit_limit } } else { Outcome::Nothing }
            }
            PickOp::Erase(ray) => {
                if picker.erase(&volume, ray, &vis) {
                    Outcome::Removed
                } else {
                    Outcome::Nothing
                }
            }
            PickOp::Undo => {
                for _ in 0..undo_steps {
                    picker.undo();
                }
                Outcome::Undone
            }
            PickOp::Clear => {
                picker.clear();
                Outcome::Cleared
            }
            PickOp::FindSimilar => {
                let search = sight.search_box(volume.dims());
                let seen = sight.visible_only.then_some(&vis);
                let found = picker.find_similar_visible(&volume, search, seen, &wand, MIN_SCORE, cancel, Some(progress))?;
                Outcome::Found(found, sight.region_words())
            }
        })
    })();
    let outcome = match result {
        Ok(o) => o,
        Err(rvox_core::Error::Cancelled) => Outcome::Cancelled,
        Err(e) => Outcome::Failed(e.to_string()),
    };
    // Measure again only when the objects changed.
    let changed = sizes(&picker) != before || matches!(outcome, Outcome::Removed | Outcome::Undone | Outcome::Cleared);
    let mut outcome = outcome;
    let records = match changed.then(|| picker.to_objects(&volume, &CancelToken::new())) {
        Some(Ok(r)) => Some(r),
        Some(Err(e)) => {
            outcome = Outcome::Failed(e.to_string());
            None
        }
        None => None,
    };
    let keys = picker.picked().iter().chain(picker.found()).map(|r| r.seed).collect();
    PickDone { picker, op, outcome, records, keys }
}

// ------------------------------------------------------------- count from a classifier

/// Everything the count from a classifier needs.
pub struct CountInput {
    pub volume: Volume,
    /// The classifier that gives every voxel a class. `None`: the label file is there already,
    /// only the objects are made again (for another surface rule), or the objects are those of
    /// `mask`.
    pub classifier: Option<(PixelClassifier, Compute)>,
    /// With a classifier: only the voxels of this mask get a class. Without one: the voxels of
    /// this mask are the objects.
    pub mask: Option<Arc<BitMask>>,
    /// Where the label file goes (its folder is made when missing).
    pub labels: PathBuf,
    /// The settings in force, when there are any.
    pub settings: Option<CountSettings>,
    /// The surface rule that the user chose: distance and side. It needs a specimen class.
    pub surface: Option<(f64, ShellSide)>,
    /// Particle size to use when there are no settings, when one is known.
    pub diameter_um: Option<f64>,
    pub split: bool,
    /// The counted class and the specimen class, for settings that are made here.
    pub classes: (u8, Option<u8>),
}

/// The progress of the two steps.
#[derive(Clone, Default)]
pub struct CountProgress {
    pub classify: Progress,
    pub objects: Progress,
    /// Tiles without a voxel of the mask, which get no class.
    pub skipped: Arc<AtomicU32>,
    /// True once the second step has started.
    pub second: Arc<AtomicBool>,
}

pub struct CountOutput {
    pub result: CountResult,
    pub settings: CountSettings,
    /// The settings were made here from the objects.
    pub settings_made: bool,
    pub used_gpu: bool,
}

/// Compare the uncompressed label size with available space. The encoded size depends on the labels.
pub fn label_space_warning(dims: Dims, free: Option<u64>) -> Option<String> {
    let available = free?;
    let uncompressed = dims.as_array().into_iter().map(u64::from).fold(1, u64::saturating_mul);
    (available < uncompressed).then(|| format!(
        "Uncompressed voxel labels would take {}. {} is free, and the encoded size depends on the labels.",
        size_text(uncompressed),
        size_text(available),
    ))
}

/// An encoded label file must fit when the save needs a copy.
pub fn check_label_copy_space(bytes: u64, free: Option<u64>) -> Result<()> {
    if let Some(available) = free.filter(|&available| available < bytes) {
        return Err(rvox_core::Error::other(format!(
            "Copying the voxel labels needs {} of free space. {} is available.",
            size_text(bytes),
            size_text(available),
        )));
    }
    Ok(())
}

/// The settings for the objects of a mask: it has no classes. In the label file its voxels have the
/// value 1, that of class 0.
pub fn settings_of_mask(mut s: CountSettings) -> CountSettings {
    (s.particle_class, s.specimen_class, s.shell_um, s.shell_side) = (0, None, None, ShellSide::Near);
    s
}

/// Number of classifier counts that run at this moment.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// True while a classifier count runs (of the open scan or of "Run on all"). "Run on all" asks
/// this before it starts, so that there is one count on the graphics card at a time.
pub fn count_running() -> bool {
    RUNNING.load(Ordering::SeqCst) > 0
}

/// Counts one running count, also when it ends with an error or a panic.
pub struct Running;

impl Running {
    /// A guard that counts one run over a whole scan until it is dropped.
    pub fn start() -> Self {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn run_count(input: CountInput, cancel: &CancelToken, progress: &CountProgress) -> Result<CountOutput> {
    // "Use the neighbours" of the classes that are made here.
    let mut neighbours = rvox_core::Neighbours::default();
    let _running = Running::start();
    let CountInput { volume, classifier, mask, labels, settings, surface, diameter_um, split, classes } = input;
    let voxel = volume.spacing_um().into_iter().fold(f64::INFINITY, f64::min);
    let mut used_gpu = false;
    let mut class_list = None;
    let mut changes = None;
    if let Some(folder) = labels.parent().filter(|_| classifier.is_some() || mask.is_some()) {
        std::fs::create_dir_all(folder).map_err(|e| rvox_core::Error::io(folder, e))?;
    }
    // The objects of a mask need no classes and no label file, but the pictures and the export
    // of the objects do.
    let of_mask = mask.clone().filter(|_| classifier.is_none());
    if let Some(m) = &of_mask {
        let part = labels.with_extension("part");
        let written = write_mask_labels(m, &part, cancel, Some(&progress.classify));
        if let Err(e) = written.and_then(|()| std::fs::rename(&part, &labels).map_err(|e| rvox_core::Error::io(&labels, e))) {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    }
    if let Some((classifier, compute)) = classifier {
        let classifier = at_voxel_size(&classifier, voxel);
        let window = feature_window();
        let predictor = Predictor::new(&classifier, &crate::app::analysis::with_all_cards(compute), window)?;
        let inside = mask.as_deref().map(|mask| Inside { mask, skipped: Some(&progress.skipped) });
        let run = classify_volume_inside(&predictor, &volume, &labels, inside, cancel, Some(&progress.classify))?;
        used_gpu = run.used_gpu;
        changes = run.changes;
        neighbours = classifier.neighbours;
        class_list = Some(classifier.classes);
    }
    progress.second.store(true, Ordering::Relaxed);

    // The surface rule of the user goes into whatever settings are used. Without a specimen
    // class it cannot act, and the settings then say so.
    let ruled = |mut s: CountSettings| {
        (s.shell_um, s.shell_side) = match surface {
            Some((um, side)) if s.specimen_class.is_some() => (Some(um), side),
            _ => (None, ShellSide::Near),
        };
        if of_mask.is_some() {
            s = settings_of_mask(s);
        }
        s
    };
    let count = |s: &CountSettings| match &of_mask {
        Some(m) => count_from_mask(m, &volume, s, cancel, Some(&progress.objects)),
        None => count_from_labels(&labels, &volume, s, cancel, Some(&progress.objects)),
    };
    let settings = settings.map(ruled);
    let settings_for = |volume: &Volume, d: f64| ruled(settings_for(volume, d, classes, split));
    let (settings, result, settings_made) = match (settings, diameter_um) {
        (Some(s), _) => {
            let r = count(&s)?;
            (s, r, false)
        }
        (None, Some(d)) => {
            let s = settings_for(&volume, d);
            let r = count(&s)?;
            (s, r, true)
        }
        (None, None) => {
            // No size is known. A first pass with particles of 16 voxels finds objects; their
            // middle diameter (specks under 3 voxels left out) then gives the real settings.
            let first = settings_for(&volume, 16.0 * voxel);
            let r = count(&first)?;
            match median_diameter(r.table.objects(), 3.0 * voxel) {
                Some(d) => {
                    let s = settings_for(&volume, d);
                    progress.objects.set_done(0);
                    let r = count(&s)?;
                    (s, r, true)
                }
                // Nothing to measure: keep the first pass and set no settings.
                None => (first, r, false),
            }
        }
    };
    let mut result = result;
    if let Some(class) = class_list.as_ref().and_then(|c| c.get(usize::from(settings.particle_class))) {
        result.table.set_counted_class(&class.name);
    }
    result.table.set_neighbours(neighbours.second_pass(), neighbours.smoothing());
    if let Some(c) = &changes {
        let most = c.moves().first().map(|m| crate::app::analysis::train::words_of(class_list.as_deref().unwrap_or_default(), m));
        result.table.set_changed(Some(c.share()), &most.unwrap_or_default());
        log::info!("use the neighbours: {}", crate::app::analysis::train::changed_words(result.table.summary()).unwrap_or_default());
    }
    Ok(CountOutput { result, settings, settings_made, used_gpu })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::glam::Vec3;
    use rvox_core::{ClassDef, FeatureKind, Neighbourhood, phantom};

    #[test]
    fn estimates_uncompressed_labels_and_checks_known_copy_size() {
        let dims = Dims::new(128, 128, 128);
        let bytes = 2 << 20;
        let warning = label_space_warning(dims, Some(bytes / 2)).unwrap();
        assert!(warning.contains("Uncompressed voxel labels"));
        assert!(warning.contains(&size_text(bytes)));
        assert!(label_space_warning(dims, Some(bytes)).is_none());
        assert!(label_space_warning(dims, None).is_none());
        assert!(label_space_warning(Dims::new(u32::MAX, u32::MAX, u32::MAX), Some(bytes)).is_some());
        assert!(check_label_copy_space(bytes, Some(bytes / 2)).is_err());
        assert!(check_label_copy_space(bytes, Some(bytes)).is_ok());
        assert!(check_label_copy_space(bytes, None).is_ok());
    }

    fn lut() -> Arc<TfLut> {
        Arc::new(TfLut::grey_ramp(256))
    }

    /// World coordinate of the voxel centre `i` of `n` on an edge of length 1.
    fn centre(i: u32, n: u32) -> f32 {
        (i as f32 + 0.5) / n as f32 - 0.5
    }

    #[test]
    fn surface_view_picks_above_the_iso_level() {
        let render = RenderSettings {
            mode: RenderMode::Isosurface,
            window: [0.3, 1.0],
            iso_level: 0.5,
            ..RenderSettings::default()
        };
        let sight = Sight::new(&render, &lut(), true);
        assert!(sight.lut.is_none());
        assert!((sight.window[0] - 0.65).abs() < 1e-6);
        // Without "only what I see" the iso level does not count.
        assert_eq!(Sight::new(&render, &lut(), false).window, [0.3, 1.0]);
    }

    #[test]
    fn the_search_follows_what_can_be_seen() {
        let mut render = RenderSettings::default();
        let dims = Dims::new(100, 40, 10);
        let all = VoxelBox::of_dims(dims);
        let sight = Sight::new(&render, &lut(), true);
        assert_eq!((sight.search_box(dims), sight.region_words()), (all, "in the whole scan (nothing is clipped away)"));
        render.clip_box = ClipBox { min: Vec3::new(0.25, 0.0, 0.0), max: Vec3::new(0.6, 1.0, 1.0) };
        let sight = Sight::new(&render, &lut(), true);
        assert_eq!(sight.search_box(dims), VoxelBox::new([25, 0, 0], [35, 40, 10]));
        assert_eq!(sight.region_words(), "inside the clip box");
        render.clip_plane.enabled = true;
        assert_eq!(Sight::new(&render, &lut(), true).region_words(), "inside the clip box and in front of the cutting plane");
        // With the option off, the clipping does not count.
        let sight = Sight::new(&render, &lut(), false);
        assert_eq!((sight.search_box(dims), sight.region_words()), (all, "in the whole scan, also in hidden parts"));
    }

    #[test]
    fn wand_size_follows_the_particle_size() {
        let v = phantom::cube(32);
        let w = wand_options(&v, 40, false, Some(100.0));
        // 100 um on 10 um voxels: d = 10 voxels.
        assert_eq!((w.max_radius_vox, w.max_voxels), (15.0, 4189));
        let free = wand_options(&v, 40, false, None);
        assert_eq!((free.max_radius_vox, free.max_voxels), (FREE_RADIUS_VOX, FREE_MAX_VOXELS));
        assert_eq!(free.seed_drop, 8);
    }

    #[test]
    fn classes_by_name_or_position() {
        use crate::app::analysis::class_indices;
        let c = |n: &str| ClassDef { name: n.into(), color: [0; 3] };
        // Without a choice: the class of an older program version.
        assert_eq!(class_indices(&[c("Specimen"), c("Background"), c("Particle")], None), Ok((2, Some(0))));
        assert_eq!(class_indices(&[c("a"), c("b")], None), Ok((1, None)));
        assert_eq!(class_indices(&[c("a")], None), Ok((0, None)));
        // With a choice: that class, whatever the names are.
        let free = [c("air"), c("wall"), c("bead")];
        assert_eq!(class_indices(&free, None), Ok((1, None)));
        assert_eq!(class_indices(&free, Some("bead")), Ok((2, None)));
        assert_eq!(class_indices(&free, Some("seed")), Err("seed".to_string()));
        // The specimen class is never the counted one.
        assert_eq!(class_indices(&[c("Specimen"), c("b")], Some("Specimen")), Ok((0, None)));
    }

    #[test]
    fn the_chosen_class_is_counted() {
        let volume = phantom::cube(48);
        let dir = tempfile::tempdir().unwrap();
        let mut classifier = bright_classifier(&volume);
        classifier.classes[0].name = "air".into();
        classifier.classes[1].name = "bead".into();
        let run = |particle: u8| {
            let input = CountInput {
                volume: volume.clone(),
                classifier: Some((classifier.clone(), Compute::cpu())),
                mask: None,
                labels: dir.path().join(format!("labels{particle}.rvseg")),
                surface: None,
                settings: Some(CountSettings::for_object(100.0, 10.0, particle)),
                diameter_um: None,
                split: true,
                classes: (particle, None),
            };
            run_count(input, &CancelToken::new(), &CountProgress::default()).unwrap().result.table
        };
        let bright = run(1);
        assert_eq!((bright.objects().len(), bright.summary().counted_class.as_str()), (3, "bead"));
        let dark = run(0);
        assert_eq!(dark.summary().counted_class, "air");
        assert_ne!(dark.objects(), bright.objects());
    }

    #[test]
    fn one_click_on_the_ball_and_undo() {
        let volume = phantom::cube(48);
        let render = RenderSettings {
            mode: RenderMode::Isosurface,
            window: [0.3, 1.0],
            ..RenderSettings::default()
        };
        let sight = Sight::new(&render, &lut(), true);
        // A ray along -x into the dense ball (centre u = 0.74, v = w = 0.5).
        let ray = Ray { origin: Vec3::new(2.0, centre(24, 48), centre(24, 48)), dir: -Vec3::X };
        let wand = wand_options(&volume, 40, false, None);
        let input = |picker, op, undo_steps| PickInput {
            picker,
            volume: volume.clone(),
            op,
            sight: sight.clone(),
            wand,
            undo_steps,
        };
        let cancel = CancelToken::new();
        let done = run_pick(input(Picker::new(), PickOp::Click(ray), 0), &cancel, &Progress::default());
        assert!(matches!(done.outcome, Outcome::Added { new: 1, hit_limit: false }), "{:?}", done.outcome);
        let records = done.records.unwrap();
        assert_eq!((records.len(), done.keys.len()), (1, 1));
        // The ball has a radius of 0.09 * 48 = 4.3 voxels of 10 um.
        assert!((records[0].equiv_diameter_um - 86.4).abs() < 8.0, "{}", records[0].equiv_diameter_um);
        // The same ray again: nothing new, nothing measured.
        let again = run_pick(input(done.picker, PickOp::Spray { rays: vec![ray; 3], stroke: 1 }, 0), &cancel, &Progress::default());
        assert!(matches!(again.outcome, Outcome::Nothing) && again.records.is_none());
        let undone = run_pick(input(again.picker, PickOp::Undo, 1), &cancel, &Progress::default());
        assert_eq!(undone.records.map(|r| r.len()), Some(0));
    }

    /// A classifier trained on grey values of the phantom: everything bright is a particle.
    fn bright_classifier(volume: &Volume) -> PixelClassifier {
        let classes = vec![
            ClassDef { name: "other".into(), color: [0, 0, 0] },
            ClassDef { name: "particle".into(), color: [255, 0, 0] },
        ];
        let set = rvox_train::feature_set_um(&[(FeatureKind::Smoothed, 5.0)], 10.0, Neighbourhood::Volume3D);
        let window = feature_window();
        let mut session = rvox_train::Session::new("s", volume.clone(), classes, set, window);
        let d = volume.dims();
        for z in (0..d.z).step_by(2) {
            for y in (0..d.y).step_by(2) {
                for x in (0..d.x).step_by(2) {
                    let v = volume.get(x, y, z);
                    let class = if v >= 170 { 1 } else if v <= 145 { 0 } else { continue };
                    session.labels_mut().set(x, y, z, class + 1);
                }
            }
        }
        session.train(Vec::new(), rvox_forest::TrainOptions { trees: 10, ..Default::default() });
        for _ in 0..6000 {
            for event in session.poll() {
                match event {
                    rvox_train::SessionEvent::Trained(_) => return session.classifier().unwrap().clone(),
                    rvox_train::SessionEvent::TrainFailed(e) => panic!("{e}"),
                    _ => {}
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("training did not finish");
    }

    #[test]
    fn count_from_a_classifier_end_to_end() {
        let volume = phantom::cube(48);
        let dir = tempfile::tempdir().unwrap();
        let input = CountInput {
            volume: volume.clone(),
            classifier: Some((bright_classifier(&volume), Compute::cpu())),
            mask: None,
            labels: dir.path().join("sub").join("labels.rvseg"),
            surface: Some((30.0, ShellSide::Near)),
            settings: None,
            diameter_um: None,
            split: true,
            classes: (1, None),
        };
        let labels = input.labels.clone();
        let out = run_count(input, &CancelToken::new(), &CountProgress::default()).unwrap();
        assert!(out.settings_made && !out.used_gpu);
        assert!(labels.is_file());
        // The ball, the rod and the cube.
        assert_eq!(out.result.table.objects().len(), 3, "{:?}", out.result.table.objects());
        assert_eq!(out.settings.particle_class, 1);
        // The classifier has no specimen class: the surface rule cannot act.
        assert_eq!(out.settings.shell_um, None);

        // The objects again from the same label file, without a classifier.
        let again = CountInput {
            volume: volume.clone(),
            classifier: None,
            mask: None,
            labels,
            settings: Some(out.settings),
            surface: None,
            diameter_um: None,
            split: true,
            classes: (1, None),
        };
        let second = run_count(again, &CancelToken::new(), &CountProgress::default()).unwrap();
        assert_eq!(second.result.table.objects(), out.result.table.objects());
        assert!(!second.settings_made);
    }

    #[test]
    fn the_objects_of_a_mask_and_a_classifier_inside_it() {
        let volume = phantom::cube(48);
        let dir = tempfile::tempdir().unwrap();
        let rule = rvox_core::ThresholdRule::manual(rvox_core::Keep::Above, 170, 0);
        let mask = Arc::new(rvox_proc::apply_rule(&volume, &rule, None, None, &CancelToken::new()).unwrap().mask);
        let input = |classifier, mask: Option<Arc<BitMask>>, name: &str| CountInput {
            volume: volume.clone(),
            classifier,
            mask,
            labels: dir.path().join(name),
            surface: Some((30.0, ShellSide::Near)),
            settings: None,
            diameter_um: None,
            split: true,
            classes: (1, Some(0)),
        };
        let go = |i: CountInput| run_count(i, &CancelToken::new(), &CountProgress::default()).unwrap();
        let out = go(input(None, Some(mask.clone()), "mask.rvseg"));
        assert!(!out.result.table.objects().is_empty() && out.settings_made);
        assert_eq!((out.settings.particle_class, out.settings.specimen_class, out.settings.shell_um), (0, None, None));
        assert_eq!(out.result.table.summary().method, "threshold");
        let whole = VoxelBox::of_dims(volume.dims());
        let labels = rvox_labels::DenseReader::<u8>::open(&dir.path().join("mask.rvseg")).unwrap().read_box(whole).unwrap();
        assert_eq!(labels.data, mask.block_u8(whole).unwrap().data);

        // Only the lower half is in the mask: the classifier finds nothing in the upper one.
        let mut half = BitMask::new(volume.dims());
        for z in 0..24 {
            for y in 0..48 {
                half.set_run(y, z, 0, 48);
            }
        }
        let out = go(input(Some((bright_classifier(&volume), Compute::cpu())), Some(Arc::new(half)), "half.rvseg"));
        assert!(out.result.table.objects().iter().all(|o| o.bbox.end()[2] <= 24), "{:?}", out.result.table.objects());
        let labels = rvox_labels::DenseReader::<u8>::open(&dir.path().join("half.rvseg")).unwrap().read_box(whole).unwrap();
        assert!(labels.data[..24 * 48 * 48].iter().all(|&l| l != 0) && labels.data[24 * 48 * 48..].iter().all(|&l| l == 0));
    }
}
