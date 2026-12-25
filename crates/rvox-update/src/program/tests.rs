//! Update, go back and go forward again on real folders, with a download source in memory.

use super::*;
use crate::feed::{asset_name, package_name, tests::json_release};
use crate::unpack::tests::zip_of;
use std::collections::BTreeMap;
use std::io;

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

/// The list of releases and the files behind their addresses.
#[derive(Default)]
struct Fake {
    files: BTreeMap<String, Vec<u8>>,
}

impl Transport for Fake {
    fn get_text(&self, url: &str, _: u64, _: &CancelToken) -> Result<String> {
        let data = self.files.get(url).ok_or_else(|| Error::other(format!("no {url}")))?;
        Ok(String::from_utf8(data.clone()).unwrap())
    }
    fn download(&self, url: &str, dest: &Path, _: u64, progress: &Progress, _: &CancelToken) -> Result<()> {
        let data = self.files.get(url).ok_or_else(|| Error::other(format!("no {url}")))?;
        std::fs::write(dest, data).unwrap();
        progress.set_done(data.len() as u64);
        Ok(())
    }
}

/// The content of a program folder of a version. The program file is a little longer for
/// each version, so that two versions differ in size.
fn files_of(version: &str) -> Vec<(String, Vec<u8>)> {
    let mark = |what: &str| format!("{what} of {version}").into_bytes();
    let mut exe = mark("program");
    exe.extend(std::iter::repeat_n(b'.', v(version).minor as usize));
    vec![
        ("rvox.exe".into(), exe),
        ("manual/index.html".into(), mark("manual")),
        (format!("manual/img/{version}.png"), mark("picture")),
        ("LICENSE.txt".into(), mark("licence")),
        ("START HERE.txt".into(), mark("start")),
        ("THIRD-PARTY-LICENSES.txt".into(), mark("libraries")),
    ]
}

/// A source that offers `versions`, each with the files of `files`.
fn source_with(versions: &[&str], files: impl Fn(&str) -> Vec<(String, Vec<u8>)>) -> Fake {
    let mut fake = Fake::default();
    let mut list = Vec::new();
    for version in versions {
        let inner: Vec<(String, Vec<u8>)> = files(version).into_iter().map(|(n, d)| (format!("{}/{n}", package_name(v(version))), d)).collect();
        let zip = zip_of(&inner.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect::<Vec<_>>());
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("z");
        std::fs::write(&p, &zip).unwrap();
        let sha = crate::download::sha256_of_file(&p, &CancelToken::new()).unwrap();
        list.push(json_release(version, zip.len() as u64, &sha, ""));
        fake.files.insert(format!("https://github.com/o/r/releases/download/v{version}/{}", asset_name(v(version))), zip);
    }
    fake.files.insert(RELEASES_URL.into(), format!("[{}]", list.join(",")).into_bytes());
    fake
}

fn source(versions: &[&str]) -> Fake {
    source_with(versions, files_of)
}

/// A program folder with the files of `version` and two files of the user.
fn folder(version: &str) -> (tempfile::TempDir, Program) {
    let d = tempfile::tempdir().unwrap();
    for (name, data) in files_of(version) {
        let p = d.path().join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }
    std::fs::write(d.path().join("my notes.txt"), "mine").unwrap();
    std::fs::create_dir(d.path().join("my data")).unwrap();
    std::fs::write(d.path().join("my data/a.raw"), "data").unwrap();
    let program = Program::at(&d.path().join("rvox.exe"), v(version));
    (d, program)
}

