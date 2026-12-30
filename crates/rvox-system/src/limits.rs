//! What a scan needs at each decimation step, and the limits of the load options.
//!
//! Three zones: **fine**; **soft** limit passed (allowed, with a line that says what happens);
//! **hard** limit (it does not fit, the control does not go there).
//!
//! The arithmetic follows the code that takes the memory:
//!
//! * **Card** (`rvox-render`, `begin_upload`): one 3-D texture of 1 byte for each voxel, or 2
//!   for a 16-bit scan on a card with 16-bit textures. A driver rounds the sides up to its
//!   blocks: [`card_bytes`]. The slices go over in parts of 64 MB, which are main memory. The
//!   volume of before stays on the card until the new one is complete; with a preview, the
//!   (small) preview takes its place first.
//! * **Main memory** (`rvox-loader`): one buffer for the result, and for each thread one slice of
//!   the source, one of the result, and with **Best** a sum of 4 bytes for each pixel of the result.
//!   One single volume file (not a folder of slices) is read whole before it is made smaller.
//!   Integrated graphics keeps the texture in main memory too.

use crate::{GIB, System, gb};
use rvox_core::{Dims, LoadOptions, LoadQuality, VoxelType};

/// The decimation steps of the table.
pub const STEPS: [u32; 4] = [1, 2, 3, 4];

/// Part of the memory of a card that a volume never gets: the window, the desktop and the
/// driver need it. 5 percent and 0.5 GB.
pub fn card_reserve(total: u64) -> u64 {
    total / 20 + GIB / 2
}

/// Part of the main memory that a volume never gets: the system and RVox. A tenth, at least 2 GB
/// and at most 16 GB.
pub fn memory_reserve(total: u64) -> u64 {
    (total / 10).clamp(2 * GIB, 16 * GIB)
}

/// Bytes that a volume takes on the card. `sixteen_bit`: the card holds 16-bit voxels.
/// Drivers store a 3-D texture in blocks. Measured (example `card_memory` of `rvox-render`): the
/// sides go up to a multiple of 64 bytes, 8 rows and 16 slices. We count 32 rows, and whole pages of
/// 2 MB. A small volume can take a block of 256 MB: that is in [`card_reserve`].
pub fn card_bytes(d: Dims, voxel: VoxelType, sixteen_bit: bool) -> u64 {
    let each = if sixteen_bit { voxel.bytes() as u64 } else { 1 };
    let row = (u64::from(d.x) * each).next_multiple_of(64);
    (row * u64::from(d.y).next_multiple_of(32) * u64::from(d.z).next_multiple_of(16)).next_multiple_of(2 << 20)
}

/// What the program asks for when it loads a scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Need {
    /// The volume itself, as **Memory budget** counts it.
    pub volume: u64,
    pub card: u64,
    /// Main memory, with the buffers of the threads (and the texture of integrated graphics).
    pub memory: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Zone {
    Fine,
    /// Allowed; the line says what happens.
    Soft(String),
    /// Not possible; the line says why.
    Hard(String),
}

impl Zone {
    pub fn is_hard(&self) -> bool {
        matches!(self, Zone::Hard(_))
    }
    pub fn text(&self) -> &str {
        match self {
            Zone::Fine => "",
            Zone::Soft(t) | Zone::Hard(t) => t,
        }
    }
}

/// A scan in front of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    /// The part that is loaded (the region of interest, or all), at full resolution.
    pub dims: Dims,
    pub voxel: VoxelType,
    /// One file that holds the whole volume.
    pub one_file: bool,
}

/// One row of the table of decimation steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepRow {
    pub step: u32,
    pub dims: Dims,
    pub need: Need,
    pub zone: Zone,
}

/// The limits of this computer. A value that is not known sets no limit.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub card_total: Option<u64>,
    /// Free on the card now, without the volume that is on the screen.
    pub card_free: Option<u64>,
    /// Longest side of a 3-D texture.
    pub side: u32,
    /// The largest volume in one piece, and the largest that the driver promises.
    pub piece: Option<u64>,
    pub promised: Option<u64>,
    pub sixteen_bit: bool,
    /// The card works in main memory.
    pub shared: bool,
    pub memory_total: Option<u64>,
    pub memory_free: Option<u64>,
    /// What the volume on the screen takes on the card and in main memory. It is free again
    /// before the next volume comes, when that one has a preview.
    pub shown: (u64, u64),
    pub threads: usize,
    /// The options that the system check recommends: the soft limits.
    pub recommended: LoadOptions,
}

