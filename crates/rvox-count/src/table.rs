//! The objects of one scan with their review state and the count.

use rvox_core::{
    BorderNote, CLASS_CLUMP, CLASS_DEBRIS, CLASS_ELONGATED, CLASS_PARTICLE, Error, ObjectRecord, ObjectState,
    RESULT_SUMMARY_FILE, Result, ResultSummary, ReviewStatus,
};
use rvox_objects::{ObjectRules, apply_rules, load_objects_csv, save_objects_csv};
use std::path::Path;

pub(crate) const OBJECTS_FILE: &str = "objects.csv";

/// The objects of one scan with their review state. The summary (the count) follows every
/// change.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectTable {
    /// Sorted by id; ids are unique and not 0.
    objects: Vec<ObjectRecord>,
    rules: ObjectRules,
    /// The id that the next added object gets.
    next_id: u32,
    summary: ResultSummary,
}

fn is_rejected(o: &ObjectRecord) -> bool {
    o.state == ObjectState::Rejected || o.class == CLASS_ELONGATED || o.class == CLASS_DEBRIS
}

/// Class, count and state of every object that the user did not decide.
///
/// * `Accepted` and `Rejected` objects keep class and count.
/// * `Picked` objects are classed again, but they are never debris or elongated: the user
///   picked them, so they are a particle, or a clump when the rules find one. They stay
///   `Picked` with confidence 1. (The library alone would leave their class empty.)
/// * An object without a class is always classed, whatever its state, so that it does not
///   drop out of the count. Its state stays; an accepted one is treated like a picked one.
///
/// Returns the volume of one particle that the clump counts use.
fn run_rules(objects: &mut [ObjectRecord], rules: &ObjectRules) -> Option<f64> {
    // Objects the user wants counted: classed by the rules, then never debris or elongated.
    let mut wanted = Vec::new();
    let mut rejected_without_class = Vec::new();
    let mut decided = Vec::new();
    for (i, o) in objects.iter_mut().enumerate() {
        match o.state {
            ObjectState::Picked => wanted.push((i, ObjectState::Picked)),
            ObjectState::Accepted if o.class.is_empty() => wanted.push((i, ObjectState::Accepted)),
            ObjectState::Rejected if o.class.is_empty() => rejected_without_class.push(i),
            ObjectState::Accepted | ObjectState::Rejected => {
                decided.push((i, o.class.clone(), o.count));
                continue;
            }
            ObjectState::Found | ObjectState::NeedsReview => continue,
        }
        // The library classes only objects that nobody decided.
        o.state = ObjectState::Found;
    }
    let outcome = apply_rules(objects, rules);
    // The library estimates the count of an accepted clump with a count below 2 again; a
    // count that the user set must stay.
    for (i, class, count) in decided {
        objects[i].class = class;
        objects[i].count = count;
    }
    for (i, state) in wanted {
        let o = &mut objects[i];
        if o.class != CLASS_CLUMP {
            o.class = CLASS_PARTICLE.to_string();
            o.count = 1;
        }
        o.state = state;
        o.confidence = 1.0;
    }
    for i in rejected_without_class {
        objects[i].state = ObjectState::Rejected;
        objects[i].confidence = 1.0;
    }
    outcome.single_volume_um3
}

