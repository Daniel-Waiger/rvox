use super::*;
use std::time::{Duration, Instant};

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

/// A program folder, and a feed folder with one release `0.9.0` (version far above the
/// real one) whose download lies beside the feed.
struct Setup {
    root: tempfile::TempDir,
    feed: tempfile::TempDir,
}

fn zip_of_version(version: &str) -> Vec<u8> {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for name in ["rvox.exe", "manual/index.html"] {
        w.start_file(format!("rvox-{version}-windows-x64/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(format!("{name} of {version}").as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn setup() -> Setup {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("rvox.exe"), "old program").unwrap();
    let feed = tempfile::tempdir().unwrap();
    let zip = zip_of_version("9.0.0");
    let name = "rvox-9.0.0-windows-x64.zip";
    std::fs::write(feed.path().join(name), &zip).unwrap();
    let sha = rvox_update::sha256_of_file(&feed.path().join(name), &CancelToken::new()).unwrap();
    let list = serde_json::json!([{
        "tag_name": "v9.0.0",
        "body": "## New in 9.0.0\n\n- A new thing. It does more.\n",
        "assets": [{ "name": name, "size": zip.len(), "digest": format!("sha256:{sha}"), "browser_download_url": format!("https://github.com/x/{name}") }]
    }]);
    std::fs::write(feed.path().join("feed.json"), list.to_string()).unwrap();
    Setup { root, feed }
}

impl Setup {
    fn source(&self) -> Source {
        Source::new(Some(self.feed.path().join("feed.json").into_os_string()))
    }
    fn program(&self) -> Program {
        Program::at(&self.root.path().join("rvox.exe"), v("0.1.0"))
    }
    fn updater(&self) -> Updater {
        Updater::new(Some(self.program()), self.source(), true)
    }
    fn exe_text(&self) -> String {
        std::fs::read_to_string(self.root.path().join("rvox.exe")).unwrap()
    }
}

/// Take messages until the background work is done.
fn wait(u: &mut Updater, s: &mut Settings) -> bool {
    let start = Instant::now();
    let mut changed = false;
    while u.is_busy() {
        changed |= u.poll(s, 1_000_000);
        assert!(start.elapsed() < Duration::from_secs(20), "the background work does not end");
        std::thread::sleep(Duration::from_millis(2));
    }
    changed
}

fn labels(v: &View) -> Vec<&str> {
    v.buttons.iter().map(|b| b.label).collect()
}

#[test]
fn automatic_check_update_go_back_and_forward() {
    let st = setup();
    let mut s = Settings::default();
    let mut u = st.updater();
    u.start(&s, 1_000_000, || {});
    assert!(u.is_busy());
    assert_eq!(u.view(true), None, "nothing is shown while the automatic check runs");
    assert!(wait(&mut u, &mut s));
    assert_eq!(s.last_update_check, Some(1_000_000));
    let shown = u.view(s.check_updates).expect("the window");
    assert_eq!(shown.title, "Update RVox");
    assert_eq!(labels(&shown), ["Update now", "Skip this version", "Later"]);
    assert_eq!(shown.check_at_start, Some(true));
    assert!(shown.lines[0].contains("0.1.0") && shown.lines[0].contains("9.0.0"), "{:?}", shown.lines);
    assert_eq!(shown.notes[0].items[0].title, "A new thing");
    assert!(shown.after_notes[0].contains("Go back to the previous version"));
    assert!(shown.lines.iter().any(|l| l.contains(FEED_ENV)), "a local feed is said in the window");
    // A second call to start does nothing.
    u.start(&s, 2_000_000, || {});
    assert!(!u.is_busy());

    assert_eq!(u.act(Action::UpdateNow, &mut s, || {}), Effect::default());
    assert!(matches!(u.screen(), Screen::Installing { .. }));
    // While installing, other requests are ignored.
    u.show_whats_new();
    u.ask_go_back();
    u.check_now(|| {});
    u.act(Action::Close, &mut s, || {});
    assert!(matches!(u.screen(), Screen::Installing { .. }));
    wait(&mut u, &mut s);
    assert_eq!(u.screen(), &Screen::Installed { version: v("9.0.0"), already: false });
    assert_eq!(st.exe_text(), "rvox.exe of 9.0.0");
    assert_eq!(labels(&u.view(true).unwrap()), ["Restart now", "Later"]);
    assert!(u.act(Action::Restart, &mut s, || {}).restart);
    u.act(Action::Close, &mut s, || {});
    assert_eq!(u.screen(), &Screen::Closed);
    assert!(!u.act(Action::Restart, &mut s, || {}).restart, "restart only from the window that offers it");

    assert!(u.has_previous());
    u.ask_go_back();
    assert_eq!(u.screen(), &Screen::ConfirmGoBack { from: v("9.0.0"), to: Some(v("0.1.0")) });
    u.act(Action::Close, &mut s, || {});
    assert_eq!(st.exe_text(), "rvox.exe of 9.0.0", "Cancel changes nothing");
    u.ask_go_back();
    let effect = u.act(Action::GoBack, &mut s, || {});
    assert!(effect.settings_changed);
    assert_eq!(st.exe_text(), "old program");
    // The version that was left is not offered again by itself.
    assert_eq!(s.skipped_version.as_deref(), Some("9.0.0"));
    assert!(matches!(u.screen(), Screen::WentBack { not_offered: Some(_), .. }));
    let mut next_day = st.updater();
    next_day.start(&s, 2_000_000, || {});
    wait(&mut next_day, &mut s);
    assert_eq!(next_day.screen(), &Screen::Closed, "skipped");
    // A check that the user starts offers it.
    next_day.check_now(|| {});
    assert_eq!(next_day.screen(), &Screen::Checking);
    wait(&mut next_day, &mut s);
    assert!(matches!(next_day.screen(), Screen::Offered(_)));
}

#[test]
fn another_user_updated_the_folder() {
    let st = setup();
    let mut s = Settings::default();
    let mut first = st.updater();
    let mut second = st.updater();
    first.check_now(|| {});
    wait(&mut first, &mut s);
    first.act(Action::UpdateNow, &mut s, || {});
    wait(&mut first, &mut s);
    // The second program still runs the old version.
    second.check_now(|| {});
    wait(&mut second, &mut s);
    assert_eq!(second.screen(), &Screen::Installed { version: v("9.0.0"), already: true });
    assert!(second.act(Action::Restart, &mut s, || {}).restart);
}

#[test]
fn skip_later_and_the_check_box() {
    let st = setup();
    let mut s = Settings::default();
    let mut u = st.updater();
    u.check_now(|| {});
    wait(&mut u, &mut s);
    assert!(u.act(Action::CheckAtStart(false), &mut s, || {}).settings_changed);
    assert!(!s.check_updates);
    assert!(u.act(Action::Skip, &mut s, || {}).settings_changed);
    assert_eq!((s.skipped_version.as_deref(), u.screen()), (Some("9.0.0"), &Screen::Closed));
    // With the check switched off nothing happens at start.
    let mut u = st.updater();
    u.start(&s, 5_000_000, || {});
    assert!(!u.is_busy() && u.screen() == &Screen::Closed);
}

#[test]
fn blocked_and_failed() {
    let st = setup();
    let mut s = Settings::default();
    std::fs::write(st.root.path().join("no-updates.txt"), "").unwrap();
    let mut u = st.updater();
    u.start(&s, 1_000_000, || {});
    wait(&mut u, &mut s);
    assert_eq!((u.screen(), s.last_update_check), (&Screen::Closed, None), "automatic: silent");
    u.check_now(|| {});
    wait(&mut u, &mut s);
    let shown = u.view(true).unwrap();
    assert!(shown.lines[0].contains("no-updates.txt"), "{:?}", shown.lines);
    assert_eq!(labels(&shown), ["Open the download page", "Close"]);
    assert_eq!(u.act(Action::DownloadPage, &mut s, || {}).open_page, Some(DOWNLOAD_PAGE));
    u.ask_go_back();
    assert!(matches!(u.screen(), Screen::Blocked(_)));
    std::fs::remove_file(st.root.path().join("no-updates.txt")).unwrap();
    u.ask_go_back();
    assert!(matches!(u.screen(), Screen::Failed(t) if t.contains("no earlier version")));

    // A feed that cannot be read: silent when automatic, shown when asked.
    std::fs::remove_file(st.feed.path().join("feed.json")).unwrap();
    let mut u = st.updater();
    u.start(&s, 1_000_000, || {});
    wait(&mut u, &mut s);
    assert_eq!((u.screen(), s.last_update_check), (&Screen::Closed, Some(1_000_000)));
    u.check_now(|| {});
    wait(&mut u, &mut s);
    assert!(matches!(u.screen(), Screen::Failed(t) if t.contains("feed.json")), "{:?}", u.screen());

    // A damaged download is refused in the window.
    let st = setup();
    std::fs::write(st.feed.path().join("rvox-9.0.0-windows-x64.zip"), "damaged").unwrap();
    let mut u = st.updater();
    u.check_now(|| {});
    wait(&mut u, &mut s);
    u.act(Action::UpdateNow, &mut s, || {});
    wait(&mut u, &mut s);
    assert!(matches!(u.screen(), Screen::Failed(_)), "{:?}", u.screen());
    assert_eq!(st.exe_text(), "old program");
}

#[test]
fn newest_version_and_whats_new() {
    let st = setup();
    std::fs::write(st.feed.path().join("feed.json"), "[]").unwrap();
    let mut s = Settings::default();
    let mut u = st.updater();
    u.check_now(|| {});
    wait(&mut u, &mut s);
    assert_eq!(u.screen(), &Screen::UpToDate);
    assert_eq!(u.view(false).unwrap().check_at_start, Some(false));
    u.show_whats_new();
    let shown = u.view(true).unwrap();
    assert_eq!(shown.title, "What's new");
    assert!(shown.notes.iter().any(|n| n.version == "0.1.0"), "{:?}", shown.notes);
    assert!(shown.notes.iter().all(|n| Version::parse(&n.version).unwrap() <= v("0.1.0")), "only this version and older");
}

#[test]
fn a_program_in_versions_previous_offers_to_come_back() {
    let st = setup();
    let spare = st.root.path().join("versions/previous");
    std::fs::create_dir_all(&spare).unwrap();
    std::fs::write(spare.join("rvox.exe"), "spare program").unwrap();
    let mut s = Settings { check_updates: false, ..Settings::default() };
    let program = Program::at(&spare.join("rvox.exe"), v("0.1.0"));
    let mut u = Updater::new(Some(program), st.source(), true);
    u.start(&s, 1, || {});
    assert_eq!(u.screen(), &Screen::Restore);
    assert_eq!(labels(&u.view(true).unwrap()), ["Make it current", "Not now"]);
    u.check_now(|| {});
    assert_eq!(u.screen(), &Screen::Restore);
    u.act(Action::GoBack, &mut s, || {});
    assert_eq!(st.exe_text(), "spare program");
    assert!(matches!(u.screen(), Screen::WentBack { .. }), "{:?}", u.screen());
    // Restart starts the program in the program folder, not the spare one.
    let (exe, args) = u.restart_command(None).unwrap();
    assert_eq!((exe, args.len()), (st.root.path().join("rvox.exe"), 0));
}

#[test]
fn cancel_and_shutdown() {
    let st = setup();
    let mut s = Settings::default();
    let mut u = st.updater();
    u.shutdown();
    u.check_now(|| {});
    wait(&mut u, &mut s);
    u.act(Action::UpdateNow, &mut s, || {});
    u.act(Action::CancelDownload, &mut s, || {});
    wait(&mut u, &mut s);
    // The small download may be done before the cancel is seen; both ends are correct.
    assert!(matches!(u.screen(), Screen::Offered(_) | Screen::Installed { .. }), "{:?}", u.screen());
    u.shutdown();
}

#[test]
fn texts_of_the_window() {
    assert_eq!(size_text(75_006_638), "75 MB");
    assert_eq!(size_text(999_999), "1000 kB");
    assert_eq!(size_text(1), "1 kB");
    assert_eq!(progress_of(Stage::Downloading, 30_000_000, 75_000_000), (0.4, "Downloading: 30 MB of 75 MB".to_string()));
    assert_eq!(progress_of(Stage::Downloading, 1, 0).0, 0.0);
    assert_eq!(progress_of(Stage::Installing, 0, 0), (1.0, "Installing ...".to_string()));
    let running = v("0.1.0");
    let offer = Offer {
        current: running,
        version: v("0.2.0"),
        asset: rvox_update::Asset { url: String::new(), size: 5, sha256: String::new() },
        notes: vec![],
    };
    let shown = view(&Screen::Offered(offer.clone()), running, true, None, (0, 0)).unwrap();
    assert!(shown.lines.iter().any(|l| l.contains("no list of changes")));
    assert!(!shown.lines.iter().any(|l| l.contains(FEED_ENV)));
    for (stage, can_cancel) in [(Stage::Downloading, true), (Stage::Unpacking, true), (Stage::Installing, false)] {
        let shown = view(&Screen::Installing { offer: offer.clone(), stage }, running, true, None, (1, 5)).unwrap();
        assert_eq!(shown.buttons[0].enabled, can_cancel, "{stage:?}");
    }
    let back = view(&Screen::ConfirmGoBack { from: v("0.2.0"), to: Some(v("0.1.0")) }, running, true, None, (0, 0)).unwrap();
    assert!(back.lines[0].contains("0.2.0") && back.lines[0].contains("0.1.0"), "both versions are named");
    let already = view(&Screen::Installed { version: v("0.2.0"), already: true }, running, true, None, (0, 0)).unwrap();
    assert!(already.lines[0].contains("already"));
    assert_eq!(view(&Screen::Closed, running, true, None, (0, 0)), None);
    // Every button has a help topic.
    for screen in [
        Screen::Checking,
        Screen::Offered(offer.clone()),
        Screen::UpToDate,
        Screen::Blocked("x".into()),
        Screen::Failed("x".into()),
        Screen::Installing { offer, stage: Stage::Downloading },
        Screen::Installed { version: running, already: false },
        Screen::ConfirmGoBack { from: running, to: None },
        Screen::Restore,
        Screen::WentBack { now: None, not_offered: None },
        Screen::WhatsNew(vec![]),
    ] {
        for b in view(&screen, running, true, None, (0, 0)).unwrap().buttons {
            assert!(rvox_ui_help::topic(b.topic).is_some(), "no help topic {}", b.topic);
        }
    }
}

#[test]
fn restart_passes_the_dataset_as_a_path() {
    let program = Program::at(Path::new("some/folder/rvox.exe"), v("0.1.0"));
    let (exe, args) = restart_command(&program, Some(Path::new("data set")));
    assert_eq!(exe, Path::new("some/folder/rvox.exe"));
    assert_eq!(args[0], "--");
    let parsed = crate::cli::Cli::parse_from_args(std::iter::once(OsString::from("rvox")).chain(args)).unwrap();
    assert!(parsed.path.unwrap().ends_with("data set"));
    assert!(parsed.command.is_none());
}

#[test]
fn the_source_of_the_list() {
    assert!(Source::new(None).local_feed.is_none());
    assert!(Source::new(Some(OsString::new())).local_feed.is_none());
    assert_eq!(Source::new(Some("x.json".into())).local_feed, Some(PathBuf::from("x.json")));
    assert!(running_version() >= v("0.1.0"));
    assert!(now_seconds() > 1_700_000_000);
}

#[test]
fn the_commands() {
    let st = setup();
    let mut s = Settings::default();
    let run = |cmd, program: &Program, s: &mut Settings| {
        let mut out = Vec::new();
        let r = run_command(cmd, program, &st.source(), true, s, 1_000_000, &mut out);
        (r, String::from_utf8(out).unwrap())
    };
    let p = st.program();
    let (r, text) = run(UpdateCommand::Status, &p, &mut s);
    assert!(!r.unwrap());
    for part in ["Running version:   0.1.0", "Previous version:  none", "Updates:           possible", "nothing to go back to", "never"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let (r, text) = run(UpdateCommand::Check, &p, &mut s);
    assert!(r.unwrap());
    assert!(text.contains("Version 9.0.0 is available") && text.contains("- A new thing") && text.contains("rvox update install"), "{text}");
    assert_eq!(s.last_update_check, Some(1_000_000));
    assert_eq!(st.exe_text(), "old program", "check installs nothing");
    let (r, text) = run(UpdateCommand::Revert, &p, &mut s);
    assert!(r.is_err(), "{text}");
    let (r, text) = run(UpdateCommand::Install, &p, &mut s);
    r.unwrap();
    assert!(text.contains("Version 9.0.0 is installed") && text.contains("rvox update revert"), "{text}");
    assert_eq!(st.exe_text(), "rvox.exe of 9.0.0");
    let (_, text) = run(UpdateCommand::Status, &p, &mut s);
    assert!(text.contains("Installed version: 9.0.0") && text.contains("Going back:        possible"), "{text}");
    let (r, text) = run(UpdateCommand::Revert, &Program::at(&p.layout.exe(), v("9.0.0")), &mut s);
    assert!(r.unwrap(), "{text}");
    assert!(text.contains("is the current version again"), "{text}");
    assert_eq!(s.skipped_version.as_deref(), Some("9.0.0"));
    assert_eq!(st.exe_text(), "old program");
    // Turned off: a check gives the reason and the page; install is an error.
    std::fs::write(st.root.path().join("no-updates.txt"), "").unwrap();
    let (r, text) = run(UpdateCommand::Check, &p, &mut s);
    assert!(!r.unwrap());
    assert!(text.contains("no-updates.txt") && text.contains(DOWNLOAD_PAGE), "{text}");
    assert!(run(UpdateCommand::Install, &p, &mut s).0.is_err());
    assert_eq!(ago(100, 100), "less than a day ago");
    assert_eq!(ago(0, 86_400), "1 day ago");
    assert_eq!(ago(0, 3 * 86_400 + 5), "3 days ago");
}
