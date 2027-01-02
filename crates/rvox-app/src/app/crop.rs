//! The section "Crop region" of the 3D view: mark a part of the volume with a box, a cylinder or
//! a freeform outline, look at it alone, and save it as a scan of its own.
//!
//! * `croplist.rs` - the list of regions, selection and undo (no window).
//! * `crophandles.rs` - picking and dragging of the handles (no window).
//! * `crop/paint.rs` - the drawing in the 3-D view.
//! * `crop/save.rs` - the files (no window).
//! * this file - the state of the screen and the hooks of `app.rs`.
//!
//! `RVOX_CROP_EXPORT=<folder>`: save into this folder without the folder dialog of the system (for
//! tours; a normal start does not need it).

mod paint;
mod save;
pub(super) use save::free_memory;

use super::{RvoxApp, analysis, v2};
use crate::crophandles::{self, Drag, Handle, View, align_to_view, region_from_outline, shortest_edge};
use crate::croplist::{CropLook, clip_um, fit, new_region};
use crate::sections;
use egui::{Key, PointerButton, RichText, Ui};
use glam::Vec2;
use rvox_core::glam::DVec3;
use rvox_core::{CancelToken, CropRegion, CropShape, Decimation, Volume};
use rvox_proc::CutVoxels;
use rvox_render::{CropView, crop_mask};
use rvox_ui_analysis::size_text;
use rvox_ui_help::{record_rect, tip};
use save::{FullSource, Report, SaveSpec, Saved, plan, plan_bytes};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Opacity that is left outside of the region with "Dim outside".
const DIM: f32 = 0.12;

/// What the save window is open for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Selected,
    All,
}

struct Job {
    rx: Receiver<(Vec<Saved>, rvox_core::Result<()>)>,
    cancel: CancelToken,
    report: Report,
    thread: Option<JoinHandle<()>>,
    regions: usize,
    started: Instant,
}

/// An outline that the user draws.
struct Drawing {
    points: Vec<Vec2>,
    /// Draw the outline of the selected region again.
    again: bool,
}

#[derive(Default)]
pub(super) struct Screen {
    drawing: Option<Drawing>,
    drag: Option<Drag>,
    hover: Option<Handle>,
    /// Lengths in micrometres in place of voxels.
    in_um: bool,
    /// What the renderer has now.
    sent: Option<CropView>,
    /// The points of the outline whose mask the renderer has.
    mask: Option<Vec<[f64; 2]>>,
    window: Option<Which>,
    voxels: CutVoxels,
    full: bool,
    folder: Option<(Which, Receiver<Option<PathBuf>>)>,
    job: Option<Job>,
    done: Vec<Saved>,
}

/// The user draws an outline: the left button belongs to it.
pub(super) fn is_drawing(app: &RvoxApp) -> bool {
    app.crop.drawing.is_some()
}

pub(super) fn is_saving(app: &RvoxApp) -> bool {
    app.crop.job.is_some() || app.crop.folder.is_some()
}

/// Stop the outline that is being drawn; no region changes.
pub(super) fn stop_drawing(app: &mut RvoxApp) {
    app.crop.drawing = None;
}

fn repaint_soon(ctx: &egui::Context) {
    ctx.request_repaint_after(Duration::from_millis(100));
}

/// Once per frame, before anything is drawn.
pub(super) fn poll(app: &mut RvoxApp, ctx: &egui::Context) {
    if let Some((which, rx)) = &app.crop.folder {
        let which = *which;
        match rx.try_recv() {
            Ok(folder) => {
                app.crop.folder = None;
                if let Some(folder) = folder {
                    start(app, ctx, which, folder);
                }
            }
            Err(TryRecvError::Empty) => repaint_soon(ctx),
            Err(TryRecvError::Disconnected) => app.crop.folder = None,
        }
    }
    let Some(job) = &app.crop.job else { return };
    repaint_soon(ctx);
    let (saved, end) = match job.rx.try_recv() {
        Ok(r) => r,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => (Vec::new(), Err(rvox_core::Error::other("the work stopped with an internal error"))),
    };
    let (asked, seconds) = (job.regions, job.started.elapsed().as_secs_f32());
    app.crop.job = None;
    let bytes: u64 = saved.iter().map(|s| s.bytes).sum();
    log::info!("{} of {asked} substacks saved, {bytes} bytes, {seconds:.1} s", saved.len());
    let some = if saved.is_empty() { String::new() } else { format!(" {} of {asked} substacks are complete and stay.", saved.len()) };
    match end {
        Ok(()) => {
            let first = saved.first().map(|s| s.folder.display().to_string()).unwrap_or_default();
            app.state.info(if asked == 1 { format!("Substack saved to {first} ({}).", bytes_text(bytes)) } else { format!("{asked} substacks saved ({}).", bytes_text(bytes)) });
        }
        Err(rvox_core::Error::Cancelled) => app.state.info(format!("Save stopped. Its unfinished folder was deleted.{some}")),
        Err(e) => app.state.error(format!("The substack was not saved: {e}.{some}")),
    }
    app.crop.done = saved;
}

