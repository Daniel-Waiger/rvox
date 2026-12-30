//! The colours of the program that tell parts apart: the sections, their groups and the steps of
//! the Analysis tab, in the four palettes of **View > Palette**.
//!
//! [`TABLE`] is the single place to tune the colours of sections and steps, [`GROUPS`] that of the
//! groups. Rules that the tests hold:
//!
//! * One colour, [`WARN`], is for warnings only. No section, group or step comes near it in any
//!   palette, also for people with protanopia, deuteranopia or tritanopia.
//! * Colour is never the only signal: a section has its name, a step has its number and name, and a
//!   warning has a sign and a text.
//! * Sections that are next to each other can be told apart without red-green vision in the palette
//!   "Colour-blind safe".
//!
//! "Colour-blind safe" takes the hues of the set of Okabe and Ito (2008), made darker and less
//! strong so that white text is readable on them. The orange of that set is left out, because it
//! is the hue of the warnings.

use egui::Color32;
pub use rvox_ui_help::WARN;
use std::sync::atomic::{AtomicU8, Ordering};

/// The choice in View > Palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Palette {
    #[default]
    Standard,
    Safe,
    Contrast,
    Grey,
}

impl Palette {
    pub const ALL: [Palette; 4] = [Palette::Standard, Palette::Safe, Palette::Contrast, Palette::Grey];

