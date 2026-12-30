//! Headless egui frames through every piece, with empty and with full data, in a narrow and in a
//! wide window, plus clicks that must give the right action.

#[path = "../examples/shared/sample.rs"]
mod sample;

use crate::*;
use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui, vec2};

const NARROW: f32 = 340.0;
const WIDE: f32 = 1200.0;

/// A window of fixed size with its own clock.
struct Window {
    ctx: Context,
    size: egui::Vec2,
    time: f64,
}

impl Window {
    fn new(width: f32) -> Self {
        Self { ctx: Context::default(), size: vec2(width, 1800.0), time: 0.0 }
    }

    fn frame(&mut self, events: Vec<Event>, f: &mut dyn FnMut(&mut Ui)) {
        self.time += 0.25;
        let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
        let mut o = self.ctx.run_ui(raw, |ui| f(ui));
        o.textures_delta.clear();
    }

    fn settle(&mut self, f: &mut dyn FnMut(&mut Ui)) {
        for _ in 0..4 {
            self.frame(vec![], f);
        }
    }

    fn click_at(&mut self, pos: Pos2, f: &mut dyn FnMut(&mut Ui)) {
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![Event::PointerMoved(pos)], f);
        self.frame(vec![button(true)], f);
        self.frame(vec![button(false)], f);
        self.frame(vec![], f);
    }

    /// Click the middle of the control with help topic `id` (for several: the last one drawn).
    fn click(&mut self, id: &str, f: &mut dyn FnMut(&mut Ui)) {
        self.settle(f);
        let rect = rvox_ui_help::rect_of(&self.ctx, id).unwrap_or_else(|| panic!("{id} is not drawn"));
        self.click_at(rect.center(), f);
    }

    fn key(&mut self, key: Key, f: &mut dyn FnMut(&mut Ui)) {
        let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        self.frame(vec![event(true)], f);
        self.frame(vec![event(false)], f);
    }
}

/// The whole classifier part: the main controls and those of the fold Advanced.
fn classifier_all(ui: &mut Ui, view: &ClassifierView, state: &mut ClassifierState) -> Option<ClassifierAction> {
    let action = classifier_panel(ui, view, state, &mut false);
    classifier_advanced(ui, state);
    action
}

/// The whole step Count: the main controls and those of the fold Advanced.
fn count_all(ui: &mut Ui, view: &CountView, state: &mut CountState) -> Option<CountAction> {
    let action = count_panel(ui, view, state);
    count_advanced(ui, view, state).or(action)
}

/// Click a control and give back every action that came out.
fn actions_of<A: Clone>(width: f32, id: &str, f: &mut dyn FnMut(&mut Ui) -> Option<A>) -> Vec<A> {
    let mut w = Window::new(width);
    let mut got = Vec::new();
    w.click(id, &mut |ui| got.extend(f(ui)));
    got
}

// ------------------------------------------------------------------ everything draws

fn draw_empty(ui: &mut Ui) {
    assert_eq!(project_tree(ui, &Default::default(), &mut Default::default()), None);
    assert_eq!(project_tree(ui, &ProjectTreeView { name: "p".into(), ..Default::default() }, &mut Default::default()), None);
    assert_eq!(scan_table(ui, &Default::default(), &mut Default::default()), None);
    assert_eq!(classifier_all(ui, &Default::default(), &mut Default::default()), None);
    assert!(!features_panel(ui, &mut Default::default()));
    assert_eq!(training_panel(ui, &Default::default(), &mut Default::default()), None);
    assert_eq!(pick_panel(ui, &mut Default::default(), &Default::default()), None);
    assert_eq!(pick_panel(ui, &mut Default::default(), &PickView { have_scan: true, ..Default::default() }), None);
    assert_eq!(count_all(ui, &Default::default(), &mut Default::default()), None);
    assert_eq!(count_all(ui, &CountView { scan: "s".into(), ..Default::default() }, &mut Default::default()), None);
    assert_eq!(count_all(ui, &CountView { scan: "s".into(), count: Some(0), ..Default::default() }, &mut Default::default()), None);
    assert_eq!(review_panel(ui, &Default::default(), &mut Default::default()), None);
    assert_eq!(object_table(ui, &[], &mut Default::default()), None);
    assert_eq!(compare_view(ui, &Default::default(), &mut Default::default()), None);
    assert_eq!(propose_panel(ui, &Default::default(), &mut Default::default()), None);
}

fn draw_full(ui: &mut Ui) {
    let mut tree_state = ProjectTreeState { selected: Some("s3".into()), ..Default::default() };
    let tree = sample::tree();
    assert_eq!(project_tree(ui, &tree, &mut tree_state), None);
    assert_eq!(project_tree(ui, &ProjectTreeView { blind: true, ..tree }, &mut tree_state), None);
    let mut scans = sample::scans();
    assert_eq!(scan_table(ui, &scans, &mut Default::default()), None);
    scans.blind = true;
    assert_eq!(scan_table(ui, &scans, &mut ScanTableState { search: "nothing like this".into(), ..Default::default() }), None);
    // The classifier, the features and training.
    assert_eq!(classifier_all(ui, &sample::classifier(), &mut sample::classifier_state()), None);
    features_panel(ui, &mut sample::features_state());
    assert_eq!(training_panel(ui, &sample::training(), &mut Default::default()), None);
    assert_eq!(pick_panel(ui, &mut sample::pick_state(), &sample::pick()), None);
    let busy = PickView { run: Some(RunView { label: "Searching".into(), fraction: None }), ..sample::pick() };
    assert_eq!(pick_panel(ui, &mut sample::pick_state(), &busy), None);
    assert_eq!(count_all(ui, &sample::count(), &mut sample::count_state()), None);
    assert_eq!(review_panel(ui, &sample::review_view(), &mut ReviewState { selected: Some(118), ..Default::default() }), None);
    assert_eq!(object_table(ui, &sample::objects(), &mut Default::default()), None);
    assert_eq!(compare_view(ui, &sample::comparison(), &mut Default::default()), None);
    let busy = ProposeView { run: Some(RunView { label: "Looking at the voxels".into(), fraction: Some(0.4) }), colouring: true, ..proposal() };
    assert_eq!(propose_panel(ui, &busy, &mut Default::default()), None);
}

fn proposal() -> ProposeView {
    let group = |i: u8, share, grey| ProposeGroupView { name: format!("Group {i}"), color: [40 * i, 90, 120], share, grey, ticked: true };
    ProposeView {
        values: 4,
        mask: Some("from 40".into()),
        groups: vec![group(1, 0.7, 12.0), group(2, 0.2995, 96.0), group(3, 0.0005, 201.0)],
        made_from: "Made from 262 144 random voxels, 4 feature values each.".into(),
        warning: Some("The mask changed after these groups were found.".into()),
        ..Default::default()
    }
}

