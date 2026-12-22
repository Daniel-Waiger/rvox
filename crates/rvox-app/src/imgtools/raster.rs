//! A small CPU rasteriser for egui meshes.
//!
//! The image tools (`annotate`, `compose`) draw with egui's own painter (anti-aliased lines,
//! circles, rounded rectangles and real fonts) and this module turns the result into pixels of an
//! existing picture, without a window or a GPU. Blending follows egui's renderer: premultiplied
//! alpha, in gamma space.

use egui::epaint::{ImageData, Primitive};
use egui::{ColorImage, Context, Painter, Pos2, Rect, TextureId};
use rvox_core::Frame;
use std::collections::HashMap;

/// A float RGBA canvas (premultiplied, 0..1) the meshes are blended onto.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn from_frame(f: &Frame) -> Self {
        let px = f.rgba.as_chunks::<4>().0.iter().map(|c| [c[0] as f32 / 255.0 * c[3] as f32 / 255.0, c[1] as f32 / 255.0 * c[3] as f32 / 255.0, c[2] as f32 / 255.0 * c[3] as f32 / 255.0, c[3] as f32 / 255.0]).collect();
        Self { width: f.width as usize, height: f.height as usize, px }
    }

    pub fn filled(width: usize, height: usize, rgb: [u8; 3]) -> Self {
        let c = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0, 1.0];
        Self { width, height, px: vec![c; width * height] }
    }

    /// Straight 8-bit RGBA picture (opaque canvases are the normal case).
    pub fn to_frame(&self) -> Frame {
        let mut rgba = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            let a = p[3].clamp(0.0, 1.0);
            let un = |v: f32| if a > 1e-6 { (v / a).clamp(0.0, 1.0) } else { 0.0 };
            rgba.extend_from_slice(&[(un(p[0]) * 255.0 + 0.5) as u8, (un(p[1]) * 255.0 + 0.5) as u8, (un(p[2]) * 255.0 + 0.5) as u8, (a * 255.0 + 0.5) as u8]);
        }
        Frame { width: self.width as u32, height: self.height as u32, rgba }
    }

    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let p = self.px[y * self.width + x];
        let a = p[3].max(1e-6);
        [((p[0] / a) * 255.0 + 0.5) as u8, ((p[1] / a) * 255.0 + 0.5) as u8, ((p[2] / a) * 255.0 + 0.5) as u8, (p[3] * 255.0 + 0.5) as u8]
    }

    /// Copy a whole picture into the canvas at `(x, y)` (clipped, opaque copy).
    pub fn blit(&mut self, f: &Frame, x: i32, y: i32) {
        for sy in 0..f.height as i32 {
            let dy = y + sy;
            if dy < 0 || dy >= self.height as i32 {
                continue;
            }
            for sx in 0..f.width as i32 {
                let dx = x + sx;
                if dx < 0 || dx >= self.width as i32 {
                    continue;
                }
                let c = f.pixel(sx as u32, sy as u32);
                let a = c[3] as f32 / 255.0;
                self.px[dy as usize * self.width + dx as usize] = [c[0] as f32 / 255.0 * a, c[1] as f32 / 255.0 * a, c[2] as f32 / 255.0 * a, a];
            }
        }
    }

    fn blend(&mut self, x: usize, y: usize, src: [f32; 4]) {
        let d = &mut self.px[y * self.width + x];
        let k = 1.0 - src[3];
        for i in 0..4 {
            d[i] = src[i] + d[i] * k;
        }
    }
}

