//! Results in the analysis project.

use crate::{CountSettings, ObjectTable};
use rvox_core::{ClassifierRef, Error, RESULT_SUMMARY_FILE, Result, ResultRef};
use rvox_project::{MASK_NAME, PICKS_NAME, PendingResult, ProjectStore, ResultLabels, ResultSource, with_mask};
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

/// How the objects of a result were made.
#[derive(Clone, Debug, PartialEq)]
pub enum Method {
    /// From the label file of this classifier.
    Classifier(ClassifierRef),
    /// Picked in the 3-D view.
    Picks,
    /// The objects of a mask, without a classifier.
    Mask,
}

fn method_name(method: &Method) -> Cow<'static, str> {
    match method {
        Method::Classifier(c) => Cow::Owned(format!("classifier {} v{}", c.name, c.version)),
        Method::Picks => Cow::Borrowed(PICKS_NAME),
        Method::Mask => Cow::Borrowed(MASK_NAME),
    }
}

fn save_table(table: &ObjectTable, method: &Method, folder: &Path) -> Result<()> {
    let mut stored = table.clone();
    stored.set_method(&method_name(method));
    stored.save(folder)
}

fn check_finalized_table(pending: &PendingResult, method: &Method, table: &ObjectTable) -> Result<()> {
    let objects_path = pending.objects_path();
    let summary_path = objects_path.with_file_name(RESULT_SUMMARY_FILE);
    let objects = fs::read_to_string(&objects_path).map_err(|e| Error::io(&objects_path, e))?;
    let summary = fs::read_to_string(&summary_path).map_err(|e| Error::io(&summary_path, e))?;
    let mut requested = table.summary().clone();
    requested.method = method_name(method).into_owned();
    let requested = serde_json::to_string_pretty(&requested).map_err(|e| Error::other(e.to_string()))?;
    if summary != requested || objects != rvox_objects::objects_to_csv(table.objects()) {
        return Err(Error::invalid("the staged object table does not match this save; stage the updated count again"));
    }
    Ok(())
}

/// Save a count and its project entry in one publication. Retry with the same handle and
/// count snapshot if publication fails.
pub fn publish_result_in_mask(
    store: &mut ProjectStore,
    pending: &mut PendingResult,
    method: &Method,
    settings: &CountSettings,
    mask: &str,
    table: &ObjectTable,
    labels: ResultLabels<'_>,
) -> Result<ResultRef> {
    if let Some(folder) = store.staged_result_folder(pending)? {
        save_table(table, method, folder)?;
    } else {
        check_finalized_table(pending, method, table)?;
    }
    let source = match method {
        Method::Classifier(c) => ResultSource::Classifier(c),
        Method::Picks => ResultSource::Picks,
        Method::Mask => ResultSource::Mask,
    };
    let rules = with_mask(&settings.text(), mask);
    store.publish_result(pending, source, &rules, table.review_status(), labels)
}

/// The folder of a result: where its object table lies.
fn result_folder(store: &ProjectStore, result: &ResultRef) -> Result<PathBuf> {
    let file = store.resolve_file(&result.objects_file)?;
    file.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Error::invalid(format!("{}: a result file without a folder", file.display())))
}

/// Store the table as a result of the scan: `objects.csv` and `summary.json` in the result
/// folder, and the entry in the project with the review state of the table. A label file of
/// a classifier run is expected at `labels_file` of the returned value; this function does
/// not write or copy it.
///
/// The project file itself is not written: save the project afterwards.
pub fn save_result(
    store: &mut ProjectStore,
    scan: &str,
    method: &Method,
    settings: &CountSettings,
    table: &ObjectTable,
) -> Result<ResultRef> {
    save_result_in_mask(store, scan, method, settings, "", table)
}

/// [`save_result`] for a count that was made with a mask: the count of a classifier inside it, or
/// the objects of the mask itself. `mask` is the text of its rule
/// ([`ThresholdRule::text`](rvox_core::ThresholdRule::text)), empty without a mask.
pub fn save_result_in_mask(
    store: &mut ProjectStore,
    scan: &str,
    method: &Method,
    settings: &CountSettings,
    mask: &str,
    table: &ObjectTable,
) -> Result<ResultRef> {
    let text = with_mask(&settings.text(), mask);
    let mut result = match method {
        Method::Classifier(c) => store.begin_result(scan, c, &text)?,
        Method::Picks => store.begin_pick_result(scan, &text)?,
        Method::Mask => store.begin_mask_result(scan, &text)?,
    };
    save_table(table, method, &result_folder(store, &result)?)?;
    result.review = table.review_status();
    store.commit_result(result.clone())?;
    Ok(result)
}

/// The newest result of a scan with its table; `None` when the scan has no result. The rules
/// of `settings` are used for later changes of the table; ask
/// `ProjectStore::result_status` whether the result was made with them.
pub fn load_result(
    store: &ProjectStore,
    scan: &str,
    settings: &CountSettings,
) -> Result<Option<(ResultRef, ObjectTable)>> {
    let Some(result) = store.newest_result(scan) else { return Ok(None) };
    let table = ObjectTable::load(&result_folder(store, result)?, &settings.rules)?;
    Ok(Some((result.clone(), table)))
}
