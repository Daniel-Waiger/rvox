//! Where the heavy work runs.

/// Where the heavy work runs. GPU first; the CPU is the fallback.
///
/// Cheap to clone (a wgpu device and queue are handles).
#[derive(Clone)]
pub struct Compute {
    pub(crate) gpu: Option<(wgpu::Device, wgpu::Queue)>,
    /// More graphics cards of the same kind, for a run over a whole scan.
    pub(crate) helpers: Vec<(wgpu::Device, wgpu::Queue)>,
}

impl Compute {
    /// Work on the processor only.
    pub fn cpu() -> Self {
        Self { gpu: None, helpers: Vec::new() }
    }

    /// Work on this graphics device. Ask for large buffer limits when the device is made
    /// (`max_storage_buffer_binding_size`, `max_buffer_size`): small limits mean small
    /// tiles or the fallback to the processor.
    pub fn gpu(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self { gpu: Some((device.clone(), queue.clone())), helpers: Vec::new() }
    }

    /// Let more graphics cards take tiles of a run over a whole scan. They must be of the same
    /// model as the first one: two models may round differently in the last digit, and the
    /// class of a voxel at the edge of a decision would then depend on the card that did it.
    pub fn with_helpers(mut self, helpers: Vec<(wgpu::Device, wgpu::Queue)>) -> Self {
        self.helpers = helpers;
        self
    }

    pub fn is_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    /// The graphics card this value stands for.
    pub fn adapter_info(&self) -> Option<wgpu::AdapterInfo> {
        self.gpu.as_ref().map(|(d, _)| d.adapter_info())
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
