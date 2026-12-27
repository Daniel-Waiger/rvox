//! The rules of the 3-D prediction, without a window or a graphics card: which colours the 3D
//! view draws, which classes are shown, and whether a prediction is current.

use rvox_core::ClassDef;
use rvox_ui_analysis::OverlayChoice;
use std::collections::BTreeMap;

/// Which colours the 3D view draws. The renderer has room for one overlay, the counted objects
/// or the prediction. The newest action wins, and the user can choose.
#[derive(Debug, Default)]
pub struct Chooser {
    choice: OverlayChoice,
    /// The last seen revision of the object table.
    objects_rev: Option<u64>,
    /// A pick tool was on at the last look.
    picking: bool,
}

impl Chooser {
    /// The user chose.
    pub fn choose(&mut self, choice: OverlayChoice) {
        self.choice = choice;
        if choice != OverlayChoice::Objects {
            // The caller switches the pick tool off.
            self.picking = false;
        }
    }

    /// A prediction was made: it is shown.
    pub fn prediction_made(&mut self) {
        self.choose(OverlayChoice::Prediction);
    }

    /// Once per frame. `rev` changes when the objects or their colours change, `objects`: there
    /// are objects, `pick_tool`: a tool that picks objects is on. New or changed objects, and a
    /// pick tool that was taken up, show the objects.
    pub fn watch(&mut self, rev: u64, objects: bool, pick_tool: bool) {
        let changed = self.objects_rev.replace(rev) != Some(rev);
        if (changed && objects) || (pick_tool && !self.picking) {
            self.choice = OverlayChoice::Objects;
        }
        self.picking = pick_tool;
    }

    /// What the view draws. Without a prediction there are only the objects.
    pub fn layer(&self, has_prediction: bool) -> OverlayChoice {
        if has_prediction { self.choice } else { OverlayChoice::Objects }
    }
}

/// A prediction is current while the classifier that made it is still the one in force.
/// `made` and `now` count the classifiers of the training screen.
pub fn is_current(made: u64, now: u64, have_classifier: bool) -> bool {
    have_classifier && made == now
}

/// A class whose name says that it stands for what is around the data: its colour would fill
/// the whole box and hide everything else.
pub fn background_like(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("background") || name.split(|c: char| !c.is_alphanumeric()).any(|word| word == "air")
}

/// Which classes have their colour drawn. A choice of the user is kept by the class name, so
/// that it holds for the next prediction too.
#[derive(Debug, Default)]
pub struct Visibility {
    chosen: BTreeMap<String, bool>,
}

impl Visibility {
    pub fn is_shown(&self, name: &str) -> bool {
        self.chosen.get(name).copied().unwrap_or_else(|| !background_like(name))
    }

    pub fn set(&mut self, name: &str, shown: bool) {
        self.chosen.insert(name.to_string(), shown);
    }

    /// The colour table of the renderer: entry `k - 1` is the colour of the class with number
    /// `k`; a hidden class has alpha 0 and is not drawn.
    pub fn colors(&self, classes: &[ClassDef]) -> Vec<[u8; 4]> {
        classes
            .iter()
            .map(|c| [c.color[0], c.color[1], c.color[2], if self.is_shown(&c.name) { 255 } else { 0 }])
            .collect()
    }
}

/// The names and colours to show for a prediction that was made with the classes `made`, when
/// the training screen has the classes `now`. A current prediction has the classes at the same
/// places (they may have new names or colours). An older one is matched by name, because
/// classes may have been removed since.
pub fn classes_to_show(made: &[ClassDef], now: &[ClassDef], current: bool) -> Vec<ClassDef> {
    made.iter()
        .enumerate()
        .map(|(i, m)| {
            let found = if current { now.get(i) } else { now.iter().find(|c| c.name == m.name) };
            found.unwrap_or(m).clone()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(name: &str, red: u8) -> ClassDef {
        ClassDef { name: name.into(), color: [red, 0, 0] }
    }

    #[test]
    fn the_newest_action_wins_and_the_user_can_choose() {
        let mut c = Chooser::default();
        assert_eq!(c.layer(false), OverlayChoice::Objects);
        c.watch(1, false, false);
        c.prediction_made();
        c.watch(1, false, false);
        assert_eq!(c.layer(true), OverlayChoice::Prediction);
        assert_eq!(c.layer(false), OverlayChoice::Objects, "no prediction, nothing to show of it");
        // The table changed but is empty (cleared): the prediction stays.
        c.watch(2, false, false);
        assert_eq!(c.layer(true), OverlayChoice::Prediction);
        // New objects show the objects.
        c.watch(3, true, false);
        assert_eq!(c.layer(true), OverlayChoice::Objects);
        // The user goes back.
        c.choose(OverlayChoice::Prediction);
        c.watch(3, true, false);
        assert_eq!(c.layer(true), OverlayChoice::Prediction);
        // Taking up a pick tool shows the objects, once.
        c.watch(3, true, true);
        assert_eq!(c.layer(true), OverlayChoice::Objects);
        c.choose(OverlayChoice::Off);
        c.watch(3, true, false);
        assert_eq!(c.layer(true), OverlayChoice::Off);
        c.watch(3, true, true);
        assert_eq!(c.layer(true), OverlayChoice::Objects);
    }

    #[test]
    fn a_new_classifier_makes_the_prediction_old() {
        assert!(is_current(3, 3, true));
        assert!(!is_current(3, 4, true), "trained again");
        assert!(!is_current(3, 3, false), "the classifier is gone");
    }

    #[test]
    fn background_classes_start_hidden() {
        for name in ["Background", "background 2", "Air", "air gap", "outer_air"] {
            assert!(background_like(name), "{name}");
        }
        for name in ["Particle", "Specimen", "Class 3", "Hair", "Pair"] {
            assert!(!background_like(name), "{name}");
        }
        let classes = [class("Particle", 1), class("Specimen", 2), class("Background", 3)];
        let mut v = Visibility::default();
        assert_eq!(v.colors(&classes).iter().map(|c| c[3]).collect::<Vec<_>>(), [255, 255, 0]);
        v.set("Background", true);
        v.set("Specimen", false);
        assert_eq!(v.colors(&classes).iter().map(|c| c[3]).collect::<Vec<_>>(), [255, 0, 255]);
        assert_eq!(v.colors(&classes)[0], [1, 0, 0, 255]);
    }

    #[test]
    fn an_older_prediction_keeps_its_classes() {
        let made = [class("a", 1), class("b", 2), class("c", 3)];
        // Current: the same places, a new name and colour are taken.
        let now = [class("a", 1), class("B", 9), class("c", 3), class("d", 4)];
        assert_eq!(classes_to_show(&made, &now, true), [class("a", 1), class("B", 9), class("c", 3)]);
        // "b" was removed: its voxels keep the name and colour that they had.
        let now = [class("a", 1), class("c", 7)];
        assert_eq!(classes_to_show(&made, &now, false), [class("a", 1), class("b", 2), class("c", 7)]);
    }
}
