//! The log of a program that dies without a warning is on the disk and says that the run did not
//! end normally. The test starts itself as a child process.

use rvox_session::{STEP, init_logging, runlog};

const CHILD: &str = "RVOX_TEST_CHILD";

#[test]
fn the_log_survives_an_abort() {
    if let Some(dir) = std::env::var_os(CHILD) {
        let path = init_logging(Some(std::path::Path::new(&dir)), log::LevelFilter::Info).unwrap();
        log::info!(target: "run", "{}", runlog::WINDOW_MARK);
        log::info!(target: STEP, "last step before the end");
        assert!(runlog::is_running(&path));
        std::process::abort();
    }
    let d = tempfile::tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let out = std::process::Command::new(exe).args(["the_log_survives_an_abort", "--exact", "--nocapture"]).env(CHILD, d.path()).output().unwrap();
    assert!(!out.status.success(), "the child was to abort");
    let log = runlog::runs(d.path()).pop().expect("a run log").path;
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.contains("STEP  last step before the end"), "{text}");
    assert!(!runlog::ended_normally(&log) && !runlog::is_running(&log));
    assert_eq!(runlog::failed_run(d.path(), None), Some(log));
}

#[cfg(windows)]
#[test]
fn a_windows_exception_leaves_a_line() {
    const CRASH: &str = "RVOX_TEST_AV";
    if let Some(dir) = std::env::var_os(CRASH) {
        init_logging(Some(std::path::Path::new(&dir)), log::LevelFilter::Info).unwrap();
        // SAFETY: none. The write to an address without memory is the point of the test.
        unsafe { std::ptr::write_volatile(std::hint::black_box(8 as *mut u8), 1) };
        unreachable!();
    }
    let d = tempfile::tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let out = std::process::Command::new(exe).args(["a_windows_exception_leaves_a_line", "--exact", "--nocapture"]).env(CRASH, d.path()).output().unwrap();
    assert!(!out.status.success());
    let log = runlog::runs(d.path()).pop().expect("a run log").path;
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.contains("CRASH Windows exception 0xC0000005 (access violation) at "), "{text}");
}
