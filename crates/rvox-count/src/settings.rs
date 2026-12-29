//! The settings of one count.

use rvox_core::{Error, Result};
use rvox_objects::{Connectivity, ObjectRules, SplitOptions, TilingOptions, rules_text};

/// Which objects the shell rule keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShellSide {
    /// Objects within the distance of the specimen: drops what floats away from it.
    #[default]
    Near,
    /// Objects farther than the distance from the specimen: drops what lies on or in it.
    Away,
}

/// Everything that decides which objects a scan has and how they are classed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountSettings {
    /// Class INDEX whose voxels are the objects to count.
    pub particle_class: u8,
    /// Class index of the specimen: gives the surface area and the shell rule.
    pub specimen_class: Option<u8>,
    /// The shell rule: the distance to the specimen, micrometres. `None`: no rule. It needs
    /// `specimen_class`; without it no object is dropped.
    pub shell_um: Option<f64>,
    /// Which side of that distance is kept.
    pub shell_side: ShellSide,
    pub rules: ObjectRules,
    pub split: Option<SplitOptions>,
    pub tiling: TilingOptions,
}

impl CountSettings {
    /// Settings for objects of about `diameter_um`: size limits 0.7 to 1.25 diameters, split
    /// depth of 0.1 diameter (at least 0.4 voxel), tiling margin for that size. No specimen
    /// class and no shell rule; set them when the classifier has a specimen class.
    pub fn for_object(diameter_um: f64, voxel_um: f64, particle_class: u8) -> Self {
        // d = typical diameter of one particle. Example: d = 20 um, voxels of 2.5 um.
        let d = diameter_um;
        let rules = ObjectRules {
            // Lower limit 0.7 d (14 um): an object of 0.7 diameters has only 0.7^3 = 0.34 of
            // the volume of one particle, so it is taken to be debris.
            min_diameter_um: 0.7 * d,
            // Upper limit 1.25 d (25 um): two touching particles have 2 times the volume of
            // one and so 2^(1/3) = 1.26 times its diameter. The limit is just below that, so
            // an object above it is a clump.
            max_diameter_um: 1.25 * d,
            ..ObjectRules::default()
        };
        // Split depth: touching objects are cut apart where the distance map has a dip of at
        // least this depth between them. 0.1 d (2 um) ignores the small bumps of a rough
        // surface. The floor of 0.4 voxel (1 um) keeps the noise of the voxel grid from
        // cutting small objects. No smoothing: it would erase the neck of small objects.
        let split = SplitOptions { min_depth_um: (0.1 * d).max(0.4 * voxel_um), smooth_vox: 0.0 };
        // The tiling takes the diameter in voxels (20 um / 2.5 um = 8 voxels).
        let tiling = TilingOptions::for_object(d / voxel_um);
        let (shell_um, shell_side) = (None, ShellSide::Near);
        Self { particle_class, specimen_class: None, shell_um, shell_side, rules, split: Some(split), tiling }
    }

    /// The rule for clumps of one-particle size is on: an object inside the size limits whose
    /// volume is far above that of one particle is several particles.
    pub fn clump_rule(&self) -> bool {
        self.rules.clump_volume_factor.is_finite()
    }

    /// Switch that rule on (with the start value of its factor) or off.
    pub fn set_clump_rule(&mut self, on: bool) {
        if on != self.clump_rule() {
            self.rules.clump_volume_factor = if on { ObjectRules::default().clump_volume_factor } else { f64::INFINITY };
        }
    }

    /// Stable text of the settings, for provenance. Block size and margin of the tiling are
    /// not in it: they do not change which objects are found, and the margin depends on the
    /// voxel size of the scan, so results of equal settings would look different.
    pub fn text(&self) -> String {
        let class = |c: Option<u8>| c.map_or_else(|| "none".to_string(), |c| c.to_string());
        let shell = self.shell_um.map_or_else(|| "none".to_string(), |s| s.to_string());
        // The line is there only for the unusual side, so that the text (and with it the state
        // of stored results) of settings without it stays as it was.
        let side = if self.shell_um.is_some() && self.shell_side == ShellSide::Away { "shell_side=away\n" } else { "" };
        let connectivity = match self.tiling.connectivity {
            Connectivity::Six => 6,
            Connectivity::TwentySix => 26,
        };
        format!(
            "count-settings 1\nparticle_class={}\nspecimen_class={}\nshell_um={}\n{side}connectivity={}\nmax_object_voxels={}\n{}",
            self.particle_class,
            class(self.specimen_class),
            shell,
            connectivity,
            self.tiling.max_object_voxels,
            rules_text(&self.rules, self.split.as_ref()),
        )
    }

