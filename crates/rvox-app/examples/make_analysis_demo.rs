//! Make a small demo analysis project for the analysis screens. No window and no GPU.
//!
//! ```sh
//! cargo run -p rvox-app --example make_analysis_demo -- <folder>            # all results current
//! cargo run -p rvox-app --example make_analysis_demo -- <folder> --older    # one result is "not current"
//! cargo run -p rvox-app --example make_analysis_demo -- <folder> --picks    # picked counts too
//! cargo run -p rvox-app --example make_analysis_demo -- <folder> --debris   # loose balls too
//! cargo run -p rvox-app --example make_analysis_demo -- <folder> --grey     # one other grey scale
//! ```
//!
//! It writes into `<folder>` (which must not hold a demo already):
//!
//! * `scans/specimen_01` ... `scans/specimen_12`: synthetic scans of 64 x 64 x 64 voxels
//!   (PNG slices and a small log with the voxel size of 5 um). Each is a dim ball (the
//!   specimen) with small bright balls on its surface (the particles, 35 um across).
//! * `demo.rvoxproj`: the project with the groups A, B and C (4 scans each, about 12, 6 and 2
//!   particles), the smallest object set to 35 um, and a classifier "demo" (classes
//!   "specimen" and "particle"; it is a small stand-in, not a trained one).
//! * results of the first 10 scans, counted with the real engine
//!   (`CountSettings::for_object(35.0, 5.0, 1)` with specimen class 0). The last 2 scans have
//!   no result. The first 5 results are marked as reviewed. With `--older`, the result of
//!   the 7th scan is made with another size rule, so it shows as "not current".
//! * with `--picks`, the 2 scans without a classifier result have a count that stands for one
//!   picked by hand (the same engine, stored as picked objects).
//! * with `--debris`, each scan also has 3 balls of the particle size that float away from the
//!   specimen, to try the surface rule of the count. The stored results count them.
//! * with `--grey`, the last scan has all its grey values times 1.3, as a scan that was
//!   reconstructed with other settings, to try the grey-scale check.
//!
//! Open the project in the program with `RVOX_ANALYSIS_PROJECT=<folder>/demo.rvoxproj rvox`.
//! The numbers are the same on every run.

use anyhow::{Context, bail};
use rvox_core::{
    Block, CancelToken, ClassDef, Dims, FeatureKind, FeatureSet, FeatureSpec, Forest, ForestNode, LEAF, ObjectState,
    PixelClassifier, ReviewStatus, TrainingInfo, Volume, VoxelBox,
};
use rvox_count::{CountSettings, Method, ResultLabels, count_from_labels, publish_result_in_mask};
use rvox_labels::DenseWriter;
use rvox_workspace::Workspace;
use std::path::{Path, PathBuf};

/// Voxels along each side of a scan.
const N: u32 = 64;
const VOXEL_UM: f64 = 5.0;
/// Radius of the specimen ball, of a particle ball, and the distance of a particle centre from
/// the middle of the scan, all in voxels.
const SPECIMEN_R: f64 = 18.0;
const PARTICLE_R: f64 = 3.5;
const PARTICLE_AT: f64 = 20.0;
/// Least distance of two particle centres: 2 radii and a gap, so that no two balls touch.
const APART: f64 = 2.0 * PARTICLE_R + 3.0;
/// Diameter of a particle = 2 x its radius in voxels x the voxel size: 2 x 3.5 x 5 um = 35 um.
const DIAMETER_UM: f64 = 2.0 * PARTICLE_R * VOXEL_UM;
/// Centres of the loose balls of `--debris`, 28 voxels from the middle of the scan: farther
/// out than any particle, so that they touch neither the specimen nor a particle.
const DEBRIS: [[f64; 3]; 3] = [[32.0, 32.0, 60.0], [4.0, 32.0, 32.0], [32.0, 60.0, 32.0]];
/// Grey values of air, specimen and particle; each voxel gets a little noise on top.
const GREY: [u8; 3] = [12, 80, 215];
/// Group letter, usual number of particles, and how far a scan can differ from it.
const GROUPS: [(&str, u32, u32); 3] = [("A", 12, 2), ("B", 6, 1), ("C", 2, 1)];
const PER_GROUP: usize = 4;
/// Scans that get a result, results that are reviewed, and the scan of `--older`.
const WITH_RESULT: usize = 10;
const REVIEWED: usize = 5;
const OLDER_SCAN: usize = 6;

/// A small repeatable random generator (splitmix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 (included) to 1 (not included).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

