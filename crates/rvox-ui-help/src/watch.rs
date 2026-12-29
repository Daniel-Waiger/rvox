//! What the user did with the controls: one place for the run log of the program. Every control
//! with a help topic passes through [`crate::tip`], which notes a click or a new value here. The
//! words and values come from the description that egui makes of each widget for screen readers,
//! so no control needs code of its own.

use egui::accesskit::{Role, Toggled};
use egui::{Context, Id, Response};
use std::collections::HashMap;

/// What happened with a control.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// `on`: the state of a check box after the click.
    Click { label: String, on: Option<bool> },
    /// The value of a slider, a number field or a text field changed. `old`: the value in the
    /// frame before, when it is known. A drag gives one of these for each frame.
    Value { old: Option<String>, new: String },
}

/// One use of a control.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub topic: String,
    pub id: Id,
    /// The index of egui's own output event for the same click or change, when there is one.
    pub event: Option<usize>,
    pub what: What,
}

#[derive(Clone, Default)]
struct Watch {
    on: bool,
    uses: Vec<Use>,
    values: HashMap<Id, String>,
}

fn watch_id() -> Id {
    Id::unique("rvox_ui_help_watch")
}

/// Note what the user does with the controls. [`take_uses`] must then be called in every frame.
pub fn record_uses(ctx: &Context) {
    ctx.enable_accesskit();
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Watch>(watch_id()).on = true);
}

/// The uses since the last call.
pub fn take_uses(ctx: &Context) -> Vec<Use> {
    ctx.data_mut(|d| std::mem::take(&mut d.get_temp_mut_or_default::<Watch>(watch_id()).uses))
}

fn recording(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Watch>(watch_id()).on)
}

pub(crate) fn note_click(ctx: &Context, topic: &str, label: &str) {
    if !recording(ctx) {
        return;
    }
    let u = Use { topic: topic.to_string(), id: Id::unique(topic), event: None, what: What::Click { label: label.to_string(), on: None } };
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Watch>(watch_id()).uses.push(u));
}

pub(crate) fn note(resp: &Response, topic: &str) {
    let ctx = &resp.ctx;
    if !recording(ctx) {
        return;
    }
    let node = ctx.accesskit_node_builder(resp.id, |n| {
        (n.role(), n.label().map(str::to_string), n.value().map(str::to_string), n.numeric_value(), n.toggled())
    });
    let (role, label, text, number, toggled) = node.unwrap_or((Role::Unknown, None, None, None, None));
    let value = match role {
        Role::Slider | Role::SpinButton => number.map(number_text),
        Role::TextInput | Role::MultilineTextInput => Some(text.unwrap_or_default()),
        _ => None,
    };
    let what = match value {
        Some(new) => {
            let old = ctx.data_mut(|d| d.get_temp_mut_or_default::<Watch>(watch_id()).values.insert(resp.id, new.clone()));
            if !resp.changed() || old.as_ref() == Some(&new) {
                return;
            }
            What::Value { old, new }
        }
        None if resp.clicked() => {
            What::Click { label: label.clone().unwrap_or_default(), on: (role == Role::CheckBox).then(|| toggled == Some(Toggled::True)) }
        }
        None => return,
    };
    // egui made its event for this widget just before: claim it, so that it is not written twice.
    let event = ctx.output(|o| {
        let last = o.events.len().checked_sub(1)?;
        let info = o.events[last].widget_info();
        let same = match &what {
            What::Click { .. } => label.is_some() && info.label == label,
            What::Value { .. } => true,
        };
        same.then_some(last)
    });
    let u = Use { topic: topic.to_string(), id: resp.id, event, what };
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Watch>(watch_id()).uses.push(u));
}

/// A number as a person writes it: at most four places after the point.
fn number_text(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};

    #[test]
    fn clicks_and_values_are_noted() {
        let ctx = Context::default();
        record_uses(&ctx);
        let (mut on, mut x) = (false, 1.0_f32);
        let mut at = (Pos2::ZERO, Pos2::ZERO);
        let mut all = Vec::new();
        let mut frame = |events: Vec<Event>, at: &mut (Pos2, Pos2)| {
            let mut out = ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
                at.0 = crate::tip(ui.checkbox(&mut on, "Box"), "menu.view.box").rect.center();
                let r = crate::tip(ui.add(egui::Slider::new(&mut x, 0.0..=10.0)), "render.quality");
                at.1 = r.rect.left_center() + egui::vec2(60.0, 0.0);
            });
            out.textures_delta.clear();
            all.extend(take_uses(&ctx));
        };
        frame(vec![], &mut at);
        frame(vec![], &mut at);
        for pos in [at.0, at.1] {
            let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            frame(vec![Event::PointerMoved(pos)], &mut at);
            frame(vec![button(true)], &mut at);
            frame(vec![button(false)], &mut at);
            frame(vec![], &mut at);
        }
        assert!(all.iter().any(|u| u.topic == "menu.view.box" && u.what == What::Click { label: "Box".into(), on: Some(true) } && u.event.is_some()), "{all:?}");
        assert!(all.iter().any(|u| u.topic == "render.quality" && matches!(&u.what, What::Value { old: Some(o), new } if o == "1" && new != "1")), "{all:?}");
    }

    #[test]
    fn numbers() {
        assert_eq!(number_text(2.0), "2");
        assert_eq!(number_text(0.123456), "0.1235");
        assert_eq!(number_text(-0.0), "0");
    }
}
