//! # rvox-system - what this computer has, and what that means for RVox
//!
//! Three parts, none of which draws or loads anything:
//!
//! * [`System`]: the processor, the memory, the graphics cards, the displays, the drives of the
//!   cache and of the temporary files, and the power supply. [`System::detect`] asks the system.
//!   A part that the system does not tell is `None` ("unknown"), never an error. The graphics
//!   cards come from the caller (`rvox-render`), because only that crate knows the graphics API.
//! * [`rules`]: ONE table that turns a [`System`] (and, when there are any, a few measured
//!   speeds) into recommended settings, each with its reason. The manual shows the same table.
//! * [`limits`]: how much memory a scan needs at each decimation step, and the soft and hard
//!   limits of the load options.
//!
//! [`fake`] replaces parts of the detected system by those of an environment variable, so that
//! tests and tours can show a small computer on a large one.

pub mod fake;
pub mod limits;
mod os;
pub mod rules;

use std::path::{Path, PathBuf};

/// One GiB in bytes.
pub const GIB: u64 = 1 << 30;

/// Bytes as GiB with the unit "GB", which RVox uses everywhere: one decimal below 100.
pub fn gb(bytes: u64) -> String {
    let g = bytes as f64 / GIB as f64;
    if g >= 99.95 { format!("{g:.0} GB") } else { format!("{g:.1} GB") }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CardKind {
    /// A card with its own memory.
    Discrete,
    /// Part of the processor; it uses the memory of the computer.
    Integrated,
    /// A card of a virtual machine.
    Virtual,
    /// The processor draws.
    Software,
    #[default]
    Other,
}

impl CardKind {
    pub fn words(self) -> &'static str {
        match self {
            CardKind::Discrete => "separate card",
            CardKind::Integrated => "integrated graphics",
            CardKind::Virtual => "virtual card",
            CardKind::Software => "software, no card",
            CardKind::Other => "unknown kind",
        }
    }
}

/// One graphics adapter as one graphics interface (Vulkan, DirectX 12) shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub name: String,
    pub kind: CardKind,
    /// "Vulkan" or "Dx12".
    pub backend: String,
    /// PCI numbers of the maker and of the model.
    pub vendor: u32,
    pub device: u32,
    /// The place on the PCI bus, to tell two cards of one model apart; can be empty.
    pub place: String,
    pub driver: String,
    /// Memory of the card itself.
    pub dedicated: Option<u64>,
    /// Memory of the computer that the card can use.
    pub shared: Option<u64>,
    /// What this program can still take of the memory that the card works in.
    pub free: Option<u64>,
    /// Longest side of a 3-D texture.
    pub side: u32,
    /// Largest buffer, and the largest part of it that a compute shader can see.
    pub buffer: u64,
    pub binding: u64,
    /// The card holds 16-bit scans as they are; else they become 8-bit ones on the card.
    pub sixteen_bit: bool,
    /// The card draws the window.
    pub window: bool,
    /// The card can do the features and the prediction.
    pub computes: bool,
}

impl Card {
    /// The memory that a volume can go to: that of the card, or the shared one of integrated
    /// graphics.
    pub fn memory(&self) -> Option<u64> {
        match self.kind {
            CardKind::Integrated | CardKind::Software => self.shared.or(self.dedicated),
            _ => self.dedicated,
        }
    }

    /// The largest volume that the graphics interface takes in one piece, whatever the memory of the
    /// card is. A volume is one 3-D texture. DirectX 12 refused one of 4 GB on a card with 45 GB, and
    /// took 3.94 GB; Vulkan took 41 GB on the same card (example `card_memory` of `rvox-render`).
    pub fn largest_piece(&self) -> Option<u64> {
        (self.backend == "Dx12").then_some(4 * GIB - GIB / 64)
    }

    /// The largest piece of memory that the driver promises. The driver of NVIDIA gives much more
    /// than it says; for the others that was never tried.
    pub fn promised_piece(&self) -> Option<u64> {
        const NVIDIA: u32 = 0x10DE;
        self.largest_piece().or((self.vendor != NVIDIA && self.buffer > 0).then_some(self.buffer))
    }

