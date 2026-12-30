//! Small pieces shared by the panels: status marks, colour swatches, number formats.

use egui::{Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, vec2};
use rvox_ui_help::{tip, tip_with};

/// Good / done.
pub const GREEN: Color32 = Color32::from_rgb(0x53, 0xc5, 0x56);
/// Look at this: the one colour for warnings, always with a sign and a text.
pub const AMBER: Color32 = rvox_ui_help::WARN;
/// Running.
pub const BLUE: Color32 = Color32::from_rgb(0x6c, 0xb6, 0xff);
/// Not usable.
pub const RED: Color32 = rvox_ui_help::ERROR;
/// Not there yet.
pub const GREY: Color32 = Color32::from_rgb(0xa8, 0xa8, 0xa8);
/// Fill of a status mark that is done.
pub const DONE_FILL: Color32 = Color32::from_rgb(0x1d, 0x6b, 0x5f);

/// How the stored result (the segmentation and its count) of a scan stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ResultMark {
    /// No result yet.
    #[default]
    None,
    /// Made with the classifier and the rules in force.
    Current,
    /// Made with an older classifier or other rules.
    Older,
    /// A run is going. `percent` when the program knows how far it is.
    Running { percent: Option<u8> },
}

/// How far the check of a count by the user is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ReviewMark {
    #[default]
    None,
    /// Started; `left` objects still wait (0 when the number is not known).
    InProgress { left: u32 },
    Done,
}

impl ResultMark {
    /// Words for the user.
    pub fn text(self) -> String {
        match self {
            ResultMark::None => "no result".into(),
            ResultMark::Current => "current".into(),
            ResultMark::Older => "older".into(),
            ResultMark::Running { percent: None } => "running".into(),
            ResultMark::Running { percent: Some(p) } => format!("running, {} %", p.min(100)),
        }
    }
    pub(crate) fn icon(self) -> Icon {
        match self {
            ResultMark::None => Icon::Dash,
            ResultMark::Current => Icon::Check,
            ResultMark::Older => Icon::Warn,
            ResultMark::Running { .. } => Icon::Running,
        }
    }
}

impl ReviewMark {
    /// Words for the user.
    pub fn text(self) -> String {
        match self {
            ReviewMark::None => "not yet".into(),
            ReviewMark::InProgress { left: 0 } => "in progress".into(),
            ReviewMark::InProgress { left } => format!("{left} to review"),
            ReviewMark::Done => "reviewed".into(),
        }
    }
    pub(crate) fn icon(self) -> Icon {
        match self {
            ReviewMark::None => Icon::Dash,
            ReviewMark::InProgress { .. } => Icon::Warn,
            ReviewMark::Done => Icon::Check,
        }
    }
}

/// Work that is going on: what it is and how far it is (0 to 1, `None` = unknown).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RunView {
    pub label: String,
    pub fraction: Option<f32>,
}

/// A small painted status symbol. Painted, not typed, so that no font has to hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
    Check,
    Warn,
    Cross,
    Dash,
    Running,
}

impl Icon {
    pub(crate) fn color(self) -> Color32 {
        match self {
            Icon::Check => GREEN,
            Icon::Warn => AMBER,
            Icon::Cross => RED,
            Icon::Dash => GREY,
            Icon::Running => BLUE,
        }
    }
}

const ICON_SIZE: f32 = 12.0;

pub(crate) fn icon(ui: &mut Ui, i: Icon) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(ICON_SIZE), Sense::hover());
    paint_icon(ui.painter(), rect, i);
    resp
}

