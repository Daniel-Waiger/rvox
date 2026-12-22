//! Screenshots, sidecar files and video recording of a tour.

use super::target::SidecarEntry;
use egui::{ColorImage, Rect};
use rvox_core::Frame;
use rvox_export::{ImageFormat, Mp4Writer, save_frame};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// A captured window image still on its way from the GPU.
pub type Slot = Arc<Mutex<Option<Arc<ColorImage>>>>;

/// Frames of a recording delivered by the GPU, by sequence number.
pub type Inbox = Arc<Mutex<BTreeMap<u64, Arc<ColorImage>>>>;

pub fn to_frame(img: &ColorImage) -> Result<Frame, String> {
    let [w, h] = img.resolution();
    let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
    Frame::new(w as u32, h as u32, rgba).map_err(|e| e.to_string())
}

/// The part of the window image inside `crop` (window points; `scale` = image pixels per point).
pub fn crop_frame(img: &ColorImage, crop: Rect, scale: f32) -> Result<Frame, String> {
    let [w, h] = img.resolution();
    let x0 = ((crop.min.x * scale).round().max(0.0) as usize).min(w);
    let y0 = ((crop.min.y * scale).round().max(0.0) as usize).min(h);
    let x1 = ((crop.max.x * scale).round().max(0.0) as usize).min(w);
    let y1 = ((crop.max.y * scale).round().max(0.0) as usize).min(h);
    if x1 <= x0 || y1 <= y0 {
        return Err(format!("the crop box {crop:?} is outside the {w}x{h} window image"));
    }
    let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        for p in &img.pixels()[y * w + x0..y * w + x1] {
            rgba.extend_from_slice(&p.to_array());
        }
    }
    Frame::new((x1 - x0) as u32, (y1 - y0) as u32, rgba).map_err(|e| e.to_string())
}

