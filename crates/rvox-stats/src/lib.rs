//! # rvox-stats - compare groups of specimens
//!
//! Input: one number per specimen (for example a particle count, or a count per mm2),
//! collected in named [`Group`]s. The unit is the specimen. Output: descriptive numbers, a
//! rank-based test with plain-language notes about its limits, and the layout numbers of a
//! dot plot. No drawing and no file access happen here.
//!
//! ```
//! use rvox_stats::*;
//! let groups = vec![
//!     Group { name: "A".into(), values: vec![214.0, 188.0, 243.0, 201.0] },
//!     Group { name: "B".into(), values: vec![96.0, 131.0, 88.0, 117.0] },
//!     Group { name: "C".into(), values: vec![12.0, 31.0, 8.0, 19.0] },
//! ];
//! let table = summarize(&groups)?;              // n, median, quartiles, ... per group
//! let test = compare(&groups)?;                 // Kruskal-Wallis (3+ groups) or Mann-Whitney (2)
//! let pairs = pairwise(&groups)?;               // every pair, Holm-adjusted
//! let pair_notes = pairwise_notes(&groups)?;    // limits of the pair table
//! let axis = nice_axis(8.0, 243.0, 5, true);    // value axis with ticks
//! let dots = dot_layout(&groups, (axis.max - axis.min) * 0.03);
//! let report = report_text(&groups, &test, "Particles per specimen");
//! let csv = values_csv(&groups, "particles");
//! # assert_eq!((table.len(), pairs.len(), dots.len()), (3, 3, 12));
//! # let _ = (pair_notes, report, csv);
//! # Ok::<(), rvox_core::Error>(())
//! ```
//!
//! ## What to show with a result
//! * Every value, not only a summary: [`dot_layout`] plus the median of each group.
//! * [`TestResult::notes`] and [`pairwise_notes`]. With few specimens the notes carry
//!   important limits, for example that 3 against 3 specimens can never give p < 0.05.
//!
//! ## Conventions
//! * Values that are NaN or infinite are an error for summaries and tests. The layout and
//!   text functions leave them out instead.
//! * Empty groups are allowed in [`summarize`] and left out of the tests (with a note).
//! * Mann-Whitney: `statistic` is U of the first group; a positive effect size means that
//!   the second group has the higher values.

mod hypothesis;
mod plot;
mod special;
mod summary;
mod text;

pub use hypothesis::{PairResult, TestResult, compare, group_size_warning, holm, kruskal_wallis, mann_whitney, pairwise, pairwise_notes, rank_with_ties};
pub use plot::{Axis, DOT_STEP, Dot, dot_layout, nice_axis};
pub use special::{chi_square_sf, erfc, gamma_q, ln_gamma, normal_sf};
pub use summary::{Group, GroupSummary, median, per_area, quantile, summarize};
pub use text::{report_text, values_csv};