#[test]
fn the_groups_are_named_merged_and_used() {
    let view = proposal();
    let mut state = ProposeState::default();
    let press = |id: &str, state: &mut ProposeState, view: &ProposeView| {
        let mut w = Window::new(480.0);
        let mut got = Vec::new();
        w.click(id, &mut |ui| got.extend(propose_panel(ui, view, state)));
        got
    };
    assert_eq!(press("propose.run", &mut state, &view), [ProposeAction::Propose]);
    assert_eq!(press("propose.merge", &mut state, &view), [], "two groups must be selected first");
    press("propose.group.3", &mut state, &view);
    press("propose.group.1", &mut state, &view);
    press("propose.group.2", &mut state, &view);
    press("propose.group.2", &mut state, &view);
    assert_eq!(press("propose.merge", &mut state, &view), [ProposeAction::Merge(vec![2, 0])]);
    assert!(state.selected.is_empty());
    assert_eq!(press("propose.tick.2", &mut state, &view), [ProposeAction::Tick(1, false)]);
    assert_eq!(press("propose.show3d", &mut state, &view), [ProposeAction::Show3d]);
    assert_eq!(press("propose.use-as-classes", &mut state, &view), [ProposeAction::UseAsClasses]);
    let mut none = view.clone();
    none.groups.iter_mut().for_each(|g| g.ticked = false);
    assert_eq!(press("propose.use-as-classes", &mut state, &none), []);
    let cannot = ProposeView { why_not: Some("Open a scan first.".into()), ..view };
    assert_eq!(press("propose.run", &mut state, &cannot), []);
    assert_eq!(actions_of(NARROW, "train.class.propose", &mut |ui| classifier_panel(ui, &sample::classifier(), &mut Default::default(), &mut false)), [ClassifierAction::Propose]);
}

#[test]
fn every_piece_draws_empty_and_full_narrow_and_wide() {
    for width in [NARROW, WIDE, 60.0] {
        let mut w = Window::new(width);
        w.settle(&mut draw_empty);
        let mut w = Window::new(width);
        w.settle(&mut draw_full);
    }
}

#[test]
fn the_dialog_draws() {
    for (width, height) in [(NARROW, 500.0), (WIDE, 900.0), (120.0, 100.0)] {
        let mut w = Window::new(width);
        w.size.y = height;
        for view in [NewProjectView::default(), sample::new_project(), NewProjectView { scans: vec![NewScanView::default()], error: Some("The folder is not empty.".into()) }] {
            let mut state = sample::new_project_state();
            w.settle(&mut |ui| assert_eq!(new_project_dialog(ui.ctx(), &mut state, &view), None));
        }
    }
}

/// Bad numbers and indices are repaired, nothing panics.
#[test]
fn bad_values_are_repaired() {
    let mut w = Window::new(NARROW);
    let mut classifier = ClassifierState { active: 99, brush_radius: f32::NAN, opacity: 7.0, rename: Some((12, "x".into())), confirm_remove: Some(40), ..Default::default() };
    let mut features = FeaturesState { voxel_um: f64::NAN, scales_vox: [f64::NAN; SCALE_COUNT], ..Default::default() };
    let mut pick = PickState { brush_um: f64::INFINITY, tolerance: u32::MAX, ..Default::default() };
    let mut count = CountState { min_um: f64::NAN, max_um: f64::NAN, drag_upper: Some(true), min_sphericity: f64::NAN, max_elongation: f64::NAN, ..Default::default() };
    let mut new = NewProjectState { diameter_um: f64::NAN, ..Default::default() };
    let mut review = ReviewState { selected: Some(999), place: usize::MAX, n: 0 };
    let mut compare = CompareState { measure: 50, factor: 50, ..Default::default() };
    let mut bad = sample::comparison();
    bad.axis = rvox_stats::Axis { min: f64::NAN, max: f64::NAN, ticks: vec![f64::NAN] };
    bad.points[0].value = f64::NAN;
    bad.points[1].group = 77;
    bad.dots.push(rvox_stats::Dot { group: 9, index: 9, x_offset: f64::NAN, value: f64::NAN });
    let mut hist = sample::count();
    hist.histogram = vec![Bin { lo: f64::NAN, hi: f64::INFINITY, count: u32::MAX }];
    let training = TrainingView { trained: true, seconds: f32::NAN, oob_accuracy: Some(f32::NAN), slice_ms: Some(f32::INFINITY), run: Some(RunView { label: String::new(), fraction: Some(f32::NAN) }), ..Default::default() };
    w.settle(&mut |ui| {
        classifier_all(ui, &sample::classifier(), &mut classifier);
        classifier_all(ui, &ClassifierView::default(), &mut ClassifierState { active: 3, ..Default::default() });
        features_panel(ui, &mut features);
        training_panel(ui, &training, &mut TrainingState::default());
        pick_panel(ui, &mut pick, &sample::pick());
        count_all(ui, &hist, &mut count);
        review_panel(ui, &sample::review_view(), &mut review);
        compare_view(ui, &bad, &mut compare);
        let rows = [ObjectRow { diameter_um: f64::NAN, volume_um3: f64::INFINITY, sphericity: f64::NAN, confidence: f32::NAN, ..Default::default() }];
        object_table(ui, &rows, &mut ObjectTableState::default());
        new_project_dialog(ui.ctx(), &mut new, &sample::new_project());
    });
    assert_eq!((classifier.active, classifier.brush_radius, classifier.opacity, classifier.rename.clone(), classifier.confirm_remove), (3, 5.0, 1.0, None, None));
    assert_eq!(pick.tolerance, 255);
    assert_eq!(pick.brush_um, 200.0);
    assert_eq!((count.min_um, count.max_um), (0.0, f64::INFINITY));
    assert_eq!(new.diameter_um, 25.0);
    assert_eq!(review.n, 2);
    assert_eq!(review.selected, Some(420), "the last object takes the place");
    assert_eq!((compare.measure, compare.factor), (2, 0));
}

// ------------------------------------------------------------------ clicks give actions

#[test]
fn project_tree_clicks() {
    let view = sample::tree();
    // The list of the scans scrolls: with the other groups folded, the last scan is in view.
    let mut folded = ProjectTreeState::default();
    folded.closed.extend(["Group A".to_string(), "Group B".to_string()]);
    for width in [NARROW, WIDE] {
        let mut state = folded.clone();
        let got = actions_of(width, "project.scan", &mut |ui| project_tree(ui, &view, &mut state));
        assert_eq!(got, [ProjectAction::OpenScan("s11".into())]);
        assert_eq!(state.selected.as_deref(), Some("s11"));
        assert_eq!(actions_of(width, "project.add-scans", &mut |ui| project_tree(ui, &view, &mut Default::default())), [ProjectAction::AddScans]);
        assert_eq!(actions_of(width, "project.groups", &mut |ui| project_tree(ui, &view, &mut Default::default())), [ProjectAction::EditGroups]);
    }
    // A click on a group folds it.
    let mut state = folded.clone();
    let got = actions_of::<ProjectAction>(NARROW, "project.group", &mut |ui| project_tree(ui, &view, &mut state));
    assert!(got.is_empty() && state.closed.contains("Group C"), "{state:?}");
}

