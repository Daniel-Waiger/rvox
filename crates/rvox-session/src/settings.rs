//! Per-user settings (`settings.json`).

use crate::util::{atomic_write, merge_over_default};
use directories::ProjectDirs;
use rvox_core::{Error, LoadOptions, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// File name of the settings file inside the config dir.
pub const SETTINGS_FILE: &str = "settings.json";
/// Corrupt settings files are renamed to this.
pub const SETTINGS_BAD_FILE: &str = "settings.bad.json";
/// Maximum number of recent files kept.
pub const MAX_RECENT: usize = 20;

/// The folder of the settings file in place of the one of the user (tests, tours, a second
/// installation).
pub const ENV_DIR: &str = "RVOX_SETTINGS_DIR";
/// The folder of the volume cache in place of that of the settings (tests, tours).
pub const ENV_CACHE_DIR: &str = "RVOX_CACHE_DIR";

/// GPU backend preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuBackend {
    #[default]
    Auto,
    Vulkan,
    Dx12,
}

impl GpuBackend {
    /// `"auto" | "vulkan" | "dx12"`.
    pub fn as_str(self) -> &'static str {
        match self {
            GpuBackend::Auto => "auto",
            GpuBackend::Vulkan => "vulkan",
            GpuBackend::Dx12 => "dx12",
        }
    }
}

/// Window geometry in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self { width: 1440.0, height: 900.0, x: None, y: None, maximized: false }
    }
}

/// User settings. Every field has a default; unknown fields are ignored on load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Most recent first.
    pub recent_files: Vec<PathBuf>,
    pub last_open_folder: Option<PathBuf>,
    pub gpu_backend: GpuBackend,
    /// Overrides the default cache location.
    pub cache_dir: Option<PathBuf>,
    /// Cache size limit in bytes (default 50 GB).
    pub cache_limit_bytes: u64,
    pub load_options: LoadOptions,
    pub ui_scale: f32,
    pub window: WindowState,
    /// Render quality while the camera moves.
    pub interactive_quality: f32,
    /// Render quality once the camera is at rest.
    pub final_quality: f32,
    /// Look for a new version of the program once a day.
    pub check_updates: bool,
    /// The version the user chose to skip, such as `"0.2.0"`.
    pub skipped_version: Option<String>,
    /// When the program looked for a new version last, seconds since 1970.
    pub last_update_check: Option<u64>,
    /// The palette of the interface: "standard", "colour-blind-safe", "high-contrast" or "grey".
    pub palette: String,
    /// The folds of the panels that the user opened.
    pub open_folds: Vec<String>,
    /// Folders of analysis projects, most recent first.
    pub recent_projects: Vec<PathBuf>,
    /// All cards of the model of the window's card work on a prediction of a whole scan.
    pub all_cards: bool,
    /// Tiles that a card has at a time in such a run.
    pub tiles: u32,
    /// The colours in the 3-D view have 1 voxel for at least this many on each axis.
    pub overlay_factor: u32,
    /// Wait for the refresh of the screen after each picture of the window.
    pub wait_for_screen: bool,
    /// The computer for which the user answered the offer of the system check. `None`: never.
    pub checked_system: Option<String>,
}

/// Maximum number of recent analysis projects kept.
pub const MAX_RECENT_PROJECTS: usize = 10;

impl Default for Settings {
    fn default() -> Self {
        Self {
            recent_files: Vec::new(),
            last_open_folder: None,
            gpu_backend: GpuBackend::Auto,
            cache_dir: None,
            cache_limit_bytes: 50 * 1024 * 1024 * 1024,
            load_options: LoadOptions::default(),
            ui_scale: 1.0,
            window: WindowState::default(),
            interactive_quality: 0.5,
            final_quality: 1.0,
            check_updates: true,
            skipped_version: None,
            last_update_check: None,
            palette: "standard".into(),
            open_folds: Vec::new(),
            recent_projects: Vec::new(),
            all_cards: true,
            tiles: 3,
            overlay_factor: 1,
            wait_for_screen: true,
            checked_system: None,
        }
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase().replace('/', "\\") == b.to_string_lossy().to_lowercase().replace('/', "\\")
    } else {
        a == b
    }
}

impl Settings {
    /// Per-user config directory (`directories`, app name `rvox`), if known.
    /// [`ENV_DIR`] instead when it is set.
    pub fn default_dir() -> Option<PathBuf> {
        if let Some(d) = std::env::var_os(ENV_DIR).filter(|d| !d.is_empty()) {
            return Some(PathBuf::from(d));
        }
        ProjectDirs::from("", "", "rvox").map(|d| d.config_dir().to_path_buf())
    }

