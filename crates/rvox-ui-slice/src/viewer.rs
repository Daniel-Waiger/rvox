//! The big slice image area: display, navigation and the drawing tools.

use crate::brush::{Brush, BrushEvent, brush_outline, clamp_brush_point, stroke_points, wheel_steps};
use crate::format::{format_length_um, plane_name};
use crate::logic::*;
use crate::overlay::{SlicePaint, WIPE_GRAB_RADIUS, opacity_tint, paint_wipe, wipe_fraction_at, wipe_fraction_ok, wipe_geometry};
use egui::{Align2, Color32, CursorIcon, Event, FontId, Key, MouseWheelUnit, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use rvox_measure::{Draft, Kind, MeasureList, Measurement, SlicePoint, SliceRef, Tool};

/// Screen distance (pixels) within which a click selects an outline.
const PICK_TOL: f32 = 6.0;
/// Screen distance (pixels) to the first corner that closes a polygon.
const CLOSE_TOL: f32 = 8.0;
/// Margin kept around the image when it is fitted.
const FIT_MARGIN: f32 = 8.0;
/// Pixels of the image that must stay visible when panning.
const KEEP_VISIBLE: f32 = 64.0;
/// Wheel "points" that make one slice step.
const WHEEL_POINTS_PER_STEP: f32 = 40.0;
/// Screen gap (pixels, each side) left open around the crosshair intersection.
const CROSS_GAP: f32 = 7.0;

/// Colour used for the measurements of a kind (bright, readable on dark and bright images thanks to the outline).
pub fn kind_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Line => Color32::from_rgb(255, 214, 64),
        Kind::Freehand => Color32::from_rgb(72, 224, 236),
        Kind::Polygon => Color32::from_rgb(120, 236, 110),
        Kind::Wand => Color32::from_rgb(255, 110, 214),
    }
}

/// Colour of the shape being drawn.
pub const DRAFT_COLOR: Color32 = Color32::from_rgb(255, 150, 60);

/// Colour of the outline of a painting brush.
const BRUSH_COLOR: Color32 = Color32::WHITE;
/// Colour of the outline of an erasing brush.
const ERASER_COLOR: Color32 = Color32::from_rgb(255, 110, 100);

/// What the viewer needs from the application every frame.
pub struct SliceViewInput<'a> {
    /// The slice image; `None` shows a "no dataset" placeholder. Load it with
    /// [`crate::SLICE_TEXTURE_OPTIONS`] so zoomed-in pixels stay sharp.
    pub texture: Option<&'a egui::TextureHandle>,
    /// Which slice the texture shows.
    pub slice: SliceRef,
    /// Slice size in pixels (u, v).
    pub image_size: [u32; 2],
    /// Physical size of one pixel along u and v, micrometres (may differ).
    pub pixel_size_um: (f64, f64),
    /// Number of slices along the current axis.
    pub slice_count: u32,
    pub tool: Tool,
    /// Drawn when they lie on `slice`.
    pub measurements: &'a MeasureList,
    /// Highlighted measurement id.
    pub selected: Option<u32>,
    /// Optional live outline (closed loops) drawn under the cursor, e.g. a wand preview.
    pub wand_preview: Option<&'a [Vec<SlicePoint>]>,
}

/// Linked crosshair drawn over the image: two thin lines marking where the other two planes
/// cut through this one. Positions are continuous slice coordinates (a voxel centre is
/// `index + 0.5`); a position outside the image or NaN simply hides that line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crosshair {
    /// Slice coordinate `u` of the vertical line.
    pub u: f32,
    /// Slice coordinate `v` of the horizontal line.
    pub v: f32,
    /// Colour of the vertical line (the colour of the plane that line stands for).
    pub vertical: Color32,
    /// Colour of the horizontal line.
    pub horizontal: Color32,
}

/// Optional extras of [`SliceViewer::show_with`]; the default is the plain single-plane look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SliceViewExtras {
    /// Linked crosshair to draw (orthogonal views).
    pub crosshair: Option<Crosshair>,
    /// Accent colour of this view: tinted tag text and a thin border.
    pub accent: Option<Color32>,
    /// Draw every measurement that carries this label emphasised, like the selected one.
    pub highlight_label: Option<String>,
    /// The user holds the key that moves the view: a left drag pans, and the tool, the brush and
    /// the wipe line rest. A shape in progress stays.
    pub hand: bool,
    /// Without a tool, a left drag on empty image pans (a single slice; in the linked views it
    /// moves the crosshair).
    pub left_pans: bool,
}

