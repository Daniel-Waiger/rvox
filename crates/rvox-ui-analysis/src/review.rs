//! The review queue (objects the program is not sure about) and the table of all objects.

use crate::common::{Icon, finite_or, hint, mark_line, rgb, short, sideways, thousands};
use egui::{Key, Ui, vec2};
use rvox_core::{BorderNote, ObjectState};
use rvox_ui_help::tip;
use std::cmp::Ordering;

/// One object that waits for a look.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ReviewItem {
    pub id: u32,
    /// Class name, for example "particle" or "clump".
    pub class: String,
    pub diameter_um: f64,
    /// How sure the program is, 0 to 1.
    pub confidence: f32,
    /// Number of single objects the program thinks this one stands for.
    pub count: u32,
    pub border: BorderNote,
}

/// What the program knows: the queue, least certain first.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ReviewView {
    pub queue: Vec<ReviewItem>,
    /// The mark "I checked this count": `None` hides the box (nothing to check, or single
    /// objects were decided already), `Some(value)` shows it.
    pub checked: Option<bool>,
}

/// What the user chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewState {
    pub selected: Option<u32>,
    /// Place of the selected object in the queue; used to move on when it leaves the queue.
    pub place: usize,
    /// The N of "It is N".
    pub n: u32,
}

impl Default for ReviewState {
    fn default() -> Self {
        Self { selected: None, place: 0, n: 2 }
    }
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewAction {
    /// Show this object in the views.
    Show(u32),
    Accept(u32),
    Reject(u32),
    /// The object stands for this many particles (1 = it is one).
    SetCount(u32, u32),
    /// The user says that the whole count is right (true), or takes that back.
    SetChecked(bool),
}

/// Words for the relation of an object to the block borders; `None` for an object inside a block.
pub fn border_note(b: BorderNote) -> Option<&'static str> {
    match b {
        BorderNote::Inside => None,
        BorderNote::NearBorder => Some("near a block border"),
        BorderNote::Reprocessed => Some("large, processed again"),
        BorderNote::Piece => Some("piece of a very large object"),
    }
}

/// The list line of one object.
fn item_line(i: &ReviewItem) -> String {
    let class = if i.class.is_empty() { "object" } else { &i.class };
    // "×5": the program thinks that 5 particles lie together here (estimated from the volume).
    let count = if i.count > 1 { format!(" ×{}", i.count) } else { String::new() };
    let sure = finite_or(f64::from(i.confidence), 0.0).clamp(0.0, 1.0);
    format!("#{}  {class}{count}  ·  {} µm  ·  {sure:.2}", i.id, short(i.diameter_um, 1))
}

/// The review queue. Keys: A accepts, R rejects the selected object.
pub fn review_panel(ui: &mut Ui, view: &ReviewView, state: &mut ReviewState) -> Option<ReviewAction> {
    let mut action = None;
    state.n = state.n.clamp(2, 999);
    if view.queue.is_empty() {
        state.selected = None;
        hint(ui, "Nothing to review. Objects that the program is not sure about appear here.");
        if let Some(mut checked) = view.checked
            && tip(ui.checkbox(&mut checked, "I checked this count"), "count.review.checked").changed()
        {
            return Some(ReviewAction::SetChecked(checked));
        }
        return None;
    }
    // The selected object left the queue: take the one that moved into its place.
    if let Some(id) = state.selected {
        match view.queue.iter().position(|i| i.id == id) {
            Some(place) => state.place = place,
            None => {
                state.place = state.place.min(view.queue.len() - 1);
                let next = view.queue[state.place].id;
                state.selected = Some(next);
                action = Some(ReviewAction::Show(next));
            }
        }
    }
    hint(ui, &format!("Least certain first ({} left). Keys: A accept, R reject.", view.queue.len()));
    let row_height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt("rvox_review_queue").max_height(220.0).min_scrolled_height(220.0).auto_shrink([false, true]).show_rows(ui, row_height, view.queue.len(), |ui, range| {
        for place in range {
            let Some(item) = view.queue.get(place) else { continue };
            let text = item_line(item);
            let note = border_note(item.border);
            let button = egui::Button::selectable(state.selected == Some(item.id), text).right_text(if note.is_some() { "border" } else { "" }).truncate();
            let r = ui.add_sized(vec2(ui.available_width(), row_height), button);
            let r = rvox_ui_help::tip_with(r, "count.review.row", note.unwrap_or(""));
            if r.clicked() {
                state.selected = Some(item.id);
                state.place = place;
                action = Some(ReviewAction::Show(item.id));
            }
        }
    });
    let Some(item) = state.selected.and_then(|id| view.queue.iter().find(|i| i.id == id)) else {
        hint(ui, "Select an object to decide about it.");
        return action;
    };
    let id = item.id;
    ui.separator();
    ui.add(egui::Label::new(egui::RichText::new(item_line(item)).strong()).wrap());
    if let Some(note) = border_note(item.border) {
        mark_line(ui, Icon::Warn, note);
    }
    ui.horizontal_wrapped(|ui| {
        if tip(ui.button("Accept (A)"), "count.review.accept").clicked() {
            action = Some(ReviewAction::Accept(id));
        }
        if tip(ui.button("Reject (R)"), "count.review.reject").clicked() {
            action = Some(ReviewAction::Reject(id));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if tip(ui.button("It is one"), "count.review.one").clicked() {
            action = Some(ReviewAction::SetCount(id, 1));
        }
        if tip(ui.button(format!("It is {}", state.n)), "count.review.n").clicked() {
            action = Some(ReviewAction::SetCount(id, state.n));
        }
        tip(ui.add(egui::DragValue::new(&mut state.n).range(2..=999).speed(0.05).prefix("N = ")), "count.review.n");
    });
    if !ui.ctx().egui_wants_keyboard_input() {
        let (a, r) = ui.input(|i| (!i.modifiers.any() && i.key_pressed(Key::A), !i.modifiers.any() && i.key_pressed(Key::R)));
        if a {
            action = Some(ReviewAction::Accept(id));
        } else if r {
            action = Some(ReviewAction::Reject(id));
        }
    }
    action
}

/// One row of the object table.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ObjectRow {
    pub id: u32,
    pub class: String,
    /// Colour of the class.
    pub color: [u8; 3],
    pub diameter_um: f64,
    pub volume_um3: f64,
    pub sphericity: f64,
    /// Number of particles the object stands for.
    pub count: u32,
    pub region: String,
    pub confidence: f32,
    pub state: ObjectState,
}

