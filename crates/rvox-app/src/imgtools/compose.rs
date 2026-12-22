//! `rvox compose`: a before / after picture with labels and an arrow between.

use super::annotate::load_frame;
use super::raster::{Canvas, paint_onto};
use egui::{Align2, Color32, CornerRadius, FontId, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use image::imageops::FilterType;
use rvox_core::Frame;
use std::path::Path;

const BG: [u8; 3] = [28, 30, 36];
const MARGIN: f32 = 28.0;
const LABEL_H: f32 = 44.0;

/// Where everything goes. All rectangles are in output pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub size: (u32, u32),
    pub a: Rect,
    pub b: Rect,
    pub label_a: Option<Rect>,
    pub label_b: Option<Rect>,
    pub arrow: Option<Rect>,
    /// Pictures one above the other instead of side by side.
    pub stacked: bool,
}

/// Pictures wider than this (width / height) are stacked.
pub const STACK_ASPECT: f32 = 1.6;

/// Layout of two pictures of the given sizes: scaled to a common height (side by side) or common
/// width (stacked) without distortion, never enlarged beyond the larger original.
pub fn layout(sa: (u32, u32), sb: (u32, u32), labels: bool, arrow: bool) -> Layout {
    let (wa, ha, wb, hb) = (sa.0 as f32, sa.1 as f32, sb.0 as f32, sb.1 as f32);
    let wide = (wa / ha + wb / hb) / 2.0 > STACK_ASPECT;
    let gap = if arrow { 96.0 } else { 28.0 };
    let lab = if labels { LABEL_H } else { 0.0 };
    if !wide {
        // Common height: the smaller of the two, so that neither is blown up.
        let h = ha.min(hb).round();
        let (w1, w2) = ((wa * h / ha).round(), (wb * h / hb).round());
        let top = MARGIN + lab;
        let a = Rect::from_min_size(pos2(MARGIN, top), vec2(w1, h));
        let b = Rect::from_min_size(pos2(a.max.x + gap, top), vec2(w2, h));
        let size = ((b.max.x + MARGIN) as u32, (b.max.y + MARGIN) as u32);
        Layout {
            size,
            a,
            b,
            label_a: labels.then(|| Rect::from_min_size(pos2(a.min.x, MARGIN), vec2(a.width(), lab - 8.0))),
            label_b: labels.then(|| Rect::from_min_size(pos2(b.min.x, MARGIN), vec2(b.width(), lab - 8.0))),
            arrow: arrow.then(|| Rect::from_min_max(pos2(a.max.x + 14.0, a.center().y - 26.0), pos2(b.min.x - 14.0, a.center().y + 26.0))),
            stacked: false,
        }
    } else {
        let w = wa.min(wb).round();
        let (h1, h2) = ((ha * w / wa).round(), (hb * w / wb).round());
        let a = Rect::from_min_size(pos2(MARGIN, MARGIN + lab), vec2(w, h1));
        let b = Rect::from_min_size(pos2(MARGIN, a.max.y + gap + lab), vec2(w, h2));
        let size = ((MARGIN * 2.0 + w) as u32, (b.max.y + MARGIN) as u32);
        Layout {
            size,
            a,
            b,
            label_a: labels.then(|| Rect::from_min_size(pos2(a.min.x, a.min.y - lab), vec2(w, lab - 8.0))),
            label_b: labels.then(|| Rect::from_min_size(pos2(b.min.x, b.min.y - lab), vec2(w, lab - 8.0))),
            arrow: arrow.then(|| Rect::from_min_max(pos2(a.center().x - 26.0, a.max.y + 14.0), pos2(a.center().x + 26.0, b.min.y - lab - 14.0))),
            stacked: true,
        }
    }
}

