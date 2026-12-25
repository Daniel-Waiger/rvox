//! The list of releases, as GitHub gives it, and the choice of the version to offer.

use crate::changes::{Changes, VersionNotes, items_from_release_text};
use crate::version::Version;
use rvox_core::{Error, Result};
use serde_json::Value;

/// Where the program asks for the releases.
pub const RELEASES_URL: &str = "https://api.github.com/repos/Daniel-Waiger/rvox/releases?per_page=40";
/// The page where a person can download the program by hand.
pub const DOWNLOAD_PAGE: &str = "https://github.com/Daniel-Waiger/rvox/releases";
/// The build that this program can install.
pub const PLATFORM: &str = "windows-x64";
/// The name of the bulletins file of a release.
pub const CHANGES_ASSET: &str = "changes.json";
/// Largest list of releases or bulletins file that is read.
pub const MAX_JSON_BYTES: u64 = 2 * 1024 * 1024;
/// Largest download that is accepted.
pub const MAX_ZIP_BYTES: u64 = 1024 * 1024 * 1024;

/// The name of the folder inside the download, and of the zip without `.zip`.
pub fn package_name(version: Version) -> String {
    format!("rvox-{version}-{PLATFORM}")
}

/// The name of the download of a version.
pub fn asset_name(version: Version) -> String {
    format!("{}.zip", package_name(version))
}

/// The download of one release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    /// Bytes.
    pub size: u64,
    /// SHA-256 as 64 lower-case hexadecimal digits.
    pub sha256: String,
}

/// One release that this program could install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// `YYYY-MM-DD`, or empty.
    pub date: String,
    pub asset: Asset,
    /// Where the `changes.json` of the release is, when it has one.
    pub changes_url: Option<String>,
    /// The bulletins made from the text of the release.
    pub notes: VersionNotes,
}

/// What the program offers to install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub current: Version,
    pub version: Version,
    pub asset: Asset,
    /// The bulletins of every version above `current` up to `version`, newest first.
    pub notes: Vec<VersionNotes>,
}

/// `"sha256:<64 hex digits>"` to the digits in lower case.
fn sha256_of(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

fn release(v: &Value) -> Option<Release> {
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    if flag("draft") || flag("prerelease") {
        return None;
    }
    let version = Version::parse(v.get("tag_name")?.as_str()?)?;
    let assets = v.get("assets")?.as_array()?;
    let named = |name: &str| assets.iter().find(|a| a.get("name").and_then(Value::as_str) == Some(name));
    let zip = named(&asset_name(version))?;
    let url = zip.get("browser_download_url")?.as_str()?.to_string();
    let size = zip.get("size")?.as_u64().filter(|&s| s > 0 && s <= MAX_ZIP_BYTES)?;
    // Without a SHA-256 the download could not be checked, so the release is not offered.
    let sha256 = sha256_of(zip.get("digest")?.as_str()?)?;
    let changes_url = named(CHANGES_ASSET).and_then(|a| a.get("browser_download_url")?.as_str()).map(str::to_string);
    let date: String = v.get("published_at").and_then(Value::as_str).unwrap_or("").chars().take(10).collect();
    let body = v.get("body").and_then(Value::as_str).unwrap_or("");
    let notes = VersionNotes { version: version.to_string(), date: date.clone(), items: items_from_release_text(body) };
    Some(Release { version, date, asset: Asset { url, size, sha256 }, changes_url, notes })
}

/// Read the list of releases. Releases that cannot be installed are left out: drafts,
/// prereleases, tags that are not version numbers, releases without the Windows download,
/// and downloads without a size or a SHA-256. The result is newest first.
pub fn parse_releases(json: &str) -> Result<Vec<Release>> {
    let value: Value = serde_json::from_str(json).map_err(|e| Error::other(format!("the list of versions could not be read: {e}")))?;
    let Some(list) = value.as_array() else {
        let said = value.get("message").and_then(Value::as_str).unwrap_or("the answer is not a list");
        return Err(Error::other(format!("the list of versions could not be read: {said}")));
    };
    let mut out: Vec<Release> = list.iter().filter_map(release).collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.version));
    out.dedup_by_key(|r| r.version);
    Ok(out)
}