    /// The user has a settings file: RVox ran here before.
    pub fn file_exists() -> bool {
        Self::default_dir().is_some_and(|d| d.join(SETTINGS_FILE).exists())
    }

    /// The folder of the volume cache: [`ENV_CACHE_DIR`], that of the settings, or `usual`.
    pub fn cache_folder(&self, usual: Option<PathBuf>) -> Option<PathBuf> {
        let asked = std::env::var_os(ENV_CACHE_DIR).filter(|d| !d.is_empty()).map(PathBuf::from);
        asked.or_else(|| self.cache_dir.clone()).or(usual)
    }

    /// Load from the per-user config dir; defaults if unavailable.
    pub fn load() -> Settings {
        match Self::default_dir() {
            Some(d) => Self::load_from(&d),
            None => Settings::default(),
        }
    }

    /// Save to the per-user config dir.
    pub fn save(&self) -> Result<()> {
        let d = Self::default_dir().ok_or_else(|| Error::other("no per-user config directory available"))?;
        self.save_to(&d)
    }

    /// Load `settings.json` from `dir`. Never fails: missing file -> defaults;
    /// corrupt file -> renamed to `settings.bad.json`, logged, defaults.
    pub fn load_from(dir: &Path) -> Settings {
        let path = dir.join(SETTINGS_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("cannot read settings {}: {e}", path.display());
                }
                return Settings::default();
            }
        };
        let parsed = serde_json::from_str::<Value>(&text)
            .map_err(|e| e.to_string())
            .and_then(|v| if v.is_object() { Ok(v) } else { Err("not a JSON object".to_string()) })
            .and_then(|v| merge_over_default::<Settings>(&v, "settings").map_err(|e| e.to_string()));
        match parsed {
            Ok(mut s) => {
                s.sanitize();
                s
            }
            Err(msg) => {
                let bad = dir.join(SETTINGS_BAD_FILE);
                let _ = std::fs::remove_file(&bad);
                match std::fs::rename(&path, &bad) {
                    Ok(()) => log::error!("corrupt settings ({msg}); moved to {}", bad.display()),
                    Err(e) => log::error!("corrupt settings ({msg}); could not move aside: {e}"),
                }
                Settings::default()
            }
        }
    }

    /// Save `settings.json` into `dir` (created if needed), atomically.
    pub fn save_to(&self, dir: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(|e| Error::other(e.to_string()))?;
        atomic_write(&dir.join(SETTINGS_FILE), text.as_bytes())
    }

    /// Put `path` at the front of the recent list (case-insensitive de-dup on
    /// Windows), capped at [`MAX_RECENT`].
    pub fn add_recent(&mut self, path: impl Into<PathBuf>) {
        let p = path.into();
        self.recent_files.retain(|r| !same_path(r, &p));
        self.recent_files.insert(0, p);
        self.recent_files.truncate(MAX_RECENT);
    }

    /// Put the folder of an analysis project at the front of its list.
    pub fn add_recent_project(&mut self, folder: &Path) {
        self.recent_projects.retain(|r| !same_path(r, folder));
        self.recent_projects.insert(0, folder.to_path_buf());
        self.recent_projects.truncate(MAX_RECENT_PROJECTS);
    }

    /// Remove one entry (e.g. a file that no longer exists).
    pub fn remove_recent(&mut self, path: &Path) {
        self.recent_files.retain(|r| !same_path(r, path));
    }

    fn sanitize(&mut self) {
        let mut seen: Vec<PathBuf> = Vec::new();
        for p in std::mem::take(&mut self.recent_files) {
            if !seen.iter().any(|s| same_path(s, &p)) {
                seen.push(p);
            }
        }
        seen.truncate(MAX_RECENT);
        self.recent_files = seen;
        if !self.ui_scale.is_finite() || self.ui_scale <= 0.0 {
            self.ui_scale = 1.0;
        }
        self.ui_scale = self.ui_scale.clamp(0.5, 4.0);
        self.tiles = self.tiles.clamp(1, 8);
        self.overlay_factor = self.overlay_factor.clamp(1, 8);
        for q in [&mut self.interactive_quality, &mut self.final_quality] {
            if !q.is_finite() || *q <= 0.0 {
                *q = 1.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let s = Settings::load_from(d.path());
        assert_eq!(s, Settings::default());
        assert_eq!(s.cache_limit_bytes, 50 << 30);
        let mut s2 = s.clone();
        s2.gpu_backend = GpuBackend::Dx12;
        s2.add_recent("C:/a/b");
        s2.window.width = 800.0;
        s2.save_to(d.path()).unwrap();
        assert_eq!(Settings::load_from(d.path()), s2);
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
        assert!(std::fs::read_to_string(d.path().join(SETTINGS_FILE)).unwrap().contains("\"dx12\""));
    }

    #[test]
    fn the_look_and_the_recent_projects_are_kept() {
        let d = tempfile::tempdir().unwrap();
        // A file of version 0.3 has none of these fields.
        std::fs::write(d.path().join(SETTINGS_FILE), r#"{"ui_scale": 1.0}"#).unwrap();
        let mut s = Settings::load_from(d.path());
        assert_eq!((s.palette.as_str(), s.open_folds.len(), s.recent_projects.len()), ("standard", 0, 0));
        // Nor those of the system check: they keep the way of before, and the check is offered.
        assert_eq!((s.all_cards, s.tiles, s.overlay_factor, s.wait_for_screen, &s.checked_system), (true, 3, 1, true, &None));
        s.palette = "grey".into();
        s.open_folds = vec!["advanced.render".into()];
        for i in 0..12 {
            s.add_recent_project(Path::new(&format!("p/{i}")));
        }
        s.add_recent_project(Path::new("p/5"));
        assert_eq!((s.recent_projects.len(), &s.recent_projects[0]), (MAX_RECENT_PROJECTS, &PathBuf::from("p/5")));
        s.save_to(d.path()).unwrap();
        assert_eq!(Settings::load_from(d.path()), s);
    }

    #[test]
    fn update_settings_and_a_file_of_an_older_version() {
        let d = tempfile::tempdir().unwrap();
        // A settings file of version 0.1.1 has none of the update fields.
        std::fs::write(d.path().join(SETTINGS_FILE), r#"{"ui_scale": 1.5, "final_quality": 2.0}"#).unwrap();
        let mut s = Settings::load_from(d.path());
        assert_eq!((s.ui_scale, s.check_updates, s.skipped_version.clone(), s.last_update_check), (1.5, true, None, None));
        s.check_updates = false;
        s.skipped_version = Some("0.3.0".into());
        s.last_update_check = Some(1_800_000_000);
        s.save_to(d.path()).unwrap();
        assert_eq!(Settings::load_from(d.path()), s);
        // A bad value of one field does not lose the others.
        std::fs::write(d.path().join(SETTINGS_FILE), r#"{"check_updates": false, "last_update_check": "never", "skipped_version": null}"#).unwrap();
        let s = Settings::load_from(d.path());
        assert_eq!((s.check_updates, s.last_update_check, s.skipped_version), (false, None, None));
    }

    #[test]
    fn partial_and_invalid_fields() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(SETTINGS_FILE), r#"{"ui_scale": 2.0, "gpu_backend": "metal", "extra": 1}"#).unwrap();
        let s = Settings::load_from(d.path());
        assert_eq!(s.ui_scale, 2.0);
        assert_eq!(s.gpu_backend, GpuBackend::Auto);
        assert!(!d.path().join(SETTINGS_BAD_FILE).exists());
    }

    #[test]
    fn corrupt_file_recovered() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(SETTINGS_FILE), "{ not json").unwrap();
        assert_eq!(Settings::load_from(d.path()), Settings::default());
        assert!(d.path().join(SETTINGS_BAD_FILE).exists());
        assert!(!d.path().join(SETTINGS_FILE).exists());
        std::fs::write(d.path().join(SETTINGS_FILE), "[]").unwrap();
        assert_eq!(Settings::load_from(d.path()), Settings::default());
        assert_eq!(std::fs::read_to_string(d.path().join(SETTINGS_BAD_FILE)).unwrap(), "[]");
    }

    #[test]
    fn recent_order_cap_dedup() {
        let mut s = Settings::default();
        s.add_recent("a");
        s.add_recent("b");
        s.add_recent("a");
        assert_eq!(s.recent_files, vec![PathBuf::from("a"), PathBuf::from("b")]);
        if cfg!(windows) {
            s.add_recent("B");
            assert_eq!(s.recent_files, vec![PathBuf::from("B"), PathBuf::from("a")]);
        }
        for i in 0..50 {
            s.add_recent(format!("f{i}"));
        }
        assert_eq!(s.recent_files.len(), MAX_RECENT);
        assert_eq!(s.recent_files[0], PathBuf::from("f49"));
        s.remove_recent(Path::new("f49"));
        assert_eq!(s.recent_files[0], PathBuf::from("f48"));
    }
}