/// The numbers of the table. `single` and `surface` are kept from the last rules run and
/// from the label file: they cannot be found from the rows alone.
fn summarize(objects: &[ObjectRecord], method: String, single: Option<f64>, surface: Option<f64>) -> ResultSummary {
    let mut s = ResultSummary {
        objects: u32::try_from(objects.len()).unwrap_or(u32::MAX),
        single_volume_um3: single,
        surface_mm2: surface,
        method,
        ..Default::default()
    };
    let mut diameters = 0.0;
    for o in objects {
        match o.border {
            BorderNote::Inside => {}
            BorderNote::NearBorder => s.near_border += 1,
            BorderNote::Reprocessed => s.reprocessed += 1,
            BorderNote::Piece => s.pieces += 1,
        }
        if o.state == ObjectState::NeedsReview {
            s.to_review += 1;
        }
        if is_rejected(o) {
            s.rejected += 1;
        } else if o.class == CLASS_PARTICLE {
            s.particles += 1;
            diameters += o.equiv_diameter_um;
        } else if o.class == CLASS_CLUMP {
            s.clumps += 1;
            s.in_clumps = s.in_clumps.saturating_add(o.count);
        }
    }
    // The count = single particles + the particles inside the clumps. Example: 190 particles
    // and 5 clumps that stand for 11 particles give 201.
    s.total = s.particles.saturating_add(s.in_clumps);
    // Mean diameter = sum of the equivalent diameters of the single particles / their number.
    // Example: 20, 22 and 27 um give 69 / 3 = 23 um. Clumps do not take part.
    s.mean_diameter_um = (s.particles > 0).then(|| diameters / f64::from(s.particles));
    s
}

impl ObjectTable {
    /// A table of measured objects; the rules class them (user decisions are kept). Ids are
    /// kept when they are unique and not 0, else the objects are numbered 1, 2, 3, ...
    pub fn new(objects: Vec<ObjectRecord>, rules: &ObjectRules, method: &str) -> Self {
        let mut objects = objects;
        objects.sort_by_key(|o| o.id);
        if objects.first().is_some_and(|o| o.id == 0) || objects.windows(2).any(|w| w[0].id == w[1].id) {
            log::warn!("object ids are not unique; the objects are numbered again");
            for (o, id) in objects.iter_mut().zip(1..) {
                o.id = id;
            }
        }
        let single = run_rules(&mut objects, rules);
        let next_id = objects.last().map_or(1, |o| o.id.saturating_add(1));
        let summary = summarize(&objects, method.to_string(), single, None);
        Self { objects, rules: *rules, next_id, summary }
    }

    /// A table from rows that were classed before: they are taken as they are (the rules do
    /// not run), `rules` are used for later changes. Error when an id is 0 or used twice.
    pub fn restore(
        objects: Vec<ObjectRecord>,
        rules: &ObjectRules,
        method: &str,
        single_volume_um3: Option<f64>,
        surface_mm2: Option<f64>,
        checked: bool,
    ) -> Result<Self> {
        let mut objects = objects;
        objects.sort_by_key(|o| o.id);
        if objects.first().is_some_and(|o| o.id == 0) || objects.windows(2).any(|w| w[0].id == w[1].id) {
            return Err(Error::invalid("an object id is 0 or used twice"));
        }
        let mut summary = summarize(&objects, method.to_string(), single_volume_um3, surface_mm2);
        summary.checked = checked;
        let next_id = objects.last().map_or(1, |o| o.id.saturating_add(1));
        Ok(Self { objects, rules: *rules, next_id, summary })
    }

    /// All objects, sorted by id.
    pub fn objects(&self) -> &[ObjectRecord] {
        &self.objects
    }

    pub fn get(&self, id: u32) -> Option<&ObjectRecord> {
        self.index(id).map(|i| &self.objects[i])
    }

    /// The count and the other numbers, always up to date.
    pub fn summary(&self) -> &ResultSummary {
        &self.summary
    }

    /// The rules of the last [`apply_rules`](Self::apply_rules).
    pub fn rules(&self) -> &ObjectRules {
        &self.rules
    }

    /// How the objects were made, for the user ([`ResultSummary::method`]).
    pub fn set_method(&mut self, method: &str) {
        self.summary.method = method.to_string();
    }

    /// The name of the class whose voxels were counted ([`ResultSummary::counted_class`]).
    pub fn set_counted_class(&mut self, class: &str) {
        self.summary.counted_class = class.to_string();
    }

