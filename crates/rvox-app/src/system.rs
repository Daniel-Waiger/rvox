//! The system check without its window: the detection with the graphics cards of the program, the
//! settings that it offers, and the short measurements. The rules are in `rvox_system::rules`.
//!
//! Nothing here changes a setting. The measurements write one file of 32 MB into the folder of the
//! cache and remove it again.

use rvox_core::{CancelToken, Error, RenderSettings, Result, Volume};
use rvox_render::VolumeRenderer;
use rvox_session::Settings;
use rvox_system::rules::{Choices, REF_SIDE, Speeds};
use rvox_system::{GIB, System};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Shows the check in a tour. `first`: as at the first start of all, `existing`: as for a user of
/// an older version, `changed`: as on a computer with other parts than at the last check. Any
/// other value (`quiet`): the limits of this computer are in force, no window opens by itself.
/// Without it a tour runs with the values of an unknown computer, so that its pictures do not
/// depend on the computer.
pub const ENV_TOUR: &str = "RVOX_SYSTEM_CHECK";

/// The folder of the volume cache.
pub fn cache_folder(settings: &Settings) -> Option<PathBuf> {
    settings.cache_folder(rvox_cache::Cache::default_dir())
}

/// Ask the system for its parts, and the bytes that are in the cache.
pub fn detect(adapters: &[wgpu::Adapter], window: Option<&wgpu::AdapterInfo>, settings: &Settings) -> (System, u64) {
    let cache = cache_folder(settings);
    let s = System::detect(rvox_render::card_facts(adapters, window), cache.as_deref(), &std::env::temp_dir());
    (s, cache.map_or(0, |c| rvox_session::dir_size(&c)))
}

/// The load options that fit this computer, for a command that runs without settings of a user.
pub fn start_load_options(backend: rvox_session::GpuBackend, settings: &Settings) -> rvox_core::LoadOptions {
    let adapters = rvox_render::enumerate(crate::gpu::backend_pref(backend));
    // The card that the command will use: the best one.
    let best = adapters.iter().map(|a| a.get_info()).max_by_key(rvox_render::adapter_score);
    let (s, used) = detect(&adapters, best.as_ref(), settings);
    rvox_system::rules::recommend(&s, &Speeds::default(), used).choices.load
}

/// The settings that the check looks at.
pub fn choices(s: &Settings) -> Choices {
    Choices {
        load: s.load_options.clone(),
        cache_limit: s.cache_limit_bytes,
        render_quality: s.final_quality,
        moving_quality: s.interactive_quality,
        all_cards: s.all_cards,
        tiles: s.tiles,
        colours: s.overlay_factor,
        wait_for_screen: s.wait_for_screen,
    }
}

/// Write the choices into the settings. The region of interest stays.
pub fn apply(c: &Choices, s: &mut Settings) {
    s.load_options = rvox_core::LoadOptions { roi: s.load_options.roi, ..c.load.clone() };
    s.cache_limit_bytes = c.cache_limit;
    s.final_quality = c.render_quality;
    s.interactive_quality = c.moving_quality;
    s.all_cards = c.all_cards;
    s.tiles = c.tiles;
    s.overlay_factor = c.colours;
    s.wait_for_screen = c.wait_for_screen;
}

// ------------------------------------------------------------------ measurements

/// The steps of the measurement, for the progress line.
pub const STEPS: [&str; 5] = ["the drive of the cache", "sending a volume to the card", "drawing a volume", "a prediction", "the window"];

const FILE_BYTES: usize = 32 << 20;
/// Free space below which the drive is not measured.
const LEAST_FREE: u64 = 2 * GIB;
const PICTURE: (u32, u32) = (1280, 720);
/// Side of the volume for the prediction.
const PREDICT_SIDE: u32 = 192;
/// Longest wait for the card or for the window.
const PATIENCE: Duration = Duration::from_secs(5);

/// How the window shall draw, asked by the measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pace {
    /// As the settings say; the window need not draw.
    Usual = 0,
    /// Draw all the time and wait for the screen.
    Waiting = 1,
    /// Draw all the time and do not wait.
    Fast = 2,
}

/// What the measurement and the window tell each other.
#[derive(Default)]
pub struct Link {
    pub cancel: CancelToken,
    step: AtomicU8,
    pace: AtomicU8,
    /// Pictures that the window drew since the pace changed.
    frames: AtomicU64,
    /// The card reported an error while the window did not wait for the screen.
    failed: AtomicBool,
}