impl Limits {
    pub fn new(s: &System, recommended: LoadOptions) -> Limits {
        let card = s.card();
        Limits {
            card_total: card.and_then(|c| c.memory()),
            card_free: card.and_then(|c| c.free),
            side: card.map_or(recommended.max_dim, |c| c.side).max(64),
            piece: card.and_then(|c| c.largest_piece()),
            promised: card.and_then(|c| c.promised_piece()),
            sixteen_bit: card.is_some_and(|c| c.sixteen_bit),
            shared: card.is_some_and(|c| c.uses_main_memory()),
            memory_total: s.memory,
            memory_free: s.memory_free,
            shown: (0, 0),
            threads: s.threads,
            recommended,
        }
    }

    /// The largest volume that the card can hold at all.
    pub fn card_most(&self) -> Option<u64> {
        self.card_total.map(|t| t.saturating_sub(card_reserve(t)))
    }

    /// The largest load that main memory can hold at all.
    pub fn memory_most(&self) -> Option<u64> {
        self.memory_total.map(|t| t.saturating_sub(memory_reserve(t)))
    }

    /// The hard limit of **Memory budget**, with the reason.
    pub fn budget_most(&self) -> (u64, String) {
        let copies = if self.shared { 2 } else { 1 };
        let memory = self.memory_most().map(|m| m / copies);
        if let Some(p) = self.piece.filter(|p| self.card_most().unwrap_or(u64::MAX).min(memory.unwrap_or(u64::MAX)) > *p) {
            return (p, "DirectX 12 takes a volume of less than 4 GB. Vulkan takes more: set the graphics API to Vulkan.".to_string());
        }
        let (most, why) = match (self.card_most(), memory) {
            (Some(c), m) if m.is_none_or(|m| c <= m) => {
                (c, format!("The graphics card has {}; {} of it can hold a volume.", gb(self.card_total.unwrap_or(0)), gb(c)))
            }
            (_, Some(m)) => {
                let two = if self.shared { " The graphics uses the same memory, so a volume is there twice." } else { "" };
                (m, format!("This computer has {} of memory; a volume can take {} of it.{two}", gb(self.memory_total.unwrap_or(0)), gb(m)))
            }
            _ => (1024 * GIB, "RVox loads volumes up to 1024 GB.".to_string()),
        };
        (most.max(GIB / 20), why)
    }

    /// Memory for one step of a scan.
    pub fn need(&self, scan: &Scan, step: u32, quality: LoadQuality, threads: usize) -> Need {
        let d = scan.dims.decimated(step);
        let each = scan.voxel.bytes() as u64;
        let volume = d.voxels() as u64 * each;
        let card = card_bytes(d, scan.voxel, self.sixteen_bit);
        let slice = |d: Dims| d.slice_len() as u64;
        let sums = if quality == LoadQuality::Best && step > 1 { 4 } else { 0 };
        let workers = threads.max(1) as u64 * (slice(scan.dims) * each + slice(d) * (each + sums));
        let whole = if scan.one_file && step > 1 { scan.dims.voxels() as u64 * each } else { 0 };
        Need { volume, card, memory: volume + workers + whole + if self.shared { card } else { 0 } }
    }

    /// Whether a scan fits at `step`. `preview`: the load shows a preview first.
    pub fn step(&self, scan: &Scan, step: u32, opts: &LoadOptions) -> StepRow {
        let threads = if opts.threads > 0 { opts.threads } else { self.threads.min(12) };
        let need = self.need(scan, step, opts.quality, threads);
        let dims = scan.dims.decimated(step);
        // As `LoadOptions::resolve_preview_step`: a small volume has no preview.
        let preview = opts.preview && scan.dims.max_dim().div_ceil(opts.preview_max_dim.max(1)) > step;
        StepRow { step, dims, need, zone: self.zone(dims, &need, preview) }
    }

