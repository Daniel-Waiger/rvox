//! The rules of the system check: from the parts of a computer to the recommended settings.
//!
//! [`RULES`] is the table in words. The manual shows the same table (chapter 7, "The rules"),
//! and a test compares the two. [`recommend`] is the table in code: one block for each row, in the
//! same order. Change a rule in all three places.

use crate::limits::{card_reserve, memory_reserve};
use crate::{CardKind, Class, GIB, Power, System, gb};
use rvox_core::{Decimation, Dims, LoadOptions, LoadQuality};
use serde::{Deserialize, Serialize};

/// A setting that the check offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Setting {
    Budget,
    MaxDim,
    Decimation,
    LoadQuality,
    Threads,
    Preview,
    Cache,
    CacheSize,
    RenderQuality,
    MovingQuality,
    Cards,
    Tiles,
    Colours,
    Frames,
}

/// One row of the table.
pub struct Rule {
    pub setting: Setting,
    pub name: &'static str,
    /// What decides.
    pub inputs: &'static str,
    pub rule: &'static str,
    /// "measured" on the computer of the developers, or "reasoned" from the needs of the code.
    pub basis: &'static str,
}

const fn r(setting: Setting, name: &'static str, inputs: &'static str, rule: &'static str, basis: &'static str) -> Rule {
    Rule { setting, name, inputs, rule, basis }
}

/// The rules in words.
pub const RULES: [Rule; 14] = [
    r(
        Setting::Budget,
        "Memory budget",
        "Card memory, memory",
        "The smaller of two sizes. Card: its memory less 5 % and 1 GB, and of that 8/9 (the rest is for the colours in 3D). Memory: half of it without a reserve of 10 % (2 to 16 GB), because two volumes can be open for a moment. Integrated graphics: a third. DirectX 12: less than 4 GB. A card that is not from NVIDIA: the largest piece that its driver promises.",
        "measured with 45 GB, reasoned for less",
    ),
    r(Setting::MaxDim, "Max dimension", "Card", "The longest side that the card can hold.", "from the card"),
    r(Setting::Decimation, "Decimation", "None", "Auto: the finest step inside the memory budget and the max dimension.", "from the program"),
    r(
        Setting::LoadQuality,
        "Loading quality",
        "Threads, drive of the cache",
        "Best with 12 threads or more and a cache on a solid-state drive. Else Fast.",
        "reasoned",
    ),
    r(Setting::Threads, "Threads", "Threads", "Auto: all threads, 12 at most. More were not faster.", "measured"),
    r(
        Setting::Preview,
        "Preview size",
        "Threads, kind of graphics",
        "256 voxels with 16 threads or more and a separate card, 128 with 4 threads or less, else 192.",
        "reasoned",
    ),
    r(
        Setting::Cache,
        "Cache",
        "Drive of the cache, free space",
        "On. Off on a network drive, below 40 GB of free space, or when the drive writes less than 30 MB/s.",
        "reasoned",
    ),
    r(Setting::CacheSize, "Cache size", "Free space", "A quarter of the free space and the present cache together, 10 GB to 500 GB, and never less than the present cache.", "reasoned"),
    r(
        Setting::RenderQuality,
        "Render quality",
        "Measured picture time",
        "2 when a picture of a large volume takes 100 ms or less with it, else 1, else 0.5. Not measured: 1, and 0.5 without a separate card.",
        "measured with one card, reasoned for others",
    ),
    r(
        Setting::MovingQuality,
        "Quality while moving",
        "Measured picture time",
        "1 when a picture takes 33 ms or less with it, else 0.5, else 0.25. Not measured: 0.5, and 0.25 without a separate card.",
        "measured with one card, reasoned for others",
    ),
    r(Setting::Cards, "Cards for predictions", "Cards of one model, power", "All cards of the model of the window's card. One card on battery.", "measured with two cards"),
    r(
        Setting::Tiles,
        "Tiles at a time",
        "Kind of graphics, card memory",
        "3 with a separate card of 8 GB or more, 2 with less or with integrated graphics, 1 without a card.",
        "3 measured, 2 and 1 reasoned",
    ),
    r(Setting::Colours, "Colours in 3D", "Kind of graphics, card memory", "As fine as the card takes. At most half resolution below 6 GB and with integrated graphics.", "reasoned"),
    r(
        Setting::Frames,
        "Pictures of the window",
        "Test of the window, power, kind of graphics",
        "Do not wait for the screen, when the test worked and made a wait for the card at least twice as short, the computer is on mains power and the card is not software. Else wait.",
        "measured in Remote Desktop with one card",
    ),
];

