//! The grey-scale check on the screens. The grey levels of each scan of the project are kept
//! next to its labels (`labels/<scan>.grey.json`) when the scan is opened or counted, and are
//! compared when a classifier is applied to a scan. Nothing is changed in the data.

use crate::app::RvoxApp;
use rvox_core::{Histogram, Volume};
use rvox_train::{GreyDifference, GreyProfile, grey_difference, grey_profile};
use rvox_workspace::Workspace;
use std::path::PathBuf;

fn path(w: &Workspace, scan: &str) -> PathBuf {
    w.store().labels_path(scan).with_extension("grey.json")
}

/// The stored grey levels of a scan.
pub(in crate::app::analysis) fn load(w: &Workspace, scan: &str) -> Option<GreyProfile> {
    GreyProfile::load(&path(w, scan))
}

/// The stored grey levels of those `scans` that have them.
pub(in crate::app::analysis) fn references(w: &Workspace, scans: &[String]) -> Vec<GreyProfile> {
    scans.iter().filter_map(|s| load(w, s)).collect()
}

/// The grey levels of a fully loaded volume. `None` for a preview and for a part of a scan
/// (a region of interest holds other shares of air and material).
pub(in crate::app::analysis) fn of_volume(volume: &Volume, histogram: &Histogram) -> Option<GreyProfile> {
    if volume.meta.is_preview || volume.meta.roi.is_some() {
        return None;
    }
    grey_profile(histogram, &volume.meta.properties)
}

/// Keep the grey levels of a scan. True when the stored ones were other ones. Nothing is
/// written into a project that is open read-only.
pub(in crate::app::analysis) fn keep(w: &Workspace, scan: &str, profile: GreyProfile) -> Result<bool, String> {
    if w.store().is_read_only() || load(w, scan) == Some(profile) {
        return Ok(false);
    }
    let path = path(w, scan);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("The grey values of the scan could not be saved: {e}"))?;
    }
    profile.save(&path).map_err(|e| format!("The grey values of the scan could not be saved: {e}"))?;
    Ok(true)
}

/// "23 %": the move of the levels as a share of the contrast.
pub(in crate::app::analysis) fn percent(shift: f32) -> String {
    format!("{:.0} %", (shift * 100.0).min(999.0))
}

/// The warning for a scan whose grey scale is not the one of the training scans.
pub(in crate::app::analysis) fn words(d: &GreyDifference) -> String {
    let mut text = String::from("Grey values differ from the scans that the classifier learned from.");
    if d.shift > rvox_train::GREY_LIMIT {
        text.push_str(&format!(
            " Background {:.3} (theirs {:.3}), material {:.3} (theirs {:.3}), on a scale of 0 to 1: a move of {} of their contrast.",
            d.low[0],
            d.low[1],
            d.high[0],
            d.high[1],
            percent(d.shift)
        ));
    }
    if let Some([mine, theirs]) = d.window {
        text.push_str(&format!(
            " The scanner log gives the grey window {} to {}, theirs {} to {}.",
            mine[0], mine[1], theirs[0], theirs[1]
        ));
    }
    text.push_str(" Check that the scans were reconstructed with the same settings.");
    text
}

/// The short form for the status bar; the Training section has the numbers.
fn status(d: &GreyDifference) -> String {
    let how = if d.shift > rvox_train::GREY_LIMIT { format!("{} of their contrast", percent(d.shift)) } else { "another grey window in the log".into() };
    format!("Grey values differ from the training scans ({how}). See the Training section.")
}

/// What the check of the open scan was made for.
#[derive(Clone, PartialEq)]
struct Key {
    volume: u64,
    scan: String,
    changes: u64,
    /// The scans that the classifier learned from.
    datasets: Vec<String>,
}

/// The check of the open scan.
#[derive(Default)]
pub(in crate::app::analysis) struct Grey {
    key: Option<Key>,
    /// The grey scale differs.
    pub warning: Option<String>,
    /// The same in short, for the status bar.
    short: Option<String>,
    /// The check could not be made, and why.
    pub note: Option<String>,
    /// The scan and classifier that the status bar has warned about.
    warned: Option<(String, Vec<String>)>,
    /// A count ran at the last frame.
    counting: bool,
}

/// The scans that the classifier in use on the open scan learned from: the one of the
/// session (trained here or loaded), else the one of the project.
fn datasets(app: &RvoxApp) -> Vec<String> {
    let session = app.analysis.train.session.as_ref().and_then(rvox_train::Session::classifier);
    session
        .or_else(|| app.analysis.classifier.as_ref().map(|(_, c)| c))
        .map(|c| c.training.datasets.clone())
        .unwrap_or_default()
}

/// Once per frame.
pub(super) fn poll(app: &mut RvoxApp) {
    // A count uses the classifier on this scan: say it once more when it starts.
    let counting = crate::app::analysis::count::job::count_running();
    let grey = &mut app.analysis.train.grey;
    let started = counting && !grey.counting;
    grey.counting = counting;
    if started && let Some(w) = grey.short.clone() {
        app.state.warn(w);
    }

    // While a scan loads, the volume on screen is not yet the one of the project scan.
    if app.state.is_loading() {
        return;
    }
    let open = app.analysis.workspace.as_ref().zip(app.analysis.scan.clone()).filter(|_| !app.state.preview_only);
    let Some((_, scan)) = open else {
        let grey = &mut app.analysis.train.grey;
        (grey.key, grey.warning, grey.short, grey.note) = (None, None, None, None);
        return;
    };
    let key = Key { volume: app.state.volume_gen(), scan: scan.clone(), changes: app.analysis.changes, datasets: datasets(app) };
    if app.analysis.train.grey.key.as_ref() == Some(&key) {
        return;
    }
    let profile = match (&app.state.volume, &app.state.histogram) {
        (Some(v), Some(h)) => of_volume(v, h),
        _ => None,
    };
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    let mut failed = None;
    let mut changed = false;
    if let Some(p) = profile {
        match keep(w, &scan, p) {
            Ok(c) => changed = c,
            Err(e) => failed = Some(e),
        }
    }
    let (mut warning, mut short, mut note) = (None, None, None);
    let others = key.datasets.iter().any(|d| d != &scan);
    if others {
        // A part of a scan is not stored, but a stored full load of it can be compared.
        match profile.or_else(|| load(w, &scan)) {
            None => note = Some("Grey values not compared: load the whole scan (no region of interest).".to_string()),
            Some(mine) => match grey_difference(&mine, &references(w, &key.datasets)) {
                None => {
                    note = Some("Grey values not compared: open the scans that the classifier learned from once.".to_string());
                }
                Some(d) if d.differs() => (warning, short) = (Some(words(&d)), Some(status(&d))),
                Some(_) => {}
            },
        }
    }
    let grey = &mut app.analysis.train.grey;
    grey.key = Some(key.clone());
    grey.warning = warning;
    grey.short = short.clone();
    grey.note = note;
    let about = (scan, key.datasets);
    let new = short.is_some() && grey.warned.as_ref() != Some(&about);
    if new {
        grey.warned = Some(about);
    }
    if let Some(e) = failed {
        app.state.error(e);
    }
    if new && let Some(w) = short {
        app.state.warn(w);
    }
    if changed {
        // The Datasets tab shows the state of each scan.
        app.analysis.touch();
    }
}