/// What happened this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SliceViewOutput {
    /// Pointer tool: the left button is pressed on / dragged over the image (not on a measurement);
    /// the point is clamped to the image. Drawing tools never set this.
    pub picked: Option<SlicePoint>,
    /// The user completed a shape.
    pub finished: Option<Draft>,
    /// Cursor position on the image (slice coordinates), `None` outside the image.
    pub hover: Option<SlicePoint>,
    /// Slices to step: positive = next. Mouse wheel down / Down / Right / PageDown give +1.
    pub slice_delta: i32,
    /// The user clicked an existing measurement with the Pointer tool.
    pub clicked_measurement: Option<u32>,
    /// The user clicked empty image area with the Pointer tool (deselect).
    pub clicked_blank: bool,
    /// Zoom or pan changed.
    pub view_changed: bool,
    /// Brush only: the parts of the stroke reported this frame, in order. Apply them to the
    /// slice that was shown, BEFORE `slice_delta`.
    pub brush_events: Vec<BrushEvent>,
    /// Brush only: wanted change of the brush radius in slice pixels (Shift + wheel; up =
    /// larger, one pixel per notch). The application applies it and sets the limits.
    pub brush_radius_delta: i32,
    /// Brush only: number key 1 to 9 pressed while the pointer is over the image.
    pub class_key: Option<u8>,
    /// Wipe line only ([`SlicePaint::wipe`]): the user dragged the handle to this fraction
    /// of the view. The application keeps it and passes it again.
    pub wipe: Option<f32>,
}

#[derive(Clone, Debug, Default)]
enum DraftShape {
    #[default]
    None,
    Line { a: SlicePoint, b: SlicePoint },
    Freehand(Vec<SlicePoint>),
    Polygon(Vec<SlicePoint>),
}

/// Persistent state of the slice viewer (zoom, pan, shape in progress).
#[derive(Default)]
pub struct SliceViewer {
    xf: Option<Xform>,
    fitted: bool,
    force_fit: bool,
    last_image: [u32; 2],
    last_aspect: (f32, f32),
    last_slice: Option<SliceRef>,
    last_tool: Tool,
    draft: DraftShape,
    /// A Line / Freehand drag is in progress.
    drawing: bool,
    wheel_accum: f32,
    /// Fractions of wheel lines not yet turned into slice steps.
    wheel_lines: f32,
    last_rect: Option<Rect>,
    /// A Pointer-tool press started on blank image: drags report `picked`.
    pick_drag: bool,
    /// The last reported point of the brush stroke in progress.
    stroke: Option<SlicePoint>,
    /// The handle of the wipe line is being dragged.
    wipe_drag: bool,
    /// Shift + wheel movement not yet turned into radius steps (lines, points).
    radius_lines: f32,
    radius_points: f32,
}

impl SliceViewer {
    pub fn new() -> Self {
        Self { fitted: true, ..Default::default() }
    }

    /// Fit the image into the view on the next frame.
    pub fn fit(&mut self) {
        self.force_fit = true;
    }

    /// Throw away the shape being drawn.
    pub fn cancel_draft(&mut self) {
        self.draft = DraftShape::None;
        self.drawing = false;
    }

    /// True while a shape is being drawn.
    pub fn has_draft(&self) -> bool {
        !matches!(self.draft, DraftShape::None)
    }

    /// True between [`BrushEvent::Begin`] and [`BrushEvent::End`].
    pub fn is_painting(&self) -> bool {
        self.stroke.is_some()
    }

    /// Reset the pointer gesture when the caller has already finished the model's brush stroke.
    pub fn reset_brush_gesture(&mut self) {
        self.stroke = None;
    }

    fn end_stroke(&mut self, out: &mut SliceViewOutput) {
        if self.stroke.take().is_some() {
            out.brush_events.push(BrushEvent::End);
        }
    }

    /// Carry the stroke in progress on to `to`, adding to this frame's `Move`.
    fn extend_stroke(&mut self, to: SlicePoint, radius: f32, out: &mut SliceViewOutput) {
        let Some(last) = self.stroke else { return };
        let points = stroke_points(last, to, radius);
        if points.is_empty() {
            return;
        }
        self.stroke = Some(to);
        match out.brush_events.last_mut() {
            Some(BrushEvent::Move(all)) => all.extend(points),
            _ => out.brush_events.push(BrushEvent::Move(points)),
        }
    }

    /// Where the slice point `p` is on screen (after the last frame), if the viewer has been shown.
    pub fn to_screen(&self, p: SlicePoint) -> Option<Pos2> {
        let (xf, r) = (self.xf?, self.last_rect?);
        let s = xf.point_to_screen(p);
        Some(pos2(r.min.x + s[0], r.min.y + s[1]))
    }

    #[cfg(test)]
    pub(crate) fn last_rect_for_tests(&self) -> Option<Rect> {
        self.last_rect
    }

    /// Current zoom: screen pixels per slice pixel along the finer axis.
    pub fn zoom(&self) -> Option<f32> {
        self.xf.map(|x| x.zoom)
    }