pub fn rule(s: Setting) -> &'static Rule {
    RULES.iter().find(|r| r.setting == s).unwrap_or(&RULES[0])
}

/// Speeds that the check measured; `None` = not measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Speeds {
    /// A volume to the card, MB per second.
    pub upload: Option<f64>,
    /// One picture of [`REF_SIDE`]^3 voxels in 1280 x 720 pixels with quality 1, milliseconds.
    pub picture_ms: Option<f64>,
    /// Features and prediction, million voxels per second, one card.
    pub predict: Option<f64>,
    /// The drive of the cache, MB per second.
    pub write: Option<f64>,
    pub read: Option<f64>,
    /// One wait for the card while the window draws, milliseconds: with waiting for the screen,
    /// and without.
    pub wait_ms: Option<f64>,
    pub wait_fast_ms: Option<f64>,
    /// Pictures per second of the window without waiting for the screen, held by the program.
    pub fast_rate: Option<f64>,
    /// The window works without waiting for the screen. `None`: not tried.
    pub fast_works: Option<bool>,
}

/// Side of the volume for the picture time.
pub const REF_SIDE: u32 = 256;

/// The settings that the check looks at and changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    /// The region of interest in it is not touched.
    pub load: LoadOptions,
    pub cache_limit: u64,
    pub render_quality: f32,
    pub moving_quality: f32,
    /// All cards of the same model do a prediction of a whole scan.
    pub all_cards: bool,
    pub tiles: u32,
    /// The colours in 3D have 1 voxel for at least this many on each axis.
    pub colours: u32,
    /// Wait for the refresh of the screen after each picture of the window.
    pub wait_for_screen: bool,
}

impl Default for Choices {
    /// The settings of RVox 0.4.0 without a check.
    fn default() -> Self {
        Choices {
            load: LoadOptions::default(),
            cache_limit: 50 * GIB,
            render_quality: 1.0,
            moving_quality: 0.5,
            all_cards: true,
            tiles: 3,
            colours: 1,
            wait_for_screen: true,
        }
    }
}

impl Choices {
    /// The value of a setting in words.
    pub fn show(&self, s: Setting) -> String {
        let l = &self.load;
        match s {
            Setting::Budget => gb(l.max_bytes),
            Setting::MaxDim => format!("{} voxels", l.max_dim),
            Setting::Decimation => match l.decimation {
                Decimation::Auto => "Auto".into(),
                Decimation::Fixed(n) => format!("always 1/{n}"),
            },
            Setting::LoadQuality => match l.quality {
                LoadQuality::Fast => "Fast".into(),
                LoadQuality::Best => "Best".into(),
            },
            Setting::Threads => if l.threads == 0 { "Auto".into() } else { l.threads.to_string() },
            Setting::Preview => if l.preview { format!("{} voxels", l.preview_max_dim) } else { "Off".into() },
            Setting::Cache => if l.use_cache { "On".into() } else { "Off".into() },
            Setting::CacheSize => gb(self.cache_limit),
            Setting::RenderQuality => format!("{:.2}", self.render_quality).trim_end_matches('0').trim_end_matches('.').to_string(),
            Setting::MovingQuality => format!("{:.2}", self.moving_quality).trim_end_matches('0').trim_end_matches('.').to_string(),
            Setting::Cards => if self.all_cards { "All of one model".into() } else { "One".into() },
            Setting::Tiles => self.tiles.to_string(),
            Setting::Colours => if self.colours <= 1 { "As fine as possible".into() } else { format!("1/{} at most", self.colours) },
            Setting::Frames => if self.wait_for_screen { "Wait for the screen".into() } else { "Do not wait".into() },
        }
    }

