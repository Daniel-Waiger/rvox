//! Progress row with cancel button.

use egui::Ui;
use rvox_core::Progress;

/// One row: label, progress bar with percentage, Cancel button. Returns true when Cancel was clicked.
pub fn progress_row(ui: &mut Ui, label: &str, progress: &Progress) -> bool {
    let f = progress.fraction();
    let f = if f.is_finite() { f.clamp(0.0, 1.0) } else { 0.0 };
    let unknown = progress.total() == 0;
    ui.horizontal(|ui| {
        ui.label(label);
        let mut bar = egui::ProgressBar::new(f).desired_width((ui.available_width() - 70.0).max(40.0));
        bar = if unknown { bar.text("...").animate(true) } else { bar.text(format!("{:.0}%", f * 100.0)) };
        ui.add(bar);
        ui.button("Cancel").on_hover_text("Cancel this operation").clicked()
    })
    .inner
}
