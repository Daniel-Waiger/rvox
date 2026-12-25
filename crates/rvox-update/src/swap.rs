//! Exchange the files of two versions by renaming, and undo it when a step fails.
//!
//! Nothing is copied and nothing of the current version is deleted: files are **renamed**
//! inside the program folder. Windows allows the rename of a program file that is running,
//! so the program can update itself and goes on working.

use crate::EXE_NAME;
use crate::layout::{Installed, Layout, SHIPPED, State, mark_of};
use crate::names;
use crate::version::Version;
use rvox_core::{Error, Result};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The one operation that changes files. A test replaces it to make a step fail.
pub(crate) trait Mover {
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()>;
}

/// The real disk.
pub(crate) struct Disk;

impl Mover for Disk {
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        // A virus scanner of Windows can hold a new program file for a moment, so a failed
        // rename is tried again for about a second.
        let mut tries = 0;
        loop {
            match std::fs::rename(from, to) {
                Err(e) if e.kind() != io::ErrorKind::NotFound && tries < 4 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(250));
                }
                r => return r,
            }
        }
    }
}

/// Where the files that become current come from.
pub(crate) enum Incoming {
    /// An unpacked download.
    Staged(PathBuf),
    /// The stored earlier version (`versions/previous`).
    Previous,
}

/// What a swap did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swapped {
    /// The version that is current now, when known.
    pub now: Option<Version>,
    /// The version that is stored as the earlier one now, when known.
    pub kept: Option<Version>,
}

fn exists(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// The names directly in `dir` (empty when there is no such folder).
fn names_in(dir: &Path) -> Result<Vec<String>> {
    let read = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(dir, e)),
    };
    let mut out = Vec::new();
    for entry in read {
        let name = entry.map_err(|e| Error::io(dir, e))?.file_name();
        let Some(name) = name.to_str().filter(|n| names::is_safe_top(n)) else {
            return Err(Error::other(format!("{} holds a file with a name that is not allowed: {:?}", dir.display(), name)));
        };
        out.push(name.to_string());
    }
    out.sort();
    Ok(out)
}

/// The renames done so far, so that they can be done backwards.
struct Journal<'a> {
    mover: &'a mut dyn Mover,
    done: Vec<(PathBuf, PathBuf)>,
}

impl Journal<'_> {
    fn step(&mut self, from: PathBuf, to: PathBuf) -> Result<()> {
        // A rename must never replace a file.
        if exists(&to) {
            return Err(Error::other(format!("{} is already there", to.display())));
        }
        self.mover.rename(&from, &to).map_err(|e| {
            Error::other(format!(
                "{} could not be moved ({e}). Close other windows and programs that use files of the program folder, then try again.",
                from.display()
            ))
        })?;
        self.done.push((from, to));
        Ok(())
    }

    /// Put everything back. Returns the files that could not be put back.
    fn undo(&mut self) -> Vec<PathBuf> {
        let mut stuck = Vec::new();
        while let Some((from, to)) = self.done.pop() {
            if let Err(e) = self.mover.rename(&to, &from) {
                log::error!("could not move {} back to {}: {e}", to.display(), from.display());
                stuck.push(to);
            }
        }
        stuck
    }
}

/// A name that no earlier run has used.
fn unused(parent: &Path) -> PathBuf {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let base = format!("{secs}-{}", std::process::id());
    let mut path = parent.join(&base);
    let mut n = 1;
    while exists(&path) {
        path = parent.join(format!("{base}-{n}"));
        n += 1;
    }
    path
}

/// Delete old files of earlier swaps. A program that still runs from there keeps its file;
/// it is deleted the next time.
pub(crate) fn empty_trash(layout: &Layout) {
    for dir in [layout.trash(), layout.versions().join("swap")] {
        // Only the trash is deleted with its content. Under "swap" only empty folders go:
        // after a crash it can hold files of a version.
        let only_empty = dir != layout.trash();
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        for entry in read.flatten() {
            let p = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let r = if only_empty { std::fs::remove_dir(&p) } else { std::fs::remove_dir_all(&p) };
            if let Err(e) = r {
                log::info!("{} is not deleted yet: {e}", p.display());
            }
        }
    }
}