/// Every file below `dir` with its text, without the working folders of the updater.
fn snapshot(dir: &Path) -> BTreeMap<String, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if ["versions/trash", "versions/swap", "versions/staging", "versions/update.lock"].contains(&rel.as_str()) {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.insert(rel, String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into_owned());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// What the program folder must hold: the files of `current`, the user's files, and the
/// files of `previous` in `versions/previous`.
fn expect(current: &str, previous: Option<&str>) -> BTreeMap<String, String> {
    let text = |d: Vec<u8>| String::from_utf8(d).unwrap();
    let mut m: BTreeMap<String, String> = files_of(current).into_iter().map(|(n, d)| (n, text(d))).collect();
    m.insert("my notes.txt".into(), "mine".into());
    m.insert("my data/a.raw".into(), "data".into());
    if let Some(p) = previous {
        m.extend(files_of(p).into_iter().map(|(n, d)| (format!("versions/previous/{n}"), text(d))));
    }
    m
}

fn without_state(mut m: BTreeMap<String, String>) -> BTreeMap<String, String> {
    m.remove("versions/state.json");
    m
}

fn offer(fake: &Fake, current: &str) -> Offer {
    check(fake, v(current), None, &CancelToken::new()).unwrap().offer.expect("an offer")
}

fn install(program: &Program, fake: &Fake, o: &Offer) -> Result<Outcome> {
    program.install(fake, o, true, &Progress::default(), &|_| {}, &CancelToken::new())
}

/// Fails the rename with the number `at` (counted from 0); the renames of the undo work.
struct FailingMover {
    at: usize,
    count: usize,
}

impl Mover for FailingMover {
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        let n = self.count;
        self.count += 1;
        if n == self.at { Err(io::Error::other("injected failure")) } else { std::fs::rename(from, to) }
    }
}

#[test]
fn update_go_back_and_go_forward() {
    let (d, p) = folder("0.1.0");
    let fake = source(&["0.2.0"]);
    let o = offer(&fake, "0.1.0");
    let stages = std::cell::RefCell::new(Vec::new());
    let progress = Progress::default();
    let r = p.install(&fake, &o, true, &progress, &|s| stages.borrow_mut().push(s), &CancelToken::new()).unwrap();
    assert_eq!(r, Outcome::Installed { version: v("0.2.0") });
    assert_eq!(*stages.borrow(), [Stage::Downloading, Stage::Unpacking, Stage::Installing]);
    assert_eq!(progress.done(), o.asset.size);
    assert_eq!(without_state(snapshot(d.path())), expect("0.2.0", Some("0.1.0")));
    assert!(!p.layout.staging().exists(), "staging is emptied");
    let s = p.status(true);
    assert_eq!((s.installed, s.previous, s.has_previous), (Some(v("0.2.0")), Some(v("0.1.0")), true));

    // Go back, from the new program.
    let newer = Program::at(&p.layout.exe(), v("0.2.0"));
    let back = newer.revert().unwrap();
    assert_eq!(back, Swapped { now: Some(v("0.1.0")), kept: Some(v("0.2.0")) });
    assert_eq!(without_state(snapshot(d.path())), expect("0.1.0", Some("0.2.0")));
    // And forward again the same way.
    let forward = Program::at(&p.layout.exe(), v("0.1.0")).revert().unwrap();
    assert_eq!(forward, Swapped { now: Some(v("0.2.0")), kept: Some(v("0.1.0")) });
    assert_eq!(without_state(snapshot(d.path())), expect("0.2.0", Some("0.1.0")));
}

#[test]
fn only_one_earlier_version_is_kept() {
    let (d, p) = folder("0.1.0");
    let fake = source(&["0.2.0"]);
    install(&p, &fake, &offer(&fake, "0.1.0")).unwrap();
    let p2 = Program::at(&p.layout.exe(), v("0.2.0"));
    let fake = source(&["0.3.0", "0.2.0"]);
    install(&p2, &fake, &offer(&fake, "0.2.0")).unwrap();
    assert_eq!(without_state(snapshot(d.path())), expect("0.3.0", Some("0.2.0")));
    assert_eq!(std::fs::read_dir(p.layout.trash()).unwrap().count(), 0, "the old files are deleted");
}

#[test]
fn the_new_version_does_not_start() {
    let (d, p) = folder("0.1.0");
    let fake = source(&["0.2.0"]);
    install(&p, &fake, &offer(&fake, "0.1.0")).unwrap();
    // The user starts versions/previous/rvox.exe.
    let old = Program::at(&d.path().join("versions/previous/rvox.exe"), v("0.1.0"));
    assert!(old.from_previous);
    assert_eq!(old.layout, p.layout);
    let s = old.status(true);
    assert_eq!((s.previous, s.install_blocked.clone(), s.change_blocked), (Some(v("0.1.0")), Some(Blocked::FromPrevious), None));
    let e = install(&old, &fake, &offer(&fake, "0.1.0")).unwrap_err().to_string();
    assert!(e.contains("versions\\previous"), "{e}");
    let r = old.revert().unwrap();
    assert_eq!(r, Swapped { now: Some(v("0.1.0")), kept: Some(v("0.2.0")) });
    assert_eq!(without_state(snapshot(d.path())), expect("0.1.0", Some("0.2.0")));
}

