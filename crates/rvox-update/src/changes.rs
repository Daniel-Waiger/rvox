//! The bulletins: what changed in each version, in a few short lines.
//!
//! The one source is `docs/changes.json`. The program embeds it for "What's new" (no network
//! is necessary), and the release script attaches it to the release, so that an older program
//! can show what a newer version brings.

use crate::version::Version;
use rvox_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Longest title of an item, in characters.
pub const MAX_TITLE: usize = 60;
/// Most text lines of one item.
pub const MAX_LINES: usize = 3;
/// Longest text line, in characters.
pub const MAX_LINE: usize = 100;
/// Most items of one version that are kept from a list that came over the network.
const MAX_ITEMS: usize = 40;

/// The file `docs/changes.json`, built into the program.
const EMBEDDED: &str = include_str!("../../../docs/changes.json");

/// One new feature or change.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub title: String,
    /// One to three short lines.
    #[serde(default)]
    pub text: Vec<String>,
}

/// Everything that is new in one version.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionNotes {
    /// Such as `"0.2.0"`.
    pub version: String,
    /// `YYYY-MM-DD`, or empty for a version that is not released.
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub items: Vec<Item>,
}

/// The whole list, newest version first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    #[serde(default)]
    pub versions: Vec<VersionNotes>,
}

fn date_is_ok(d: &str) -> bool {
    d.is_empty() || (d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }))
}

impl Changes {
    /// Read the text of a `changes.json` file.
    pub fn parse(json: &str) -> Result<Changes> {
        let bad = |why: String| Error::other(format!("the list of changes could not be read: {why}"));
        let value: serde_json::Value = serde_json::from_str(json).map_err(|e| bad(e.to_string()))?;
        if !value.is_object() {
            return Err(bad("it is not a JSON object".into()));
        }
        serde_json::from_value(value).map_err(|e| bad(e.to_string()))
    }

    /// The list that was built into this program.
    pub fn embedded() -> Changes {
        // A test reads the real file, so this cannot fail in a released program.
        Changes::parse(EMBEDDED).unwrap_or_default()
    }

    /// Every broken rule of the file, in plain words (empty when the file is good): each
    /// version is a version number, newest first, none twice; each title has at most
    /// [`MAX_TITLE`] characters; each item has 1 to [`MAX_LINES`] lines of at most
    /// [`MAX_LINE`] characters.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.versions.is_empty() {
            out.push("there is no version".to_string());
        }
        let mut before: Option<Version> = None;
        for v in &self.versions {
            let name = &v.version;
            match Version::parse(name) {
                Some(n) => {
                    if before.is_some_and(|b| n >= b) {
                        out.push(format!("{name}: versions must be newest first, each one time"));
                    }
                    before = Some(n);
                }
                None => out.push(format!("{name:?} is not a version number")),
            }
            if !date_is_ok(&v.date) {
                out.push(format!("{name}: the date {:?} is not YYYY-MM-DD", v.date));
            }
            if v.items.is_empty() {
                out.push(format!("{name}: no item"));
            }
            for i in &v.items {
                let title = i.title.chars().count();
                if title == 0 || title > MAX_TITLE {
                    out.push(format!("{name}: title of {title} characters: {:?}", i.title));
                }
                if i.text.is_empty() || i.text.len() > MAX_LINES {
                    out.push(format!("{name}: {:?} has {} text lines", i.title, i.text.len()));
                }
                for line in &i.text {
                    let n = line.chars().count();
                    if n == 0 || n > MAX_LINE {
                        out.push(format!("{name}: line of {n} characters: {line:?}"));
                    }
                }
            }
        }
        out
    }

    /// The same list made safe to show: no control characters, texts cut to the limits.
    /// Used for a list that came over the network.
    pub fn sanitized(&self) -> Changes {
        let versions = self
            .versions
            .iter()
            .filter(|v| Version::parse(&v.version).is_some())
            .map(|v| VersionNotes {
                version: v.version.clone(),
                date: if date_is_ok(&v.date) { v.date.clone() } else { String::new() },
                items: v
                    .items
                    .iter()
                    .take(MAX_ITEMS)
                    .map(|i| Item {
                        title: cut(&clean(&i.title), MAX_TITLE),
                        text: i.text.iter().map(|l| cut(&clean(l), MAX_LINE)).filter(|l| !l.is_empty()).take(MAX_LINES).collect(),
                    })
                    .filter(|i| !i.title.is_empty())
                    .collect(),
            })
            .collect();
        Changes { versions }
    }

    /// The notes of one version.
    pub fn of(&self, version: Version) -> Option<&VersionNotes> {
        self.versions.iter().find(|v| Version::parse(&v.version) == Some(version))
    }

    /// The notes of `version` and of all older versions, newest first ("What's new").
    pub fn up_to(&self, version: Version) -> Vec<VersionNotes> {
        let mut out: Vec<(Version, VersionNotes)> = self.versions.iter().filter_map(|v| Some((Version::parse(&v.version)?, v.clone()))).filter(|(n, _)| *n <= version).collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.0));
        out.into_iter().map(|(_, v)| v).collect()
    }
}

