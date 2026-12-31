//! Autosave of the count of a project scan: the working state goes into the draft file of the
//! scan after each change, and comes back when the scan is opened again.
//!
//! * A draft is NOT a result. The project file does not list it, Compare does not use it, and
//!   the Datasets tab shows it as a draft. Only "Save result" makes a result; it takes the
//!   draft away.
//! * A draft holds the picks with their voxels, the object table of a classifier count with
//!   the decisions, and the settings. It is written after each picking step (not only when the
//!   program closes), so a crash loses at most the step that runs.
//! * A read-only project is never written. A draft that does not fit the loaded volume, or
//!   that would replace objects already on the screen, is left alone until the user chooses.

use super::{CountSettings, LabelScratch, Method, Other, RvoxApp, Screen, ShellSide, Shown, ensure_settings, ready, recount, usable_labels};
use rvox_core::Dims;
use rvox_count::{ClassifiedDraft, DRAFT_VERSION, Draft, PickDraft, TableDraft};
use rvox_project::MASK_NAME;
use rvox_ui_analysis::DraftView;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The project scan, and the loaded volume of it, that the work on the screen belongs to.
#[derive(Clone, Debug, PartialEq)]
struct Home {
    folder: PathBuf,
    scan: String,
    dims: Dims,
    voxel_um: [f64; 3],
}

/// Why the draft of the scan is left alone.
#[derive(Clone, Debug, PartialEq)]
enum Blocked {
    /// It was made on the scan loaded at another size.
    OtherSize(Dims),
    /// Objects are on the screen that are not the ones of the draft.
    Work,
    Unreadable(String),
}

#[derive(Default)]
pub(super) struct State {
    home: Option<Home>,
    /// The value of `Screen::edits` that the draft file holds.
    written: u64,
    /// A frame has already tried to write this edit. Explicit flushes can retry it.
    attempted: Option<u64>,
    /// A draft of `home` exists on disk.
    on_disk: bool,
    /// Session-owned labels referenced by that draft.
    working_labels: Option<Arc<LabelScratch>>,
    blocked: Option<Blocked>,
    /// The count of the saved result of the scan, when it has one and a draft too.
    saved_total: Option<u32>,
    /// What the project screens were told last: a draft, and its count.
    told: Option<u32>,
}

impl State {
    fn holds(&self, edits: u64) -> bool {
        self.on_disk && self.written == edits
    }

    fn needs_write(&self, edits: u64, retry: bool) -> bool {
        edits != self.written && (retry || self.attempted != Some(edits))
    }

    /// Call only after the draft file is successfully replaced or removed.
    fn set_working_labels(&mut self, labels: Option<Arc<LabelScratch>>) {
        if let Some(old) = &self.working_labels
            && !labels.as_ref().is_some_and(|new| Arc::ptr_eq(old, new))
        {
            old.keep_for_draft(false);
        }
        if let Some(new) = &labels {
            new.keep_for_draft(true);
        }
        self.working_labels = labels;
    }
}

fn current_home(app: &RvoxApp) -> Option<Home> {
    let w = app.analysis.workspace.as_ref()?;
    let scan = app.analysis.scan.clone()?;
    let volume = app.state.volume.as_ref().filter(|_| ready(app))?;
    Some(Home { folder: w.store().folder().to_path_buf(), scan, dims: volume.dims(), voxel_um: volume.spacing_um() })
}

/// Something is on the screen that is not saved.
fn has_work(s: &Screen) -> bool {
    s.unsaved && (s.picks.is_some() || s.other.is_some())
}

/// The count of the saved result of a scan.
fn saved_total(app: &RvoxApp, scan: &str) -> Option<u32> {
    let store = app.analysis.workspace.as_ref()?.store();
    let result = store.newest_result(scan)?;
    let objects = store.resolve_file(&result.objects_file).ok()?;
    let text = std::fs::read_to_string(objects.with_file_name(rvox_core::RESULT_SUMMARY_FILE)).ok()?;
    serde_json::from_str::<rvox_core::ResultSummary>(&text).ok().map(|s| s.total)
}