#[test]
fn scan_table_clicks() {
    let mut view = sample::scans();
    let width = 1600.0;
    let click = |view: &ScanTableView, state: &mut ScanTableState, id: &str| actions_of(width, id, &mut |ui| scan_table(ui, view, state));
    let mut state = ScanTableState::default();
    assert_eq!(click(&view, &mut state, "scans.open"), [ScanTableAction::Open("s11".into())]);
    assert_eq!(click(&view, &mut state, "scans.add"), [ScanTableAction::AddScans]);
    assert_eq!(click(&view, &mut state, "scans.add-factor"), [ScanTableAction::AddFactor]);
    assert_eq!(click(&view, &mut state, "scans.run-all"), [ScanTableAction::RunAll]);
    assert_eq!(click(&view, &mut state, "scans.blind"), [ScanTableAction::SetBlind(true)]);
    view.running = true;
    assert_eq!(click(&view, &mut state, "scans.run-all"), []);
    // Relink is only there for the scan that moved.
    assert_eq!(click(&view, &mut state, "scans.relink"), [ScanTableAction::Relink("s9".into())]);
    // Remove asks first.
    let mut w = Window::new(width);
    let mut got = Vec::new();
    let mut f = |ui: &mut Ui| got.extend(scan_table(ui, &view, &mut state));
    w.click("scans.remove", &mut f);
    w.click("scans.remove.yes", &mut f);
    assert_eq!(got, [ScanTableAction::Remove("s11".into())]);
    // A level from the picker of the last row.
    let mut w = Window::new(width);
    let mut got = Vec::new();
    let mut state = ScanTableState::default();
    let mut f = |ui: &mut Ui| got.extend(scan_table(ui, &view, &mut state));
    w.click("scans.level", &mut f);
    w.settle(&mut f);
    let combo = rvox_ui_help::rect_of(&w.ctx, "scans.level").expect("picker");
    // The list opens under or over the picker; try the places until "A" is hit.
    for dy in [-90.0, -70.0, -50.0, -30.0, 30.0, 50.0, 70.0, 90.0] {
        w.click_at(Pos2::new(combo.left() + 20.0, combo.center().y + dy), &mut f);
        w.click("scans.level", &mut f);
    }
    assert!(got.iter().any(|a| matches!(a, ScanTableAction::SetLevel { scan, factor, level } if scan == "s11" && factor == "Group" && level != "C")), "{got:?}");
}

#[test]
fn dialog_clicks() {
    let view = sample::new_project();
    for width in [NARROW, WIDE] {
        let click = |state: &mut NewProjectState, id: &str| actions_of(width, id, &mut |ui| new_project_dialog(ui.ctx(), state, &view));
        let mut state = sample::new_project_state();
        assert_eq!(click(&mut state, "project.new.create"), [NewProjectAction::Create]);
        assert_eq!(click(&mut state, "project.new.cancel"), [NewProjectAction::Cancel]);
        assert_eq!(click(&mut state, "project.new.browse"), [NewProjectAction::BrowseFolder]);
        assert_eq!(click(&mut state, "project.new.add-scans"), [NewProjectAction::AddScans]);
        // Create is off without a name.
        let mut state = NewProjectState { name: "  ".into(), ..sample::new_project_state() };
        assert_eq!(click(&mut state, "project.new.create"), []);
    }
    let mut w = Window::new(WIDE);
    let mut state = sample::new_project_state();
    let mut got = Vec::new();
    let mut f = |ui: &mut Ui| got.extend(new_project_dialog(ui.ctx(), &mut state, &view));
    w.settle(&mut f);
    w.key(Key::Escape, &mut f);
    assert_eq!(got, [NewProjectAction::Cancel]);
}

#[test]
fn classifier_clicks_and_keys() {
    let view = sample::classifier();
    for width in [NARROW, WIDE] {
        let mut state = sample::classifier_state();
        let click = |state: &mut ClassifierState, id: &str| actions_of(width, id, &mut |ui| classifier_all(ui, &view, state));
        assert_eq!(click(&mut state, "train.class.add"), [ClassifierAction::AddClass]);
        assert_eq!(click(&mut state, "train.undo"), [ClassifierAction::Undo]);
        assert_eq!(click(&mut state, "train.redo"), [], "nothing to redo");
        assert_eq!(click(&mut state, "train.class"), []);
        assert_eq!(state.active, 3, "the last class row");
        click(&mut state, "train.overlay.uncertainty");
        assert!(state.show_uncertainty);
    }
    // Number keys choose a class.
    let mut w = Window::new(NARROW);
    let mut state = sample::classifier_state();
    let mut got = Vec::new();
    let mut f = |ui: &mut Ui| got.extend(classifier_all(ui, &view, &mut state));
    w.settle(&mut f);
    w.key(Key::Num3, &mut f);
    w.key(Key::Num9, &mut f);
    assert_eq!(state.active, 2);
    // Rename: type, then Enter.
    let mut w = Window::new(NARROW);
    let mut state = sample::classifier_state();
    let mut got = Vec::new();
    let mut f = |ui: &mut Ui| got.extend(classifier_all(ui, &view, &mut state));
    w.settle(&mut f);
    let rect = |w: &Window, id: &str| rvox_ui_help::rect_of(&w.ctx, id).expect("drawn").center();
    let rename = rect(&w, "train.class.rename");
    w.click_at(rename, &mut f);
    w.settle(&mut f);
    w.frame(vec![Event::Key { key: Key::End, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }], &mut f);
    w.frame(vec![Event::Text("2".into())], &mut f);
    w.key(Key::Enter, &mut f);
    assert_eq!(got, [ClassifierAction::RenameClass(0, "Particle2".into())]);
    // Remove asks first.
    let mut w = Window::new(NARROW);
    let mut state = sample::classifier_state();
    let mut got = Vec::new();
    let mut f = |ui: &mut Ui| got.extend(classifier_all(ui, &view, &mut state));
    w.click("train.class.remove", &mut f);
    w.settle(&mut f);
    // The last control with this topic is "Keep it"; "Remove it" is left of it.
    let keep = rvox_ui_help::rect_of(&w.ctx, "train.class.remove").expect("drawn");
    w.click_at(Pos2::new(16.0, keep.center().y), &mut f);
    assert_eq!(got, [ClassifierAction::RemoveClass(0)]);
}

/// The brush is off until the user switches it on; a click on a tool does that too.
#[test]
fn a_click_on_a_tool_switches_the_brush_on() {
    let view = sample::classifier();
    for (id, read_only, want) in [("train.paint", false, true), ("train.tool", false, true), ("train.tool", true, false), ("train.paint", true, false)] {
        let mut w = Window::new(NARROW);
        crate::common::set_read_only(&w.ctx, read_only);
        let mut state = sample::classifier_state();
        let mut paint = false;
        w.click(id, &mut |ui| {
            classifier_panel(ui, &view, &mut state, &mut paint);
        });
        assert_eq!(paint, want, "{id}, read-only {read_only}");
        if id == "train.tool" {
            assert_eq!(state.tool, BrushTool::Eraser, "the last of the two tools");
        }
    }
}