/// The bulletins of every version above `current` up to `offered`, newest first. The text
/// of `bulletins` (a `changes.json`) wins over the text of the release.
pub fn offer_notes(current: Version, offered: Version, releases: &[Release], bulletins: Option<&Changes>) -> Vec<VersionNotes> {
    let mut versions: Vec<Version> = releases.iter().map(|r| r.version).collect();
    if let Some(b) = bulletins {
        versions.extend(b.versions.iter().filter_map(|v| Version::parse(&v.version)));
    }
    versions.retain(|v| *v > current && *v <= offered);
    versions.sort_by_key(|v| std::cmp::Reverse(*v));
    versions.dedup();
    versions
        .into_iter()
        .filter_map(|v| {
            let from_file = bulletins.and_then(|b| b.of(v)).filter(|n| !n.items.is_empty());
            from_file.or_else(|| releases.iter().find(|r| r.version == v).map(|r| &r.notes)).cloned()
        })
        .collect()
}

/// The newest release above `current`, or `None` when there is none, or when the newest one
/// is `skipped` (the version the user asked not to be told about). A check that the user
/// starts passes `None` for `skipped`.
pub fn find_update(current: Version, releases: &[Release], skipped: Option<&str>) -> Option<Offer> {
    let newest = releases.iter().max_by_key(|r| r.version)?;
    if newest.version <= current || skipped.and_then(Version::parse) == Some(newest.version) {
        return None;
    }
    Some(Offer { current, version: newest.version, asset: newest.asset.clone(), notes: offer_notes(current, newest.version, releases, None) })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::changes::Item;

    /// The answer of GitHub for this repository, with the fields about persons removed.
    pub(crate) const FIXTURE: &str = include_str!("../tests/fixtures/releases.json");

    /// A release in the JSON form of GitHub.
    pub(crate) fn json_release(version: &str, size: u64, sha256: &str, extra: &str) -> String {
        let n = asset_name(Version::parse(version).unwrap());
        format!(
            r###"{{"tag_name":"v{version}","published_at":"2026-05-04T10:00:00Z","body":"## New in {version}\n\n- Change of {version}. More.\n",{extra}"assets":[{{"name":"{n}","size":{size},"digest":"sha256:{sha256}","browser_download_url":"https://github.com/o/r/releases/download/v{version}/{n}"}}]}}"###
        )
    }

    fn sha() -> String {
        "ab".repeat(32)
    }

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn list(versions: &[&str]) -> Vec<Release> {
        let all: Vec<String> = versions.iter().map(|x| json_release(x, 10, &sha(), "")).collect();
        parse_releases(&format!("[{}]", all.join(","))).unwrap()
    }

    #[test]
    fn the_real_answer_of_github() {
        let r = parse_releases(FIXTURE).unwrap();
        assert_eq!(r.iter().map(|r| r.version).collect::<Vec<_>>(), [v("0.1.1"), v("0.1.0")]);
        assert_eq!(r[0].date, "2026-12-23");
        assert_eq!(r[0].asset.size, 75_006_638);
        assert_eq!(r[0].asset.sha256, "769fd7e6e341d619cfbd72e4d520e0b50ff73d1548aac3a3e982e42ad01f77f8");
        assert!(r[0].asset.url.starts_with("https://github.com/") && r[0].asset.url.ends_with("rvox-0.1.1-windows-x64.zip"));
        assert_eq!(r[0].changes_url, None);
        assert_eq!(r[0].notes.items.len(), 3, "the New in list");
        assert!(r[0].notes.items[0].title.starts_with("The program has an icon"));
        assert!(r[1].notes.items.is_empty(), "0.1.0 has no New in list");
        let o = find_update(v("0.1.0"), &r, None).unwrap();
        assert_eq!((o.version, o.current, o.notes.len()), (v("0.1.1"), v("0.1.0"), 1));
        assert_eq!(find_update(v("0.1.1"), &r, None), None);
    }

    #[test]
    fn releases_that_cannot_be_installed_are_left_out() {
        let good = json_release("1.0.0", 10, &sha(), "");
        let cases = [
            json_release("2.0.0", 10, &sha(), "\"draft\":true,"),
            json_release("2.0.0", 10, &sha(), "\"prerelease\":true,"),
            json_release("2.0.0", 10, &sha(), "").replace("\"v2.0.0\"", "\"nightly\""),
            json_release("2.0.0", 10, &sha(), "").replace("windows-x64.zip\",\"size", "linux-x64.zip\",\"size"),
            json_release("2.0.0", 10, &sha(), "").replace("\"digest\"", "\"other\""),
            json_release("2.0.0", 10, "1234", ""),
            json_release("2.0.0", 10, &"zz".repeat(32), ""),
            json_release("2.0.0", 10, &sha(), "").replace("sha256:", "md5:"),
            json_release("2.0.0", 0, &sha(), ""),
            json_release("2.0.0", MAX_ZIP_BYTES + 1, &sha(), ""),
            "{\"tag_name\":\"v2.0.0\",\"assets\":[]}".to_string(),
            "7".to_string(),
        ];
        for bad in cases {
            let r = parse_releases(&format!("[{bad},{good}]")).unwrap();
            assert_eq!(r.len(), 1, "{bad}");
            assert_eq!(r[0].version, v("1.0.0"));
        }
        assert!(parse_releases("[]").unwrap().is_empty());
        assert!(parse_releases("not json").is_err());
        let limit = parse_releases("{\"message\":\"API rate limit exceeded\"}").unwrap_err().to_string();
        assert!(limit.contains("rate limit"), "{limit}");
        // Upper-case hex digits are accepted and written in lower case.
        let up = parse_releases(&format!("[{}]", json_release("1.0.0", 1, &"AB".repeat(32), ""))).unwrap();
        assert_eq!(up[0].asset.sha256, sha());
    }

    #[test]
    fn choice_of_the_version() {
        let r = list(&["0.1.0", "0.3.0", "0.2.0"]);
        assert_eq!(r.iter().map(|r| r.version).collect::<Vec<_>>(), [v("0.3.0"), v("0.2.0"), v("0.1.0")]);
        let o = find_update(v("0.1.0"), &r, None).unwrap();
        assert_eq!(o.version, v("0.3.0"));
        assert_eq!(o.asset, r[0].asset);
        assert_eq!(o.notes.iter().map(|n| n.version.as_str()).collect::<Vec<_>>(), ["0.3.0", "0.2.0"]);
        // Equal and older versions are not offered.
        assert_eq!(find_update(v("0.3.0"), &r, None), None);
        assert_eq!(find_update(v("0.4.0"), &r, None), None);
        assert_eq!(find_update(v("0.1.0"), &[], None), None);
        // Skip: the skipped newest version is not offered, and no older one instead of it.
        assert_eq!(find_update(v("0.1.0"), &r, Some("0.3.0")), None);
        // An older skipped version does not hide a newer one.
        assert!(find_update(v("0.1.0"), &r, Some("0.2.0")).is_some());
        assert!(find_update(v("0.1.0"), &r, Some("garbage")).is_some());
    }

    #[test]
    fn the_bulletins_file_wins_over_the_release_text() {
        let r = list(&["0.2.0", "0.3.0"]);
        let note = |version: &str, title: &str| VersionNotes { version: version.into(), date: String::new(), items: vec![Item { title: title.into(), text: vec!["x".into()] }] };
        let file = Changes { versions: vec![note("0.4.0", "future"), note("0.3.0", "from file"), note("0.2.5", "no release"), note("0.1.0", "old")] };
        let n = offer_notes(v("0.1.0"), v("0.3.0"), &r, Some(&file));
        assert_eq!(n.iter().map(|n| n.version.as_str()).collect::<Vec<_>>(), ["0.3.0", "0.2.5", "0.2.0"]);
        assert_eq!(n[0].items[0].title, "from file");
        assert_eq!(n[2].items[0].title, "Change of 0.2.0");
    }

    #[test]
    fn names() {
        assert_eq!(asset_name(v("0.2.0")), "rvox-0.2.0-windows-x64.zip");
        let r = parse_releases(&format!("[{}]", json_release("1.0.0", 1, &sha(), "").replace("\"assets\":[", "\"assets\":[{\"name\":\"changes.json\",\"browser_download_url\":\"https://github.com/c\"},"))).unwrap();
        assert_eq!(r[0].changes_url.as_deref(), Some("https://github.com/c"));
    }
}