pub(crate) fn paint_icon(p: &egui::Painter, rect: Rect, i: Icon) {
    let s = Stroke::new(1.8, i.color());
    let at = |x: f32, y: f32| Pos2::new(rect.left() + x / ICON_SIZE * rect.width(), rect.top() + y / ICON_SIZE * rect.height());
    match i {
        Icon::Check => {
            p.add(Shape::line(vec![at(2.0, 6.0), at(5.0, 9.0), at(10.0, 3.0)], s));
        }
        Icon::Warn => {
            rvox_ui_help::paint_warn_sign(p, rect, i.color());
        }
        Icon::Cross => {
            p.line_segment([at(3.0, 3.0), at(9.0, 9.0)], s);
            p.line_segment([at(9.0, 3.0), at(3.0, 9.0)], s);
        }
        Icon::Dash => {
            p.line_segment([at(3.0, 6.0), at(9.0, 6.0)], s);
        }
        Icon::Running => {
            // Three quarters of a circle.
            let points: Vec<Pos2> = (0..=18)
                .map(|k| {
                    let a = k as f32 / 18.0 * 1.5 * std::f32::consts::PI - std::f32::consts::FRAC_PI_2;
                    at(6.0 + 4.0 * a.cos(), 6.0 + 4.0 * a.sin())
                })
                .collect();
            p.add(Shape::line(points, s));
        }
    }
}

/// Icon followed by a text, on one line.
pub(crate) fn mark_line(ui: &mut Ui, i: Icon, text: &str) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        icon(ui, i);
        ui.label(text);
    })
    .response
}

pub(crate) fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A small square of a group or class colour.
pub(crate) fn swatch(ui: &mut Ui, c: [u8; 3]) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, rgb(c));
    resp
}

/// The one line that says what to do first, shown in place of an empty list.
pub(crate) fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(text).wrap());
}

/// A name on the left and a value that wraps on the right.
pub(crate) fn field(ui: &mut Ui, name: &str, value: impl Into<egui::WidgetText>) -> Response {
    let value = value.into().strong();
    ui.horizontal_top(|ui| {
        let width = (ui.available_width() * 0.36).min(112.0);
        ui.allocate_ui_with_layout(vec2(width, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Min), |ui| {
            ui.set_min_width(width);
            ui.add(egui::Label::new(name).wrap());
        });
        ui.add(egui::Label::new(value).wrap());
    })
    .response
}

/// A progress bar with a Cancel button. True when Cancel was clicked.
pub(crate) fn run_row(ui: &mut Ui, run: &RunView, cancel_topic: &str) -> bool {
    ui.add(egui::Label::new(&run.label).wrap());
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 70.0).max(40.0);
        let bar = match run.fraction.filter(|f| f.is_finite()) {
            Some(f) => {
                let f = f.clamp(0.0, 1.0);
                egui::ProgressBar::new(f).text(format!("{:.0}%", f * 100.0))
            }
            None => egui::ProgressBar::new(0.0).text("...").animate(true),
        };
        ui.add(bar.desired_width(width));
        tip(ui.button("Cancel"), cancel_topic).clicked()
    })
    .inner
}

/// The line under the tooltip of a control that is off because of the read-only mode.
pub const READ_ONLY_REASON: &str = "Off: the project is open read-only.";

fn read_only_id() -> egui::Id {
    egui::Id::unique("rvox_analysis_read_only")
}

/// Say whether the open project is read-only. The program calls this once per frame; the
/// panels then keep every control that changes the project off.
pub fn set_read_only(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(read_only_id(), on));
}

/// The open project is read-only.
pub fn read_only(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(read_only_id())).unwrap_or(false)
}

/// [`tip`] for a control that changes the project: in the read-only mode the tooltip also
/// says why the control is off.
pub fn write_tip(response: Response, topic: &str) -> Response {
    let reason = if read_only(&response.ctx) { READ_ONLY_REASON } else { "" };
    tip_with(response, topic, reason)
}

/// Add a control that changes the project: it is off when `enabled` is false, and when the
/// project is read-only (with the reason in its tooltip).
pub fn write_control(ui: &mut Ui, enabled: bool, widget: impl egui::Widget, topic: &str) -> Response {
    let on = enabled && !read_only(ui.ctx());
    write_tip(ui.add_enabled(on, widget), topic)
}

/// An amber box with a warning sign around a text that the user should not miss.
pub(crate) fn warning_box(ui: &mut Ui, text: &str) -> Response {
    egui::Frame::new()
        .fill(Color32::from_rgb(58, 46, 18))
        .stroke(Stroke::new(1.0, AMBER))
        .corner_radius(3.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                icon(ui, Icon::Warn);
                ui.add(egui::Label::new(egui::RichText::new(text).color(Color32::from_gray(235))).wrap());
            });
        })
        .response
}

