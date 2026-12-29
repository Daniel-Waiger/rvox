//! Which tool has the mouse. The rules of the program, without a window:
//!
//! 1. Only one tool is on at a time: the one that was switched on last.
//! 2. A tool belongs to a place (a tab, or a step of the Analysis tab) and to a section. It goes
//!    off when its place leaves the screen and when the section of another tool is opened.
//!    Folding its own section does not switch it off.
//! 3. `Esc` switches it off, unless the key belongs to a text field, a menu or a dialog.
//! 4. While `Space` is held, the mouse moves the view; the tool stays on.
//!
//! The screens keep their own tool state; `app/tool_rules.rs` reads and clears it with this logic.

/// A tool that takes the left mouse button over a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    /// Line, freehand, polygon, magic wand on a slice.
    Measure,
    /// The outline of a freeform crop region in the 3D view.
    Crop,
    /// The brush and the eraser of the step Train.
    Paint,
    /// The wipe line of the step Train.
    Wipe,
    /// Wand, spray and erase of the step Count.
    Pick,
}

impl ToolKind {
    pub const ALL: [ToolKind; 5] = [ToolKind::Measure, ToolKind::Crop, ToolKind::Paint, ToolKind::Wipe, ToolKind::Pick];

    /// The section or step that the tool belongs to. It gives the colour of the chip.
    pub fn section(self) -> &'static str {
        match self {
            ToolKind::Measure => "Measure",
            ToolKind::Crop => "Crop region",
            ToolKind::Paint | ToolKind::Wipe => "Train",
            ToolKind::Pick => "Count",
        }
    }
}

/// The active tool and the keys that belong to it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tools {
    active: Option<ToolKind>,
    /// The view is moved with `Space`.
    hand: bool,
    /// Something else took the keyboard at the end of the last frame: a text field, a menu or a
    /// dialog. `Esc` closes that thing first, and the program must not see it as well.
    keyboard_taken: bool,
}

impl Tools {
    pub fn active(&self) -> Option<ToolKind> {
        self.active
    }

    /// The mouse moves the view although a tool is on.
    pub fn hand(&self) -> bool {
        self.hand
    }

    pub fn keyboard_taken(&self) -> bool {
        self.keyboard_taken
    }

    pub fn set_keyboard_taken(&mut self, taken: bool) {
        self.keyboard_taken = taken;
    }

    /// `on`: the tools that are switched on now and whose place is on the screen. Gives the one
    /// that stays; the others must be switched off. A tool that was not active before is the one
    /// that the user has just chosen.
    pub fn settle(&mut self, on: &[ToolKind]) -> Option<ToolKind> {
        let new = on.iter().copied().find(|t| Some(*t) != self.active);
        self.active = new.or(self.active.filter(|t| on.contains(t)));
        if self.active.is_none() {
            self.hand = false;
        }
        self.active
    }

    /// The section `title` was opened: does the active tool go off?
    pub fn off_when_opened(&self, title: &str) -> bool {
        crate::sections::is_tool_section(title) && self.active.is_some_and(|t| t.section() != title)
    }

    /// Follow `Space`. A drag that has begun stays what it is: with the button down, the view does
    /// not take over a stroke, and the tool does not take over a movement of the view.
    pub fn follow_space(&mut self, space: bool, button: bool) -> bool {
        self.hand = self.active.is_some() && if self.hand { space || button } else { space && !button && !self.keyboard_taken };
        self.hand
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ToolKind::*;

    #[test]
    fn the_newest_tool_stays() {
        let mut t = Tools::default();
        assert_eq!(t.settle(&[]), None);
        assert_eq!(t.settle(&[Paint]), Some(Paint));
        assert_eq!(t.settle(&[Paint]), Some(Paint));
        // The wipe line is switched on while the brush is on.
        assert_eq!(t.settle(&[Paint, Wipe]), Some(Wipe));
        assert_eq!(t.settle(&[Wipe]), Some(Wipe));
        // And the other way round, whatever the order of the list.
        assert_eq!(t.settle(&[Paint, Wipe]), Some(Paint));
        // Its place left the screen.
        assert_eq!(t.settle(&[]), None);
    }

    #[test]
    fn opening_the_section_of_another_tool_switches_off() {
        let mut t = Tools::default();
        assert!(!t.off_when_opened("Measure"), "nothing to switch off");
        t.settle(&[Crop]);
        assert!(t.off_when_opened("Measure") && t.off_when_opened("Movie"));
        assert!(!t.off_when_opened("Crop region"), "its own section");
        assert!(!t.off_when_opened("Render"), "a section without a tool");
        // Every tool has a section with a colour.
        for k in ToolKind::ALL {
            assert!(crate::palette::TABLE.iter().any(|s| s.name == k.section()), "{k:?}");
        }
    }

    #[test]
    fn space_moves_the_view_only_between_strokes() {
        let mut t = Tools::default();
        assert!(!t.follow_space(true, false), "without a tool the key does nothing");
        t.settle(&[Pick]);
        assert!(t.follow_space(true, false));
        assert_eq!(t.active(), Some(Pick), "the tool stays");
        // The key goes up in the middle of a drag of the view.
        assert!(t.follow_space(true, true) && t.follow_space(false, true));
        assert!(!t.follow_space(false, false), "the tool is back");
        // The key goes down in the middle of a stroke.
        assert!(!t.follow_space(true, true));
        assert!(t.follow_space(true, false));
        // A space that is typed into a field.
        assert!(!t.follow_space(false, false));
        t.set_keyboard_taken(true);
        assert!(!t.follow_space(true, false));
        // The tool goes off while the key is down.
        t.set_keyboard_taken(false);
        t.follow_space(true, false);
        t.settle(&[]);
        assert!(!t.hand());
    }
}
