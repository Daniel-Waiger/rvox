//! Puts the program icon and the version information into `rvox.exe` (Windows only).
//!
//! `tools/make_icon.py` draws `assets/rvox.ico`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/rvox.ico");
    // The commit that the program is built from, for the first line of the run log.
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    // Build again after a commit or a change of branch (the reflog changes with both).
    if let Ok(out) = std::process::Command::new("git").args(["rev-parse", "--git-path", "logs/HEAD"]).output()
        && out.status.success()
    {
        println!("cargo:rerun-if-changed={}", String::from_utf8_lossy(&out.stdout).trim());
    }
    let commit = std::env::var("GITHUB_SHA").ok().or_else(|| {
        let out = std::process::Command::new("git").args(["rev-parse", "HEAD"]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    });
    let short: String = commit.unwrap_or_default().trim().chars().take(9).collect();
    println!("cargo:rustc-env=RVOX_BUILD={}", if short.is_empty() { "unknown" } else { &short });
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/rvox.ico");
        res.set("ProductName", "RVox");
        res.set("FileDescription", "RVox");
        res.set("OriginalFilename", "rvox.exe");
        // The program still works without the icon, so a missing resource
        // compiler must not stop the build.
        if let Err(e) = res.compile() {
            println!("cargo:warning=rvox.exe gets no icon: {e}");
        }
    }
}