/// A column of the object table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ObjectColumn {
    #[default]
    Id,
    Class,
    Diameter,
    Volume,
    Sphericity,
    Count,
    Region,
    Confidence,
    State,
}

impl ObjectColumn {
    /// Column, header, width in points.
    const ALL: [(ObjectColumn, &str, f32); 9] = [
        (ObjectColumn::Id, "id", 52.0),
        (ObjectColumn::Class, "Class", 100.0),
        (ObjectColumn::Diameter, "Diameter µm", 86.0),
        (ObjectColumn::Volume, "Volume µm³", 92.0),
        (ObjectColumn::Sphericity, "Sphericity", 76.0),
        (ObjectColumn::Count, "Count", 50.0),
        (ObjectColumn::Region, "Region", 90.0),
        (ObjectColumn::Confidence, "Confidence", 80.0),
        (ObjectColumn::State, "State", 110.0),
    ];
}

/// The sort order and the selected object of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectTableState {
    pub sort: ObjectColumn,
    pub ascending: bool,
    pub selected: Option<u32>,
}

impl Default for ObjectTableState {
    fn default() -> Self {
        Self { sort: ObjectColumn::Id, ascending: true, selected: None }
    }
}

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectTableAction {
    /// Show this object in the views.
    Select(u32),
}

/// The state of an object in words.
pub fn state_text(s: ObjectState) -> &'static str {
    match s {
        ObjectState::Found => "found",
        ObjectState::Picked => "picked by you",
        ObjectState::NeedsReview => "review",
        ObjectState::Accepted => "accepted",
        ObjectState::Rejected => "rejected",
    }
}

fn state_icon(s: ObjectState) -> Icon {
    match s {
        ObjectState::Found | ObjectState::Picked | ObjectState::Accepted => Icon::Check,
        ObjectState::NeedsReview => Icon::Warn,
        ObjectState::Rejected => Icon::Dash,
    }
}

/// Order two numbers. A value that is not a number comes last in both directions.
fn numbers(a: f64, b: f64, ascending: bool) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) if ascending => a.total_cmp(&b),
        (false, false) => b.total_cmp(&a),
    }
}

/// The order of the rows for a column: indices into `rows`. Rows with equal values keep the
/// order of their ids.
pub fn sort_rows(rows: &[ObjectRow], column: ObjectColumn, ascending: bool) -> Vec<usize> {
    let turn = |o: Ordering| if ascending { o } else { o.reverse() };
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&i, &j| {
        let (a, b) = (&rows[i], &rows[j]);
        let by_column = match column {
            ObjectColumn::Id => turn(a.id.cmp(&b.id)),
            ObjectColumn::Class => turn(a.class.cmp(&b.class)),
            ObjectColumn::Diameter => numbers(a.diameter_um, b.diameter_um, ascending),
            ObjectColumn::Volume => numbers(a.volume_um3, b.volume_um3, ascending),
            ObjectColumn::Sphericity => numbers(a.sphericity, b.sphericity, ascending),
            ObjectColumn::Count => turn(a.count.cmp(&b.count)),
            ObjectColumn::Region => turn(a.region.cmp(&b.region)),
            ObjectColumn::Confidence => numbers(a.confidence.into(), b.confidence.into(), ascending),
            ObjectColumn::State => turn(state_text(a.state).cmp(state_text(b.state))),
        };
        by_column.then_with(|| a.id.cmp(&b.id))
    });
    order
}

/// One cell of fixed width.
fn cell<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let height = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
        add(ui)
    })
    .inner
}

