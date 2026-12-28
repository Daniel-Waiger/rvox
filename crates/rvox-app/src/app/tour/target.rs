//! Resolving script targets to screen positions, and the crop / sidecar geometry of screenshots.

use super::script::{PlaneName, Target, TargetKind};
use egui::{Pos2, Rect, pos2, vec2};

/// What the resolver can look at. The running tour implements it on the live egui context; tests use a fake.
pub trait TargetSource {
    /// The whole window.
    fn screen(&self) -> Rect;
    /// Rectangle of a topic / region id drawn recently.
    fn rect_of(&self, id: &str) -> Option<Rect>;
    /// Where the pointer is.
    fn pointer(&self) -> Pos2;
    /// All visible text items in reading order.
    fn texts(&self) -> &[(String, Rect)];
    /// Screen position of a point on a slice pane given in slice-image pixels fractions (0..1 of the image).
    fn slice_point(&self, plane: PlaneName, u: f32, v: f32) -> Result<Pos2, String>;
}

/// Sort text items into reading order (top to bottom in 4 px bands, then left to right).
pub fn reading_order(items: &mut [(String, Rect)]) {
    items.sort_by(|a, b| {
        let (ya, yb) = ((a.1.min.y / 4.0).round(), (b.1.min.y / 4.0).round());
        ya.partial_cmp(&yb).unwrap_or(std::cmp::Ordering::Equal).then(a.1.min.x.partial_cmp(&b.1.min.x).unwrap_or(std::cmp::Ordering::Equal))
    });
}

fn point_in(r: Rect, rel: Option<(f32, f32)>) -> Pos2 {
    let (fx, fy) = rel.unwrap_or((0.5, 0.5));
    pos2(r.min.x + r.width() * fx, r.min.y + r.height() * fy)
}

/// The rectangle a target stands for (a single point gives a 1 x 1 rectangle).
pub fn resolve_rect(t: &Target, src: &dyn TargetSource) -> Result<Rect, String> {
    match &t.kind {
        TargetKind::Id(id) => src.rect_of(id).ok_or_else(|| format!("target {id:?} is not on the screen (use `dump-targets` to list the available ids)")),
        TargetKind::Text { text, nth } => {
            let hits: Vec<&(String, Rect)> = src.texts().iter().filter(|(s, _)| s.trim() == text.as_str()).collect();
            hits.get(nth - 1).map(|h| h.1).ok_or_else(|| {
                if hits.is_empty() {
                    format!("the text {text:?} is not on the screen")
                } else {
                    format!("the text {text:?} is on the screen {} time(s), but match number {nth} was asked for", hits.len())
                }
            })
        }
        TargetKind::Slice { plane, u, v } => {
            let p = src.slice_point(*plane, *u, *v)?;
            Ok(Rect::from_center_size(p, vec2(1.0, 1.0)))
        }
        TargetKind::Window { fx, fy } => {
            let s = src.screen();
            Ok(Rect::from_center_size(pos2(s.min.x + s.width() * fx, s.min.y + s.height() * fy), vec2(1.0, 1.0)))
        }
        TargetKind::By { dx, dy } => Ok(Rect::from_center_size(src.pointer() + vec2(*dx, *dy), vec2(1.0, 1.0))),
        TargetKind::Pixels { x, y } => Ok(Rect::from_center_size(pos2(*x, *y), vec2(1.0, 1.0))),
    }
}

/// The screen position a target stands for. The result is clamped into the window.
pub fn resolve_point(t: &Target, src: &dyn TargetSource) -> Result<Pos2, String> {
    let r = resolve_rect(t, src)?;
    let p = match &t.kind {
        TargetKind::Id(_) | TargetKind::Text { .. } => point_in(r, t.rel),
        _ => r.center(),
    };
    let s = src.screen();
    Ok(pos2(p.x.clamp(s.min.x, s.max.x - 1.0), p.y.clamp(s.min.y, s.max.y - 1.0)))
}

/// A point given as fractions `(u, v)` of an image whose top-left and bottom-right corners are on
/// screen at `a` and `b` (the slice viewer's transform is a pure scale and shift, so this is exact).
pub fn lerp_corners(a: Pos2, b: Pos2, u: f32, v: f32) -> Pos2 {
    pos2(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * v)
}

