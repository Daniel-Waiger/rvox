//! The update window. It only draws: what it shows and what the buttons do is decided in
//! `crate::update`.

use super::RvoxApp;
use crate::update::{Action, View, now_seconds};
use rvox_ui_help::{info_button, tip};

/// Draw the window for `view`. Returns the button (or check box) the user used.
fn draw(ctx: &egui::Context, view: &View) -> Option<Action> {
    let mut action = None;
    // Room for the bulletins; the rest of the window needs about 260 points.
    let list_height = (ctx.content_rect().height() - 260.0).clamp(80.0, 340.0);
    egui::Window::new(view.title)
        .id(egui::Id::unique("rvox update window"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width(540.0);
            ui.horizontal(|ui| {
                info_button(ui, "update");
                if view.busy {
                    ui.spinner();
                }
            });
            for line in &view.lines {
                ui.label(line);
            }
            if !view.notes.is_empty() {
                ui.separator();
                egui::ScrollArea::vertical().max_height(list_height).auto_shrink([false, true]).show(ui, |ui| {
                    for version in &view.notes {
                        let date = if version.date.is_empty() { String::new() } else { format!(" ({})", version.date) };
                        ui.label(egui::RichText::new(format!("New in {}{date}", version.version)).strong().size(15.0));
                        for item in &version.items {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(&item.title).strong());
                            for line in &item.text {
                                ui.label(line);
                            }
                        }
                        ui.add_space(8.0);
                    }
                });
                ui.separator();
            }
            for line in &view.after_notes {
                ui.label(line);
            }
            if let Some((fraction, text)) = &view.progress {
                ui.add(egui::ProgressBar::new(*fraction).text(text.as_str()));
            }
            if let Some(on) = view.check_at_start {
                let mut value = on;
                if tip(ui.checkbox(&mut value, "Check for updates at start"), "update.check-at-start").changed() {
                    action = Some(Action::CheckAtStart(value));
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for b in &view.buttons {
                    if tip(ui.add_enabled(b.enabled, egui::Button::new(b.label)), b.topic).clicked() {
                        action = Some(b.action);
                    }
                }
            });
        });
    action
}

