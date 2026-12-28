//! Colour-coded collapsible sections for the side panel.
//!
//! Each section header is a full-width, flat, dim matte bar in its own colour; the
//! open body has the same colour, dimmed, with a thin full-colour stripe on the left.
//! [`PALETTE`] is the single place to tune the colours.

use egui::{Color32, CursorIcon, Frame, Margin, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, epaint::CornerRadiusF32};

/// Section name -> header colour (dim, matte, distinguishable also for colour-blind users).
pub const PALETTE: [(&str, Color32); 21] = [
    ("Dataset", Color32::from_rgb(56, 78, 132)),          // slate blue
    ("Load options", Color32::from_rgb(50, 112, 104)),    // teal grey
    ("Render", Color32::from_rgb(76, 110, 64)),           // moss green
    ("Transfer function", Color32::from_rgb(114, 96, 48)), // ochre
    ("Clipping", Color32::from_rgb(138, 70, 56)),         // clay
    ("Crop region", Color32::from_rgb(93, 87, 150)),      // periwinkle (3D tab)
    ("Camera", Color32::from_rgb(112, 68, 118)),          // dusty plum
    ("Flight recorder", Color32::from_rgb(150, 70, 100)), // dusty rose
    ("Slice view", Color32::from_rgb(118, 90, 52)),       // amber brown (Slice tab only)
    ("Measure", Color32::from_rgb(76, 102, 52)),          // olive sage (Slice tab only)
    ("Prediction", Color32::from_rgb(72, 80, 32)),        // dark olive (3D tab)
    // The analysis screens. The three of the 3D tab are darker: the hues between the seven
    // other sections of that tab are close, so lightness helps to tell them apart.
    ("Pick", Color32::from_rgb(70, 43, 102)),             // dark violet (3D tab)
    ("Count", Color32::from_rgb(39, 92, 56)),             // dark forest green (3D tab)
    ("Review", Color32::from_rgb(39, 74, 92)),            // dark steel blue (3D tab)
    ("Classifier", Color32::from_rgb(107, 86, 143)),      // lavender grey (Slice tab)
    ("Features", Color32::from_rgb(46, 102, 91)),         // pine (Slice tab)
    ("Training", Color32::from_rgb(122, 55, 93)),         // mulberry (Slice tab)
    ("Project", Color32::from_rgb(124, 64, 143)),         // violet (Datasets tab)
    ("Classifiers", Color32::from_rgb(102, 74, 46)),      // coffee (Datasets tab)
    ("Compare", Color32::from_rgb(46, 102, 74)),          // sea green (Compare tab)
    ("Where the numbers come from", Color32::from_rgb(102, 46, 102)), // aubergine (Compare tab)
];

/// Sections that are on screen at the same time. Colours only have to be told apart within a group.
pub const GROUPS: [&[&str]; 4] = [
    &["Dataset", "Load options", "Render", "Transfer function", "Clipping", "Crop region", "Camera", "Flight recorder", "Prediction", "Pick", "Count", "Review"], // 3D view tab
    &["Dataset", "Slice view", "Measure", "Classifier", "Features", "Training"], // Slice view tab
    &["Dataset", "Project", "Classifiers"],                                     // Datasets tab
    &["Dataset", "Compare", "Where the numbers come from"],                     // Compare tab
];

/// Header text colour.
pub const HEADER_TEXT: Color32 = Color32::from_rgb(250, 250, 250);

const BAR_HEIGHT: f32 = 26.0;
const STRIPE_WIDTH: f32 = 3.0;
const GAP: f32 = 6.0;

/// Colour of the named section (a neutral grey for an unknown name).
pub fn color_of(name: &str) -> Color32 {
    PALETTE.iter().find(|(n, _)| *n == name).map_or(Color32::from_gray(70), |(_, c)| *c)
}

/// Hover shade: slightly lighter.
pub fn hover_color(c: Color32) -> Color32 {
    let l = |v: u8| (v as f32 + 14.0).min(255.0) as u8;
    Color32::from_rgb(l(c.r()), l(c.g()), l(c.b()))
}

/// How much of the header colour the open body keeps (same hue, dimmer).
pub const BODY_DIM: f32 = 0.36;

