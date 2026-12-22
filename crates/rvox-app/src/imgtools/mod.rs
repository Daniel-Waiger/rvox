//! Image tools for the user manual, run without a window: `rvox annotate` (numbered callouts on a
//! screenshot) and `rvox compose` (before / after picture). Both draw with egui's painter into a
//! CPU canvas ([`raster`]), so lines are anti-aliased and text uses real fonts.

pub mod annotate;
pub mod compose;
pub mod raster;
