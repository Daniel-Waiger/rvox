//! Tests against the real release server. They need the network, so they do not run by
//! default: `cargo test -p rvox-update --test live -- --ignored --nocapture`.

use rvox_core::{CancelToken, Progress};
use rvox_update::{HttpsTransport, LIMITS, Version, check, download, package_name, sha256_of_file, unpack};

/// The real list of versions is read and understood, and it offers a version to 0.1.0.
#[test]
#[ignore = "needs the network"]
fn the_real_list_offers_an_update_to_the_first_version() {
    let transport = HttpsTransport::new("0.0.0-test");
    let old = Version::parse("0.1.0").unwrap();
    let checked = check(&transport, old, None, &CancelToken::new()).expect("the list of versions");
    let offer = checked.offer.expect("0.1.0 is not the newest version");
    assert!(offer.version > old);
    assert_eq!(offer.asset.sha256.len(), 64);
    assert!(offer.asset.size > 1024 * 1024);
    assert!(!offer.notes.is_empty() && offer.notes.iter().all(|v| !v.items.is_empty()));
    eprintln!("offered {} ({} bytes), {} version(s) of notes", offer.version, offer.asset.size, offer.notes.len());
    for v in &offer.notes {
        for item in &v.items {
            eprintln!("  {}: {}", v.version, item.title);
        }
    }
}

/// The real download: redirects stay on the allowed hosts, the size and the SHA-256 match
/// the list, and the zip unpacks with `rvox.exe` at the top.
#[test]
#[ignore = "needs the network and downloads about 75 MB"]
fn the_real_download_is_checked_and_unpacks() {
    let cancel = CancelToken::new();
    let transport = HttpsTransport::new("0.0.0-test");
    let checked = check(&transport, Version::parse("0.1.0").unwrap(), None, &cancel).expect("the list of versions");
    let offer = checked.offer.expect("an offer");
    let dir = tempfile::tempdir().unwrap();
    let progress = Progress::new(0);
    let zip = download(&transport, &offer.asset, dir.path(), &progress, &cancel).expect("the download");
    assert_eq!(std::fs::metadata(&zip).unwrap().len(), offer.asset.size);
    assert_eq!(sha256_of_file(&zip, &cancel).unwrap(), offer.asset.sha256);
    assert_eq!(progress.done(), offer.asset.size);
    let out = dir.path().join("unpacked");
    let top = unpack(&zip, &out, &package_name(offer.version), LIMITS, &cancel).expect("unpack");
    assert!(top.iter().any(|n| n == "rvox.exe") && out.join("rvox.exe").is_file(), "{top:?}");
    eprintln!("unpacked: {top:?}");
}
