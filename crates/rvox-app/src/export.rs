//! Image and movie export: overlay burn-in and an incremental movie job that
//! renders one frame per `step` call, so the GUI never freezes for more than
//! a frame and the headless turntable can reuse the same code.

use glam::{Vec2, Vec3};
use rvox_core::{Animation, CameraState, Error, Frame, RenderSettings, Result};
use rvox_export::{AviWriter, Corner, ImageFormat, Mp4Writer, SequenceWriter, draw_line, draw_scale_bar, draw_text, save_frame};
use rvox_render::VolumeRenderer;
use rvox_ui_panels::overlay::{box_edges_screen, gizmo_axes};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Burn the overlays enabled in `settings` (bounding box, axes, scale bar) into `frame`.
pub fn burn_overlays(frame: &mut Frame, camera: &CameraState, settings: &RenderSettings, world_size: Vec3, um_per_world_unit: f64) {
    let (w, h) = (frame.width as f32, frame.height as f32);
    if w < 8.0 || h < 8.0 {
        return;
    }
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
    if settings.show_bbox {
        let vp = camera.view_proj(w / h);
        let half = world_size.abs() * 0.5;
        for [a, b] in box_edges_screen(vp, rect, -half, half) {
            draw_line(frame, a.x as i32, a.y as i32, b.x as i32, b.y as i32, [255, 255, 255, 150]);
        }
    }
    if settings.show_axes {
        let radius = (w.min(h) * 0.09).clamp(14.0, 44.0);
        let center = egui::Pos2::new(radius + 18.0, h - radius - 18.0);
        let scale = ((h / 500.0).round() as u32).max(1);
        for a in gizmo_axes(camera.rotation, center, radius) {
            let c = a.color.to_array();
            draw_line(frame, center.x as i32, center.y as i32, a.end.x as i32, a.end.y as i32, c);
            let d = (a.end - center).normalized();
            let d = if d.is_finite() { d } else { egui::Vec2::ZERO };
            let p = a.end + d * 10.0;
            draw_text(frame, p.x as i32 - 3 * scale as i32, p.y as i32 - 3 * scale as i32, a.label, scale, c);
        }
    }
    if settings.show_scale_bar {
        let upp = um_per_world_unit * rvox_camera::world_units_per_pixel(camera, Vec2::new(w, h)) as f64;
        let bar = rvox_camera::nice_scale_bar(upp, w * 0.25);
        if bar.length_px >= 1.0 {
            draw_scale_bar(frame, bar.length_px, &bar.label, Corner::BottomRight, [255, 255, 255, 255]);
        }
    }
}

/// Render one still image at `size`, burn the overlays and save it.
#[allow(clippy::too_many_arguments)]
pub fn render_still(
    r: &mut VolumeRenderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: (u32, u32),
    camera: &CameraState,
    settings: &RenderSettings,
    world_size: Vec3,
    um_per_world_unit: f64,
    path: &Path,
) -> Result<()> {
    let mut frame = r.render_to_frame(device, queue, size, camera, settings)?;
    burn_overlays(&mut frame, camera, settings, world_size, um_per_world_unit);
    let fmt = ImageFormat::from_path(path).unwrap_or(ImageFormat::Png);
    save_frame(&frame, path, fmt)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MovieFormat {
    /// MJPEG AVI, JPEG quality 1..=100.
    Avi { quality: u8 },
    /// H.264 MP4 (Windows encoder), quality 1..=100.
    Mp4 { quality: u8 },
    /// Numbered images into a folder.
    Sequence { format: ImageFormat },
}

impl MovieFormat {
    /// Movie format for an output file name: `.avi` gives AVI, anything else MP4.
    pub fn for_path(path: &Path, quality: u8) -> Self {
        let avi = path.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("avi"));
        if avi { MovieFormat::Avi { quality } } else { MovieFormat::Mp4 { quality } }
    }
}

enum Sink {
    Avi(Box<AviWriter>),
    Mp4(Box<Mp4Writer>),
    Seq(SequenceWriter),
}

/// An animation export in progress.
pub struct MovieJob {
    anim: Animation,
    base: RenderSettings,
    size: (u32, u32),
    world_size: Vec3,
    um_per_world_unit: f64,
    sink: Option<Sink>,
    next: usize,
    total: usize,
    pub output: PathBuf,
    pub started: Instant,
}


