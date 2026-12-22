use crate::font::{GLYPH_H, GLYPH_W, glyph};
use rvox_core::Frame;

/// Frame corner for placing overlays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

fn valid(frame: &Frame) -> bool {
    frame.width > 0 && frame.height > 0 && frame.rgba.len() == frame.width as usize * frame.height as usize * 4
}

/// Alpha-blend one pixel; out-of-bounds coordinates are ignored.
#[inline]
fn blend(frame: &mut Frame, x: i64, y: i64, c: [u8; 4]) {
    if x < 0 || y < 0 || x >= frame.width as i64 || y >= frame.height as i64 || c[3] == 0 {
        return;
    }
    let i = (y as usize * frame.width as usize + x as usize) * 4;
    let a = c[3] as u32;
    if a == 255 {
        frame.rgba[i..i + 4].copy_from_slice(&c);
        return;
    }
    for k in 0..3 {
        let d = frame.rgba[i + k] as u32;
        frame.rgba[i + k] = ((c[k] as u32 * a + d * (255 - a) + 127) / 255) as u8;
    }
    let da = frame.rgba[i + 3] as u32;
    frame.rgba[i + 3] = (a + (da * (255 - a) + 127) / 255).min(255) as u8;
}

/// Filled rectangle `[x, x+w) x [y, y+h)`, clipped, alpha-blended.
pub fn draw_rect(frame: &mut Frame, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
    if !valid(frame) || w <= 0 || h <= 0 {
        return;
    }
    let x0 = (x as i64).max(0);
    let y0 = (y as i64).max(0);
    let x1 = (x as i64 + w as i64).min(frame.width as i64);
    let y1 = (y as i64 + h as i64).min(frame.height as i64);
    for yy in y0..y1 {
        for xx in x0..x1 {
            blend(frame, xx, yy, rgba);
        }
    }
}

/// 1-pixel Bresenham line, clipped, alpha-blended.
pub fn draw_line(frame: &mut Frame, x0: i32, y0: i32, x1: i32, y1: i32, rgba: [u8; 4]) {
    if !valid(frame) {
        return;
    }
    let (mut x, mut y) = (x0 as i64, y0 as i64);
    let (xe, ye) = (x1 as i64, y1 as i64);
    let dx = (xe - x).abs();
    let dy = -(ye - y).abs();
    let sx = if x < xe { 1 } else { -1 };
    let sy = if y < ye { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        blend(frame, x, y, rgba);
        if x == xe && y == ye {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Width in pixels of `text` at integer `scale` (one glyph = 5 px + 1 px gap).
pub fn text_width(text: &str, scale: u32) -> u32 {
    let n = text.chars().count() as u32;
    if n == 0 { 0 } else { (n * (GLYPH_W as u32 + 1) - 1) * scale.max(1) }
}

/// Draw text with its top-left corner at `(x, y)`. `scale` is the integer pixel size multiplier.
pub fn draw_text(frame: &mut Frame, x: i32, y: i32, text: &str, scale: u32, rgba: [u8; 4]) {
    if !valid(frame) {
        return;
    }
    let s = scale.clamp(1, 256) as i64;
    let mut pen = x as i64;
    for ch in text.chars() {
        let g = glyph(ch);
        for (col, bits) in g.iter().enumerate() {
            for row in 0..GLYPH_H {
                if bits >> row & 1 == 1 {
                    let px = pen + col as i64 * s;
                    let py = y as i64 + row as i64 * s;
                    for dy in 0..s {
                        for dx in 0..s {
                            blend(frame, px + dx, py + dy, rgba);
                        }
                    }
                }
            }
        }
        pen += (GLYPH_W as i64 + 1) * s;
    }
}

/// Draw text with a 1-px (scaled) dark outline.
fn draw_text_outlined(frame: &mut Frame, x: i32, y: i32, text: &str, scale: u32, rgba: [u8; 4]) {
    let o = scale.max(1) as i32;
    let dark = [0, 0, 0, 255];
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx != 0 || dy != 0 {
                draw_text(frame, x + dx * o, y + dy * o, text, scale, dark);
            }
        }
    }
    draw_text(frame, x, y, text, scale, rgba);
}

/// Scale bar `length_px` wide with end ticks and a centred label, placed in
/// `corner`. Margins and text size scale with the frame. A 1-px dark outline
/// keeps it readable on any background.
pub fn draw_scale_bar(frame: &mut Frame, length_px: f32, label: &str, corner: Corner, rgba: [u8; 4]) {
    if !valid(frame) || !length_px.is_finite() || length_px < 1.0 {
        return;
    }
    let (fw, fh) = (frame.width as i64, frame.height as i64);
    let short = fw.min(fh);
    let margin = (short / 25).max(8);
    let ts = (short / 320).clamp(1, 8) as u32;
    let thick = (ts as i64).max(2);
    let tick_h = thick * 4;
    let len = (length_px.round() as i64).min(fw * 4);
    let lw = text_width(label, ts) as i64;
    let lh = (GLYPH_H as i64) * ts as i64;
    let gap = ts as i64 * 2;
    let block_w = len.max(lw);
    let block_h = tick_h + gap + lh;
    let left = match corner {
        Corner::TopLeft | Corner::BottomLeft => margin,
        _ => fw - margin - block_w,
    };
    let top = match corner {
        Corner::TopLeft | Corner::TopRight => margin,
        _ => fh - margin - block_h,
    };
    // Bar and ticks on top, label underneath.
    let bar_x = left + (block_w - len) / 2;
    let bar_y = top + (tick_h - thick) / 2;
    let dark = [0, 0, 0, 255];
    let rect = |f: &mut Frame, x: i64, y: i64, w: i64, h: i64, c: [u8; 4]| {
        draw_rect(f, x as i32, y as i32, w as i32, h as i32, c)
    };
    // Outline (1 px), then the white parts.
    rect(frame, bar_x - 1, bar_y - 1, len + 2, thick + 2, dark);
    rect(frame, bar_x - 1, top - 1, thick + 2, tick_h + 2, dark);
    rect(frame, bar_x + len - thick - 1, top - 1, thick + 2, tick_h + 2, dark);
    rect(frame, bar_x, bar_y, len, thick, rgba);
    rect(frame, bar_x, top, thick, tick_h, rgba);
    rect(frame, bar_x + len - thick, top, thick, tick_h, rgba);
    let tx = left + (block_w - lw) / 2;
    let ty = top + tick_h + gap;
    draw_text_outlined(frame, tx as i32, ty as i32, label, ts, rgba);
}