    pub fn show(&mut self, ui: &mut Ui, input: SliceViewInput<'_>) -> SliceViewOutput {
        self.show_with(ui, input, SliceViewExtras::default())
    }

    /// [`SliceViewer::show`] with a linked crosshair and / or an accent colour.
    pub fn show_with(&mut self, ui: &mut Ui, input: SliceViewInput<'_>, extras: SliceViewExtras) -> SliceViewOutput {
        self.show_painted(ui, input, extras, SlicePaint::default())
    }

    /// [`SliceViewer::show_with`] with overlay pictures over the slice and / or a brush.
    pub fn show_painted(&mut self, ui: &mut Ui, input: SliceViewInput<'_>, extras: SliceViewExtras, paint: SlicePaint<'_>) -> SliceViewOutput {
        let mut out = SliceViewOutput::default();
        let mut size = ui.available_size();
        if !size.x.is_finite() {
            size.x = 400.0;
        }
        if !size.y.is_finite() {
            size.y = 300.0;
        }
        let size = size.max(Vec2::ZERO);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.last_rect = Some(rect);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_gray(16));

        let hand = extras.hand;
        let brush = paint.brush.filter(|_| !hand);
        // A stroke belongs to one slice and one brush: a change of either ends it.
        if brush.is_none() || self.last_slice != Some(input.slice) || self.last_image != input.image_size {
            self.end_stroke(&mut out);
        }
        // With a brush the measuring tools rest.
        if paint.brush.is_some() {
            self.cancel_draft();
            self.pick_drag = false;
        } else {
            self.radius_lines = 0.0;
            self.radius_points = 0.0;
        }

        // Changing tool or slice cancels a shape in progress.
        if self.last_tool != input.tool || self.last_slice.is_some_and(|s| s != input.slice) {
            self.cancel_draft();
        }
        if input.tool != Tool::Pointer {
            self.pick_drag = false;
        }
        self.last_tool = input.tool;
        self.last_slice = Some(input.slice);

        let img = input.image_size;
        let tex = match input.texture {
            Some(t) if img[0] > 0 && img[1] > 0 && rect.width() >= 2.0 && rect.height() >= 2.0 => t,
            _ => {
                self.xf = None;
                self.cancel_draft();
                self.end_stroke(&mut out);
                if rect.width() >= 2.0 && rect.height() >= 2.0 {
                    let msg = if input.texture.is_none() { "No dataset" } else { "No image" };
                    painter.text(rect.center(), Align2::CENTER_CENTER, msg, FontId::proportional(14.0), Color32::GRAY);
                }
                return out;
            }
        };

        let view = [rect.width(), rect.height()];
        let aspect = pixel_aspect(input.pixel_size_um.0, input.pixel_size_um.1);
        if self.xf.is_none() || self.last_image != img || self.last_aspect != aspect {
            self.fitted = true;
        }
        self.last_image = img;
        self.last_aspect = aspect;
        let fit = fit_xform(view, img, aspect, FIT_MARGIN);
        let limits = zoom_limits(fit.zoom);
        let mut xf = match self.xf {
            Some(x) if !self.fitted && !self.force_fit => x,
            _ => {
                if self.force_fit && !self.fitted {
                    out.view_changed = true;
                }
                self.force_fit = false;
                self.fitted = true;
                fit
            }
        };

        let origin = rect.min;
        let local = |p: Pos2| [p.x - origin.x, p.y - origin.y];
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let hovered = resp.hovered();

        // ---- wipe line ----------------------------------------------------
        // The handle wins over every tool: a press on it drags the line and never starts a
        // stroke, a shape or a selection. A stroke that began elsewhere goes on across it.
        let (wipe, over_handle) = self.wipe_input(ui, &resp, rect, input.slice, paint.wipe, hand, &mut out);