/// The render settings of one movie frame: the settings of the export with the clipping and
/// the light of the animation at that time. A keyframe without a light (older project,
/// turntable) leaves the light of the export settings.
pub(crate) fn frame_settings(base: RenderSettings, state: &rvox_anim::AnimState) -> RenderSettings {
    let mut settings = base;
    settings.clip_box = state.clip_box;
    settings.clip_plane = state.clip_plane;
    if let Some(light) = state.lighting {
        settings.lighting = light;
    }
    settings
}
impl MovieJob {
    /// `output` is the movie file (AVI) or the folder (image sequence).
    pub fn new(
        anim: &Animation,
        base: &RenderSettings,
        size: (u32, u32),
        world_size: Vec3,
        um_per_world_unit: f64,
        output: &Path,
        format: MovieFormat,
    ) -> Result<Self> {
        let total = rvox_anim::frame_count(anim);
        if total == 0 {
            return Err(Error::invalid("the animation has no keyframes; add keyframes or create a turntable first"));
        }
        let size = (size.0.max(2) & !1, size.1.max(2) & !1);
        let sink = match format {
            MovieFormat::Avi { quality } => Sink::Avi(Box::new(AviWriter::create(output, size.0, size.1, anim.fps, quality)?)),
            MovieFormat::Mp4 { quality } => Sink::Mp4(Box::new(Mp4Writer::create(output, size.0, size.1, anim.fps, quality)?)),
            MovieFormat::Sequence { format } => Sink::Seq(SequenceWriter::new(output, "frame_", format, 5)?),
        };
        Ok(Self {
            anim: anim.clone(),
            base: *base,
            size,
            world_size,
            um_per_world_unit,
            sink: Some(sink),
            next: 0,
            total,
            output: output.to_path_buf(),
            started: Instant::now(),
        })
    }

    pub fn total(&self) -> usize {
        self.total
    }
    pub fn done(&self) -> usize {
        self.next
    }
    pub fn fraction(&self) -> f32 {
        self.next as f32 / self.total.max(1) as f32
    }
    pub fn is_finished(&self) -> bool {
        self.next >= self.total
    }

