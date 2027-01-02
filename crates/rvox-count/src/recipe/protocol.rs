use super::{
    Crop, DecimationPolicy, Limit, MaskPolicy, Neighbors, Recipe, RecipeSource, Sampling, Shell,
    Specimen, Split, ThresholdPolicy, VERSION,
};
use rvox_core::Result;
use std::fmt::Display;

fn optional(value: Option<impl Display>, unit: &str) -> String {
    value.map_or_else(|| "Unknown".into(), |v| format!("{v}{unit}"))
}

fn limit(value: Option<Limit>, unit: &str, unlimited: &str) -> String {
    match value {
        Some(Limit::Unlimited {}) => unlimited.into(),
        Some(Limit::Value { value }) => format!("{value}{unit}"),
        None => "Unknown".into(),
    }
}

fn xyz<T: Display>([x, y, z]: [T; 3]) -> String {
    format!("{x} × {y} × {z}")
}

impl Recipe {
    /// Render the portable settings in words, including unknown template fields.
    pub fn protocol(&self) -> Result<String> {
        self.check()?;
        let s = &self.settings;
        let c = &s.count;
        let mut lines = vec![
            format!("RVox Methods · Recipe format {VERSION}"),
            self.title.clone(),
            String::new(),
            String::from("Input and sampling"),
        ];
        let status = if self.missing_fields().is_empty() {
            "Settings complete"
        } else {
            "Template with unknown settings"
        };
        lines.insert(2, status.into());
        let decimation = match s.decimation {
            Some(DecimationPolicy::Fixed { step }) => format!("Fixed load step {step}"),
            Some(DecimationPolicy::Auto { max_bytes, max_dim }) => {
                format!(
                    "Auto load step with caps of {max_bytes} bytes and {max_dim} voxels per axis, subject to destination limits"
                )
            }
            None => "Load step — Unknown".into(),
        };
        lines.push(decimation);
        lines.push(match s.sampling {
            Some(Sampling::Fast) => "Sampling — XY box averaging with Z stride for slice stacks, XYZ box averaging for volume files",
            Some(Sampling::Best) => "Sampling — XYZ box averaging",
            None => "Sampling — Unknown",
        }.into());
        lines.push(match s.crop {
            Some(Crop::Full {}) => "Crop — Whole source".into(),
            Some(Crop::SourceVoxels { start: [x0, y0, z0], end: [x1, y1, z1] }) => {
                format!("Crop — X {x0}..{x1}, Y {y0}..{y1}, Z {z0}..{z1}, half-open source voxel coordinates")
            }
            None => "Crop — Unknown".into(),
        });
        lines.push(s.intensity.map_or_else(
            || "Intensity — Unknown".into(),
            |intensity| {
                let voxel = intensity.voxel_type();
                format!(
                    "Intensity — Raw unsigned {}-bit grey values, maximum {}",
                    voxel.bytes() * 8,
                    voxel.max_value()
                )
            },
        ));

        lines.extend([String::new(), "Mask".into()]);
        match &s.mask {
            None => lines.push("Unknown".into()),
            Some(MaskPolicy::Unmasked {}) => lines.push("No mask".into()),
            Some(mask @ MaskPolicy::Threshold { threshold, cleanup }) => {
                let policy = match *threshold {
                    ThresholdPolicy::Fixed { .. } => "Fixed raw values".into(),
                    ThresholdPolicy::PerScan { .. } => {
                        "Automatic thresholds calculated from each loaded scan".into()
                    }
                    ThresholdPolicy::FrozenAuto {
                        method, indices, ..
                    } => {
                        let auto = ThresholdPolicy::PerScan { method, indices }.rule()?;
                        format!(
                            "Fixed raw values frozen from an automatic threshold ({})",
                            auto.words()
                        )
                    }
                };
                lines.push(policy);
                lines.push(mask.rule()?.unwrap().words());
                if !cleanup.is_empty() {
                    lines.push("Cleanup order — Minimum size, fill holes, then grow, as specified above. Minimum size uses 26 neighbours.".into());
                }
            }
        }

        lines.extend([String::new(), "Count".into()]);
        match &s.source {
            None => lines.push("Object source — Unknown".into()),
            Some(RecipeSource::Mask {}) => {
                lines.push("Objects are counted from mask foreground".into())
            }
            Some(RecipeSource::Classifier {
                model,
                particle_class,
                specimen,
            }) => {
                lines.push("Objects are counted from a classifier".into());
                lines.push(match model {
                    Some(pin) => {
                        format!("Classifier version {} · BLAKE3 {}", pin.version, pin.blake3)
                    }
                    None => "Classifier identity — Unknown".into(),
                });
                lines.push(format!(
                    "Counted class index — {}",
                    optional(*particle_class, "")
                ));
                lines.push(match specimen {
                    Some(Specimen::None {}) => "Specimen class — None".into(),
                    Some(Specimen::Class { index, shell }) => {
                        let shell = match shell {
                            Some(Shell::Off {}) => "surface rule off".into(),
                            Some(Shell::Near { distance_um }) => {
                                format!("keep objects within {distance_um} µm of the specimen")
                            }
                            Some(Shell::Away { distance_um }) => format!(
                                "keep objects farther than {distance_um} µm from the specimen"
                            ),
                            None => "surface rule unknown".into(),
                        };
                        format!("Specimen class index {index}, {shell}")
                    }
                    None => "Specimen class — Unknown".into(),
                });
                lines.push("Classifier features use stored intensity divided by the voxel type maximum. Feature scales use the smallest loaded voxel pitch.".into());
            }
        }
        lines.extend([
            format!(
                "Minimum equivalent diameter — {}",
                optional(c.min_diameter_um, " µm")
            ),
            format!(
                "Maximum equivalent diameter — {}",
                limit(c.max_diameter_um, " µm", "Unlimited")
            ),
            format!("Minimum sphericity — {}", optional(c.min_sphericity, "")),
            format!(
                "Maximum elongation — {}",
                limit(c.max_elongation, "", "Unlimited")
            ),
            format!("Review margin — {}", optional(c.review_margin, "")),
            format!(
                "Clump volume factor — {}",
                limit(c.clump_volume_factor, "", "Off")
            ),
            match c.split {
                None => "Splitting — Unknown".into(),
                Some(Split::Off {}) => "Splitting — Off".into(),
                Some(Split::Watershed {
                    min_depth_um,
                    smooth_vox,
                }) => format!(
                    "Watershed splitting, depth {min_depth_um} µm, smoothing {smooth_vox} voxels"
                ),
            },
            match c.connectivity {
                None => "Object connectivity — Unknown".into(),
                Some(Neighbors::Six) => "Object connectivity — 6 neighbours".into(),
                Some(Neighbors::TwentySix) => "Object connectivity — 26 neighbours".into(),
            },
            format!(
                "Tile core XYZ — {}",
                c.block_voxels.map_or_else(
                    || "Unknown".into(),
                    |block| format!("{} voxels", xyz(block))
                )
            ),
            format!(
                "Tile overlap — {}",
                optional(c.margin_voxels, " voxels on each side")
            ),
            format!(
                "Maximum reprocessed object box — {}",
                optional(c.max_object_box_voxels, " voxels")
            ),
            String::new(),
        ]);
        Ok(lines.join("\n"))
    }
}
