//! A window with three slice viewers over one small synthetic slice: a "prediction" overlay
//! on the bright pixels, and a brush that paints into a local label array.
//!
//! ```text
//! cargo run -p rvox-ui-slice --example overlay_brush --features demo
//!     [-- --screenshot <png> [--hold 0|1|2]]
//! ```
//! Keys over the image: 1 to 3 = class, E = eraser; Shift + wheel = brush radius.
//! With `--screenshot` the window paints a few strokes by itself, keeps the button down in
//! the pane `--hold` (default 1, the zoomed one), saves the picture and closes.

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, pos2, vec2};
use rvox_ui_slice::{
    Brush, BrushEvent, MeasureList, OverlayLayer, SLICE_TEXTURE_OPTIONS, SlicePaint, SlicePoint, SliceRef, SliceViewExtras, SliceViewInput, SliceViewer, Tool, brush_pixels, overlay_image,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const SIZE: [u32; 2] = [64, 48];
/// Pane titles and pixel sizes: the third pane has pixels twice as tall as wide.
const PANES: [(&str, (f64, f64)); 3] = [("fitted", (1.0, 1.0)), ("zoomed", (1.0, 1.0)), ("tall pixels", (1.0, 2.0))];
/// Class colours of the painted labels.
const PALETTE: [[u8; 4]; 3] = [[255, 190, 40, 255], [80, 200, 255, 255], [240, 90, 220, 255]];

/// Bright round particles on a dark, slightly uneven ground.
fn grey(u: u32, v: u32) -> u8 {
    let discs = [(14.0, 12.0, 6.0), (40.0, 16.0, 8.0), (22.0, 34.0, 7.0), (50.0, 36.0, 5.0), (32.0, 24.0, 1.5)];
    let (x, y) = (u as f32 + 0.5, v as f32 + 0.5);
    let inside = discs.iter().any(|&(cu, cv, r)| (x - cu) * (x - cu) + (y - cv) * (y - cv) <= r * r);
    let ripple = ((u * 7 + v * 13) % 5) as u8 * 6 + if (u + v).is_multiple_of(2) { 8 } else { 0 };
    if inside { 190 + ripple } else { 40 + ripple }
}

struct Script {
    path: PathBuf,
    hold: usize,
    frame: usize,
    steps: Vec<(usize, Step)>,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

#[derive(Clone, Copy)]
enum Step {
    Move(f32, f32),
    Press(bool),
    Zoom(f32),
}

struct Demo {
    viewers: [SliceViewer; 3],
    slice: egui::TextureHandle,
    prediction: egui::TextureHandle,
    painted: egui::TextureHandle,
    labels: Vec<u8>,
    list: MeasureList,
    class: u8,
    erase: bool,
    radius: f32,
    status: String,
    script: Option<Script>,
    pointer: Pos2,
}

impl Demo {
    fn new(cc: &eframe::CreationContext<'_>, script: Option<(PathBuf, usize)>) -> Self {
        let ctx = &cc.egui_ctx;
        let [w, h] = [SIZE[0] as usize, SIZE[1] as usize];
        let pixels: Vec<u8> = (0..SIZE[1]).flat_map(|v| (0..SIZE[0]).map(move |u| grey(u, v))).collect();
        let slice = ctx.load_texture("slice", egui::ColorImage::from_gray([w, h], &pixels), SLICE_TEXTURE_OPTIONS);
        // The "prediction": class 1 on exactly the bright pixels, so any shift of the overlay
        // against the slice is visible.
        let predicted: Vec<u8> = pixels.iter().map(|g| u8::from(*g >= 150)).collect();
        let prediction = ctx.load_texture("prediction", overlay_image(&predicted, [w, h], &[[60, 220, 90, 255]]), SLICE_TEXTURE_OPTIONS);
        let labels = vec![0; w * h];
        let painted = ctx.load_texture("labels", overlay_image(&labels, [w, h], &PALETTE), SLICE_TEXTURE_OPTIONS);
        let script = script.map(|(path, hold)| Script {
            path,
            hold: hold.min(2),
            frame: 0,
            steps: Vec::new(),
            shot: Arc::default(),
        });
        Self {
            viewers: std::array::from_fn(|_| SliceViewer::new()),
            slice,
            prediction,
            painted,
            labels,
            list: MeasureList::new(),
            class: 1,
            erase: false,
            radius: 3.0,
            status: String::new(),
            script,
            pointer: Pos2::ZERO,
        }
    }

    fn paint(&mut self, events: &[BrushEvent]) {
        let label = if self.erase { 0 } else { self.class };
        let mut changed = false;
        for event in events {
            let points: &[SlicePoint] = match event {
                BrushEvent::Begin(p) => std::slice::from_ref(p),
                BrushEvent::Move(points) => points,
                BrushEvent::End => &[],
            };
            // The points are at most half a radius apart: one dab each leaves no holes.
            for p in points {
                for [u, v] in brush_pixels(*p, self.radius, SIZE) {
                    self.labels[(v * SIZE[0] + u) as usize] = label;
                    changed = true;
                }
            }
        }
        if changed {
            self.painted.set(overlay_image(&self.labels, [SIZE[0] as usize, SIZE[1] as usize], &PALETTE), SLICE_TEXTURE_OPTIONS);
        }
    }

    /// The scripted strokes, in slice coordinates of a pane, once the panes are on screen.
    fn plan(&self, hold: usize) -> Vec<(usize, Step)> {
        use Step::{Move, Press, Zoom};
        let stroke = |pane: usize, points: &[(f32, f32)], release: bool| {
            let mut steps = vec![(pane, Move(points[0].0, points[0].1)), (pane, Press(true))];
            steps.extend(points[1..].iter().map(|p| (pane, Move(p.0, p.1))));
            if release {
                steps.push((pane, Press(false)));
            }
            steps
        };
        let mut steps = vec![(1, Move(32.0, 24.0)), (1, Zoom(2.5))];
        // The first stroke leaves the image on the right.
        let lines: [&[(f32, f32)]; 3] = [&[(8.5, 42.5), (30.5, 45.5), (80.0, 45.5)], &[(24.5, 20.5), (36.5, 30.5)], &[(10.5, 26.5), (10.5, 4.5), (28.5, 4.5)]];
        for (pane, line) in lines.iter().enumerate() {
            if pane != hold {
                steps.extend(stroke(pane, line, true));
            }
        }
        steps.extend(stroke(hold, lines[hold], false));
        steps
    }
}

impl eframe::App for Demo {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some(script) = &mut self.script else { return };
        // Only the scripted pointer counts.
        raw.events.clear();
        script.frame += 1;
        // Let the window settle first; then one step every second frame.
        if script.frame == 8 {
            let hold = script.hold;
            let steps = self.plan(hold);
            if let Some(s) = &mut self.script {
                s.steps = steps;
                s.steps.reverse();
            }
        }
        let Some(script) = &mut self.script else { return };
        if script.frame < 9 || script.frame % 2 == 0 {
            return;
        }
        let Some((pane, step)) = script.steps.pop() else { return };
        match step {
            Step::Move(u, v) => {
                if let Some(p) = self.viewers[pane].to_screen(SlicePoint::new(u, v)) {
                    self.pointer = p;
                    raw.events.push(Event::PointerMoved(p));
                }
            }
            Step::Press(pressed) => raw.events.push(Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }),
            Step::Zoom(f) => raw.events.push(Event::Zoom(f)),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.label(format!("class {}{}   radius {}   {}", self.class, if self.erase { " (eraser)" } else { "" }, self.radius, self.status));
        if ctx.input(|i| i.key_pressed(egui::Key::E)) {
            self.erase = !self.erase;
        }
        let area = ui.available_rect_before_wrap();
        let width = area.width() / 3.0;
        let mut events = Vec::new();
        for (i, (title, pixel_size_um)) in PANES.into_iter().enumerate() {
            let rect = egui::Rect::from_min_size(area.min + vec2(width * i as f32, 0.0), vec2(width - 4.0, area.height()));
            let input = SliceViewInput {
                texture: Some(&self.slice),
                slice: SliceRef { axis: rvox_proc::Axis::Z, index: 0 },
                image_size: SIZE,
                pixel_size_um,
                slice_count: 1,
                tool: Tool::Pointer,
                measurements: &self.list,
                selected: None,
                wand_preview: None,
            };
            let paint = SlicePaint {
                below: Some(OverlayLayer {
                    texture: &self.prediction,
                    opacity: 0.45,
                }),
                marks: None,
                above: Some(OverlayLayer { texture: &self.painted, opacity: 0.7 }),
                brush: Some(Brush {
                    radius: self.radius,
                    erase: self.erase,
                }),
                wipe: None,
                note: None,
            };
            let viewer = &mut self.viewers[i];
            let out = ui
                .scope_builder(egui::UiBuilder::new().id_salt(i).max_rect(rect), |ui| viewer.show_painted(ui, input, SliceViewExtras::default(), paint))
                .inner;
            ui.painter().text(
                pos2(rect.right() - 6.0, rect.top() + 6.0),
                egui::Align2::RIGHT_TOP,
                title,
                egui::FontId::proportional(14.0),
                egui::Color32::WHITE,
            );
            events.extend(out.brush_events);
            self.radius = (self.radius + out.brush_radius_delta as f32).clamp(0.0, 32.0);
            if let Some(k) = out.class_key.filter(|k| *k as usize <= PALETTE.len()) {
                self.class = k;
            }
            if let Some(p) = out.hover {
                self.status = format!("{title}: pixel {}, {}", p.u.floor(), p.v.floor());
            }
        }
        if !events.is_empty() {
            self.paint(&events);
            ctx.request_repaint();
        }

        let Some(script) = &mut self.script else { return };
        ctx.request_repaint();
        if script.frame > 9 && script.steps.is_empty() && script.frame % 40 == 0 {
            let slot = script.shot.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(img);
                }
            })));
        }
        let taken = script.shot.lock().ok().and_then(|mut s| s.take());
        if let Some(img) = taken {
            let [w, h] = img.resolution();
            let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            match image::save_buffer(&script.path, &rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8) {
                Ok(()) => println!("saved {}", script.path.display()),
                Err(e) => eprintln!("could not save the picture: {e}"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            self.script = None;
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let script = value("--screenshot").map(|p| (PathBuf::from(p), value("--hold").and_then(|v| v.parse().ok()).unwrap_or(1)));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1500.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("Overlay and brush", options, Box::new(|cc| Ok(Box::new(Demo::new(cc, script)))))
}
