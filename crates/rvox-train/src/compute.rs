//! Where the heavy work runs.

/// Where the heavy work runs. GPU first; the CPU is the fallback.
///
/// Cheap to clone (a wgpu device and queue are handles).
#[derive(Clone)]
pub struct Compute {
    pub(crate) gpu: Option<(wgpu::Device, wgpu::Queue)>,
    /// More graphics cards of the same kind, for a run over a whole scan.
    pub(crate) helpers: Vec<(wgpu::Device, wgpu::Queue)>,
    /// Tiles that a card has at a time in a run over a whole scan.
    pub(crate) tiles: usize,
    /// Keep to the card of `gpu`.
    one_card: bool,
}

/// Tiles at a time without another wish: one in work, the others waiting. More would only make
/// the window wait longer for its turn on the card.
pub const TILES: usize = 3;

impl Compute {
    /// Work on the processor only.
    pub fn cpu() -> Self {
        Self { gpu: None, helpers: Vec::new(), tiles: TILES, one_card: false }
    }

    /// Work on this graphics device. Ask for large buffer limits when the device is made
    /// (`max_storage_buffer_binding_size`, `max_buffer_size`): small limits mean small
    /// tiles or the fallback to the processor.
    pub fn gpu(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self { gpu: Some((device.clone(), queue.clone())), helpers: Vec::new(), tiles: TILES, one_card: false }
    }

    /// Let more graphics cards take tiles of a run over a whole scan. They must be of the same
    /// model as the first one: two models may round differently in the last digit, and the
    /// class of a voxel at the edge of a decision would then depend on the card that did it.
    pub fn with_helpers(mut self, helpers: Vec<(wgpu::Device, wgpu::Queue)>) -> Self {
        self.helpers = helpers;
        self
    }

    /// Give each card `tiles` tiles at a time (1 to 8); fewer need less memory of the card and let
    /// the window in sooner. A second pass, with its large tiles, never has more than 2.
    pub fn with_tiles(mut self, tiles: usize) -> Self {
        self.tiles = tiles.clamp(1, 8);
        self
    }

    /// Whether other cards may help ([`with_helpers`](Self::with_helpers) is up to the caller).
    pub fn on_one_card(mut self, one: bool) -> Self {
        self.one_card = one;
        self
    }

    pub fn is_one_card(&self) -> bool {
        self.one_card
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