/// Like a power cut: from the rename with the number `after` on, nothing moves any more,
/// so nothing can be undone either.
struct PowerCut {
    after: usize,
    count: usize,
}

impl Mover for PowerCut {
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        self.count += 1;
        if self.count > self.after { Err(io::Error::other("power cut")) } else { std::fs::rename(from, to) }
    }
}

/// Wherever an exchange stops, a program can be started: the one in the program folder, or
/// the one in `versions/previous`, which then repairs the folder.
#[test]
fn an_exchange_that_stopped_half_way_can_be_repaired() {
    let fake = source(&["0.2.0"]);
    let o = offer(&fake, "0.1.0");
    for go_back in [false, true] {
        let mut repaired = 0;
        for after in 0..40 {
            let (d, p) = folder("0.1.0");
            let before_version = if go_back {
                install(&p, &fake, &o).unwrap();
                "0.2.0"
            } else {
                "0.1.0"
            };
            let program = Program::at(&p.layout.exe(), v(before_version));
            let mut cut = PowerCut { after, count: 0 };
            let done = if go_back {
                program.revert_with(&mut cut).is_ok()
            } else {
                program.install_with(&mut cut, &fake, &o, true, &Progress::default(), &|_| {}, &CancelToken::new()).is_ok()
            };
            if done || p.layout.exe().is_file() {
                continue;
            }
            let spare = p.layout.previous().join("rvox.exe");
            assert!(spare.is_file(), "go back {go_back}, cut after {after}: no program to start");
            Program::at(&spare, v(before_version)).revert().unwrap();
            for (name, data) in files_of(before_version) {
                assert_eq!(std::fs::read(d.path().join(&name)).unwrap(), data, "cut after {after}: {name}");
            }
            repaired += 1;
        }
        assert_eq!(repaired, 1, "go back {go_back}: only between the two renames of the program file");
    }
}

#[test]
fn a_failed_step_leaves_the_folder_as_before() {
    // First update: fail each rename in turn.
    let fake = source(&["0.2.0"]);
    let o = offer(&fake, "0.1.0");
    let mut failures = 0;
    for at in 0.. {
        let (d, p) = folder("0.1.0");
        let before = snapshot(d.path());
        match p.install_with(&mut FailingMover { at, count: 0 }, &fake, &o, true, &Progress::default(), &|_| {}, &CancelToken::new()) {
            Ok(_) => break,
            Err(e) => {
                failures += 1;
                assert!(e.to_string().contains("was not changed"), "{at}: {e}");
                assert_eq!(snapshot(d.path()), before, "after the failure of rename {at}");
                assert!(!p.layout.staging().exists());
            }
        }
    }
    assert_eq!(failures, 10, "five names out and five names in");

    // A second update and a go-back also have an earlier version to restore.
    let fake3 = source(&["0.3.0"]);
    let o3 = offer(&fake3, "0.2.0");
    for go_back in [false, true] {
        let mut failures = 0;
        for at in 0.. {
            let (d, p) = folder("0.1.0");
            install(&p, &fake, &o).unwrap();
            let p2 = Program::at(&p.layout.exe(), v("0.2.0"));
            let before = snapshot(d.path());
            let mut mover = FailingMover { at, count: 0 };
            let r = if go_back {
                p2.revert_with(&mut mover).map(|_| ())
            } else {
                p2.install_with(&mut mover, &fake3, &o3, true, &Progress::default(), &|_| {}, &CancelToken::new()).map(|_| ())
            };
            match r {
                Ok(()) => break,
                Err(e) => {
                    failures += 1;
                    assert_eq!(snapshot(d.path()), before, "go back {go_back}, rename {at}: {e}");
                }
            }
        }
        assert!(failures >= 15, "{failures}");
    }
}

#[test]
fn a_state_file_that_cannot_be_written_undoes_the_swap() {
    let (d, p) = folder("0.1.0");
    std::fs::create_dir_all(p.layout.state_file()).unwrap();
    let before = snapshot(d.path());
    let fake = source(&["0.2.0"]);
    let e = install(&p, &fake, &offer(&fake, "0.1.0")).unwrap_err().to_string();
    assert!(e.contains("was not changed"), "{e}");
    assert_eq!(snapshot(d.path()), before);
}