fn sample(img: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = img.resolution();
    let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let px = img.pixels();
    let get = |xx: usize, yy: usize| {
        let c = px[yy * w + xx].to_array();
        [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
    };
    let (a, b, c, d) = (get(x0, y0), get(x1, y0), get(x0, y1), get(x1, y1));
    let mut out = [0.0; 4];
    for i in 0..4 {
        out[i] = (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy;
    }
    out
}

fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

/// Top-left fill rule for a pixel centre exactly on an edge (keeps shared edges from being drawn twice).
fn top_left(a: Pos2, b: Pos2) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    dy < 0.0 || (dy == 0.0 && dx > 0.0)
}

/// Draw one triangle: positions in pixels, `uv` normalised, `color` premultiplied 0..1.
#[allow(clippy::too_many_arguments)]
fn triangle(cv: &mut Canvas, clip: Rect, tex: Option<&ColorImage>, p: [Pos2; 3], uv: [Pos2; 3], col: [[f32; 4]; 3]) {
    let area = edge(p[0], p[1], p[2]);
    if area.abs() < 1e-9 {
        return;
    }
    // Make the winding positive.
    let (p, uv, col) = if area < 0.0 { ([p[0], p[2], p[1]], [uv[0], uv[2], uv[1]], [col[0], col[2], col[1]]) } else { (p, uv, col) };
    let area = area.abs();
    let min_x = p.iter().map(|q| q.x).fold(f32::MAX, f32::min).max(clip.min.x).max(0.0).floor() as i64;
    let max_x = p.iter().map(|q| q.x).fold(f32::MIN, f32::max).min(clip.max.x).min(cv.width as f32).ceil() as i64;
    let min_y = p.iter().map(|q| q.y).fold(f32::MAX, f32::min).max(clip.min.y).max(0.0).floor() as i64;
    let max_y = p.iter().map(|q| q.y).fold(f32::MIN, f32::max).min(clip.max.y).min(cv.height as f32).ceil() as i64;
    for y in min_y..max_y {
        for x in min_x..max_x {
            let c = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            if c.x < clip.min.x || c.x >= clip.max.x || c.y < clip.min.y || c.y >= clip.max.y {
                continue;
            }
            let w0 = edge(p[1], p[2], c);
            let w1 = edge(p[2], p[0], c);
            let w2 = edge(p[0], p[1], c);
            let inside = |w: f32, a: Pos2, b: Pos2| w > 0.0 || (w == 0.0 && top_left(a, b));
            if !(inside(w0, p[1], p[2]) && inside(w1, p[2], p[0]) && inside(w2, p[0], p[1])) {
                continue;
            }
            let (l0, l1, l2) = (w0 / area, w1 / area, w2 / area);
            let mut src = [0.0f32; 4];
            for i in 0..4 {
                src[i] = col[0][i] * l0 + col[1][i] * l1 + col[2][i] * l2;
            }
            if let Some(t) = tex {
                let u = uv[0].x * l0 + uv[1].x * l1 + uv[2].x * l2;
                let v = uv[0].y * l0 + uv[1].y * l1 + uv[2].y * l2;
                let s = sample(t, u, v);
                for i in 0..4 {
                    src[i] *= s[i];
                }
            }
            if src[3] > 0.0 || src[0] > 0.0 || src[1] > 0.0 || src[2] > 0.0 {
                cv.blend(x as usize, y as usize, src);
            }
        }
    }
}

/// Run `paint` against an egui context for a canvas of `size` points and blend the result onto `cv`
/// (1 point = `ppp` pixels).
pub fn paint_onto(cv: &mut Canvas, ppp: f32, mut paint: impl FnMut(&Painter, &Context)) {
    let ctx = Context::default();
    let size = egui::vec2(cv.width as f32 / ppp, cv.height as f32 / ppp);
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        viewports: std::iter::once((egui::ViewportId::ROOT, egui::ViewportInfo { native_pixels_per_point: Some(ppp), ..Default::default() })).collect(),
        ..Default::default()
    };
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let mut shapes = Vec::new();
    // Two passes: the first one creates the font atlas, the second lays out with it.
    for pass in 0..2 {
        let mut out = ctx.run_ui(raw.clone(), |ui| {
            if pass == 1 {
                let p = ui.painter().clone();
                paint(&p, ui.ctx());
            }
        });
        for (id, deltas) in out.textures_delta.set.iter() {
            for d in deltas.iter() {
                let ImageData::Color(img) = &d.image;
                match d.pos {
                    None => {
                        textures.insert(*id, (**img).clone());
                    }
                    Some([x0, y0]) => {
                        if let Some(t) = textures.get_mut(id) {
                            let [tw, th] = t.resolution();
                            let [iw, ih] = img.resolution();
                            let mut px = t.pixels().to_vec();
                            for yy in 0..ih {
                                for xx in 0..iw {
                                    if x0 + xx < tw && y0 + yy < th {
                                        px[(y0 + yy) * tw + x0 + xx] = img.pixels()[yy * iw + xx];
                                    }
                                }
                            }
                            *t = ColorImage::new([tw, th], px);
                        }
                    }
                }
            }
        }
        if pass == 1 {
            shapes = std::mem::take(&mut out.shapes);
        }
        out.textures_delta.clear();
    }
    let prims = ctx.tessellate(shapes, ppp);
    for cp in prims {
        let Primitive::Mesh(mesh) = cp.primitive else { continue };
        let tex = textures.get(&mesh.texture_id);
        let clip = Rect::from_min_max(cp.clip_rect.min * ppp, cp.clip_rect.max * ppp);
        let col = |v: &egui::epaint::Vertex| {
            let c = v.color.to_array();
            [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
        };
        for t in mesh.indices.as_chunks::<3>().0 {
            let v = [&mesh.vertices[t[0] as usize], &mesh.vertices[t[1] as usize], &mesh.vertices[t[2] as usize]];
            triangle(cv, clip, tex, [v[0].pos * ppp, v[1].pos * ppp, v[2].pos * ppp], [v[0].uv, v[1].uv, v[2].uv], [col(v[0]), col(v[1]), col(v[2])]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, Stroke, pos2, vec2};

    #[test]
    fn filled_rect_covers_exactly_its_pixels() {
        let mut cv = Canvas::filled(40, 30, [0, 0, 0]);
        paint_onto(&mut cv, 1.0, |p, _| {
            p.rect_filled(Rect::from_min_size(pos2(10.0, 5.0), vec2(20.0, 10.0)), 0.0, Color32::from_rgb(200, 100, 50));
        });
        assert_eq!(cv.pixel(10, 5), [200, 100, 50, 255]);
        assert_eq!(cv.pixel(29, 14), [200, 100, 50, 255]);
        assert_eq!(cv.pixel(9, 5), [0, 0, 0, 255], "left of the rectangle");
        assert_eq!(cv.pixel(30, 5), [0, 0, 0, 255], "right of the rectangle");
        assert_eq!(cv.pixel(10, 15), [0, 0, 0, 255], "below the rectangle");
        // The diagonal of the two triangles is drawn once, not twice (a double blend would change a translucent fill).
        let mut cv = Canvas::filled(40, 30, [0, 0, 0]);
        paint_onto(&mut cv, 1.0, |p, _| {
            p.rect_filled(Rect::from_min_size(pos2(10.0, 10.0), vec2(10.0, 10.0)), 0.0, Color32::from_white_alpha(128));
        });
        let a = cv.pixel(12, 12)[0];
        let b = cv.pixel(12, 13)[0];
        assert_eq!(a, b, "no double-blended diagonal");
    }

    #[test]
    fn translucent_colour_blends_with_the_background() {
        let mut cv = Canvas::filled(10, 10, [100, 100, 100]);
        paint_onto(&mut cv, 1.0, |p, _| {
            p.rect_filled(Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0)), 0.0, Color32::from_white_alpha(128));
        });
        let v = cv.pixel(5, 5)[0] as i32;
        assert!((v - 178).abs() <= 2, "{v}");
    }

    #[test]
    fn lines_are_anti_aliased() {
        let mut cv = Canvas::filled(40, 40, [0, 0, 0]);
        paint_onto(&mut cv, 1.0, |p, _| {
            p.line_segment([pos2(2.0, 3.0), pos2(37.0, 20.0)], Stroke::new(2.0, Color32::WHITE));
        });
        let mut grey = 0;
        let mut white = 0;
        for y in 0..40 {
            for x in 0..40 {
                let v = cv.pixel(x, y)[0];
                if v == 255 {
                    white += 1;
                } else if v > 10 {
                    grey += 1;
                }
            }
        }
        assert!(grey > 20, "edges have intermediate values ({grey})");
        assert!(white > 10 || grey > 40);
    }

    #[test]
    fn text_draws_dark_on_light_pixels() {
        let mut cv = Canvas::filled(120, 40, [255, 255, 255]);
        paint_onto(&mut cv, 1.0, |p, _| {
            p.text(pos2(6.0, 6.0), egui::Align2::LEFT_TOP, "Mode", egui::FontId::proportional(20.0), Color32::BLACK);
        });
        let dark = (0..120).flat_map(|x| (0..40).map(move |y| (x, y))).filter(|(x, y)| cv.pixel(*x, *y)[0] < 100).count();
        assert!(dark > 40, "glyph pixels were drawn ({dark})");
        assert_eq!(cv.pixel(119, 39), [255, 255, 255, 255], "far corner untouched");
    }

    #[test]
    fn blit_and_to_frame_round_trip() {
        let src = Frame::filled(4, 3, [10, 20, 30, 255]);
        let mut cv = Canvas::filled(10, 10, [0, 0, 0]);
        cv.blit(&src, 2, 3);
        let f = cv.to_frame();
        assert_eq!(f.pixel(2, 3), [10, 20, 30, 255]);
        assert_eq!(f.pixel(5, 5), [10, 20, 30, 255]);
        assert_eq!(f.pixel(6, 5), [0, 0, 0, 255]);
        cv.blit(&src, 8, 8); // clipped
        cv.blit(&src, -2, -1);
        assert_eq!(cv.pixel(0, 0), [10, 20, 30, 255]);
    }
}