/// Tell the renderer which part of the volume to show, before the picture is made.
pub(super) fn sync_view(app: &mut RvoxApp) {
    let (Some(gpu), Some(volume)) = (app.gpu.as_mut(), &app.state.volume) else { return };
    let crops = &app.state.crops;
    let outside = match crops.look {
        CropLook::All => None,
        CropLook::Dim => Some(DIM),
        CropLook::Inside => Some(0.0),
    };
    let region = crops.selected().zip(outside);
    let want = region.map(|(r, outside)| CropView::new(r, volume.physical_size_um(), outside));
    let outline = region.and_then(|(r, _)| if let CropShape::Freeform(o) = &r.shape { Some((r, &o.points)) } else { None });
    // The mask changes only with the points: not when the region moves, turns or grows.
    let new_mask = outline.filter(|(_, points)| app.crop.mask.as_ref() != Some(points));
    if want == app.crop.sent && new_mask.is_none() {
        return;
    }
    if let Some((r, points)) = new_mask
        && let Some(mask) = crop_mask(r)
    {
        if let Err(e) = gpu.renderer.set_crop_mask(&gpu.rs.device, &gpu.rs.queue, &mask) {
            log::warn!("the outline cannot be shown: {e}");
        }
        app.crop.mask = Some(points.clone());
    }
    gpu.renderer.set_crop(want);
    app.crop.sent = want;
    app.state.invalidate_render();
}

