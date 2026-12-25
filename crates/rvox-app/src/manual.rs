//! Opening the user manual in the web browser, at the page of a help topic.
//!
//! The manual is a folder of HTML pages with `index.html` as the start page. RVox looks for it in
//! this order: the environment variable `RVOX_MANUAL_DIR`, the folder `manual` next to the
//! program, and `docs/manual` two folders above the program (the developer layout).
//! A file URL with a `#fragment` cannot be given to the Windows shell directly, so RVox writes a
//! tiny page that redirects to `index.html#<topic>` and opens that page.

use crate::player::{file_url, open_with_default_app};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Name of the environment variable that names the manual folder.
pub const ENV_VAR: &str = "RVOX_MANUAL_DIR";
/// Online copy of the manual, used when no local manual is found.
pub const ONLINE_URL: &str = "https://github.com/Daniel-Waiger/rvox/tree/main/docs/manual";

/// The folders to try, in order.
pub fn candidate_dirs(env: Option<&OsStr>, exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(e) = env.filter(|e| !e.is_empty()) {
        v.push(PathBuf::from(e));
    }
    if let Some(d) = exe_dir {
        v.push(d.join("manual"));
        v.push(d.join("..").join("..").join("docs").join("manual"));
    }
    v
}

/// The first candidate folder that holds an `index.html`, or the list of the folders that were tried.
pub fn find_manual_dir(env: Option<&OsStr>, exe_dir: Option<&Path>) -> Result<PathBuf, Vec<PathBuf>> {
    let tried = candidate_dirs(env, exe_dir);
    tried.iter().find(|d| d.join("index.html").is_file()).cloned().ok_or(tried)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `index.html` URL of the manual, with `#anchor` when `topic` is not empty.
pub fn manual_url(dir: &Path, topic: &str) -> String {
    let base = file_url(&std::path::absolute(dir.join("index.html")).unwrap_or_else(|_| dir.join("index.html")));
    if topic.is_empty() { base } else { format!("{base}#{topic}") }
}

/// The page that sends the browser to `url`.
pub fn redirect_html(url: &str) -> String {
    let u = html_escape(url);
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>RVox manual</title>\n\
         <meta http-equiv=\"refresh\" content=\"0; url={u}\">\n\
         <script>location.replace(\"{js}\");</script></head>\n\
         <body><p>Opening the RVox manual. If nothing happens, <a href=\"{u}\">click here</a>.</p></body></html>\n",
        js = url.replace('\\', "\\\\").replace('"', "\\\""),
    )
}

/// Write the redirect page for `url` into `dir` and return its path.
pub fn write_redirect_page(url: &str, dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let page = dir.join("rvox_manual_redirect.html");
    std::fs::write(&page, redirect_html(url))?;
    Ok(page)
}

/// Result of [`open_manual`].
#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    /// The local manual was opened (the URL that was shown).
    Local(String),
    /// No local manual: the online copy was opened. Holds the folders that were tried.
    Online(Vec<PathBuf>),
}

/// Open the manual at `topic` (`""` = start page).
pub fn open_manual(topic: &str) -> Result<Opened, String> {
    let env = std::env::var_os(ENV_VAR);
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    match find_manual_dir(env.as_deref(), exe_dir.as_deref()) {
        Ok(dir) => {
            let url = manual_url(&dir, topic);
            let page = write_redirect_page(&url, &std::env::temp_dir().join("rvox-manual")).map_err(|e| format!("could not write the manual page: {e}"))?;
            open_with_default_app(&page).map_err(|e| format!("could not start the web browser: {e}"))?;
            Ok(Opened::Local(url))
        }
        Err(tried) => {
            open_url(ONLINE_URL).map_err(|e| format!("could not start the web browser: {e}"))?;
            Ok(Opened::Online(tried))
        }
    }
}

/// Open an address in the default web browser.
pub(crate) fn open_url(url: &str) -> std::io::Result<()> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(url);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn().map(|_| ())
}

/// Status-bar text for a manual that was not found locally.
pub fn not_found_message(tried: &[PathBuf]) -> String {
    let list: Vec<String> = tried.iter().map(|p| p.display().to_string()).collect();
    if list.is_empty() {
        format!("The user manual is not installed. Opened the online manual. Set {ENV_VAR} to a manual folder.")
    } else {
        format!("The user manual is not installed. No index.html in: {}. Opened the online manual instead.", list.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual_in(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html></html>").unwrap();
    }

    #[test]
    fn env_variable_comes_first() {
        let t = tempfile::tempdir().unwrap();
        let env_dir = t.path().join("env manual");
        let exe_dir = t.path().join("bin");
        manual_in(&env_dir);
        manual_in(&exe_dir.join("manual"));
        assert_eq!(find_manual_dir(Some(env_dir.as_os_str()), Some(&exe_dir)).unwrap(), env_dir);
    }

    #[test]
    fn folder_next_to_the_exe() {
        let t = tempfile::tempdir().unwrap();
        let exe_dir = t.path().join("bin");
        manual_in(&exe_dir.join("manual"));
        assert_eq!(find_manual_dir(None, Some(&exe_dir)).unwrap(), exe_dir.join("manual"));
        // An env folder without index.html is skipped.
        let empty = t.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(find_manual_dir(Some(empty.as_os_str()), Some(&exe_dir)).unwrap(), exe_dir.join("manual"));
    }

    #[test]
    fn developer_layout() {
        let t = tempfile::tempdir().unwrap();
        let exe_dir = t.path().join("target").join("debug");
        std::fs::create_dir_all(&exe_dir).unwrap();
        manual_in(&t.path().join("docs").join("manual"));
        let found = find_manual_dir(None, Some(&exe_dir)).unwrap();
        assert!(found.ends_with("manual") && found.join("index.html").is_file());
    }

    #[test]
    fn not_found_lists_the_folders() {
        let t = tempfile::tempdir().unwrap();
        let exe_dir = t.path().join("bin");
        let tried = find_manual_dir(Some(OsStr::new("Z:/nowhere")), Some(&exe_dir)).unwrap_err();
        assert_eq!(tried.len(), 3);
        let msg = not_found_message(&tried);
        assert!(msg.contains("nowhere") && msg.contains("manual") && msg.contains("online"), "{msg}");
        assert_eq!(find_manual_dir(None, None).unwrap_err().len(), 0);
    }

    #[test]
    fn redirect_page_has_the_anchor() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("my manual");
        manual_in(&dir);
        let url = manual_url(&dir, "render.quality");
        assert!(url.starts_with("file:///") && url.ends_with("index.html#render.quality"), "{url}");
        assert!(url.contains("my%20manual"));
        let html = redirect_html(&url);
        assert!(html.contains("#render.quality"));
        assert!(html.contains("http-equiv=\"refresh\"") && html.contains("location.replace"));
        let page = write_redirect_page(&url, &t.path().join("pages")).unwrap();
        assert!(std::fs::read_to_string(page).unwrap().contains("index.html#render.quality"));
        assert!(!manual_url(&dir, "").contains('#'));
    }
}