#[test]
fn the_step_check_shows_the_grey_scale_and_starts_the_checks() {
    let view = TrainingView {
        grey_warning: Some("Other grey values.".into()),
        check: CheckView { shown: true, can_check: true, ..Default::default() },
        ..Default::default()
    };
    let mut state = TrainingState::default();
    let got = actions_of(WIDE, "train.check.strokes", &mut |ui| check_panel(ui, &view, &mut state));
    assert_eq!(got, [TrainingAction::CheckStrokes]);
    let mut w = Window::new(WIDE);
    w.settle(&mut |ui| {
        check_panel(ui, &view, &mut state);
    });
    assert!(rvox_ui_help::rect_of(&w.ctx, "train.grey").is_some());
}

#[test]
fn the_step_check_shows_what_the_neighbours_changed() {
    let moves = |share| MoveView { from: 2, to: 1, names: ["Background".into(), "Hair".into()], share, ..Default::default() };
    let changed = ChangedView {
        slice: Some(ShareView { share: 0.31, moves: vec![moves(0.27)] }),
        checked: Some((0, 1200)),
        warning: Some("Changed, not checked.".into()),
        ..Default::default()
    };
    let view = |changed: ChangedView| TrainingView { check: CheckView { shown: true, changed: Some(changed), ..Default::default() }, ..Default::default() };
    let mut state = TrainingState::default();
    let mut clicked = |topic: &str, changed: ChangedView| {
        let view = view(changed);
        actions_of(WIDE, topic, &mut |ui| check_panel(ui, &view, &mut state))
    };
    let got = |a| [TrainingAction::Changed(a)];
    assert_eq!(clicked("train.check.changed.only", changed.clone()), got(ChangedAction::Only(Some((2, 1)))));
    let one = ChangedView { only: Some((2, 1)), ..changed.clone() };
    assert_eq!(clicked("train.check.changed.only", one), got(ChangedAction::Only(None)));
    assert_eq!(clicked("train.check.changed.show", changed.clone()), got(ChangedAction::Show(true)));
    assert_eq!(clicked("train.check.changed.scan", changed.clone()), got(ChangedAction::CountScan));
    assert_eq!(clicked("train.check.changed.paint", changed.clone()), got(ChangedAction::PaintHere));
    // Nothing to step to before the scan is counted.
    assert!(clicked("train.check.changed.next", changed.clone()).is_empty());
    let counted = ChangedView { can_step: true, scan: changed.slice.clone(), ..changed.clone() };
    assert_eq!(clicked("train.check.changed.next", counted), got(ChangedAction::NextSlice));
    let running = ChangedView { running: Some(RunView::default()), ..changed };
    assert_eq!(clicked("train.check.changed.cancel", running), got(ChangedAction::CancelScan));
}

#[test]
fn the_clump_rule_is_a_switch() {
    for (now, want) in [(true, false), (false, true)] {
        let view = CountView { clump_rule: Some(now), ..sample::count() };
        let got = actions_of(WIDE, "count.clump-rule", &mut |ui| count_advanced(ui, &view, &mut sample::count_state()));
        assert_eq!(got, [CountAction::SetClumpRule(want)]);
    }
    // Without settings there is no rule to switch.
    let view = CountView { clump_rule: None, ..sample::count() };
    assert_eq!(actions_of(WIDE, "count.clump-rule", &mut |ui| count_advanced(ui, &view, &mut sample::count_state())), []);
}

/// A draft that needs a decision is in the main part; one that is only kept is in the fold.
#[test]
fn a_draft_that_blocks_shows_at_once() {
    for needs_decision in [true, false] {
        let draft = Some(DraftView { line: "A draft.".into(), load: true, discard: true, needs_decision });
        let view = CountView { draft, ..sample::count() };
        let mut main = Window::new(WIDE);
        main.settle(&mut |ui| {
            count_panel(ui, &view, &mut sample::count_state());
        });
        assert_eq!(rvox_ui_help::rect_of(&main.ctx, "count.draft").is_some(), needs_decision);
        let mut fold = Window::new(WIDE);
        fold.settle(&mut |ui| {
            count_advanced(ui, &view, &mut sample::count_state());
        });
        assert_eq!(rvox_ui_help::rect_of(&fold.ctx, "count.draft").is_some(), !needs_decision);
    }
}

#[test]
fn features_and_training_clicks() {
    for width in [NARROW, WIDE] {
        let mut state = sample::features_state();
        let got = actions_of(width, "train.feature.texture", &mut |ui| features_panel(ui, &mut state).then_some(()));
        assert_eq!(got.len(), 1);
        assert_eq!((state.on[4][4], state.count_on()), (true, 15));

        let mut view = sample::training();
        let click = |view: &TrainingView, id: &str| actions_of(width, id, &mut |ui| training_panel(ui, view, &mut Default::default()));
        assert_eq!(click(&view, "train.cancel"), [TrainingAction::Cancel]);
        assert_eq!(click(&view, "train.predict"), [], "a run is going");
        view.run = None;
        assert_eq!(click(&view, "train.predict"), [TrainingAction::Predict]);
        assert_eq!(click(&view, "train.save"), [TrainingAction::SaveVersion]);
        let mut state = TrainingState::default();
        let mut w = Window::new(width);
        let mut got = Vec::new();
        let mut f = |ui: &mut Ui| got.extend(training_panel(ui, &view, &mut state));
        // Off at the start: "Train now" is there. One click turns live update on, the next off.
        w.click("train.now", &mut f);
        w.click("train.live", &mut f);
        w.click("train.live", &mut f);
        assert_eq!(got, [TrainingAction::TrainNow, TrainingAction::LiveUpdate(true), TrainingAction::LiveUpdate(false)]);
    }
}

#[test]
fn live_update_is_off_until_clicked() {
    let mut state = TrainingState::default();
    assert!(!state.live_update);
    let view = TrainingView { busy: true, ..sample::training() };
    let mut w = Window::new(NARROW);
    let mut got = Vec::new();
    let mut f = |ui: &mut Ui| got.extend(training_panel(ui, &view, &mut state));
    w.settle(&mut f);
    assert!(rvox_ui_help::rect_of(&w.ctx, "train.now").is_some());
    let off = rvox_ui_help::rect_of(&w.ctx, "train.live").expect("drawn").size();
    w.click("train.live", &mut f);
    w.settle(&mut f);
    // The button keeps its size when it is on, also with the spinner.
    assert_eq!(rvox_ui_help::rect_of(&w.ctx, "train.live").expect("drawn").size(), off);
    assert!(got == [TrainingAction::LiveUpdate(true)] && state.live_update);
}