    /// Take the value of one setting from `from`.
    pub fn take(&mut self, s: Setting, from: &Choices) {
        let (l, f) = (&mut self.load, &from.load);
        match s {
            Setting::Budget => l.max_bytes = f.max_bytes,
            Setting::MaxDim => l.max_dim = f.max_dim,
            Setting::Decimation => l.decimation = f.decimation,
            Setting::LoadQuality => l.quality = f.quality,
            Setting::Threads => l.threads = f.threads,
            Setting::Preview => (l.preview, l.preview_max_dim) = (f.preview, f.preview_max_dim),
            Setting::Cache => l.use_cache = f.use_cache,
            Setting::CacheSize => self.cache_limit = from.cache_limit,
            Setting::RenderQuality => self.render_quality = from.render_quality,
            Setting::MovingQuality => self.moving_quality = from.moving_quality,
            Setting::Cards => self.all_cards = from.all_cards,
            Setting::Tiles => self.tiles = from.tiles,
            Setting::Colours => self.colours = from.colours,
            Setting::Frames => self.wait_for_screen = from.wait_for_screen,
        }
    }

    pub fn same(&self, s: Setting, other: &Choices) -> bool {
        let mut c = self.clone();
        c.take(s, other);
        c == *self
    }
}

/// One offered setting with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advice {
    pub setting: Setting,
    pub reason: String,
    /// The reason is a warning.
    pub warn: bool,
}

/// What the check offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub choices: Choices,
    /// In the order of [`RULES`].
    pub advice: Vec<Advice>,
}

/// The largest volume that a card of `total` bytes should get.
fn card_share(total: u64) -> u64 {
    (total - total / 20).saturating_sub(GIB) / 9 * 8
}

/// Whole GB from 10 GB on, else steps of a tenth.
fn round_down(bytes: u64) -> u64 {
    let step = if bytes >= 10 * GIB { GIB } else { GIB / 10 };
    (bytes / step * step).max(GIB / 10)
}

/// The side of a cube of `bytes` voxels of 1 byte.
pub fn cube(bytes: u64) -> u32 {
    (bytes as f64).cbrt() as u32
}

