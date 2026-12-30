//! Window-lev.meta.source_dims.map_or("unknown".to_string(), |s| format!("{}x{}x{}", s.x, s.y, s.z))s commands: `render`, `turntable`, `info`, `diagnostics`, `demo`.

use crate::cli::{Command, ImageSize, LoadArgs, RenderArgs};
use crate::export::{MovieFormat, MovieJob, render_still};
use crate::gpu::{backend_pref, collect_diagnostics};
use crate::state::{AppState, default_camera, describe_stats};
use anyhow::{Context, Result, anyhow, bail};
use rvox_core::{CameraState, CancelToken, Decimation, Histogram, Progress, RenderSettings, TfLut, TransferFunction, Volume};
use rvox_loader::{LoadSource, Loaded};
use rvox_render::{GpuContext, VolumeRenderer};
use rvox_session::{GpuBackend, Settings};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Camera, render settings and transfer function for a headless render.
pub struct Scene {
    pub camera: CameraState,
    pub settings: RenderSettings,
    pub tf: TransferFunction,
    pub lut: TfLut,
}

/// Default transfer function of headless renders when no preset is requested.
pub const DEFAULT_PRESET: &str = "Greyscale";

pub fn build_scene(volume: &Volume, hist: &Histogram, args: &RenderArgs, aspect: f32, quality: f32) -> Result<Scene> {
    let name = args.preset.as_deref().unwrap_or(DEFAULT_PRESET);
    let tf = rvox_tf::preset(name)
        .ok_or_else(|| anyhow!("unknown preset {name:?}; available: {}", rvox_tf::preset_names().join(", ")))?;
    let lut = rvox_tf::bake(&tf, crate::state::LUT_LEN);
    let mut settings = RenderSettings {
        mode: args.mode,
        quality: quality.clamp(0.25, 4.0),
        window: rvox_proc::auto_window(hist, 0.5, 99.9),
        ..RenderSettings::default()
    };
    // The light moves with the camera here, so the angles are as seen in every picture.
    if let Some(a) = args.light {
        settings.lighting.light_dir = rvox_ui_panels::render_panel::angles_to_dir(a.azimuth, a.elevation);
    }
    if let Some(i) = args.light_intensity {
        settings.lighting.intensity = i;
    }
    let mut camera = default_camera();
    if let Some(v) = args.view {
        rvox_camera::set_view(&mut camera, v);
    }
    rvox_camera::fit(&mut camera, volume.world_size(), aspect);
    Ok(Scene { camera, settings, tf, lut })
}

/// Fail early (before loading) on an unknown preset name.
fn check_preset(args: &RenderArgs) -> Result<()> {
    match args.preset.as_deref() {
        Some(n) if rvox_tf::preset(n).is_none() => bail!("unknown preset {n:?}; available: {}", rvox_tf::preset_names().join(", ")),
        _ => Ok(()),
    }
}

fn make_gpu(backend: GpuBackend) -> Result<(GpuContext, VolumeRenderer)> {
    let gpu = GpuContext::new_headless(backend_pref(backend)).map_err(|e| anyhow!("{e}"))?;
    eprintln!("GPU: {} ({:?})", gpu.adapter_info.name, gpu.adapter_info.backend);
    let r = VolumeRenderer::new(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm).map_err(|e| anyhow!("{e}"))?;
    Ok((gpu, r))
}

/// Load a dataset on this thread with a progress line on stderr.
pub fn load_dataset(settings: &Settings, path: &Path, load: &LoadArgs, gpu_max_dim: u32) -> Result<Loaded> {
    let mut st = AppState::new(settings.clone(), None);
    st.gpu_max_dim = gpu_max_dim;
    let mut opts = st.effective_load_options();
    opts.preview = false;
    if let Some(s) = load.step {
        opts.decimation = Decimation::Fixed(s.max(1));
    }
    if load.no_cache {
        opts.use_cache = false;
    }
    let cache = if opts.use_cache { st.ensure_cache() } else { None };
    let progress = Progress::default();
    let cancel = CancelToken::new();
    let stop = Arc::new(AtomicBool::new(false));
    let printer = {
        let (p, stop) = (progress.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut last = -1i32;
            while !stop.load(Ordering::Relaxed) {
                for _ in 0..10 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                let pct = (p.fraction() * 100.0) as i32 / 10 * 10;
                if pct != last && p.total() > 0 {
                    eprintln!("  loading {pct}%");
                    last = pct;
                }
            }
        })
    };
    let t0 = Instant::now();
    let r = rvox_loader::load_blocking(&LoadSource::Path(path.to_path_buf()), &opts, cache.as_deref(), &cancel, &progress, &mut |_, _| {});
    stop.store(true, Ordering::Relaxed);
    let _ = printer.join();
    let loaded = r.map_err(|e| anyhow!("could not load {}: {e}", path.display()))?;
    eprintln!("loaded in {:.2} s ({})", t0.elapsed().as_secs_f64(), describe_stats(&loaded.stats));
    Ok(loaded)
}