    /// The card has no memory of its own: a volume on it takes memory of the computer.
    pub fn uses_main_memory(&self) -> bool {
        matches!(self.kind, CardKind::Integrated | CardKind::Software)
    }
}

/// Version and date of a graphics driver as the system stores them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Driver {
    pub card: String,
    pub version: String,
    /// Year-month-day.
    pub date: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    /// Pictures per second.
    pub refresh: Option<u32>,
    /// 1.0 = 100 percent.
    pub scale: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DriveKind {
    /// No moving parts.
    SolidState,
    Rotating,
    Network,
    #[default]
    Unknown,
}

impl DriveKind {
    pub fn words(self) -> &'static str {
        match self {
            DriveKind::SolidState => "solid state",
            DriveKind::Rotating => "rotating",
            DriveKind::Network => "network",
            DriveKind::Unknown => "unknown kind",
        }
    }
    /// A drive on which many files at a time are slow.
    pub fn is_slow(self) -> bool {
        matches!(self, DriveKind::Rotating | DriveKind::Network)
    }
}

/// The drive that a folder is on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drive {
    pub kind: DriveKind,
    pub total: Option<u64>,
    pub free: Option<u64>,
    /// "C:" on Windows; empty when the system has no such names. Never a folder: folder names can
    /// hold the name of the user.
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Power {
    Mains,
    Battery,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct System {
    /// The name of the processor.
    pub processor: Option<String>,
    pub cores: Option<usize>,
    pub threads: usize,
    pub memory: Option<u64>,
    pub memory_free: Option<u64>,
    /// The cards that the program can use, that of the window first.
    pub cards: Vec<Card>,
    pub drivers: Vec<Driver>,
    pub displays: Vec<Display>,
    pub remote: bool,
    pub laptop: bool,
    pub power: Power,
    pub cache: Drive,
    pub temp: Drive,
    /// Parts of this value come from [`fake::ENV`].
    pub faked: bool,
}

/// The kind of computer, for a word in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Laptop,
    Desktop,
    Workstation,
}

impl Class {
    pub fn word(self) -> &'static str {
        match self {
            Class::Laptop => "Laptop",
            Class::Desktop => "Desktop",
            Class::Workstation => "Workstation",
        }
    }
}

impl System {
    /// Ask the system. Takes some milliseconds; reads no file of the user and writes none.
    /// `cards`: from the graphics layer. `cache`, `temp`: folders whose drives matter; they need
    /// not exist.
    pub fn detect(cards: Vec<Card>, cache: Option<&Path>, temp: &Path) -> System {
        let mut s = System {
            processor: os::processor(),
            cores: os::cores(),
            threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
            memory: None,
            memory_free: None,
            cards,
            drivers: os::drivers(),
            displays: os::displays(),
            remote: is_remote(),
            laptop: os::is_laptop(),
            power: os::power(),
            cache: cache.map(drive).unwrap_or_default(),
            temp: drive(temp),
            faked: false,
        };
        (s.memory, s.memory_free) = os::memory();
        fake::apply(&mut s);
        s
    }

    /// The card that draws the window.
    pub fn card(&self) -> Option<&Card> {
        self.cards.iter().find(|c| c.window).or(self.cards.first())
    }

    /// How many cards of the model of the window's card there are, as one interface shows them.
    pub fn same_cards(&self) -> usize {
        let Some(w) = self.card() else { return 0 };
        let mut places: Vec<&str> = Vec::new();
        for c in &self.cards {
            if (c.vendor, c.device, &c.name, &c.backend) == (w.vendor, w.device, &w.name, &w.backend) && !places.contains(&c.place.as_str()) {
                places.push(&c.place);
            }
        }
        places.len().max(1)
    }