// ------------------------------------------------------------------ capture geometry

/// Bounding box of `rects` plus `pad` on every side, clamped to `screen` and snapped outwards to
/// whole pixels. Without rectangles the whole screen.
pub fn crop_box(rects: &[Rect], pad: f32, screen: Rect) -> Rect {
    let mut it = rects.iter();
    let Some(first) = it.next() else { return screen };
    let u = it.fold(*first, |a, r| a.union(*r)).expand(pad.max(0.0));
    let r = Rect::from_min_max(pos2(u.min.x.floor().max(screen.min.x), u.min.y.floor().max(screen.min.y)), pos2(u.max.x.ceil().min(screen.max.x), u.max.y.ceil().min(screen.max.y)));
    if r.width() < 8.0 || r.height() < 8.0 { screen } else { r }
}

/// One entry of the `.json` next to a screenshot.
#[derive(Clone, Debug, PartialEq)]
pub struct SidecarEntry {
    pub id: String,
    /// `x, y, w, h` in pixels of the picture (clipped to it).
    pub rect: [f32; 4],
    /// True when the control continues beyond the edge of the picture.
    pub clipped: bool,
}

/// Everything in `all` that overlaps `crop`, in picture coordinates (origin at the crop's top left corner).
pub fn sidecar_entries(all: &[(String, Rect)], crop: Rect) -> Vec<SidecarEntry> {
    let mut out = Vec::new();
    for (id, r) in all {
        let i = r.intersect(crop);
        if i.width() <= 0.5 || i.height() <= 0.5 {
            continue;
        }
        let clipped = (i.width() - r.width()).abs() > 0.5 || (i.height() - r.height()).abs() > 0.5;
        let o = i.min - crop.min;
        out.push(SidecarEntry { id: id.clone(), rect: [o.x, o.y, i.width(), i.height()], clipped });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Fake {
        ids: HashMap<String, Rect>,
        texts: Vec<(String, Rect)>,
        screen: Rect,
    }
    impl TargetSource for Fake {
        fn screen(&self) -> Rect {
            self.screen
        }
        fn rect_of(&self, id: &str) -> Option<Rect> {
            self.ids.get(id).copied()
        }
        fn pointer(&self) -> Pos2 {
            pos2(300.0, 400.0)
        }
        fn texts(&self) -> &[(String, Rect)] {
            &self.texts
        }
        fn slice_point(&self, plane: PlaneName, u: f32, v: f32) -> Result<Pos2, String> {
            if plane == PlaneName::Yz {
                return Err("not shown".into());
            }
            Ok(lerp_corners(pos2(10.0, 20.0), pos2(210.0, 120.0), u, v))
        }
    }
    fn fake() -> Fake {
        let r = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        let mut ids = HashMap::new();
        ids.insert("render.mode".to_string(), r(100.0, 200.0, 180.0, 220.0));
        let mut texts = vec![("Line".to_string(), r(50.0, 60.0, 80.0, 74.0)), ("Line".to_string(), r(50.0, 10.0, 80.0, 24.0)), ("Wand".to_string(), r(90.0, 10.0, 120.0, 24.0))];
        reading_order(&mut texts);
        Fake { ids, texts, screen: r(0.0, 0.0, 1600.0, 900.0) }
    }

    #[test]
    fn id_targets_resolve_to_centre_or_relative_position() {
        let f = fake();
        let t = Target::parse("render.mode").unwrap();
        assert_eq!(resolve_point(&t, &f).unwrap(), pos2(140.0, 210.0));
        let t = Target::parse("render.mode@0.0,1.0").unwrap();
        assert_eq!(resolve_point(&t, &f).unwrap(), pos2(100.0, 220.0));
        assert!(resolve_point(&Target::parse("nothing.here").unwrap(), &f).unwrap_err().contains("dump-targets"));
    }

    #[test]
    fn text_targets_use_reading_order() {
        let f = fake();
        let first = resolve_rect(&Target::parse("text:Line").unwrap(), &f).unwrap();
        assert_eq!(first.min.y, 10.0, "the upper Line comes first");
        let second = resolve_rect(&Target::parse("text[2]:Line").unwrap(), &f).unwrap();
        assert_eq!(second.min.y, 60.0);
        let e = resolve_rect(&Target::parse("text[3]:Line").unwrap(), &f).unwrap_err();
        assert!(e.contains("2 time"), "{e}");
        assert!(resolve_rect(&Target::parse("text:Missing").unwrap(), &f).unwrap_err().contains("not on the screen"));
    }

    #[test]
    fn slice_window_and_pixel_targets() {
        let f = fake();
        assert_eq!(resolve_point(&Target::parse("slice.xy:0.5,0.5").unwrap(), &f).unwrap(), pos2(110.0, 70.0));
        assert!(resolve_point(&Target::parse("slice.yz:0.5,0.5").unwrap(), &f).is_err());
        assert_eq!(resolve_point(&Target::parse("win:0.5,0.5").unwrap(), &f).unwrap(), pos2(800.0, 450.0));
        assert_eq!(resolve_point(&Target::parse("px:33,44").unwrap(), &f).unwrap(), pos2(33.0, 44.0));
        assert_eq!(resolve_point(&Target::parse("by:40,-60").unwrap(), &f).unwrap(), pos2(340.0, 340.0));
        // clamped into the window
        assert_eq!(resolve_point(&Target::parse("px:5000,-9").unwrap(), &f).unwrap(), pos2(1599.0, 0.0));
    }

    #[test]
    fn normalised_slice_coordinates_reach_the_screen_through_the_viewer_transform() {
        // 400 x 200 image shown at 2 screen pixels per image pixel, top-left at (30, 40).
        let xf = rvox_ui_slice::Xform { origin: [30.0, 40.0], zoom: 2.0, ax: 1.0, ay: 1.0 };
        let a = xf.to_screen(0.0, 0.0);
        let b = xf.to_screen(400.0, 200.0);
        let p = lerp_corners(pos2(a[0], a[1]), pos2(b[0], b[1]), 0.25, 0.5);
        assert_eq!([p.x, p.y], xf.to_screen(100.0, 100.0));
        assert_eq!([p.x, p.y], [230.0, 240.0]);
        let p = lerp_corners(pos2(a[0], a[1]), pos2(b[0], b[1]), 1.0, 1.0);
        assert_eq!([p.x, p.y], [830.0, 440.0]);
    }

    #[test]
    fn crop_box_unions_pads_clamps_and_snaps() {
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(1600.0, 900.0));
        let a = Rect::from_min_max(pos2(100.4, 200.2), pos2(180.6, 220.0));
        let b = Rect::from_min_max(pos2(300.0, 400.0), pos2(320.0, 450.5));
        let c = crop_box(&[a, b], 10.0, screen);
        assert_eq!((c.min, c.max), (pos2(90.0, 190.0), pos2(330.0, 461.0)));
        // clamped at the window edge
        let c = crop_box(&[Rect::from_min_max(pos2(5.0, 5.0), pos2(1595.0, 895.0))], 50.0, screen);
        assert_eq!(c, screen);
        // nothing listed: whole window
        assert_eq!(crop_box(&[], 10.0, screen), screen);
        // a degenerate box falls back to the window
        assert_eq!(crop_box(&[Rect::from_min_max(pos2(5.0, 5.0), pos2(6.0, 6.0))], 0.0, screen), screen);
    }

    #[test]
    fn sidecar_lists_overlapping_controls_in_picture_coordinates() {
        let r = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        let all = vec![
            ("inside".to_string(), r(120.0, 230.0, 160.0, 250.0)),
            ("outside".to_string(), r(900.0, 10.0, 950.0, 30.0)),
            ("straddling".to_string(), r(80.0, 200.0, 140.0, 220.0)),
        ];
        let crop = r(100.0, 200.0, 300.0, 300.0);
        let e = sidecar_entries(&all, crop);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0], SidecarEntry { id: "inside".into(), rect: [20.0, 30.0, 40.0, 20.0], clipped: false });
        assert_eq!(e[1].id, "straddling");
        assert_eq!(e[1].rect, [0.0, 0.0, 40.0, 20.0]);
        assert!(e[1].clipped);
    }
}