/// One line: control characters and runs of spaces become one space.
fn clean(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `max` characters; a cut text ends with "...".
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut t: String = s.chars().take(max.saturating_sub(3)).collect();
    // Cut at the last space, so that no word is cut in two.
    if let Some(at) = t.rfind(' ')
        && at > max / 2
    {
        t.truncate(at);
    }
    format!("{}...", t.trim_end())
}

/// Words put into at most [`MAX_LINES`] lines of at most [`MAX_LINE`] characters.
fn wrap(s: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for w in s.split_whitespace() {
        let fits = lines.last().is_some_and(|l| l.chars().count() + 1 + w.chars().count() <= MAX_LINE);
        if fits {
            let l = lines.last_mut().unwrap_or_else(|| unreachable!("fits means there is a line"));
            l.push(' ');
            l.push_str(w);
        } else if lines.len() < MAX_LINES {
            lines.push(cut(w, MAX_LINE));
        } else {
            // No more room: end the last line with "...".
            if let Some(l) = lines.last_mut() {
                let mut t: String = l.chars().take(MAX_LINE - 3).collect();
                t.push_str("...");
                *l = t;
            }
            break;
        }
    }
    lines
}

/// Markdown marks removed: `**bold**`, `` `code` `` and `[text](link)`.
fn plain_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        if let Some(mid) = after.find(']')
            && after[mid + 1..].starts_with('(')
            && let Some(end) = after[mid + 2..].find(')')
        {
            out.push_str(&rest[..open]);
            out.push_str(&after[..mid]);
            rest = &after[mid + 2 + end + 1..];
        } else {
            out.push_str(&rest[..open + 1]);
            rest = after;
        }
    }
    out.push_str(rest);
    clean(&out.replace("**", "").replace('`', ""))
}

fn item_from_bullet(bullet: &str) -> Option<Item> {
    let full = plain_text(bullet);
    if full.is_empty() {
        return None;
    }
    // The title is the first sentence; a full stop counts only before a space or at the end,
    // so that "0.1.0" or "rvox.exe" do not end it.
    let first = full.find(". ").map_or(full.as_str(), |i| &full[..i]).trim_end_matches('.').to_string();
    Some(Item { title: cut(&first, MAX_TITLE), text: wrap(&full) })
}