/// Mouse input of the 3-D view. True when the crop tools used the left button.
pub(super) fn viewport_input(app: &mut RvoxApp, resp: &egui::Response, rect: egui::Rect, vp: Vec2) -> bool {
    app.crop.hover = None;
    let Some(volume) = &app.state.volume else {
        (app.crop.drawing, app.crop.drag) = (None, None);
        return false;
    };
    let ctx = resp.ctx.clone();
    let view = View::new(&app.state.camera, vp, volume);
    let (down, pressed, origin, mods, l, esc) = ctx.input(|i| {
        let p = &i.pointer;
        (p.primary_down(), p.primary_pressed(), p.press_origin(), i.modifiers, i.key_down(Key::L), i.key_pressed(Key::Escape))
    });
    let local = |p: egui::Pos2| v2(p - rect.min);
    let on_view = resp.is_pointer_button_down_on() && down;

    if let Some(d) = &mut app.crop.drawing {
        if esc {
            app.crop.drawing = None;
            return false;
        }
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if on_view {
            if let Some(p) = resp.interact_pointer_pos().map(local) {
                if d.points.is_empty()
                    && let Some(o) = origin
                {
                    d.points.push(local(o));
                }
                if d.points.last().is_none_or(|q| q.distance(p) >= 1.0) {
                    d.points.push(p);
                }
            }
            return true;
        }
        if !d.points.is_empty() {
            finish_outline(app, vp);
            return true;
        }
        return resp.clicked_by(PointerButton::Primary);
    }

    if let Some(mut drag) = app.crop.drag.take() {
        if !down {
            app.state.crops.end_field();
            return true;
        }
        if let Some(p) = resp.interact_pointer_pos() {
            let region = drag.update(&view, local(p), mods.ctrl);
            change(app, "handle", region);
        }
        app.crop.hover = Some(drag.handle);
        app.crop.drag = Some(drag);
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        return true;
    }

    // Shift cuts, L moves the light, Alt turns the view while a pick tool is on.
    let free = app.state.crops.show && !mods.shift && !mods.alt && !(l && !ctx.egui_wants_keyboard_input());
    let Some(region) = app.state.crops.selected().filter(|_| free) else { return false };
    if pressed && on_view {
        if let Some(p) = origin.or(resp.interact_pointer_pos()) {
            app.crop.drag = Drag::begin(region, &view, local(p), app.state.crops.circular && is_round(region));
        }
        app.crop.hover = app.crop.drag.as_ref().map(|d| d.handle);
        return app.crop.drag.is_some();
    }
    if !down
        && resp.hovered()
        && let Some(p) = resp.hover_pos()
    {
        app.crop.hover = crophandles::pick(region, &view, local(p));
        if app.crop.hover.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
    // The click that ends on a handle belongs to the handle.
    app.crop.hover.is_some() && (resp.clicked() || resp.double_clicked())
}

fn is_round(r: &CropRegion) -> bool {
    r.shape == CropShape::Cylinder && (r.size_um[0] - r.size_um[1]).abs() < 1e-6 * r.size_um[0]
}

/// Change the selected region. The picture is drawn at the draft quality while it follows.
fn change(app: &mut RvoxApp, field: &'static str, region: CropRegion) {
    app.state.crops.change(field, region);
    if app.state.crops.look != CropLook::All {
        app.state.touch_interaction(Instant::now());
    }
}

fn finish_outline(app: &mut RvoxApp, vp: Vec2) {
    let (Some(d), Some(volume)) = (app.crop.drawing.take(), app.state.volume.clone()) else { return };
    let view = View::new(&app.state.camera, vp, &volume);
    let (lo, hi) = clip_um(&app.state.render.clip_box, &volume);
    let old = app.state.crops.selected().filter(|r| d.again && matches!(r.shape, CropShape::Freeform(_)));
    let name = old.map_or_else(|| app.state.crops.next_name(), |r| r.name.clone());
    let through = if app.state.render.clip_box.is_full() { "volume" } else { "clip box" };
    match region_from_outline(&name, &view, &d.points, lo, hi) {
        Some(r) => {
            if old.is_some() {
                change(app, "outline", r);
                app.state.crops.end_field();
            } else {
                app.state.crops.add(r);
            }
            app.state.info(format!(
                "The region goes through the whole {through} along the view. To shorten it, use \"Near, far limit\" or drag the square handles at its ends."
            ));
        }
        None => app.state.warn("The outline is too small. Draw a closed line around the part."),
    }
}

/// Draw the regions over the 3-D picture.
pub(super) fn paint_viewport(app: &RvoxApp, painter: &egui::Painter, rect: egui::Rect, vp: Vec2) {
    let Some(volume) = &app.state.volume else { return };
    let view = View::new(&app.state.camera, vp, volume);
    let vpm = app.state.camera.view_proj(vp.x / vp.y);
    let crops = &app.state.crops;
    // The handles are not in the way while an outline is drawn.
    if crops.show && app.crop.drawing.is_none() {
        for (i, r) in crops.regions().iter().enumerate() {
            if crops.selected_index() != Some(i) {
                paint::other(painter, rect, vpm, &view, r);
            }
        }
        if let Some(r) = crops.selected() {
            let drag = app.crop.drag.as_ref();
            for (h, place) in paint::selected(painter, rect, vpm, &view, r, app.crop.hover, drag) {
                if rect.contains(place.center()) {
                    record_rect(painter.ctx(), &format!("crop.handle.{}", h.id()), place);
                }
            }
            if let Some(d) = drag {
                let ctrl = painter.ctx().input(|i| i.modifiers.ctrl);
                paint::note(painter, rect, &drag_text(d, r, volume, app.crop.in_um, ctrl));
            }
        }
    }
    if let Some(d) = &app.crop.drawing {
        paint::outline(painter, rect, &d.points);
        if d.points.is_empty() {
            paint::note(painter, rect, "Drag a line around the part that you want. Esc stops.");
        }
    }
}

/// What the handle does now, in numbers.
fn drag_text(d: &Drag, r: &CropRegion, volume: &Volume, in_um: bool, ctrl: bool) -> String {
    let (unit, one) = unit(volume, in_um);
    let show = |um: f64| format!("{:.0}", um / one);
    match d.handle {
        Handle::Move => format!("Centre {} / {} / {} {unit}", show(r.centre_um[0]), show(r.centre_um[1]), show(r.centre_um[2])),
        Handle::Side { .. } if ctrl => format!("Centre {} / {} / {} {unit}", show(r.centre_um[0]), show(r.centre_um[1]), show(r.centre_um[2])),
        Handle::Side { axis, .. } => format!("{} {} {unit}", size_names(&r.shape)[axis], show(r.size_um[axis])),
        Handle::Turn(axis) => format!("Turn {:+.1}\u{b0} about the {} axis of the region", d.degrees(ctrl), ["X", "Y", "Z"][axis]),
    }
}

fn size_names(shape: &CropShape) -> [&'static str; 3] {
    match shape {
        CropShape::Box => ["Size X", "Size Y", "Size Z"],
        CropShape::Cylinder => ["Diameter X", "Diameter Y", "Length"],
        CropShape::Freeform(_) => ["Width", "Height", "Depth"],
    }
}

/// The unit of the fields: its name and its length in micrometres.
fn unit(volume: &Volume, in_um: bool) -> (&'static str, f64) {
    let s = volume.spacing_um();
    if in_um { ("\u{b5}m", 1.0) } else { ("voxels", s[0].min(s[1]).min(s[2])) }
}

/// "480 KB", "12 MB", "1.4 GB".
fn bytes_text(bytes: u64) -> String {
    if bytes < 1_000_000 { format!("{} KB", bytes.div_ceil(1000)) } else { size_text(bytes) }
}

fn size_line(p: &rvox_proc::CutPlan, volume: &Volume) -> String {
    let d = p.dims();
    format!("{} x {} x {} voxels, {}", d.x, d.y, d.z, bytes_text(plan_bytes(p, volume.voxel_type())))
}

/// The section of the side panel.
pub(super) fn section(app: &mut RvoxApp, ui: &mut Ui, force: Option<bool>) {
    sections::section(ui, "Crop region", false, force, |ui| {
        let Some(volume) = app.state.volume.clone() else {
            ui.weak("Open a dataset first.");
            return;
        };
        add_row(app, ui, &volume);
        list(app, ui);
        if app.state.crops.selected().is_some() {
            look(app, ui);
            save_row(app, ui);
            rvox_ui_help::advanced(ui, "crop", |ui| {
                fields(app, ui, &volume);
                buttons(app, ui, &volume);
            });
        } else {
            save_row(app, ui);
        }
        // One drag of a field is one undo step; a name is one step until another field changes.
        if !ui.input(|i| i.pointer.any_down()) && ui.memory(|m| m.focused().is_none()) {
            app.state.crops.end_field();
        }
    });
}

fn add_row(app: &mut RvoxApp, ui: &mut Ui, volume: &Volume) {
    ui.horizontal_wrapped(|ui| {
        tip(ui.label("Add"), "crop.add");
        for (text, topic, shape) in [("Box", "crop.add.box", CropShape::Box), ("Cylinder", "crop.add.cylinder", CropShape::Cylinder)] {
            if tip(ui.button(text), topic).clicked() {
                let r = new_region(app.state.crops.next_name(), shape, volume, &app.state.render.clip_box);
                app.state.crops.add(r);
                app.state.crops.circular = true;
                app.crop.drawing = None;
            }
        }
        let on = app.crop.drawing.as_ref().is_some_and(|d| !d.again);
        if tip(ui.selectable_label(on, "Freeform"), "crop.add.freeform").clicked() {
            app.crop.drawing = (!on).then_some(Drawing { points: Vec::new(), again: false });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tip(ui.add_enabled(app.state.crops.can_undo(), egui::Button::new("Undo")), "crop.undo").clicked() {
                app.state.crops.undo();
            }
        });
    });
    if app.crop.drawing.is_some() {
        ui.label(RichText::new("Drag a line around the part in the 3D view.").strong());
    } else if app.state.crops.regions().is_empty() {
        ui.weak("A crop region marks a part of the volume. You can save this part as a scan of its own.");
    }
}

