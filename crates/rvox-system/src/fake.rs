//! Another computer for tests and tours: [`ENV`] replaces parts of what was detected.
//!
//! The value is a list of `name=value`, separated by spaces or commas:
//!
//! | Name | Value |
//! |---|---|
//! | `card` | memory of the graphics card in GB |
//! | `card-free` | free memory of the graphics card in GB (else 90 percent of `card`) |
//! | `cards` | how many cards of the model there are |
//! | `graphics` | `discrete`, `integrated`, `software` or `none` |
//! | `side` | longest side of a 3-D texture |
//! | `memory`, `memory-free` | memory of the computer in GB (free: else 60 percent) |
//! | `threads` | threads of the processor |
//! | `cores` | its cores |
//! | `drive` | `solid`, `rotating`, `network` or `unknown` |
//! | `disk-free` | free space of the drive of the cache in GB |
//! | `power` | `mains` or `battery` |
//! | `laptop` | `yes` or `no` |
//! | `speed` | the measured speeds are this many times slower (`rules::Speeds`) |
//!
//! Only the numbers are faked: the program still runs on the real card.

use crate::{Card, CardKind, DriveKind, GIB, Power, System};

/// The environment variable.
pub const ENV: &str = "RVOX_FAKE_SYSTEM";

fn entries(text: &str) -> Vec<(String, String)> {
    text.split([' ', ',', ';']).filter_map(|w| w.split_once('=')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_ascii_lowercase())).collect()
}

fn asked() -> Option<String> {
    std::env::var(ENV).ok().filter(|t| !t.trim().is_empty())
}

pub(crate) fn power() -> Option<Power> {
    let mut s = System::default();
    apply_text(&mut s, &asked()?);
    (s.power != Power::Unknown).then_some(s.power)
}

/// How many times slower the measured speeds are.
pub fn slower() -> f64 {
    asked().and_then(|t| entries(&t).iter().find(|(k, _)| k == "speed").and_then(|(_, v)| v.parse::<f64>().ok())).filter(|v| *v > 0.0).unwrap_or(1.0)
}

pub(crate) fn apply(s: &mut System) {
    if let Some(text) = asked() {
        apply_text(s, &text);
    }
}

pub(crate) fn apply_text(s: &mut System, text: &str) {
    let list = entries(text);
    let get = |k: &str| list.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let size = |k: &str| get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v >= 0.0).map(|g| (g * GIB as f64) as u64);
    let number = |k: &str| get(k).and_then(|v| v.parse::<usize>().ok()).filter(|v| *v > 0);
    s.faked = true;
    if let Some(m) = size("memory") {
        (s.memory, s.memory_free) = (Some(m), Some(m / 10 * 6));
    }
    s.memory_free = size("memory-free").or(s.memory_free);
    if let Some(n) = number("threads") {
        (s.threads, s.cores) = (n, Some(n.div_ceil(2)));
    }
    s.cores = number("cores").or(s.cores);
    match get("drive") {
        Some("solid") => s.cache.kind = DriveKind::SolidState,
        Some("rotating") => s.cache.kind = DriveKind::Rotating,
        Some("network") => s.cache.kind = DriveKind::Network,
        Some("unknown") => s.cache.kind = DriveKind::Unknown,
        _ => {}
    }
    if let Some(f) = size("disk-free") {
        s.cache.free = Some(f);
        s.cache.total = Some(s.cache.total.unwrap_or(0).max(f));
    }
    match get("power") {
        Some("mains") => s.power = Power::Mains,
        Some("battery") => s.power = Power::Battery,
        _ => {}
    }
    if let Some(l) = get("laptop") {
        s.laptop = l == "yes" || l == "1";
    }
    if get("graphics") == Some("none") {
        s.cards.clear();
        return;
    }
    cards(s, get("graphics"), size("card"), size("card-free"), number("cards"), number("side"));
}

fn cards(s: &mut System, kind: Option<&str>, memory: Option<u64>, free: Option<u64>, count: Option<usize>, side: Option<usize>) {
    let half = s.memory.map(|m| m / 2);
    for c in &mut s.cards {
        c.kind = match kind {
            Some("discrete") => CardKind::Discrete,
            Some("integrated") => CardKind::Integrated,
            Some("software") => CardKind::Software,
            _ => c.kind,
        };
        if c.uses_main_memory() {
            // Windows lets a card use half of the memory of the computer.
            (c.dedicated, c.shared) = (memory.or(Some(GIB / 8)), half.or(c.shared));
            c.free = c.shared.map(|m| m / 10 * 9);
        } else if let Some(m) = memory {
            (c.dedicated, c.free, c.shared) = (Some(m), Some(m / 10 * 9), half.or(c.shared));
        }
        c.free = free.or(c.free);
        c.side = side.map_or(c.side, |v| v as u32);
        c.computes = c.kind != CardKind::Software;
    }
    if let Some(n) = count {
        let window = s.card().cloned();
        s.cards.retain(|c| c.window);
        if let Some(w) = window {
            s.cards = (0..n).map(|i| Card { place: format!("fake {i}"), window: i == 0, ..w.clone() }).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_laptop_on_a_large_computer() {
        let real = Card { name: "Big".into(), kind: CardKind::Discrete, dedicated: Some(48 * GIB), side: 16384, window: true, computes: true, ..Default::default() };
        let mut s = System { threads: 40, memory: Some(1024 * GIB), cards: vec![real.clone(), Card { place: "2".into(), window: false, ..real }], ..Default::default() };
        apply_text(&mut s, "card=6 cards=1 memory=16,threads=8 drive=rotating power=battery laptop=yes side=2048 disk-free=9");
        assert_eq!((s.threads, s.cores, s.memory, s.laptop, s.power), (8, Some(4), Some(16 * GIB), true, Power::Battery));
        assert_eq!((s.cards.len(), s.cards[0].dedicated, s.cards[0].side), (1, Some(6 * GIB), 2048));
        assert_eq!((s.cache.kind, s.cache.free), (DriveKind::Rotating, Some(9 * GIB)));
        assert!(s.faked);
        apply_text(&mut s, "graphics=integrated");
        assert!(s.cards[0].uses_main_memory() && s.cards[0].memory() == Some(8 * GIB));
        apply_text(&mut s, "graphics=none");
        assert!(s.card().is_none());
    }
}
