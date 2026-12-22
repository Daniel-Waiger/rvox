//! Playing an exported movie in the web browser.
//!
//! Windows Media Player cannot play video in some Remote Desktop sessions
//! (it reports a misleading "sound device" error), while every browser plays
//! H.264 MP4 files. RVox therefore writes a tiny HTML page that embeds the
//! movie and opens that page with the system's default browser.

use std::path::{Path, PathBuf};

/// True when browsers can play this movie file (MP4 / WebM; not AVI).
pub fn browser_can_play(movie: &Path) -> bool {
    movie
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["mp4", "m4v", "webm"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// `file:///` URL for an absolute path (percent-encoded UTF-8).
pub fn file_url(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    // Extended-length prefix (\\?\C:\...) is not understood by browsers.
    let s = s.strip_prefix("//?/").unwrap_or(&s);
    let mut out = String::from(if s.starts_with("//") { "file:" } else { "file:///" });
    for b in s.trim_start_matches('/').bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' | b'(' | b')' | b'!' | b',' | b'+' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    if s.starts_with("//") {
        // UNC path: file://server/share/...
        out = format!("file://{}", &out["file:".len()..]);
    }
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The HTML page that plays `movie`.
pub fn player_html(movie: &Path) -> String {
    let name = movie.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "movie".into());
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>{title}</title>\n<style>\n\
         html,body{{margin:0;height:100%;background:#111;color:#bbb;font:13px system-ui,Segoe UI,sans-serif}}\n\
         body{{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px}}\n\
         video{{max-width:100vw;max-height:calc(100vh - 40px);background:#000}}\n\
         </style></head><body>\n\
         <video src=\"{url}\" controls autoplay loop muted playsinline></video>\n\
         <div>{path}</div>\n</body></html>\n",
        title = html_escape(&name),
        url = html_escape(&file_url(movie)),
        path = html_escape(&movie.to_string_lossy()),
    )
}

/// Write the player page for `movie` into `dir` and return its path.
pub fn write_player_page(movie: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    let movie = std::path::absolute(movie)?;
    std::fs::create_dir_all(dir)?;
    let stem = movie.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "movie".into());
    let safe: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(60).collect();
    let page = dir.join(format!("rvox_play_{safe}.html"));
    std::fs::write(&page, player_html(&movie))?;
    Ok(page)
}

/// Folder for generated player pages.
pub fn player_dir() -> PathBuf {
    std::env::temp_dir().join("rvox-player")
}

/// Open `path` (a file or folder) with the system's default application.
pub fn open_with_default_app(path: &Path) -> std::io::Result<()> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(path);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.spawn().map(|_| ())
}

/// Show `file` selected in the file manager.
pub fn show_in_folder(file: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(file);
        std::process::Command::new("explorer").arg(arg).spawn().map(|_| ())
    } else {
        open_with_default_app(file.parent().unwrap_or(Path::new(".")))
    }
}

/// Play `movie` in the default web browser. Returns the page that was opened.
pub fn play_in_browser(movie: &Path) -> Result<PathBuf, String> {
    if !movie.is_file() {
        return Err(format!("{} does not exist", movie.display()));
    }
    if !browser_can_play(movie) {
        return Err(format!(
            "web browsers cannot play {} files; export the movie as MP4 instead",
            movie.extension().and_then(|e| e.to_str()).unwrap_or("this kind of")
        ));
    }
    let page = write_player_page(movie, &player_dir()).map_err(|e| format!("could not write the player page: {e}"))?;
    open_with_default_app(&page).map_err(|e| format!("could not start the web browser: {e}"))?;
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_encoded() {
        assert_eq!(file_url(Path::new(r"C:\Data\my movie #1 (a).mp4")), "file:///C:/Data/my%20movie%20%231%20(a).mp4");
        assert_eq!(file_url(Path::new(r"\\server\share\x y.mp4")), "file://server/share/x%20y.mp4");
        assert_eq!(file_url(Path::new(r"\\?\C:\a\b.mp4")), "file:///C:/a/b.mp4");
        assert!(file_url(Path::new("C:/d/\u{5d3}.mp4")).contains("%D7%93"));
    }

    #[test]
    fn page_embeds_the_movie_and_escapes_names() {
        let html = player_html(Path::new(r"C:\x\a&b <c>.mp4"));
        assert!(html.contains("<video src=\"file:///C:/x/a%26b%20%3Cc%3E.mp4\""), "{html}");
        assert!(html.contains("<title>a&amp;b &lt;c&gt;.mp4</title>"));
        assert!(browser_can_play(Path::new("a.MP4")) && !browser_can_play(Path::new("a.avi")));
    }

    #[test]
    fn page_is_written_and_avi_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let movie = dir.path().join("my clip.mp4");
        std::fs::write(&movie, b"x").unwrap();
        let page = write_player_page(&movie, &dir.path().join("pages")).unwrap();
        assert!(page.file_name().unwrap().to_string_lossy().starts_with("rvox_play_my_clip"));
        assert!(std::fs::read_to_string(&page).unwrap().contains("my%20clip.mp4"));
        let avi = dir.path().join("a.avi");
        std::fs::write(&avi, b"x").unwrap();
        assert!(play_in_browser(&avi).unwrap_err().contains("MP4"));
        assert!(play_in_browser(&dir.path().join("missing.mp4")).is_err());
    }
}