/// After the changes of a frame (and between two picking steps, when the picker is here):
/// write the work into the draft file.
pub(super) fn sync(app: &mut RvoxApp) {
    let now = current_home(app);
    let s = &mut app.analysis.count;
    if s.draft.home != now {
        if !has_work(s) {
            s.draft.home = now;
            s.draft.on_disk = false;
            s.draft.working_labels = None;
            s.draft.attempted = None;
            s.draft.blocked = None;
            s.draft.saved_total = None;
            s.draft.written = s.edits;
        } else if let (None, Some(now)) = (&s.draft.home, now) {
            // Work made before the dataset was a scan of an open project.
            let store = app.analysis.workspace.as_ref().map(|w| w.store());
            if store.is_some_and(|st| st.read_draft(&now.scan).ok().flatten().is_some()) {
                app.analysis.count.draft.blocked = Some(Blocked::Work);
            }
            let s = &mut app.analysis.count;
            s.draft.home = Some(now);
            s.draft.on_disk = false;
            s.draft.working_labels = None;
            s.draft.attempted = None;
            s.draft.written = s.edits.wrapping_sub(1);
        } else {
            // The work belongs to a scan that is not the open one any more.
            return;
        }
    }
    let s = &app.analysis.count;
    if s.draft.needs_write(s.edits, false) && s.picking.is_none() {
        write(app);
    }
}

/// The draft file holds the work that is on the screen.
pub(super) fn kept(app: &RvoxApp) -> bool {
    let s = &app.analysis.count;
    s.draft.holds(s.edits)
}

/// Write the work now, when the picker is not away in a thread.
pub(super) fn flush(app: &mut RvoxApp) {
    let s = &app.analysis.count;
    if s.draft.needs_write(s.edits, true) && s.picking.is_none() {
        write(app);
    }
}

/// The label file of a count as a path inside the project folder, with `/` as in the project
/// file.
fn inside(folder: &Path, file: &Path) -> Option<PathBuf> {
    let rest = file.strip_prefix(folder).ok()?;
    if !rest.starts_with("results") {
        return None;
    }
    let parts: Option<Vec<&str>> =
        rest.components().map(|c| if let Component::Normal(p) = c { p.to_str() } else { None }).collect();
    Some(PathBuf::from(parts?.join("/")))
}

/// The working state of the screen as a draft; `None` when there is nothing to keep.
fn build(app: &RvoxApp, home: &Home) -> Option<Draft> {
    let s = &app.analysis.count;
    if !has_work(s) {
        return None;
    }
    let picks = s.picks.as_ref().map(|t| PickDraft::of(&s.picker, t));
    let classified = s.other.as_ref().filter(|o| o.changed).map(|o| ClassifiedDraft {
        classifier: match &o.method {
            Some(Method::Classifier(c)) => Some((c.name.clone(), c.version)),
            _ => None,
        },
        labels_file: o.labels.as_deref().and_then(|p| inside(&home.folder, p)).or_else(|| o.unusable_draft_labels.clone()),
        particle: o.particle,
        counted_class: o.table.summary().counted_class.clone(),
        smoothing: o.table.summary().smoothing,
        second_pass: o.table.summary().second_pass,
        changed: o.table.summary().changed,
        changed_most: o.table.summary().changed_most.clone(),
        tiling_line: o.tiling_line.clone(),
        table: TableDraft::of(&o.table),
        dropped: o.dropped.clone(),
        surface_um: o.surface.0,
        surface_away: o.surface.1 == ShellSide::Away,
        from_mask: matches!(o.method, Some(Method::Mask)),
        mask: o.mask.clone(),
    });
    if picks.is_none() && classified.is_none() {
        return None;
    }
    Some(Draft {
        version: DRAFT_VERSION,
        dims: home.dims,
        voxel_um: home.voxel_um,
        total: s.table().map_or(0, |t| t.summary().total),
        shows_picks: s.shown == Shown::Picks,
        picks,
        classified,
        settings: app.analysis.rules_text(),
    })
}