    pub fn label(self) -> &'static str {
        match self {
            Palette::Standard => "Standard",
            Palette::Safe => "Colour-blind safe",
            Palette::Contrast => "High contrast",
            Palette::Grey => "Grey only",
        }
    }

    /// The name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Palette::Standard => "standard",
            Palette::Safe => "colour-blind-safe",
            Palette::Contrast => "high-contrast",
            Palette::Grey => "grey",
        }
    }

    /// The palette of a name in the settings file; the standard one for an unknown name.
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|p| p.key() == key).unwrap_or_default()
    }

    fn column(self) -> usize {
        self as usize
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The palette in force.
pub fn current() -> Palette {
    Palette::ALL[usize::from(CURRENT.load(Ordering::Relaxed)).min(3)]
}

/// Use this palette from now on.
pub fn set_current(p: Palette) {
    CURRENT.store(p as u8, Ordering::Relaxed);
}

type Rgb = [u8; 3];

/// The colours of one section, step or group: standard, colour-blind safe, high contrast, grey.
pub struct Entry {
    pub name: &'static str,
    colors: [Rgb; 4],
}

impl Entry {
    pub fn color(&self, p: Palette) -> Color32 {
        let [r, g, b] = self.colors[p.column()];
        Color32::from_rgb(r, g, b)
    }
}

const fn e(name: &'static str, standard: Rgb, safe: Rgb, contrast: Rgb, grey: u8) -> Entry {
    Entry { name, colors: [standard, safe, contrast, [grey, grey, grey]] }
}

/// Header colours of the sections and of the steps of the Analysis tab.
pub const TABLE: [Entry; 17] = [
    // The group "Look".
    e("Dataset", [56, 78, 132], [7, 47, 69], [0, 50, 78], 84),       // slate blue
    e("Render", [76, 110, 64], [11, 96, 73], [0, 85, 62], 64),       // moss green
    e("Colours", [114, 96, 48], [105, 101, 40], [86, 82, 24], 84),   // ochre
    e("Clipping", [138, 70, 56], [70, 34, 7], [81, 36, 0], 64),      // clay
    e("Camera", [112, 68, 118], [134, 88, 113], [110, 65, 90], 84),  // dusty plum
    e("Slice view", [118, 90, 52], [104, 52, 10], [86, 82, 24], 64), // amber brown (Slices tab)
    // The group "Tools".
    e("Measure", [76, 102, 52], [12, 108, 82], [0, 95, 69], 84),     // olive sage
    e("Crop region", [93, 87, 150], [30, 53, 66], [0, 55, 85], 64),  // periwinkle
    e("Movie", [150, 70, 100], [127, 63, 12], [85, 38, 0], 84),      // dusty rose
    // The Analysis tab: the project line, the six steps, the table of the scans.
    e("Project", [124, 64, 143], [134, 88, 113], [90, 53, 73], 64),  // violet
    e("Mask", [55, 57, 122], [17, 107, 157], [0, 89, 139], 84),      // ink blue
    e("Train", [99, 41, 77], [70, 34, 7], [114, 68, 94], 64),        // mulberry
    e("Check", [92, 107, 44], [105, 101, 40], [86, 82, 24], 84),     // olive
    e("Count", [39, 92, 56], [11, 96, 73], [0, 98, 71], 64),         // forest green
    e("Review", [39, 74, 92], [7, 47, 69], [0, 50, 78], 84),         // steel blue
    e("Compare", [109, 68, 48], [108, 53, 10], [115, 51, 0], 64),    // chestnut
    e("All scans", [55, 108, 103], [52, 52, 52], [52, 52, 52], 84),  // teal grey
];

/// Colours of the bars and headings of the groups of sections.
pub const GROUPS: [Entry; 2] = [
    e("Look", [74, 112, 140], [58, 124, 160], [0, 114, 178], 150),
    e("Tools", [132, 84, 120], [148, 92, 122], [160, 94, 131], 104),
];

/// Sections that are on screen at the same time, in their order from top to bottom. Colours have
/// to be told apart within a group; the bar and the heading tell the groups apart.
#[cfg(test)]
pub const TOGETHER: [&[&str]; 4] = [
    &["Dataset", "Render", "Colours", "Clipping", "Camera"],
    &["Measure", "Crop region", "Movie"],
    &["Dataset", "Slice view", "Measure"],
    &["Project", "Mask", "Train", "Check", "Count", "Review", "Compare", "All scans"],
];

/// Colour of a section or step in a palette (a neutral grey for an unknown name).
pub fn color_in(p: Palette, name: &str) -> Color32 {
    TABLE.iter().chain(&GROUPS).find(|s| s.name == name).map_or(Color32::from_gray(70), |s| s.color(p))
}

/// Colour of a section, step or group in the palette in force.
pub fn color_of(name: &str) -> Color32 {
    color_in(current(), name)
}

/// The light version of a section colour, for text and thin marks on the dark panel: 55 % of the
/// way to white, `v + 0.55 (255 - v)` for each of red, green and blue. Example: 100 gives 185.
pub fn tint(c: Color32) -> Color32 {
    let l = |v: u8| (f32::from(v) + 0.55 * (255.0 - f32::from(v))).round() as u8;
    Color32::from_rgb(l(c.r()), l(c.g()), l(c.b()))
}

/// The colour of the heading of a group: nearer to the group colour than [`tint`], 35 % of the way
/// to white.
pub fn heading(c: Color32) -> Color32 {
    let l = |v: u8| (f32::from(v) + 0.35 * (255.0 - f32::from(v))).round() as u8;
    Color32::from_rgb(l(c.r()), l(c.g()), l(c.b()))
}

/// Start colours of the classes, in the order in which new classes take them. The first three
/// differ clearly in lightness, not only in hue. Colours that a project holds are never changed.
pub fn class_colors(p: Palette) -> [Rgb; 9] {
    match p {
        // Light yellow, middle blue, dark purple, ...
        Palette::Standard => [
            [255, 214, 64],
            [48, 140, 255],
            [150, 40, 130],
            [120, 230, 190],
            [220, 70, 40],
            [235, 235, 235],
            [20, 110, 50],
            [255, 150, 190],
            [110, 80, 40],
        ],
        // The set of Okabe and Ito at full strength, with white and grey.
        Palette::Safe => [
            [240, 228, 66],
            [0, 114, 178],
            [204, 121, 167],
            [0, 158, 115],
            [213, 94, 0],
            [86, 180, 233],
            [230, 159, 0],
            [235, 235, 235],
            [90, 90, 90],
        ],
        Palette::Contrast => [
            [255, 255, 0],
            [60, 130, 255],
            [170, 0, 120],
            [0, 255, 170],
            [255, 60, 0],
            [255, 255, 255],
            [0, 130, 0],
            [255, 160, 200],
            [130, 70, 0],
        ],
        Palette::Grey => [[240; 3], [130; 3], [60; 3], [190; 3], [95; 3], [215; 3], [160; 3], [35; 3], [110; 3]],
    }
}

/// Colours of the counted objects in the pictures: picked, found, clump, rejected, selected, left
/// out by the surface rule. They are not stored, so they follow the palette at once.
pub fn object_colors(p: Palette) -> [[u8; 4]; 6] {
    match p {
        // Amber, pale, violet, grey, white, red.
        Palette::Standard => {
            [[255, 170, 20, 255], [190, 230, 240, 255], [196, 110, 255, 255], [120, 120, 130, 200], [255, 255, 255, 255], [235, 60, 60, 255]]
        }
        Palette::Safe => {
            [[240, 228, 66, 255], [86, 180, 233, 255], [204, 121, 167, 255], [110, 110, 110, 200], [255, 255, 255, 255], [213, 94, 0, 255]]
        }
        Palette::Contrast => {
            [[255, 255, 0, 255], [0, 200, 255, 255], [255, 0, 220, 255], [140, 140, 140, 200], [255, 255, 255, 255], [255, 60, 0, 255]]
        }
        Palette::Grey => {
            [[215, 215, 215, 255], [165, 165, 165, 255], [115, 115, 115, 255], [70, 70, 70, 200], [255, 255, 255, 255], [35, 35, 35, 255]]
        }
    }
}

/// The colour of the kept voxels of the step Mask in the pictures and in its histogram. Blue, far
/// from grey data; "Grey only" takes white.
pub fn mask_color(p: Palette) -> Color32 {
    match p {
        Palette::Standard => Color32::from_rgb(72, 138, 255),
        Palette::Safe => Color32::from_rgb(86, 180, 233),
        Palette::Contrast => Color32::from_rgb(0, 200, 255),
        Palette::Grey => Color32::WHITE,
    }
}

/// The tint of the voxels whose class "Use the neighbours" changed (step Check). No class has it from
/// the program, and it is far from the warning colour. "Grey only" takes black, which no class has.
pub fn changed_color(p: Palette) -> Color32 {
    match p {
        Palette::Standard => Color32::from_rgb(150, 210, 105),
        Palette::Safe => Color32::from_rgb(165, 60, 255),
        Palette::Contrast => Color32::from_rgb(210, 165, 255),
        Palette::Grey => Color32::BLACK,
    }
}

/// The style of the window that belongs to a palette: lighter text for "High contrast".
pub fn apply_to(ctx: &egui::Context, p: Palette) {
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        let base = egui::Visuals::dark();
        let strong = p == Palette::Contrast;
        s.visuals.widgets.noninteractive.fg_stroke.color = if strong { Color32::from_gray(240) } else { base.widgets.noninteractive.fg_stroke.color };
        s.visuals.widgets.inactive.fg_stroke.color = if strong { Color32::WHITE } else { base.widgets.inactive.fg_stroke.color };
        s.visuals.weak_text_color = strong.then_some(Color32::from_gray(205));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red, green and blue as amounts of light (0 to 1): the inverse of the sRGB curve.
    fn light(c: Color32) -> [f64; 3] {
        [c.r(), c.g(), c.b()].map(|v| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
    }

    /// What a person sees without one type of cone cell: the matrices of Machado, Oliveira and
    /// Fernandes (2009) for a severity of 1, applied to the amounts of light.
    const VISION: [(&str, [[f64; 3]; 3]); 4] = [
        ("all three cones", [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        ("protanopia", [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]]),
        ("deuteranopia", [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]]),
        ("tritanopia", [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]]),
    ];

    /// CIE L*a*b* (white D65) of a colour as seen with the given cone matrix.
    fn lab(c: Color32, m: &[[f64; 3]; 3]) -> [f64; 3] {
        let l = light(c);
        let [r, g, b] = [0, 1, 2].map(|i| (m[i][0] * l[0] + m[i][1] * l[1] + m[i][2] * l[2]).clamp(0.0, 1.0));
        let f = |t: f64| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
        let x = f((0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047);
        let y = f(0.2126729 * r + 0.7151522 * g + 0.0721750 * b);
        let z = f((0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883);
        [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
    }

    /// The colour difference dE*ab of 1976: the straight distance in L*a*b*.
    fn difference(a: Color32, b: Color32, m: &[[f64; 3]; 3]) -> f64 {
        let (a, b) = (lab(a, m), lab(b, m));
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
    }

    /// The smallest difference over all kinds of colour vision, and for which one it is.
    fn worst(a: Color32, b: Color32) -> (f64, &'static str) {
        VISION.iter().map(|(n, m)| (difference(a, b, m), *n)).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap()
    }

    /// Smallest allowed difference between the warning colour and any colour of the program.
    ///
    /// A difference dE*ab of about 2.3 is just noticeable for large patches side by side (Mahy and
    /// others, 1994). Small marks need more: for signs and letters of about a third of a degree,
    /// the size of the warnings on a desktop screen, it is of the order of 10 (the size model of
    /// Stone and others, 2014). Twice that value, 20, is seen at a glance, also without a direct
    /// comparison and on a screen that is not calibrated.
    const FAR_FROM_WARN: f64 = 20.0;

    #[test]
    fn no_colour_comes_near_the_warning_colour_for_any_kind_of_colour_vision() {
        for p in Palette::ALL {
            let mut nearest = (f64::INFINITY, String::new());
            // The header, the pointed-at header, and the light version for text and bars; of a
            // group the bar and the heading.
            let sections = TABLE.iter().map(|s| (s, [s.color(p), crate::sections::hover_color(s.color(p)), tint(s.color(p))]));
            let groups = GROUPS.iter().map(|s| (s, [s.color(p), s.color(p), heading(s.color(p))]));
            for (s, colors) in sections.chain(groups) {
                for (what, c) in ["", " under the pointer", " as light text"].into_iter().zip(colors) {
                    let (d, vision) = worst(c, WARN);
                    assert!(d >= FAR_FROM_WARN, "{}: {}{what} is only {d:.1} from the warning colour with {vision}", p.label(), s.name);
                    if d < nearest.0 {
                        nearest = (d, format!("{}{what}, {vision}", s.name));
                    }
                }
            }
            assert!(worst(mask_color(p), WARN).0 >= FAR_FROM_WARN, "{}: the mask", p.label());
            println!("{}: nearest to the warning colour is {} with {:.1}", p.label(), nearest.1, nearest.0);
        }
        // The measure does find a colour that is too near: the orange of Okabe and Ito.
        assert!(worst(Color32::from_rgb(230, 159, 0), WARN).0 < FAR_FROM_WARN);
    }

    #[test]
    fn the_tint_of_changed_voxels_is_no_class_and_no_warning() {
        for p in Palette::ALL {
            let tint = changed_color(p);
            assert!(worst(tint, WARN).0 >= FAR_FROM_WARN, "{}: the warning colour", p.label());
            for c in class_colors(p) {
                // The greys of "Grey only" have less room between them.
                let need = if p == Palette::Grey { 12.0 } else { FAR_FROM_WARN };
                let (d, vision) = worst(tint, Color32::from_rgb(c[0], c[1], c[2]));
                assert!(d >= need, "{}: class {c:?} is only {d:.1} away with {vision}", p.label());
            }
        }
    }

    #[test]
    fn neighbours_differ_without_red_green_or_blue_vision() {
        // Sections of one group: at least 6, more than twice a just noticeable difference; and
        // sections that touch each other at least 12.
        for p in [Palette::Safe, Palette::Contrast] {
            for group in TOGETHER {
                for (i, a) in group.iter().enumerate() {
                    for (j, b) in group.iter().enumerate().skip(i + 1) {
                        let (d, vision) = worst(color_in(p, a), color_in(p, b));
                        let need = if j == i + 1 { 12.0 } else { 6.0 };
                        assert!(d >= need, "{}: {a} and {b} differ by {d:.1} with {vision}", p.label());
                    }
                }
            }
        }
    }

    #[test]
    fn grey_only_has_no_colour() {
        for s in TABLE.iter().chain(&GROUPS) {
            let c = s.color(Palette::Grey);
            assert!(c.r() == c.g() && c.g() == c.b(), "{}", s.name);
        }
        assert!(class_colors(Palette::Grey).iter().all(|c| c[0] == c[1] && c[1] == c[2]));
        assert!(object_colors(Palette::Grey).iter().all(|c| c[0] == c[1] && c[1] == c[2]));
    }

    #[test]
    fn class_colours_differ_in_every_palette() {
        for p in Palette::ALL {
            let c = class_colors(p);
            for (i, a) in c.iter().enumerate() {
                assert!(!c[i + 1..].contains(a), "{}", p.label());
            }
            // The first three can be told apart without colour vision: by lightness alone.
            let l = |c: [u8; 3]| lab(Color32::from_rgb(c[0], c[1], c[2]), &VISION[0].1)[0];
            for (a, b) in [(0, 1), (1, 2), (0, 2)] {
                assert!((l(c[a]) - l(c[b])).abs() >= 14.0, "{}: classes {a} and {b}", p.label());
            }
        }
    }

    #[test]
    fn names_in_the_settings_file() {
        for p in Palette::ALL {
            assert_eq!(Palette::from_key(p.key()), p);
        }
        assert_eq!(Palette::from_key("something else"), Palette::Standard);
    }
}