fn list(app: &mut RvoxApp, ui: &mut Ui) {
    if app.state.crops.regions().is_empty() {
        return;
    }
    let mut chosen = None;
    let r = egui::ScrollArea::vertical().id_salt("crop_list").max_height(120.0).auto_shrink([false, true]).show(ui, |ui| {
        for (i, r) in app.state.crops.regions().iter().enumerate() {
            let text = RichText::new(format!("{}   ({})", r.name, r.shape.name()));
            if ui.selectable_label(app.state.crops.selected_index() == Some(i), text).clicked() {
                chosen = Some(i);
            }
        }
    });
    let shown = egui::Rect::from_min_size(r.inner_rect.min, egui::vec2(r.inner_rect.width(), r.content_size.y.min(r.inner_rect.height())));
    record_rect(ui.ctx(), "crop.list", shown);
    if let Some(i) = chosen {
        app.state.crops.select(i);
        app.crop.drawing = None;
    }
    let Some(mut r) = app.state.crops.selected().cloned() else { return };
    let mut remove = false;
    ui.horizontal(|ui| {
        tip(ui.label("Name"), "crop.name");
        let width = (ui.available_width() - 72.0).max(80.0);
        if tip(ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(width).char_limit(60)), "crop.name").changed() {
            app.state.crops.change("name", r);
        }
        remove = tip(ui.button("Remove"), "crop.remove").clicked();
    });
    if remove {
        app.state.crops.remove_selected();
    }
}