#[test]
fn pick_clicks() {
    for width in [NARROW, WIDE] {
        let view = sample::pick();
        let mut state = sample::pick_state();
        let click = |state: &mut PickState, id: &str| actions_of(width, id, &mut |ui| pick_panel(ui, state, &view));
        assert_eq!(click(&mut state, "count.pick.find"), [PickAction::FindSimilar]);
        assert_eq!(click(&mut state, "count.pick.undo"), [PickAction::Undo]);
        click(&mut state, "count.pick.wand");
        assert_eq!(state.tool, PickTool::Wand);
        click(&mut state, "count.pick.brighter");
        assert!(state.brighter_join);
        // Clear asks first: "Clear", then "Yes".
        let mut w = Window::new(width);
        let mut got = Vec::new();
        let mut f = |ui: &mut Ui| got.extend(pick_panel(ui, &mut state, &view));
        w.click("count.pick.clear", &mut f);
        w.settle(&mut f);
        // The last control with this topic is "No"; "Yes" is just left of it.
        let no = rvox_ui_help::rect_of(&w.ctx, "count.pick.clear").expect("drawn");
        w.click_at(Pos2::new(no.left() - 14.0, no.center().y), &mut f);
        assert_eq!(got, [PickAction::Clear]);
    }
}

#[test]
fn count_clicks_and_limit_drag() {
    for width in [NARROW, WIDE] {
        let view = sample::count();
        let mut state = sample::count_state();
        let click = |view: &CountView, state: &mut CountState, id: &str| actions_of(width, id, &mut |ui| count_all(ui, view, state));
        assert_eq!(click(&view, &mut state, "count.from-classifier"), [CountAction::CountFromClassifier]);
        assert_eq!(click(&view, &mut state, "count.save"), [CountAction::SaveResult]);
        assert_eq!(click(&view, &mut state, "count.export"), [CountAction::ExportTable]);
        assert_eq!(click(&view, &mut state, "count.export.volume"), [CountAction::ExportVolume]);
        let blocked = CountView { volume_blocked: Some("No".into()), ..view.clone() };
        assert_eq!(click(&blocked, &mut state, "count.export.volume"), []);
        let busy = CountView { run: Some(RunView::default()), ..view.clone() };
        assert_eq!(click(&busy, &mut state, "count.cancel"), [CountAction::Cancel]);
        assert_eq!(click(&busy, &mut state, "count.save"), []);
        // A plain click on the histogram changes nothing.
        let before = state;
        assert_eq!(click(&view, &mut state, "count.histogram"), []);
        assert_eq!(state, before);

        // Drag the upper limit to the right edge of the histogram.
        let mut w = Window::new(width);
        let mut got = Vec::new();
        let mut state = sample::count_state();
        let mut f = |ui: &mut Ui| got.extend(count_all(ui, &view, &mut state));
        w.settle(&mut f);
        let area = rvox_ui_help::rect_of(&w.ctx, "count.histogram").expect("histogram");
        // The axis of the sample goes from 14 to 70 µm; the limit 50 is at this place.
        let plot = Rect::from_min_max(area.min + vec2(4.0, 4.0), area.max - vec2(4.0, 16.0));
        let from = Pos2::new(plot.left() + (50.0 - 14.0) / 56.0 * plot.width(), area.center().y);
        let to = Pos2::new(plot.left() + (62.0 - 14.0) / 56.0 * plot.width(), area.center().y);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        w.frame(vec![Event::PointerMoved(from)], &mut f);
        w.frame(vec![button(from, true)], &mut f);
        w.frame(vec![Event::PointerMoved(from + vec2(12.0, 0.0))], &mut f);
        w.frame(vec![Event::PointerMoved(to)], &mut f);
        w.frame(vec![button(to, false)], &mut f);
        w.settle(&mut f);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(matches!(got[0], CountAction::SetLimits { min_um, max_um } if min_um == 26.0 && (max_um - 62.0).abs() < 0.5), "{got:?}");
    }
}

#[test]
fn shape_limits_unfold_and_reset() {
    for width in [NARROW, WIDE] {
        let mut state = CountState { min_sphericity: 0.8, max_elongation: 2.0, ..sample::count_state() };
        let view = sample::count();
        let mut w = Window::new(width);
        let mut got = Vec::new();
        let mut f = |ui: &mut Ui| got.extend(count_all(ui, &view, &mut state));
        w.settle(&mut f);
        // The section is folded at the start: its controls are not there.
        assert!(rvox_ui_help::rect_of(&w.ctx, "count.shape.reset").is_none());
        w.click("count.shape", &mut f);
        for _ in 0..8 {
            w.settle(&mut f);
        }
        w.click("count.shape.reset", &mut f);
        assert_eq!(got, [CountAction::SetShape { min_sphericity: 0.6, max_elongation: 2.5 }]);
    }
}

#[test]
fn the_surface_rule_is_chosen() {
    for width in [NARROW, WIDE] {
        let mut state = sample::count_state();
        let view = sample::count();
        let mut w = Window::new(width);
        let mut got = Vec::new();
        {
            let mut f = |ui: &mut Ui| got.extend(count_all(ui, &view, &mut state));
            w.click("count.surface", &mut f);
            for _ in 0..8 {
                w.settle(&mut f);
            }
            // The last radio button drawn is "away".
            w.click("count.surface.mode", &mut f);
        }
        assert_eq!(got, [CountAction::SetSurface]);
        assert_eq!((state.surface, state.surface_um), (SurfaceMode::Away, 30.0));
    }
}

#[test]
fn the_object_volume_window_exports_and_closes() {
    let view = ObjectsExportView { size: [100, 100, 50], voxel_um: [2.5; 3], step: 2, objects: 12, bits: 16 };
    for width in [NARROW, WIDE] {
        for (id, want) in [("count.export.volume.start", ObjectsExportAction::Export), ("count.export.volume.close", ObjectsExportAction::Close)] {
            let mut state = ObjectsExportState::default();
            let mut w = Window::new(width);
            let mut got = Vec::new();
            let mut f = |ui: &mut Ui| got.extend(objects_export_dialog(ui.ctx(), &view, &mut state));
            w.click(id, &mut f);
            assert_eq!(got, [want]);
        }
    }
}

#[test]
fn a_typed_surface_distance_is_taken_when_it_is_complete() {
    let mut state = CountState { surface: SurfaceMode::Near, surface_um: 30.0, ..sample::count_state() };
    let view = sample::count();
    let mut w = Window::new(WIDE);
    let mut got = Vec::new();
    {
        let mut f = |ui: &mut Ui| got.extend(count_all(ui, &view, &mut state));
        w.click("count.surface", &mut f);
        for _ in 0..8 {
            w.settle(&mut f);
        }
        w.click("count.surface.distance", &mut f);
        // The field is open for typing with its text selected.
        w.frame(vec![Event::Text("1".into())], &mut f);
        w.frame(vec![Event::Text("5".into())], &mut f);
        w.settle(&mut f);
        w.key(Key::Enter, &mut f);
        w.settle(&mut f);
    }
    assert_eq!(got, [CountAction::SetSurface]);
    assert_eq!(state.surface_um, 15.0);
}