/// The table in code. `cache_used`: bytes that are in the cache now.
pub fn recommend(s: &System, speeds: &Speeds, cache_used: u64) -> Offer {
    let mut c = Choices::default();
    let mut advice = Vec::new();
    let mut say = |setting, reason: String, warn| advice.push(Advice { setting, reason, warn });
    let card = s.card();
    let separate = card.is_some_and(|c| matches!(c.kind, CardKind::Discrete | CardKind::Virtual | CardKind::Other));
    let software = card.is_none_or(|c| c.kind == CardKind::Software);
    let shared = card.is_some_and(|c| c.uses_main_memory());
    let card_memory = card.and_then(|c| c.memory());

    // Memory budget
    let by_card = card_memory.map(card_share);
    let by_memory = s.memory.map(|m| m.saturating_sub(memory_reserve(m)) / if shared { 3 } else { 2 });
    match (by_card, by_memory) {
        (None, None) => say(Setting::Budget, "The memory of this computer is not known: the usual value.".into(), false),
        (a, b) => {
            let piece = card.and_then(|c| c.promised_piece());
            let whole = a.unwrap_or(u64::MAX).min(b.unwrap_or(u64::MAX));
            let most = whole.min(piece.unwrap_or(u64::MAX));
            c.load.max_bytes = round_down(most);
            let side = cube(c.load.max_bytes) / 10 * 10;
            let who = if most < whole {
                "The driver takes no larger volume in one piece".to_string()
            } else if a.is_some_and(|a| a <= b.unwrap_or(u64::MAX)) && !shared {
                format!("The card has {}", gb(card_memory.unwrap_or(0)))
            } else {
                format!("The computer has {} of memory{}", gb(s.memory.unwrap_or(0)), if shared { ", shared with the graphics" } else { "" })
            };
            say(Setting::Budget, format!("{who}: about {side} voxels on each side in 8 bit."), false);
        }
    }

    // Max dimension
    match card {
        Some(k) if k.side >= 64 => {
            c.load.max_dim = k.side;
            say(Setting::MaxDim, "The longest side that the card can hold.".into(), false);
        }
        _ => say(Setting::MaxDim, "The limit of the card is not known: the usual value.".into(), false),
    }

    // Decimation
    c.load.decimation = Decimation::Auto;
    say(Setting::Decimation, "The finest step that fits, for each scan.".into(), false);

    // Loading quality
    let fast_cache = s.cache.kind == crate::DriveKind::SolidState;
    c.load.quality = if s.threads >= 12 && fast_cache { LoadQuality::Best } else { LoadQuality::Fast };
    say(
        Setting::LoadQuality,
        match c.load.quality {
            LoadQuality::Best => format!("A scan that is made smaller uses all its files. {} threads read them, once; then the cache has the result.", s.threads),
            LoadQuality::Fast if s.threads < 12 => format!("With {} threads, reading all files of a scan takes long.", s.threads),
            LoadQuality::Fast => "The cache is not on a solid-state drive, so a long load comes again.".into(),
        },
        false,
    );

    // Threads
    c.load.threads = 0;
    say(Setting::Threads, format!("Uses {} of {} threads for reading.", s.threads.min(12), s.threads), false);

    // Preview
    c.load.preview = true;
    c.load.preview_max_dim = if s.threads <= 4 {
        128
    } else if s.threads >= 16 && separate {
        256
    } else {
        192
    };
    say(Setting::Preview, format!("Reads up to {} files first, so you see the scan at once.", c.load.preview_max_dim), false);

    // Cache
    let room = s.cache.free.map(|f| f + cache_used);
    let slow = speeds.write.is_some_and(|w| w < 30.0);
    let little = room.is_some_and(|r| r < 40 * GIB);
    c.load.use_cache = !(s.cache.kind == crate::DriveKind::Network || slow || little);
    let at = if s.cache.name.is_empty() { String::new() } else { format!(" {}", s.cache.name) };
    let (text, warn) = if s.cache.kind == crate::DriveKind::Network {
        (format!("The cache folder is on the network drive{at}: reading the slices again is as fast."), true)
    } else if little {
        (format!("The drive{at} is nearly full: {} free.", gb(s.cache.free.unwrap_or(0))), true)
    } else if slow {
        (format!("The drive{at} writes only {:.0} MB/s.", speeds.write.unwrap_or(0.0)), true)
    } else if s.cache.kind == crate::DriveKind::Rotating {
        (format!("The second load is faster. But the drive{at} is a rotating one: a solid-state drive would be better."), true)
    } else {
        (format!("The second load of a scan is much faster. The drive{at} is of the kind \"{}\".", s.cache.kind.words()), false)
    };
    say(Setting::Cache, text, warn);

    // Cache size
    if let Some(r) = room {
        c.cache_limit = (r / 4 / (10 * GIB) * (10 * GIB)).clamp(10 * GIB, 500 * GIB).max(cache_used.next_multiple_of(10 * GIB));
        say(Setting::CacheSize, format!("A quarter of the {} that are free or in the cache now.", gb(r)), false);
    } else {
        say(Setting::CacheSize, "The free space is not known: the usual value.".into(), false);
    }

    // Render quality, and quality while moving. The time of a picture grows with the square of the
    // side: a longer way through the volume, and neighbours that lie further apart in the memory of
    // the card. (Measured: 0.68 ms for 256 voxels, 2.0 for 512, 10.4 for 1024.) While moving, a
    // large window has 0.36 of the pixels.
    let side = cube(c.load.max_bytes).min(2000);
    match speeds.picture_ms {
        Some(ms) => {
            let large = ms * (f64::from(side) / f64::from(REF_SIDE)).powi(2);
            c.render_quality = [2.0, 1.0].into_iter().find(|q| large * f64::from(*q) <= 100.0).unwrap_or(0.5);
            let time = |q: f32, part: f64| format!("About {:.0} ms for a picture of {side} voxels on each side.", (large * f64::from(q) * part).max(1.0));
            say(Setting::RenderQuality, time(c.render_quality, 1.0), false);
            c.moving_quality = [1.0, 0.5].into_iter().find(|q| large * f64::from(*q) * 0.36 <= 33.0).unwrap_or(0.25);
            say(Setting::MovingQuality, time(c.moving_quality, 0.36), false);
        }
        None => {
            (c.render_quality, c.moving_quality) = if separate { (1.0, 0.5) } else { (0.5, 0.25) };
            let why = if separate { "The usual value; the speed was not measured." } else { "There is no separate card; the speed was not measured." };
            say(Setting::RenderQuality, why.into(), false);
            say(Setting::MovingQuality, why.into(), false);
        }
    }

    // Cards for predictions
    let cards = s.same_cards();
    c.all_cards = !(cards > 1 && s.power == Power::Battery);
    say(
        Setting::Cards,
        match cards {
            0 => "There is no card: the processor predicts.".into(),
            1 => "There is one card.".into(),
            n if c.all_cards => format!("{n} equal cards share a prediction of a whole scan."),
            _ => "On battery, one card is enough.".into(),
        },
        false,
    );

    // Tiles at a time
    c.tiles = if software {
        1
    } else if separate && card_memory.is_none_or(|m| m >= 15 * GIB / 2) {
        3
    } else {
        2
    };
    say(
        Setting::Tiles,
        match c.tiles {
            1 => "Without a card, more would only make the window wait.",
            2 => "Leaves room for the window on a small card.",
            _ => "Keeps the card busy; one tile takes about 0.1 GB.",
        }
        .into(),
        false,
    );

    // Colours in 3D
    c.colours = if separate && card_memory.is_none_or(|m| m >= 11 * GIB / 2) { 1 } else { 2 };
    say(Setting::Colours, if c.colours == 1 { "RVox makes them coarser by itself when the card is full." } else { "At full resolution they take as much memory as the volume." }.into(), false);

    // Pictures of the window
    let mains = s.power == Power::Mains || s.power == Power::Unknown && !s.laptop;
    // Without a clear gain (DirectX 12 here: 1.6 and 1.0 ms) the safe way stays.
    let gain = match (speeds.wait_ms, speeds.wait_fast_ms) {
        (Some(a), Some(b)) => a >= 2.0 * b,
        _ => false,
    };
    c.wait_for_screen = !(speeds.fast_works == Some(true) && gain && mains && !software);
    say(
        Setting::Frames,
        if !c.wait_for_screen {
            match (speeds.wait_ms, speeds.wait_fast_ms) {
                (Some(a), Some(b)) => format!("A wait for the card takes {b:.1} ms in place of {a:.0} ms. RVox limits the pictures itself."),
                _ => "Training and slice colours wait less. RVox limits the pictures itself.".into(),
            }
        } else if software {
            "The faster way needs a graphics card.".into()
        } else if !mains {
            "On battery: fewer pictures save power.".into()
        } else if speeds.fast_works == Some(false) {
            "The faster way does not work with this card or driver.".into()
        } else if let (Some(a), Some(b)) = (speeds.wait_ms, speeds.wait_fast_ms) {
            format!("The faster way brings little here: a wait takes {b:.1} ms in place of {a:.1} ms.")
        } else {
            "The safe way; the faster one was not tested.".into()
        },
        false,
    );
    Offer { choices: c, advice }
}