impl Link {
    pub fn step(&self) -> usize {
        usize::from(self.step.load(Ordering::Relaxed)).min(STEPS.len() - 1)
    }
    pub fn pace(&self) -> Pace {
        match self.pace.load(Ordering::Acquire) {
            1 => Pace::Waiting,
            2 => Pace::Fast,
            _ => Pace::Usual,
        }
    }
    fn set_pace(&self, p: Pace) {
        self.frames.store(0, Ordering::Release);
        self.pace.store(p as u8, Ordering::Release);
    }
    /// The window drew one picture in the pace that was asked for.
    pub fn frame(&self) {
        self.frames.fetch_add(1, Ordering::AcqRel);
    }
    /// An error of the card came in.
    pub fn error(&self) {
        self.failed.store(true, Ordering::Release);
    }
    /// Wait until the window drew `n` more pictures.
    fn wait_frames(&self, n: u64) -> bool {
        let until = Instant::now() + PATIENCE;
        let want = self.frames.load(Ordering::Acquire) + n;
        while self.frames.load(Ordering::Acquire) < want {
            if Instant::now() > until || self.cancel.is_cancelled() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }
}

/// What is measured.
pub struct Subject {
    /// The card of the window. The measurement opens it a second time, so that the waits of the
    /// window do not count.
    pub adapter: Option<wgpu::Adapter>,
    /// The device of the window, and whether its surface offers a way without waiting.
    pub window: Option<(wgpu::Device, wgpu::Queue)>,
    pub offers_fast: bool,
    pub cache: Option<PathBuf>,
}

/// Measure. A step that does not work leaves its value unknown and a line in the log.
pub fn measure(m: &Subject, link: &Link) -> Speeds {
    let mut s = Speeds::default();
    let begin = |n: u8| {
        link.step.store(n, Ordering::Relaxed);
        !link.cancel.is_cancelled()
    };
    if begin(0)
        && let Some(folder) = &m.cache
    {
        match drive_speed(folder, &link.cancel) {
            Ok(Some((w, r))) => (s.write, s.read) = (Some(w), Some(r)),
            Ok(None) => log::info!("system check: the drive of the cache was not measured (too little space)"),
            Err(e) => log::info!("system check: the drive of the cache was not measured: {e}"),
        }
    }
    if begin(1)
        && let Some(adapter) = &m.adapter
    {
        match card(adapter, link, &mut s, &begin) {
            Ok(()) | Err(Error::Cancelled) => {}
            Err(e) => log::info!("system check: the card was not measured to the end: {e}"),
        }
    }
    if begin(4)
        && let Some((device, queue)) = &m.window
    {
        window(device, queue, m.offers_fast, link, &mut s);
    }
    slower(s)
}

/// The speeds of a slower computer, for tours (`rvox_system::fake`).
fn slower(mut s: Speeds) -> Speeds {
    let f = rvox_system::fake::slower();
    if f != 1.0 {
        for v in [&mut s.upload, &mut s.predict, &mut s.write, &mut s.read] {
            *v = v.map(|v| v / f);
        }
        s.picture_ms = s.picture_ms.map(|v| v * f);
    }
    s
}

fn gpu_err(e: impl std::fmt::Display) -> Error {
    Error::Gpu(e.to_string())
}

fn wait(device: &wgpu::Device) -> Result<()> {
    device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(PATIENCE) }).map(|_| ()).map_err(gpu_err)
}

fn card(adapter: &wgpu::Adapter, link: &Link, s: &mut Speeds, begin: &dyn Fn(u8) -> bool) -> Result<()> {
    let software = rvox_render::adapter_score(&adapter.get_info()) < 0 || adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    let (device, queue) = pollster::block_on(adapter.request_device(&rvox_render::device_descriptor(adapter))).map_err(gpu_err)?;
    device.on_uncaptured_error(Arc::new(|e: wgpu::Error| log::warn!("system check: the card reports {e}")));
    let mut renderer = VolumeRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm)?;

    // A software adapter is hundreds of times slower.
    let side = if software { 128 } else { 512 };
    let dims = rvox_core::Dims::new(side, side, side);
    let volume = Volume::from_u8(dims, [1.0; 3], vec![90; dims.voxels()])?;
    let mut best = Duration::MAX;
    for _ in 0..3 {
        link.cancel.check()?;
        let t = Instant::now();
        renderer.set_volume(&device, &queue, &volume)?;
        queue.submit(std::iter::empty());
        wait(&device)?;
        best = best.min(t.elapsed());
        renderer.clear_volume();
    }
    s.upload = Some(volume.byte_len() as f64 / 1e6 / best.as_secs_f64());
    drop(volume);

    if !begin(2) {
        return Err(Error::Cancelled);
    }
    s.picture_ms = Some(picture_ms(&device, &queue, &mut renderer, software, &link.cancel)?);
    renderer.clear_volume();

    if !begin(3) || software {
        return Ok(());
    }
    s.predict = Some(crate::bench::predict_speed(&device, &queue, PREDICT_SIDE, &link.cancel)?);
    Ok(())
}