/// The warning that a scan has another grey scale than the training scans.
pub fn grey_warning(ui: &mut Ui, text: &str) {
    tip(warning_box(ui, text), "train.grey");
}

/// The warning for groups of these sizes (scans in each group), when they are too small for a
/// p-value below 0.05: the sizes, then the note of the Compare tab (the same function of
/// `rvox-stats` makes it). `before` starts the line, for example "Now:".
pub fn group_size_note(before: &str, sizes: &[usize]) -> Option<String> {
    let warning = rvox_stats::group_size_warning(sizes)?;
    let list: Vec<String> = sizes.iter().filter(|&&n| n > 0).map(ToString::to_string).collect();
    Some(format!("{before} {} scans. {warning}", list.join(", ")))
}

/// Height kept free under a table for the scroll bar, which egui draws over the content.
const SCROLL_ROOM: f32 = 10.0;

/// A table that scrolls sideways when it is wider than the panel. The scroll bar does not
/// cover the last row.
pub(crate) fn sideways(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::horizontal().id_salt(id).auto_shrink([false, true]).show(ui, |ui| {
        add(ui);
        ui.add_space(SCROLL_ROOM);
    });
}

/// `v` when it is finite, else `other`.
pub(crate) fn finite_or(v: f64, other: f64) -> f64 {
    if v.is_finite() { v } else { other }
}

/// A whole number with a space between groups of three digits: 17730 gives "17 730".
/// The space does not break a line.
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out
}

/// A number with its noun, for one or for many: "1 scan", "3 scans", "17 730 voxels".
pub(crate) fn counted(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

/// A number with at most `decimals` places and no zeros at the end: 2.50 gives "2.5".
/// A value that is not finite gives "-".
pub fn short(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let s = format!("{v:.decimals$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// A share as percent, with one decimal below 10 %: 0.314 gives "31 %", 0.0213 "2.1 %", and a share
/// that is there but too small for that "under 0.1 %".
pub fn share_text(share: f64) -> String {
    let percent = finite_or(share, 0.0).clamp(0.0, 1.0) * 100.0;
    if percent > 0.0 && percent < 0.05 {
        "under 0.1 %".into()
    } else if percent < 9.95 {
        format!("{} %", short(percent, 1))
    } else {
        format!("{percent:.0} %")
    }
}

/// A voxel size in micrometres with two places ("2.50"); "-" when it is not a positive number.
pub fn voxel_text(um: f64) -> String {
    if um.is_finite() && um > 0.0 { format!("{um:.2}") } else { "-".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_texts() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(17730), "17\u{a0}730");
        assert_eq!(thousands(1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(short(2.5, 2), "2.5");
        assert_eq!(short(10.0, 2), "10");
        assert_eq!(short(-0.0001, 2), "0");
        assert_eq!(short(f64::NAN, 2), "-");
        assert_eq!([0.314, 0.0213, 0.0, 0.0001, 0.0997, 1.0, f64::NAN].map(share_text), ["31 %", "2.1 %", "0 %", "under 0.1 %", "10 %", "100 %", "0 %"]);
        assert_eq!(voxel_text(2.5), "2.50");
        assert_eq!(voxel_text(0.0), "-");
        assert_eq!(counted(1, "scan", "scans"), "1 scan");
        assert_eq!(counted(0, "scan", "scans"), "0 scans");
        assert_eq!(counted(17730, "voxel", "voxels"), "17\u{a0}730 voxels");
    }

    #[test]
    fn small_groups_give_a_note() {
        let note = group_size_note("Now:", &[3, 0, 3]).unwrap();
        assert!(note.starts_with("Now: 3, 3 scans. With 3 and 3 specimens the smallest possible exact p is 0.1:"), "{note}");
        assert_eq!(group_size_note("Now:", &[4, 4]), None);
        assert_eq!(group_size_note("Now:", &[2]), None);
    }

    #[test]
    fn mark_texts() {
        assert_eq!(ResultMark::Running { percent: Some(200) }.text(), "running, 100 %");
        assert_eq!(ReviewMark::InProgress { left: 12 }.text(), "12 to review");
        assert_eq!(ReviewMark::Done.text(), "reviewed");
    }
}
