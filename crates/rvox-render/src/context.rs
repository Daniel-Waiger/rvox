//! GPU instance / adapter / device creation for headless use and the shared
//! "what RVox wants from a device" descriptor.

use rvox_core::{Error, Result};

/// Which graphics API to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BackendPref {
    /// Vulkan or DirectX 12, best adapter wins.
    #[default]
    Auto,
    Vulkan,
    Dx12,
}

impl BackendPref {
    pub fn backends(self) -> wgpu::Backends {
        match self {
            BackendPref::Auto => wgpu::Backends::VULKAN | wgpu::Backends::DX12,
            BackendPref::Vulkan => wgpu::Backends::VULKAN,
            BackendPref::Dx12 => wgpu::Backends::DX12,
        }
    }
}

/// Headless GPU context (instance + adapter + device + queue).
pub struct GpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
}

fn new_instance(pref: BackendPref) -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = pref.backends();
    wgpu::Instance::new(desc)
}

/// Higher is better. Prefers real discrete GPUs (NVIDIA first), never picks
/// software rasterisers unless nothing else exists.
pub fn adapter_score(info: &wgpu::AdapterInfo) -> i32 {
    let mut s = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => 1000,
        wgpu::DeviceType::IntegratedGpu => 500,
        wgpu::DeviceType::VirtualGpu => 200,
        wgpu::DeviceType::Other => 100,
        wgpu::DeviceType::Cpu => 0,
    };
    let name = info.name.to_ascii_lowercase();
    if name.contains("microsoft basic") || name.contains("llvmpipe") || name.contains("swiftshader") {
        s = -100;
    }
    if name.contains("aspeed") {
        s = s.min(10);
    }
    if info.vendor == 0x10DE {
        s += 50;
    } else if info.vendor == 0x1002 {
        s += 30;
    }
    // Prefer Vulkan over DX12 for the same GPU only as a tie-break.
    if info.backend == wgpu::Backend::Vulkan {
        s += 1;
    }
    s
}

/// All adapters visible for `pref`, best first (see [`adapter_score`]).
pub fn list_adapters(pref: BackendPref) -> Vec<wgpu::AdapterInfo> {
    let instance = new_instance(pref);
    let adapters = pollster::block_on(instance.enumerate_adapters(pref.backends()));
    let mut infos: Vec<_> = adapters.iter().map(|a| a.get_info()).collect();
    infos.sort_by_key(|i| -adapter_score(i));
    infos
}

/// All adapters visible for `pref`, for their limits and memory ([`crate::card_facts`]).
pub fn enumerate(pref: BackendPref) -> Vec<wgpu::Adapter> {
    pollster::block_on(new_instance(pref).enumerate_adapters(pref.backends()))
}

/// Features and limits RVox wants from `adapter`: 16-bit normalised textures
/// when available and the largest 3-D texture, buffer and storage-buffer
/// binding sizes the adapter offers. Pass the result to `request_device` (the GUI does this when eframe
/// creates the device).
pub fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    let al = adapter.limits();
    let mut required_features = wgpu::Features::empty();
    if adapter.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM) {
        required_features |= wgpu::Features::TEXTURE_FORMAT_16BIT_NORM;
    }
    let mut limits = wgpu::Limits::default().or_worse_values_from(&al);
    limits.max_texture_dimension_3d = al.max_texture_dimension_3d;
    limits.max_texture_dimension_2d = al.max_texture_dimension_2d;
    limits.max_buffer_size = al.max_buffer_size;
    // The analysis compute shaders (image features, forest) bind whole tiles as storage
    // buffers. The wgpu default of 128 MiB per binding would keep the tiles small.
    limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
    wgpu::DeviceDescriptor {
        label: Some("rvox device"),
        required_features,
        required_limits: limits,
        ..Default::default()
    }
}

/// Open the other graphics cards of this computer that are of the same model as `main`, for work
/// that is shared between cards. Blocks for a moment for each card. Empty when there are none, or
/// when the system does not tell two cards apart.
///
/// Two names of one card must not count as two cards: only adapters of the same interface
/// (Vulkan or DirectX 12) with another place on the PCI bus are taken.
pub fn same_model_cards(main: &wgpu::AdapterInfo) -> Vec<(wgpu::Device, wgpu::Queue)> {
    if main.device_type != wgpu::DeviceType::DiscreteGpu || main.device_pci_bus_id.is_empty() {
        return Vec::new();
    }
    let pref = match main.backend {
        wgpu::Backend::Vulkan => BackendPref::Vulkan,
        wgpu::Backend::Dx12 => BackendPref::Dx12,
        _ => return Vec::new(),
    };
    let instance = new_instance(pref);
    let mut places = vec![main.device_pci_bus_id.clone()];
    let mut cards = Vec::new();
    for adapter in pollster::block_on(instance.enumerate_adapters(pref.backends())) {
        let info = adapter.get_info();
        let same = (info.vendor, info.device, &info.name, &info.driver_info) == (main.vendor, main.device, &main.name, &main.driver_info);
        if !same || info.device_pci_bus_id.is_empty() || places.contains(&info.device_pci_bus_id) {
            continue;
        }
        match pollster::block_on(adapter.request_device(&device_descriptor(&adapter))) {
            Ok((device, queue)) => {
                device.on_uncaptured_error(std::sync::Arc::new(|e: wgpu::Error| log::error!("wgpu error (second card): {e}")));
                places.push(info.device_pci_bus_id);
                cards.push((device, queue));
            }
            Err(e) => log::warn!("a second {} cannot be used: {e}", info.name),
        }
    }
    cards
}

impl GpuContext {
    /// Create a headless context on the best adapter for `pref`. Blocks.
    pub fn new_headless(pref: BackendPref) -> Result<Self> {
        let instance = new_instance(pref);
        let mut adapters = pollster::block_on(instance.enumerate_adapters(pref.backends()));
        if adapters.is_empty() {
            return Err(Error::Gpu(format!(
                "no GPU adapter found for {pref:?}; install or update the graphics driver (Vulkan or DirectX 12)"
            )));
        }
        adapters.sort_by_key(|a| -adapter_score(&a.get_info()));
        let mut last_err = String::new();
        for adapter in adapters {
            let info = adapter.get_info();
            match pollster::block_on(adapter.request_device(&device_descriptor(&adapter))) {
                Ok((device, queue)) => {
                    device.on_uncaptured_error(std::sync::Arc::new(|e: wgpu::Error| {
                        log::error!("wgpu error: {e}");
                    }));
                    device.set_device_lost_callback(|reason, msg| {
                        log::error!("GPU device lost ({reason:?}): {msg}");
                    });
                    log::info!("rvox-render: using {} ({:?})", info.name, info.backend);
                    return Ok(Self { instance, adapter, device, queue, adapter_info: info });
                }
                Err(e) => last_err = format!("{} ({:?}): {e}", info.name, info.backend),
            }
        }
        Err(Error::Gpu(format!("could not create a GPU device: {last_err}")))
    }
}