/// Click the field `id`, type `text` one key at a time and end with Enter.
fn type_into(state: &mut CountState, id: &str, text: &str) -> Vec<CountAction> {
    let view = sample::count();
    let mut w = Window::new(WIDE);
    let mut got = Vec::new();
    {
        let mut f = |ui: &mut Ui| got.extend(count_all(ui, &view, state));
        if id.starts_with("count.shape.") {
            w.click("count.shape", &mut f);
            for _ in 0..8 {
                w.settle(&mut f);
            }
        }
        w.click(id, &mut f);
        for c in text.chars() {
            w.frame(vec![Event::Text(c.to_string())], &mut f);
            w.frame(vec![], &mut f);
        }
        w.key(Key::Enter, &mut f);
        w.settle(&mut f);
    }
    got
}

#[test]
fn a_limit_typed_digit_by_digit_is_the_typed_number() {
    for text in ["300", "250", "2000"] {
        let value: f64 = text.parse().unwrap();
        let mut state = sample::count_state();
        let min_um = state.min_um;
        let got = type_into(&mut state, "count.limit.max", text);
        assert_eq!(got, [CountAction::SetLimits { min_um, max_um: value }], "second limit {text}");
        assert_eq!((state.min_um, state.max_um), (min_um, value));

        // The first limit: a number above the second limit takes that one along.
        let mut state = sample::count_state();
        let got = type_into(&mut state, "count.limit.min", text);
        assert_eq!(got, [CountAction::SetLimits { min_um: value, max_um: value }], "first limit {text}");
    }
    let mut state = sample::count_state();
    let got = type_into(&mut state, "count.shape.sphericity", "0.75");
    assert!(matches!(got[..], [CountAction::SetShape { min_sphericity, .. }] if min_sphericity == 0.75), "{got:?}");
    let got = type_into(&mut state, "count.shape.elongation", "12.5");
    assert!(matches!(got[..], [CountAction::SetShape { max_elongation, .. }] if max_elongation == 12.5), "{got:?}");
}

#[test]
fn review_clicks_keys_and_move_on() {
    let view = sample::review_view();
    for width in [NARROW, WIDE] {
        let mut state = ReviewState { selected: Some(118), ..Default::default() };
        let click = |state: &mut ReviewState, id: &str| actions_of(width, id, &mut |ui| review_panel(ui, &view, state));
        assert_eq!(click(&mut state, "count.review.accept"), [ReviewAction::Accept(118)]);
        assert_eq!(click(&mut state, "count.review.reject"), [ReviewAction::Reject(118)]);
        assert_eq!(click(&mut state, "count.review.one"), [ReviewAction::SetCount(118, 1)]);
        // The last control with the topic of "It is N" is the number field; the button is left of it.
        let mut w = Window::new(width);
        let mut got = Vec::new();
        let mut s = ReviewState { selected: Some(118), n: 3, ..Default::default() };
        let mut f = |ui: &mut Ui| got.extend(review_panel(ui, &view, &mut s));
        w.settle(&mut f);
        let number = rvox_ui_help::rect_of(&w.ctx, "count.review.n").expect("drawn");
        w.click_at(Pos2::new(number.left() - 20.0, number.center().y), &mut f);
        assert_eq!(got, [ReviewAction::SetCount(118, 3)]);
        // A click on a row shows the object.
        let got = click(&mut state, "count.review.row");
        assert!(matches!(got[..], [ReviewAction::Show(_)]), "{got:?}");
        assert_eq!(state.selected.map(ReviewAction::Show), got.first().copied());
    }
    // Keys, and the next object after one left the queue.
    let mut w = Window::new(NARROW);
    let mut state = ReviewState { selected: Some(121), ..Default::default() };
    let mut got = Vec::new();
    let mut queue = view.clone();
    let mut f = |ui: &mut Ui| got.extend(review_panel(ui, &queue, &mut state));
    w.settle(&mut f);
    w.key(Key::A, &mut f);
    w.key(Key::R, &mut f);
    assert_eq!(got, [ReviewAction::Accept(121), ReviewAction::Reject(121)]);
    queue.queue.remove(1);
    let mut got = Vec::new();
    w.settle(&mut |ui| got.extend(review_panel(ui, &queue, &mut state)));
    assert_eq!(got, [ReviewAction::Show(302)]);
}

#[test]
fn object_table_sort_and_select() {
    let rows = sample::objects();
    let mut state = ObjectTableState::default();
    let got = actions_of(WIDE, "count.table.row", &mut |ui| object_table(ui, &rows, &mut state));
    // Sorted by id, the last row is object 307.
    assert_eq!(got, [ObjectTableAction::Select(307)]);
    assert_eq!(state.selected, Some(307));
    // The last header is "State": first click sorts by it, the second turns the order.
    let mut w = Window::new(WIDE);
    let mut state = ObjectTableState::default();
    let mut f = |ui: &mut Ui| {
        object_table(ui, &rows, &mut state);
    };
    w.click("count.table.sort", &mut f);
    w.click("count.table.sort", &mut f);
    assert_eq!((state.sort, state.ascending), (ObjectColumn::State, false));
}

#[test]
fn a_long_table_draws_only_what_is_seen() {
    let rows: Vec<ObjectRow> = (1..=20_000).map(|id| ObjectRow { id, ..Default::default() }).collect();
    let mut w = Window::new(WIDE);
    w.settle(&mut |ui| {
        object_table(ui, &rows, &mut ObjectTableState::default());
    });
    let last = rvox_ui_help::rect_of(&w.ctx, "count.table.row").expect("rows");
    assert!(last.bottom() < 2000.0, "{last:?}");
}

#[test]
fn compare_clicks() {
    let view = sample::comparison();
    for width in [NARROW, WIDE] {
        let mut state = CompareState::default();
        let click = |state: &mut CompareState, id: &str| actions_of(width, id, &mut |ui| compare_view(ui, &view, state));
        assert_eq!(click(&mut state, "compare.export"), [CompareAction::ExportTable]);
        assert_eq!(click(&mut state, "compare.reviewed"), [CompareAction::Changed]);
        assert!(state.reviewed_only);
        assert_eq!(click(&mut state, "compare.current"), [CompareAction::Changed]);
        assert!(state.current_only);
        assert_eq!(click(&mut state, "compare.scan"), [CompareAction::OpenScan("s11".into())]);
    }
}