/// Three number fields in a row. True when one changed.
fn triple(ui: &mut Ui, name: &str, topic: &str, values: &mut [f64], names: &[&str], field: impl Fn(egui::DragValue<'_>) -> egui::DragValue<'_>) -> bool {
    let mut changed = false;
    tip(ui.label(name), topic);
    ui.horizontal(|ui| {
        for (v, n) in values.iter_mut().zip(names) {
            // A typed number counts when the field is left, not after each sign.
            let r = tip(ui.add_sized([66.0, 18.0], field(egui::DragValue::new(v)).update_while_editing(false)), topic);
            record_rect(ui.ctx(), &format!("{topic}.{n}"), r.rect);
            changed |= r.changed();
        }
    });
    ui.end_row();
    changed
}

fn fields(app: &mut RvoxApp, ui: &mut Ui, volume: &Volume) {
    let Some(mut r) = app.state.crops.selected().cloned() else { return };
    let voxel = DVec3::from(volume.spacing_um());
    let (shortest, size) = (shortest_edge(voxel), DVec3::from(volume.physical_size_um()));
    ui.horizontal(|ui| {
        tip(ui.label("Lengths in"), "crop.unit");
        tip(ui.radio_value(&mut app.crop.in_um, false, "voxels"), "crop.unit");
        tip(ui.radio_value(&mut app.crop.in_um, true, "\u{b5}m"), "crop.unit");
    });
    let (_, one) = unit(volume, app.crop.in_um);
    let (step, longest) = (if app.crop.in_um { voxel.min_element() } else { 0.5 }, 4.0 * size.max_element() / one);
    let mut changed: Option<&'static str> = None;
    egui::Grid::new("crop_fields").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        let mut c = r.centre_um.map(|v| v / one);
        if triple(ui, "Centre X, Y, Z", "crop.centre", &mut c, &crophandles::AXES, |d| d.speed(step).max_decimals(1)) {
            r.centre_um = DVec3::from(c.map(|v| v * one)).clamp(DVec3::ZERO, size).into();
            changed = Some("centre");
        }
        match &r.shape {
            CropShape::Freeform(_) => {
                let mut s = [r.size_um[0] / one, r.size_um[1] / one];
                if triple(ui, "Width, height", "crop.size", &mut s, &["x", "y"], |d| d.speed(step).max_decimals(1).range(shortest / one..=longest)) {
                    r.size_um[0] = s[0] * one;
                    r.size_um[1] = s[1] * one;
                    changed = Some("size");
                }
                // Measured from the middle of the volume, away from the viewer who drew it.
                let zero = (r.centre() - size * 0.5).dot(r.axes().z_axis);
                let mut ends = [zero - r.half().z, zero + r.half().z].map(|v| v / one);
                if triple(ui, "Near, far limit", "crop.depth", &mut ends, &["near", "far"], |d| d.speed(step).max_decimals(1).range(-longest..=longest)) {
                    let near = ends[0] * one - zero;
                    r.set_ends(near, (ends[1] * one - zero).max(near + shortest));
                    changed = Some("depth");
                }
            }
            shape => {
                let circular = *shape == CropShape::Cylinder && is_round(&r) && app.state.crops.circular;
                let mut s = r.size_um.map(|v| v / one);
                let name = if *shape == CropShape::Box { "Size X, Y, Z" } else { "Diameters, length" };
                if triple(ui, name, "crop.size", &mut s, &crophandles::AXES, |d| d.speed(step).max_decimals(1).range(shortest / one..=longest)) {
                    let s = s.map(|v| v * one);
                    let old = r.size_um;
                    r.size_um = s;
                    if circular {
                        let d = if s[0] != old[0] { s[0] } else { s[1] };
                        (r.size_um[0], r.size_um[1]) = (d, d);
                    }
                    changed = Some("size");
                }
            }
        }
        if triple(ui, "Turn X, Y, Z", "crop.angles", &mut r.angles_deg, &crophandles::AXES, |d| d.speed(0.5).max_decimals(2).suffix("\u{b0}").range(-180.0..=180.0)) {
            changed = Some("angles");
        }
    });
    if r.shape == CropShape::Cylinder {
        let mut circular = app.state.crops.circular && is_round(&r);
        if tip(ui.checkbox(&mut circular, "Circular"), "crop.circular").changed() {
            app.state.crops.circular = circular;
            if circular {
                r.size_um[1] = r.size_um[0];
                changed = Some("circular");
            }
        }
    }
    if let Some(field) = changed {
        change(app, field, r.clone());
    }
    let full = full_source(app);
    let text = match plan(&r, volume, None, CutVoxels::Turned) {
        Ok(p) => match full.as_ref().and_then(|f| plan(&r, volume, Some(f), CutVoxels::Turned).ok()) {
            // Reduced volume: both sizes in one short line.
            Some(f) => format!(
                "Substack: {} loaded, {} at full resolution.",
                bytes_text(plan_bytes(&p, volume.voxel_type())),
                bytes_text(plan_bytes(&f, volume.voxel_type()))
            ),
            None => format!("Substack: {}.", size_line(&p, volume)),
        },
        Err(e) => e.to_string(),
    };
    ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
}

fn buttons(app: &mut RvoxApp, ui: &mut Ui, volume: &Volume) {
    let Some(r) = app.state.crops.selected().cloned() else { return };
    let voxel = DVec3::from(volume.spacing_um());
    let circular = app.state.crops.circular;
    let mut new: Option<CropRegion> = None;
    let fit_to = |lo, hi| {
        let mut n = r.clone();
        fit(&mut n, lo, hi, voxel, circular);
        Some(n)
    };
    ui.horizontal_wrapped(|ui| {
        if tip(ui.button("Fit to volume"), "crop.fit-volume").clicked() {
            new = fit_to(DVec3::ZERO, volume.physical_size_um().into());
        }
        let clipped = !app.state.render.clip_box.is_full();
        if tip(ui.add_enabled(clipped, egui::Button::new("Fit to clip box")), "crop.fit-clip").clicked() {
            let (lo, hi) = clip_um(&app.state.render.clip_box, volume);
            new = fit_to(lo, hi);
        }
        if tip(ui.button("Align to view"), "crop.align-view").clicked() {
            let mut n = r.clone();
            let (w, h) = app.viewport_px;
            align_to_view(&mut n, &View::new(&app.state.camera, Vec2::new(w.max(1) as f32, h.max(1) as f32), volume));
            new = Some(n);
        }
        if tip(ui.add_enabled(r.angles_deg != [0.0; 3], egui::Button::new("Reset turn")), "crop.reset-turn").clicked() {
            new = Some(CropRegion { angles_deg: [0.0; 3], ..r.clone() });
        }
        if matches!(r.shape, CropShape::Freeform(_)) {
            let on = app.crop.drawing.as_ref().is_some_and(|d| d.again);
            if tip(ui.selectable_label(on, "Draw again"), "crop.redraw").clicked() {
                app.crop.drawing = (!on).then_some(Drawing { points: Vec::new(), again: true });
            }
        }
    });
    if let Some(n) = new {
        app.state.crops.end_field();
        change(app, "button", n);
        app.state.crops.end_field();
    }
}