fn resize(f: &Frame, w: u32, h: u32) -> Result<Frame, String> {
    if (f.width, f.height) == (w, h) {
        return Ok(f.clone());
    }
    let img = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone()).ok_or("bad picture buffer")?;
    let out = image::imageops::resize(&img, w.max(1), h.max(1), FilterType::Lanczos3);
    Frame::new(out.width(), out.height(), out.into_raw()).map_err(|e| e.to_string())
}

/// Build the composed picture.
pub fn compose(a: &Frame, b: &Frame, labels: Option<(&str, &str)>, arrow: bool) -> Result<Frame, String> {
    let l = layout((a.width, a.height), (b.width, b.height), labels.is_some(), arrow);
    let mut cv = Canvas::filled(l.size.0 as usize, l.size.1 as usize, BG);
    let ra = resize(a, l.a.width() as u32, l.a.height() as u32)?;
    let rb = resize(b, l.b.width() as u32, l.b.height() as u32)?;
    cv.blit(&ra, l.a.min.x as i32, l.a.min.y as i32);
    cv.blit(&rb, l.b.min.x as i32, l.b.min.y as i32);
    paint_onto(&mut cv, 1.0, |p, _| {
        for r in [l.a, l.b] {
            p.rect_stroke(r.expand(1.0), CornerRadius::ZERO, Stroke::new(1.5, Color32::from_gray(90)), StrokeKind::Outside);
        }
        if let Some((ta, tb)) = labels {
            for (r, t, c) in [(l.label_a, ta, Color32::from_rgb(235, 170, 80)), (l.label_b, tb, Color32::from_rgb(110, 200, 140))] {
                if let Some(r) = r {
                    p.text(r.left_center() + vec2(2.0, 0.0), Align2::LEFT_CENTER, t, FontId::proportional(24.0), Color32::WHITE);
                    p.line_segment([r.left_bottom() + vec2(0.0, 2.0), r.right_bottom() + vec2(0.0, 2.0)], Stroke::new(3.0, c));
                }
            }
        }
        if let Some(r) = l.arrow {
            let col = Color32::from_rgb(255, 196, 40);
            let (tail, tip) = if l.stacked { (pos2(r.center().x, r.min.y), pos2(r.center().x, r.max.y)) } else { (pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)) };
            let dir = (tip - tail).normalized();
            let n = vec2(-dir.y, dir.x);
            let head = 26.0;
            p.line_segment([tail, tip - dir * (head * 0.6)], Stroke::new(8.0, col));
            p.add(Shape::convex_polygon(vec![tip, tip - dir * head + n * (head * 0.62), tip - dir * head - n * (head * 0.62)], col, Stroke::NONE));
        }
    });
    Ok(cv.to_frame())
}

