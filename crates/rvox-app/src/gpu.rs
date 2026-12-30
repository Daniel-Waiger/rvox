//! GPU setup for eframe (adapter and device choice) and diagnostics helpers.

use egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use rvox_render::{BackendPref, adapter_score, device_descriptor};
use rvox_session::{AdapterSummary, Diagnostics, GpuBackend, Settings};
use std::sync::{Arc, Mutex};

pub fn backend_pref(b: GpuBackend) -> BackendPref {
    match b {
        GpuBackend::Auto => BackendPref::Auto,
        GpuBackend::Vulkan => BackendPref::Vulkan,
        GpuBackend::Dx12 => BackendPref::Dx12,
    }
}

/// Pick the best adapter that can present to `surface` (discrete NVIDIA first,
/// software rasterisers last).
pub fn select_adapter(adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>) -> Result<wgpu::Adapter, String> {
    let mut candidates: Vec<&wgpu::Adapter> =
        adapters.iter().filter(|a| surface.is_none_or(|s| a.is_surface_supported(s))).collect();
    for a in adapters {
        let i = a.get_info();
        log::info!("GPU adapter: {} ({:?}, {:?}, score {}), driver {} {}", i.name, i.backend, i.device_type, adapter_score(&i), i.driver, i.driver_info);
    }
    candidates.sort_by_key(|a| -adapter_score(&a.get_info()));
    match candidates.first() {
        Some(a) => {
            let i = a.get_info();
            log::info!("selected GPU: {} ({:?})", i.name, i.backend);
            // For the system check: which ways to show a picture this window has with this card.
            let modes = surface.map(|s| s.get_capabilities(a).present_modes).unwrap_or_default();
            log::info!("present modes of the window: {modes:?}");
            crate::system::note_modes(modes);
            Ok((*a).clone())
        }
        None => Err("no graphics adapter can draw to the window; install or update the graphics driver".into()),
    }
}

/// eframe wgpu configuration: backend from the settings, NVIDIA-first adapter
/// choice, and the device features / limits RVox needs (16-bit and big 3-D textures).
pub fn wgpu_configuration(backend: GpuBackend) -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backend_pref(backend).backends();
    setup.native_adapter_selector = Some(Arc::new(select_adapter));
    setup.device_descriptor = Arc::new(device_descriptor);
    WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() }
}

/// Errors reported asynchronously by the GPU driver, drained by the UI.
#[derive(Clone, Default)]
pub struct GpuErrors(Arc<Mutex<Vec<String>>>);

impl GpuErrors {
    pub fn push(&self, msg: String) {
        if let Ok(mut v) = self.0.lock()
            && v.len() < 32
        {
            v.push(msg);
        }
    }
    pub fn drain(&self) -> Vec<String> {
        self.0.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }
}

/// What the graphics card holds, for the line of an error.
static NOTE: Mutex<String> = Mutex::new(String::new());

pub fn set_gpu_note(note: String) {
    if let Ok(mut n) = NOTE.lock() {
        *n = note;
    }
}

fn gpu_note() -> String {
    NOTE.lock().map(|n| n.clone()).ok().filter(|n| !n.is_empty()).unwrap_or_else(|| "no volume".into())
}

/// Log device errors and device loss and forward them to the UI.
pub fn install_error_hooks(device: &wgpu::Device, errors: &GpuErrors) {
    let e = errors.clone();
    device.on_uncaptured_error(Arc::new(move |err: wgpu::Error| {
        log::error!("wgpu error{}: {err}. In use: {}", if matches!(err, wgpu::Error::OutOfMemory { .. }) { " (out of memory)" } else { "" }, gpu_note());
        e.push(format!("GPU error: {err}"));
    }));
    let e = errors.clone();
    device.set_device_lost_callback(move |reason, msg| {
        log::error!("GPU device lost ({reason:?}): {msg}. In use: {}", gpu_note());
        e.push(format!("The GPU device was lost ({reason:?}): {msg}. Restart RVox; if it keeps happening update the graphics driver."));
    });
}

pub fn summarize(info: &wgpu::AdapterInfo, selected: bool) -> AdapterSummary {
    AdapterSummary {
        name: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: info.driver.clone(),
        driver_info: info.driver_info.clone(),
        selected,
    }
}

/// System report with the real adapter list; `selected` marks the adapter in use
/// (when `None`, the best-scoring one is marked).
pub fn collect_diagnostics(settings: &Settings, selected: Option<&wgpu::AdapterInfo>) -> Diagnostics {
    let mut found = rvox_render::enumerate(backend_pref(settings.gpu_backend));
    found.sort_by_key(|a| -adapter_score(&a.get_info()));
    let infos: Vec<wgpu::AdapterInfo> = found.iter().map(|a| a.get_info()).collect();
    let same = |a: &wgpu::AdapterInfo, b: &wgpu::AdapterInfo| a.name == b.name && a.backend == b.backend;
    // Two identical GPUs have identical names: mark only the first match.
    let first = selected.and_then(|s| infos.iter().position(|a| same(a, s))).unwrap_or(0);
    let adapters = infos.iter().enumerate().map(|(i, a)| summarize(a, i == first)).collect();
    let cache_dir = crate::system::cache_folder(settings);
    let mut d = Diagnostics::collect(adapters, cache_dir.as_deref(), rvox_session::log_path().as_deref());
    // The same detection as the system check.
    let (system, _) = crate::system::detect(&found, selected.or(infos.first()), settings);
    d.system = vec![("Kind".into(), rvox_system::rules::heading(&system))];
    d.system.extend(system.lines());
    d
}