        // ---- navigation -------------------------------------------------
        if hovered {
            let z = ui.input(|i| i.zoom_delta());
            if let Some(p) = pointer
                && (z - 1.0).abs() > 1e-4 && z.is_finite() {
                    let n = zoom_about(xf, z, local(p), limits);
                    if n != xf {
                        xf = n;
                        self.fitted = false;
                        out.view_changed = true;
                    }
                }
        }
        let left = resp.dragged_by(egui::PointerButton::Primary) && (hand || (extras.left_pans && self.pick_drag && !self.wipe_drag));
        if hand && hovered {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if left || resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            let d = resp.drag_delta();
            if d != Vec2::ZERO && d.is_finite() {
                xf.origin[0] += d.x;
                xf.origin[1] += d.y;
                self.fitted = false;
                out.view_changed = true;
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        if !self.fitted {
            let c = clamp_pan(xf, view, img, KEEP_VISIBLE);
            if c != xf {
                xf = c;
            }
        }
        let on_handle = self.wipe_drag || (over_handle && self.stroke.is_none() && !self.drawing);
        if brush.is_none() && !on_handle && input.tool == Tool::Pointer && resp.double_clicked_by(egui::PointerButton::Primary) {
            xf = fit;
            if !self.fitted {
                out.view_changed = true;
            }
            self.fitted = true;
        }

        // ---- slice stepping (wheel, keys) ---------------------------------
        let active = hovered || self.has_draft();
        if hovered {
            let events = ui.input(|i| i.events.clone());
            for e in &events {
                if let Event::MouseWheel { unit, delta, modifiers, .. } = e {
                    if modifiers.ctrl || modifiers.command {
                        continue;
                    }
                    // Brush: Shift + wheel is the radius. Some systems turn Shift + wheel
                    // into a sideways movement, so take whichever direction moved.
                    if brush.is_some() && modifiers.shift {
                        let d = if delta.y != 0.0 { delta.y } else { delta.x };
                        out.brush_radius_delta += match unit {
                            MouseWheelUnit::Line => wheel_steps(&mut self.radius_lines, d, 1.0),
                            MouseWheelUnit::Page => wheel_steps(&mut self.radius_lines, d * 10.0, 1.0),
                            MouseWheelUnit::Point => wheel_steps(&mut self.radius_points, d, WHEEL_POINTS_PER_STEP),
                        };
                        continue;
                    }
                    let d = if delta.y != 0.0 { delta.y } else { 0.0 };
                    if !d.is_finite() {
                        continue;
                    }
                    match unit {
                        MouseWheelUnit::Line | MouseWheelUnit::Page => {
                            // Whole notches step whole slices; a high-resolution wheel sends fractions,
                            // which add up instead of each counting as a full slice.
                            self.wheel_lines += d * if matches!(unit, MouseWheelUnit::Page) { 10.0 } else { 1.0 };
                            let steps = self.wheel_lines.abs().floor() as i32;
                            let d = self.wheel_lines;
                            self.wheel_lines -= d.signum() * steps as f32;
                            out.slice_delta += if d > 0.0 { -steps } else { steps };
                        }
                        MouseWheelUnit::Point => {
                            self.wheel_accum += d;
                            let steps = (self.wheel_accum.abs() / WHEEL_POINTS_PER_STEP).floor() as i32;
                            if steps > 0 {
                                let s = self.wheel_accum.signum();
                                out.slice_delta += if s > 0.0 { -steps } else { steps };
                                self.wheel_accum -= s * steps as f32 * WHEEL_POINTS_PER_STEP;
                            }
                        }
                    }
                }
            }
        }
        if active && !ui.ctx().egui_wants_keyboard_input() {
            ui.input(|i| {
                for (k, d) in [(Key::PageUp, -1), (Key::ArrowUp, -1), (Key::ArrowLeft, -1), (Key::PageDown, 1), (Key::ArrowDown, 1), (Key::ArrowRight, 1)] {
                    if hovered && i.key_pressed(k) {
                        out.slice_delta += d;
                    }
                }
            });
        }
        if input.slice_count > 0 {
            // Never ask for a step that would leave the range.
            let max_fwd = input.slice_count as i64 - 1 - input.slice.index as i64;
            let max_back = -(input.slice.index as i64);
            out.slice_delta = (out.slice_delta as i64).clamp(max_back, max_fwd.max(max_back)) as i32;
        } else {
            out.slice_delta = 0;
        }

        // ---- hover / tools ---------------------------------------------
        let to_slice = |p: Pos2, xf: &Xform| {
            let l = local(p);
            xf.to_slice(l[0], l[1])
        };
        let inside = |p: [f32; 2]| p[0] >= 0.0 && p[1] >= 0.0 && p[0] <= img[0] as f32 && p[1] <= img[1] as f32;
        let hover_slice = pointer.filter(|p| rect.contains(*p)).map(|p| to_slice(p, &xf)).filter(|p| inside(*p));
        if hovered {
            out.hover = hover_slice.map(|p| SlicePoint::new(p[0], p[1]));
        }

        if hovered && !hand && (brush.is_some() || input.tool != Tool::Pointer) {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if on_handle {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }

        // ---- brush -----------------------------------------------------
        if let Some(brush) = brush {
            self.brush_input(ui, &resp, rect, &xf, img, brush, wipe.map(|f| wipe_geometry(rect, f).1), &mut out);
            let over_image = (hovered || self.stroke.is_some()) && hover_slice.is_some();
            if over_image && !ui.ctx().egui_wants_keyboard_input() {
                out.class_key = ui.input(|i| class_key(&i.events));
            }
        }

        // Keys that edit the draft.
        if self.has_draft() {
            let (esc, enter, back) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter), i.key_pressed(Key::Backspace)));
            if esc {
                self.cancel_draft();
            } else if let DraftShape::Polygon(pts) = &mut self.draft {
                if back {
                    pts.pop();
                    if pts.is_empty() {
                        self.draft = DraftShape::None;
                    }
                } else if enter {
                    if pts.len() >= 3 {
                        out.finished = Some(Draft::Polygon { points: std::mem::take(pts) });
                    }
                    self.draft = DraftShape::None;
                }
            }
        }