#[test]
fn a_damaged_state_file_does_not_stop_anything() {
    let (d, p) = folder("0.1.0");
    let fake = source(&["0.2.0"]);
    install(&p, &fake, &offer(&fake, "0.1.0")).unwrap();
    std::fs::write(p.layout.state_file(), "{{{").unwrap();
    let newer = Program::at(&p.layout.exe(), v("0.2.0"));
    let s = newer.status(true);
    assert_eq!((s.installed, s.previous, s.has_previous), (None, None, true));
    let r = newer.revert().unwrap();
    assert_eq!(r, Swapped { now: None, kept: Some(v("0.2.0")) });
    assert_eq!(without_state(snapshot(d.path())), expect("0.1.0", Some("0.2.0")));
}

#[test]
fn a_file_of_the_user_is_not_moved_away() {
    let files = |version: &str| {
        let mut f = files_of(version);
        f.push(("my data/example.txt".into(), b"example".to_vec()));
        f
    };
    let fake = source_with(&["0.2.0"], files);
    let (d, p) = folder("0.1.0");
    let before = snapshot(d.path());
    let e = install(&p, &fake, &offer(&fake, "0.1.0")).unwrap_err().to_string();
    assert!(e.contains("my data"), "{e}");
    assert_eq!(snapshot(d.path()), before);
    // Without the user's folder the new folder of the version is installed, and going back
    // takes it along.
    std::fs::rename(d.path().join("my data"), d.path().join("elsewhere")).unwrap();
    install(&p, &fake, &offer(&fake, "0.1.0")).unwrap();
    assert!(d.path().join("my data/example.txt").is_file());
    Program::at(&p.layout.exe(), v("0.2.0")).revert().unwrap();
    assert!(!d.path().join("my data").exists());
    assert!(d.path().join("versions/previous/my data/example.txt").is_file());
}

#[test]
fn installed_by_someone_else() {
    let (d, p) = folder("0.1.0");
    let fake = source(&["0.2.0"]);
    let o = offer(&fake, "0.1.0");
    install(&p, &fake, &o).unwrap();
    let before = snapshot(d.path());
    // A second program that still runs version 0.1.0 in the same folder.
    assert_eq!(install(&p, &fake, &o).unwrap(), Outcome::AlreadyInstalled { version: v("0.2.0") });
    assert_eq!(snapshot(d.path()), before);
    // When the folder was changed by hand, the record does not count.
    std::fs::write(p.layout.exe(), "copied by hand").unwrap();
    assert_eq!(install(&p, &fake, &o).unwrap(), Outcome::Installed { version: v("0.2.0") });
}

#[test]
fn refusals_change_nothing() {
    let (d, p) = folder("0.2.0");
    let before = snapshot(d.path());
    let fake = source(&["0.3.0"]);
    let good = offer(&fake, "0.2.0");
    let err = |r: Result<Outcome>| r.unwrap_err().to_string();
    // Wrong SHA-256.
    let mut bad = good.clone();
    bad.asset.sha256 = "0".repeat(64);
    assert!(err(install(&p, &fake, &bad)).contains("SHA-256"));
    // Not newer.
    let old = Offer { version: v("0.2.0"), ..good.clone() };
    assert!(err(install(&p, &fake, &old)).contains("not newer"));
    // Another platform.
    assert!(err(p.install(&fake, &good, false, &Progress::default(), &|_| {}, &CancelToken::new())).contains("Windows"));
    // Turned off by a file.
    std::fs::write(d.path().join(NO_UPDATES_FILE), "").unwrap();
    assert!(err(install(&p, &fake, &good)).contains(NO_UPDATES_FILE));
    assert!(p.revert().unwrap_err().to_string().contains(NO_UPDATES_FILE));
    std::fs::remove_file(d.path().join(NO_UPDATES_FILE)).unwrap();
    // Another program holds the lock.
    let lock = UpdateLock::take(&p.layout).unwrap();
    assert!(err(install(&p, &fake, &good)).contains("another RVox"));
    drop(lock);
    // Nothing to go back to.
    assert!(p.revert().unwrap_err().to_string().contains("no earlier version"));
    // Cancelled.
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(p.install(&fake, &good, true, &Progress::default(), &|_| {}, &cancel), Err(Error::Cancelled)));
    // A developer build keeps its folder.
    let dev = Program::at(&d.path().join("rvox"), v("0.2.0"));
    assert!(err(install(&dev, &fake, &good)).contains("not rvox.exe"));
    let mut after = snapshot(d.path());
    after.remove("versions/state.json");
    assert_eq!(after, before);
}