/// A click on a dot of the plot opens that scan.
#[test]
fn compare_dot_click() {
    let mut view = sample::comparison();
    // One group, one dot in the middle of the axis: it sits in the middle of the plot.
    view.groups.truncate(1);
    view.summaries.clear();
    view.points.truncate(1);
    view.points[0].value = 125.0;
    view.dots = vec![rvox_stats::Dot { group: 0, index: 0, x_offset: 0.0, value: 125.0 }];
    view.stale = 0;
    let mut w = Window::new(NARROW);
    let mut got = Vec::new();
    let mut f = |ui: &mut Ui| got.extend(compare_view(ui, &view, &mut CompareState::default()));
    w.settle(&mut f);
    let area = rvox_ui_help::rect_of(&w.ctx, "compare.plot").expect("plot");
    // One group: a wide band, so 46 px axis on the left, 84 px right, 28 px on top, 36 px below.
    let at = Pos2::new((area.left() + 46.0 + area.right() - 84.0) / 2.0, (area.top() + 28.0 + area.bottom() - 36.0) / 2.0);
    w.click_at(at, &mut f);
    assert_eq!(got, [CompareAction::OpenScan("s0".into())]);
}

// ------------------------------------------------------------------ help topics

/// Every help topic id that the panels use is registered in `rvox-ui-help` (the one list of
/// topics; the manual check reads it too).
#[test]
fn every_topic_id_of_the_panels_is_registered() {
    let sources = [
        include_str!("changed.rs"),
        include_str!("check.rs"),
        include_str!("classifier.rs"),
        include_str!("compare.rs"),
        include_str!("count.rs"),
        include_str!("features.rs"),
        include_str!("groups.rs"),
        include_str!("lock.rs"),
        include_str!("new_project.rs"),
        include_str!("pick.rs"),
        include_str!("project_tree.rs"),
        include_str!("review.rs"),
        include_str!("run_all.rs"),
        include_str!("scan_table.rs"),
        include_str!("training.rs"),
    ];
    let used: std::collections::BTreeSet<&str> = sources
        .iter()
        .flat_map(|s| s.split('"'))
        .filter(|lit| {
            ["project.", "scans.", "train.", "count.", "compare."].iter().any(|p| lit.starts_with(p)) && lit.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '-')
        })
        .collect();
    assert!(used.len() > 100, "{}", used.len());
    for id in &used {
        assert!(rvox_ui_help::topic(id).is_some(), "not a help topic: {id}");
    }
}

#[test]
fn review_box_marks_a_count_without_doubtful_objects() {
    // Shown and not set: a click sets the mark. Shown and set: a click takes it back.
    for (now, want) in [(false, true), (true, false)] {
        let view = ReviewView { queue: Vec::new(), checked: Some(now) };
        let got = actions_of(WIDE, "count.review.checked", &mut |ui| review_panel(ui, &view, &mut Default::default()));
        assert_eq!(got, [ReviewAction::SetChecked(want)]);
    }
}

#[test]
fn run_all_clicks() {
    let view = RunAllView { classifier: "demo v1".into(), all: 12, without_current: 2, reviewed_all: 5, open_in_all: true, ..Default::default() };
    for width in [NARROW, WIDE] {
        let click = |view: &RunAllView, state: &mut RunAllState, id: &str| actions_of(width, id, &mut |ui| run_all_dialog(ui.ctx(), view, state));
        let mut state = RunAllState::default();
        assert!(state.only_without_current);
        assert_eq!(click(&view, &mut state, "scans.run-all.run"), [RunAllAction::Run]);
        assert_eq!(click(&view, &mut state, "scans.run-all.cancel"), [RunAllAction::Cancel]);
        assert!(click(&view, &mut state, "scans.run-all.all").is_empty() && !state.only_without_current);
        assert!(click(&view, &mut state, "scans.run-all.missing").is_empty() && state.only_without_current);
        // Nothing to count: "Run" is off.
        let none = RunAllView { without_current: 0, ..view.clone() };
        assert_eq!(click(&none, &mut state, "scans.run-all.run"), []);
        // The progress: a run has a Cancel button, a finished one a Close button.
        let running = RunProgressView { title: "scan 1 of 2".into(), run: Some(RunView { label: "Loading".into(), fraction: Some(0.5) }), lines: vec![] };
        let over = RunProgressView { title: "Counted 1 of 2 scans.".into(), run: None, lines: vec!["b: the scan cannot be loaded".into()] };
        let press = |view: &RunProgressView, id: &str| actions_of(width, id, &mut |ui| run_all_progress(ui, view));
        assert_eq!(press(&running, "scans.run-all.stop"), [RunProgressAction::Stop]);
        assert_eq!(press(&over, "scans.run-all.close"), [RunProgressAction::Close]);
    }
}

// ------------------------------------------------------------------ read-only mode

/// Every control that changes the project: none of them does anything in the read-only mode,
/// and its tooltip with the reason still fits in three lines.
#[test]
fn a_read_only_project_keeps_every_write_control_off() {
    let topics = [
        "project.add-scans", "scans.add", "scans.add-factor", "scans.run-all", "scans.blind", "scans.level", "scans.relink",
        "scans.remove", "project.groups.delete-group", "project.groups.rename-group", "project.groups.rename-factor",
        "project.groups.delete-factor", "project.groups.level-name", "project.groups.add-level", "project.groups.factor-name",
        "project.groups.factor-levels", "project.groups.add-factor", "train.class.color", "train.class.add",
        "train.class.rename", "train.class.remove", "train.save", "count.save", "train.paint", "menu.project.add-scans",
        "menu.project.add-volumes", "menu.project.blind", "project.info.diameter", "project.info.voxel", "project.info.save",
    ];
    let ctx = Context::default();
    let mut out = ctx.run_ui(Default::default(), |_| {});
    out.textures_delta.clear();
    for id in topics {
        let topic = rvox_ui_help::topic(id).unwrap_or_else(|| panic!("{id}"));
        let text = format!("{}\n{}", topic.tip, crate::common::READ_ONLY_REASON);
        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        let galley = ctx.layer_painter(egui::LayerId::background()).layout(text.clone(), font, egui::Color32::WHITE, rvox_ui_help::TIP_WIDTH);
        assert!(galley.rows.len() <= rvox_ui_help::MAX_TIP_LINES, "{id}: {} lines: {text}", galley.rows.len());
    }

    let mut w = Window::new(WIDE);
    crate::common::set_read_only(&w.ctx, true);
    let scans = sample::scans();
    let mut state = ScanTableState::default();
    let got = std::cell::RefCell::new(Vec::new());
    let mut table = |ui: &mut Ui| got.borrow_mut().extend(scan_table(ui, &scans, &mut state));
    for id in ["scans.add", "scans.add-factor", "scans.run-all", "scans.blind", "scans.level", "scans.relink", "scans.remove"] {
        w.click(id, &mut table);
    }
    assert!(got.borrow().is_empty(), "{got:?}");
    // Opening a scan changes nothing: it stays.
    w.click("scans.open", &mut table);
    assert!(matches!(got.borrow()[..], [ScanTableAction::Open(_)]), "{got:?}");

    let mut w = Window::new(WIDE);
    crate::common::set_read_only(&w.ctx, true);
    let view = sample::classifier();
    let mut state = sample::classifier_state();
    let got = std::cell::RefCell::new(Vec::new());
    let mut panel = |ui: &mut Ui| got.borrow_mut().extend(classifier_all(ui, &view, &mut state));
    for id in ["train.class.add", "train.class.rename", "train.class.remove"] {
        w.click(id, &mut panel);
    }
    assert!(got.borrow().is_empty(), "{got:?}");
    assert!(state.rename.is_none() && state.confirm_remove.is_none());

    let mut w = Window::new(WIDE);
    crate::common::set_read_only(&w.ctx, true);
    let view = GroupsView {
        factors: vec![FactorGroupsView { name: "F".into(), groups: vec![GroupRowView { name: "A".into(), scans: 3, ..Default::default() }] }],
        ..Default::default()
    };
    let mut state = GroupsState::default();
    state.factor_name.push_str("new");
    let got = std::cell::RefCell::new(Vec::new());
    let mut groups = |ui: &mut Ui| got.borrow_mut().extend(groups_panel(ui, &view, &mut state));
    for id in ["project.groups.delete-group", "project.groups.rename-group", "project.groups.rename-factor", "project.groups.add-factor"] {
        w.click(id, &mut groups);
    }
    assert!(got.borrow().is_empty(), "{got:?}");
    assert!(rvox_ui_help::rect_of(&w.ctx, "project.groups.delete-yes").is_none(), "no question opens");
    w.click("project.groups.close", &mut groups);
    assert_eq!(*got.borrow(), [GroupsAction::Close]);
}