/// Background of an open section: the section colour, dimmed.
pub fn body_color(c: Color32) -> Color32 {
    let d = |v: u8| (v as f32 * BODY_DIM).round() as u8;
    Color32::from_rgb(d(c.r()), d(c.g()), d(c.b()))
}

/// Help topic of the named section (also the anchor of its manual chapter).
pub fn topic_of(title: &str) -> &'static str {
    match title {
        "Dataset" => "dataset",
        "Load options" => "load",
        "Render" => "render",
        "Transfer function" => "tf",
        "Clipping" => "clip",
        "Crop region" => "crop",
        "Camera" => "camera",
        "Flight recorder" => "flight",
        "Slice view" => "slice",
        "Measure" => "measure",
        "Prediction" => "predict",
        "Pick" => "count.pick",
        "Count" => "count.result",
        "Review" => "count.review",
        "Classifier" => "train.classifier",
        "Features" => "train.features",
        "Training" => "train.training",
        "Project" => "project.info",
        "Classifiers" => "project.classifier",
        "Compare" => "compare",
        "Where the numbers come from" => "compare.sources",
        _ => "",
    }
}

/// Draw one colour-coded collapsible section. `force_open` (debug) overrides the state.
pub fn section<R>(
    ui: &mut Ui,
    title: &str,
    default_open: bool,
    force_open: Option<bool>,
    add_body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let color = color_of(title);
    let id = ui.make_persistent_id(("rvox_section", title));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    if let Some(f) = force_open {
        state.set_open(f);
    }

    ui.add_space(GAP);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), BAR_HEIGHT), Sense::click());
    // The round "i" button sits on the right end of the bar; a click on it must not toggle the section.
    let info_rect = Rect::from_center_size(Pos2::new(rect.right() - 16.0, rect.center().y), Vec2::splat(18.0));
    let on_info = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| info_rect.contains(p));
    crate::app::tour::note_section(ui.ctx(), title, id, rect);
    if resp.clicked() && !on_info {
        state.toggle(ui);
    }
    let topic = topic_of(title);
    let resp = rvox_ui_help::tip(resp.on_hover_cursor(CursorIcon::PointingHand), topic);
    let fill = if resp.hovered() { hover_color(color) } else { color };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadiusF32::same(3.0), fill);

    // Open/closed triangle (right when closed, down when open).
    let openness = state.openness(ui.ctx());
    let c = Pos2::new(rect.left() + 14.0, rect.center().y);
    let s = 5.0;
    let tri = if openness > 0.5 {
        vec![Pos2::new(c.x - s, c.y - s * 0.6), Pos2::new(c.x + s, c.y - s * 0.6), Pos2::new(c.x, c.y + s * 0.8)]
    } else {
        vec![Pos2::new(c.x - s * 0.6, c.y - s), Pos2::new(c.x - s * 0.6, c.y + s), Pos2::new(c.x + s * 0.8, c.y)]
    };
    painter.add(Shape::convex_polygon(tri, HEADER_TEXT, Stroke::NONE));
    painter.text(
        Pos2::new(rect.left() + 30.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(14.5),
        HEADER_TEXT,
    );

    if !topic.is_empty() {
        rvox_ui_help::info_button_at(ui, info_rect, topic);
    }

    let out = state.show_body_unindented(ui, |ui| {
        ui.add_space(2.0);
        let frame = Frame::new()
            .fill(body_color(color))
            .inner_margin(Margin { left: 10, right: 6, top: 6, bottom: 6 });
        let inner = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_body(ui)
        });
        let r = inner.response.rect;
        ui.painter().rect_filled(
            Rect::from_min_max(r.min, Pos2::new(r.min.x + STRIPE_WIDTH, r.max.y)),
            CornerRadiusF32::same(1.0),
            color,
        );
        inner.inner
    });
    out.map(|o| o.inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lin(c: u8) -> f32 {
        let v = c as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    }
    fn lum(c: Color32) -> f32 {
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }
    fn hsv(c: Color32) -> (f32, f32, f32) {
        let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let h = if mx == mn {
            0.0
        } else if mx == r {
            60.0 * (((g - b) / (mx - mn)) % 6.0)
        } else if mx == g {
            60.0 * ((b - r) / (mx - mn) + 2.0)
        } else {
            60.0 * ((r - g) / (mx - mn) + 4.0)
        };
        (h.rem_euclid(360.0), if mx == 0.0 { 0.0 } else { (mx - mn) / mx }, mx)
    }
    fn dist(a: Color32, b: Color32) -> f32 {
        let d = |x: u8, y: u8| (x as f32 - y as f32).powi(2);
        (d(a.r(), b.r()) + d(a.g(), b.g()) + d(a.b(), b.b())).sqrt()
    }

    #[test]
    fn palette_covers_exactly_the_sections() {
        let names: Vec<&str> = PALETTE.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            [
                "Dataset", "Load options", "Render", "Transfer function", "Clipping", "Crop region", "Camera", "Flight recorder", "Slice view", "Measure", "Prediction",
                "Pick", "Count", "Review", "Classifier", "Features", "Training", "Project", "Classifiers", "Compare", "Where the numbers come from"
            ]
        );
        for g in GROUPS {
            for n in g {
                assert!(names.contains(n), "{n} has no colour");
            }
        }
        // Every section is in a group, and its "i" button has a manual section of its own.
        for n in &names {
            assert!(GROUPS.iter().any(|g| g.contains(n)), "{n} is in no group");
            assert!(rvox_ui_help::topic(topic_of(n)).is_some(), "{n} has no help topic");
        }
    }

    /// Colours of the sections of one group.
    fn group_colours(g: &[&str]) -> Vec<(&'static str, Color32)> {
        PALETTE.iter().filter(|(n, _)| g.contains(n)).copied().collect()
    }

    #[test]
    fn header_text_is_readable_on_every_colour_also_when_hovered() {
        for (n, c) in PALETTE {
            assert!(contrast(HEADER_TEXT, c) >= 4.5, "{n}: {}", contrast(HEADER_TEXT, c));
            assert!(contrast(HEADER_TEXT, hover_color(c)) >= 4.5, "{n} hover");
        }
    }

    #[test]
    fn colours_are_distinct_from_each_other_and_from_the_panel() {
        let panel = Color32::from_rgb(27, 27, 27);
        for (a, ca) in PALETTE {
            assert!(dist(ca, panel) >= 45.0, "{a} too close to the panel");
        }
        for g in GROUPS {
            let cols = group_colours(g);
            for (i, (a, ca)) in cols.iter().enumerate() {
                for (b, cb) in &cols[i + 1..] {
                    assert!(dist(*ca, *cb) >= 36.0, "{a} and {b} too close: {}", dist(*ca, *cb));
                }
            }
        }
    }

    #[test]
    fn open_body_is_the_same_colour_but_dimmer_and_stays_readable() {
        // egui's dark-theme label colour.
        let text = Color32::from_gray(140);
        for (n, c) in PALETTE {
            let b = body_color(c);
            assert!(lum(b) < lum(c) * 0.3, "{n}: body is not clearly dimmer than the header");
            let (hc, hb) = (hsv(c).0, hsv(b).0);
            let d = (hc - hb).abs();
            assert!(d.min(360.0 - d) <= 6.0, "{n}: body hue {hb} drifted from header hue {hc}");
            assert!(contrast(text, b) >= 4.5, "{n}: label contrast on the body is {}", contrast(text, b));
            assert!(dist(b, c) >= 40.0, "{n}: body too close to its header");
        }
    }

    #[test]
    fn colours_are_dim_and_matte() {
        for (n, c) in PALETTE {
            let (_, s, v) = hsv(c);
            assert!(s <= 0.60, "{n}: saturation {s}");
            assert!(v <= 0.60, "{n}: value {v}");
            assert!(v >= 0.30, "{n}: too dark");
        }
    }

    #[test]
    fn hues_are_spread_out() {
        for g in GROUPS {
            let hues: Vec<f32> = group_colours(g).iter().map(|(_, c)| hsv(*c).0).collect();
            for (i, a) in hues.iter().enumerate() {
                for b in &hues[i + 1..] {
                    let d = (a - b).abs();
                    assert!(d.min(360.0 - d) >= 20.0, "hues {a} and {b} too close");
                }
            }
        }
    }
}
