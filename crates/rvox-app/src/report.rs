//! "Save a report": one zip file with the logs of the last runs and the diagnostics text, to send
//! to the person who helps. Folder names and the user name are replaced by placeholders, unless
//! the user keeps the full paths.

use anyhow::{Context, Result};
use rvox_session::redact::Redactor;
use rvox_session::runlog;
use std::io::Write;
use std::path::Path;

/// Runs in a report, this one included.
pub const RUNS: usize = 3;

/// The name of the user, as it is in paths.
pub fn user_name() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default()
}

/// Write `dest`. `redact`: the user name to hide together with the folders; `None`: keep the
/// full paths. Returns the number of logs in the report.
pub fn save(dest: &Path, log_dir: &Path, diagnostics: &str, redact: Option<&str>) -> Result<usize> {
    let mut redactor = redact.map(Redactor::new);
    let mut clean = |text: &str| match &mut redactor {
        Some(r) => r.text(text),
        None => text.to_string(),
    };
    let all = runlog::runs(log_dir);
    let chosen = &all[all.len().saturating_sub(RUNS)..];
    let file = std::fs::File::create(dest).with_context(|| format!("cannot write {}", dest.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("diagnostics.txt", options)?;
    zip.write_all(clean(diagnostics).as_bytes())?;
    for run in chosen {
        let bytes = std::fs::read(&run.path).with_context(|| format!("cannot read {}", run.path.display()))?;
        let name = run.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "run.log".into());
        zip.start_file(name, options)?;
        zip.write_all(clean(&String::from_utf8_lossy(&bytes)).as_bytes())?;
    }
    zip.finish()?;
    Ok(chosen.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_report_holds_the_last_runs_without_folders() {
        let d = tempfile::tempdir().unwrap();
        for i in 1..=5 {
            let name = format!("rvox-run_2026-01-0{i}_00-00-00_{i}.log");
            std::fs::write(d.path().join(name), format!("open D:\\work\\jdoe\\run{i}\\a.bmp\n")).unwrap();
        }
        let read = |zip: &Path| {
            let mut z = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
            let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
            let mut all = String::new();
            for i in 0..z.len() {
                z.by_index(i).unwrap().read_to_string(&mut all).unwrap();
            }
            (names, all)
        };
        let out = d.path().join("report.zip");
        assert_eq!(save(&out, d.path(), "Cache: D:\\work\\jdoe\\cache of jdoe", Some("jdoe")).unwrap(), 3);
        let (names, text) = read(&out);
        assert_eq!(names.len(), 4);
        assert!(!names.iter().any(|n| n.contains("01-02")), "{names:?}");
        assert!(text.contains("\\a.bmp") && text.contains("<folder ") && text.contains("of <user>"), "{text}");
        assert!(!text.contains("work") && !text.contains("jdoe"), "{text}");
        save(&out, d.path(), "x", None).unwrap();
        assert!(read(&out).1.contains("D:\\work\\jdoe\\run5\\a.bmp"));
    }
}