        let to_pt = |p: Pos2, xf: &Xform| clamp_point(to_slice(p, xf), img);
        let (pressed, down, released) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released()));
        // `None` while a brush is active, the view is moved, or the wipe line has the button: no
        // tool runs.
        match (paint.brush.is_none() && !hand && !self.wipe_drag).then_some(input.tool) {
            None => {}
            Some(Tool::Line | Tool::Freehand) => {
                if pressed && hovered && !self.drawing
                    && let Some(p) = pointer {
                        let s = to_pt(p, &xf);
                        self.draft = if input.tool == Tool::Line { DraftShape::Line { a: s, b: s } } else { DraftShape::Freehand(vec![s]) };
                        self.drawing = true;
                    }
                if self.drawing && (down || released)
                    && let Some(p) = pointer {
                        let s = to_pt(p, &xf);
                        match &mut self.draft {
                            DraftShape::Line { b, .. } => *b = s,
                            DraftShape::Freehand(pts) => {
                                let far = pts.last().is_none_or(|l| far_enough(xf.point_to_screen(*l), xf.point_to_screen(s), 1.0));
                                if far {
                                    pts.push(s);
                                }
                            }
                            _ => {}
                        }
                    }
                if self.drawing && released {
                    self.drawing = false;
                    match std::mem::take(&mut self.draft) {
                        DraftShape::Line { a, b } => {
                            if far_enough(xf.point_to_screen(a), xf.point_to_screen(b), 2.0) {
                                out.finished = Some(Draft::Line { a, b });
                            }
                        }
                        DraftShape::Freehand(points)
                            if points.len() >= 2 => {
                                out.finished = Some(Draft::Freehand { points });
                            }
                        _ => {}
                    }
                }
            }
            Some(Tool::Polygon) => {
                let dbl = resp.double_clicked_by(egui::PointerButton::Primary);
                if dbl {
                    if let DraftShape::Polygon(pts) = &mut self.draft {
                        if pts.len() >= 3 {
                            out.finished = Some(Draft::Polygon { points: std::mem::take(pts) });
                        }
                        self.draft = DraftShape::None;
                    }
                } else if resp.clicked_by(egui::PointerButton::Primary)
                    && let Some(p) = resp.interact_pointer_pos().or(pointer) {
                        let s = to_pt(p, &xf);
                        let sp = xf.point_to_screen(s);
                        match &mut self.draft {
                            DraftShape::Polygon(pts) => {
                                let first = xf.point_to_screen(pts[0]);
                                if should_close_polygon(pts.len(), first, sp, CLOSE_TOL) {
                                    out.finished = Some(Draft::Polygon { points: std::mem::take(pts) });
                                    self.draft = DraftShape::None;
                                } else if pts.last().is_none_or(|l| far_enough(xf.point_to_screen(*l), sp, 1.0)) {
                                    pts.push(s);
                                }
                            }
                            _ => self.draft = DraftShape::Polygon(vec![s]),
                        }
                    }
            }
            Some(Tool::Wand) => {
                if resp.clicked_by(egui::PointerButton::Primary)
                    && let Some(p) = resp.interact_pointer_pos().or(pointer) {
                        let sl = to_slice(p, &xf);
                        if inside(sl) {
                            out.finished = Some(Draft::Wand { seed: clamp_point(sl, img) });
                        }
                    }
            }
            Some(Tool::Pointer) => {
                if pressed && hovered
                    && let Some(p) = pointer {
                        let sl = to_slice(p, &xf);
                        let on_shape = hit_test(input.measurements.on_slice(input.slice), input.slice, &xf, local(p), PICK_TOL).is_some();
                        self.pick_drag = inside(sl) && !on_shape;
                    }
                if self.pick_drag {
                    if down
                        && !extras.left_pans
                        && let Some(p) = pointer {
                            out.picked = Some(clamp_point(to_slice(p, &xf), img));
                        }
                    if released || !down {
                        self.pick_drag = false;
                    }
                }
                if resp.clicked_by(egui::PointerButton::Primary) && !resp.double_clicked()
                    && let Some(p) = resp.interact_pointer_pos().or(pointer) {
                        match hit_test(input.measurements.on_slice(input.slice), input.slice, &xf, local(p), PICK_TOL) {
                            Some(id) => out.clicked_measurement = Some(id),
                            None => out.clicked_blank = true,
                        }
                    }
            }
        }

        self.xf = Some(xf);
        let pw = input.pixel_size_um.0;
        let ph = input.pixel_size_um.1;

        // ---- painting -------------------------------------------------
        let sc = |p: SlicePoint| {
            let s = xf.point_to_screen(p);
            pos2(origin.x + s[0], origin.y + s[1])
        };
        let size_px = xf.image_size(img);
        let img_rect = Rect::from_min_size(pos2(origin.x + xf.origin[0], origin.y + xf.origin[1]), vec2(size_px[0], size_px[1]));
        if img_rect.is_positive() && img_rect.is_finite() {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            painter.image(tex.id(), img_rect, whole, Color32::WHITE);
            // Same rectangle as the slice: overlay pixels lie exactly on slice pixels.
            for (layer, is_below) in [(paint.below, true), (paint.marks, false), (paint.above, false)] {
                let Some(layer) = layer else { continue };
                if layer.texture.resolution() == [img[0] as usize, img[1] as usize]
                    && let Some(tint) = opacity_tint(layer.opacity)
                {
                    match wipe.filter(|_| is_below) {
                        // Right of the wipe line only.
                        Some(f) => {
                            let right = Rect::from_min_max(pos2(wipe_geometry(rect, f).0, rect.top()), rect.max);
                            painter.with_clip_rect(right.intersect(painter.clip_rect())).image(layer.texture.id(), img_rect, whole, tint);
                        }
                        None => {
                            painter.image(layer.texture.id(), img_rect, whole, tint);
                        }
                    }
                }
            }
            painter.rect_stroke(img_rect, 0.0, Stroke::new(1.0, Color32::from_gray(90)), egui::StrokeKind::Outside);
        }

        if let Some(c) = extras.crosshair {
            let segs = crosshair_segments(&xf, img, c.u, c.v, CROSS_GAP);
            let at = |q: [f32; 2]| pos2(origin.x + q[0], origin.y + q[1]);
            for (list, color) in [(&segs.vertical, c.vertical), (&segs.horizontal, c.horizontal)] {
                for s in list {
                    painter.line_segment([at(s[0]), at(s[1])], Stroke::new(2.5, Color32::from_black_alpha(70)));
                    painter.line_segment([at(s[0]), at(s[1])], Stroke::new(1.0, color.gamma_multiply(0.85)));
                }
            }
        }
        let hl_key = extras.highlight_label.as_deref().map(rvox_measure::label_key).filter(|k| !k.is_empty());
        for m in input.measurements.on_slice(input.slice) {
            let color = crate::labels::measurement_color(input.measurements, m, kind_color(m.kind));
            let in_group = hl_key.as_deref().is_some_and(|k| !m.label.is_empty() && rvox_measure::label_key(&m.label) == k);
            self.paint_measurement(&painter, m, input.selected == Some(m.id) || in_group, color, &sc);
        }
        if let Some(prev) = input.wand_preview {
            for path in prev {
                let pts: Vec<Pos2> = path.iter().map(|p| sc(*p)).collect();
                stroke_path(&painter, pts, true, Color32::from_rgb(255, 110, 214), 1.5);
            }
        }
        self.paint_draft(&painter, &sc, hover_slice.map(|p| SlicePoint::new(p[0], p[1])), pw, ph);

        // Corner labels.
        let text = crate::logic::slice_tag(plane_name(input.slice.axis), input.slice.index, input.slice_count);
        tag(&painter, rect.min + vec2(6.0, 6.0), Align2::LEFT_TOP, &text, extras.accent.unwrap_or(Color32::WHITE));
        if let Some(a) = extras.accent {
            painter.rect_stroke(rect, 0.0, Stroke::new(1.5, a.gamma_multiply(0.55)), egui::StrokeKind::Inside);
        }
        let pmin = if pw.is_finite() && ph.is_finite() && pw > 0.0 && ph > 0.0 { pw.min(ph) } else { 1.0 };
        let um_per_px = pmin / xf.zoom as f64;
        if let Some((len_um, label)) = scale_bar(um_per_px, 120.0) {
            let len_px = (len_um / um_per_px) as f32;
            let y = rect.max.y - 22.0;
            let x0 = rect.min.x + 10.0;
            let pts = vec![pos2(x0, y - 4.0), pos2(x0, y), pos2(x0 + len_px, y), pos2(x0 + len_px, y - 4.0)];
            stroke_path(&painter, pts, false, Color32::WHITE, 2.0);
            tag(&painter, pos2(x0, y + 3.0), Align2::LEFT_TOP, &label, Color32::WHITE);
        }
        if let Some(f) = wipe {
            paint_wipe(&painter, rect, f, on_handle);
        }
        if let Some(note) = paint.note {
            // Under the name of the slice.
            tag(&painter, rect.min + vec2(6.0, 28.0), Align2::LEFT_TOP, note, Color32::WHITE);
        }
        // The brush outline, on top of everything: where the next dab goes. Not on the
        // handle of the wipe line, where a press moves the line.
        if let Some(b) = brush.filter(|_| !on_handle) {
            let at = self.stroke.or_else(|| hover_slice.filter(|_| hovered).map(|p| clamp_brush_point(p, img)));
            if let Some(at) = at {
                let pts = brush_outline(&xf, at, b.radius).into_iter().map(|q| pos2(origin.x + q[0], origin.y + q[1])).collect();
                stroke_path(&painter, pts, true, if b.erase { ERASER_COLOR } else { BRUSH_COLOR }, 1.2);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.wipe_drag = false;
        }
        out
    }

    /// Take the drag of the wipe line. Gives the place of the line for this frame (`None`:
    /// no line) and whether the pointer is on its handle.
    #[allow(clippy::too_many_arguments)]
    fn wipe_input(&mut self, ui: &mut Ui, resp: &egui::Response, rect: Rect, slice: SliceRef, wipe: Option<f32>, hand: bool, out: &mut SliceViewOutput) -> (Option<f32>, bool) {
        let Some(mut f) = wipe.map(wipe_fraction_ok) else {
            self.wipe_drag = false;
            return (None, false);
        };
        let (_, centre) = wipe_geometry(rect, f);
        // A widget of its own for the tooltip. It senses the pointer only: the presses are
        // read from the events below, like those of the brush.
        let area = Rect::from_center_size(centre, Vec2::splat(2.0 * WIPE_GRAB_RADIUS));
        let handle = ui.interact(area, resp.id.with("wipe"), Sense::hover());
        let ours = !hand && (handle.hovered() || resp.hovered() || resp.is_pointer_button_down_on() || resp.clicked());
        let (events, pointer) = ui.input(|i| (i.events.clone(), i.pointer.latest_pos()));
        for e in &events {
            if let Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } = *e
                && ours
                && self.stroke.is_none()
                && pos.distance(centre) <= WIPE_GRAB_RADIUS
            {
                self.wipe_drag = true;
            }
        }
        if self.wipe_drag
            && let Some(p) = pointer
        {
            f = wipe_fraction_at(rect, p.x);
            out.wipe = Some(f);
        }
        let now = wipe_geometry(rect, f).1;
        let over = ours && pointer.is_some_and(|p| p.distance(now) <= WIPE_GRAB_RADIUS);
        rvox_ui_help::tip(handle, "train.wipe.handle");
        // The handle of each plane under a name of its own, for the tour scripts.
        rvox_ui_help::record_rect(ui.ctx(), &format!("wipe.handle.{}", plane_name(slice.axis).to_ascii_lowercase()), area);
        (Some(f), over)
    }

    /// Turn this frame's pointer events into brush events. The events are read one by one,
    /// so no point of a fast movement is lost and a quick click is not missed.
    #[allow(clippy::too_many_arguments)]
    fn brush_input(&mut self, ui: &Ui, resp: &egui::Response, rect: Rect, xf: &Xform, img: [u32; 2], brush: Brush, handle: Option<Pos2>, out: &mut SliceViewOutput) {
        let slice_of = |p: Pos2| xf.to_slice(p.x - rect.min.x, p.y - rect.min.y);
        // The press is ours: nothing lies over the view there.
        let ours = resp.hovered() || resp.is_pointer_button_down_on() || resp.clicked();
        let (events, down) = ui.input(|i| (i.events.clone(), i.pointer.primary_down()));
        for e in &events {
            match *e {
                Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } => {
                    self.end_stroke(out); // a release that never arrived
                    let p = slice_of(pos);
                    let on_image = p[0] >= 0.0 && p[1] >= 0.0 && p[0] <= img[0] as f32 && p[1] <= img[1] as f32;
                    let on_wipe = handle.is_some_and(|c| pos.distance(c) <= WIPE_GRAB_RADIUS);
                    if ours && rect.contains(pos) && on_image && !on_wipe {
                        let p = clamp_brush_point(p, img);
                        self.stroke = Some(p);
                        out.brush_events.push(BrushEvent::Begin(p));
                    }
                }
                Event::PointerMoved(pos) if self.stroke.is_some() => {
                    self.extend_stroke(clamp_brush_point(slice_of(pos), img), brush.radius, out);
                }
                Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } if self.stroke.is_some() => {
                    self.extend_stroke(clamp_brush_point(slice_of(pos), img), brush.radius, out);
                    self.end_stroke(out);
                }
                Event::WindowFocused(false) => self.end_stroke(out),
                _ => {}
            }
        }
        if !down {
            self.end_stroke(out);
        }
    }

    fn paint_measurement(&self, painter: &Painter, m: &Measurement, selected: bool, color: Color32, sc: &dyn Fn(SlicePoint) -> Pos2) {
        for path in &m.paths {
            let pts: Vec<Pos2> = path.iter().map(|p| sc(*p)).collect();
            if selected {
                let halo = Stroke::new(6.0, Color32::WHITE);
                painter.add(if m.closed { Shape::closed_line(pts.clone(), halo) } else { Shape::line(pts.clone(), halo) });
            }
            stroke_path(painter, pts, m.closed, color, if selected { 3.0 } else { 1.8 });
        }
        if let Some(a) = label_anchor(m) {
            tag(painter, sc(a) + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, &crate::logic::overlay_text(m.id, &m.label), color);
        }
    }

    fn paint_draft(&self, painter: &Painter, sc: &dyn Fn(SlicePoint) -> Pos2, cursor: Option<SlicePoint>, pw: f64, ph: f64) {
        match &self.draft {
            DraftShape::None => {}
            DraftShape::Line { a, b } => {
                stroke_path(painter, vec![sc(*a), sc(*b)], false, DRAFT_COLOR, 1.8);
                let len = path_length_um(&[*a, *b], pw, ph, false);
                tag(painter, sc(*b) + vec2(8.0, 8.0), Align2::LEFT_TOP, &format_length_um(len), DRAFT_COLOR);
            }
            DraftShape::Freehand(pts) => {
                let s: Vec<Pos2> = pts.iter().map(|p| sc(*p)).collect();
                stroke_path(painter, s, false, DRAFT_COLOR, 1.8);
                if let Some(l) = pts.last() {
                    tag(painter, sc(*l) + vec2(8.0, 8.0), Align2::LEFT_TOP, &format_length_um(path_length_um(pts, pw, ph, false)), DRAFT_COLOR);
                }
            }
            DraftShape::Polygon(pts) => {
                let mut s: Vec<Pos2> = pts.iter().map(|p| sc(*p)).collect();
                let mut all = pts.clone();
                if let Some(c) = cursor {
                    s.push(sc(c));
                    all.push(c);
                }
                stroke_path(painter, s.clone(), false, DRAFT_COLOR, 1.8);
                if let (Some(first), Some(last)) = (s.first(), s.last()) {
                    if s.len() >= 3 {
                        painter.line_segment([*last, *first], Stroke::new(1.0, DRAFT_COLOR.gamma_multiply(0.5)));
                    }
                    painter.circle_stroke(*first, 4.0, Stroke::new(1.5, Color32::WHITE));
                }
                tag(painter, s.last().copied().unwrap_or(Pos2::ZERO) + vec2(8.0, 8.0), Align2::LEFT_TOP, &format_length_um(path_length_um(&all, pw, ph, false)), DRAFT_COLOR);
            }
        }
    }
}

