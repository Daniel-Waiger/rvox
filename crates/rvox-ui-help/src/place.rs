//! Where a tooltip goes. Pure geometry, no egui context: easy to test.
//!
//! Rule: a tooltip must not cover the neighbouring controls of the panel the user works in.
//! So it opens OUTSIDE the panel (the "region" of the control), level with the control, and is
//! clamped to the screen.

use egui::{Pos2, Rect, Vec2, pos2};

/// Gap between the tooltip and the region, in points.
pub const GAP: f32 = 8.0;

/// Preferred side of a region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefer {
    /// Left of the region, level with the control (right side panel).
    Left,
    /// Right of the region, level with the control (menus).
    Right,
    /// Above the region, centred on the control (bottom panels, status bar).
    Above,
    /// Below the region, centred on the control (menu bar, tab strip).
    Below,
    /// Left or right: the side with more room (floating windows).
    Beside,
}

/// A panel, menu or window that holds a control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub rect: Rect,
    pub prefer: Prefer,
}

/// Preferred side for a recorded region id such as `region.panel.side`.
pub fn prefer_for_region(id: &str) -> Prefer {
    let last = id.rsplit('.').next().unwrap_or(id);
    match last {
        "side" => Prefer::Left,
        "timeline" | "status" | "bottom" => Prefer::Above,
        "tabs" | "menubar" | "top" => Prefer::Below,
        "menu" | "popup" => Prefer::Right,
        _ => Prefer::Beside,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Above,
    Below,
}

/// Top-left corner of a tooltip of `size` for a control at `control` inside `region`, in `screen`.
///
/// The tooltip goes on the preferred side of the region (or of the control when there is no
/// region). When that side has no room, the opposite side and then the other two are tried;
/// when nothing fits, the tooltip is clamped into the screen.
pub fn place_tooltip(control: Rect, region: Option<Region>, screen: Rect, size: Vec2) -> Pos2 {
    let (r, prefer) = match region {
        Some(reg) => (reg.rect, reg.prefer),
        None => (control, Prefer::Below),
    };
    let room = |s: Side| match s {
        Side::Left => r.left() - GAP - screen.left(),
        Side::Right => screen.right() - (r.right() + GAP),
        Side::Above => r.top() - GAP - screen.top(),
        Side::Below => screen.bottom() - (r.bottom() + GAP),
    };
    let need = |s: Side| if matches!(s, Side::Left | Side::Right) { size.x } else { size.y };
    let order: [Side; 4] = match prefer {
        Prefer::Left => [Side::Left, Side::Right, Side::Above, Side::Below],
        Prefer::Right => [Side::Right, Side::Left, Side::Above, Side::Below],
        Prefer::Above => [Side::Above, Side::Below, Side::Left, Side::Right],
        Prefer::Below => [Side::Below, Side::Above, Side::Right, Side::Left],
        Prefer::Beside => {
            if room(Side::Left) > room(Side::Right) {
                [Side::Left, Side::Right, Side::Above, Side::Below]
            } else {
                [Side::Right, Side::Left, Side::Above, Side::Below]
            }
        }
    };
    let side = order.into_iter().find(|s| room(*s) >= need(*s)).unwrap_or(order[0]);
    let c = control.center();
    let raw = match side {
        Side::Left => pos2(r.left() - GAP - size.x, c.y - size.y / 2.0),
        Side::Right => pos2(r.right() + GAP, c.y - size.y / 2.0),
        Side::Above => pos2(c.x - size.x / 2.0, r.top() - GAP - size.y),
        Side::Below => pos2(c.x - size.x / 2.0, r.bottom() + GAP),
    };
    clamp_into(raw, size, screen)
}

fn clamp_into(p: Pos2, size: Vec2, screen: Rect) -> Pos2 {
    let max_x = (screen.right() - size.x).max(screen.left());
    let max_y = (screen.bottom() - size.y).max(screen.top());
    pos2(p.x.clamp(screen.left(), max_x), p.y.clamp(screen.top(), max_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    const SCREEN: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1600.0, 900.0) };
    const TIP: Vec2 = vec2(300.0, 60.0);

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }
    fn tip_rect(p: Pos2) -> Rect {
        Rect::from_min_size(p, TIP)
    }

    #[test]
    fn side_panel_tooltip_goes_left_and_level() {
        let panel = rect(1240.0, 30.0, 360.0, 840.0);
        let control = rect(1400.0, 300.0, 120.0, 20.0);
        let p = place_tooltip(control, Some(Region { rect: panel, prefer: Prefer::Left }), SCREEN, TIP);
        assert!(tip_rect(p).right() <= panel.left() - GAP + 0.01);
        assert!(!tip_rect(p).intersects(panel));
        assert!((tip_rect(p).center().y - control.center().y).abs() < 0.01);
    }

    #[test]
    fn bottom_panel_tooltip_goes_above() {
        let panel = rect(0.0, 760.0, 1240.0, 110.0);
        let control = rect(300.0, 800.0, 60.0, 22.0);
        let p = place_tooltip(control, Some(Region { rect: panel, prefer: Prefer::Above }), SCREEN, TIP);
        assert!(tip_rect(p).bottom() <= panel.top() - GAP + 0.01);
        assert!((tip_rect(p).center().x - control.center().x).abs() < 0.01);
    }

    #[test]
    fn menu_tooltip_goes_right_or_left_without_room() {
        let menu = rect(10.0, 30.0, 200.0, 300.0);
        let item = rect(14.0, 100.0, 192.0, 22.0);
        let reg = Region { rect: menu, prefer: Prefer::Right };
        let p = place_tooltip(item, Some(reg), SCREEN, TIP);
        assert!(tip_rect(p).left() >= menu.right() + GAP - 0.01);
        // A menu at the right screen edge: the tooltip goes to the left.
        let menu = rect(1450.0, 30.0, 140.0, 300.0);
        let item = rect(1454.0, 100.0, 132.0, 22.0);
        let p = place_tooltip(item, Some(Region { rect: menu, prefer: Prefer::Right }), SCREEN, TIP);
        assert!(tip_rect(p).right() <= menu.left() - GAP + 0.01);
    }

    #[test]
    fn window_tooltip_uses_the_side_with_more_room() {
        let win = rect(1000.0, 200.0, 400.0, 300.0);
        let control = rect(1100.0, 300.0, 100.0, 20.0);
        let p = place_tooltip(control, Some(Region { rect: win, prefer: Prefer::Beside }), SCREEN, TIP);
        assert!(tip_rect(p).right() <= win.left(), "more room on the left");
        let win = rect(100.0, 200.0, 400.0, 300.0);
        let control = rect(200.0, 300.0, 100.0, 20.0);
        let p = place_tooltip(control, Some(Region { rect: win, prefer: Prefer::Beside }), SCREEN, TIP);
        assert!(tip_rect(p).left() >= win.right(), "more room on the right");
    }

    #[test]
    fn no_region_puts_the_tooltip_below_the_control() {
        let control = rect(100.0, 40.0, 80.0, 26.0);
        let p = place_tooltip(control, None, SCREEN, TIP);
        assert!(p.y >= control.bottom());
        assert!(!tip_rect(p).intersects(control));
    }

    #[test]
    fn clamps_at_the_screen_edges() {
        // Control at the very top of a side panel: the tooltip must not leave the screen.
        let panel = rect(1240.0, 0.0, 360.0, 900.0);
        let control = rect(1300.0, 2.0, 80.0, 20.0);
        let p = place_tooltip(control, Some(Region { rect: panel, prefer: Prefer::Left }), SCREEN, TIP);
        assert!(p.y >= 0.0);
        let control = rect(1300.0, 890.0, 80.0, 10.0);
        let p = place_tooltip(control, Some(Region { rect: panel, prefer: Prefer::Left }), SCREEN, TIP);
        assert!(p.y + TIP.y <= 900.0 + 0.01);
        // Bottom panel control at the far left: clamp x.
        let panel = rect(0.0, 760.0, 1240.0, 110.0);
        let control = rect(0.0, 800.0, 20.0, 20.0);
        let p = place_tooltip(control, Some(Region { rect: panel, prefer: Prefer::Above }), SCREEN, TIP);
        assert!(p.x >= 0.0);
    }

    #[test]
    fn falls_back_to_another_side_when_the_preferred_one_is_full() {
        // The panel fills the left part: no room on the left, so the tooltip goes right.
        let panel = rect(0.0, 30.0, 200.0, 800.0);
        let control = rect(20.0, 100.0, 100.0, 20.0);
        let p = place_tooltip(control, Some(Region { rect: panel, prefer: Prefer::Left }), SCREEN, TIP);
        assert!(p.x >= panel.right());
    }

    #[test]
    fn tiny_screen_never_panics_and_stays_inside_as_far_as_possible() {
        let screen = rect(0.0, 0.0, 100.0, 50.0);
        let p = place_tooltip(rect(10.0, 10.0, 20.0, 10.0), None, screen, TIP);
        assert!(p.x >= 0.0 && p.y >= 0.0);
    }

    #[test]
    fn region_ids_map_to_sides() {
        assert_eq!(prefer_for_region("region.panel.side"), Prefer::Left);
        assert_eq!(prefer_for_region("region.timeline"), Prefer::Above);
        assert_eq!(prefer_for_region("region.panel.status"), Prefer::Above);
        assert_eq!(prefer_for_region("region.panel.tabs"), Prefer::Below);
        assert_eq!(prefer_for_region("region.whatever"), Prefer::Beside);
    }
}