/// Centres of `count` particle balls on the surface of the specimen, none touching another.
fn particle_centres(count: u32, rng: &mut Rng) -> Vec<[f64; 3]> {
    let middle = f64::from(N) / 2.0;
    let mut centres: Vec<[f64; 3]> = Vec::new();
    while centres.len() < count as usize {
        // A random direction, equally likely everywhere on a ball, from a height z (-1 to 1) and
        // an angle around the axis: the ring at height z has the radius sqrt(1 - z^2), and the
        // point is (ring cos(angle), ring sin(angle), z). The centre of the particle is that far
        // out: p = middle + 20 voxels x direction. Example: z = 0 and angle = 0 give the
        // direction (1, 0, 0) and the centre (32 + 20, 32, 32).
        let z = 2.0 * rng.unit() - 1.0;
        let angle = std::f64::consts::TAU * rng.unit();
        let ring = (1.0 - z * z).sqrt();
        let p = [ring * angle.cos(), ring * angle.sin(), z].map(|d| middle + PARTICLE_AT * d);
        if centres.iter().all(|c| distance(*c, p) >= APART) {
            centres.push(p);
        }
    }
    centres
}

/// The grey values of one scan, x fastest.
fn scan_voxels(centres: &[[f64; 3]], loose: &[[f64; 3]], rng: &mut Rng) -> Vec<u8> {
    let middle = [f64::from(N) / 2.0; 3];
    let mut data = Vec::with_capacity((N * N * N) as usize);
    for z in 0..N {
        for y in 0..N {
            for x in 0..N {
                let p = [x, y, z].map(|v| f64::from(v) + 0.5);
                let grey = if centres.iter().chain(loose).any(|c| distance(*c, p) <= PARTICLE_R) {
                    GREY[2]
                } else if distance(middle, p) <= SPECIMEN_R {
                    GREY[1]
                } else {
                    GREY[0]
                };
                let noise = (rng.next() % 11) as i32 - 5;
                data.push((i32::from(grey) + noise).clamp(0, 255) as u8);
            }
        }
    }
    data
}

/// Write a scan as a folder of PNG slices with a log that gives the voxel size.
fn write_scan(folder: &Path, data: &[u8]) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder).with_context(|| format!("make {}", folder.display()))?;
    for (z, slice) in data.chunks((N * N) as usize).enumerate() {
        let picture = image::GrayImage::from_raw(N, N, slice.to_vec()).context("slice size")?;
        let file = folder.join(format!("slice_{z:04}.png"));
        picture.save(&file).with_context(|| format!("write {}", file.display()))?;
    }
    let log = format!("[Reconstruction]\r\nPixel Size (um)={VOXEL_UM}\r\n");
    std::fs::write(folder.join("slice_rec.log"), log).context("write the log")?;
    Ok(())
}

/// The class of every voxel by two thresholds: 2 = bright (particle), 1 = dim (specimen),
/// 0 = air. These are class index + 1, as in the label files of a classifier.
fn write_labels(path: &Path, data: &[u8]) -> anyhow::Result<()> {
    let classes = data.iter().map(|&v| if v > 150 { 2 } else { u8::from(v > 45) }).collect();
    let mut writer = DenseWriter::<u8>::create(path, Dims::new(N, N, N))?;
    writer.write_tile(VoxelBox::new([0; 3], [N; 3]), &Block { size: [N; 3], data: classes })?;
    writer.finish()?;
    Ok(())
}

/// A classifier of one tree that splits on the smoothed grey value. It only names the results.
fn stand_in_classifier() -> PixelClassifier {
    let class = |name: &str, color| ClassDef { name: name.to_string(), color };
    let leaf = |row| ForestNode { feature: LEAF, threshold: 0.0, left: row, right: 0 };
    PixelClassifier {
        name: "demo".to_string(),
        version: 0,
        classes: vec![class("specimen", [90, 150, 230]), class("particle", [240, 180, 60])],
        features: FeatureSet {
            version: 0,
            features: vec![FeatureSpec { kind: FeatureKind::Smoothed, sigma_vox: 0.7 }],
            ..Default::default()
        },
        forest: Forest {
            num_classes: 2,
            num_features: 1,
            tree_roots: vec![0],
            // The feature is the smoothed grey value on the scale 0 to 1 (grey / 255). The split
            // lies between the specimen (80) and the particles (215): 150 / 255 = 0.59.
            nodes: vec![ForestNode { feature: 0, threshold: 150.0 / 255.0, left: 1, right: 2 }, leaf(0), leaf(1)],
            leaf_probs: vec![1.0, 0.0, 0.0, 1.0],
        },
        trained_voxel_um: VOXEL_UM,
        training: TrainingInfo::default(),
        neighbours: Default::default(),
        second: None,
    }
}

fn settings(diameter_um: f64) -> CountSettings {
    CountSettings { specimen_class: Some(0), ..CountSettings::for_object(diameter_um, VOXEL_UM, 1) }
}

/// Store a count of one scan as picked objects. The count comes from the same engine as the
/// classifier results; only the way it is stored differs.
fn save_picked(w: &mut Workspace, folder: &Path, id: &str, data: Vec<u8>, cancel: &CancelToken) -> anyhow::Result<u32> {
    let settings = settings(DIAMETER_UM);
    let labels = folder.join("picked.rvseg");
    write_labels(&labels, &data)?;
    let volume = Volume::from_u8(Dims::new(N, N, N), [VOXEL_UM; 3], data)?;
    let counted = count_from_labels(&labels, &volume, &settings, cancel, None)?;
    std::fs::remove_file(&labels).context("remove the labels of a picked count")?;
    let mut pending = w.store().stage_result(id)?;
    publish_result_in_mask(w.store_mut(), &mut pending, &Method::Picks, &settings, "", &counted.table, ResultLabels::Absent)?;
    Ok(counted.table.summary().total)
}