fn look(app: &mut RvoxApp, ui: &mut Ui) {
    tip(ui.checkbox(&mut app.state.crops.show, "Show regions and handles"), "crop.show");
    ui.horizontal_wrapped(|ui| {
        tip(ui.label("Voxels"), "crop.look");
        for (look, text, id) in [(CropLook::All, "All", "all"), (CropLook::Dim, "Dim outside", "dim"), (CropLook::Inside, "Only inside", "inside")] {
            let r = tip(ui.radio_value(&mut app.state.crops.look, look, text), "crop.look");
            record_rect(ui.ctx(), &format!("crop.look.{id}"), r.rect);
        }
    });
}

/// Why a substack cannot be saved now.
fn why_not(app: &RvoxApp) -> Option<&'static str> {
    if app.state.crops.regions().is_empty() {
        Some("Add a region first.")
    } else if app.state.preview_only || app.state.volume.is_none() {
        Some("Wait until the scan has loaded completely.")
    } else if app.crop.job.is_some() || app.crop.folder.is_some() {
        Some("Wait until the other save has ended.")
    } else {
        None
    }
}

fn save_row(app: &mut RvoxApp, ui: &mut Ui) {
    if let Some(job) = &app.crop.job {
        let (read, cut) = (&job.report.read, &job.report.cut);
        // The files of the next part are read while the bar of the substacks stands still.
        let reading = read.total() > 0 && read.done() < read.total();
        let (text, share) = if reading { ("Reading the slice files", read.fraction()) } else { ("Writing the substack", cut.fraction()) };
        ui.label(text);
        ui.horizontal(|ui| {
            let r = ui.add(egui::ProgressBar::new(share).desired_width((ui.available_width() - 70.0).max(60.0)).show_percentage());
            record_rect(ui.ctx(), "crop.progress", r.rect);
            if tip(ui.button("Cancel"), "crop.cancel").clicked() {
                job.cancel.cancel();
            }
        });
        return;
    }
    if app.state.crops.regions().is_empty() {
        return;
    }
    let why = why_not(app);
    ui.horizontal_wrapped(|ui| {
        for (text, topic, which) in [("Save substack...", "crop.save", Which::Selected), ("Save all...", "crop.save-all", Which::All)] {
            if tip(ui.add_enabled(why.is_none(), egui::Button::new(text)), topic).clicked() {
                app.crop.window = Some(which);
                // A reduced volume: the start choice is the full resolution of the files.
                app.crop.full = true;
            }
        }
    });
    if let Some(why) = why {
        ui.weak(why);
    }
}

/// The regions that a save writes.
fn regions_of(app: &RvoxApp, which: Which) -> Vec<CropRegion> {
    match which {
        Which::Selected => app.state.crops.selected().cloned().into_iter().collect(),
        Which::All => app.state.crops.regions().to_vec(),
    }
}

/// The choice of the voxels is offered, and counts, only when a region needs interpolation.
fn voxels_for(regions: &[CropRegion], choice: CutVoxels) -> CutVoxels {
    if regions.iter().any(|r| r.permutation().is_none()) { choice } else { CutVoxels::Turned }
}

/// The files at full resolution, when the volume was loaded reduced and they can be used.
fn full_source(app: &RvoxApp) -> Option<FullSource> {
    let stack = app.state.load_info.as_ref().and_then(|i| i.stack.as_deref());
    FullSource::of(app.state.volume.as_ref()?, stack)
}

/// "half the resolution", for a decimation step.
pub(in crate::app) fn share_text(step: u32) -> String {
    match step {
        2 => "half the resolution".into(),
        3 => "a third of the resolution".into(),
        4 => "a quarter of the resolution".into(),
        n => format!("1/{n} of the resolution"),
    }
}

/// The save window and the window after a save.
pub(super) fn windows(app: &mut RvoxApp, ctx: &egui::Context) {
    save_window(app, ctx);
    done_window(app, ctx);
}