    pub fn class(&self) -> Class {
        if self.laptop {
            return Class::Laptop;
        }
        let card = self.card().filter(|c| c.kind == CardKind::Discrete).and_then(|c| c.dedicated).unwrap_or(0);
        // Sizes in the shops are round numbers; the system reports a little less.
        if card >= 15 * GIB && self.memory.unwrap_or(0) >= 60 * GIB { Class::Workstation } else { Class::Desktop }
    }

    /// What the user must know about the graphics when it is not a separate card.
    pub fn graphics_note(&self) -> Option<(&'static str, &'static str)> {
        match self.card().map(|c| c.kind) {
            None | Some(CardKind::Software) => {
                Some(("Software rendering", "There is no graphics card that RVox can use. The 3D view, training and prediction are very slow. The slices work."))
            }
            Some(CardKind::Integrated) => {
                Some(("Integrated graphics", "The graphics is part of the processor. Turning a large volume and predicting a whole scan are slow, and the volume takes memory of the computer."))
            }
            _ => None,
        }
    }

    /// What the check was made for: when this text changes, the settings may not fit any more.
    /// Whole GB, so that small differences of the driver do not count. Nothing in it names the
    /// computer or a user.
    pub fn fingerprint(&self) -> String {
        let whole = |b: Option<u64>| b.map_or("?".to_string(), |b| ((b as f64 / GIB as f64).round() as u64).to_string());
        let card = self.card().map_or("no card".to_string(), |c| {
            // The shared memory follows the memory of the computer, and is no fact of the card.
            format!("{} x {} ({} GB)", self.same_cards(), c.name, whole(c.dedicated))
        });
        format!(
            "{card}; memory {} GB; {} threads; cache on {} ({})",
            whole(self.memory),
            self.threads,
            if self.cache.name.is_empty() { "?" } else { &self.cache.name },
            self.cache.kind.words()
        )
    }

    /// One line for each part, for the fold "Details", the run log and the diagnostics.
    pub fn lines(&self) -> Vec<(String, String)> {
        let unknown = || "unknown".to_string();
        let mut v = vec![(
            "Processor".to_string(),
            format!(
                "{}, {} cores, {} threads",
                self.processor.clone().unwrap_or_else(unknown),
                self.cores.map_or_else(unknown, |c| c.to_string()),
                self.threads
            ),
        )];
        v.push(("Memory".into(), format!("{}, {} free", self.memory.map_or_else(unknown, gb), self.memory_free.map_or_else(unknown, gb))));
        if self.cards.is_empty() {
            v.push(("Graphics".into(), "no adapter that RVox can use".into()));
        }
        for c in &self.cards {
            let size = |b: Option<u64>| b.map_or_else(unknown, gb);
            v.push((
                if c.window { "Graphics (window)".into() } else { "Graphics".into() },
                format!(
                    "{} ({}, {}): {} own memory, {} shared, {} free; sides up to {} voxels, buffers up to {}; {}; driver {}",
                    c.name,
                    c.kind.words(),
                    c.backend,
                    size(c.dedicated),
                    size(c.shared),
                    size(c.free),
                    c.side,
                    gb(c.buffer),
                    if c.computes { "can compute" } else { "cannot compute" },
                    if c.driver.is_empty() { "unknown" } else { &c.driver }
                ),
            ));
        }
        // Only those of the cards above: old and virtual adapters leave their drivers behind.
        for d in self.drivers.iter().filter(|d| self.cards.iter().any(|c| c.name == d.card)) {
            v.push(("Driver".into(), format!("{}: {}, {}", d.card, d.version, d.date.clone().unwrap_or_else(|| "date unknown".into()))));
        }
        if self.displays.is_empty() {
            v.push(("Display".into(), unknown()));
        }
        for d in &self.displays {
            v.push((
                "Display".into(),
                format!(
                    "{} x {} pixels, {}, scale {}",
                    d.width,
                    d.height,
                    d.refresh.map_or("refresh rate unknown".into(), |r| format!("{r} pictures per second")),
                    d.scale.map_or_else(unknown, |s| format!("{:.0} %", s * 100.0))
                ),
            ));
        }
        v.push(("Session".into(), if self.remote { "Remote Desktop".into() } else { "at the computer".into() }));
        for (name, d) in [("Drive of the cache", &self.cache), ("Drive of temporary files", &self.temp)] {
            let at = if d.name.is_empty() { String::new() } else { format!("{} ", d.name) };
            v.push((name.into(), format!("{at}{}, {} free of {}", d.kind.words(), d.free.map_or_else(unknown, gb), d.total.map_or_else(unknown, gb))));
        }
        let power = match self.power {
            Power::Mains => "mains",
            Power::Battery => "battery",
            Power::Unknown => "unknown",
        };
        v.push(("Power".into(), format!("{power}{}", if self.laptop { ", a laptop" } else { "" })));
        if self.faked {
            v.push(("Note".into(), format!("parts of this list come from {}", fake::ENV)));
        }
        v
    }
}