fn upload(gpu: &GpuContext, r: &mut VolumeRenderer, volume: &Volume, lut: &TfLut) -> Result<()> {
    r.set_volume(&gpu.device, &gpu.queue, volume).map_err(|e| anyhow!("{e}"))?;
    r.set_lut(&gpu.device, &gpu.queue, lut);
    Ok(())
}

fn size_or(s: Option<ImageSize>, w: u32, h: u32) -> (u32, u32) {
    s.map_or((w, h), |s| (s.width, s.height))
}

fn render_to(gpu: &GpuContext, r: &mut VolumeRenderer, volume: &Volume, hist: &Histogram, args: &RenderArgs, out: &Path, quality: f32) -> Result<()> {
    let size = size_or(args.size, 1280, 960);
    let scene = build_scene(volume, hist, args, size.0 as f32 / size.1 as f32, quality)?;
    upload(gpu, r, volume, &scene.lut)?;
    let t = Instant::now();
    render_still(r, &gpu.device, &gpu.queue, size, &scene.camera, &scene.settings, volume.world_size(), volume.um_per_world_unit(), out)
        .map_err(|e| anyhow!("{e}"))?;
    eprintln!("rendered {}x{} {:?} in {:.0} ms -> {}", size.0, size.1, args.mode, t.elapsed().as_secs_f64() * 1000.0, out.display());
    Ok(())
}

pub fn demo(out: &Path, args: &RenderArgs, backend: GpuBackend) -> Result<()> {
    let (gpu, mut r) = make_gpu(backend)?;
    let volume = rvox_core::phantom::cube(256);
    let hist = rvox_proc::histogram(&volume);
    // The default grey ramp shows only the outer shell; a translucent preset reveals the landmarks.
    let mut args = args.clone();
    args.preset.get_or_insert_with(|| "Translucent shell".to_string());
    render_to(&gpu, &mut r, &volume, &hist, &args, out, 1.5)
}

pub fn render(path: &Path, out: &Path, args: &RenderArgs, load: &LoadArgs, settings: &Settings, backend: GpuBackend) -> Result<()> {
    check_preset(args)?;
    let (gpu, mut r) = make_gpu(backend)?;
    let max_dim = VolumeRenderer::max_volume_dim(&gpu.device);
    let loaded = load_dataset(settings, path, load, max_dim)?;
    render_to(&gpu, &mut r, &loaded.volume, &loaded.histogram, args, out, settings.final_quality)
}

#[allow(clippy::too_many_arguments)]
pub fn turntable(path: &Path, out: &Path, seconds: f32, fps: f32, args: &RenderArgs, load: &LoadArgs, settings: &Settings, backend: GpuBackend) -> Result<()> {
    if !(seconds.is_finite() && seconds > 0.0 && fps.is_finite() && fps > 0.0) {
        bail!("--seconds and --fps must be positive numbers");
    }
    check_preset(args)?;
    let (gpu, mut r) = make_gpu(backend)?;
    let max_dim = VolumeRenderer::max_volume_dim(&gpu.device);
    let loaded = load_dataset(settings, path, load, max_dim)?;
    let volume = &loaded.volume;
    let size = size_or(args.size, 1280, 720);
    let scene = build_scene(volume, &loaded.histogram, args, size.0 as f32 / size.1 as f32, settings.final_quality)?;
    upload(&gpu, &mut r, volume, &scene.lut)?;
    let mut anim = rvox_anim::turntable(&scene.camera, glam::Vec3::Z, 1.0, seconds);
    anim.fps = fps;
    let mut job = MovieJob::new(&anim, &scene.settings, size, volume.world_size(), volume.um_per_world_unit(), out, MovieFormat::for_path(out, 90))
        .map_err(|e| anyhow!("{e}"))?;
    eprintln!("rendering {} frames at {}x{} ...", job.total(), size.0, size.1);
    loop {
        let done = job.step(&mut r, &gpu.device, &gpu.queue).map_err(|e| anyhow!("{e}"))?;
        if job.done() % 30 == 0 {
            eprintln!("  frame {}/{}", job.done(), job.total());
        }
        if done {
            break;
        }
    }
    let summary = job.finish().map_err(|e| anyhow!("{e}"))?;
    eprintln!("turntable: {summary}");
    Ok(())
}

