//! Seed a template from evidence already bound to a saved result.

use super::{
    CountRules, Limit, MaskPolicy, ModelPin, Neighbors, Recipe, RecipeSettings, RecipeSource,
    Shell, Specimen, Split,
};
use rvox_core::{Error, Result};
use std::{collections::BTreeMap, str::FromStr};

pub enum RecordedSource {
    Mask,
    Classifier { model: Option<ModelPin> },
}

impl Recipe {
    /// The caller supplies only a known method, a recorded mask state and hash-verified rules
    /// from the same saved result. An absent mask value is unknown; pass Unmasked if that
    /// state was recorded. No load settings or omitted tile dimensions are inferred.
    pub fn from_archive(
        title: String,
        source: RecordedSource,
        mask: Option<MaskPolicy>,
        rules: Option<&str>,
    ) -> Result<Self> {
        let archive = Archive::parse(rules)?;
        let source = match source {
            RecordedSource::Mask => RecipeSource::Mask {},
            RecordedSource::Classifier { model } => RecipeSource::Classifier {
                model,
                particle_class: archive.number("particle_class")?,
                specimen: archive.specimen()?,
            },
        };
        let recipe = Self {
            title,
            settings: RecipeSettings {
                source: Some(source),
                mask,
                count: archive.count()?,
                ..RecipeSettings::default()
            },
        };
        recipe.check()?;
        Ok(recipe)
    }
}

#[derive(Default)]
struct Archive<'a>(BTreeMap<&'a str, &'a str>);

impl<'a> Archive<'a> {
    fn parse(text: Option<&'a str>) -> Result<Self> {
        let mut archive = Self::default();
        let Some(text) = text else { return Ok(archive) };
        let mut lines = text.lines();
        let objects_only = match lines.next() {
            Some("count-settings 1") => false,
            Some("object-rules 1" | "object-rules 2") => true,
            _ => return Ok(archive),
        };
        for line in lines.filter(|line| !line.is_empty() && *line != "object-rules 2") {
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| Error::invalid("invalid archived count rules"))?;
            if objects_only
                && !matches!(
                    key,
                    "min_diameter_um"
                        | "max_diameter_um"
                        | "min_sphericity"
                        | "max_elongation"
                        | "review_margin"
                        | "clump_volume_factor"
                        | "split"
                        | "min_depth_um"
                        | "smooth_vox"
                )
            {
                continue;
            }
            if archive.0.insert(key, value).is_some() {
                return Err(Error::invalid("duplicate field in archived count rules"));
            }
        }
        Ok(archive)
    }

    fn number<T: FromStr>(&self, key: &str) -> Result<Option<T>> {
        self.0
            .get(key)
            .map(|s| {
                s.parse()
                    .map_err(|_| Error::invalid(format!("invalid archived {key}")))
            })
            .transpose()
    }

    fn limit(&self, key: &str) -> Result<Option<Limit>> {
        Ok(self.number::<f64>(key)?.map(Limit::from_number))
    }

    fn specimen(&self) -> Result<Option<Specimen>> {
        let shell = match self.0.get("shell_um") {
            None => None,
            Some(&"none") => Some(Shell::Off {}),
            Some(_) => {
                let distance_um = self.number("shell_um")?.unwrap();
                Some(match self.0.get("shell_side").copied() {
                    Some("away") => Shell::Away { distance_um },
                    None | Some("near") => Shell::Near { distance_um },
                    _ => return Err(Error::invalid("invalid archived shell side")),
                })
            }
        };
        match self.0.get("specimen_class") {
            None => Ok(None),
            Some(&"none") if shell.is_none() || shell == Some(Shell::Off {}) => {
                Ok(Some(Specimen::None {}))
            }
            Some(&"none") => Err(Error::invalid(
                "the archived surface rule has no specimen class",
            )),
            Some(_) => Ok(self
                .number("specimen_class")?
                .map(|index| Specimen::Class { index, shell })),
        }
    }

    fn count(&self) -> Result<CountRules> {
        let connectivity = match self.0.get("connectivity").copied() {
            None => None,
            Some("6") => Some(Neighbors::Six),
            Some("26") => Some(Neighbors::TwentySix),
            Some(_) => return Err(Error::invalid("invalid archived object connectivity")),
        };
        let split = match self.0.get("split").copied() {
            None => None,
            Some("none") => Some(Split::Off {}),
            // Every historical watershed writer stored both parameters. Leave the split
            // unknown if the record is incomplete, rather than completing it from defaults.
            Some("watershed") => self
                .number("min_depth_um")?
                .zip(self.number("smooth_vox")?)
                .map(|(min_depth_um, smooth_vox)| Split::Watershed {
                    min_depth_um,
                    smooth_vox,
                }),
            Some(_) => return Err(Error::invalid("invalid archived split rule")),
        };
        Ok(CountRules {
            min_diameter_um: self.number("min_diameter_um")?,
            max_diameter_um: self.limit("max_diameter_um")?,
            min_sphericity: self.number("min_sphericity")?,
            max_elongation: self.limit("max_elongation")?,
            review_margin: self.number("review_margin")?,
            clump_volume_factor: self.limit("clump_volume_factor")?,
            split,
            connectivity,
            max_object_box_voxels: self.number("max_object_voxels")?,
            ..CountRules::default()
        })
    }
}