impl RvoxApp {
    /// Wakes the window when background work has news.
    fn waker(ctx: &egui::Context) -> impl Fn() + Send + 'static {
        let ctx = ctx.clone();
        move || ctx.request_repaint()
    }

    /// Once per frame: start the automatic check after the window is up, and take the
    /// results of the background work.
    pub(super) fn update_tick(&mut self, ctx: &egui::Context) {
        // Scripted runs do not go to the network by themselves.
        let scripted = self.tour.is_some() || self.shot.is_some();
        if ctx.cumulative_frame_nr() < 2 {
            ctx.request_repaint();
        } else if !scripted || self.update.has_local_feed() {
            // Does its work once; later calls do nothing.
            self.update.start(&self.state.settings, now_seconds(), Self::waker(ctx));
        }
        if self.update.poll(&mut self.state.settings, now_seconds()) {
            self.state.mark_settings_dirty();
        }
        if self.update.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    pub(super) fn update_window(&mut self, ctx: &egui::Context) {
        let Some(view) = self.update.view(self.state.settings.check_updates) else { return };
        let Some(action) = draw(ctx, &view) else { return };
        let effect = self.update.act(action, &mut self.state.settings, Self::waker(ctx));
        if effect.settings_changed {
            self.state.mark_settings_dirty();
        }
        if let Some(url) = effect.open_page
            && let Err(e) = crate::manual::open_url(url)
        {
            self.state.warn(format!("Could not open the web browser: {e}. The page is {url}"));
        }
        if effect.restart {
            self.restart(ctx);
        }
        ctx.request_repaint();
    }

    /// Start the current program file again, with the open dataset, and close this window.
    fn restart(&mut self, ctx: &egui::Context) {
        let Some((exe, args)) = self.update.restart_command(self.state.dataset_path.as_deref()) else { return };
        // The new program reads the settings, so write them first.
        self.state.settings.window = self.window;
        self.state.save_settings();
        match std::process::Command::new(&exe).args(args).spawn() {
            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.update.fail(format!("RVox could not be started again: {e}. Start {} yourself.", exe.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{Screen, view};
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
    use rvox_update::{Asset, Item, Offer, VersionNotes, Version};

    fn frame(ctx: &Context, events: Vec<Event>, shown: &View) -> Option<Action> {
        let input = RawInput { screen_rect: Some(Rect::from_min_max(Pos2::ZERO, Pos2::new(1000.0, 700.0))), events, ..Default::default() };
        let mut action = None;
        let mut out = ctx.run_ui(input, |ui| action = draw(ui.ctx(), shown).or(action));
        out.textures_delta.clear();
        action
    }

    /// Click the middle of the control of a help topic.
    fn click(ctx: &Context, topic: &str, shown: &View) -> Option<Action> {
        let pos = rvox_ui_help::rect_of(ctx, topic).unwrap_or_else(|| panic!("{topic} is not drawn")).center();
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, vec![Event::PointerMoved(pos)], shown);
        let a = frame(ctx, vec![button(true)], shown);
        let b = frame(ctx, vec![button(false)], shown);
        a.or(b)
    }

    fn offer() -> Screen {
        let items = (0..12).map(|i| Item { title: format!("Change {i}"), text: vec!["one line".into(), "another line".into()] }).collect();
        Screen::Offered(Offer {
            current: Version::new(0, 1, 0),
            version: Version::new(0, 2, 0),
            asset: Asset { url: String::new(), size: 75_000_000, sha256: String::new() },
            notes: vec![VersionNotes { version: "0.2.0".into(), date: "2026-01-02".into(), items }],
        })
    }

    #[test]
    fn every_screen_draws_and_the_buttons_answer() {
        let running = Version::new(0, 1, 0);
        for screen in [
            offer(),
            Screen::Checking,
            Screen::UpToDate,
            Screen::Failed("a reason".into()),
            Screen::ConfirmGoBack { from: running, to: None },
            Screen::Restore,
            Screen::Installed { version: running, already: false },
            Screen::WhatsNew(vec![]),
        ] {
            let ctx = Context::default();
            let shown = view(&screen, running, true, None, (0, 0)).unwrap();
            for _ in 0..3 {
                assert_eq!(frame(&ctx, vec![], &shown), None);
            }
            for b in &shown.buttons {
                assert_eq!(click(&ctx, b.topic, &shown), Some(b.action), "{screen:?}: {}", b.label);
            }
            if shown.check_at_start.is_some() {
                assert_eq!(click(&ctx, "update.check-at-start", &shown), Some(Action::CheckAtStart(false)));
            }
            // All of the window is on the screen.
            for b in &shown.buttons {
                let r = rvox_ui_help::rect_of(&ctx, b.topic).unwrap();
                assert!(r.max.y <= 700.0 && r.min.y >= 0.0, "{screen:?}: {r:?}");
            }
        }
    }

    #[test]
    fn the_window_fits_the_smallest_program_window() {
        let screen_rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(640.0, 420.0));
        let shown = view(&offer(), Version::new(0, 1, 0), true, Some(std::path::Path::new("feed.json")), (0, 0)).unwrap();
        let ctx = Context::default();
        for _ in 0..4 {
            let mut out = ctx.run_ui(RawInput { screen_rect: Some(screen_rect), ..Default::default() }, |ui| {
                draw(ui.ctx(), &shown);
            });
            out.textures_delta.clear();
        }
        for topic in ["update.now", "update.skip", "update.later", "update.check-at-start"] {
            let r = rvox_ui_help::rect_of(&ctx, topic).unwrap();
            assert!(screen_rect.contains_rect(r), "{topic}: {r:?}");
        }
    }

    #[test]
    fn a_disabled_cancel_does_nothing() {
        let Screen::Offered(o) = offer() else { unreachable!() };
        let screen = Screen::Installing { offer: o, stage: rvox_update::Stage::Installing };
        let shown = view(&screen, Version::new(0, 1, 0), true, None, (1, 2)).unwrap();
        let ctx = Context::default();
        for _ in 0..3 {
            frame(&ctx, vec![], &shown);
        }
        assert_eq!(click(&ctx, "update.cancel", &shown), None);
    }
}
