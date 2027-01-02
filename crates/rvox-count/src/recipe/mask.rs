use rvox_core::{
    Error, ExtentMinimum, ForEachScan, Keep, MaskRule, PhysicalMinimum, Result, ThresholdMethod,
    ThresholdRule, ThresholdSource,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MaskPolicy {
    Unmasked {},
    Threshold {
        threshold: ThresholdPolicy,
        cleanup: Vec<Cleanup>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ThresholdPolicy {
    Fixed {
        samples: ThresholdLimits<u32>,
    },
    PerScan {
        method: AutoMethod,
        indices: ThresholdLimits<u8>,
    },
    FrozenAuto {
        method: AutoMethod,
        indices: ThresholdLimits<u8>,
        samples: ThresholdLimits<u32>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "keep", rename_all = "snake_case", deny_unknown_fields)]
pub enum ThresholdLimits<T> {
    Above { lower: T },
    Below { upper: T },
    Between { lower: T, upper: T },
}

impl<T: Copy + Default> ThresholdLimits<T> {
    fn of(keep: Keep, lower: T, upper: T) -> Self {
        match keep {
            Keep::Above => Self::Above { lower },
            Keep::Below => Self::Below { upper },
            Keep::Between => Self::Between { lower, upper },
        }
    }

    fn parts(self) -> (Keep, T, T) {
        match self {
            Self::Above { lower } => (Keep::Above, lower, T::default()),
            Self::Below { upper } => (Keep::Below, T::default(), upper),
            Self::Between { lower, upper } => (Keep::Between, lower, upper),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "algorithm", rename_all = "snake_case", deny_unknown_fields)]
pub enum AutoMethod {
    Otsu {},
    MultiOtsu {},
    Triangle {},
    Li {},
    Yen {},
    KMeans { k: u8 },
}

impl From<AutoMethod> for ThresholdMethod {
    fn from(method: AutoMethod) -> Self {
        match method {
            AutoMethod::Otsu {} => Self::Otsu,
            AutoMethod::MultiOtsu {} => Self::MultiOtsu,
            AutoMethod::Triangle {} => Self::Triangle,
            AutoMethod::Li {} => Self::Li,
            AutoMethod::Yen {} => Self::Yen,
            AutoMethod::KMeans { k } => Self::KMeans { k },
        }
    }
}

impl From<ThresholdMethod> for AutoMethod {
    fn from(method: ThresholdMethod) -> Self {
        match method {
            ThresholdMethod::Otsu => Self::Otsu {},
            ThresholdMethod::MultiOtsu => Self::MultiOtsu {},
            ThresholdMethod::Triangle => Self::Triangle {},
            ThresholdMethod::Li => Self::Li {},
            ThresholdMethod::Yen => Self::Yen {},
            ThresholdMethod::KMeans { k } => Self::KMeans { k },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cleanup {
    MinimumVoxels { voxels: u64 },
    MinimumVolume { um3: f64 },
    MinimumEquivalentDiameter { um: f64 },
    MinimumLongestExtent { um: f64 },
    MinimumShortestExtent { um: f64 },
    FillHoles {},
    Grow { voxels: u32 },
}

impl MaskPolicy {
    /// Convert an effective recorded threshold. A fixed rule alone carries no frozen-auto origin.
    pub fn from_rule(rule: ThresholdRule) -> Result<Self> {
        rule.check()?;
        let threshold = match rule.source {
            ThresholdSource::Manual { lower, upper } => ThresholdPolicy::Fixed {
                samples: ThresholdLimits::of(rule.keep, lower, upper),
            },
            ThresholdSource::Auto {
                method,
                lower,
                upper,
            } => ThresholdPolicy::PerScan {
                method: method.into(),
                indices: ThresholdLimits::of(rule.keep, lower, upper),
            },
        };
        let mut cleanup = Vec::new();
        if let Some(physical) = rule.physical {
            cleanup.push(match physical {
                PhysicalMinimum::VolumeUm3(um3) => Cleanup::MinimumVolume { um3 },
                PhysicalMinimum::DiameterUm(um) => Cleanup::MinimumEquivalentDiameter { um },
            });
        } else if let Some(extent) = rule.extent {
            cleanup.push(if extent.all_axes {
                Cleanup::MinimumShortestExtent { um: extent.um }
            } else {
                Cleanup::MinimumLongestExtent { um: extent.um }
            });
        } else if rule.min_object_voxels > 1 {
            cleanup.push(Cleanup::MinimumVoxels {
                voxels: rule.min_object_voxels,
            });
        }
        if rule.fill_holes {
            cleanup.push(Cleanup::FillHoles {});
        }
        if rule.grow_voxels > 0 {
            cleanup.push(Cleanup::Grow {
                voxels: rule.grow_voxels,
            });
        }
        Ok(Self::Threshold { threshold, cleanup })
    }

    /// Convert the mask in force at a new count, including the choice to freeze an automatic rule.
    pub fn from_project_mask(stored: MaskRule) -> Result<Self> {
        stored.rule.check()?;
        let mut mask = Self::from_rule(stored.for_scan())?;
        if stored.each == ForEachScan::SameNumbers
            && let ThresholdSource::Auto {
                method,
                lower,
                upper,
            } = stored.rule.source
            && let Self::Threshold { threshold, .. } = &mut mask
        {
            *threshold = ThresholdPolicy::FrozenAuto {
                method: method.into(),
                indices: ThresholdLimits::of(stored.rule.keep, lower, upper),
                samples: ThresholdLimits::of(stored.rule.keep, stored.lower, stored.upper),
            };
        }
        Ok(mask)
    }

    pub fn rule(&self) -> Result<Option<ThresholdRule>> {
        let Self::Threshold { threshold, cleanup } = self else {
            return Ok(None);
        };
        let mut rule = threshold.rule()?;
        let mut previous = 0;
        for &step in cleanup {
            let rank = match step {
                Cleanup::FillHoles {} => 2,
                Cleanup::Grow { .. } => 3,
                _ => 1,
            };
            if rank <= previous {
                return Err(Error::invalid(
                    "cleanup must be ordered as minimum size, fill holes, then grow, with one operation per stage",
                ));
            }
            previous = rank;
            match step {
                Cleanup::MinimumVoxels { voxels } if (2..=i32::MAX as u64).contains(&voxels) => {
                    rule.min_object_voxels = voxels
                }
                Cleanup::MinimumVolume { um3 } => {
                    rule.set_physical(PhysicalMinimum::VolumeUm3(um3))
                }
                Cleanup::MinimumEquivalentDiameter { um } => {
                    rule.set_physical(PhysicalMinimum::DiameterUm(um))
                }
                Cleanup::MinimumLongestExtent { um } => rule.set_extent(ExtentMinimum {
                    um,
                    all_axes: false,
                }),
                Cleanup::MinimumShortestExtent { um } => {
                    rule.set_extent(ExtentMinimum { um, all_axes: true })
                }
                Cleanup::FillHoles {} => rule.fill_holes = true,
                Cleanup::Grow { voxels } if voxels > 0 => rule.grow_voxels = voxels,
                _ => {
                    return Err(Error::invalid(
                        "the voxel cleanup size is outside the supported range",
                    ));
                }
            }
        }
        rule.check()?;
        Ok(Some(rule))
    }
}

impl ThresholdPolicy {
    pub(super) fn rule(self) -> Result<ThresholdRule> {
        let fixed = |samples: ThresholdLimits<u32>| {
            let (keep, lower, upper) = samples.parts();
            ThresholdRule::manual(keep, lower, upper)
        };
        let automatic = |method: AutoMethod, indices: ThresholdLimits<u8>| {
            let (keep, lower, upper) = indices.parts();
            let method = method.into();
            let mut rule = ThresholdRule::auto(method, keep);
            rule.source = ThresholdSource::Auto {
                method,
                lower,
                upper,
            };
            rule
        };
        let rule = match self {
            Self::Fixed { samples } => fixed(samples),
            Self::PerScan { method, indices } => automatic(method, indices),
            Self::FrozenAuto {
                method,
                indices,
                samples,
            } => {
                let original = automatic(method, indices);
                original.check()?;
                let effective = fixed(samples);
                if original.keep != effective.keep {
                    return Err(Error::invalid(
                        "the frozen threshold must keep the same side as its automatic method",
                    ));
                }
                effective
            }
        };
        rule.check()?;
        Ok(rule)
    }
}