#[test]
fn where_the_program_folder_is() {
    let p = Program::at(Path::new("a/b/rvox.exe"), v("1.0.0"));
    assert_eq!((p.layout.root(), p.from_previous), (Path::new("a/b"), false));
    let p = Program::at(Path::new("a/b/Versions/Previous/rvox.exe"), v("1.0.0"));
    assert_eq!((p.layout.root(), p.from_previous), (Path::new("a/b"), true));
    let p = Program::at(Path::new("a/previous/rvox.exe"), v("1.0.0"));
    assert!(!p.from_previous);
    assert_eq!(Program::at(Path::new("rvox.exe"), v("1.0.0")).layout.root(), Path::new("."));
    assert!(!writable(Path::new("/nonexistent-folder-of-a-test")));
    assert!(Program::locate(v("1.0.0")).is_ok());
}

#[test]
fn check_uses_the_bulletins_file_and_the_skip() {
    let mut fake = source(&["0.2.0"]);
    let c = CancelToken::new();
    assert_eq!(check(&fake, v("0.1.0"), Some("0.2.0"), &c).unwrap(), Checked { offer: None, newest: Some(v("0.2.0")) });
    assert_eq!(check(&fake, v("0.2.0"), None, &c).unwrap().offer, None);
    // Add changes.json to the release.
    let url = "https://github.com/o/r/releases/download/v0.2.0/changes.json";
    let list = String::from_utf8(fake.files[RELEASES_URL].clone()).unwrap();
    let list = list.replace("\"assets\":[", &format!("\"assets\":[{{\"name\":\"changes.json\",\"browser_download_url\":\"{url}\"}},"));
    fake.files.insert(RELEASES_URL.into(), list.into_bytes());
    // The file cannot be fetched: the text of the release is used.
    assert_eq!(offer(&fake, "0.1.0").notes[0].items[0].title, "Change of 0.2.0");
    fake.files.insert(url.into(), br#"{"versions":[{"version":"0.2.0","items":[{"title":"From the file","text":["x"]}]}]}"#.to_vec());
    assert_eq!(offer(&fake, "0.1.0").notes[0].items[0].title, "From the file");
    fake.files.insert(url.into(), b"broken".to_vec());
    assert_eq!(offer(&fake, "0.1.0").notes[0].items[0].title, "Change of 0.2.0");
    assert!(check(&Fake::default(), v("0.1.0"), None, &c).is_err());
}

#[test]
fn a_local_feed_installs_only_a_file_beside_it_with_the_right_hash() {
    let fake = source(&["0.2.0"]);
    let feed_dir = tempfile::tempdir().unwrap();
    let feed = feed_dir.path().join("feed.json");
    std::fs::write(&feed, &fake.files[RELEASES_URL]).unwrap();
    let local = crate::transport::FileTransport::new(&feed);
    let (d, p) = folder("0.1.0");
    let c = CancelToken::new();
    let o = check(&local, v("0.1.0"), None, &c).unwrap().offer.unwrap();
    // The download is not beside the feed.
    assert!(p.install(&local, &o, true, &Progress::default(), &|_| {}, &c).is_err());
    let zip = fake.files.iter().find(|(k, _)| k.ends_with(".zip")).unwrap().1;
    let mut other = zip.clone();
    *other.last_mut().unwrap() ^= 1;
    let beside = feed_dir.path().join(asset_name(v("0.2.0")));
    std::fs::write(&beside, &other).unwrap();
    let e = p.install(&local, &o, true, &Progress::default(), &|_| {}, &c).unwrap_err().to_string();
    assert!(e.contains("SHA-256"), "{e}");
    std::fs::write(&beside, zip).unwrap();
    p.install(&local, &o, true, &Progress::default(), &|_| {}, &c).unwrap();
    assert_eq!(without_state(snapshot(d.path())), expect("0.2.0", Some("0.1.0")));
}
