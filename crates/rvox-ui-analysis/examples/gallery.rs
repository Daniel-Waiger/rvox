//! Every piece of the analysis screens with sample data, in a window.
//!
//! ```text
//! cargo run -p rvox-ui-analysis --example gallery                       # choose a scene at the top
//! cargo run -p rvox-ui-analysis --example gallery -- --shots <folder>   # one PNG per scene, then exit
//! cargo run -p rvox-ui-analysis --example gallery -- --shots <folder> compare count
//! ```

#[path = "shared/sample.rs"]
mod sample;

use eframe::egui;
use egui::{Color32, Ui, vec2};
use rvox_ui_analysis::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Width of the side panel of the program.
const SIDE: f32 = 340.0;
const SIZE: [f32; 2] = [1400.0, 880.0];
/// The window of the scenes that show the program in a narrow window.
const SMALL: [f32; 2] = [360.0, 880.0];

const SCENES: [&str; 13] = [
    "tree",
    "scans",
    "scans-narrow",
    "new-project",
    "new-project-narrow",
    "classifier",
    "training",
    "pick-count",
    "review",
    "objects",
    "compare",
    "compare-narrow",
    "compare-two",
];

/// All states of the pieces.
struct States {
    tree: ProjectTreeState,
    tree_blind: ProjectTreeState,
    scans: ScanTableState,
    new: NewProjectState,
    classifier: ClassifierState,
    features: FeaturesState,
    training: TrainingState,
    pick: PickState,
    count: CountState,
    review: ReviewState,
    objects: ObjectTableState,
    compare: CompareState,
    empty_classifier: ClassifierState,
    empty_count: CountState,
}

impl States {
    fn new() -> Self {
        Self {
            tree: ProjectTreeState { selected: Some("s3".into()), ..Default::default() },
            tree_blind: Default::default(),
            scans: ScanTableState { selected: Some("s3".into()), ..Default::default() },
            new: sample::new_project_state(),
            classifier: sample::classifier_state(),
            features: sample::features_state(),
            training: Default::default(),
            pick: sample::pick_state(),
            count: sample::count_state(),
            review: ReviewState { selected: Some(118), ..Default::default() },
            objects: ObjectTableState { selected: Some(118), sort: ObjectColumn::Diameter, ascending: false },
            compare: Default::default(),
            empty_classifier: Default::default(),
            empty_count: Default::default(),
        }
    }
}

/// A part of the side panel: a title and the dim body of a section.
fn column(ui: &mut Ui, width: f32, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        ui.label(egui::RichText::new(title).strong().color(Color32::WHITE));
        egui::Frame::new().fill(Color32::from_rgb(28, 32, 36)).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(width - 16.0);
            ui.push_id(title, add);
        });
    });
    ui.add_space(12.0);
}