fn save_window(app: &mut RvoxApp, ctx: &egui::Context) {
    let Some(which) = app.crop.window else { return };
    let regions = regions_of(app, which);
    let Some(volume) = app.state.volume.clone().filter(|_| !regions.is_empty() && why_not(app).is_none()) else {
        app.crop.window = None;
        return;
    };
    let source = full_source(app);
    let step = volume.meta.decimation.max(1);
    let (mut open, mut close, mut go) = (true, false, false);
    let title = if which == Which::All { "Save all substacks" } else { "Save substack" };
    egui::Window::new(title).id(egui::Id::unique("crop_save")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 40.0).clamp(200.0, 470.0));
        let wrap = |ui: &mut Ui, text: String| ui.add(egui::Label::new(text).wrap());
        if step > 1 {
            rvox_ui_help::warn_line(ui, &format!("The loaded volume has {} of the scan.", share_text(step)));
            if source.is_some() {
                for (full, text, id) in [
                    (false, "Use the loaded volume. The substack has this resolution too.", "loaded"),
                    (true, "From the full-resolution files. The program reads them again.", "full"),
                ] {
                    let r = tip(ui.radio_value(&mut app.crop.full, full, text), "crop.window.resolution");
                    record_rect(ui.ctx(), &format!("crop.window.resolution.{id}"), r.rect);
                }
            } else {
                wrap(ui, "The substack has this resolution too.".into());
            }
            ui.separator();
        }
        let full = source.as_ref().filter(|_| app.crop.full);
        let turned = regions.iter().filter(|r| r.permutation().is_none()).count();
        if turned > 0 {
            let who = if regions.len() == 1 { "The region is turned.".into() } else { format!("{turned} of {} regions are turned.", regions.len()) };
            tip(ui.label(who), "crop.window.voxels");
            let a = tip(ui.radio_value(&mut app.crop.voxels, CutVoxels::Turned, "Turn the substack with the region. The voxels are interpolated."), "crop.window.voxels");
            let b = tip(ui.radio_value(&mut app.crop.voxels, CutVoxels::Original, "Keep the original voxels: the smallest upright box around it."), "crop.window.voxels");
            record_rect(ui.ctx(), "crop.window.voxels.turned", a.rect);
            record_rect(ui.ctx(), "crop.window.voxels.original", b.rect);
        } else {
            wrap(ui, "The voxels are copied. Their values do not change.".into());
        }
        if regions.iter().any(|r| r.shape != CropShape::Box) || (turned > 0 && app.crop.voxels == CutVoxels::Original) {
            wrap(ui, "Voxels outside of the shape are 0.".into());
        }
        ui.separator();
        let (mut bytes, mut good) = (0, true);
        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
            for r in &regions {
                let text = match plan(r, &volume, full, voxels_for(&regions, app.crop.voxels)) {
                    Ok(p) => {
                        bytes += plan_bytes(&p, volume.voxel_type());
                        let um = p.spacing_um();
                        let size = if !volume.meta.spacing_known {
                            "voxel size not known".to_string()
                        } else if um.iter().all(|s| (s - um[0]).abs() < 1e-6) {
                            format!("voxel size {:.2} \u{b5}m", um[0])
                        } else {
                            format!("voxel size {:.2} x {:.2} x {:.2} \u{b5}m", um[0], um[1], um[2])
                        };
                        RichText::new(format!("{}: {}, {size}", r.name, size_line(&p, &volume)))
                    }
                    Err(e) => {
                        good = false;
                        RichText::new(format!("{}: {e}", r.name)).color(rvox_ui_help::ERROR)
                    }
                };
                ui.add(egui::Label::new(text).wrap());
            }
        });
        let each = if regions.len() == 1 { "A new folder with the name of the region is made in the folder that you choose.".to_string() } else { format!("Together {}. A new folder for each region is made in the folder that you choose.", bytes_text(bytes)) };
        ui.add(egui::Label::new(RichText::new(each).weak()).wrap());
        ui.separator();
        ui.horizontal(|ui| {
            go = tip(ui.add_enabled(good, egui::Button::new("Choose folder and save...")), "crop.window.start").clicked();
            close = tip(ui.button("Close"), "crop.window.close").clicked();
        });
    });
    if go || close || !open {
        app.crop.window = None;
    }
    if go {
        choose_folder(app, ctx, which);
    }
}

fn choose_folder(app: &mut RvoxApp, ctx: &egui::Context, which: Which) {
    if let Some(folder) = std::env::var_os("RVOX_CROP_EXPORT").filter(|v| !v.is_empty()) {
        start(app, ctx, which, PathBuf::from(folder));
        return;
    }
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let chosen = rfd::FileDialog::new().set_title("Choose a folder for the substacks").pick_folder();
        crate::app::run_log::dialog_path("Folder for the substacks", chosen.as_deref());
        let _ = tx.send(chosen);
        ctx.request_repaint();
    });
    app.crop.folder = Some((which, rx));
}