fn object_row(ui: &mut Ui, r: &ObjectRow, selected: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        for (column, _, width) in ObjectColumn::ALL {
            cell(ui, width, |ui| match column {
                ObjectColumn::Id => {
                    clicked = tip(ui.add(egui::Button::selectable(selected, r.id.to_string())), "count.table.row").clicked();
                }
                ObjectColumn::Class => {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 9.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, rgb(r.color));
                    ui.add(egui::Label::new(&r.class).truncate());
                }
                ObjectColumn::Diameter => {
                    ui.label(short(r.diameter_um, 1));
                }
                ObjectColumn::Volume => {
                    let v = finite_or(r.volume_um3, -1.0);
                    ui.label(if v < 0.0 { "-".to_string() } else if v >= 100.0 { thousands(v.round() as u64) } else { short(v, 1) });
                }
                ObjectColumn::Sphericity => {
                    ui.label(if r.sphericity.is_finite() { format!("{:.2}", r.sphericity) } else { "-".into() });
                }
                ObjectColumn::Count => {
                    ui.label(r.count.to_string());
                }
                ObjectColumn::Region => {
                    ui.add(egui::Label::new(if r.region.is_empty() { "-" } else { &r.region }).truncate());
                }
                ObjectColumn::Confidence => {
                    ui.label(if r.confidence.is_finite() { format!("{:.2}", r.confidence) } else { "-".into() });
                }
                ObjectColumn::State => {
                    mark_line(ui, state_icon(r.state), state_text(r.state));
                }
            });
        }
    });
    clicked
}

/// A small triangle beside the column that sorts the table: point up = small values first.
fn sort_arrow(ui: &mut Ui, ascending: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
    let c = rect.center();
    let up = if ascending { -1.0 } else { 1.0 };
    let points = vec![c + vec2(0.0, 3.0 * up), c + vec2(-3.5, -2.5 * up), c + vec2(3.5, -2.5 * up)];
    ui.painter().add(egui::Shape::convex_polygon(points, ui.visuals().strong_text_color(), egui::Stroke::NONE));
}

/// All objects, sortable by each column.
pub fn object_table(ui: &mut Ui, rows: &[ObjectRow], state: &mut ObjectTableState) -> Option<ObjectTableAction> {
    let mut action = None;
    if rows.is_empty() {
        hint(ui, "No objects yet. Count or pick objects first.");
        return None;
    }
    sideways(ui, "rvox_object_table", |ui| {
        ui.horizontal(|ui| {
            for (column, name, width) in ObjectColumn::ALL {
                cell(ui, width, |ui| {
                    let active = state.sort == column;
                    let header = egui::Button::new(egui::RichText::new(name).small().strong()).frame(false);
                    if tip(ui.add(header), "count.table.sort").clicked() {
                        state.ascending = if active { !state.ascending } else { true };
                        state.sort = column;
                    }
                    if active {
                        sort_arrow(ui, state.ascending);
                    }
                });
            }
        });
        ui.separator();
        let order = sort_rows(rows, state.sort, state.ascending);
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().id_salt("rvox_object_rows").min_scrolled_height(240.0).auto_shrink([false, true]).show_rows(ui, height, order.len(), |ui, range| {
            for k in range {
                let Some(r) = order.get(k).and_then(|&i| rows.get(i)) else { continue };
                if object_row(ui, r, state.selected == Some(r.id)) {
                    state.selected = Some(r.id);
                    action = Some(ObjectTableAction::Select(r.id));
                }
            }
        });
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u32, class: &str, d: f64) -> ObjectRow {
        ObjectRow { id, class: class.into(), diameter_um: d, ..Default::default() }
    }

    #[test]
    fn sorting_of_the_table() {
        let rows = [row(3, "clump", 40.0), row(1, "particle", f64::NAN), row(2, "particle", 25.0), row(4, "debris", 25.0)];
        let ids = |c, asc| sort_rows(&rows, c, asc).into_iter().map(|i| rows[i].id).collect::<Vec<_>>();
        assert_eq!(ids(ObjectColumn::Id, true), [1, 2, 3, 4]);
        assert_eq!(ids(ObjectColumn::Id, false), [4, 3, 2, 1]);
        // Equal values by id; the value that is not a number is last both ways.
        assert_eq!(ids(ObjectColumn::Diameter, true), [2, 4, 3, 1]);
        assert_eq!(ids(ObjectColumn::Diameter, false), [3, 2, 4, 1]);
        assert_eq!(ids(ObjectColumn::Class, true), [3, 4, 1, 2]);
        assert_eq!(ids(ObjectColumn::Class, false), [1, 2, 4, 3]);
        assert!(sort_rows(&[], ObjectColumn::Id, true).is_empty());
    }

    #[test]
    fn item_lines() {
        let i = ReviewItem { id: 7, class: "clump".into(), diameter_um: 44.9, confidence: 0.66, count: 5, border: BorderNote::NearBorder };
        assert_eq!(item_line(&i), "#7  clump ×5  ·  44.9 µm  ·  0.66");
        assert_eq!(border_note(i.border), Some("near a block border"));
        assert_eq!(border_note(BorderNote::Inside), None);
    }
}