fn write(app: &mut RvoxApp) {
    let edits = app.analysis.count.edits;
    app.analysis.count.draft.attempted = Some(edits);
    let Some(home) = app.analysis.count.draft.home.clone() else {
        return;
    };
    let open = app.analysis.workspace.as_ref().is_some_and(|w| w.store().folder() == home.folder);
    if !open {
        return;
    }
    if app.analysis.read_only() || app.analysis.count.draft.blocked.is_some() {
        return;
    }
    let draft = build(app, &home);
    let had = app.analysis.count.draft.on_disk;
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    let done = match &draft {
        Some(d) => d.text().and_then(|text| w.store().write_draft(&home.scan, &text)),
        None if had => w.store().remove_draft(&home.scan),
        None => Ok(()),
    };
    if let Err(e) = done {
        app.state.warn(format!("The count could not be kept as a draft: {e}"));
        return;
    }
    let total = draft.as_ref().map(|d| d.total);
    let labels_file = draft.as_ref().and_then(|d| d.classified.as_ref()).and_then(|c| c.labels_file.as_deref());
    if total.is_some() && !had {
        app.analysis.count.draft.saved_total = saved_total(app, &home.scan);
    }
    let s = &mut app.analysis.count;
    let working_labels = s.other.as_ref().and_then(|o| o.scratch.as_ref()).filter(|scratch| {
        labels_file.is_some() && inside(&home.folder, &scratch.labels_path()).as_deref() == labels_file
    }).cloned();
    let state = &mut s.draft;
    state.set_working_labels(working_labels);
    state.written = edits;
    state.on_disk = total.is_some();
    // The Datasets tab and Compare show the drafts.
    if state.told != total {
        state.told = total;
        app.analysis.touch();
    }
}

/// A project scan was opened: put its draft on the screen. True when the work on the screen is
/// that of the draft, so that the saved result is not read.
pub(super) fn restore(app: &mut RvoxApp, ctx: &egui::Context) -> bool {
    let Some(home) = current_home(app) else { return false };
    let s = &mut app.analysis.count;
    if s.draft.home.as_ref() == Some(&home) && s.draft.on_disk {
        return true;
    }
    if s.draft.home.as_ref() != Some(&home) && has_work(s) {
        // `sync` decides what happens with work that was here before.
        return false;
    }
    s.draft.home = Some(home.clone());
    s.draft.on_disk = false;
    s.draft.working_labels = None;
    s.draft.attempted = None;
    s.draft.blocked = None;
    s.draft.saved_total = None;
    s.draft.written = s.edits;
    let Some(w) = app.analysis.workspace.as_ref() else { return false };
    let text = match w.store().read_draft(&home.scan) {
        Ok(Some(text)) => text,
        Ok(None) => return false,
        Err(e) => {
            app.analysis.count.draft.blocked = Some(Blocked::Unreadable(e.to_string()));
            return false;
        }
    };
    let done = Draft::read(&text).and_then(|draft| {
        if !draft.fits(home.dims, home.voxel_um) {
            app.analysis.count.draft.blocked = Some(Blocked::OtherSize(draft.dims));
            return Ok(false);
        }
        let s = &app.analysis.count;
        if s.picks.is_some() || s.other.is_some() || s.picking.is_some() {
            app.analysis.count.draft.blocked = Some(Blocked::Work);
            return Ok(false);
        }
        put_back(app, ctx, &home, &draft).map(|()| true)
    });
    done.unwrap_or_else(|e| {
        app.analysis.count.draft.blocked = Some(Blocked::Unreadable(e.to_string()));
        app.state.error(format!("The draft count of this scan cannot be read: {e}"));
        false
    })
}

/// The lines of the settings text that the surface rule writes.
fn surface_lines(settings: &str) -> Vec<&str> {
    settings.lines().filter(|l| l.starts_with("shell_")).collect()
}

