//! The dialog for a project that another program has open: who holds it, since when, and the
//! choice to open it read-only.

use crate::common::{Icon, field, hint, icon};
use rvox_ui_help::tip;

/// What the lock file says about the program that holds the project.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LockHolderView {
    pub owner: String,
    pub host: String,
    pub pid: u32,
    /// Time the lock was taken, as stored: RFC 3339 in UTC.
    pub since: String,
}

/// What the dialog shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LockedView {
    /// Name of the project folder (not its place).
    pub project: String,
    /// None when the lock file cannot be read, or when the lock failed for another reason.
    pub holder: Option<LockHolderView>,
    /// Why the lock was not taken, when there is no holder to name.
    pub error: String,
}

/// What the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockedAction {
    OpenReadOnly,
    Cancel,
}

/// "2026-12-27T14:05:09Z" as "2026-12-27 14:05:09 UTC"; other text as it is.
pub fn since_text(since: &str) -> String {
    match since.strip_suffix('Z').and_then(|s| s.split_once('T')) {
        Some((day, time)) => format!("{day} {time} UTC"),
        None => since.to_string(),
    }
}

/// The dialog. Call once per frame while it is open.
pub fn locked_dialog(ctx: &egui::Context, view: &LockedView) -> Option<LockedAction> {
    let mut action = None;
    let width = (ctx.content_rect().width() - 36.0).clamp(240.0, 440.0);
    egui::Modal::new(egui::Id::unique("rvox_project_locked")).show(ctx, |ui| {
        ui.set_width(width);
        ui.horizontal(|ui| {
            icon(ui, Icon::Warn);
            ui.heading(if view.holder.is_some() { "The project is in use" } else { "The project cannot be locked" });
        });
        ui.separator();
        match &view.holder {
            Some(h) => {
                hint(ui, &format!("Another program has the project \"{}\" open. Only one program at a time can change it.", view.project));
                ui.add_space(4.0);
                let facts = ui
                    .vertical(|ui| {
                        field(ui, "User", h.owner.as_str());
                        field(ui, "Computer", h.host.as_str());
                        field(ui, "Process", h.pid.to_string());
                        field(ui, "Since", since_text(&h.since));
                    })
                    .response;
                tip(facts, "project.lock");
                ui.add_space(4.0);
                hint(ui, "To change the project here, close it in that program. If that program ended without closing it on another computer, the lock ends 1 hour after its last sign of life.");
            }
            None => {
                hint(ui, &format!("RVox cannot take the lock of the project \"{}\".", view.project));
                ui.add_space(4.0);
                hint(ui, &view.error);
            }
        }
        ui.add_space(4.0);
        hint(ui, "Read-only: you can look at everything and export tables. Nothing is written into the project.");
        ui.separator();
        ui.horizontal(|ui| {
            if tip(ui.button("Open read-only"), "project.lock.read-only").clicked() {
                action = Some(LockedAction::OpenReadOnly);
            }
            if tip(ui.button("Cancel"), "project.lock.cancel").clicked() {
                action = Some(LockedAction::Cancel);
            }
        });
    });
    if action.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action = Some(LockedAction::Cancel);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_of_a_lock() {
        assert_eq!(since_text("2026-12-27T14:05:09Z"), "2026-12-27 14:05:09 UTC");
        assert_eq!(since_text("yesterday"), "yesterday");
        assert_eq!(since_text(""), "");
    }
}
