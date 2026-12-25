//! Where the heavy work runs.

/// Where the heavy work runs. GPU first; the CPU is the fallback.
///
/// Cheap to clone (a wgpu device and queue are handles).
#[derive(Clone)]
pub struct Compute {
    pub(crate) gpu: Option<(wgpu::Device, wgpu::Queue)>,
}

impl Compute {
    /// Work on the processor only.
    pub fn cpu() -> Self {
        Self { gpu: None }
    }

    /// Work on this graphics device. Ask for large buffer limits when the device is made
    /// (`max_storage_buffer_binding_size`, `max_buffer_size`): small limits mean small
    /// tiles or the fallback to the processor.
    pub fn gpu(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self { gpu: Some((device.clone(), queue.clone())) }
    }

    pub fn is_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    /// One line for the status bar.
    pub fn describe(&self) -> String {
        match &self.gpu {
            None => "CPU".to_string(),
            Some((device, _)) => {
                let info = device.adapter_info();
                format!("GPU: {} ({:?})", info.name, info.backend)
            }
        }
    }

    /// The device this value stands for, to tell two values apart.
    pub(crate) fn device(&self) -> Option<&wgpu::Device> {
        self.gpu.as_ref().map(|(d, _)| d)
    }
}

impl std::fmt::Debug for Compute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Compute").field(&self.describe()).finish()
    }
}