pub fn info(path: &Path, load: &LoadArgs, settings: &Settings) -> Result<()> {
    match rvox_dataset::open_stack(path) {
        Ok(s) => {
            println!("Dataset:      {}", s.name);
            println!("Folder:       {}", s.dir.display());
            println!("Slices:       {} files, {} x {} px, {:?}, {:?}", s.files.len(), s.info.width, s.info.height, s.info.voxel, s.info.format);
            match s.scan.pixel_size_um {
                Some(p) => println!("Pixel size:   {p} um (from {})", s.scan.log_path.as_ref().map_or("log".into(), |p| p.display().to_string())),
                None => println!("Pixel size:   unknown (no log file of the scanner found; 1 um assumed)"),
            }
            if let Some(sc) = &s.scan.scanner {
                println!("Scanner:      {sc}");
            }
            for w in rvox_dataset::check_stack(&s) {
                println!("Warning:      {w}");
            }
        }
        Err(e) => println!("Slice stack:  none ({e})"),
    }
    let loaded = load_dataset(settings, path, load, 16384)?;
    let v = &loaded.volume;
    let d = v.dims();
    let sp = v.spacing_um();
    println!("Volume:       {} x {} x {} voxels, {:?}, {:.1} MB", d.x, d.y, d.z, v.voxel_type(), v.byte_len() as f64 / 1_048_576.0);
    println!("Voxel size:   {} x {} x {} um{}", sp[0], sp[1], sp[2], if v.meta.spacing_known { "" } else { " (assumed)" });
    let p = v.physical_size_um();
    println!("Physical:     {:.2} x {:.2} x {:.2} mm", p[0] / 1000.0, p[1] / 1000.0, p[2] / 1000.0);
    println!("Source:       {}, decimation step {}", v.meta.source_dims.map_or("unknown".to_string(), |s| format!("{}x{}x{}", s.x, s.y, s.z)), loaded.stats.step);
    let st = rvox_proc::stats(&loaded.histogram);
    println!("Intensity:    min {} max {} mean {:.1} sd {:.1}", st.min, st.max, st.mean, st.std_dev);
    let w = rvox_proc::auto_window(&loaded.histogram, 0.5, 99.9);
    println!("Auto window:  {:.3} .. {:.3}", w[0], w[1]);
    let s = &loaded.stats;
    println!("Load time:    {:.3} s total", s.elapsed.as_secs_f64());
    if let Some(p) = s.time_to_preview {
        println!("To preview:   {:.0} ms", p.as_secs_f64() * 1000.0);
    }
    println!("Read:         {} files, {:.1} MB, {:.0} MB/s, {} threads", s.files_read, s.bytes_read as f64 / 1_048_576.0, s.mb_per_s, s.threads);
    println!("From cache:   {}", if s.from_cache { "yes" } else { "no" });
    Ok(())
}

pub fn diagnostics(settings: &Settings, backend: GpuBackend, benchmark: bool) -> Result<()> {
    let settings = Settings { gpu_backend: backend, ..settings.clone() };
    let d = collect_diagnostics(&settings, None);
    println!("{}", d.to_text());
    if benchmark {
        crate::bench::run(backend_pref(backend), None, &mut std::io::stdout()).context("could not write the benchmark")?;
    } else {
        println!("Speed test: run `rvox diagnostics --benchmark` to measure the graphics card and the processor.");
    }
    Ok(())
}

/// `rvox update ...`.
fn update(action: crate::update::UpdateCommand, mut settings: Settings) -> Result<()> {
    let program = rvox_update::Program::locate(crate::update::running_version())?;
    let source = crate::update::Source::from_env();
    let changed = crate::update::run_command(action, &program, &source, crate::update::platform_ok(), &mut settings, crate::update::now_seconds(), &mut std::io::stdout())?;
    if changed && let Err(e) = settings.save() {
        log::warn!("could not save the settings: {e}");
    }
    Ok(())
}