    fn zone(&self, dims: Dims, need: &Need, preview: bool) -> Zone {
        if dims.max_dim() > self.side {
            return Zone::Hard(format!("The card cannot hold a volume side above {} voxels; this one has {}.", self.side, dims.max_dim()));
        }
        if self.piece.is_some_and(|p| need.card > p) {
            return Zone::Hard(format!("This needs {} of card memory in one piece. DirectX 12 takes less than 4 GB; Vulkan takes more.", gb(need.card)));
        }
        if let Some(most) = self.card_most().filter(|m| !self.shared && need.card > *m) {
            return Zone::Hard(format!("This needs {} of card memory. The card has {}, and {} can hold a volume.", gb(need.card), gb(self.card_total.unwrap_or(0)), gb(most)));
        }
        if self.memory_most().is_some_and(|m| need.memory > m) {
            return Zone::Hard(format!("This needs {} of memory: more than this computer can give ({}).", gb(need.memory), gb(self.memory_total.unwrap_or(0))));
        }
        if let Some(p) = self.promised.filter(|p| need.card > *p) {
            return Zone::Soft(format!("This needs {} in one piece. The driver of this card promises {} only: the 3D view may stay empty.", gb(need.card), gb(p)));
        }
        // The shown volume goes first when the new one has a preview.
        let first = |free: u64, shown: u64| if preview { free + shown } else { free };
        if let Some(free) = self.card_free.map(|f| first(f, self.shown.0)).filter(|f| !self.shared && need.card > *f) {
            return Zone::Soft(format!("This needs {} of card memory; {} is free. Other programs may slow down, or the 3D view may stay empty.", gb(need.card), gb(free)));
        }
        if let Some(free) = self.memory_free.map(|f| first(f, self.shown.1)).filter(|f| need.memory > *f) {
            return Zone::Soft(format!("This needs {} of memory; {} is free. The computer can become slow.", gb(need.memory), gb(free)));
        }
        if need.volume > self.recommended.max_bytes {
            return Zone::Soft(format!(
                "This volume has {}; up to {} is recommended here. The colours of a prediction in 3D may become coarser.",
                gb(need.volume),
                gb(self.recommended.max_bytes)
            ));
        }
        Zone::Fine
    }

    /// The rows of [`STEPS`] for a scan.
    pub fn table(&self, scan: &Scan, opts: &LoadOptions) -> Vec<StepRow> {
        STEPS.iter().map(|&s| self.step(scan, s, opts)).collect()
    }

    /// The options for a load: the wishes of the user, held inside the hard limits. The saved
    /// values stay as they are.
    pub fn hold(&self, opts: &LoadOptions) -> LoadOptions {
        LoadOptions { max_dim: opts.max_dim.min(self.side), max_bytes: opts.max_bytes.min(self.budget_most().0), ..opts.clone() }
    }

    /// Why **Auto** takes its step for this scan.
    pub fn auto_reason(&self, scan: &Scan, opts: &LoadOptions) -> (u32, String) {
        let held = LoadOptions { decimation: rvox_core::Decimation::Auto, ..self.hold(opts) };
        let step = held.resolve_step(scan.dims, scan.voxel.bytes());
        if step == 1 {
            return (1, format!("Auto takes full resolution: {} is within the budget of {}.", gb(self.need(scan, 1, opts.quality, 1).volume), gb(held.max_bytes)));
        }
        let before = scan.dims.decimated(step - 1);
        let bytes = before.voxels() as u64 * scan.voxel.bytes() as u64;
        let name = if step == 2 { "full resolution".to_string() } else { format!("1/{}", step - 1) };
        let why = if bytes > held.max_bytes {
            let (needs, budget) = (gb(bytes), gb(held.max_bytes));
            if needs == budget {
                // 4.03 and 4.00: one decimal would hide the reason.
                let two = |b: u64| format!("{:.2} GB", b as f64 / GIB as f64);
                format!("{name} needs {}, the budget is {}", two(bytes), two(held.max_bytes))
            } else {
                format!("{name} needs {needs}, the budget is {budget}")
            }
        } else {
            format!("{name} has a side of {} voxels, the limit is {}", before.max_dim(), held.max_dim)
        };
        (step, format!("Auto takes 1/{step}: {why}."))
    }

    /// The zone of a value of **Memory budget**.
    pub fn budget(&self, bytes: u64) -> Zone {
        let (most, why) = self.budget_most();
        if bytes > most {
            Zone::Hard(why)
        } else if bytes > self.recommended.max_bytes {
            Zone::Soft(format!("Above the recommended {}. A scan of this size leaves little room for other programs and for the colours in 3D.", gb(self.recommended.max_bytes)))
        } else {
            Zone::Fine
        }
    }

    /// The zone of a value of **Max dimension**.
    pub fn max_dim(&self, side: u32) -> Zone {
        if side > self.side {
            Zone::Hard(format!("The card cannot hold a volume side above {} voxels.", self.side))
        } else if side < self.side.min(1024) {
            Zone::Soft("A small limit: Auto makes most scans coarser than this computer needs.".into())
        } else {
            Zone::Fine
        }
    }

    /// The most threads that can be chosen.
    pub fn threads_most(&self) -> usize {
        (self.threads * 4).clamp(12, 256)
    }

    /// The zone of a number of **Threads** (0 = automatic).
    pub fn threads(&self, n: usize) -> Zone {
        if n > self.threads_most() {
            Zone::Hard(format!("The processor has {} threads; {} is the most that RVox starts here.", self.threads, self.threads_most()))
        } else if n > self.threads {
            Zone::Soft(format!("The processor has {} threads. More do not make a load faster, and other programs slow down.", self.threads))
        } else {
            Zone::Fine
        }
    }