    /// The limits as columns of an exported object table (name, value), so that a table
    /// says by itself which limits made its classes.
    pub fn limit_columns(&self) -> Vec<(&'static str, String)> {
        let number = |v: f64| if v.is_finite() { v.to_string() } else { "none".to_string() };
        vec![
            ("limit_min_diameter_um", number(self.rules.min_diameter_um)),
            ("limit_max_diameter_um", number(self.rules.max_diameter_um)),
            ("limit_min_sphericity", number(self.rules.min_sphericity)),
            ("limit_max_elongation", number(self.rules.max_elongation)),
            (
                "limit_surface_rule",
                match self.shell_um.map(|_| self.shell_side) {
                    None => "none",
                    Some(ShellSide::Near) => "near",
                    Some(ShellSide::Away) => "away",
                }
                .to_string(),
            ),
            ("limit_surface_um", self.shell_um.map_or_else(|| "none".to_string(), number)),
        ]
    }

    /// Refuse settings that cannot give a sensible count.
    pub(crate) fn check(&self) -> Result<()> {
        // Class index c is stored as c + 1 in a label file, so 255 has no label value.
        if self.particle_class == u8::MAX || self.specimen_class == Some(u8::MAX) {
            return Err(Error::invalid("the class index must be below 255"));
        }
        if self.specimen_class == Some(self.particle_class) {
            return Err(Error::invalid("the particle class and the specimen class must differ"));
        }
        if let Some(s) = self.shell_um
            && !(s.is_finite() && s >= 0.0)
        {
            return Err(Error::invalid(format!("the shell distance must be 0 or more, got {s}")));
        }
        let (min, max) = (self.rules.min_diameter_um, self.rules.max_diameter_um);
        if min.is_nan() || max.is_nan() || min > max {
            return Err(Error::invalid(format!("the size limits {min} to {max} um are not usable")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_for_an_object() {
        let s = CountSettings::for_object(20.0, 2.5, 1);
        assert_eq!((s.rules.min_diameter_um, s.rules.max_diameter_um), (14.0, 25.0));
        assert_eq!(s.split, Some(SplitOptions { min_depth_um: 2.0, smooth_vox: 0.0 }));
        assert_eq!(s.tiling.margin, 24);
        // Few voxels across: the depth does not go below 0.4 voxel.
        assert_eq!(CountSettings::for_object(5.0, 2.5, 1).split.map(|s| s.min_depth_um), Some(1.0));
        s.check().unwrap();
    }

    #[test]
    fn text_does_not_depend_on_the_voxel_size() {
        let a = CountSettings::for_object(20.0, 2.5, 1);
        let b = CountSettings::for_object(20.0, 5.0, 1);
        assert_ne!(a.tiling.margin, b.tiling.margin);
        assert_eq!(a.text(), b.text());
        assert!(a.text().starts_with("count-settings 1\nparticle_class=1\nspecimen_class=none\nshell_um=none\n"));
        let shell = CountSettings { specimen_class: Some(0), shell_um: Some(30.0), ..a };
        assert!(shell.text().contains("specimen_class=0\nshell_um=30\n"));
        assert_ne!(shell.text(), a.text());
        let away = CountSettings { shell_side: ShellSide::Away, ..shell };
        assert!(away.text().contains("shell_um=30\nshell_side=away\n"), "{}", away.text());
        // Without a distance the side says nothing.
        assert_eq!(CountSettings { shell_side: ShellSide::Away, ..a }.text(), a.text());
    }

    #[test]
    fn the_limits_are_columns_of_a_table() {
        let mut s = CountSettings::for_object(20.0, 2.5, 1);
        s.rules.max_diameter_um = f64::INFINITY;
        let text: Vec<String> = s.limit_columns().iter().map(|(n, v)| format!("{n}={v}")).collect();
        assert_eq!(
            text,
            [
                "limit_min_diameter_um=14",
                "limit_max_diameter_um=none",
                "limit_min_sphericity=0.6",
                "limit_max_elongation=2.5",
                "limit_surface_rule=none",
                "limit_surface_um=none"
            ]
        );
        // The stored text of the settings holds the shape limits too.
        s.rules.min_sphericity = 0.75;
        assert!(s.text().contains("min_sphericity=0.75") && s.text().contains("max_elongation=2.5"), "{}", s.text());
    }

    #[test]
    fn bad_settings_are_refused() {
        let good = CountSettings::for_object(20.0, 2.5, 1);
        assert!(CountSettings { particle_class: 255, ..good }.check().is_err());
        assert!(CountSettings { specimen_class: Some(1), ..good }.check().is_err());
        assert!(CountSettings { shell_um: Some(-1.0), ..good }.check().is_err());
        assert!(CountSettings::for_object(f64::NAN, 2.5, 1).check().is_err());
        assert!(CountSettings::for_object(-3.0, 2.5, 1).check().is_err());
    }
}