#[test]
fn lock_dialog_clicks() {
    let holder = LockHolderView { owner: "user".into(), host: "computer".into(), pid: 7, since: "2026-12-27T10:00:00Z".into() };
    for view in [LockedView { project: "demo.rvoxproj".into(), holder: Some(holder), error: String::new() }, LockedView::default()] {
        for width in [NARROW, WIDE] {
            let click = |id: &str| actions_of(width, id, &mut |ui| locked_dialog(ui.ctx(), &view));
            assert_eq!(click("project.lock.read-only"), [LockedAction::OpenReadOnly]);
            assert_eq!(click("project.lock.cancel"), [LockedAction::Cancel]);
        }
    }
}

fn mask_sample() -> MaskView {
    MaskView {
        bars: (0..64).map(|i| 1000 / (i + 1)).collect(),
        from: 0,
        to: 255,
        max_value: 255,
        range: Some((97, 255)),
        kept: 0.18,
        in_use: "Otsu \u{b7} from 97 \u{b7} 18 % kept".into(),
        offer: "Otsu, above".into(),
        warning: "The clean-up was not possible.".into(),
        run: Some(RunView { label: "Filling holes".into(), fraction: None }),
        ..Default::default()
    }
}

#[test]
fn the_mask_step_gives_its_actions() {
    for width in [NARROW, WIDE] {
        let mut view = mask_sample();
        let cases = [("mask.clear", MaskAction::Clear), ("mask.use", MaskAction::Use), ("mask.count", MaskAction::Count), ("mask.show", MaskAction::Show3d(true)), ("mask.cancel", MaskAction::Cancel)];
        for (id, want) in cases {
            assert_eq!(actions_of(width, id, &mut |ui| mask_panel(ui, &view, &mut Default::default())), [want], "{id}");
        }
        view.run = None;
        assert_eq!(actions_of(width, "mask.again", &mut |ui| mask_panel(ui, &view, &mut Default::default())), [MaskAction::MakeAgain]);
        // The mask that is in use already, and an empty one, cannot be used.
        view.same_as_in_use = true;
        assert!(actions_of(width, "mask.use", &mut |ui| mask_panel(ui, &view, &mut Default::default())).is_empty());
        (view.range, view.kept) = (None, 0.0);
        assert!(actions_of(width, "mask.count", &mut |ui| mask_panel(ui, &view, &mut Default::default())).is_empty());
let mut state = MaskState { method: MaskMethod::Clusters, keep: MaskKeep::Between, clusters: 5, ..Default::default() };
        state.choose_classes();
        let mut w = Window::new(width);
        view.why_not = None;
        w.settle(&mut |ui| {
            mask_panel(ui, &view, &mut state);
            mask_advanced(ui, &view, &mut state);
        });
        assert_eq!((state.first_class, state.last_class), (2, 4));
    }
}

#[test]
fn physical_preview_is_separate_from_applying_the_mask() {
    for width in [NARROW, WIDE] {
        let mut view = MaskView { run: None, preview_available: true, cleanup_summary: Some("Removed 2 objects.".into()), ..mask_sample() };
        let mut state = MaskState { physical: Some(rvox_core::PhysicalMinimum::DiameterUm(20.0)), ..Default::default() };
        assert!(actions_of(width, "mask.use", &mut |ui| mask_panel(ui, &view, &mut state)).is_empty());
        assert!(actions_of(width, "mask.count", &mut |ui| mask_panel(ui, &view, &mut state)).is_empty());
        assert_eq!(actions_of(width, "mask.clear", &mut |ui| mask_panel(ui, &view, &mut state)), [MaskAction::Clear]);
        view.spacing_um = Some([2.0, 3.0, 4.0]);
        assert!(actions_of(width, "mask.removed.preview", &mut |ui| mask_panel(ui, &view, &mut state)).is_empty());
        assert!(state.preview_removed);
        assert!(actions_of(width, "mask.removed.only", &mut |ui| mask_panel(ui, &view, &mut state)).is_empty());
        assert!(state.removed_only);
        assert_eq!(actions_of(width, "mask.use", &mut |ui| mask_panel(ui, &view, &mut state)), [MaskAction::Use]);
        assert_eq!(state.physical, Some(rvox_core::PhysicalMinimum::DiameterUm(20.0)));
    }
}

#[test]
fn a_click_on_the_mask_histogram_moves_the_limit() {
    let view = MaskView { run: None, ..mask_sample() };
    let mut state = MaskState::default();
    let mut w = Window::new(NARROW);
    let mut f = |ui: &mut Ui| {
        mask_panel(ui, &view, &mut state);
    };
    w.click("mask.histogram", &mut f);
    assert_eq!(state.method, MaskMethod::Manual);
    assert!((state.lower as i32 - 128).abs() <= 1 && state.upper == 255, "{state:?}");
    assert_eq!(state.drag, None);
}

#[test]
fn the_switch_of_the_mask_shows_only_with_a_mask() {
    let mut view = TrainingView { inside: Some(InsideView { on: true, mask: "Otsu".into(), outside: 12 }), ..Default::default() };
    let click = |view: &TrainingView| actions_of(NARROW, "train.inside", &mut |ui| training_panel(ui, view, &mut Default::default()));
    assert_eq!(click(&view), [TrainingAction::OnlyInside(false)]);
    view.inside = None;
    let mut w = Window::new(NARROW);
    w.settle(&mut |ui| {
        training_panel(ui, &view, &mut Default::default());
    });
    assert!(rvox_ui_help::rect_of(&w.ctx, "train.inside").is_none());
}