    /// How the classes used the neighbours: with a second pass ([`ResultSummary::second_pass`]),
    /// and the radius of "Smooth the result" ([`ResultSummary::smoothing`]; 0: not smoothed).
    pub fn set_neighbours(&mut self, second_pass: bool, radius: u32) {
        self.summary.second_pass = second_pass;
        self.summary.smoothing = radius;
    }

    /// What the neighbours changed ([`ResultSummary::changed`] and
    /// [`ResultSummary::changed_most`]).
    pub fn set_changed(&mut self, share: Option<f64>, most: &str) {
        self.summary.changed = share.filter(|s| s.is_finite());
        self.summary.changed_most = most.to_string();
    }

    /// Surface area of the specimen in square millimetres. A value that is not a number or
    /// is negative is stored as "unknown".
    pub fn set_surface_mm2(&mut self, area: Option<f64>) {
        self.summary.surface_mm2 = area.filter(|a| a.is_finite() && *a >= 0.0);
    }

    /// Set the decision for one object. `Accepted` keeps class and count, `Rejected` takes
    /// the object out of the count. False when there is no such object.
    pub fn set_state(&mut self, id: u32, state: ObjectState) -> bool {
        let Some(i) = self.index(id) else { return false };
        let o = &mut self.objects[i];
        o.state = state;
        if matches!(state, ObjectState::Accepted | ObjectState::Rejected | ObjectState::Picked) {
            o.confidence = 1.0;
        }
        self.recount();
        true
    }

    /// The reviewer says what an object is. The object is then `Accepted`. A "clump" stands
    /// for `count` particles; every other class counts as one object. False for an unknown
    /// id or a class name that is not one of the `rvox_core::CLASS_*` names.
    pub fn set_class(&mut self, id: u32, class: &str, count: u32) -> bool {
        if ![CLASS_PARTICLE, CLASS_CLUMP, CLASS_ELONGATED, CLASS_DEBRIS].contains(&class) {
            return false;
        }
        let Some(i) = self.index(id) else { return false };
        let o = &mut self.objects[i];
        o.class = class.to_string();
        o.count = if class == CLASS_CLUMP { count } else { 1 };
        o.state = ObjectState::Accepted;
        o.confidence = 1.0;
        self.recount();
        true
    }

    /// Add objects; they get new ids, which are returned in the order of the argument. The
    /// rules then run over the whole table (user decisions are kept).
    pub fn add(&mut self, objects: Vec<ObjectRecord>) -> Vec<u32> {
        let mut ids = Vec::with_capacity(objects.len());
        for mut o in objects {
            o.id = self.next_id;
            self.next_id = self.next_id.saturating_add(1);
            ids.push(o.id);
            self.objects.push(o);
        }
        if !ids.is_empty() {
            let rules = self.rules;
            self.apply_rules(&rules);
        }
        ids
    }

    /// Take an object out of the table. Its id is not given out again. False when unknown.
    /// The "checked" mark of the whole count goes away: the count is another one now.
    pub fn remove(&mut self, id: u32) -> bool {
        let Some(i) = self.index(id) else { return false };
        self.objects.remove(i);
        self.summary.checked = false;
        self.recount();
        true
    }

    /// A person says that the whole count is right (`true`), or takes that back. The mark
    /// stays through decisions about single objects; it goes away when objects are added or
    /// removed or the rules change.
    pub fn set_checked(&mut self, checked: bool) {
        self.summary.checked = checked;
    }

    /// Class the objects again with other rules. User decisions are kept.
    pub fn apply_rules(&mut self, rules: &ObjectRules) {
        self.rules = *rules;
        self.summary.checked = false;
        self.summary.single_volume_um3 = run_rules(&mut self.objects, rules);
        self.recount();
    }

    /// Ids that wait for a look, the least certain first (equal confidence: smaller id first).
    pub fn review_queue(&self) -> Vec<u32> {
        let mut queue: Vec<&ObjectRecord> =
            self.objects.iter().filter(|o| o.state == ObjectState::NeedsReview).collect();
        queue.sort_by(|a, b| a.confidence.total_cmp(&b.confidence).then(a.id.cmp(&b.id)));
        queue.into_iter().map(|o| o.id).collect()
    }