    pub fn preview_most(&self) -> u32 {
        self.side.min(1024)
    }

    /// The zone of a **Preview size**.
    pub fn preview(&self, side: u32) -> Zone {
        if side > self.preview_most() {
            Zone::Hard(format!("A preview has at most {} voxels on a side.", self.preview_most()))
        } else if side > 512 {
            Zone::Soft(format!("The preview reads up to {side} slice files first, so it comes late."))
        } else {
            Zone::Fine
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rvox_core::Decimation;

    const G: u64 = GIB;

    fn limits(card: u64, memory: u64, side: u32) -> Limits {
        Limits {
            card_total: Some(card * G),
            card_free: Some(card * G / 10 * 9),
            side,
            piece: None,
            promised: None,
            sixteen_bit: true,
            shared: false,
            memory_total: Some(memory * G),
            memory_free: Some(memory * G / 2),
            shown: (0, 0),
            threads: 8,
            recommended: LoadOptions { max_bytes: card * G / 2, max_dim: side, ..Default::default() },
        }
    }

    fn scan(x: u32, y: u32, z: u32) -> Scan {
        Scan { dims: Dims::new(x, y, z), voxel: VoxelType::U8, one_file: false }
    }

    #[test]
    fn a_large_scan_on_a_large_and_on_a_small_computer() {
        let s = scan(3712, 3712, 2511);
        let o = LoadOptions { max_bytes: 37 * G, max_dim: 16384, ..Default::default() };
        let big = Limits { recommended: o.clone(), ..limits(45, 1024, 16384) };
        let r = big.step(&s, 1, &o);
        assert_eq!((r.need.volume, &r.zone), (34_598_928_384, &Zone::Fine));
        assert_eq!(big.auto_reason(&s, &o).0, 1);
        let small = limits(6, 16, 2048);
        let rows = small.table(&s, &LoadOptions::default());
        assert!(rows[0].zone.is_hard() && rows[0].zone.text().contains("above 2048 voxels"), "{rows:?}");
        // 1856 x 1856 x 1256 = 4.03 GB
        assert!(matches!(&rows[1].zone, Zone::Soft(t) if t.contains("recommended")), "{rows:?}");
        assert_eq!(rows[2].zone, Zone::Fine);
        let (step, why) = small.auto_reason(&s, &LoadOptions { max_bytes: 3 * G, ..Default::default() });
        assert_eq!((step, why.as_str()), (3, "Auto takes 1/3: 1/2 needs 4.0 GB, the budget is 3.0 GB."));
        let (_, why) = small.auto_reason(&s, &LoadOptions::default());
        assert_eq!(why, "Auto takes 1/3: 1/2 needs 4.03 GB, the budget is 4.00 GB.");
        let (step, why) = small.auto_reason(&scan(3000, 100, 100), &LoadOptions::default());
        assert_eq!((step, why.as_str()), (2, "Auto takes 1/2: full resolution has a side of 3000 voxels, the limit is 2048."));
    }

    #[test]
    fn too_much_for_the_card_and_for_the_memory() {
        let l = limits(8, 64, 16384);
        let o = LoadOptions::default();
        assert!(matches!(l.step(&scan(2100, 2100, 2000), 1, &o).zone, Zone::Hard(t) if t.contains("card memory")));
        let l = limits(48, 16, 16384);
        assert!(matches!(l.step(&scan(2600, 2600, 2400), 1, &o).zone, Zone::Hard(t) if t.contains("more than this computer")));
        // A single volume file is read whole before it is made smaller.
        let folder = scan(2600, 2600, 2400);
        assert!(!l.step(&folder, 2, &o).zone.is_hard());
        assert!(l.step(&Scan { one_file: true, ..folder }, 2, &o).zone.is_hard());
    }

    /// Measured on a card with 45 GB, NVIDIA driver 572.61, with the example `card_memory` of
    /// `rvox-render`: the volume, and the bytes by which the free memory of the card fell.
    #[test]
    fn our_number_for_the_card_is_never_below_the_measured_one() {
        for (x, y, z, voxel, measured_gb) in [
            (1000, 1000, 1000, VoxelType::U8, 0.961),
            (1237, 1237, 837, VoxelType::U8, 1.254),
            (1290, 1290, 1290, VoxelType::U8, 2.103),
            (1600, 1600, 1600, VoxelType::U8, 3.816),
            (2048, 2048, 1000, VoxelType::U8, 3.938),
            (2000, 2000, 2000, VoxelType::U16, 15.020),
            (3712, 3712, 2511, VoxelType::U8, 32.236),
        ] {
            let ours = card_bytes(Dims::new(x, y, z), voxel, true) as f64 / G as f64;
            assert!(ours > measured_gb - 0.001 && ours < measured_gb * 1.02 + 0.01, "{x} x {y} x {z}: {ours:.3} for {measured_gb}");
        }
    }

    #[test]
    fn directx_12_takes_less_than_4_gb_in_one_piece() {
        let card = |backend: &str, vendor| crate::Card { backend: backend.into(), vendor, dedicated: Some(45 * G), side: 2048, sixteen_bit: true, kind: crate::CardKind::Discrete, buffer: 2 * G, ..Default::default() };
        let of = |c| Limits::new(&System { threads: 8, memory: Some(64 * G), cards: vec![c], ..Default::default() }, LoadOptions { max_bytes: 30 * G, ..Default::default() });
        let l = of(card("Dx12", 0x10DE));
        let o = LoadOptions::default();
        // The two sizes on both sides of the measured limit.
        assert_eq!(l.step(&scan(2048, 2048, 1000), 1, &o).zone, Zone::Fine);
        assert!(l.step(&scan(2048, 2048, 1020), 1, &o).zone.is_hard());
        assert!(l.budget(4 * G).is_hard() && l.budget_most().1.contains("Vulkan"));
        // Another maker: allowed, with a line.
        let l = of(card("Vulkan", 0x1002));
        assert!(matches!(l.step(&scan(2000, 2000, 1000), 1, &o).zone, Zone::Soft(t) if t.contains("promises 2.0 GB")));
        assert_eq!(of(card("Vulkan", 0x10DE)).step(&scan(2000, 2000, 1000), 1, &o).zone, Zone::Fine);
    }

    #[test]
    fn integrated_graphics_holds_the_volume_twice() {
        let l = Limits { shared: true, card_total: Some(8 * G), ..limits(8, 16, 16384) };
        assert_eq!(l.budget_most().0, 7 * G);
        assert!(l.budget_most().1.contains("twice"));
        let r = l.step(&scan(2048, 2048, 1900), 1, &LoadOptions::default());
        assert!(r.need.memory > 2 * r.need.volume && r.zone.is_hard(), "{r:?}");
    }

    #[test]
    fn the_shown_volume_makes_room_when_there_is_a_preview() {
        let l = Limits { card_free: Some(2 * G), shown: (20 * G, 20 * G), recommended: LoadOptions { max_bytes: 30 * G, ..Default::default() }, ..limits(45, 256, 16384) };
        let s = scan(2000, 2000, 2000);
        assert_eq!(l.step(&s, 1, &LoadOptions::default()).zone, Zone::Fine);
        let z = l.step(&s, 1, &LoadOptions { preview: false, ..Default::default() }).zone;
        assert!(matches!(z, Zone::Soft(ref t) if t.starts_with("This needs 7.7 GB of card memory; 2.0 GB is free.")), "{z:?}");
    }

    #[test]
    fn the_zones_of_the_numbers() {
        let l = limits(8, 64, 2048);
        assert_eq!(l.budget(3 * G), Zone::Fine);
        assert!(matches!(l.budget(5 * G), Zone::Soft(_)));
        assert!(l.budget(8 * G).is_hard());
        assert!(l.max_dim(2049).is_hard() && l.max_dim(2048) == Zone::Fine && matches!(l.max_dim(500), Zone::Soft(_)));
        assert!(l.threads(8) == Zone::Fine && matches!(l.threads(9), Zone::Soft(_)) && l.threads(33).is_hard());
        assert!(l.preview(256) == Zone::Fine && matches!(l.preview(600), Zone::Soft(_)) && l.preview(1025).is_hard());
        // Values of another computer are held for the load, and not changed.
        let o = LoadOptions { max_dim: 16384, max_bytes: 100 * G, decimation: Decimation::Fixed(1), ..Default::default() };
        let h = l.hold(&o);
        assert_eq!((h.max_dim, h.max_bytes, h.decimation), (2048, l.budget_most().0, Decimation::Fixed(1)));
    }

    #[test]
    fn nothing_known_sets_no_limit() {
        let l = Limits::new(&System { threads: 4, ..Default::default() }, LoadOptions::default());
        assert_eq!(l.budget_most().0, 1024 * G);
        assert_eq!(l.side, 2048);
        assert_eq!(l.step(&scan(2000, 2000, 900), 1, &LoadOptions::default()).zone, Zone::Fine);
    }
}
