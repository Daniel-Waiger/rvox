//! Single orthogonal slice display with index control.

use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};

/// Largest size with the aspect ratio of `tex` that fits in `avail` (never upscales beyond `avail`).
pub fn fit_aspect(avail: Vec2, tex: Vec2) -> Vec2 {
    if !(avail.x > 0.0 && avail.y > 0.0 && tex.x > 0.0 && tex.y > 0.0) || !avail.is_finite() || !tex.is_finite() {
        return Vec2::ZERO;
    }
    let s = (avail.x / tex.x).min(avail.y / tex.y);
    tex * s
}

/// New index after a wheel delta (points; positive = scroll up = previous slice).
pub fn wheel_index(index: u32, count: u32, delta_y: f32) -> u32 {
    if count == 0 || !delta_y.is_finite() || delta_y == 0.0 {
        return index.min(count.saturating_sub(1));
    }
    let steps = (delta_y.abs() / 12.0).round().max(1.0) as i64;
    let signed = if delta_y > 0.0 { -steps } else { steps };
    (index as i64 + signed).clamp(0, count as i64 - 1) as u32
}

/// Shows `texture` aspect-correct under `title`, with a slider and mouse-wheel control for `index`.
/// Returns true when the index changed.
pub fn slice_view(ui: &mut Ui, texture: Option<&egui::TextureHandle>, title: &str, index: &mut u32, count: u32) -> bool {
    let mut changed = false;
    if count > 0 && *index >= count {
        *index = count - 1;
        changed = true;
    }
    ui.label(egui::RichText::new(title).strong());
    let avail = Vec2::new(ui.available_width(), ui.available_width().min(ui.available_height() - 28.0).max(32.0));
    let (rect, resp) = ui.allocate_exact_size(avail, Sense::hover());
    ui.painter().rect_filled(rect, 0.0, Color32::from_gray(16));
    match texture {
        Some(t) => {
            let size = fit_aspect(rect.size(), t.resolution_vec2());
            let r = Rect::from_center_size(rect.center(), size);
            if size.x > 0.0 && size.y > 0.0 {
                ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        }
        None => {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "no image", egui::FontId::proportional(13.0), Color32::GRAY);
        }
    }
    if count > 1 {
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta().y);
            let n = wheel_index(*index, count, dy);
            if n != *index {
                *index = n;
                changed = true;
            }
        }
        let mut v = *index;
        if rvox_ui_help::tip(ui.add(egui::Slider::new(&mut v, 0..=count - 1).text(format!("/ {}", count - 1))), "slice.index").changed() {
            *index = v;
            changed = true;
        }
    } else {
        ui.weak(if count == 0 { "no slices" } else { "1 slice" });
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aspect() {
        assert_eq!(fit_aspect(Vec2::new(200.0, 100.0), Vec2::new(50.0, 50.0)), Vec2::new(100.0, 100.0));
        assert_eq!(fit_aspect(Vec2::new(100.0, 200.0), Vec2::new(50.0, 25.0)), Vec2::new(100.0, 50.0));
        assert_eq!(fit_aspect(Vec2::ZERO, Vec2::new(1.0, 1.0)), Vec2::ZERO);
        assert_eq!(fit_aspect(Vec2::new(10.0, 10.0), Vec2::new(0.0, 1.0)), Vec2::ZERO);
    }

    #[test]
    fn wheel() {
        assert_eq!(wheel_index(5, 10, -12.0), 6);
        assert_eq!(wheel_index(5, 10, 12.0), 4);
        assert_eq!(wheel_index(0, 10, 50.0), 0);
        assert_eq!(wheel_index(9, 10, -50.0), 9);
        assert_eq!(wheel_index(5, 0, -12.0), 0);
        assert_eq!(wheel_index(5, 10, f32::NAN), 5);
    }
}