/// The drive of a folder, also when the folder is not there yet.
pub fn drive(folder: &Path) -> Drive {
    let mut at: PathBuf = folder.to_path_buf();
    while !at.exists() {
        match at.parent() {
            Some(p) if !p.as_os_str().is_empty() => at = p.to_path_buf(),
            _ => break,
        }
    }
    os::drive(&at)
}

/// True in a Remote Desktop session.
pub fn is_remote() -> bool {
    os::is_remote() || std::env::var("SESSIONNAME").is_ok_and(|s| s.to_uppercase().starts_with("RDP-"))
}

/// The power supply now. Cheap: the program asks again while it runs.
pub fn power() -> Power {
    fake::power().unwrap_or_else(os::power)
}

/// Total and free memory of the computer now, with the faked values of [`fake`].
pub fn memory() -> (Option<u64>, Option<u64>) {
    let mut s = System::default();
    (s.memory, s.memory_free) = os::memory();
    fake::apply(&mut s);
    (s.memory, s.memory_free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_never_fails_and_knows_the_basics() {
        let d = tempfile::tempdir().unwrap();
        let s = System::detect(Vec::new(), Some(&d.path().join("not/there/yet")), d.path());
        assert!(s.threads >= 1);
        assert!(!s.fingerprint().is_empty() && s.lines().len() >= 7);
        if cfg!(windows) {
            assert!(s.memory.is_some_and(|m| m > GIB) && s.memory_free.is_some());
            assert!(s.processor.as_deref().is_some_and(|p| !p.trim().is_empty()));
            assert!(s.cores.is_some_and(|c| (1..=4096).contains(&c)));
            assert!(s.cache.free.is_some() && s.cache.name.ends_with(':'), "{:?}", s.cache);
        }
    }

    #[test]
    fn no_line_names_the_user_or_the_computer() {
        let s = System::detect(Vec::new(), Some(&std::env::temp_dir()), &std::env::temp_dir());
        let text = s.lines().iter().map(|(a, b)| format!("{a} {b}")).collect::<Vec<_>>().join("\n").to_lowercase() + &s.fingerprint().to_lowercase();
        for var in ["USERNAME", "COMPUTERNAME", "USER", "HOSTNAME"] {
            if let Ok(name) = std::env::var(var)
                && name.len() > 3
            {
                assert!(!text.contains(&name.to_lowercase()), "{var} is in the text");
            }
        }
    }

    #[test]
    fn two_cards_of_one_model_are_two_and_two_names_of_one_card_are_one() {
        let c = |place: &str, backend: &str, window| Card { name: "A".into(), place: place.into(), backend: backend.into(), window, ..Default::default() };
        let s = System { cards: vec![c("1", "Vulkan", true), c("2", "Vulkan", false), c("", "Dx12", false)], ..Default::default() };
        assert_eq!(s.same_cards(), 2);
        let s = System { cards: vec![c("1", "Vulkan", true), c("1", "Vulkan", false)], ..Default::default() };
        assert_eq!(s.same_cards(), 1);
        assert_eq!(System::default().same_cards(), 0);
    }
}
