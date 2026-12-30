//! Support diagnostics report.

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// One GPU adapter as reported by the app (plain strings; no wgpu dependency).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdapterSummary {
    pub name: String,
    pub backend: String,
    /// e.g. "DiscreteGpu", "IntegratedGpu", "VirtualGpu", "Cpu", "Other".
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
    pub selected: bool,
}

impl AdapterSummary {
    /// True for software rasterisers (Basic Render Driver, llvmpipe, SwiftShader, CPU type).
    pub fn is_software(&self) -> bool {
        let n = self.name.to_lowercase();
        let t = self.device_type.to_lowercase();
        t == "cpu"
            || t.contains("software")
            || n.contains("basic render")
            || n.contains("llvmpipe")
            || n.contains("swiftshader")
            || n.contains("software")
    }
}

/// Environment report for support e-mails.
#[derive(Clone, Debug, Default)]
pub struct Diagnostics {
    pub app_version: String,
    pub os: String,
    pub cpu_threads: usize,
    /// `None` when the system does not tell it.
    pub total_memory_bytes: Option<u64>,
    pub remote_session: bool,
    pub session_name: Option<String>,
    pub adapters: Vec<AdapterSummary>,
    /// What the system check found: name and value of each part. Filled by the program.
    pub system: Vec<(String, String)>,
    pub cache_dir: Option<PathBuf>,
    pub cache_bytes: u64,
    pub log_path: Option<PathBuf>,
    pub notes: Vec<String>,
}

/// True when running inside a Remote Desktop session.
pub fn is_remote_session() -> bool {
    rvox_system::is_remote()
}

fn session_name() -> Option<String> {
    std::env::var("SESSIONNAME").ok().filter(|s| !s.is_empty())
}

/// Total size in bytes of all files under `dir` (0 if missing). Best effort.
pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

/// Warnings about known trouble for the given adapters / session type.
pub fn compute_notes(adapters: &[AdapterSummary], remote_session: bool) -> Vec<String> {
    let mut notes = Vec::new();
    if adapters.is_empty() {
        notes.push("No GPU adapter was found. Rendering needs a Vulkan or DirectX 12 capable GPU; install or update the graphics driver.".into());
    } else if adapters.iter().all(|a| a.is_software()) {
        notes.push(
            "Only a software renderer (e.g. Microsoft Basic Render Driver / CPU adapter) is available, so rendering will be very slow or fail. Install the GPU vendor's driver.".into(),
        );
    } else if let Some(a) = adapters.iter().find(|a| a.selected && a.is_software()) {
        notes.push(format!("The selected adapter '{}' is a software renderer; a hardware GPU is available - choose it for speed.", a.name));
    }
    if remote_session {
        notes.push("Running in a Remote Desktop (RDP) session: Windows usually hides the real GPU there and offers only the Basic Render Driver. Use the physical console, enable GPU rendering for remote sessions in Group Policy, or use a remote tool that keeps the GPU.".into());
    }
    notes
}

impl Diagnostics {
    /// Gather system information. `adapters` comes from the app (wgpu);
    /// `cache_dir` is scanned for its size.
    pub fn collect(adapters: Vec<AdapterSummary>, cache_dir: Option<&Path>, log_path: Option<&Path>) -> Self {
        let remote = is_remote_session();
        let notes = compute_notes(&adapters, remote);
        Self {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            os: crate::os::machine().os,
            cpu_threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
            total_memory_bytes: crate::os::total_memory(),
            remote_session: remote,
            session_name: session_name(),
            adapters,
            system: Vec::new(),
            cache_bytes: cache_dir.map(dir_size).unwrap_or(0),
            cache_dir: cache_dir.map(Path::to_path_buf),
            log_path: log_path.map(Path::to_path_buf).or_else(crate::logging::log_path),
            notes,
        }
    }

    /// Readable plain-text report.
    pub fn to_text(&self) -> String {
        let mb = |b: u64| format!("{:.1} MB", b as f64 / 1_048_576.0);
        let show = |p: &Option<PathBuf>| p.as_ref().map_or("-".to_string(), |p| p.display().to_string());
        let mut s = String::new();
        let _ = writeln!(s, "RVox diagnostics\n================");
        let _ = writeln!(s, "Version:        {}", self.app_version);
        let _ = writeln!(s, "OS:             {}", self.os);
        let _ = writeln!(s, "CPU threads:    {}", self.cpu_threads);
        match self.total_memory_bytes {
            Some(b) => {
                let _ = writeln!(s, "Memory:         {:.1} GB", b as f64 / 1_073_741_824.0);
            }
            None => {
                let _ = writeln!(s, "Memory:         unknown");
            }
        }
        let _ = writeln!(
            s,
            "Remote session: {}{}",
            if self.remote_session { "yes" } else { "no" },
            self.session_name.as_deref().map(|n| format!(" ({n})")).unwrap_or_default()
        );
        let _ = writeln!(s, "Cache:          {} ({})", show(&self.cache_dir), mb(self.cache_bytes));
        let _ = writeln!(s, "Log file:       {}", show(&self.log_path));
        let _ = writeln!(s, "\nGPU adapters ({}):", self.adapters.len());
        for (i, a) in self.adapters.iter().enumerate() {
            let _ = writeln!(
                s,
                "  [{i}]{} {} | backend {} | type {} | driver {} {}",
                if a.selected { " *selected*" } else { "" },
                a.name,
                a.backend,
                a.device_type,
                a.driver,
                a.driver_info
            );
        }
        if !self.system.is_empty() {
            let _ = writeln!(s, "\nThis computer (System check):");
            for (name, value) in &self.system {
                let _ = writeln!(s, "  {name}: {value}");
            }
        }
        if self.notes.is_empty() {
            let _ = writeln!(s, "\nNotes: none");
        } else {
            let _ = writeln!(s, "\nNotes:");
            for n in &self.notes {
                let _ = writeln!(s, "  - {n}");
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ad(name: &str, ty: &str, sel: bool) -> AdapterSummary {
        AdapterSummary { name: name.into(), backend: "Dx12".into(), device_type: ty.into(), driver: "d".into(), driver_info: "1".into(), selected: sel }
    }

    #[test]
    fn software_only_notes() {
        let n = compute_notes(&[ad("Microsoft Basic Render Driver", "Cpu", true)], false);
        assert_eq!(n.len(), 1);
        assert!(n[0].contains("software"));
        let n = compute_notes(&[ad("Some CPU", "Cpu", true), ad("llvmpipe", "Other", false)], true);
        assert_eq!(n.len(), 2);
        assert!(n[1].contains("Remote Desktop"));
        assert!(compute_notes(&[], false)[0].contains("No GPU"));
        assert!(compute_notes(&[ad("RTX 4090", "DiscreteGpu", true)], false).is_empty());
        let n = compute_notes(&[ad("RTX", "DiscreteGpu", false), ad("Microsoft Basic Render Driver", "Cpu", true)], false);
        assert_eq!(n.len(), 1);
        assert!(n[0].contains("selected"));
    }

    #[test]
    fn collect_and_text() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.bin"), vec![0u8; 1000]).unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("sub").join("b.bin"), vec![0u8; 500]).unwrap();
        let g = Diagnostics::collect(vec![ad("Microsoft Basic Render Driver", "Cpu", true)], Some(d.path()), None);
        assert_eq!(g.cache_bytes, 1500);
        assert!(g.cpu_threads >= 1);
        assert!(!g.notes.is_empty());
        let t = g.to_text();
        assert!(t.contains("Basic Render Driver") && t.contains("*selected*") && t.contains("Notes:"));
    }
}