fn show_scene(ui: &mut Ui, scene: &str, s: &mut States) {
    match scene {
        "tree" => {
            ui.horizontal_top(|ui| {
                column(ui, 230.0, "Project", |ui| {
                    project_tree(ui, &sample::tree(), &mut s.tree);
                });
                column(ui, SIDE, "Group names hidden", |ui| {
                    project_tree(ui, &ProjectTreeView { blind: true, ..sample::tree() }, &mut s.tree_blind);
                });
                column(ui, 230.0, "Empty project", |ui| {
                    project_tree(ui, &ProjectTreeView { name: "new.rvoxproj".into(), ..Default::default() }, &mut Default::default());
                });
                column(ui, 230.0, "No project", |ui| {
                    project_tree(ui, &Default::default(), &mut Default::default());
                });
            });
        }
        "scans" => {
            scan_table(ui, &sample::scans(), &mut s.scans);
        }
        "scans-narrow" => {
            ui.horizontal_top(|ui| {
                column(ui, SIDE, "340 px", |ui| {
                    scan_table(ui, &sample::scans(), &mut s.scans);
                });
                column(ui, SIDE, "340 px, group names hidden", |ui| {
                    scan_table(ui, &ScanTableView { blind: true, ..sample::scans() }, &mut Default::default());
                });
                column(ui, SIDE, "Empty", |ui| {
                    scan_table(ui, &Default::default(), &mut Default::default());
                });
            });
        }
        "new-project" | "new-project-narrow" => {
            new_project_dialog(ui.ctx(), &mut s.new, &sample::new_project());
        }
        "classifier" => {
            ui.horizontal_top(|ui| {
                column(ui, SIDE, "Classifier", |ui| {
                    classifier_panel(ui, &sample::classifier(), &mut s.classifier, &mut true);
                    classifier_advanced(ui, &mut s.classifier);
                });
                column(ui, SIDE, "Features", |ui| {
                    features_panel(ui, &mut s.features);
                });
                ui.vertical(|ui| {
                    column(ui, SIDE, "Classifier, empty", |ui| {
                        classifier_panel(ui, &Default::default(), &mut s.empty_classifier, &mut false);
                    });
                });
            });
        }
        "training" => {
            ui.horizontal_top(|ui| {
                column(ui, SIDE, "Training, a run is going", |ui| {
                    training_panel(ui, &sample::training(), &mut s.training);
                });
                column(ui, SIDE, "Training, live update off", |ui| {
                    let view = TrainingView { run: None, message: Some("Training failed: only one class has painted voxels.".into()), ..sample::training() };
                    training_panel(ui, &view, &mut TrainingState::default());
                });
                column(ui, SIDE, "Training, empty", |ui| {
                    training_panel(ui, &Default::default(), &mut Default::default());
                });
            });
        }
        "pick-count" => {
            ui.horizontal_top(|ui| {
                column(ui, SIDE, "Pick on the 3-D surface", |ui| {
                    pick_panel(ui, &mut s.pick, &sample::pick());
                });
                column(ui, SIDE, "Count", |ui| {
                    count_panel(ui, &sample::count(), &mut s.count);
                    count_advanced(ui, &sample::count(), &mut s.count);
                });
                ui.vertical(|ui| {
                    column(ui, SIDE, "Pick, no picks yet", |ui| {
                        pick_panel(ui, &mut Default::default(), &PickView { have_scan: true, ..Default::default() });
                    });
                    column(ui, SIDE, "Count, nothing counted", |ui| {
                        count_panel(ui, &CountView { scan: "specimen_05".into(), ..Default::default() }, &mut s.empty_count);
                    });
                });
            });
        }
        "review" => {
            ui.horizontal_top(|ui| {
                column(ui, SIDE, "Review", |ui| {
                    review_panel(ui, &sample::review_view(), &mut s.review);
                });
                column(ui, SIDE, "Review, empty", |ui| {
                    review_panel(ui, &Default::default(), &mut Default::default());
                });
            });
        }
        "objects" => {
            object_table(ui, &sample::objects(), &mut s.objects);
            ui.add_space(20.0);
            column(ui, SIDE, "340 px (scrolls sideways)", |ui| {
                object_table(ui, &sample::objects(), &mut Default::default());
            });
            column(ui, SIDE, "Empty", |ui| {
                object_table(ui, &[], &mut Default::default());
            });
        }
        "compare" => {
            compare_view(ui, &sample::comparison(), &mut s.compare);
        }
        "compare-narrow" => {
            ui.horizontal_top(|ui| {
                column(ui, SIDE, "340 px", |ui| {
                    compare_view(ui, &sample::comparison(), &mut s.compare);
                });
                column(ui, SIDE, "Empty", |ui| {
                    compare_view(ui, &Default::default(), &mut Default::default());
                });
            });
        }
        "compare-two" => {
            // Two groups, all values current.
            let mut view = sample::comparison();
            view.groups.truncate(2);
            view.points.retain(|p| p.group < 2);
            for p in &mut view.points {
                p.stale = false;
            }
            view.dots.retain(|d| d.group < 2);
            view.summaries.truncate(2);
            view.pairs.clear();
            view.stale = 0;
            view.missing.clear();
            let groups: Vec<rvox_stats::Group> = (0..2).map(|g| rvox_stats::Group { name: view.groups[g].name.clone(), values: view.points.iter().filter(|p| p.group == g).map(|p| p.value).collect() }).collect();
            view.test = rvox_stats::compare(&groups).ok();
            compare_view(ui, &view, &mut s.compare);
        }
        _ => {
            ui.label(format!("Unknown scene: {scene}"));
        }
    }
}

/// Pictures are taken one scene after the other.
struct Shots {
    folder: PathBuf,
    scenes: Vec<String>,
    at: usize,
    frames: u32,
    requested: bool,
    image: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

struct Gallery {
    scene: String,
    states: States,
    shots: Option<Shots>,
}

impl Gallery {
    fn drive_shots(&mut self, ctx: &egui::Context) {
        let Some(shots) = &mut self.shots else { return };
        let Some(scene) = shots.scenes.get(shots.at).cloned() else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        if self.scene != scene {
            self.scene = scene.clone();
            self.states = States::new();
            shots.frames = 0;
            let size = if scene == "new-project-narrow" { SMALL } else { SIZE };
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.into()));
        }
        shots.frames += 1;
        if !shots.requested && shots.frames >= 20 {
            shots.requested = true;
            let slot = shots.image.clone();
            let c = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(img);
                }
                c.request_repaint();
            })));
        }
        let taken = shots.image.lock().ok().and_then(|mut s| s.take());
        if let Some(img) = taken {
            let [w, h] = img.resolution();
            let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            let path = shots.folder.join(format!("{scene}.png"));
            match image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
                Ok(()) => println!("saved {}", path.display()),
                Err(e) => eprintln!("could not save {}: {e}", path.display()),
            }
            shots.at += 1;
            shots.requested = false;
            shots.frames = 0;
        }
        ctx.request_repaint();
    }
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drive_shots(&ctx);
        if self.shots.is_none() {
            egui::Panel::top("scenes").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for name in SCENES {
                        if ui.selectable_label(self.scene == name, name).clicked() {
                            self.scene = name.to_string();
                        }
                    }
                });
            });
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                show_scene(ui, &self.scene, &mut self.states);
            });
        });
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let shots = args.iter().position(|a| a == "--shots").and_then(|i| args.get(i + 1).map(|folder| (i, PathBuf::from(folder))));
    let shots = shots.map(|(i, folder)| {
        let chosen: Vec<String> = args.iter().skip(i + 2).cloned().collect();
        let scenes = if chosen.is_empty() { SCENES.iter().map(|s| s.to_string()).collect() } else { chosen };
        if let Err(e) = std::fs::create_dir_all(&folder) {
            eprintln!("could not make {}: {e}", folder.display());
        }
        Shots { folder, scenes, at: 0, frames: 0, requested: false, image: Default::default() }
    });
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size(SIZE), ..Default::default() };
    eframe::run_native(
        "rvox-ui-analysis gallery",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(Gallery { scene: SCENES[0].to_string(), states: States::new(), shots }))
        }),
    )
}
