//! Read-only dataset information panel.

use crate::util::{format_bytes, format_length_um};
use egui::Ui;
use rvox_core::{SliceStack, Volume};

fn row(ui: &mut Ui, k: &str, v: impl Into<String>) {
    let topic = match k {
        "Dimensions" => "dataset.dimensions",
        "Voxel size" => "dataset.voxel-size",
        "Memory" => "dataset.memory",
        "Decimation" => "dataset.decimation",
        _ => "",
    };
    rvox_ui_help::tip(ui.label(k), topic);
    rvox_ui_help::tip(ui.label(v.into()), topic);
    ui.end_row();
}

/// Name and size of the loaded volume or of the source stack.
pub fn info_panel(ui: &mut Ui, volume: Option<&Volume>, stack: Option<&SliceStack>) {
    if volume.is_none() && stack.is_none() {
        ui.weak("No dataset loaded.");
        return;
    }
    egui::Grid::new("rvox_info").num_columns(2).spacing([10.0, 2.0]).striped(true).show(ui, |ui| {
        if let Some(v) = volume {
            let d = v.dims();
            let s = v.spacing_um();
            let p = v.physical_size_um();
            row(ui, "Name", v.meta.name.clone());
            row(ui, "Dimensions", format!("{} x {} x {} voxels", d.x, d.y, d.z));
            let known = if v.meta.spacing_known { "" } else { " (assumed)" };
            if (s[0] - s[1]).abs() < 1e-9 && (s[1] - s[2]).abs() < 1e-9 {
                row(ui, "Voxel size", format!("{}{known}", format_length_um(s[0])));
            } else {
                row(ui, "Voxel size", format!("{} x {} x {}{known}", format_length_um(s[0]), format_length_um(s[1]), format_length_um(s[2])));
            }
            row(ui, "Physical size", format!("{} x {} x {}", format_length_um(p[0]), format_length_um(p[1]), format_length_um(p[2])));
        } else if let Some(st) = stack {
            let d = st.dims();
            row(ui, "Name", st.name.clone());
            row(ui, "Dimensions", format!("{} x {} x {} voxels", d.x, d.y, d.z));
        }
    });
}

/// The other facts, for the fold **Advanced** of the section Dataset.
pub fn info_panel_advanced(ui: &mut Ui, volume: Option<&Volume>, stack: Option<&SliceStack>, extra_lines: &[(String, String)]) {
    egui::Grid::new("rvox_info_more").num_columns(2).spacing([10.0, 2.0]).striped(true).show(ui, |ui| {
        if let Some(v) = volume {
            row(ui, "Bit depth", format!("{}-bit", v.voxel_type().bytes() * 8));
            row(ui, "Memory", format_bytes(v.byte_len() as u64));
            if let Some(sd) = v.meta.source_dims {
                row(ui, "Source", format!("{} x {} x {}", sd.x, sd.y, sd.z));
            }
            row(ui, "Decimation", if v.meta.decimation <= 1 { "none".to_string() } else { format!("1/{}", v.meta.decimation) });
            if let Some(r) = v.meta.roi {
                row(ui, "ROI", format!("x {}..{}, y {}..{}, z {}..{}", r.x0, r.x1, r.y0, r.y1, r.z0, r.z1));
            }
            if v.meta.is_preview {
                row(ui, "Preview", "yes (low resolution)");
            }
        } else if let Some(st) = stack {
            row(ui, "Bit depth", format!("{}-bit", st.info.voxel.bytes() * 8));
        }
        if let Some(st) = stack {
            let sc = &st.scan;
            if let Some(p) = sc.pixel_size_um {
                row(ui, "Pixel size", format_length_um(p));
            }
            if let Some(s) = &sc.scanner {
                row(ui, "Scanner", s.clone());
            }
            if let Some(kv) = sc.source_voltage_kv {
                row(ui, "Source voltage", format!("{kv} kV"));
            }
            if let Some(ua) = sc.source_current_ua {
                row(ui, "Source current", format!("{ua} µA"));
            }
            if let Some(f) = &sc.filter {
                row(ui, "Filter", f.clone());
            }
            row(ui, "Slices", format!("{}", st.files.len()));
        }
        for (k, v) in extra_lines {
            row(ui, k, v.clone());
        }
    });
}