/// JSON text of a sidecar file.
pub fn sidecar_json(image_name: &str, size: (u32, u32), window: (f32, f32), crop: Rect, targets: &[SidecarEntry], texts: &[SidecarEntry]) -> String {
    let list = |v: &[SidecarEntry], key: &str| -> serde_json::Value {
        v.iter().map(|e| serde_json::json!({ key: e.id, "x": e.rect[0], "y": e.rect[1], "w": e.rect[2], "h": e.rect[3], "clipped": e.clipped })).collect::<Vec<_>>().into()
    };
    let v = serde_json::json!({
        "image": image_name,
        "width": size.0,
        "height": size.1,
        "window": [window.0, window.1],
        "crop": [crop.min.x, crop.min.y, crop.width(), crop.height()],
        "targets": list(targets, "id"),
        "texts": list(texts, "text"),
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// Write `name.png` and `name.json` into `dir`.
pub fn save_shot(dir: &Path, name: &str, frame: &Frame, json: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let png = dir.join(format!("{name}.png"));
    save_frame(frame, &png, ImageFormat::Png).map_err(|e| format!("could not save {}: {e}", png.display()))?;
    let js = dir.join(format!("{name}.json"));
    std::fs::write(&js, json).map_err(|e| format!("could not save {}: {e}", js.display()))?;
    Ok(png)
}

/// Video quality used when a script does not give `quality=`.
pub const DEFAULT_VIDEO_QUALITY: u8 = 85;

/// Frames come back from the GPU possibly out of order; they are written in sequence.
pub struct Recorder {
    writer: Option<Mp4Writer>,
    pub path: PathBuf,
    pub fps: f32,
    /// Encoder quality 1..=100 (sets the bitrate).
    pub quality: u8,
    /// Next frame number that will be requested.
    pub next_seq: u64,
    written: u64,
    inbox: Inbox,
    pub error: Option<String>,
    size: Option<(u32, u32)>,
    /// Save every n-th frame as PNG here (debug).
    pub keep_every: Option<(u64, PathBuf)>,
    pub bytes: u64,
}

impl Recorder {
    pub fn start(path: &Path, fps: f32, quality: u8, keep_every: Option<(u64, PathBuf)>) -> Result<Self, String> {
        if !Mp4Writer::supported() {
            return Err("MP4 recording needs the Windows video encoder".into());
        }
        if let Some(d) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(d).map_err(|e| format!("could not create {}: {e}", d.display()))?;
        }
        Ok(Self { writer: None, path: path.to_path_buf(), fps, quality: quality.clamp(1, 100), next_seq: 0, written: 0, inbox: Arc::default(), error: None, size: None, keep_every, bytes: 0 })
    }

    /// The closure-friendly handle a screenshot callback delivers into.
    pub fn sender(&self) -> (u64, Inbox) {
        (self.next_seq, self.inbox.clone())
    }

    pub fn in_flight(&self) -> u64 {
        self.next_seq - self.written
    }

    /// Write every frame that is complete and next in line.
    pub fn drain(&mut self) {
        loop {
            let img = {
                let Ok(mut m) = self.inbox.lock() else { return };
                match m.remove(&self.written) {
                    Some(i) => i,
                    None => return,
                }
            };
            if self.error.is_none()
                && let Err(e) = self.write(&img)
            {
                self.error = Some(e);
            }
            self.written += 1;
        }
    }

    fn write(&mut self, img: &ColorImage) -> Result<(), String> {
        let frame = to_frame(img)?;
        if self.writer.is_none() {
            self.writer = Some(Mp4Writer::create(&self.path, frame.width, frame.height, self.fps, self.quality).map_err(|e| e.to_string())?);
            self.size = Some((frame.width, frame.height));
        }
        if let Some((n, dir)) = &self.keep_every
            && self.written.is_multiple_of(*n)
        {
            let _ = save_shot(dir, &format!("frame_{:05}", self.written), &frame, "{}");
        }
        self.writer.as_mut().ok_or("no writer")?.write_frame(&frame).map_err(|e| e.to_string())
    }

    /// Wait for the frames still in flight (up to `wait_ms`), then close the file.
    pub fn finish(mut self, wait_ms: u64) -> Result<(u64, u64), String> {
        let t = std::time::Instant::now();
        while self.in_flight() > 0 && t.elapsed().as_millis() < wait_ms as u128 {
            self.drain();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.drain();
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        let frames = self.written;
        let w = self.writer.take().ok_or("no frame was recorded")?;
        let info = w.finish().map_err(|e| e.to_string())?;
        self.bytes = info.bytes;
        Ok((frames, info.bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, pos2};

    fn gradient(w: usize, h: usize) -> ColorImage {
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                px.push(Color32::from_rgb(x as u8, y as u8, 7));
            }
        }
        ColorImage::new([w, h], px)
    }

    #[test]
    fn crop_takes_the_right_pixels() {
        let img = gradient(40, 30);
        let f = crop_frame(&img, Rect::from_min_max(pos2(5.0, 10.0), pos2(15.0, 20.0)), 1.0).unwrap();
        assert_eq!((f.width, f.height), (10, 10));
        assert_eq!(f.pixel(0, 0), [5, 10, 7, 255]);
        assert_eq!(f.pixel(9, 9), [14, 19, 7, 255]);
    }

    #[test]
    fn crop_scales_and_clamps_to_the_image() {
        let img = gradient(40, 30);
        let f = crop_frame(&img, Rect::from_min_max(pos2(10.0, 5.0), pos2(1000.0, 1000.0)), 2.0).unwrap();
        assert_eq!((f.width, f.height), (20, 20));
        assert_eq!(f.pixel(0, 0), [20, 10, 7, 255]);
        assert!(crop_frame(&img, Rect::from_min_max(pos2(100.0, 100.0), pos2(120.0, 120.0)), 1.0).is_err());
    }

    #[test]
    fn sidecar_json_has_the_documented_fields() {
        let crop = Rect::from_min_max(pos2(100.0, 200.0), pos2(300.0, 400.0));
        let t = vec![SidecarEntry { id: "render.mode".into(), rect: [10.0, 20.0, 30.0, 40.0], clipped: false }];
        let x = vec![SidecarEntry { id: "Line".into(), rect: [1.0, 2.0, 3.0, 4.0], clipped: true }];
        let j: serde_json::Value = serde_json::from_str(&sidecar_json("a.png", (200, 200), (1600.0, 900.0), crop, &t, &x)).unwrap();
        assert_eq!(j["image"], "a.png");
        assert_eq!(j["width"], 200);
        assert_eq!(j["crop"], serde_json::json!([100.0, 200.0, 200.0, 200.0]));
        assert_eq!(j["targets"][0]["id"], "render.mode");
        assert_eq!(j["targets"][0]["w"], 30.0);
        assert_eq!(j["texts"][0]["text"], "Line");
        assert_eq!(j["texts"][0]["clipped"], true);
    }

    #[test]
    fn save_shot_writes_png_and_json() {
        let dir = tempfile::tempdir().unwrap();
        let f = Frame::filled(8, 6, [10, 20, 30, 255]);
        let p = save_shot(dir.path(), "x", &f, "{}").unwrap();
        assert!(p.exists());
        assert!(dir.path().join("x.json").exists());
        let back = image::open(&p).unwrap().to_rgba8();
        assert_eq!(back.dimensions(), (8, 6));
    }

    #[test]
    fn recorder_reorders_frames() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Recorder::start(&dir.path().join("m.mp4"), 30.0, 85, None).unwrap();
        let (_, inbox) = r.sender();
        r.next_seq = 3;
        let img = Arc::new(gradient(64, 48));
        inbox.lock().unwrap().insert(2, img.clone());
        r.drain();
        assert_eq!(r.written, 0, "frame 2 must wait for 0 and 1");
        inbox.lock().unwrap().insert(0, img.clone());
        inbox.lock().unwrap().insert(1, img);
        r.drain();
        assert_eq!(r.written, 3);
        assert_eq!(r.in_flight(), 0);
        let (frames, bytes) = r.finish(100).unwrap();
        assert_eq!(frames, 3);
        assert!(bytes > 0);
    }
}