/// The class chosen with a number key this frame (the last one wins). Keys with Ctrl, Alt
/// or Command are shortcuts of the program, not class keys.
fn class_key(events: &[Event]) -> Option<u8> {
    const KEYS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    events.iter().rev().find_map(|e| match e {
        Event::Key { key, pressed: true, repeat: false, modifiers, .. } if !(modifiers.ctrl || modifiers.alt || modifiers.command) => {
            KEYS.iter().position(|k| k == key).map(|n| n as u8 + 1)
        }
        _ => None,
    })
}

/// A polyline with a dark outline so it reads on bright and dark image areas.
fn stroke_path(painter: &Painter, pts: Vec<Pos2>, closed: bool, color: Color32, width: f32) {
    if pts.iter().any(|p| !p.is_finite()) {
        return;
    }
    match pts.len() {
        0 => {}
        1 => {
            painter.circle_filled(pts[0], width + 1.5, Color32::from_black_alpha(200));
            painter.circle_filled(pts[0], width, color);
        }
        _ => {
            let make = |st: Stroke, pts: Vec<Pos2>| if closed { Shape::closed_line(pts, st) } else { Shape::line(pts, st) };
            painter.add(make(Stroke::new(width + 2.5, Color32::from_black_alpha(190)), pts.clone()));
            painter.add(make(Stroke::new(width, color), pts));
        }
    }
}

/// Small text with a translucent dark background.
fn tag(painter: &Painter, pos: Pos2, anchor: Align2, text: &str, color: Color32) {
    if !pos.is_finite() {
        return;
    }
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(12.5), color);
    let r = anchor.anchor_size(pos, galley.size());
    painter.rect_filled(r.expand(2.0), 2.0, Color32::from_black_alpha(150));
    painter.galley(r.min, galley, color);
}