/// One line of "What decides speed and quality".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Factor {
    pub part: &'static str,
    pub decides: &'static str,
    /// The setting to change.
    pub setting: &'static str,
    /// What more of it would bring on this computer.
    pub upgrade: String,
}

/// The card memory at which `bytes` of a volume are inside the recommendation.
fn card_for(bytes: u64) -> u64 {
    let need = (bytes / 8 * 9 + GIB) as f64 / 0.95;
    // Cards are sold with these sizes.
    [4u64, 6, 8, 12, 16, 24, 32, 48, 64, 80, 96].into_iter().map(|g| g * GIB).find(|g| *g as f64 >= need).unwrap_or(need as u64)
}

/// The short explanation below the offer. `scan`: the volume of the scan that is open, at full
/// resolution, in bytes, and the step it was loaded with.
pub fn factors(s: &System, speeds: &Speeds, offer: &Offer, scan: Option<(Dims, u64, u32)>) -> Vec<Factor> {
    let budget = offer.choices.load.max_bytes;
    let shared = s.card().is_some_and(|c| c.uses_main_memory());
    let card = s.card().and_then(|c| c.memory());
    let by_card = card.map(card_share);
    let by_memory = s.memory.map(|m| m.saturating_sub(memory_reserve(m)) / if shared { 3 } else { 2 });
    // The other part can be the smaller one: then more card memory brings nothing.
    let card_decides = !shared && by_card.is_some_and(|c| by_memory.is_none_or(|m| c <= m));
    let full = scan.filter(|(_, bytes, step)| *step > 1 && *bytes > budget);
    let mut v = Vec::new();
    let memory_text = if shared {
        "The graphics uses the memory of the computer: a separate card with 8 GB or more brings the most.".to_string()
    } else if !card_decides && by_card.is_some() {
        "Here the memory of the computer is the smaller limit, not the card.".to_string()
    } else if let Some((_, bytes, _)) = full {
        format!("With a card of {} the open scan ({}) loads at full resolution.", gb(card_for(bytes)), gb(bytes))
    } else if let Some(c) = card {
        let twice = card_share(c * 2).min(by_memory.unwrap_or(u64::MAX));
        format!("Now up to {} voxels on each side; {} with twice the card memory.", cube(budget) / 10 * 10, cube(twice) / 10 * 10)
    } else {
        "A card with more memory shows larger scans at full resolution.".to_string()
    };
    v.push(Factor { part: "Graphics card memory", decides: "how large a scan loads at full resolution", setting: "Memory budget", upgrade: memory_text });
    v.push(Factor {
        part: "Graphics card speed",
        decides: "turning the volume, training, prediction",
        setting: "Render quality",
        upgrade: match speeds.predict {
            Some(p) => {
                let secs = 1e3 / p / if offer.choices.all_cards { s.same_cards().max(1) as f64 } else { 1.0 };
                let time = if secs < 90.0 { format!("{:.0} s", secs.max(1.0)) } else { format!("{:.0} min", secs / 60.0) };
                let more = if s.same_cards() > 1 { "Each more equal card shortens it." } else { "A second equal card halves it." };
                format!("Now about {time} for a prediction of 1000 x 1000 x 1000 voxels. {more}")
            }
            None => "A second card of the same model halves the time of a prediction.".into(),
        },
    });
    let memory_upgrade = if !card_decides && by_memory.is_some() {
        match full {
            Some((_, bytes, _)) if !shared && by_card.is_some_and(|c| c >= bytes) => format!("With {} of memory the open scan loads at full resolution.", gb((bytes * 2 / 9 * 10).div_ceil(16 * GIB) * 16 * GIB)),
            _ => format!("Now it sets the budget ({}). More memory raises it.", gb(budget)),
        }
    } else {
        "Enough for the budget of the card.".into()
    };
    v.push(Factor { part: "Memory", decides: "loading, masks, counting", setting: "Memory budget", upgrade: memory_upgrade });
    v.push(Factor {
        part: "Processor threads",
        decides: "reading files, training",
        setting: "Threads",
        upgrade: if s.threads >= 12 { "Loading uses 12 at most: more bring nothing for it.".into() } else { format!("Now {}. Loading becomes faster up to 12.", s.threads) },
    });
    v.push(Factor {
        part: "Drive",
        decides: "loading time, the cache",
        setting: "Cache",
        upgrade: match (s.cache.kind, speeds.read) {
            (crate::DriveKind::SolidState, Some(r)) => format!("The cache reads {r:.0} MB/s. Keep the scans on a drive like it."),
            (crate::DriveKind::SolidState, None) => "The cache is on a solid-state drive. Keep the scans on one too.".into(),
            (_, Some(r)) => format!("The cache reads {r:.0} MB/s. A solid-state drive is often several times faster."),
            _ => "A solid-state drive for the scans and the cache makes loads faster.".into(),
        },
    });
    v
}