fn main() -> anyhow::Result<()> {
    run(std::env::args_os().skip(1))
}

/// The program with these arguments (without its own name).
pub fn run(args: impl Iterator<Item = std::ffi::OsString>) -> anyhow::Result<()> {
    let mut folder = None;
    let mut older = false;
    let mut picks = false;
    let mut debris = false;
    let mut grey = false;
    for arg in args {
        match arg.to_str() {
            Some("--older") => older = true,
            Some("--picks") => picks = true,
            Some("--debris") => debris = true,
            Some("--grey") => grey = true,
            Some(a) if a.starts_with('-') => bail!("unknown option {a}"),
            _ if folder.is_none() => folder = Some(PathBuf::from(arg)),
            _ => bail!("give one folder"),
        }
    }
    let Some(folder) = folder else { bail!("usage: make_analysis_demo <folder> [--older] [--picks] [--debris] [--grey]") };
    let project = folder.join("demo.rvoxproj");
    let scans = folder.join("scans");
    if project.exists() || scans.exists() {
        bail!("{} holds a demo already; give another folder", folder.display());
    }

    let mut w = Workspace::create(&project, "demo", Some(DIAMETER_UM))?;
    let classifier = stand_in_classifier();
    rvox_forest::validate(&classifier.forest)?;
    let classifier = w.store_mut().add_classifier(&classifier)?;
    let cancel = CancelToken::new();
    let mut rng = Rng(2026);

    println!("scan         group  balls  counted  surface mm2  result");
    for i in 0..GROUPS.len() * PER_GROUP {
        let (level, usual, spread) = GROUPS[i / PER_GROUP];
        // The number of particles of this scan: usual - spread + (random number from 0 to
        // 2 x spread). Example: usual 6 and spread 1 give 5, 6 or 7.
        let balls = usual - spread + (rng.next() % u64::from(2 * spread + 1)) as u32;
        let centres = particle_centres(balls, &mut rng);
        let mut data = scan_voxels(&centres, if debris { &DEBRIS[..] } else { &[] }, &mut rng);
        if grey && i + 1 == GROUPS.len() * PER_GROUP {
            data.iter_mut().for_each(|v| *v = (f64::from(*v) * 1.3).round().min(255.0) as u8);
        }
        let source = scans.join(format!("specimen_{:02}", i + 1));
        write_scan(&source, &data)?;
        let id = w.add_scan(&source)?;
        w.set_level(&id, "Group", level)?;
        if i >= WITH_RESULT {
            if picks {
                let total = save_picked(&mut w, &folder, &id, data, &cancel)?;
                println!("{id:<12} {level:<6} {balls:>5} {total:>8}            -  picked by hand");
                continue;
            }
            println!("{id:<12} {level:<6} {balls:>5}        -            -  none");
            continue;
        }

        let old_rules = older && i == OLDER_SCAN;
        let settings = settings(if old_rules { DIAMETER_UM + 3.0 } else { DIAMETER_UM });
        let mut pending = w.store().stage_result(&id)?;
        let labels = pending.labels_path();
        write_labels(&labels, &data)?;
        let volume = Volume::from_u8(Dims::new(N, N, N), [VOXEL_UM; 3], data)?;
        let mut counted = count_from_labels(&labels, &volume, &settings, &cancel, None)?;
        let reviewed = i < REVIEWED;
        if reviewed {
            let ids: Vec<u32> = counted.table.objects().iter().map(|o| o.id).collect();
            for object in ids {
                counted.table.set_state(object, ObjectState::Accepted);
            }
        }
        publish_result_in_mask(
            w.store_mut(), &mut pending, &Method::Classifier(classifier.clone()), &settings, "", &counted.table, ResultLabels::Staged,
        )?;
        // A table with no doubtful object counts as reviewed; here only some are.
        let review = if reviewed { ReviewStatus::Reviewed } else { ReviewStatus::NotStarted };
        w.store_mut().set_review(&id, review)?;
        let summary = counted.table.summary();
        let surface = summary.surface_mm2.map_or_else(|| "-".to_string(), |a| format!("{a:.4}"));
        let note = match (reviewed, old_rules) {
            (true, _) => "current, reviewed",
            (_, true) => "not current (other size rule)",
            _ => "current",
        };
        println!("{id:<12} {level:<6} {balls:>5} {:>8} {surface:>12}  {note}", summary.total);
    }
    w.save()?;
    for warning in w.store().warnings() {
        println!("warning: {warning}");
    }
    println!("project: {}", w.store().folder().display());
    Ok(())
}
