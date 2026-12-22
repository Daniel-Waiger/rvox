use image::codecs::bmp::BmpEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::tiff::TiffEncoder;
use image::{ExtendedColorType, ImageEncoder};
use rvox_core::{Error, Frame, Result};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

/// Still image file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Tiff,
    /// Quality 1..=100.
    Jpeg { quality: u8 },
    Bmp,
}

impl ImageFormat {
    /// Guess from the file extension (case-insensitive). JPEG gets quality 90.
    pub fn from_path(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "tif" | "tiff" => Some(Self::Tiff),
            "jpg" | "jpeg" => Some(Self::Jpeg { quality: 90 }),
            "bmp" => Some(Self::Bmp),
            _ => None,
        }
    }
    /// Canonical file extension without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Tiff => "tif",
            Self::Jpeg { .. } => "jpg",
            Self::Bmp => "bmp",
        }
    }
}

pub(crate) fn check_frame(frame: &Frame) -> Result<()> {
    if frame.width == 0
        || frame.height == 0
        || frame.rgba.len() != frame.width as usize * frame.height as usize * 4
    {
        return Err(Error::invalid(format!(
            "frame: {} bytes for {}x{}",
            frame.rgba.len(),
            frame.width,
            frame.height
        )));
    }
    Ok(())
}

/// Packed RGB copy of a frame (alpha dropped).
pub(crate) fn rgb_of(frame: &Frame) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(frame.rgba.len() / 4 * 3);
    let (pixels, _) = frame.rgba.as_chunks::<4>();
    for p in pixels {
        rgb.extend_from_slice(&p[..3]);
    }
    rgb
}

/// Save a frame. Creates parent folders. Alpha is dropped for every format.
pub fn save_frame(frame: &Frame, path: &Path, format: ImageFormat) -> Result<()> {
    check_frame(frame)?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let rgb = rgb_of(frame);
    let file = File::create(path).map_err(|e| Error::io(path, e))?;
    let mut w = BufWriter::new(file);
    let (width, height) = (frame.width, frame.height);
    let c = ExtendedColorType::Rgb8;
    let enc_err = |e: image::ImageError| Error::other(format!("encoding {}: {e}", path.display()));
    match format {
        ImageFormat::Png => PngEncoder::new_with_quality(&mut w, CompressionType::Fast, FilterType::Sub)
            .write_image(&rgb, width, height, c)
            .map_err(enc_err)?,
        ImageFormat::Tiff => TiffEncoder::new(&mut w)
            .write_image(&rgb, width, height, c)
            .map_err(enc_err)?,
        ImageFormat::Jpeg { quality } => JpegEncoder::new_with_quality(&mut w, quality.clamp(1, 100))
            .write_image(&rgb, width, height, c)
            .map_err(enc_err)?,
        ImageFormat::Bmp => BmpEncoder::new(&mut w)
            .write_image(&rgb, width, height, c)
            .map_err(enc_err)?,
    }
    w.flush().map_err(|e| Error::io(path, e))
}

/// Writes numbered images `prefix0000.ext`.
pub struct SequenceWriter {
    dir: PathBuf,
    prefix: String,
    format: ImageFormat,
    digits: usize,
    size: Option<(u32, u32)>,
    paths: Vec<PathBuf>,
}

impl SequenceWriter {
    /// Creates `dir` if needed. `digits` is the zero-padding width (1..=12).
    pub fn new(dir: &Path, prefix: &str, format: ImageFormat, digits: usize) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            prefix: prefix.to_string(),
            format,
            digits: digits.clamp(1, 12),
            size: None,
            paths: Vec::new(),
        })
    }

    /// Write the next frame; it must match the size of the first.
    pub fn write(&mut self, frame: &Frame) -> Result<PathBuf> {
        let size = (frame.width, frame.height);
        match self.size {
            None => self.size = Some(size),
            Some(s) if s != size => {
                return Err(Error::invalid(format!(
                    "sequence frame is {}x{}, expected {}x{}",
                    size.0, size.1, s.0, s.1
                )));
            }
            _ => {}
        }
        let name = format!(
            "{}{:0width$}.{}",
            self.prefix,
            self.paths.len(),
            self.format.extension(),
            width = self.digits
        );
        let path = self.dir.join(name);
        save_frame(frame, &path, self.format)?;
        self.paths.push(path.clone());
        Ok(path)
    }

    /// All paths written so far.
    pub fn finish(self) -> Result<Vec<PathBuf>> {
        Ok(self.paths)
    }
}
