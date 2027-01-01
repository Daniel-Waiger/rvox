//! Header-only checks of a complete recipe against one linked scan.

pub use crate::probe::{SourceKind, SourceProbe, probe_source};
use rvox_core::{Dims, Error, LoadOptions, LoadQuality, Result, Roi, VoxelType};
use rvox_count::recipe::{
    AutoMethod, CompleteRecipe, DecimationPolicy, MaskPolicy, Recipe, ThresholdLimits, ThresholdPolicy,
};

/// A checked recipe and its original mask policy, including the origin of frozen Auto values.
#[derive(Clone, Debug)]
pub struct RecipePlan {
    pub complete: CompleteRecipe,
    pub mask: MaskPolicy,
}

impl RecipePlan {
    pub fn new(recipe: &Recipe) -> Result<Self> {
        let complete = recipe.complete()?;
        let mask = recipe.settings.mask.clone().ok_or_else(|| Error::invalid("the recipe mask is unknown"))?;
        Ok(Self { complete, mask })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScanContext {
    /// Known, full-resolution XYZ spacing from the project, including a manual correction.
    pub project_spacing_um: Option<[f64; 3]>,
    /// Independently measured resolution, when recorded by the project.
    pub measured_resolution_um: Option<f64>,
}

/// Available target limits for resolving Auto and assessing the loaded grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadCaps {
    pub max_bytes: u64,
    pub max_dim: u32,
}

impl Default for LoadCaps {
    fn default() -> Self {
        Self { max_bytes: u64::MAX, max_dim: u32::MAX }
    }
}

impl LoadCaps {
    fn for_options(options: &LoadOptions) -> Self {
        Self { max_bytes: options.max_bytes, max_dim: options.max_dim }
    }

