//! What a graphics adapter is and how much memory it has, for the system check. `wgpu` does not
//! tell the memory of a card, so the interface below it is asked: Vulkan for its memory heaps
//! and their budget (`VK_EXT_memory_budget`), and on Windows DXGI.

use rvox_system::{Card, CardKind};

/// Own, shared and free memory in bytes; `None` = unknown.
#[derive(Clone, Copy, Debug, Default)]
struct Memory {
    dedicated: Option<u64>,
    shared: Option<u64>,
    free: Option<u64>,
}

/// Facts of all `adapters`; `window` is the one that draws the window. The adapter of the window
/// comes first, then the others from the best to the least.
pub fn card_facts(adapters: &[wgpu::Adapter], window: Option<&wgpu::AdapterInfo>) -> Vec<Card> {
    let mut list: Vec<(i32, Card)> = adapters.iter().map(|a| (crate::adapter_score(&a.get_info()), card_facts_of(a))).collect();
    list.sort_by_key(|(score, _)| -score);
    let mut cards: Vec<Card> = list.into_iter().map(|(_, c)| c).collect();
    if let Some(w) = window {
        let backend = format!("{:?}", w.backend);
        // Two cards of one model differ in their place on the bus only.
        let at = cards
            .iter()
            .position(|c| c.name == w.name && c.backend == backend && c.place == w.device_pci_bus_id)
            .or_else(|| cards.iter().position(|c| c.name == w.name && c.backend == backend));
        if let Some(i) = at {
            cards[i].window = true;
            let c = cards.remove(i);
            cards.insert(0, c);
        }
    }
    cards
}

pub fn card_facts_of(adapter: &wgpu::Adapter) -> Card {
    let (i, l) = (adapter.get_info(), adapter.limits());
    let m = memory(adapter, &i);
    let software = crate::adapter_score(&i) < 0;
    let kind = match i.device_type {
        _ if software => CardKind::Software,
        wgpu::DeviceType::Cpu => CardKind::Software,
        wgpu::DeviceType::DiscreteGpu => CardKind::Discrete,
        wgpu::DeviceType::IntegratedGpu => CardKind::Integrated,
        wgpu::DeviceType::VirtualGpu => CardKind::Virtual,
        wgpu::DeviceType::Other => CardKind::Other,
    };
    Card {
        name: i.name.clone(),
        kind,
        backend: format!("{:?}", i.backend),
        vendor: i.vendor,
        device: i.device,
        place: i.device_pci_bus_id.clone(),
        driver: format!("{} {}", i.driver, i.driver_info).trim().to_string(),
        dedicated: m.dedicated,
        shared: m.shared,
        free: m.free,
        side: l.max_texture_dimension_3d,
        buffer: l.max_buffer_size,
        binding: l.max_storage_buffer_binding_size,
        sixteen_bit: adapter.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM),
        window: false,
        // What the shaders of the features and of the forest need.
        computes: !software && l.max_compute_invocations_per_workgroup >= 64 && l.max_storage_buffers_per_shader_stage >= 6,
    }
}

/// What this program can still take on the card, now. Cheap (well below a millisecond).
pub fn free_memory(adapter: &wgpu::Adapter) -> Option<u64> {
    memory(adapter, &adapter.get_info()).free
}

fn memory(adapter: &wgpu::Adapter, info: &wgpu::AdapterInfo) -> Memory {
    let mut m = Memory::default();
    #[cfg(any(windows, target_os = "linux"))]
    if info.backend == wgpu::Backend::Vulkan {
        m = vulkan(adapter);
    }
    #[cfg(windows)]
    {
        let d = dxgi(adapter, info);
        m.dedicated = m.dedicated.or(d.dedicated);
        m.shared = m.shared.or(d.shared);
        m.free = m.free.or(d.free);
    }
    let _ = (adapter, info);
    m
}

#[cfg(any(windows, target_os = "linux"))]
fn vulkan(adapter: &wgpu::Adapter) -> Memory {
    use ash::vk;
    // SAFETY: the adapter is only read, and lives as long as the guard.
    let Some(hal) = (unsafe { adapter.as_hal::<wgpu::hal::api::Vulkan>() }) else { return Memory::default() };
    let instance = hal.shared_instance().raw_instance();
    let device = hal.raw_physical_device();
    let own = |f: vk::MemoryHeapFlags| f.contains(vk::MemoryHeapFlags::DEVICE_LOCAL);
    // SAFETY: `device` belongs to `instance`; both calls only read.
    let has_budget = unsafe { instance.enumerate_device_extension_properties(device) }
        .is_ok_and(|e| e.iter().any(|e| e.extension_name_as_c_str() == Ok(ash::ext::memory_budget::NAME)));
    let mut budget = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
    // SAFETY: wgpu asks for Vulkan 1.1 or newer where the device has it, which includes this
    // call; the structure of the budget is chained only when the device knows it.
    let heaps = unsafe {
        if has_budget {
            let mut p = vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut budget);
            instance.get_physical_device_memory_properties2(device, &mut p);
            p.memory_properties
        } else {
            instance.get_physical_device_memory_properties(device)
        }
    };
    let heaps = &heaps.memory_heaps[..heaps.memory_heap_count as usize];
    // The volume goes to the largest heap of the card. (Some cards show a second, small one for
    // the part of their memory that the processor can write to.)
    let largest = |on_card: bool| heaps.iter().enumerate().filter(|(_, h)| own(h.flags) == on_card).max_by_key(|(_, h)| h.size);
    let card = largest(true);
    Memory {
        dedicated: card.map(|(_, h)| h.size),
        shared: largest(false).map(|(_, h)| h.size),
        free: card.filter(|_| has_budget).map(|(i, _)| budget.heap_budget[i].saturating_sub(budget.heap_usage[i])),
    }
}

/// The memory that Windows gives for the card. Two cards of one model have the same own and
/// shared memory; the free memory is asked of the adapter itself, when it is a DirectX one.
#[cfg(windows)]
fn dxgi(adapter: &wgpu::Adapter, info: &wgpu::AdapterInfo) -> Memory {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, IDXGIFactory1};
    let mut m = Memory::default();
    // SAFETY: plain COM calls that only read; the interfaces count their references.
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            for i in 0.. {
                let Ok(a) = factory.EnumAdapters1(i) else { break };
                let Ok(d) = a.GetDesc1() else { continue };
                if (d.VendorId, d.DeviceId) == (info.vendor, info.device) {
                    (m.dedicated, m.shared) = (Some(d.DedicatedVideoMemory as u64), Some(d.SharedSystemMemory as u64));
                    break;
                }
            }
        }
        if let Some(hal) = adapter.as_hal::<wgpu::hal::api::Dx12>()
            && let Ok(q) = hal.raw_adapter().query_video_memory_info(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)
        {
            m.free = Some(q.Budget.saturating_sub(q.CurrentUsage));
        }
    }
    m
}