fn put_back(app: &mut RvoxApp, ctx: &egui::Context, home: &Home, draft: &Draft) -> rvox_core::Result<()> {
    let records = draft
        .picks
        .as_ref()
        .map(|p| &p.table.objects)
        .into_iter()
        .chain(draft.classified.as_ref().map(|c| &c.table.objects))
        .flatten()
        .cloned()
        .collect::<Vec<_>>();
    ensure_settings(app, &records);
    let settings: Option<CountSettings> = app.analysis.settings;
    let rules = settings.map(|s| s.rules).unwrap_or_default();
    // Tables made with other limits are classed again; decisions stay.
    let same = draft.settings == app.analysis.rules_text();

    let mut picks = None;
    if let Some(p) = &draft.picks {
        let picker = p.picker(home.dims)?;
        let mut table = p.table.table(&rules, "picks")?;
        if !same {
            table.apply_rules(&rules);
        }
        picks = Some((picker, table));
    }
    let mut other = None;
    if let Some(c) = &draft.classified {
        let Some(w) = app.analysis.workspace.as_ref() else { return Ok(()) };
        let store = w.store();
        let classifier = c.classifier.as_ref().and_then(|(name, version)| {
            store.project().classifiers.iter().find(|k| &k.name == name && k.version == *version).cloned()
        });
        let labels = c.labels_file.as_deref().and_then(|f| store.resolve_file(f).ok()).and_then(|p| usable_labels(app, &p));
        let unusable_draft_labels = if labels.is_none() { c.labels_file.clone() } else { None };
        let name = if c.from_mask { MASK_NAME.to_string() } else { classifier.as_ref().map_or_else(String::new, |c| format!("classifier {} v{}", c.name, c.version)) };
        let mut table = c.table.table(&rules, &name)?;
        table.set_counted_class(&c.counted_class);
        table.set_neighbours(c.second_pass, c.smoothing);
        table.set_changed(c.changed, &c.changed_most);
        if !same {
            table.apply_rules(&rules);
        }
        other = Some(Other {
            table,
            saved_result: None,
            labels,
            unusable_draft_labels,
            scratch: None,
            particle: c.particle,
            tiling_line: c.tiling_line.clone(),
            method: if c.from_mask { Some(Method::Mask) } else { classifier.map(Method::Classifier) },
            mask: c.mask.clone(),
            model: None,
            stored: false,
            changed: true,
            surface: (c.surface_um, if c.surface_away { ShellSide::Away } else { ShellSide::Near }),
            dropped: c.dropped.clone(),
            decided: Default::default(),
        });
    }

    let saved = saved_total(app, &home.scan);
    let s = &mut app.analysis.count;
    let total = draft.total;
    s.method_dialog = None;
    s.picks_result = None;
    if let Some((picker, table)) = picks {
        s.counts = (picker.picked().len(), picker.found().len());
        s.keys = picker.picked().iter().chain(picker.found()).map(|r| r.seed).collect();
        s.picker = picker;
        s.history.clear();
        s.picks = Some(table);
    }
    s.other = other;
    s.shown = if draft.shows_picks || s.other.is_none() { Shown::Picks } else { Shown::Other };
    s.selected = None;
    s.unsaved = true;
    s.draft.on_disk = true;
    s.draft.saved_total = saved;
    s.draft.told = Some(total);
    s.draft.written = s.edits;
    if !same {
        s.edits += 1;
    }
    s.draw.remake = true;
    s.refresh();
    app.state.invalidate_render();
    app.state.info("The draft count of this scan is back. It is not saved yet.");
    // Another surface rule needs the objects to be made again.
    let text = app.analysis.rules_text();
    if surface_lines(&draft.settings) != surface_lines(&text)
        && let Some(settings) = app.analysis.settings
    {
        recount(app, ctx, settings);
    }
    Ok(())
}

/// Take everything off the screen; the scan stays loaded.
fn forget(app: &mut RvoxApp) {
    let s = &mut app.analysis.count;
    s.stop_work();
    s.picker = rvox_count::Picker::new();
    s.picks = None;
    s.picks_result = None;
    s.other = None;
    s.method_dialog = None;
    s.keys.clear();
    s.history.clear();
    s.counts = (0, 0);
    s.selected = None;
    s.shown = Shown::Picks;
    s.unsaved = false;
    s.draft.on_disk = false;
    s.draft.working_labels = None;
    s.draft.attempted = None;
    s.draft.blocked = None;
    s.draft.written = s.edits;
    s.draw.remake = true;
    s.refresh();
    // The saved result of the scan is read again.
    s.seen_scan = None;
    app.state.invalidate_render();
}

/// "Discard draft": take the draft away. Without a choice to make, the screen shows the saved
/// result again.
pub(super) fn discard(app: &mut RvoxApp) {
    let Some(home) = app.analysis.count.draft.home.clone() else { return };
    let Some(w) = app.analysis.workspace.as_ref() else { return };
    if let Err(e) = w.store().remove_draft(&home.scan) {
        app.state.error(format!("The draft could not be discarded: {e}"));
        return;
    }
    app.analysis.count.draft.set_working_labels(None);
    app.analysis.count.draft.told = None;
    app.analysis.touch();
    let keeps_screen = app.analysis.count.draft.blocked.is_some();
    if keeps_screen {
        // The objects on the screen are now kept.
        let s = &mut app.analysis.count;
        s.draft.blocked = None;
        s.draft.on_disk = false;
        s.draft.written = s.edits.wrapping_sub(1);
        s.draft.attempted = None;
    } else {
        forget(app);
    }
    app.state.info("The draft was discarded.");
}