/// The middle time of one picture of the built-in phantom with quality 1.
fn picture_ms(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut VolumeRenderer, software: bool, cancel: &CancelToken) -> Result<f64> {
    if !software {
        return picture_ms_of(device, queue, renderer, REF_SIDE, 9, cancel);
    }
    // As the rules: the time grows with the square of the side.
    let side = 64;
    Ok(picture_ms_of(device, queue, renderer, side, 2, cancel)? * (f64::from(REF_SIDE) / f64::from(side)).powi(2))
}

fn picture_ms_of(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut VolumeRenderer, side: u32, runs: u32, cancel: &CancelToken) -> Result<f64> {
    let volume = rvox_core::phantom::cube(side);
    let window = rvox_proc::auto_window(&rvox_proc::histogram(&volume), 0.5, 99.9);
    renderer.set_volume(device, queue, &volume)?;
    renderer.set_lut(device, queue, &rvox_tf::bake(&rvox_core::TransferFunction::default(), crate::state::LUT_LEN));
    let (width, height) = PICTURE;
    let mut camera = crate::state::default_camera();
    rvox_camera::fit(&mut camera, volume.world_size(), width as f32 / height as f32);
    let settings = RenderSettings { quality: 1.0, window, ..Default::default() };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rvox system check"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let mut times = Vec::new();
    for i in 0..runs {
        cancel.check()?;
        let t = Instant::now();
        renderer.render(device, queue, &view, PICTURE, &camera, &settings)?;
        wait(device)?;
        // The first pictures wake the card.
        if i > 0 {
            times.push(t.elapsed().as_secs_f64() * 1e3);
        }
    }
    times.sort_by(f64::total_cmp);
    Ok(times[times.len() / 2])
}

/// A file that is removed when the value goes, whatever happens.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_file(&self.0) {
            log::warn!("system check: the test file could not be removed: {e}");
        }
    }
}

/// Memory at a multiple of 4096, which reading past the file cache of the system needs.
#[derive(Clone, Copy)]
#[repr(C, align(4096))]
struct Page([u8; 4096]);

/// Write and read speed of the drive of `folder` in MB per second; `None` with little free space.
/// The folder is made when it is not there (as a load does), and taken away again.
fn drive_speed(folder: &Path, cancel: &CancelToken) -> Result<Option<(f64, f64)>> {
    if rvox_system::drive(folder).free.is_none_or(|f| f < LEAST_FREE) {
        return Ok(None);
    }
    let made = !folder.exists();
    std::fs::create_dir_all(folder).map_err(|e| Error::io(folder, e))?;
    let r = drive_file(folder, cancel);
    if made {
        let _ = std::fs::remove_dir(folder);
    }
    r.map(Some)
}

fn drive_file(folder: &Path, cancel: &CancelToken) -> Result<(f64, f64)> {
    let path = folder.join(format!(".rvox-speed-{}.tmp", std::process::id()));
    let io = |e| Error::io(&path, e);
    // Numbers that a drive cannot make smaller.
    let mut v = 0x9e37_79b9_7f4a_7c15_u64;
    let mut pages = vec![Page([0; 4096]); FILE_BYTES / 4096];
    for p in &mut pages {
        for w in p.0.as_chunks_mut::<8>().0 {
            v ^= v << 13;
            v ^= v >> 7;
            v ^= v << 17;
            *w = v.to_le_bytes();
        }
    }
    let mut file = std::fs::File::create(&path).map_err(io)?;
    let scratch = Scratch(path.clone());
    let t = Instant::now();
    for part in pages.chunks(1024) {
        cancel.check()?;
        for p in part {
            file.write_all(&p.0).map_err(io)?;
        }
    }
    file.sync_all().map_err(io)?;
    let write = FILE_BYTES as f64 / 1e6 / t.elapsed().as_secs_f64();
    drop(file);

    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_NO_BUFFERING: from the drive, not from the memory of the system.
        open.custom_flags(0x2000_0000);
    }
    let mut file = open.open(&path).map_err(io)?;
    file.rewind().map_err(io)?;
    let t = Instant::now();
    for part in pages.chunks_mut(1024) {
        cancel.check()?;
        file.read_exact(bytes_of(part)).map_err(io)?;
    }
    let read = FILE_BYTES as f64 / 1e6 / t.elapsed().as_secs_f64();
    drop(file);
    drop(scratch);
    Ok((write, read))
}