/// The class with the note about the graphics, for a heading.
pub fn heading(s: &System) -> String {
    let class: Class = s.class();
    match s.graphics_note() {
        Some((word, _)) => format!("{} · {word}", class.word()),
        None => class.word().to_string(),
    }
}

/// Whether the reserve of a card leaves room for the recommended budget: used by a test of the
/// limits, which must not refuse what the rules recommend.
pub fn fits_hard_limit(card: u64) -> bool {
    card_share(card) <= card.saturating_sub(card_reserve(card))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::{Limits, Scan, Zone};
    use crate::{Card, Drive, DriveKind};
    use rvox_core::VoxelType;

    fn computer(kind: CardKind, card: u64, memory: u64, threads: usize) -> System {
        System {
            threads,
            memory: Some(memory * GIB),
            memory_free: Some(memory * GIB / 10 * 6),
            cards: vec![Card {
                name: "Card".into(),
                backend: "Vulkan".into(),
                vendor: 0x10DE,
                kind,
                dedicated: Some(card * GIB),
                shared: Some(memory * GIB / 2),
                free: Some(card * GIB / 10 * 9),
                side: 16384,
                window: true,
                computes: true,
                sixteen_bit: true,
                ..Default::default()
            }],
            power: Power::Mains,
            cache: Drive { kind: DriveKind::SolidState, total: Some(1000 * GIB), free: Some(400 * GIB), name: "C:".into() },
            ..Default::default()
        }
    }

    const FAST: Speeds = Speeds { upload: Some(5000.0), picture_ms: Some(0.6), predict: Some(300.0), write: Some(900.0), read: Some(2000.0), wait_ms: Some(80.0), wait_fast_ms: Some(0.3), fast_rate: Some(60.0), fast_works: Some(true) };

    #[test]
    fn a_workstation() {
        let mut s = computer(CardKind::Discrete, 45, 1024, 40);
        let second = Card { window: false, place: "2".into(), ..s.cards[0].clone() };
        s.cards.push(second);
        let o = recommend(&s, &FAST, 30 * GIB);
        assert_eq!(s.class(), Class::Workstation);
        assert_eq!(o.choices.load.max_bytes, 37 * GIB);
        assert_eq!((o.choices.load.max_dim, o.choices.load.quality, o.choices.load.preview_max_dim), (16384, LoadQuality::Best, 256));
        assert_eq!((o.choices.cache_limit, o.choices.tiles, o.choices.colours, o.choices.all_cards), (100 * GIB, 3, 1, true));
        assert!(!o.choices.wait_for_screen);
        assert_eq!((o.choices.render_quality, o.choices.moving_quality), (2.0, 1.0));
        // The scan that loaded at 1/3 with the fixed values of before.
        let d = Dims::new(3712, 3712, 2511);
        assert_eq!(o.choices.load.resolve_step(d, 1), 1);
        assert_eq!(LoadOptions::default().resolve_step(d, 1), 3);
    }

    #[test]
    fn a_driver_that_takes_no_large_piece() {
        let mut s = computer(CardKind::Discrete, 45, 1024, 40);
        s.cards[0].backend = "Dx12".into();
        let o = recommend(&s, &FAST, 0);
        assert_eq!(gb(o.choices.load.max_bytes), "3.9 GB");
        assert!(o.advice[0].reason.contains("one piece"));
        s.cards[0] = Card { backend: "Vulkan".into(), vendor: 0x1002, buffer: 2 * GIB, ..s.cards[0].clone() };
        assert_eq!(gb(recommend(&s, &FAST, 0).choices.load.max_bytes), "2.0 GB");
    }

    #[test]
    fn a_laptop_on_battery() {
        let s = System { laptop: true, power: Power::Battery, ..computer(CardKind::Discrete, 6, 16, 8) };
        let o = recommend(&s, &FAST, 0);
        assert_eq!(s.class(), Class::Laptop);
        // Card: (6 x 0.95 - 1) x 8/9 = 4.18 GB; memory: (16 - 2) / 2 = 7 GB.
        assert_eq!(gb(o.choices.load.max_bytes), "4.1 GB");
        assert_eq!((o.choices.load.quality, o.choices.load.preview_max_dim, o.choices.tiles), (LoadQuality::Fast, 192, 2));
        assert!(o.choices.wait_for_screen, "no faster pictures on battery");
        let mains = System { power: Power::Mains, ..s };
        assert!(!recommend(&mains, &FAST, 0).choices.wait_for_screen);
        let no_gain = recommend(&mains, &Speeds { wait_ms: Some(1.6), wait_fast_ms: Some(1.0), ..FAST }, 0);
        assert!(no_gain.choices.wait_for_screen && no_gain.advice.iter().any(|a| a.reason.contains("brings little")));
    }

    #[test]
    fn integrated_graphics_and_software() {
        let s = computer(CardKind::Integrated, 0, 16, 8);
        let o = recommend(&s, &Speeds::default(), 0);
        // Memory of the computer: (16 - 2) / 3; the shared 8 GB of the graphics: 5.8 GB.
        assert_eq!(gb(o.choices.load.max_bytes), "4.6 GB");
        assert_eq!((o.choices.tiles, o.choices.colours, o.choices.render_quality), (2, 2, 0.5));
        assert!(o.choices.wait_for_screen && heading(&s).contains("Integrated graphics"));
        let s = computer(CardKind::Software, 0, 8, 4);
        let o = recommend(&s, &FAST, 0);
        assert!(o.choices.wait_for_screen && o.choices.tiles == 1 && o.choices.load.preview_max_dim == 128);
        assert!(s.graphics_note().is_some_and(|(_, t)| t.contains("very slow")));
    }

    #[test]
    fn nothing_known_gives_the_values_of_before() {
        let o = recommend(&System { threads: 8, ..Default::default() }, &Speeds::default(), 0);
        assert_eq!(o.choices.load, LoadOptions::default());
        assert_eq!(o.choices.cache_limit, Choices::default().cache_limit);
        assert!(o.choices.wait_for_screen);
    }

    #[test]
    fn the_cache_and_its_drive() {
        let mut s = computer(CardKind::Discrete, 8, 32, 16);
        s.cache.free = Some(20 * GIB);
        let o = recommend(&s, &FAST, 5 * GIB);
        assert!(!o.choices.load.use_cache && o.advice.iter().any(|a| a.setting == Setting::Cache && a.warn && a.reason.contains("nearly full")));
        // A cache that fills the drive itself is not a full drive.
        assert!(recommend(&s, &FAST, 50 * GIB).choices.load.use_cache);
        s.cache = Drive { kind: DriveKind::Rotating, free: Some(500 * GIB), ..s.cache };
        let o = recommend(&s, &FAST, 0);
        assert!(o.choices.load.use_cache && o.choices.load.quality == LoadQuality::Fast);
        assert!(o.advice.iter().any(|a| a.setting == Setting::Cache && a.warn));
        s.cache.kind = DriveKind::Network;
        assert!(!recommend(&s, &FAST, 0).choices.load.use_cache);
    }

    #[test]
    fn the_rules_never_recommend_what_the_limits_refuse() {
        for card in [1, 2, 3, 4, 6, 8, 10, 12, 16, 24, 32, 45, 48, 80] {
            for memory in [4, 8, 16, 32, 64, 128, 1024] {
                for kind in [CardKind::Discrete, CardKind::Integrated] {
                    let s = computer(kind, card, memory, 8);
                    let o = recommend(&s, &FAST, 0);
                    let l = Limits::new(&s, o.choices.load.clone());
                    assert_eq!(l.budget(o.choices.load.max_bytes), Zone::Fine, "{kind:?} {card} GB, {memory} GB");
                    assert!(fits_hard_limit(card * GIB));
                    // A cube of that size passes the hard limit too.
                    let side = cube(o.choices.load.max_bytes);
                    let scan = Scan { dims: Dims::new(side, side, side), voxel: VoxelType::U8, one_file: false };
                    let row = l.step(&scan, 1, &o.choices.load);
                    assert!(!row.zone.is_hard(), "{kind:?} {card} GB, {memory} GB: {row:?}");
                }
            }
        }
    }

    #[test]
    fn each_rule_has_one_advice_in_the_same_order() {
        let o = recommend(&computer(CardKind::Discrete, 8, 32, 16), &FAST, 0);
        let rules: Vec<Setting> = RULES.iter().map(|r| r.setting).collect();
        assert_eq!(o.advice.iter().map(|a| a.setting).collect::<Vec<_>>(), rules);
        for a in &o.advice {
            assert!(!a.reason.is_empty() && a.reason.ends_with('.'), "{a:?}");
        }
        // One value at a time.
        let mut now = Choices::default();
        for s in rules {
            now.take(s, &o.choices);
            assert!(now.same(s, &o.choices));
            assert!(!now.show(s).is_empty());
        }
        assert_eq!(now, o.choices);
    }

    #[test]
    fn upgrades_are_computed_for_the_open_scan() {
        let s = computer(CardKind::Discrete, 8, 64, 16);
        let o = recommend(&s, &FAST, 0);
        let d = Dims::new(2400, 2400, 2000);
        let f = factors(&s, &FAST, &o, Some((d, d.voxels() as u64, 2)));
        assert_eq!(f.len(), 5);
        assert_eq!(f[0].upgrade, "With a card of 16.0 GB the open scan (10.7 GB) loads at full resolution.");
        // It does at that size.
        assert!(card_share(16 * GIB) >= d.voxels() as u64);
        assert!(f[1].upgrade.contains("3 s"), "{}", f[1].upgrade);
        let f = factors(&s, &FAST, &o, None);
        assert!(f[0].upgrade.contains("twice the card memory"), "{}", f[0].upgrade);
    }

    /// The manual shows this table: chapter 7, "The rules".
    #[test]
    fn the_manual_has_the_same_table() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/manual/07-menus-and-tools.md");
        let text = std::fs::read_to_string(file).unwrap();
        for r in &RULES {
            let row = format!("| **{}** | {} | {} | {} |", r.name, r.inputs, r.rule, r.basis);
            assert!(text.contains(&row), "the manual has no row\n{row}");
        }
    }
}
