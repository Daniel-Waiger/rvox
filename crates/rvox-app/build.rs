//! Puts the program icon and the version information into `rvox.exe` (Windows only).
//!
//! `tools/make_icon.py` draws `assets/rvox.ico`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/rvox.ico");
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