    /// Counts of one measure of every object (also the ones that do not count) in `bins`
    /// equal steps from `lo` to `hi`: (lower edge, upper edge, number). A value below `lo` or
    /// above `hi` goes into the first or the last bin, so that no object is hidden. Empty
    /// when there is no bin, no object or no usable range.
    pub fn histogram(&self, measure: impl Fn(&ObjectRecord) -> f64, lo: f64, hi: f64, bins: usize) -> Vec<(f64, f64, u32)> {
        let width = hi - lo;
        if bins == 0 || self.objects.is_empty() || !(width.is_finite() && width > 0.0) {
            return Vec::new();
        }
        // Step = width of the range / number of bins. A value v belongs to bin
        // floor((v - lo) / step). Example: range 0 to 1, 10 bins: 0.62 is in bin 6 (0.6 to 0.7).
        let step = width / bins as f64;
        let mut out: Vec<(f64, f64, u32)> =
            (0..bins).map(|i| (lo + i as f64 * step, lo + (i + 1) as f64 * step, 0)).collect();
        for v in self.objects.iter().map(measure).filter(|v| v.is_finite()) {
            out[(((v - lo) / step).max(0.0) as usize).min(bins - 1)].2 += 1;
        }
        out
    }

    /// The objects that a shape limit takes out of the count: (by sphericity, by elongation).
    /// Objects that the user picked or decided about are not among them.
    pub fn out_by_shape(&self) -> (u32, u32) {
        let rules = &self.rules;
        let mut out = (0, 0);
        for o in &self.objects {
            if matches!(o.state, ObjectState::Accepted | ObjectState::Rejected | ObjectState::Picked) {
                continue;
            }
            if o.class == CLASS_ELONGATED {
                out.1 += 1;
            } else if o.class == CLASS_DEBRIS && o.equiv_diameter_um >= rules.min_diameter_um && o.sphericity < rules.min_sphericity {
                out.0 += 1;
            }
        }
        out
    }

    /// Counts of equivalent diameters of every object (also the ones that do not count) in
    /// `bins` equal steps from 0 to the largest diameter: (lower edge, upper edge, number).
    /// Empty when there is no bin or no object with a positive diameter.
    pub fn size_histogram(&self, bins: usize) -> Vec<(f64, f64, u32)> {
        let diameters = || self.objects.iter().map(|o| o.equiv_diameter_um).filter(|d| d.is_finite() && *d >= 0.0);
        let largest = diameters().fold(0.0, f64::max);
        if bins == 0 || largest <= 0.0 {
            return Vec::new();
        }
        // Step = largest diameter / number of bins. Bin i covers i * step up to (i + 1) * step.
        // A diameter d belongs to bin floor(d / step); the largest one is put into the last
        // bin. Example: largest 40 um, 4 bins of 10 um: 25 um is in bin 2 (20 to 30 um).
        let step = largest / bins as f64;
        let mut out: Vec<(f64, f64, u32)> = (0..bins).map(|i| (i as f64 * step, (i + 1) as f64 * step, 0)).collect();
        for d in diameters() {
            out[((d / step) as usize).min(bins - 1)].2 += 1;
        }
        out
    }

    /// How far a person has looked at this table.
    ///
    /// `Reviewed`: no object waits for a look AND a person decided at least one object
    /// (accepted, rejected or picked it) or marked the whole count as checked
    /// ([`set_checked`](Self::set_checked)). `InReview`: a person did one of these and
    /// objects still wait. `NotStarted`: nobody did anything; a count that the program made
    /// alone is never "reviewed" by itself, also when it has no doubtful object.
    pub fn review_status(&self) -> ReviewStatus {
        let waiting = self.objects.iter().any(|o| o.state == ObjectState::NeedsReview);
        let decided = self
            .objects
            .iter()
            .any(|o| matches!(o.state, ObjectState::Accepted | ObjectState::Rejected | ObjectState::Picked));
        match (decided || self.summary.checked, waiting) {
            (true, false) => ReviewStatus::Reviewed,
            (true, true) => ReviewStatus::InReview,
            (false, _) => ReviewStatus::NotStarted,
        }
    }