/// Make the incoming files the current version and store the current version as the earlier
/// one. `incoming_version` is the version of the incoming files, `running` the version of
/// the running program (used when the state file does not say what is current). The state
/// file is written last. When a step fails, the steps before it are undone.
pub(crate) fn swap(layout: &Layout, mover: &mut dyn Mover, incoming: Incoming, incoming_version: Option<Version>, running: Option<Version>) -> Result<Swapped> {
    layout.check_folders()?;
    let state = State::load(layout);
    let previous = layout.previous();
    let source = match &incoming {
        Incoming::Staged(dir) => dir.clone(),
        Incoming::Previous => previous.clone(),
    };
    let arriving = names_in(&source)?;
    if !source.join(EXE_NAME).is_file() {
        return Err(Error::other(match incoming {
            Incoming::Previous => "there is no earlier version to go back to".to_string(),
            Incoming::Staged(_) => format!("the new version has no {EXE_NAME}"),
        }));
    }

    // Names are compared without regard to capital letters, as Windows does.
    let key = |n: &str| n.to_lowercase();
    // The names that belong to the current version.
    let mut current: BTreeMap<String, String> = SHIPPED.iter().map(|n| (key(n), n.to_string())).collect();
    if let Some(c) = &state.current {
        current.extend(c.files.iter().map(|n| (key(n), n.clone())));
    }
    let new_names: BTreeMap<String, String> = arriving.iter().map(|n| (key(n), n.clone())).collect();
    // A file of the user must never be moved away because a new version uses its name.
    for (k, name) in &new_names {
        if !current.contains_key(k) && exists(&layout.root().join(name)) {
            return Err(Error::other(format!(
                "the program folder has its own \"{name}\", and the other version also brings one. Move yours to another place, then try again."
            )));
        }
    }

    let current_exe_known = state.current.as_ref().and_then(|c| c.version_of(&layout.exe()));
    let mut kept = current_exe_known.or(running);
    let now = incoming_version;
    if matches!(incoming, Incoming::Previous) && kept == now {
        // The program runs from "previous" and the record is out of date.
        kept = current_exe_known.filter(|v| Some(*v) != now);
    }

    std::fs::create_dir_all(layout.versions()).map_err(|e| Error::io(layout.versions(), e))?;
    let holding_parent = match incoming {
        Incoming::Staged(_) => layout.trash(),
        Incoming::Previous => layout.versions().join("swap"),
    };
    std::fs::create_dir_all(&holding_parent).map_err(|e| Error::io(&holding_parent, e))?;
    let holding = unused(&holding_parent);
    std::fs::create_dir(&holding).map_err(|e| Error::io(&holding, e))?;
    std::fs::create_dir_all(&previous).map_err(|e| Error::io(&previous, e))?;

    let mut journal = Journal { mover, done: Vec::new() };
    let mut moved_out = Vec::new();
    let result = (|| -> Result<()> {
        // 1. Empty "previous". For an update its files are old and go to the trash; for
        //    going back they are the incoming files and wait in "swap".
        for n in names_in(&previous)? {
            journal.step(previous.join(&n), holding.join(&n))?;
        }
        let from = match incoming {
            Incoming::Staged(_) => source.clone(),
            Incoming::Previous => holding.clone(),
        };
        // 2. One name after the other; the program file last, so that the folder is without
        //    a program for the shortest possible time.
        let mut all: Vec<String> = current.keys().chain(new_names.keys()).cloned().collect();
        all.sort_by_key(|k| (k == EXE_NAME, k.clone()));
        all.dedup();
        for k in &all {
            if let Some(name) = current.get(k)
                && exists(&layout.root().join(name))
            {
                journal.step(layout.root().join(name), previous.join(name))?;
                moved_out.push(name.clone());
            }
            if let Some(name) = new_names.get(k) {
                journal.step(from.join(name), layout.root().join(name))?;
            }
        }
        // 3. The state file, last.
        let record = |version: Option<Version>, files: Vec<String>, exe: &Path| {
            let (exe_bytes, exe_time) = mark_of(exe);
            Installed { version: version.map(|v| v.to_string()), files, exe_bytes, exe_time }
        };
        let changed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        State {
            current: Some(record(now, arriving.clone(), &layout.exe())),
            previous: previous.join(EXE_NAME).is_file().then(|| record(kept, moved_out.clone(), &previous.join(EXE_NAME))),
            changed,
        }
        .save(layout)
    })();

    if let Err(e) = result {
        let stuck = journal.undo();
        let _ = std::fs::remove_dir(&holding);
        let _ = std::fs::remove_dir(&previous);
        return Err(if stuck.is_empty() {
            Error::other(format!("the program folder was not changed: {e}"))
        } else {
            let list: Vec<String> = stuck.iter().map(|p| p.display().to_string()).collect();
            Error::other(format!("{e}. Some files could not be moved back and are here: {}", list.join(", ")))
        });
    }
    let _ = std::fs::remove_dir(&holding);
    let _ = std::fs::remove_dir(&previous);
    empty_trash(layout);
    Ok(Swapped { now, kept: kept.filter(|_| layout.has_previous()) })
}