/// "Load draft": drop the objects on the screen and read the draft.
pub(super) fn load(app: &mut RvoxApp) {
    forget(app);
}

/// What the Count section says about the draft of the open scan.
pub(super) fn view(app: &RvoxApp) -> Option<DraftView> {
    let s = &app.analysis.count;
    let home = s.draft.home.as_ref()?;
    if current_home(app).as_ref() != Some(home) {
        return None;
    }
    // While something blocks the draft, new work is not kept: the user must see that at once.
    let needs_decision = s.draft.blocked.is_some();
    let line = |line: String, load: bool, discard: bool| Some(DraftView { line, load, discard, needs_decision });
    let writable = !app.analysis.read_only();
    match &s.draft.blocked {
        Some(Blocked::OtherSize(d)) => line(
            format!(
                "This scan has a draft count that was made at another load size ({} x {} x {} voxels). Load the scan that way to go on with it. Until then, new work is not kept.",
                d.x, d.y, d.z
            ),
            false,
            writable,
        ),
        Some(Blocked::Work) => line(
            "This scan has a draft count from before. The objects on the screen are not kept until you load or discard it."
                .to_string(),
            true,
            writable,
        ),
        Some(Blocked::Unreadable(why)) => {
            line(format!("The draft count of this scan cannot be read, and new work is not kept: {why}"), false, writable)
        }
        None if !writable && has_work(s) => line("Read-only project: this count is not kept.".to_string(), false, false),
        None if s.draft.attempted == Some(s.edits) && s.draft.written != s.edits => {
            let text = if s.draft.on_disk && s.unsaved {
                "The project still has an earlier draft. The current count could not be kept."
            } else if s.draft.on_disk {
                "The saved result is in the project. Its earlier draft could not be removed."
            } else {
                "The current count could not be kept as a draft."
            };
            line(text.to_string(), s.draft.on_disk, writable && s.draft.on_disk)
        }
        None if s.draft.on_disk => {
            let saved = s.draft.saved_total.map_or_else(
                || " The scan has no saved result.".to_string(),
                |n| format!(" The saved result has {n} {}.", if n == 1 { "particle" } else { "particles" }),
            );
            line(format!("Draft, not saved. It is kept in the project and Compare does not use it.{saved}"), false, true)
        }
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn working_labels(parent: &Path) -> Arc<LabelScratch> {
        let scratch = LabelScratch::new(tempfile::tempdir_in(parent).unwrap());
        std::fs::write(scratch.labels_path(), b"voxel labels").unwrap();
        Arc::new(scratch)
    }

    #[test]
    fn clearing_a_draft_waits_for_label_readers() {
        let parent = tempfile::tempdir().unwrap();
        let labels = working_labels(parent.path());
        let path = labels.labels_path();
        let mut state = State::default();
        state.set_working_labels(Some(labels.clone()));
        state.set_working_labels(None);
        assert!(path.is_file());
        drop(labels);
        assert!(!path.exists());
    }

    #[test]
    fn closing_keeps_the_newest_written_draft_labels() {
        let parent = tempfile::tempdir().unwrap();
        let before = working_labels(parent.path());
        let after = working_labels(parent.path());
        let before_path = before.labels_path();
        let after_path = after.labels_path();
        let mut state = State::default();
        state.set_working_labels(Some(before));
        state.set_working_labels(Some(after));
        assert!(!before_path.exists());
        drop(state);
        assert!(after_path.is_file());
    }

    #[test]
    fn an_unsuccessful_draft_write_only_retries_on_flush_or_new_edits() {
        let state = State { written: 1, attempted: Some(2), on_disk: true, ..Default::default() };
        assert!(state.holds(1));
        assert!(!state.holds(2));
        assert!(!state.needs_write(2, false));
        assert!(state.needs_write(2, true));
        assert!(state.needs_write(3, false));
    }
}