fn bytes_of(pages: &mut [Page]) -> &mut [u8] {
    // SAFETY: `Page` is an array of 4096 bytes without padding (its size is its alignment), any
    // byte is valid, and the slice covers exactly these pages.
    unsafe { std::slice::from_raw_parts_mut(pages.as_mut_ptr().cast::<u8>(), pages.len() * 4096) }
}

/// The time of one small piece of work on the device of the window, from handing it over until
/// the program knows that it is done: the way in which training and the slice colours wait.
fn one_wait(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<f64> {
    let done = Arc::new(AtomicBool::new(false));
    let note = done.clone();
    let t = Instant::now();
    let encoder = device.create_command_encoder(&Default::default());
    queue.submit([encoder.finish()]);
    queue.on_submitted_work_done(move || note.store(true, Ordering::Release));
    while !done.load(Ordering::Acquire) {
        device.poll(wgpu::PollType::Poll).ok()?;
        if t.elapsed() > PATIENCE {
            return None;
        }
        std::thread::sleep(Duration::from_micros(300));
    }
    Some(t.elapsed().as_secs_f64() * 1e3)
}

/// The middle one of some waits while the window draws.
fn waits(device: &wgpu::Device, queue: &wgpu::Queue, link: &Link) -> Option<f64> {
    let mut times = Vec::new();
    for _ in 0..12 {
        if link.cancel.is_cancelled() {
            return None;
        }
        times.push(one_wait(device, queue)?);
        // Not in step with the pictures.
        std::thread::sleep(Duration::from_millis(7));
    }
    times.sort_by(f64::total_cmp);
    Some(times[times.len() / 2])
}

/// Waits with and without the refresh of the screen, and whether the window works without it.
fn window(device: &wgpu::Device, queue: &wgpu::Queue, offers_fast: bool, link: &Link, s: &mut Speeds) {
    link.set_pace(Pace::Waiting);
    // A window that does not draw (minimised) cannot be tested.
    let draws = link.wait_frames(4);
    if draws {
        s.wait_ms = waits(device, queue, link);
    }
    if !offers_fast {
        s.fast_works = Some(false);
        log::info!("system check: this card offers no way to draw without waiting for the screen");
    } else if draws && !link.cancel.is_cancelled() {
        link.failed.store(false, Ordering::Release);
        link.set_pace(Pace::Fast);
        let works = link.wait_frames(8);
        if works {
            s.wait_fast_ms = waits(device, queue, link);
            let t = Instant::now();
            if link.wait_frames(20) {
                s.fast_rate = Some(20.0 / t.elapsed().as_secs_f64());
            }
        }
        if !link.cancel.is_cancelled() {
            s.fast_works = Some(works && s.wait_fast_ms.is_some() && !link.failed.load(Ordering::Acquire));
        }
    }
    link.set_pace(Pace::Usual);
}

/// The speeds for the log and the fold "Details".
pub fn speed_lines(s: &Speeds) -> Vec<(String, String)> {
    let mut v = Vec::new();
    let mut add = |name: &str, text: Option<String>| v.push((name.to_string(), text.unwrap_or_else(|| "not measured".into())));
    add("Volume to the card", s.upload.map(|u| format!("{u:.0} MB/s")));
    add("One picture", s.picture_ms.map(|t| format!("{t:.1} ms ({REF_SIDE} voxels on each side, 1280 x 720 pixels, quality 1)")));
    add("Prediction", s.predict.map(|p| format!("{p:.0} million voxels per second on one card")));
    add("Drive of the cache", s.write.zip(s.read).map(|(w, r)| format!("writes {w:.0} MB/s, reads {r:.0} MB/s")));
    add("A wait for the card", s.wait_ms.map(|w| format!("{w:.1} ms when the window waits for the screen{}", s.wait_fast_ms.map_or(String::new(), |f| format!(", {f:.1} ms when it does not")))));
    add(
        "Drawing without waiting",
        s.fast_works.map(|w| match (w, s.fast_rate) {
            (true, Some(r)) => format!("works, held at {r:.0} pictures per second"),
            (true, None) => "works".into(),
            _ => "does not work here".into(),
        }),
    );
    v
}

/// Present modes that the surface of the window offers, noted when the adapter is chosen.
static MODES: Mutex<Vec<wgpu::PresentMode>> = Mutex::new(Vec::new());

pub fn note_modes(modes: Vec<wgpu::PresentMode>) {
    if let Ok(mut m) = MODES.lock() {
        *m = modes;
    }
}

/// The mode for drawing without waiting for the screen, when the surface offers one: `Mailbox`
/// first, because it never shows two halves of different pictures. An adapter that offers neither
/// is never asked for one.
pub fn fast_mode() -> Option<wgpu::PresentMode> {
    let m = MODES.lock().ok()?;
    [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Immediate].into_iter().find(|w| m.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drive_test_leaves_nothing_behind() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("cache");
        let r = drive_speed(&folder, &CancelToken::new()).unwrap();
        if let Some((w, r)) = r {
            assert!(w > 0.0 && r > 0.0);
        }
        assert!(!folder.exists(), "a folder that was not there is gone again");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("a.rvc"), "x").unwrap();
        let cancel = CancelToken::new();
        cancel.cancel();
        let _ = drive_speed(&folder, &cancel);
        let _ = drive_speed(&folder, &CancelToken::new());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    }

    #[test]
    fn choices_and_settings_round_trip() {
        let roi = rvox_core::Roi { x0: 1, y0: 1, z0: 1, x1: 5, y1: 5, z1: 5 };
        let mut s = Settings { load_options: rvox_core::LoadOptions { roi: Some(roi), ..Default::default() }, ..Default::default() };
        assert_eq!(Choices { load: rvox_core::LoadOptions { roi: Some(roi), ..Default::default() }, ..Default::default() }, choices(&s), "the start values are those of the check");
        let mut c = choices(&s);
        (c.load.max_bytes, c.load.roi, c.tiles, c.wait_for_screen, c.colours) = (9 << 30, None, 2, false, 2);
        apply(&c, &mut s);
        assert_eq!(s.load_options.roi, Some(roi));
        assert_eq!((s.load_options.max_bytes, s.tiles, s.wait_for_screen, s.overlay_factor), (9 << 30, 2, false, 2));
    }

    #[test]
    fn a_window_that_does_not_draw_is_no_error() {
        let link = Link::default();
        link.cancel.cancel();
        assert!(!link.wait_frames(1));
        assert_eq!((link.pace(), link.step()), (Pace::Usual, 0));
        let s = measure(&Subject { adapter: None, window: None, offers_fast: false, cache: None }, &link);
        assert_eq!(s, Speeds::default());
        assert_eq!(speed_lines(&s).len(), 6);
    }

    /// The rules take the time of a picture to grow with the square of the side of the volume.
    /// `--ignored --nocapture` prints the time of four sizes.
    #[test]
    #[ignore = "a look at the card, not a test of the code"]
    fn picture_times_of_four_sizes() {
        let g = rvox_render::GpuContext::new_headless(Default::default()).unwrap();
        let mut r = VolumeRenderer::new(&g.device, &g.queue, wgpu::TextureFormat::Rgba8Unorm).unwrap();
        for side in [128, 256, 512, 1024] {
            let ms = picture_ms_of(&g.device, &g.queue, &mut r, side, 9, &CancelToken::new()).unwrap();
            println!("{side} voxels on each side: {ms:.2} ms");
        }
    }

    #[test]
    fn the_card_is_measured() {
        let Ok(g) = rvox_render::GpuContext::new_headless(Default::default()) else { return };
        let link = Link::default();
        let mut s = Speeds::default();
        card(&g.adapter, &link, &mut s, &|_| true).unwrap();
        assert!(s.upload.is_some_and(|u| u > 1.0) && s.picture_ms.is_some_and(|p| p > 0.0), "{s:?}");
    }
}