fn start(app: &mut RvoxApp, ctx: &egui::Context, which: Which, folder: PathBuf) {
    let regions = regions_of(app, which);
    let Some(volume) = app.state.volume.clone().filter(|_| !app.state.preview_only && !regions.is_empty()) else {
        app.state.warn("The scan changed, so nothing was saved.");
        return;
    };
    let full = full_source(app).filter(|_| app.crop.full);
    let count = regions.len();
    let voxels = voxels_for(&regions, app.crop.voxels);
    let spec = SaveSpec { regions, volume, voxels, full, folder };
    let (tx, rx) = channel();
    let (cancel, report) = (CancelToken::new(), Report::default());
    let (stop, progress, ctx) = (cancel.clone(), report.clone(), ctx.clone());
    let thread = std::thread::spawn(move || {
        let job = rvox_session::Job::start(format!("save {} substack(s) to {}", spec.regions.len(), spec.folder.display()));
        let done = save::save(&spec, &stop, &progress);
        match &done.1 {
            Ok(()) => job.ok(format!("{} written", done.0.len())),
            Err(e) => job.failed(e),
        }
        let _ = tx.send(done);
        ctx.request_repaint();
    });
    app.crop.done.clear();
    app.crop.job = Some(Job { rx, cancel, report, thread: Some(thread), regions: count, started: Instant::now() });
}

fn done_window(app: &mut RvoxApp, ctx: &egui::Context) {
    if app.crop.done.is_empty() {
        return;
    }
    let project = app.analysis.has_project();
    let can_add = project && !app.analysis.read_only();
    let (mut open, mut scan, mut add, mut show, mut close) = (true, None, false, None, false);
    let title = if app.crop.done.len() == 1 { "Substack saved" } else { "Substacks saved" };
    egui::Window::new(title).id(egui::Id::unique("crop_done")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 40.0).clamp(200.0, 440.0));
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for s in &app.crop.done {
                ui.label(RichText::new(&s.name).strong());
                ui.label(format!("{} x {} x {} voxels, {}", s.dims.x, s.dims.y, s.dims.z, bytes_text(s.bytes)));
                ui.horizontal(|ui| {
                    if tip(ui.button("Open the substack"), "crop.done.open").clicked() {
                        scan = Some((s.scan.clone(), s.dims, s.bytes));
                    }
                    if tip(ui.button("Show in folder"), "crop.done.show").clicked() {
                        show = Some(s.folder.clone());
                    }
                });
                ui.add_space(4.0);
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if project && tip(ui.add_enabled(can_add, egui::Button::new("Add to the project")), "crop.done.add").clicked() {
                add = true;
            }
            close = tip(ui.button("Close"), "crop.done.close").clicked();
        });
    });
    if add {
        let scans: Vec<PathBuf> = app.crop.done.iter().map(|s| s.scan.clone()).collect();
        analysis::project::add_scans(app, &scans);
        if let Decimation::Fixed(step @ 2..) = app.state.settings.load_options.decimation {
            app.state.warn(format!(
                "Load options are at 1/{step}. Set Decimation to 1 before you open a substack in the project, or it is loaded reduced."
            ));
        }
    }
    if let Some(folder) = show
        && let Err(e) = crate::player::open_with_default_app(&folder)
    {
        app.state.warn(format!("Could not open the folder {}: {e}", folder.display()));
    }
    if close || !open || scan.is_some() {
        app.crop.done.clear();
    }
    if let Some((scan, dims, bytes)) = scan {
        app.state.open_whole(&scan, dims, (bytes / dims.voxels().max(1) as u64) as usize);
    }
}

/// The program closes: stop a save and wait until its unfinished folder is deleted.
pub(super) fn on_exit(app: &mut RvoxApp) {
    if let Some(job) = &mut app.crop.job {
        job.cancel.cancel();
        if let Some(t) = job.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Dims;

    #[test]
    fn words_for_a_reduced_volume() {
        assert_eq!(share_text(2), "half the resolution");
        assert_eq!(share_text(5), "1/5 of the resolution");
        assert_eq!([400, 57_600, 12_000_000].map(bytes_text), ["1 KB", "58 KB", "12 MB"]);
    }

    #[test]
    fn lengths_in_two_units() {
        let v = Volume::from_u8(Dims::new(2, 2, 2), [3.0, 2.0, 4.0], vec![0; 8]).unwrap();
        assert_eq!((unit(&v, true).1, unit(&v, false)), (1.0, ("voxels", 2.0)));
        let r = CropRegion { name: "r".into(), shape: CropShape::Cylinder, centre_um: [3.0, 2.0, 4.0], size_um: [4.0, 4.0, 8.0], angles_deg: [0.0; 3] };
        assert!(is_round(&r) && !is_round(&CropRegion { shape: CropShape::Box, ..r.clone() }));
        // The hidden choice of an earlier save does not change a region that lies upright.
        let upright = CropRegion { angles_deg: [90.0, 0.0, 0.0], ..r.clone() };
        let turned = CropRegion { angles_deg: [80.0, 0.0, 0.0], ..r.clone() };
        assert_eq!(voxels_for(std::slice::from_ref(&upright), CutVoxels::Original), CutVoxels::Turned);
        assert_eq!(voxels_for(&[upright, turned], CutVoxels::Original), CutVoxels::Original);
    }
}