/// The command `rvox compose <a> <b> --out <out> [--labels A B] [--arrow]`.
pub fn run_compose(a: &Path, b: &Path, out: &Path, labels: Option<&[String]>, arrow: bool) -> Result<(), String> {
    let (fa, fb) = (load_frame(a)?, load_frame(b)?);
    let lab = match labels {
        Some([x, y]) => Some((x.as_str(), y.as_str())),
        Some(_) => return Err("--labels needs exactly two texts: --labels \"Before\" \"After\"".into()),
        None => None,
    };
    let f = compose(&fa, &fb, lab, arrow)?;
    rvox_export::save_frame(&f, out, rvox_export::ImageFormat::from_path(out).unwrap_or(rvox_export::ImageFormat::Png)).map_err(|e| e.to_string())?;
    println!("saved {} ({}x{})", out.display(), f.width, f.height);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aspect(r: Rect) -> f32 {
        r.width() / r.height()
    }

    #[test]
    fn tall_pictures_go_side_by_side_at_a_common_height() {
        let l = layout((400, 500), (600, 750), true, true);
        assert!(!l.stacked);
        assert_eq!(l.a.height(), l.b.height());
        assert!((aspect(l.a) - 0.8).abs() < 0.01 && (aspect(l.b) - 0.8).abs() < 0.01, "no distortion");
        assert!(l.a.max.x < l.b.min.x);
        let arrow = l.arrow.unwrap();
        assert!(arrow.min.x >= l.a.max.x && arrow.max.x <= l.b.min.x, "the arrow sits between the pictures");
        assert!(l.label_a.unwrap().max.y <= l.a.min.y && l.label_b.unwrap().max.y <= l.b.min.y, "labels above the pictures");
    }

    #[test]
    fn wide_pictures_are_stacked_at_a_common_width() {
        let l = layout((1600, 900), (1600, 900), true, true);
        assert!(l.stacked);
        assert_eq!(l.a.width(), l.b.width());
        assert!(l.a.max.y < l.b.min.y);
        assert!((aspect(l.a) - 1600.0 / 900.0).abs() < 0.01);
        let arrow = l.arrow.unwrap();
        assert!(arrow.min.y >= l.a.max.y && arrow.max.y <= l.b.min.y - LABEL_H, "arrow between the pictures and the second label");
    }

    #[test]
    fn different_sizes_are_scaled_never_distorted() {
        let l = layout((1000, 800), (500, 400), false, false);
        assert!((aspect(l.a) - 1.25).abs() < 0.01 && (aspect(l.b) - 1.25).abs() < 0.01);
        assert_eq!(l.a.height(), l.b.height());
        assert_eq!(l.a.height(), 400.0, "the smaller height wins, nothing is enlarged");
        assert!(l.arrow.is_none() && l.label_a.is_none());
        // Everything is inside the canvas.
        assert!(l.b.max.x + MARGIN <= l.size.0 as f32 + 1.0 && l.b.max.y + MARGIN <= l.size.1 as f32 + 1.0);
    }

    #[test]
    fn compose_places_the_pictures_and_labels() {
        let a = Frame::filled(100, 120, [200, 0, 0, 255]);
        let b = Frame::filled(100, 120, [0, 0, 200, 255]);
        let f = compose(&a, &b, Some(("Before", "After")), true).unwrap();
        let l = layout((100, 120), (100, 120), true, true);
        assert_eq!((f.width, f.height), l.size);
        assert_eq!(f.pixel(l.a.center().x as u32, l.a.center().y as u32), [200, 0, 0, 255]);
        assert_eq!(f.pixel(l.b.center().x as u32, l.b.center().y as u32), [0, 0, 200, 255]);
        assert_eq!(f.pixel(1, 1), [BG[0], BG[1], BG[2], 255]);
        // The arrow is drawn (amber pixels between the pictures).
        let r = l.arrow.unwrap();
        let amber = (r.min.x as u32..r.max.x as u32).flat_map(|x| (r.min.y as u32..r.max.y as u32).map(move |y| (x, y))).filter(|(x, y)| f.pixel(*x, *y)[0] > 230 && f.pixel(*x, *y)[2] < 100).count();
        assert!(amber > 100, "{amber}");
        // The label region contains light text pixels.
        let lab = l.label_a.unwrap();
        let light = (lab.min.x as u32..lab.max.x as u32).flat_map(|x| (lab.min.y as u32..lab.max.y as u32).map(move |y| (x, y))).filter(|(x, y)| f.pixel(*x, *y)[0] > 200 && f.pixel(*x, *y)[1] > 200).count();
        assert!(light > 30, "{light}");
    }

    #[test]
    fn label_count_is_checked() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.png");
        rvox_export::save_frame(&Frame::filled(8, 8, [1, 2, 3, 255]), &p, rvox_export::ImageFormat::Png).unwrap();
        let e = run_compose(&p, &p, &dir.path().join("o.png"), Some(&["one".to_string()]), false).unwrap_err();
        assert!(e.contains("exactly two"));
        run_compose(&p, &p, &dir.path().join("o.png"), Some(&["Before".to_string(), "After".to_string()]), true).unwrap();
        assert!(dir.path().join("o.png").exists());
    }
}
