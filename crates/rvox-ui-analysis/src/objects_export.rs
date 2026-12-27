//! The window "Export object volume": a volume in which each voxel holds the id of its object.

use crate::common::{Icon, hint, icon};
use crate::prediction::{ExportFormat, size_text};
use egui::Context;
use rvox_ui_help::tip;

/// What the window shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ObjectsExportView {
    /// Size of the loaded volume in voxels.
    pub size: [u32; 3],
    /// Voxel size of the loaded volume in micrometres.
    pub voxel_um: [f64; 3],
    /// The loaded volume has every `step`-th voxel of the stored scan (1 = all).
    pub step: u32,
    /// Number of objects in the table.
    pub objects: u32,
    /// Bits of one voxel of the files: 16 or 32.
    pub bits: u32,
}

/// What the user chose in the window.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ObjectsExportState {
    pub format: ExportFormat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectsExportAction {
    /// Choose the folder and write the files.
    Export,
    Close,
}

/// About how many bytes the id volume takes; the files are not compressed.
///
/// Formula: `bytes = voxels * bits / 8`. Example: 1000 x 1000 x 400 voxels of 16 bits are
/// 800 MB.
pub fn objects_export_bytes(size: [u32; 3], bits: u32) -> u64 {
    size.iter().map(|&s| u64::from(s)).product::<u64>().saturating_mul(u64::from(bits / 8))
}

/// The window "Export object volume".
pub fn objects_export_dialog(ctx: &Context, view: &ObjectsExportView, state: &mut ObjectsExportState) -> Option<ObjectsExportAction> {
    let mut action = None;
    let mut open = true;
    egui::Window::new("Export object volume")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 40.0).clamp(200.0, 420.0));
            ui.add(egui::Label::new(format!(
                "One volume in which each voxel holds the id of its object, 0 where there is no object. A table gives the measurements of each id ({} objects).",
                view.objects
            )).wrap());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                tip(ui.label("Format"), "count.export.volume.format");
                tip(ui.radio_value(&mut state.format, ExportFormat::TiffSlices, "TIFF slices"), "count.export.volume.format");
                tip(ui.radio_value(&mut state.format, ExportFormat::Nrrd, "NRRD file"), "count.export.volume.format");
            });
            ui.add_space(4.0);
            let [x, y, z] = view.size;
            let [vx, vy, vz] = view.voxel_um;
            let voxel = if (vx - vy).abs() < 1e-6 && (vx - vz).abs() < 1e-6 {
                format!("{vx:.2} µm")
            } else {
                format!("{vx:.2} x {vy:.2} x {vz:.2} µm")
            };
            hint(ui, &format!("The files have the size of the loaded volume: {x} x {y} x {z} voxels of {voxel}, {} bits each.", view.bits));
            if view.step > 1 {
                ui.horizontal_top(|ui| {
                    icon(ui, Icon::Warn);
                    let text = format!(
                        "The scan is loaded at reduced resolution (every voxel number {} on each axis). The export has this resolution, not that of the scan.",
                        view.step
                    );
                    ui.add(egui::Label::new(text).wrap());
                });
            }
            hint(ui, &format!("About {}. A new folder is made in the folder that you choose.", size_text(objects_export_bytes(view.size, view.bits))));
            ui.separator();
            ui.horizontal(|ui| {
                if tip(ui.button("Choose folder and export..."), "count.export.volume.start").clicked() {
                    action = Some(ObjectsExportAction::Export);
                }
                if tip(ui.button("Close"), "count.export.volume.close").clicked() {
                    action = Some(ObjectsExportAction::Close);
                }
            });
        });
    if !open {
        action = Some(ObjectsExportAction::Close);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_sizes() {
        assert_eq!(objects_export_bytes([1000, 1000, 400], 16), 800_000_000);
        assert_eq!(objects_export_bytes([1000, 1000, 400], 32), 1_600_000_000);
    }
}
