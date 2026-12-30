//! # rvox-ui-analysis - the panels and dialogs of the analysis screens
//!
//! Every piece is a plain function. It draws into an [`egui::Ui`] (the dialog: into an
//! [`egui::Context`]), reads a **view** struct (what the program knows), edits a small **state**
//! struct in place (what the user typed or chose) and returns what the user asked for as an
//! **action**. No piece opens a file, starts work or touches the GPU. All view and state structs
//! are plain data with [`Default`]; no type of an engine crate is used.
//!
//! | Function | View | State | Action |
//! |---|---|---|---|
//! | [`project_tree`] | [`ProjectTreeView`] | [`ProjectTreeState`] | [`ProjectAction`] |
//! | [`scan_table`] | [`ScanTableView`] | [`ScanTableState`] | [`ScanTableAction`] |
//! | [`groups_panel`] | [`GroupsView`] | [`GroupsState`] | [`GroupsAction`] |
//! | [`locked_dialog`] | [`LockedView`] | - | [`LockedAction`] |
//! | [`run_all_dialog`] | [`RunAllView`] | [`RunAllState`] | [`RunAllAction`] |
//! | [`run_all_progress`] | [`RunProgressView`] | - | [`RunProgressAction`] |
//! | [`new_project_dialog`] | [`NewProjectView`] | [`NewProjectState`] | [`NewProjectAction`] |
//! | [`mask_panel`], [`mask_advanced`] | [`MaskView`] | [`MaskState`] | [`MaskAction`] |
//! | [`classifier_panel`], [`classifier_advanced`] | [`ClassifierView`] | [`ClassifierState`] | [`ClassifierAction`] |
//! | [`propose_window`] | [`ProposeView`] | [`ProposeState`] | [`ProposeAction`] |
//! | [`features_panel`] | - | [`FeaturesState`] | `bool` changed |
//! | [`training_panel`], [`check_panel`] | [`TrainingView`] | [`TrainingState`] | [`TrainingAction`] |
//! | [`pick_panel`] | [`PickView`] | [`PickState`] | [`PickAction`] |
//! | [`count_panel`], [`count_advanced`] | [`CountView`] | [`CountState`] | [`CountAction`] |
//! | [`review_panel`] | [`ReviewView`] | [`ReviewState`] | [`ReviewAction`] |
//! | [`prediction_panel`] | [`PredictionView`] | [`PredictionState`] | [`PredictionAction`] |
//! | [`export_dialog`] | [`ExportView`] | [`ExportState`] | [`ExportAction`] |
//! | [`objects_export_dialog`] | [`ObjectsExportView`] | [`ObjectsExportState`] | [`ObjectsExportAction`] |
//! | [`object_table`] | `&[ObjectRow]` | [`ObjectTableState`] | [`ObjectTableAction`] |
//! | [`compare_view`] | [`CompareView`] | [`CompareState`] | [`CompareAction`] |
//!
//! All pieces accept empty data (then they say in one line what to do first), repair numbers that
//! are not finite, and fit a side panel of about 340 points; tables scroll sideways.
//!
//! The help topics of the controls are registered in `rvox-ui-help/src/topics.rs`.

pub mod check;
pub mod classifier;
pub mod changed;
pub mod common;
pub mod compare;
pub mod count;
pub mod features;
pub mod groups;
pub mod lock;
pub mod mask;
pub mod new_project;
pub mod objects_export;
pub mod pick;
pub mod plot;
pub mod prediction;
pub mod project_tree;
pub mod propose;
pub mod review;
pub mod run_all;
pub mod scan_table;
pub mod training;

pub use changed::{ChangedAction, ChangedView, MoveView, ShareView, changed_switch, move_words};
pub use check::{CheckClassView, CheckResultView, CheckScanView, CheckView, check_panel};
pub use classifier::{BrushTool, ClassView, ClassifierAction, ClassifierState, ClassifierView, PaintIn, classifier_advanced, classifier_panel};
pub use common::{ResultMark, ReviewMark, RunView};
pub use compare::{CompareAction, CompareGroupView, ComparePointView, CompareState, CompareView, compare_view};
pub use count::{Bin, CountAction, CountState, CountView, DraftView, SurfaceMode, SurfaceView, count_advanced, count_panel};
pub use features::{FeaturesState, SCALE_COUNT, features_panel};
pub use groups::{FactorGroupsView, GroupRowView, GroupsAction, GroupsState, GroupsView, groups_panel};
pub use lock::{LockHolderView, LockedAction, LockedView, locked_dialog};
pub use mask::{MaskAction, MaskEnd, MaskKeep, MaskMethod, MaskState, MaskView, mask_advanced, mask_panel};
pub use new_project::{NewProjectAction, NewProjectState, NewProjectView, NewScanView, ResolutionRow, new_project_dialog, resolution_rows};
pub use objects_export::{
    ObjectsExportAction, ObjectsExportState, ObjectsExportView, objects_export_bytes, objects_export_dialog,
};
pub use pick::{PickAction, PickState, PickTool, PickView, pick_panel};
pub use prediction::{
    ExportAction, ExportFormat, ExportState, ExportView, OverlayChoice, PredictionAction, PredictionClassView, PredictionResultView, PredictionState,
    PredictionView, export_bytes, export_dialog, prediction_panel, size_text,
};
pub use project_tree::{ProjectAction, ProjectTreeState, ProjectTreeView, TreeGroupView, TreeScanView, project_tree};
pub use propose::{PROPOSE_TITLE, ProposeAction, ProposeGroupView, ProposeState, ProposeView, propose_panel, propose_window};
pub use review::{ObjectColumn, ObjectRow, ObjectTableAction, ObjectTableState, ReviewAction, ReviewItem, ReviewState, ReviewView, object_table, review_panel, sort_rows};
pub use run_all::{RunAllAction, RunAllState, RunAllView, RunProgressAction, RunProgressView, run_all_dialog, run_all_progress};
pub use scan_table::{FactorView, GreyMark, LevelView, ScanRowView, ScanTableAction, ScanTableState, ScanTableView, SourceMark, scan_table};
pub use training::{GroupCoverView, InsideView, SPECKLE_HINT, SecondView, TrainingAction, TrainingState, TrainingView, neighbours_advanced, training_panel};

// The smoke tests share the sample data of the gallery, which names this crate.
#[cfg(test)]
extern crate self as rvox_ui_analysis;

#[cfg(test)]
mod smoke_tests;
