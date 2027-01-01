//! Portable analysis settings. Missing template values never fall back to project defaults.

use crate::{CountSettings, ShellSide};
use rvox_core::{
    Decimation, Error, LoadOptions, LoadQuality, PixelClassifier, Result, Roi, ThresholdRule,
    VoxelType,
};
use rvox_objects::{Connectivity, ObjectRules, SplitOptions, TilingOptions};
use serde::{Deserialize, Serialize};

mod archive;
mod mask;
mod protocol;

pub use archive::RecordedSource;
pub use mask::{AutoMethod, Cleanup, MaskPolicy, ThresholdLimits, ThresholdPolicy};

pub const VERSION: u32 = 1;

/// The title is editable metadata. Only the version and typed settings identify a method.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub title: String,
    pub settings: RecipeSettings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    title: String,
    settings: RecipeSettings,
}

/// None means unknown. Disabled stages and unlimited rules have explicit values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSettings {
    pub decimation: Option<DecimationPolicy>,
    pub sampling: Option<Sampling>,
    pub crop: Option<Crop>,
    pub intensity: Option<Intensity>,
    pub mask: Option<MaskPolicy>,
    pub source: Option<RecipeSource>,
    pub count: CountRules,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DecimationPolicy {
    Fixed { step: u32 },
    Auto { max_bytes: u64, max_dim: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampling {
    /// Average XY and stride Z on stacks. Average XYZ on single-volume inputs.
    Fast,
    /// Box averaging on all axes. Each input reader retains its own rounding.
    Best,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Crop {
    Full {},
    /// Half-open box in source voxel coordinates.
    SourceVoxels {
        start: [u32; 3],
        end: [u32; 3],
    },
}

impl Crop {
    pub fn roi(self) -> Option<Roi> {
        match self {
            Self::Full {} => None,
            Self::SourceVoxels {
                start: [x0, y0, z0],
                end: [x1, y1, z1],
            } => Some(Roi {
                x0,
                y0,
                z0,
                x1,
                y1,
                z1,
            }),
        }
    }
}

impl From<Option<Roi>> for Crop {
    fn from(roi: Option<Roi>) -> Self {
        roi.map_or(Self::Full {}, |r| Self::SourceVoxels {
            start: [r.x0, r.y0, r.z0],
            end: [r.x1, r.y1, r.z1],
        })
    }
}

/// V1 thresholds use raw unsigned samples and classifier features use raw / type maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intensity {
    RawU8,
    RawU16,
}

impl Intensity {
    pub fn voxel_type(self) -> VoxelType {
        match self {
            Self::RawU8 => VoxelType::U8,
            Self::RawU16 => VoxelType::U16,
        }
    }
}

impl From<VoxelType> for Intensity {
    fn from(voxel: VoxelType) -> Self {
        match voxel {
            VoxelType::U8 => Self::RawU8,
            VoxelType::U16 => Self::RawU16,
        }
    }
}

/// An exact saved model. Names and paths are unnecessary for resolving its identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelPin {
    pub version: u32,
    pub blake3: String,
}

impl ModelPin {
    pub fn new(version: u32, blake3: &str) -> Result<Self> {
        let pin = Self {
            version,
            blake3: blake3.to_ascii_lowercase(),
        };
        pin.check()?;
        Ok(pin)
    }

    fn check(&self) -> Result<()> {
        if self.version == 0
            || self.blake3.len() != 64
            || !self
                .blake3
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Error::invalid(
                "the model needs a saved version and a lowercase BLAKE3 digest",
            ));
        }
        Ok(())
    }

    /// Check an exact local file independently of whether a template has been completed.
    pub fn verify(&self, bytes: &[u8]) -> Result<PixelClassifier> {
        self.check()?;
        let text = std::str::from_utf8(bytes)
            .map_err(|_| Error::invalid("the classifier is not UTF-8"))?;
        if rvox_project::hash_text(text) != self.blake3 {
            return Err(Error::invalid(
                "the classifier bytes do not match the recipe",
            ));
        }
        let model = rvox_core::classifier_from_json(bytes)
            .map_err(|_| Error::invalid("the pinned classifier cannot be read"))?;
        if model.version != self.version {
            return Err(Error::invalid(
                "the classifier version does not match the recipe",
            ));
        }
        if model.features.version > rvox_core::FEATURE_VERSION
            || model
                .second
                .as_ref()
                .is_some_and(|s| s.context.version > rvox_core::FEATURE_VERSION)
        {
            return Err(Error::unsupported(
                "the pinned classifier uses a newer feature version",
            ));
        }
        rvox_forest::validate_classifier(&model)?;
        let usable_scales = |set: &rvox_core::FeatureSet| {
            set.features
                .iter()
                .all(|f| f.sigma_vox > 0.0 && f.sigma_vox <= rvox_features::MAX_SIGMA)
        };
        if !usable_scales(&model.features) {
            return Err(Error::invalid(
                "the pinned classifier has an unusable feature scale",
            ));
        }
        if model
            .second_in_use()
            .is_some_and(|s| s.context.features.is_empty() || !usable_scales(&s.context))
        {
            return Err(Error::invalid(
                "the pinned classifier has an unusable second-pass context",
            ));
        }
        Ok(model)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecipeSource {
    Mask {},
    Classifier {
        model: Option<ModelPin>,
        particle_class: Option<u8>,
        specimen: Option<Specimen>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Specimen {
    None {},
    Class { index: u8, shell: Option<Shell> },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shell {
    Off {},
    Near { distance_um: f64 },
    Away { distance_um: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Limit {
    Unlimited {},
    Value { value: f64 },
}

impl Limit {
    fn from_number(value: f64) -> Self {
        if value == f64::INFINITY {
            Self::Unlimited {}
        } else {
            Self::Value { value }
        }
    }

    fn number(self) -> f64 {
        match self {
            Self::Unlimited {} => f64::INFINITY,
            Self::Value { value } => value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Split {
    Off {},
    Watershed { min_depth_um: f64, smooth_vox: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Neighbors {
    Six,
    TwentySix,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountRules {
    pub min_diameter_um: Option<f64>,
    pub max_diameter_um: Option<Limit>,
    pub min_sphericity: Option<f64>,
    pub max_elongation: Option<Limit>,
    pub review_margin: Option<f64>,
    pub clump_volume_factor: Option<Limit>,
    pub split: Option<Split>,
    pub connectivity: Option<Neighbors>,
    pub block_voxels: Option<[u32; 3]>,
    pub margin_voxels: Option<u32>,
    pub max_object_box_voxels: Option<u64>,
}

impl From<CountSettings> for CountRules {
    fn from(s: CountSettings) -> Self {
        Self {
            min_diameter_um: Some(s.rules.min_diameter_um),
            max_diameter_um: Some(Limit::from_number(s.rules.max_diameter_um)),
            min_sphericity: Some(s.rules.min_sphericity),
            max_elongation: Some(Limit::from_number(s.rules.max_elongation)),
            review_margin: Some(s.rules.review_margin),
            clump_volume_factor: Some(Limit::from_number(s.rules.clump_volume_factor)),
            split: Some(s.split.map_or(Split::Off {}, |s| Split::Watershed {
                min_depth_um: s.min_depth_um,
                smooth_vox: s.smooth_vox,
            })),
            connectivity: Some(match s.tiling.connectivity {
                Connectivity::Six => Neighbors::Six,
                Connectivity::TwentySix => Neighbors::TwentySix,
            }),
            block_voxels: Some(s.tiling.block),
            margin_voxels: Some(s.tiling.margin),
            max_object_box_voxels: Some(s.tiling.max_object_voxels),
        }
    }
}

/// Checked settings ready for per-scan validation. The exact model bytes still need checking.
#[derive(Clone, Debug)]
pub struct CompleteRecipe {
    intensity: Intensity,
    decimation: DecimationPolicy,
    sampling: Sampling,
    crop: Crop,
    mask: Option<ThresholdRule>,
    count: CountSettings,
    model: Option<ModelPin>,
}

impl CompleteRecipe {
    pub fn intensity(&self) -> Intensity {
        self.intensity
    }

    pub fn decimation(&self) -> DecimationPolicy {
        self.decimation
    }

    pub fn sampling(&self) -> Sampling {
        self.sampling
    }

    pub fn crop(&self) -> Crop {
        self.crop
    }

    pub fn mask(&self) -> Option<ThresholdRule> {
        self.mask
    }

    pub fn count(&self) -> CountSettings {
        self.count
    }

    pub fn model(&self) -> Option<&ModelPin> {
        self.model.as_ref()
    }

    /// Analysis loading has neither preview nor cache writes. For Auto, use the recipe caps
    /// reduced to the capabilities of the destination. Validate the resulting grid separately.
    pub fn load_options(&self, available_bytes: u64, available_dim: u32) -> LoadOptions {
        let (decimation, max_bytes, max_dim) = match self.decimation {
            DecimationPolicy::Fixed { step } => {
                (Decimation::Fixed(step), available_bytes, available_dim)
            }
            DecimationPolicy::Auto { max_bytes, max_dim } => (
                Decimation::Auto,
                max_bytes.min(available_bytes),
                max_dim.min(available_dim),
            ),
        };
        LoadOptions {
            decimation,
            max_bytes,
            max_dim,
            quality: match self.sampling {
                Sampling::Fast => LoadQuality::Fast,
                Sampling::Best => LoadQuality::Best,
            },
            roi: self.crop.roi(),
            preview: false,
            use_cache: false,
            ..LoadOptions::default()
        }
    }

    /// Verify original UTF-8 bytes before reading the model. The returned model is the one
    /// checked, allowing callers to use it directly without reopening a potentially changed file.
    pub fn verify_model(&self, bytes: &[u8]) -> Result<PixelClassifier> {
        let pin = self
            .model
            .as_ref()
            .ok_or_else(|| Error::invalid("this recipe counts the mask without a classifier"))?;
        let model = pin.verify(bytes)?;
        let n = model.classes.len();
        if usize::from(self.count.particle_class) >= n
            || self
                .count
                .specimen_class
                .is_some_and(|i| usize::from(i) >= n)
        {
            return Err(Error::invalid(
                "the recipe classes do not match the pinned classifier",
            ));
        }
        Ok(model)
    }
}

fn json_error(error: serde_json::Error) -> Error {
    // Serde error bodies can copy arbitrary fields or values supplied by the input.
    Error::invalid(format!(
        "invalid recipe JSON at line {}, column {}",
        error.line(),
        error.column()
    ))
}

impl Recipe {
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let version = serde_json::from_slice::<Version>(bytes)
            .map_err(json_error)?
            .version;
        if version != VERSION {
            return Err(Error::unsupported(format!(
                "recipe version {version}, this RVox reads version {VERSION}"
            )));
        }
        let doc: Document = serde_json::from_slice(bytes).map_err(json_error)?;
        debug_assert_eq!(doc.version, VERSION);
        let recipe = Self {
            title: doc.title,
            settings: doc.settings,
        };
        recipe.check()?;
        Ok(recipe)
    }

    pub fn to_json(&self) -> Result<String> {
        #[derive(Serialize)]
        struct Export<'a> {
            version: u32,
            title: &'a str,
            settings: &'a RecipeSettings,
        }
        self.check()?;
        serde_json::to_string_pretty(&Export {
            version: VERSION,
            title: &self.title,
            settings: &self.settings,
        })
        .map_err(json_error)
    }

    /// Identity for completed settings only. Templates can still be saved and reopened.
    pub fn settings_id(&self) -> Result<String> {
        self.complete()?;
        let text = serde_json::to_string(&self.settings).map_err(json_error)?;
        Ok(rvox_project::hash_text(&format!(
            "rvox-recipe-{VERSION}\n{text}"
        )))
    }

    /// Build a recipe from explicit method settings. Pass the requested, uncapped load options.
    /// `mask` is the mask actually used for the count, including any known frozen AUTO origin.
    pub fn from_method(
        title: String,
        load: &LoadOptions,
        voxel: VoxelType,
        mask: MaskPolicy,
        model: Option<ModelPin>,
        count: CountSettings,
    ) -> Result<Self> {
        if model.is_none() && (count.specimen_class.is_some() || count.shell_um.is_some())
            || count.specimen_class.is_none() && count.shell_um.is_some()
        {
            return Err(Error::invalid(
                "the surface rule needs a classifier and a specimen class",
            ));
        }
        let source = model.map_or(RecipeSource::Mask {}, |model| RecipeSource::Classifier {
            model: Some(model),
            particle_class: Some(count.particle_class),
            specimen: Some(count.specimen_class.map_or(Specimen::None {}, |index| {
                Specimen::Class {
                    index,
                    shell: Some(match (count.shell_um, count.shell_side) {
                        (None, _) => Shell::Off {},
                        (Some(distance_um), ShellSide::Near) => Shell::Near { distance_um },
                        (Some(distance_um), ShellSide::Away) => Shell::Away { distance_um },
                    }),
                }
            })),
        });
        let recipe = Self {
            title,
            settings: RecipeSettings {
                decimation: Some(match load.decimation {
                    Decimation::Fixed(step) => DecimationPolicy::Fixed { step },
                    Decimation::Auto => DecimationPolicy::Auto {
                        max_bytes: load.max_bytes,
                        max_dim: load.max_dim,
                    },
                }),
                sampling: Some(match load.quality {
                    LoadQuality::Fast => Sampling::Fast,
                    LoadQuality::Best => Sampling::Best,
                }),
                crop: Some(load.roi.into()),
                intensity: Some(voxel.into()),
                mask: Some(mask),
                source: Some(source),
                count: count.into(),
            },
        };
        recipe.complete()?;
        Ok(recipe)
    }

    /// Validate recorded fields even if some fields have yet to be completed.
    pub fn check(&self) -> Result<()> {
        let s = &self.settings;
        match s.decimation {
            Some(DecimationPolicy::Fixed { step: 0 }) => {
                return Err(Error::invalid("the load step must be positive"));
            }
            Some(
                DecimationPolicy::Auto { max_bytes: 0, .. }
                | DecimationPolicy::Auto { max_dim: 0, .. },
            ) => {
                return Err(Error::invalid("the Auto load limits must be positive"));
            }
            _ => (),
        }
        if s.crop
            .and_then(Crop::roi)
            .is_some_and(|r| r.dims().as_array().contains(&0))
        {
            return Err(Error::invalid(
                "the source crop must have positive extent on each axis",
            ));
        }
        if let Some(mask) = &s.mask {
            match mask.rule()? {
                None if matches!(s.source, Some(RecipeSource::Mask {})) => {
                    return Err(Error::invalid(
                        "counting mask objects requires a threshold mask",
                    ));
                }
                Some(rule) => {
                    use rvox_core::{Keep, ThresholdSource};
                    if let (Some(intensity), ThresholdSource::Manual { lower, upper }) =
                        (s.intensity, rule.source)
                    {
                        let max = intensity.voxel_type().max_value();
                        if (rule.keep != Keep::Below && lower > max)
                            || (rule.keep != Keep::Above && upper > max)
                        {
                            return Err(Error::invalid(
                                "the fixed threshold exceeds the stored voxel type",
                            ));
                        }
                    }
                }
                None => (),
            }
        }
        if let Some(RecipeSource::Classifier {
            model,
            particle_class,
            specimen,
        }) = &s.source
        {
            if let Some(pin) = model {
                pin.check()?;
            }
            if *particle_class == Some(u8::MAX) {
                return Err(Error::invalid("the counted class index must be below 255"));
            }
            if let Some(Specimen::Class { index, shell }) = specimen {
                if *index == u8::MAX || Some(*index) == *particle_class {
                    return Err(Error::invalid(
                        "the specimen class index must be below 255 and differ from the counted class",
                    ));
                }
                if let Some(Shell::Near { distance_um } | Shell::Away { distance_um }) = shell
                    && !nonnegative(*distance_um)
                {
                    return Err(Error::invalid(
                        "the surface distance must be finite and nonnegative",
                    ));
                }
            }
        }
        s.count.check()
    }

    /// Field names in the V1 JSON where settings must be completed.
    pub fn missing_fields(&self) -> Vec<&'static str> {
        let s = &self.settings;
        let c = &s.count;
        let mut missing = Vec::new();
        let mut add = |field, is_missing| {
            if is_missing {
                missing.push(field);
            }
        };
        add("decimation", s.decimation.is_none());
        add("sampling", s.sampling.is_none());
        add("crop", s.crop.is_none());
        add("intensity", s.intensity.is_none());
        add("mask", s.mask.is_none());
        add("source", s.source.is_none());
        if let Some(RecipeSource::Classifier {
            model,
            particle_class,
            specimen,
        }) = &s.source
        {
            add("source.model", model.is_none());
            add("source.particle_class", particle_class.is_none());
            add("source.specimen", specimen.is_none());
            if let Some(Specimen::Class { shell, .. }) = specimen {
                add("source.specimen.shell", shell.is_none());
            }
        }
        add("count.min_diameter_um", c.min_diameter_um.is_none());
        add("count.max_diameter_um", c.max_diameter_um.is_none());
        add("count.min_sphericity", c.min_sphericity.is_none());
        add("count.max_elongation", c.max_elongation.is_none());
        add("count.review_margin", c.review_margin.is_none());
        add("count.clump_volume_factor", c.clump_volume_factor.is_none());
        add("count.split", c.split.is_none());
        add("count.connectivity", c.connectivity.is_none());
        add("count.block_voxels", c.block_voxels.is_none());
        add("count.margin_voxels", c.margin_voxels.is_none());
        add(
            "count.max_object_box_voxels",
            c.max_object_box_voxels.is_none(),
        );
        missing
    }

    pub fn complete(&self) -> Result<CompleteRecipe> {
        self.check()?;
        let unknown = self.missing_fields();
        if !unknown.is_empty() {
            return Err(Error::invalid(format!(
                "complete these recipe fields before use: {}",
                unknown.join(", ")
            )));
        }
        let s = &self.settings;
        // All required fields are present after the missing-fields check.
        let (model, particle_class, specimen_class, shell_um, shell_side) =
            match s.source.as_ref().unwrap() {
                RecipeSource::Mask {} => (None, 0, None, None, ShellSide::Near),
                RecipeSource::Classifier {
                    model,
                    particle_class,
                    specimen,
                } => {
                    let (index, distance, side) = match specimen.unwrap() {
                        Specimen::None {} => (None, None, ShellSide::Near),
                        Specimen::Class { index, shell } => {
                            let (distance, side) = match shell.unwrap() {
                                Shell::Off {} => (None, ShellSide::Near),
                                Shell::Near { distance_um } => (Some(distance_um), ShellSide::Near),
                                Shell::Away { distance_um } => (Some(distance_um), ShellSide::Away),
                            };
                            (Some(index), distance, side)
                        }
                    };
                    (
                        model.clone(),
                        particle_class.unwrap(),
                        index,
                        distance,
                        side,
                    )
                }
            };
        let (rules, split, tiling) = s.count.checked_configuration()?;
        Ok(CompleteRecipe {
            intensity: s.intensity.unwrap(),
            decimation: s.decimation.unwrap(),
            sampling: s.sampling.unwrap(),
            crop: s.crop.unwrap(),
            mask: s.mask.as_ref().unwrap().rule()?,
            count: CountSettings {
                particle_class,
                specimen_class,
                shell_um,
                shell_side,
                rules,
                split,
                tiling,
            },
            model,
        })
    }
}

fn nonnegative(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

impl CountRules {
    fn check(&self) -> Result<()> {
        for (label, value) in [
            ("minimum diameter", self.min_diameter_um),
            ("minimum sphericity", self.min_sphericity),
            ("review margin", self.review_margin),
            ("maximum diameter", finite_limit(self.max_diameter_um)),
            ("maximum elongation", finite_limit(self.max_elongation)),
            (
                "clump volume factor",
                finite_limit(self.clump_volume_factor),
            ),
        ] {
            if value.is_some_and(|v| !nonnegative(v)) {
                return Err(Error::invalid(format!(
                    "the {label} must be finite and nonnegative"
                )));
            }
        }
        if let (Some(min), Some(max)) = (self.min_diameter_um, self.max_diameter_um)
            && min > max.number()
        {
            return Err(Error::invalid("the minimum diameter exceeds the maximum"));
        }
        if let Some(Split::Watershed {
            min_depth_um,
            smooth_vox,
        }) = self.split
        {
            if !nonnegative(min_depth_um) || !(0.0..=64.0).contains(&smooth_vox) {
                return Err(Error::invalid(
                    "watershed needs a nonnegative depth and smoothing from 0 to 64 voxels",
                ));
            }
            if self.connectivity == Some(Neighbors::Six) {
                return Err(Error::invalid("watershed splitting uses 26 neighbours"));
            }
        }
        if self.block_voxels.is_some_and(|block| block.contains(&0))
            || self.margin_voxels == Some(0)
        {
            return Err(Error::invalid(
                "the count tile size and overlap must be positive",
            ));
        }
        Ok(())
    }

    /// Validate and resolve all object rules without requiring a recipe source.
    pub fn checked_configuration(&self) -> Result<(ObjectRules, Option<SplitOptions>, TilingOptions)> {
        self.check()?;
        self.configuration().ok_or_else(|| Error::invalid("the count settings are incomplete"))
    }

    fn configuration(&self) -> Option<(ObjectRules, Option<SplitOptions>, TilingOptions)> {
        let rules = ObjectRules {
            min_diameter_um: self.min_diameter_um?,
            max_diameter_um: self.max_diameter_um?.number(),
            min_sphericity: self.min_sphericity?,
            max_elongation: self.max_elongation?.number(),
            review_margin: self.review_margin?,
            clump_volume_factor: self.clump_volume_factor?.number(),
        };
        let split = match self.split? {
            Split::Off {} => None,
            Split::Watershed {
                min_depth_um,
                smooth_vox,
            } => Some(SplitOptions {
                min_depth_um,
                smooth_vox,
            }),
        };
        let tiling = TilingOptions {
            block: self.block_voxels?,
            margin: self.margin_voxels?,
            max_object_voxels: self.max_object_box_voxels?,
            connectivity: match self.connectivity? {
                Neighbors::Six => Connectivity::Six,
                Neighbors::TwentySix => Connectivity::TwentySix,
            },
        };
        Some((rules, split, tiling))
    }
}

fn finite_limit(limit: Option<Limit>) -> Option<f64> {
    match limit {
        Some(Limit::Value { value }) => Some(value),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