/// Items made from the "New in <version>" list of the text of a release. Used when the
/// release has no `changes.json`. Empty when the text has no such list.
pub fn items_from_release_text(body: &str) -> Vec<Item> {
    let mut bullets: Vec<String> = Vec::new();
    let mut inside = false;
    let mut open = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            if inside {
                break;
            }
            inside = t.trim_start_matches('#').trim_start().to_ascii_lowercase().starts_with("new in");
        } else if !inside {
            continue;
        } else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            bullets.push(b.to_string());
            open = true;
        } else if open && !t.is_empty() && line.starts_with([' ', '\t']) {
            // A bullet that goes on in the next line.
            if let Some(last) = bullets.last_mut() {
                last.push(' ');
                last.push_str(t);
            }
        } else {
            open = false;
        }
    }
    bullets.iter().filter_map(|b| item_from_bullet(b)).take(MAX_ITEMS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, lines: &[&str]) -> Item {
        Item { title: title.into(), text: lines.iter().map(|s| s.to_string()).collect() }
    }

    fn notes(version: &str) -> VersionNotes {
        VersionNotes { version: version.into(), date: "2026-01-31".into(), items: vec![item("T", &["line"])] }
    }

    /// The real file of the repository obeys the rules. The release script relies on this.
    #[test]
    fn the_real_file_obeys_the_rules() {
        let c = Changes::parse(EMBEDDED).expect("docs/changes.json is valid JSON of the right shape");
        assert_eq!(c.problems(), Vec::<String>::new());
        assert_eq!(c, Changes::embedded());
        // The version of the program has an entry.
        let now = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        assert!(c.of(now).is_some(), "no entry for {now}");
        assert_eq!(c.sanitized(), c, "nothing is cut");
    }

    #[test]
    fn broken_rules_are_reported() {
        let mut c = Changes { versions: vec![notes("0.2.0"), notes("0.1.0")] };
        assert!(c.problems().is_empty(), "{:?}", c.problems());
        c.versions.swap(0, 1);
        assert_eq!(c.problems().len(), 1, "wrong order");
        c.versions = vec![notes("0.2.0"), notes("0.2.0")];
        assert_eq!(c.problems().len(), 1, "twice");
        c.versions = vec![VersionNotes {
            version: "soon".into(),
            date: "31.01.2026".into(),
            items: vec![item(&"t".repeat(61), &[]), item("x", &["a", "b", "c", "d"]), item("y", &[&"z".repeat(101)])],
        }];
        assert_eq!(c.problems().len(), 6, "{:?}", c.problems());
        assert!(!Changes::default().problems().is_empty());
        // Exactly at the limits is allowed.
        c.versions = vec![notes("1.0.0")];
        c.versions[0].items = vec![item(&"t".repeat(60), &[&"l".repeat(100), "2", "3"])];
        assert!(c.problems().is_empty(), "{:?}", c.problems());
        assert!(Changes::parse("{").is_err());
        assert!(Changes::parse("[]").is_err());
        assert_eq!(Changes::parse("{}").unwrap(), Changes::default());
    }

    #[test]
    fn up_to_is_newest_first() {
        let c = Changes { versions: vec![notes("0.1.0"), notes("0.3.0"), notes("0.2.0")] };
        let v: Vec<String> = c.up_to(Version::new(0, 2, 0)).into_iter().map(|n| n.version).collect();
        assert_eq!(v, ["0.2.0", "0.1.0"]);
        assert!(c.up_to(Version::new(0, 0, 1)).is_empty());
        assert!(c.of(Version::new(0, 3, 0)).is_some() && c.of(Version::new(9, 0, 0)).is_none());
    }

    #[test]
    fn network_text_is_made_safe() {
        let long = "word ".repeat(100);
        let c = Changes { versions: vec![VersionNotes { version: "1.0.0".into(), date: "?".into(), items: vec![item("a\tb\u{7}c\nd", &[&long, "", "2", "3", "4"]), item("", &["x"])] }, notes("not a version")] }.sanitized();
        assert_eq!(c.versions.len(), 1);
        let v = &c.versions[0];
        assert_eq!((v.date.as_str(), v.items.len()), ("", 1));
        assert_eq!(v.items[0].title, "a b c d");
        assert_eq!(v.items[0].text.len(), 3);
        assert!(v.items[0].text[0].ends_with("...") && v.items[0].text[0].chars().count() <= 100);
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("abcd", 3), "...");
    }

    #[test]
    fn items_from_the_text_of_a_release() {
        let body = "Intro.\n\n## New in 0.3.0\n\n- The **program** has an icon: see `rvox.exe` in [the list](http://x). More words\n  that go on.\n- Version 0.1.0 is the same\n\nNot a bullet.\n\n## Download\n\n- not this\n";
        let items = items_from_release_text(body);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "The program has an icon: see rvox.exe in the list");
        assert_eq!(items[0].text.join(" "), "The program has an icon: see rvox.exe in the list. More words that go on.");
        assert_eq!(items[1].title, "Version 0.1.0 is the same");
        assert!(items_from_release_text("## Download\n- a").is_empty());
        assert!(items_from_release_text("").is_empty());
        // A long bullet: the title is cut at 60, the text at three lines of 100.
        let long = format!("## New in 1.0.0\n- {}\n", "quite a long sentence without any stop ".repeat(20));
        let i = &items_from_release_text(&long)[0];
        assert!(i.title.chars().count() <= 60 && i.title.ends_with("..."), "{}", i.title);
        assert_eq!(i.text.len(), 3);
        assert!(i.text.iter().all(|l| l.chars().count() <= 100), "{:?}", i.text);
        // "[" without a link stays.
        assert_eq!(plain_text("a [b] c [d](e)"), "a [b] c d");
    }
}