/// Run a headless command.
pub fn run(cmd: Command, backend: Option<GpuBackend>) -> Result<()> {
    let mut settings = Settings::load();
    let backend = backend.unwrap_or(settings.gpu_backend);
    if matches!(cmd, Command::Render { .. } | Command::Turntable { .. } | Command::Info { .. }) && !Settings::file_exists() {
        // Without settings of a user, the load options are those that fit this computer.
        settings.load_options = crate::system::start_load_options(backend, &settings);
    }
    match cmd {
        Command::Annotate { input, spec, out } => crate::imgtools::annotate::run_annotate(&input, &spec, &out).map_err(|e| anyhow!("{e}")),
        Command::Compose { a, b, out, labels, arrow } => crate::imgtools::compose::run_compose(&a, &b, &out, labels.as_deref(), arrow).map_err(|e| anyhow!("{e}")),
        Command::Demo { out, render } => demo(&out, &render, backend).context("demo failed"),
        Command::Render { path, out, render, load } => self::render(&path, &out, &render, &load, &settings, backend),
        Command::Turntable { path, out, seconds, fps, render, load } => {
            self::turntable(&path, &out, seconds, fps, &render, &load, &settings, backend)
        }
        Command::Info { path, load } => info(&path, &load, &settings),
        Command::Diagnostics { benchmark, backend: own } => diagnostics(&settings, own.unwrap_or(backend), benchmark),
        Command::Update { action } => update(action, settings),
        Command::Play { movie, no_open } => {
            if no_open {
                let page = crate::player::write_player_page(&movie, &crate::player::player_dir()).context("could not write the player page")?;
                println!("{}", page.display());
            } else {
                let page = crate::player::play_in_browser(&movie).map_err(|e| anyhow!("{e}"))?;
                println!("opened {} in the web browser", page.display());
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::{Dims, phantom};

    fn args() -> RenderArgs {
        RenderArgs { size: None, mode: rvox_core::RenderMode::Composite, preset: None, view: None, light: None, light_intensity: None }
    }

    #[test]
    fn scene_building_and_preset_errors() {
        let v = phantom::cube(16);
        let h = rvox_proc::histogram(&v);
        let s = build_scene(&v, &h, &args(), 1.5, 1.0).unwrap();
        assert_eq!(s.tf.name, DEFAULT_PRESET);
        assert!(s.settings.window[0] < s.settings.window[1]);
        assert_eq!(s.settings.lighting, rvox_core::Lighting::default());
        let lit = RenderArgs { light: Some(crate::cli::LightAngles { azimuth: 90.0, elevation: 0.0 }), light_intensity: Some(2.0), ..args() };
        let l = build_scene(&v, &h, &lit, 1.5, 1.0).unwrap().settings.lighting;
        assert!((l.light_dir - glam::Vec3::X).length() < 1e-6, "from the right: {:?}", l.light_dir);
        assert_eq!(l.intensity, 2.0);
        let bad = RenderArgs { preset: Some("nope".into()), ..args() };
        let e = build_scene(&v, &h, &bad, 1.0, 1.0).err().unwrap().to_string();
        assert!(e.contains("Bone"), "lists the valid presets: {e}");
        assert!(check_preset(&bad).is_err());
        assert!(check_preset(&args()).is_ok());
    }

    #[test]
    fn load_dataset_reads_a_bmp_stack_without_a_window() {
        let dir = tempfile::tempdir().unwrap();
        let stack = dir.path().join("stack");
        let v = phantom::cube(24);
        rvox_formats::write_bmp_stack(&stack, "p_rec", &v, &CancelToken::new(), &Progress::default()).unwrap();
        let settings = Settings { cache_dir: Some(dir.path().join("cache")), ..Settings::default() };
        let load = LoadArgs { step: None, no_cache: false };
        let first = load_dataset(&settings, &stack, &load, 2048).unwrap();
        assert_eq!(first.volume.dims(), Dims::new(24, 24, 24));
        assert!(!first.stats.from_cache);
        let second = load_dataset(&settings, &stack, &load, 2048).unwrap();
        assert!(second.stats.from_cache, "second load is served from the cache");
        let half = load_dataset(&settings, &stack, &LoadArgs { step: Some(2), no_cache: true }, 2048).unwrap();
        assert_eq!(half.volume.dims(), Dims::new(12, 12, 12));
        assert!(load_dataset(&settings, &dir.path().join("missing"), &load, 2048).is_err());
    }

    #[test]
    fn demo_renders_a_non_black_image_when_a_gpu_exists() {
        let Ok((gpu, mut r)) = make_gpu(GpuBackend::Auto) else {
            eprintln!("no GPU available: skipping");
            return;
        };
        let out = tempfile::tempdir().unwrap().keep().join("demo.png");
        let v = phantom::cube(64);
        let h = rvox_proc::histogram(&v);
        render_to(&gpu, &mut r, &v, &h, &args(), &out, 1.0).unwrap();
        let img = image::open(&out).unwrap().to_rgb8();
        let lit = img.pixels().filter(|p| p.0.iter().any(|&c| c > 40)).count();
        assert!(lit > 1000, "image must not be black ({lit} lit pixels)");
    }
}