    fn contains(self, dims: Dims, voxel: VoxelType) -> bool {
        dims.max_dim() <= self.max_dim.max(1) && byte_count(dims, voxel) <= u128::from(self.max_bytes.max(1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActualSampling {
    Native,
    XyAverageZStride,
    XyzAverage,
}

impl ActualSampling {
    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "Native samples",
            Self::XyAverageZStride => "XY box averaging with Z stride",
            Self::XyzAverage => "XYZ box averaging",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub source_kind: SourceKind,
    pub source_dims: Dims,
    /// The clamped half-open region in source voxel coordinates.
    pub roi: Roi,
    pub dims: Dims,
    pub voxel: VoxelType,
    pub step: u32,
    pub sampling: ActualSampling,
    pub source_spacing_um: Option<[f64; 3]>,
    pub pitch_um: Option<[f64; 3]>,
    pub measured_resolution_um: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThresholdAssessment {
    Unmasked,
    Fixed { samples: ThresholdLimits<u32> },
    FrozenAuto { method: AutoMethod, indices: ThresholdLimits<u8>, samples: ThresholdLimits<u32> },
    PerScanPending { method: AutoMethod, indices: ThresholdLimits<u8> },
}

impl From<&MaskPolicy> for ThresholdAssessment {
    fn from(mask: &MaskPolicy) -> Self {
        match mask {
            MaskPolicy::Unmasked {} => Self::Unmasked,
            MaskPolicy::Threshold { threshold, .. } => match *threshold {
                ThresholdPolicy::Fixed { samples } => Self::Fixed { samples },
                ThresholdPolicy::FrozenAuto { method, indices, samples } => Self::FrozenAuto { method, indices, samples },
                ThresholdPolicy::PerScan { method, indices } => Self::PerScanPending { method, indices },
            },
        }
    }
}

/// A finding drawn from scan headers and method settings. Messages contain no scan identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    IntensityMismatch { expected: VoxelType, observed: VoxelType },
    RecipeRegionEmpty,
    CurrentRegionEmpty,
    RecipeRegionClipped,
    CurrentRegionClipped,
    RecipeGridTooLarge,
    CurrentGridTooLarge,
    MissingMaskCalibration,
    MaskVolumeCutoffOutOfRange,
    MaskExtentCutoffOutOfRange,
    MissingCountCalibration,
    VoxelPitchUnknown,
    AutoCapsReduced,
    RecipeGridExceedsCaps,
    CurrentGridExceedsCaps,
    CurrentGridDiffers,
    VolumeReadBeforeCrop,
}

impl Issue {
    pub fn message(&self) -> &'static str {
        match self {
            Self::IntensityMismatch { .. } => "The scan's raw voxel type differs from the recipe intensity type.",
            Self::RecipeRegionEmpty => "The recipe crop has no voxels inside this scan.",
            Self::CurrentRegionEmpty => "The current load crop has no voxels inside this scan.",
            Self::RecipeRegionClipped => "The recipe crop is clipped to the scan boundaries.",
            Self::CurrentRegionClipped => "The current load crop is clipped to the scan boundaries.",
            Self::RecipeGridTooLarge => "The recipe grid size exceeds the loader's representable range.",
            Self::CurrentGridTooLarge => "The current load grid size exceeds the loader's representable range.",
            Self::MissingMaskCalibration => "The physical mask cleanup requires a known voxel pitch.",
            Self::MaskVolumeCutoffOutOfRange => "The minimum mask object size cannot be represented in loaded voxels.",
            Self::MaskExtentCutoffOutOfRange => "The minimum mask extent cannot be represented along the loaded axes.",
            Self::MissingCountCalibration => "A physical count, classifier scale, or surface rule requires a known voxel pitch.",
            Self::VoxelPitchUnknown => "The source voxel spacing is unknown, so the loaded voxel pitch is unknown.",
            Self::AutoCapsReduced => "The scan check uses Auto caps reduced to the available target limits.",
            Self::RecipeGridExceedsCaps => "The recipe grid exceeds the available load limits.",
            Self::CurrentGridExceedsCaps => "The current load grid exceeds the available load limits.",
            Self::CurrentGridDiffers => "The recipe and the current load settings produce different grids.",
            Self::VolumeReadBeforeCrop => "The volume file is read in full before cropping or downsampling.",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScanAssessment {
    pub recipe_grid: Option<Grid>,
    pub current_grid: Option<Grid>,
    pub recipe_caps: Option<LoadCaps>,
    pub effective_recipe_caps: Option<LoadCaps>,
    pub current_caps: LoadCaps,
    pub threshold: ThresholdAssessment,
    pub blockers: Vec<Issue>,
    pub advisories: Vec<Issue>,
}

/// Predict the recipe and current load grids without opening any source data.
pub fn assess_scan(
    plan: &RecipePlan,
    source: &SourceProbe,
    context: ScanContext,
    current: &LoadOptions,
    caps: LoadCaps,
) -> ScanAssessment {
    let recipe_caps = match plan.complete.decimation() {
        DecimationPolicy::Auto { max_bytes, max_dim } => Some(LoadCaps { max_bytes, max_dim }),
        DecimationPolicy::Fixed { .. } => None,
    };
    let recipe_options = plan.complete.load_options(caps.max_bytes, caps.max_dim);
    let effective_recipe_caps = recipe_caps.map(|_| LoadCaps::for_options(&recipe_options));
    let current = LoadOptions {
        max_bytes: current.max_bytes.min(caps.max_bytes),
        max_dim: current.max_dim.min(caps.max_dim),
        ..current.clone()
    };

    let mut assessment = ScanAssessment {
        recipe_grid: None,
        current_grid: None,
        recipe_caps,
        effective_recipe_caps,
        current_caps: LoadCaps::for_options(&current),
        threshold: (&plan.mask).into(),
        blockers: Vec::new(),
        advisories: Vec::new(),
    };
    let expected = plan.complete.intensity().voxel_type();
    if expected != source.voxel {
        assessment.blockers.push(Issue::IntensityMismatch { expected, observed: source.voxel });
    }
    if recipe_caps != effective_recipe_caps {
        assessment.advisories.push(Issue::AutoCapsReduced);
    }
    if source.kind == SourceKind::VolumeFile {
        assessment.advisories.push(Issue::VolumeReadBeforeCrop);
    }

    assessment.recipe_grid = match assess_grid(source, context, &recipe_options) {
        Ok(check) => {
            if check.clipped {
                assessment.advisories.push(Issue::RecipeRegionClipped);
            }
            if !check.within_caps {
                assessment.advisories.push(Issue::RecipeGridExceedsCaps);
            }
            if let Some(issue) = mask_calibration_issue(&plan.complete, check.grid.pitch_um) {
                assessment.blockers.push(issue);
            }
            if check.grid.pitch_um.is_none() {
                assessment.advisories.push(Issue::VoxelPitchUnknown);
                if needs_count_calibration(&plan.complete) {
                    assessment.blockers.push(Issue::MissingCountCalibration);
                }
            }
            Some(check.grid)
        }
        Err(failure) => {
            assessment.blockers.push(match failure {
                GridFailure::Empty => Issue::RecipeRegionEmpty,
                GridFailure::TooLarge => Issue::RecipeGridTooLarge,
            });
            None
        }
    };
    assessment.current_grid = match assess_grid(source, context, &current) {
        Ok(check) => {
            if check.clipped {
                assessment.advisories.push(Issue::CurrentRegionClipped);
            }
            if !check.within_caps {
                assessment.advisories.push(Issue::CurrentGridExceedsCaps);
            }
            Some(check.grid)
        }
        Err(failure) => {
            assessment.advisories.push(match failure {
                GridFailure::Empty => Issue::CurrentRegionEmpty,
                GridFailure::TooLarge => Issue::CurrentGridTooLarge,
            });
            None
        }
    };
    if let (Some(recipe), Some(current)) = (&assessment.recipe_grid, &assessment.current_grid)
        && recipe != current
    {
        assessment.advisories.push(Issue::CurrentGridDiffers);
    }
    assessment
}

fn mask_calibration_issue(complete: &CompleteRecipe, pitch_um: Option<[f64; 3]>) -> Option<Issue> {
    let rule = complete.mask().filter(|rule| rule.needs_calibration())?;
    let Some(pitch_um) = pitch_um else { return Some(Issue::MissingMaskCalibration) };
    if rule.physical.is_some_and(|minimum| minimum.voxels(pitch_um).is_err()) {
        Some(Issue::MaskVolumeCutoffOutOfRange)
    } else if rule.extent.is_some_and(|minimum| minimum.voxels(pitch_um).is_err()) {
        Some(Issue::MaskExtentCutoffOutOfRange)
    } else {
        None
    }
}

fn needs_count_calibration(complete: &CompleteRecipe) -> bool {
    let count = complete.count();
    count.rules.min_diameter_um > 0.0
        || count.rules.max_diameter_um.is_finite()
        || count.split.is_some()
        || count.shell_um.is_some()
        || complete.model().is_some()
}

enum GridFailure {
    Empty,
    TooLarge,
}

struct GridCheck {
    grid: Grid,
    clipped: bool,
    within_caps: bool,
}

fn assess_grid(source: &SourceProbe, context: ScanContext, options: &LoadOptions) -> std::result::Result<GridCheck, GridFailure> {
    let requested = options.roi.unwrap_or_else(|| Roi::full(source.dims));
    let roi = requested.clamped(source.dims).ok_or(GridFailure::Empty)?;
    let region = roi.dims();
    // The loader resolves Auto from usize voxel counts and u64 byte counts. Bound these
    // before passing header dimensions in, even if no allocation is being made here.
    let counted = if source.kind == SourceKind::VolumeFile { source.dims } else { region };
    let bytes = byte_count(counted, source.voxel);
    if bytes > usize::MAX as u128 || bytes > u128::from(u64::MAX) {
        return Err(GridFailure::TooLarge);
    }
    let step = options.resolve_step(region, source.voxel.bytes());
    let dims = region.decimated(step);
    let sampling = match (step, source.kind, options.quality) {
        (1, _, _) => ActualSampling::Native,
        (_, SourceKind::SliceStack, LoadQuality::Fast) => ActualSampling::XyAverageZStride,
        _ => ActualSampling::XyzAverage,
    };
    let source_spacing_um = context.project_spacing_um.filter(valid_spacing)
        .or_else(|| source.voxel_known.then_some(source.voxel_um).filter(valid_spacing));
    let pitch_um = source_spacing_um.map(|spacing| spacing.map(|side| side * f64::from(step))).filter(valid_spacing);
    let measured_resolution_um = context.measured_resolution_um.filter(|v| v.is_finite() && *v > 0.0);
    let grid = Grid { source_kind: source.kind, source_dims: source.dims, roi, dims, voxel: source.voxel,
        step, sampling, source_spacing_um, pitch_um, measured_resolution_um };
    Ok(GridCheck { grid, clipped: roi != requested, within_caps: LoadCaps::for_options(options).contains(dims, source.voxel) })
}

fn valid_spacing(spacing: &[f64; 3]) -> bool {
    spacing.iter().all(|side| side.is_finite() && *side > 0.0)
}

fn byte_count(dims: Dims, voxel: VoxelType) -> u128 {
    u128::from(dims.x) * u128::from(dims.y) * u128::from(dims.z) * voxel.bytes() as u128
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatComparison {
    Same,
    Different,
    Unknown,
}

impl RepeatComparison {
    pub fn blocks(self) -> bool {
        self != Self::Same
    }
}

/// Compare an observed grid with recorded evidence from a prior run of the same scan.
/// Missing older-run grid or pitch evidence blocks repeat eligibility. Independently
/// measured resolution is descriptive and does not change the sampled grid.
pub fn compare_repeat(expected: Option<&Grid>, observed: &Grid) -> RepeatComparison {
    let Some(expected) = expected else { return RepeatComparison::Unknown };
    if expected.source_kind != observed.source_kind
        || expected.source_dims != observed.source_dims
        || expected.roi != observed.roi
        || expected.dims != observed.dims
        || expected.voxel != observed.voxel
        || expected.step != observed.step
        || expected.sampling != observed.sampling
    {
        return RepeatComparison::Different;
    }
    match (expected.pitch_um, observed.pitch_um) {
        (Some(a), Some(b)) if a == b => RepeatComparison::Same,
        (Some(_), Some(_)) => RepeatComparison::Different,
        _ => RepeatComparison::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Decimation;
    use rvox_count::CountSettings;
    use rvox_count::recipe::{Cleanup, RecipeSettings};
    use rvox_objects::ObjectRules;

    fn options() -> LoadOptions {
        LoadOptions { max_bytes: 4096, max_dim: 16, ..LoadOptions::default() }
    }

    fn mask(threshold: ThresholdPolicy, cleanup: Vec<Cleanup>) -> MaskPolicy {
        MaskPolicy::Threshold { threshold, cleanup }
    }

    fn fixed(cleanup: Vec<Cleanup>) -> MaskPolicy {
        mask(ThresholdPolicy::Fixed { samples: ThresholdLimits::Above { lower: 42 } }, cleanup)
    }

    fn recipe(load: &LoadOptions, mask: MaskPolicy) -> Recipe {
        let count = CountSettings { rules: ObjectRules::default(), split: None, ..CountSettings::for_object(20.0, 2.5, 0) };
        Recipe::from_method("Example".into(), load, VoxelType::U8, mask, None, count).unwrap()
    }

    fn source() -> SourceProbe {
        SourceProbe {
            path: "scan".into(), dims: Dims::new(16, 12, 10), voxel_um: [2.0, 3.0, 4.0],
            voxel_known: true, voxel: VoxelType::U8, kind: SourceKind::SliceStack, primary_only: false,
        }
    }

    #[test]
    fn auto_migration_can_change_the_grid_while_recipe_settings_stay_the_same() {
        let load = options();
        let plan = RecipePlan::new(&recipe(&load, fixed(vec![]))).unwrap();
        let scan = source();
        let current = LoadOptions { decimation: Decimation::Fixed(1), ..load.clone() };
        let before = assess_scan(&plan, &scan, ScanContext::default(), &current, LoadCaps::default());
        let caps = LoadCaps { max_bytes: 1000, max_dim: 16 };
        let after = assess_scan(&plan, &scan, ScanContext::default(), &current, caps);
        let expected = before.recipe_grid.unwrap();
        let observed = after.recipe_grid.unwrap();
        assert_eq!((expected.step, observed.step, after.current_grid.unwrap().step), (1, 2, 1));
        assert_eq!(observed.dims, Dims::new(8, 6, 5));
        assert_eq!(after.effective_recipe_caps, Some(caps));
        assert!(after.blockers.is_empty());
        assert!(after.advisories.contains(&Issue::AutoCapsReduced));
        assert!(after.advisories.contains(&Issue::CurrentGridDiffers));
        assert_eq!(compare_repeat(Some(&expected), &observed), RepeatComparison::Different);
        assert_eq!(compare_repeat(None, &observed), RepeatComparison::Unknown);
        assert!(compare_repeat(None, &observed).blocks());
        assert!(!compare_repeat(Some(&observed), &observed).blocks());
    }

    #[test]
    fn sampling_depends_on_reader_and_quality() {
        let mut load = LoadOptions { decimation: Decimation::Fixed(2), ..options() };
        let plan = RecipePlan::new(&recipe(&load, fixed(vec![]))).unwrap();
        let mut scan = source();
        let context = ScanContext { project_spacing_um: Some([5.0, 6.0, 7.0]), measured_resolution_um: None };
        load.quality = LoadQuality::Best;
        let stack = assess_scan(&plan, &scan, context, &load, LoadCaps::default());
        assert_eq!(stack.recipe_grid.unwrap().sampling, ActualSampling::XyAverageZStride);
        assert_eq!(stack.current_grid.unwrap().sampling, ActualSampling::XyzAverage);
        scan.kind = SourceKind::VolumeFile;
        let volume = assess_scan(&plan, &scan, context, &load, LoadCaps::default());
        let grid = volume.recipe_grid.unwrap();
        assert_eq!(grid.sampling, ActualSampling::XyzAverage);
        assert_eq!(grid.source_spacing_um, Some([5.0, 6.0, 7.0]));
        assert_eq!(grid.pitch_um, Some([10.0, 12.0, 14.0]));
        assert_eq!(grid.measured_resolution_um, None);
        assert!(volume.advisories.contains(&Issue::VolumeReadBeforeCrop));
        assert!(!volume.advisories.contains(&Issue::CurrentGridDiffers));
    }

    #[test]
    fn clipping_keeps_intersecting_voxels_and_empty_regions_have_no_grid() {
        let mut load = LoadOptions {
            decimation: Decimation::Fixed(2),
            roi: Some(Roi { x0: 11, y0: 4, z0: 3, x1: 22, y1: 6, z1: 9 }),
            ..options()
        };
        let plan = RecipePlan::new(&recipe(&load, fixed(vec![]))).unwrap();
        load.roi.as_mut().unwrap().x0 = 18;
        let report = assess_scan(&plan, &source(), ScanContext::default(), &load, LoadCaps::default());
        let grid = report.recipe_grid.unwrap();
        assert_eq!(grid.roi, Roi { x0: 11, y0: 4, z0: 3, x1: 16, y1: 6, z1: 9 });
        assert_eq!(grid.dims, Dims::new(3, 1, 3));
        assert!(report.advisories.contains(&Issue::RecipeRegionClipped));
        assert!(report.advisories.contains(&Issue::CurrentRegionEmpty));
        assert_eq!(report.current_grid, None);
        let plan = RecipePlan::new(&recipe(&load, fixed(vec![]))).unwrap();
        let report = assess_scan(&plan, &source(), ScanContext::default(), &load, LoadCaps::default());
        assert_eq!(report.recipe_grid, None);
        assert_eq!(report.blockers, [Issue::RecipeRegionEmpty]);
    }

    #[test]
    fn calibration_blocks_physical_rules_only_and_resolution_does_not_substitute() {
        let load = options();
        let scan = SourceProbe { voxel_known: false, ..source() };
        let context = ScanContext { measured_resolution_um: Some(6.0), ..ScanContext::default() };
        let voxel = RecipePlan::new(&recipe(&load, fixed(vec![Cleanup::MinimumVoxels { voxels: 8 }]))).unwrap();
        let report = assess_scan(&voxel, &scan, context, &load, LoadCaps::default());
        assert!(report.blockers.is_empty());
        let grid = report.recipe_grid.unwrap();
        assert_eq!(grid.measured_resolution_um, Some(6.0));
        assert_eq!(grid.pitch_um, None);
        assert_eq!(compare_repeat(Some(&grid), &grid), RepeatComparison::Unknown);

        let mut physical = recipe(&load, fixed(vec![Cleanup::MinimumVolume { um3: 10.0 }]));
        physical.settings.count.min_diameter_um = Some(1.0);
        let plan = RecipePlan::new(&physical).unwrap();
        let report = assess_scan(&plan, &scan, context, &load, LoadCaps::default());
        assert_eq!(report.blockers, [Issue::MissingMaskCalibration, Issue::MissingCountCalibration]);
        let context = ScanContext { project_spacing_um: Some([1.0; 3]), ..context };
        assert!(assess_scan(&plan, &scan, context, &load, LoadCaps::default()).blockers.is_empty());
    }

    #[test]
    fn physical_mask_cutoffs_must_fit_in_loaded_voxel_units() {
        let load = options();
        let scan = source();
        let cases = [
            (Cleanup::MinimumVolume { um3: 1e12 }, Issue::MaskVolumeCutoffOutOfRange),
            (Cleanup::MinimumShortestExtent { um: 1e10 }, Issue::MaskExtentCutoffOutOfRange),
        ];
        for (cleanup, issue) in cases {
            let plan = RecipePlan::new(&recipe(&load, fixed(vec![cleanup]))).unwrap();
            let report = assess_scan(&plan, &scan, ScanContext::default(), &load, LoadCaps::default());
            assert_eq!(report.recipe_grid.unwrap().pitch_um, Some([2.0, 3.0, 4.0]));
            assert_eq!(report.blockers, [issue]);

            let context = ScanContext { project_spacing_um: Some([100.0; 3]), ..ScanContext::default() };
            let report = assess_scan(&plan, &scan, context, &load, LoadCaps::default());
            assert!(report.blockers.is_empty());
        }
    }

    #[test]
    fn threshold_origin_is_preserved_and_intensity_mismatch_blocks() {
        let load = options();
        let method = AutoMethod::Otsu {};
        let indices = ThresholdLimits::Above { lower: 0 };
        let samples = ThresholdLimits::Above { lower: 42 };
        let policies = [
            (ThresholdPolicy::Fixed { samples }, ThresholdAssessment::Fixed { samples }),
            (ThresholdPolicy::FrozenAuto { method, indices, samples }, ThresholdAssessment::FrozenAuto { method, indices, samples }),
            (ThresholdPolicy::PerScan { method, indices }, ThresholdAssessment::PerScanPending { method, indices }),
        ];
        let scan = SourceProbe { voxel: VoxelType::U16, ..source() };
        for (policy, expected) in policies {
            let original = mask(policy, vec![]);
            let plan = RecipePlan::new(&recipe(&load, original.clone())).unwrap();
            assert_eq!(plan.mask, original);
            let report = assess_scan(&plan, &scan, ScanContext::default(), &load, LoadCaps::default());
            assert_eq!(report.threshold, expected);
            assert_eq!(report.blockers, [Issue::IntensityMismatch { expected: VoxelType::U8, observed: VoxelType::U16 }]);
        }
    }

    #[test]
    fn incomplete_recipe_cannot_create_a_plan() {
        let template = Recipe { title: "Template".into(), settings: RecipeSettings::default() };
        assert!(RecipePlan::new(&template).is_err());
    }
}
