//! # rvox-export - image, image-sequence and movie export, plus overlay burn-in
//!
//! All functions take an [`rvox_core::Frame`] (8-bit sRGB RGBA, row 0 on top).
//!
//! ## Still images
//! ```no_run
//! # use rvox_export::*; use rvox_core::Frame; use std::path::Path;
//! let frame = Frame::filled(64, 64, [255, 0, 0, 255]);
//! let fmt = ImageFormat::from_path(Path::new("shot.png")).unwrap_or(ImageFormat::Png);
//! save_frame(&frame, Path::new("out/shot.png"), fmt).unwrap(); // creates "out/"
//! ```
//! PNG (fast compression), TIFF and BMP store RGB (alpha dropped: frames are
//! opaque); JPEG stores RGB at the given quality (1..=100).
//!
//! ## Image sequences
//! `SequenceWriter::new(dir, "turn_", ImageFormat::Png, 4)` then `write(&frame)`
//! for each frame gives `turn_0000.png`, `turn_0001.png`, ... `finish()` returns
//! the written paths. Every frame must have the size of the first one.
//!
//! ## Movies (MJPEG AVI, no external tools)
//! `AviWriter::create(path, w, h, fps, quality)`, `write_frame` per frame,
//! `finish()` returns [`AviInfo`]. Odd frame sizes are **cropped** to even
//! (the last column/row is dropped); all frames must have the size given to
//! `create`. Files are limited to about 1.9 GB (AVI 1.0): the frame that would
//! exceed it is rejected with an error, and `finish` still yields a valid file
//! of what was written. Dropping the writer without `finish` also finalises
//! the file (errors ignored).
//!
//! ## Movies (MP4 / H.264, Windows only)
//! `Mp4Writer::create(path, w, h, fps, quality)`, `write_frame`, `finish()`
//! returns [`Mp4Info`]. Uses the H.264 encoder built into Windows (Media
//! Foundation), so nothing extra is installed; on other systems `create`
//! returns `Error::Unsupported` (`Mp4Writer::supported()` tells in advance).
//! Frames up to 4096x2304; odd sizes are cropped to even. No size limit like
//! AVI's 1.9 GB.
//!
//! ## Overlay burn-in (CPU, alpha-blended, clipped to the frame)
//! [`draw_line`], [`draw_rect`], [`draw_text`] (built-in 5x7 font, printable
//! ASCII plus `µ`), [`text_width`], [`draw_scale_bar`] (bar with end ticks,
//! centred label, dark outline, placed in a [`Corner`]).
//! Colours are straight `[r, g, b, a]`.

mod avi;
mod font;
mod mp4;
mod overlay;
mod still;

pub use avi::{AviInfo, AviWriter};
pub use mp4::{MP4_MAX_HEIGHT, MP4_MAX_WIDTH, Mp4Info, Mp4Writer, mp4_bitrate};
pub use overlay::{Corner, draw_line, draw_rect, draw_scale_bar, draw_text, text_width};
pub use still::{ImageFormat, SequenceWriter, save_frame};

#[cfg(test)]
mod tests;