    /// Write `objects.csv` and `summary.json` into `folder` (made when missing). Each file is
    /// written under another name first and then renamed.
    pub fn save(&self, folder: &Path) -> Result<()> {
        std::fs::create_dir_all(folder).map_err(|e| Error::io(folder, e))?;
        save_objects_csv(&folder.join(OBJECTS_FILE), &self.objects)?;
        let text = serde_json::to_string_pretty(&self.summary).map_err(|e| Error::other(e.to_string()))?;
        let path = folder.join(RESULT_SUMMARY_FILE);
        let temp = folder.join(format!("{RESULT_SUMMARY_FILE}.tmp"));
        std::fs::write(&temp, text).map_err(|e| Error::io(&temp, e))?;
        std::fs::rename(&temp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            Error::io(&path, e)
        })
    }

    /// Read what [`save`](Self::save) wrote. The objects are taken as they are (the rules do
    /// not run); `rules` are used for later changes. The numbers are counted again from the
    /// rows, and a difference to the stored summary is written to the log.
    pub fn load(folder: &Path, rules: &ObjectRules) -> Result<Self> {
        let mut objects = load_objects_csv(&folder.join(OBJECTS_FILE))?;
        objects.sort_by_key(|o| o.id);
        if objects.first().is_some_and(|o| o.id == 0) || objects.windows(2).any(|w| w[0].id == w[1].id) {
            return Err(Error::invalid(format!("{}: an object id is 0 or used twice", folder.display())));
        }
        let path = folder.join(RESULT_SUMMARY_FILE);
        let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        let stored: ResultSummary =
            serde_json::from_str(&text).map_err(|e| Error::invalid(format!("{}: {e}", path.display())))?;
        let mut summary = summarize(&objects, stored.method.clone(), stored.single_volume_um3, stored.surface_mm2);
        summary.checked = stored.checked;
        summary.counted_class = stored.counted_class.clone();
        summary.smoothing = stored.smoothing;
        summary.second_pass = stored.second_pass;
        summary.changed = stored.changed;
        summary.changed_most = stored.changed_most.clone();
        // Numbers with decimals are compared with a small slack: JSON reading can change the
        // last digit.
        let mean_differs = match (summary.mean_diameter_um, stored.mean_diameter_um) {
            (Some(a), Some(b)) => (a - b).abs() > 1e-9 * a.abs(),
            (a, b) => a.is_some() != b.is_some(),
        };
        let whole = |s: &ResultSummary| ResultSummary { mean_diameter_um: None, ..s.clone() };
        if mean_differs || whole(&summary) != whole(&stored) {
            log::warn!("{}: the stored summary does not match the object table", path.display());
        }
        let next_id = objects.last().map_or(1, |o| o.id.saturating_add(1));
        Ok(Self { objects, rules: *rules, next_id, summary })
    }

    fn index(&self, id: u32) -> Option<usize> {
        self.objects.binary_search_by_key(&id, |o| o.id).ok()
    }

    fn recount(&mut self) {
        let method = std::mem::take(&mut self.summary.method);
        let checked = self.summary.checked;
        let counted_class = std::mem::take(&mut self.summary.counted_class);
        let (second_pass, smoothing) = (self.summary.second_pass, self.summary.smoothing);
        let (changed, most) = (self.summary.changed, std::mem::take(&mut self.summary.changed_most));
        self.summary = summarize(&self.objects, method, self.summary.single_volume_um3, self.summary.surface_mm2);
        self.summary.checked = checked;
        self.summary.counted_class = counted_class;
        self.set_neighbours(second_pass, smoothing);
        self.set_changed(changed, &most);
    }
}