    /// Render and write the next frame. Returns `Ok(true)` when all frames are done.
    pub fn step(&mut self, r: &mut VolumeRenderer, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<bool> {
        if self.is_finished() {
            return Ok(true);
        }
        let t = rvox_anim::frame_time(&self.anim, self.next);
        let state = rvox_anim::sample(&self.anim, t).ok_or_else(|| Error::invalid("animation has no keyframes"))?;
        let settings = frame_settings(self.base, &state);
        let mut frame = r.render_to_frame(device, queue, self.size, &state.camera, &settings)?;
        burn_overlays(&mut frame, &state.camera, &settings, self.world_size, self.um_per_world_unit);
        match self.sink.as_mut() {
            Some(Sink::Avi(w)) => w.write_frame(&frame)?,
            Some(Sink::Mp4(w)) => w.write_frame(&frame)?,
            Some(Sink::Seq(w)) => {
                w.write(&frame)?;
            }
            None => return Err(Error::other("export already finished")),
        }
        self.next += 1;
        Ok(self.is_finished())
    }

    /// Finalise the file(s) (also after a cancel or an error: what was written stays valid).
    pub fn finish(mut self) -> Result<String> {
        let secs = self.started.elapsed().as_secs_f32();
        match self.sink.take() {
            Some(Sink::Avi(w)) => {
                let info = w.finish()?;
                Ok(format!("{} frames, {:.1} MB, {:.1} s -> {}", info.frames, info.bytes as f64 / 1_048_576.0, secs, self.output.display()))
            }
            Some(Sink::Mp4(w)) => {
                let info = w.finish()?;
                Ok(format!("{} frames, {:.1} MB, {:.1} s -> {}", info.frames, info.bytes as f64 / 1_048_576.0, secs, self.output.display()))
            }
            Some(Sink::Seq(w)) => {
                let files = w.finish()?;
                Ok(format!("{} images, {:.1} s -> {}", files.len(), secs, self.output.display()))
            }
            None => Ok("nothing written".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlays_are_burnt_in_and_respect_the_toggles() {
        let cam = crate::state::default_camera();
        let all = RenderSettings::default();
        let mut a = Frame::filled(320, 240, [0, 0, 0, 255]);
        burn_overlays(&mut a, &cam, &all, Vec3::ONE, 10_000.0);
        assert!(a.rgba.chunks(4).any(|p| p[0] > 100), "overlays drew something");
        let none = RenderSettings { show_bbox: false, show_axes: false, show_scale_bar: false, ..all };
        let mut b = Frame::filled(320, 240, [0, 0, 0, 255]);
        burn_overlays(&mut b, &cam, &none, Vec3::ONE, 10_000.0);
        assert!(b.rgba.chunks(4).all(|p| p[0] == 0), "nothing drawn when all overlays are off");
        let mut tiny = Frame::filled(4, 4, [0, 0, 0, 255]);
        burn_overlays(&mut tiny, &cam, &all, Vec3::ONE, 1.0); // must not panic
    }

    #[test]
    fn movie_job_rejects_an_empty_animation() {
        let dir = tempfile::tempdir().unwrap();
        let r = MovieJob::new(&Animation::default(), &RenderSettings::default(), (64, 64), Vec3::ONE, 1.0, &dir.path().join("a.avi"), MovieFormat::Avi { quality: 80 });
        assert!(r.is_err());
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;
    use rvox_render::{BackendPref, GpuContext};

    #[test]
    fn movie_job_writes_avi_and_sequence_when_a_gpu_exists() {
        let Ok(gpu) = GpuContext::new_headless(BackendPref::Auto) else {
            eprintln!("no GPU available: skipping");
            return;
        };
        let mut r = VolumeRenderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm).unwrap();
        let v = rvox_core::phantom::cube(32);
        r.set_volume(&gpu.device, &gpu.queue, &v).unwrap();
        r.set_lut(&gpu.device, &gpu.queue, &rvox_core::TfLut::grey_ramp(256));
        let mut anim = rvox_anim::turntable(&crate::state::default_camera(), Vec3::Z, 1.0, 0.5);
        anim.fps = 8.0;
        let dir = tempfile::tempdir().unwrap();
        let settings = RenderSettings::default();

        let avi = dir.path().join("t.avi");
        let mut job = MovieJob::new(&anim, &settings, (65, 49), v.world_size(), 10.0, &avi, MovieFormat::Avi { quality: 80 }).unwrap();
        assert_eq!(job.total(), 4);
        while !job.step(&mut r, &gpu.device, &gpu.queue).unwrap() {}
        assert!((job.fraction() - 1.0).abs() < 1e-6);
        let summary = job.finish().unwrap();
        assert!(summary.contains("4 frames"), "{summary}");
        assert!(std::fs::metadata(&avi).unwrap().len() > 1000);

        if Mp4Writer::supported() {
            let mp4 = dir.path().join("t.mp4");
            let fmt = MovieFormat::for_path(&mp4, 80);
            assert_eq!(fmt, MovieFormat::Mp4 { quality: 80 });
            let mut job = MovieJob::new(&anim, &settings, (65, 49), v.world_size(), 10.0, &mp4, fmt).unwrap();
            while !job.step(&mut r, &gpu.device, &gpu.queue).unwrap() {}
            let summary = job.finish().unwrap();
            assert!(summary.contains("4 frames"), "{summary}");
            assert!(std::fs::metadata(&mp4).unwrap().len() > 500);
        }
        assert_eq!(MovieFormat::for_path(Path::new("a.AVI"), 70), MovieFormat::Avi { quality: 70 });

        let seq = dir.path().join("frames");
        let fmt = MovieFormat::Sequence { format: ImageFormat::Png };
        let mut job = MovieJob::new(&anim, &settings, (64, 48), v.world_size(), 10.0, &seq, fmt).unwrap();
        while !job.step(&mut r, &gpu.device, &gpu.queue).unwrap() {}
        job.finish().unwrap();
        assert_eq!(std::fs::read_dir(&seq).unwrap().count(), 4);
    }

    #[test]
    fn movie_frames_take_the_light_of_the_animation() {
        let base = RenderSettings::default();
        let mut state = rvox_anim::AnimState::default();
        assert_eq!(frame_settings(base, &state).lighting, base.lighting);
        let light = rvox_core::Lighting { intensity: 2.0, ..Default::default() };
        state.lighting = Some(light);
        state.clip_box.min.x = 0.25;
        let s = frame_settings(base, &state);
        assert_eq!((s.lighting, s.clip_box.min.x), (light, 0.25));
    }
}
