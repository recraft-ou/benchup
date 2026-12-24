#[cfg(test)]
use crate::test_ui::ContextExt as _;
use super::*;
use crate::project_files::Outcome;

fn deliver(app: &mut BenchUpApp, result: Result<Outcome, String>, ctx: &egui::Context) {
    let (sender, receiver) = std::sync::mpsc::channel();
    app.project.pending = Some(receiver);
    sender.send(result).unwrap();
    app.poll_project(ctx);
}

#[cfg(not(target_arch = "wasm32"))]
fn write_project_file(path: &std::path::Path, doc: &Document) {
    let json = serde_json::to_string(doc).unwrap();
    crate::project_files::write(path, &crate::project_files::encode(&json).unwrap()).unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
fn settle(app: &mut BenchUpApp, ctx: &egui::Context) {
    for _ in 0..100 {
        app.poll_project(ctx);
        if app.project.pending.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn external_edit_reloads_a_clean_project_and_keeps_the_view() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("house.bup");
    write_project_file(&path, &Document::default());
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.replace_project(Document::default(), Some(path.clone()), &ctx);
    app.doc.camera.yaw = 0.7;
    let mut external = Document::default();
    external.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    write_project_file(&path, &external);
    app.poll_external_file(&ctx);
    settle(&mut app, &ctx);
    assert_eq!(app.doc.model, external.model);
    assert_eq!(app.doc.camera.yaw, 0.7);
    assert!(!app.project.modified);
    assert!(!app.project.external_change);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn external_edit_with_unsaved_changes_asks_instead_of_replacing_the_model() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("house.bup");
    write_project_file(&path, &Document::default());
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.replace_project(Document::default(), Some(path.clone()), &ctx);
    app.doc.model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    app.project.modified = true;
    let local = app.doc.model.clone();
    let mut external = Document::default();
    external.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    write_project_file(&path, &external);
    app.poll_external_file(&ctx);
    assert!(app.project.external_change);
    assert!(app.project.pending.is_none());
    assert_eq!(app.doc.model, local);
    app.poll_external_file(&ctx);
    assert!(app.project.pending.is_none());
    assert_eq!(app.doc.model, local);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn own_save_does_not_reload_the_project() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("house.bup");
    write_project_file(&path, &Document::default());
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.replace_project(Document::default(), Some(path.clone()), &ctx);
    app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.project.modified = true;
    write_project_file(&path, &app.doc);
    deliver(&mut app, Ok(Outcome::Saved(Some(path), None)), &ctx);
    app.poll_external_file(&ctx);
    assert!(app.project.pending.is_none());
    assert!(!app.project.external_change);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn unreadable_external_write_keeps_the_document_and_retries_on_the_next_change() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("house.bup");
    write_project_file(&path, &Document::default());
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.replace_project(Document::default(), Some(path.clone()), &ctx);
    std::fs::write(&path, b"half written").unwrap();
    app.poll_external_file(&ctx);
    settle(&mut app, &ctx);
    assert!(app.project.error.is_none());
    assert!(app.doc.model.objects.is_empty());
    let mut external = Document::default();
    external.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    write_project_file(&path, &external);
    app.project.external_checked = None;
    app.poll_external_file(&ctx);
    settle(&mut app, &ctx);
    assert_eq!(app.doc.model, external.model);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn external_file_is_checked_at_most_once_a_second() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("house.bup");
    write_project_file(&path, &Document::default());
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.replace_project(Document::default(), Some(path.clone()), &ctx);
    app.poll_external_file(&ctx);
    let mut external = Document::default();
    external.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    write_project_file(&path, &external);
    app.poll_external_file(&ctx);
    assert!(app.project.pending.is_none());
    assert!(app.doc.model.objects.is_empty());
    app.project.external_checked = None;
    app.poll_external_file(&ctx);
    settle(&mut app, &ctx);
    assert_eq!(app.doc.model, external.model);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn same_content_rewrite_does_not_reload_or_prompt() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("house.bup");
    write_project_file(&path, &Document::default());
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.replace_project(Document::default(), Some(path.clone()), &ctx);
    app.doc.model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    app.project.modified = true;
    let local = app.doc.model.clone();
    write_project_file(&path, &Document::default());
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
        .unwrap();
    app.poll_external_file(&ctx);
    assert!(!app.project.external_change);
    assert!(app.project.pending.is_none());
    assert_eq!(app.doc.model, local);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn external_edit_waits_until_a_viewport_drag_ends() {
    let ctx = egui::Context::default();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("house.bup");
    write_project_file(&path, &Document::default());
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.replace_project(Document::default(), Some(path.clone()), &ctx);
    app.gesture = Some(Gesture {
        button: egui::PointerButton::Primary,
        start: Pos2::ZERO,
        last: Pos2::ZERO,
        kind: GestureKind::Select { additive: false },
    });
    let mut external = Document::default();
    external.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    write_project_file(&path, &external);
    app.poll_external_file(&ctx);
    assert!(app.project.pending.is_none());
    assert!(app.doc.model.objects.is_empty());
    app.gesture = None;
    app.project.external_checked = None;
    app.poll_external_file(&ctx);
    settle(&mut app, &ctx);
    assert_eq!(app.doc.model, external.model);
}

#[test]
fn selection_restores_for_its_project_and_ignores_missing_or_hidden_entities() {
    let ctx = egui::Context::default();
    let mut doc = Document::default();
    let visible = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let hidden = doc.model.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
    doc.model.hidden.insert(hidden);
    doc.selection = BTreeSet::from([visible, hidden, u64::MAX]);
    let mut app = BenchUpApp::with_document(doc, None, true);
    assert_eq!(app.selected, BTreeSet::from([visible]));
    assert_eq!(app.doc.selection, app.selected);

    // Integer IDs start over in another project; its own selection must win.
    let mut other = Document::default();
    assert_eq!(
        other.model.add_edge(DVec3::ZERO, DVec3::Z).unwrap(),
        visible
    );
    let selected = other.model.add_edge(DVec3::Y, DVec3::Y + DVec3::Z).unwrap();
    other.selection.insert(selected);
    app.replace_project(other, None, &ctx);
    assert_eq!(app.selected, BTreeSet::from([selected]));
    assert!(!app.project.modified);
    app.new_model(&ctx);
    assert!(app.selected.is_empty());
    assert!(app.doc.selection.is_empty());
    assert_eq!(app.doc.selection_context, None);
}

#[test]
fn section_views_open_legacy_joinery_with_a_separate_starting_view_for_shaping() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.main_section = MainSection::Joinery;
    let mut legacy = Document::default();
    let edge = legacy.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    legacy.camera.target = DVec3::new(-2., 3., 6.);
    legacy.camera.distance = 34.;
    legacy.section_selections = serde_json::from_value(serde_json::json!({
        "design": {"selected": [edge], "context": null},
        "joinery": {"selected": [], "context": null}
    })).unwrap();
    let original = legacy.camera.clone();
    app.replace_project(legacy, None, &ctx);
    assert_eq!(app.doc.camera, original);
    app.doc.camera.distance = 0.07;
    app.doc.display.joinery_exploded = true;
    app.switch_main_section(MainSection::Shaping, &ctx);
    assert_eq!(app.doc.camera, original);
    assert!(!app.doc.display.joinery_exploded);
    app.switch_main_section(MainSection::Design, &ctx);
    assert_eq!(app.selected, BTreeSet::from([edge]));
    assert_eq!(app.doc.camera, original);
    app.switch_main_section(MainSection::Joinery, &ctx);
    assert_eq!(app.doc.camera.distance, 0.07);
    assert!(app.doc.display.joinery_exploded);
}

#[test]
fn workspace_selections_restore_except_in_the_project_wide_estimate() {
    let ctx = egui::Context::default();
    let mut doc = Document::default();
    crate::test_ui::add_part(&mut doc.model);
    let sections: Vec<_> = MainSection::NUMBERED.into_iter().chain(MainSection::PLANNING)
        .enumerate().map(|(i, section)| {
            let start = DVec3::Y * i as f64;
            (section, doc.model.add_edge(start, start + DVec3::X).unwrap())
        }).collect();
    let mut app = BenchUpApp::with_document(doc, None, true);
    for &(section, id) in &sections {
        app.switch_main_section(section, &ctx);
        app.selected = BTreeSet::from([id]);
    }
    for &(section, id) in sections.iter().rev() {
        app.switch_main_section(section, &ctx);
        let expected = if section == MainSection::Estimate { BTreeSet::new() } else { BTreeSet::from([id]) };
        assert_eq!(app.selected, expected, "{section:?}");
    }
    app.selected.clear();
    app.doc.model.hidden.insert(sections[1].1);
    app.doc.model.edges.remove(&sections[2].1);
    for section in [MainSection::Joinery, MainSection::Shaping, MainSection::Design] {
        app.switch_main_section(section, &ctx);
        assert!(app.selected.is_empty(), "{section:?}");
    }
    let &(report, id) = sections.iter().find(|(section, _)| *section == MainSection::Drawings).unwrap();
    app.switch_main_section(report, &ctx);
    assert_eq!(app.selected, BTreeSet::from([id]));
    app.replace_project(Document::default(), None, &ctx);
    assert!(app.doc.section_selections.is_empty());
    assert!(app.selected.is_empty());
}

#[test]
fn nested_selection_restores_its_editing_context_and_discards_invalid_contexts() {
    let mut doc = Document::default();
    let edge = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let inner = doc
        .model
        .make_object(&BTreeSet::from([edge]), true, "Inner")
        .unwrap();
    let outer = doc
        .model
        .make_object(&BTreeSet::from([inner]), false, "Outer")
        .unwrap();
    let inner = *doc.model.objects[&outer].entities.first().unwrap();
    let edge = *doc.model.objects[&inner].entities.first().unwrap();
    doc.selection = BTreeSet::from([edge, outer]);
    doc.selection_context = Some(inner);
    let loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    let app = BenchUpApp::with_document(loaded, None, true);
    assert_eq!(app.doc.model.edit_path(), vec![outer, inner]);
    assert_eq!(app.selected, BTreeSet::from([edge]));

    for context in [inner, u64::MAX] {
        let mut invalid = doc.clone();
        invalid.selection_context = Some(context);
        invalid.model.locked.insert(outer);
        let app = BenchUpApp::with_document(invalid, None, true);
        assert_eq!(app.doc.model.edit_context, None);
        assert_eq!(app.selected, BTreeSet::from([outer]));
    }
    doc.model.hidden.insert(outer);
    let app = BenchUpApp::with_document(doc, None, true);
    assert_eq!(app.doc.model.edit_context, None);
    assert!(app.selected.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn autosave_off_preserves_recovery_and_allows_manual_save() {
    const CHILD: &str = "BENCHUP_AUTOSAVE_PREFERENCE_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let directory = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app::project_tests::autosave_off_preserves_recovery_and_allows_manual_save"])
            .env(CHILD, "1")
            .env("BENCHUP_DATA_DIR", directory.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }

    let ctx = egui::Context::default();
    let mut doc = Document::default();
    let edge = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let original_model = doc.model.clone();
    let mut app = BenchUpApp::with_document(doc, None, true);
    app.persist();

    app.general_settings.autosave = false;
    app.selected.insert(edge);
    app.persist_inspector_changes(&ctx, None, false);
    assert!(storage::load().unwrap().unwrap().selection.is_empty());

    app.doc.model.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
    assert!(app.commit_changed_edit("Add edge", original_model.clone(), &ctx));
    assert!(app.project.modified);
    assert_eq!(storage::load().unwrap().unwrap().model, original_model);

    let path = storage::data_dir().unwrap().join("Manual.bup");
    app.project.path = Some(path.clone());
    app.save_project(&ctx, false);
    settle(&mut app, &ctx);
    assert!(!app.project.modified);
    let saved = crate::project_files::decode(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(saved.model, app.doc.model);
    eframe::App::on_exit(&mut app);
    assert_eq!(storage::load().unwrap().unwrap().model, original_model);

    app.general_settings.autosave = true;
    app.persist_inspector_changes(&ctx, None, false);
    let recovered = storage::load().unwrap().unwrap();
    assert_eq!(recovered.model, app.doc.model);
    assert_eq!(recovered.selection, BTreeSet::from([edge]));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn selection_changes_save_immediately_without_model_edits_or_preference_storage() {
    const CHILD: &str = "BENCHUP_SELECTION_AUDIT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let directory = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app::project_tests::selection_changes_save_immediately_without_model_edits_or_preference_storage", "--nocapture"])
            .env(CHILD, "1")
            .env("BENCHUP_DATA_DIR", directory.path())
            .output().unwrap();
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }

    let ctx = egui::Context::default();
    let mut doc = Document::default();
    let a = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let b = doc.model.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
    let c = doc.model.add_edge(DVec3::Z, DVec3::Z + DVec3::X).unwrap();
    let group = doc
        .model
        .make_object(&BTreeSet::from([c]), false, "Group")
        .unwrap();
    let child = *doc.model.objects[&group].entities.first().unwrap();
    let mut app = BenchUpApp::with_document(doc, None, true);
    app.project.modified = false;
    let model = app.doc.model.clone();
    for selection in [
        BTreeSet::from([a]),
        BTreeSet::from([b]),
        BTreeSet::from([a, b]),
        BTreeSet::new(),
    ] {
        app.selected = selection.clone();
        app.persist_inspector_changes(&ctx, None, false);
        assert!(app.save_error.is_none());
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        assert_eq!(app.doc.model, model);
        let saved = storage::load().unwrap().unwrap();
        assert_eq!(saved.selection, selection);
        let restarted = BenchUpApp::with_document(saved, None, true);
        assert_eq!(restarted.selected, selection);
    }

    // An unchanged frame must not rewrite the document.
    let file = storage::data_dir().unwrap().join("model.json");
    let contents = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    app.persist_inspector_changes(&ctx, None, false);
    assert!(!file.exists());
    std::fs::write(&file, contents).unwrap();

    // Both entering an empty editing scope and selecting within it are durable.
    app.enter_object(group, &ctx);
    app.persist_inspector_changes(&ctx, None, false);
    let saved = storage::load().unwrap().unwrap();
    assert_eq!(saved.selection_context, Some(group));
    assert!(saved.selection.is_empty());
    app.selected.insert(child);
    app.persist_inspector_changes(&ctx, None, false);
    let restarted = BenchUpApp::with_document(storage::load().unwrap().unwrap(), None, true);
    assert_eq!(restarted.doc.model.edit_context, Some(group));
    assert_eq!(restarted.selected, BTreeSet::from([child]));
    app.switch_main_section(MainSection::Shaping, &ctx);
    assert!(app.selected.is_empty());
    assert_eq!(app.doc.model.edit_context, None);
    app.selected.insert(b);
    app.persist_inspector_changes(&ctx, None, false);
    // A later camera or display-only change must update the recovery overlay
    // even when both the selection and the model are unchanged.
    app.doc.camera.target = DVec3::new(1., 2., 3.);
    app.doc.camera.distance = 3.25;
    app.doc.display.x_ray = true;
    app.doc.orbit_focus = Some(DVec3::Y);
    app.orbit_origin = sidebar::OrbitOrigin::Focused;
    let shaping = SectionView::capture(&app.doc, app.orbit_origin);
    app.persist_inspector_changes(&ctx, None, false);
    let saved = storage::load().unwrap().unwrap();
    assert_eq!(saved.selection, BTreeSet::from([b]));
    let mut restored = BenchUpApp::with_document(saved, None, true);
    restored.restore_initial_section_selection();
    assert_eq!(restored.selected, BTreeSet::from([child]));
    assert_eq!(restored.doc.model.edit_context, Some(group));
    restored.switch_main_section(MainSection::Shaping, &ctx);
    assert_eq!(SectionView::capture(&restored.doc, restored.orbit_origin), shaping);
    assert_eq!(restored.selected, BTreeSet::from([b]));
    assert_eq!(restored.doc.model.edit_context, None);
    app.switch_main_section(MainSection::Design, &ctx);
    assert_eq!(app.selected, BTreeSet::from([child]));
    assert_eq!(app.doc.model.edit_context, Some(group));
    app.close_edit_context(&ctx);
    app.persist_inspector_changes(&ctx, None, false);
    assert_eq!(storage::load().unwrap().unwrap().selection_context, None);
    assert!(!app.project.modified);

    app.selected.insert(a);
    eframe::App::on_exit(&mut app);
    assert_eq!(
        storage::load().unwrap().unwrap().selection,
        BTreeSet::from([a])
    );
}

#[test]
fn new_project_clears_geometry_history_and_previous_file() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let before = app.doc.model.clone();
    let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.doc.history.record("Line", before, &app.doc.model);
    app.selected.insert(edge);
    app.project.path = Some("old.bup".into());
    app.doc.snap_to_axes = false;
    app.doc.camera.yaw += 1.;
    app.doc.camera.pitch -= 0.4;
    app.doc.camera.target = DVec3::splat(100.);
    app.doc.camera.distance = 200.;
    app.line_start = Some(DVec3::X);
    app.new_model(&ctx);
    assert_eq!(app.doc.model, Model::default());
    let camera = &app.doc.camera;
    let expected = Camera {
        distance: 1.5 / (Camera::FOV * 0.5).tan(),
        ..Camera::default()
    };
    assert_eq!(camera, &expected);
    assert_eq!(app.doc.name, Document::default().name);
    assert!(!app.doc.snap_to_axes);
    assert!(app.selected.is_empty());
    assert!(app.doc.history.undo_label().is_none());
    assert!(app.project.path.is_none());
    assert!(!app.project.modified);
    assert!(app.line_start.is_none());
}

#[test]
fn opening_a_saved_project_restores_undo_and_redo_in_the_app() {
    let ctx = egui::Context::default();
    let mut doc = Document::default();
    for (y, label) in [(0., "First line"), (2., "Second line")] {
        let before = doc.model.clone();
        doc.model.add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X).unwrap();
        doc.history.record(label, before, &doc.model);
    }
    assert!(doc.history.undo(&mut doc.model));
    let json = serde_json::to_string(&doc).unwrap();
    let compressed = crate::project_files::encode(&json).unwrap();
    for bytes in [json.as_bytes(), compressed.as_slice()] {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.replace_project(crate::project_files::decode(bytes).unwrap(), None, &ctx);
        assert_eq!(app.doc.history.undo_label(), Some("First line"));
        assert_eq!(app.doc.history.redo_label(), Some("Second line"));
        app.undo(&ctx, false);
        assert!(app.doc.model.edges.is_empty());
        app.undo(&ctx, true);
        app.undo(&ctx, true);
        assert_eq!(app.doc.model.edges.len(), 2);
    }
}

#[test]
fn opening_project_replaces_state_and_resets_history() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let before = app.doc.model.clone();
    let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.doc.history.record("Line", before, &app.doc.model);
    app.selected.insert(edge);
    app.set_tool(Tool::Line);
    app.line_start = Some(DVec3::ZERO);
    let mut doc = Document {
        name: "Opened project".into(),
        snap_to_geometry: false,
        ..Default::default()
    };
    doc.model.add_edge(DVec3::ZERO, DVec3::Y * 5.).unwrap();
    let model = doc.model.clone();
    let path = std::path::PathBuf::from("opened.bup");
    deliver(
        &mut app,
        Ok(Outcome::Opened(Box::new(doc), Some(path.clone()), None)),
        &ctx,
    );
    assert_eq!(app.doc.model, model);
    assert_eq!(app.doc.name, "opened");
    assert!(app.doc.snap_to_geometry);
    assert!(app.snap_to_edge);
    assert!(app.snap_to_face);
    assert!(app.snap_to_face_center);
    assert_eq!(app.project.path, Some(path));
    assert!(!app.project.modified);
    assert!(app.doc.history.undo_label().is_none());
    assert!(app.selected.is_empty());
    assert!(app.line_start.is_none());
    assert_eq!(app.tool, Tool::Select);
}

#[test]
fn opening_legacy_projects_and_creating_projects_preserve_geometry_target_preferences() {
    let ctx = egui::Context::default();
    for (edges, faces, centers) in [
        (false, true, false),
        (false, false, true),
        (false, false, false),
    ] {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.snap_to_edge = edges;
        app.snap_to_face = faces;
        app.snap_to_face_center = centers;
        app.sync_geometry_snapping();
        for legacy_geometry in [false, true] {
            let doc = Document {
                snap_to_geometry: legacy_geometry,
                ..Default::default()
            };
            app.replace_project(doc, None, &ctx);
            assert_eq!(app.doc.snap_to_geometry, edges || faces || centers);
            app.new_model(&ctx);
            assert_eq!(app.doc.snap_to_geometry, edges || faces || centers);
            assert_eq!(app.snap_to_edge, edges);
            assert_eq!(app.snap_to_face, faces);
            assert_eq!(app.snap_to_face_center, centers);
            assert!(!app.project.modified);
        }
    }
}

#[test]
fn failed_or_cancelled_file_operations_keep_current_work_and_cancel_queued_new() {
    for result in [Ok(Outcome::Cancelled), Err("Invalid project".into())] {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        app.changed(&ctx);
        let model = app.doc.model.clone();
        app.project.path = Some("original.bup".into());
        app.project.after_save = Some(projects::Action::New);
        deliver(&mut app, result, &ctx);
        assert_eq!(app.doc.model, model);
        assert_eq!(
            app.project.path.as_deref(),
            Some(std::path::Path::new("original.bup"))
        );
        assert!(app.project.modified);
        assert!(app.project.after_save.is_none());
        assert!(app.project.recent.is_empty());
        assert!(app.project.pending.is_none());
    }
}

#[test]
fn successful_save_continues_new_only_when_all_current_changes_were_saved() {
    for edited_during_save in [false, true] {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        app.project.snapshot = Some(serde_json::to_string(&app.doc).unwrap());
        app.project.after_save = Some(projects::Action::New);
        if edited_during_save {
            app.doc
                .model
                .add_edge(DVec3::Y, DVec3::Y + DVec3::X)
                .unwrap();
        }
        deliver(
            &mut app,
            Ok(Outcome::Saved(Some("saved.bup".into()), None)),
            &ctx,
        );
        assert_eq!(app.doc.model.edges.is_empty(), !edited_during_save);
        assert_eq!(app.project.modified, edited_during_save);
        assert!(app.project.after_save.is_none());
    }
}

#[test]
fn save_as_updates_the_name_without_marking_the_project_modified() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.project.path = Some("original.bup".into());
    app.project.snapshot = Some(serde_json::to_string(&app.doc).unwrap());
    deliver(
        &mut app,
        Ok(Outcome::Saved(Some("New house.bup".into()), None)),
        &ctx,
    );
    assert_eq!(app.doc.name, "New house");
    assert_eq!(app.project.recent[0].name, "New house");
    assert_eq!(app.project.path, Some("New house.bup".into()));
    assert!(!app.project.modified);
    assert!(app.dirty_since.is_some());
}

#[test]
fn new_shortcut_prompts_for_unsaved_changes_and_escape_cancels() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.changed(&ctx);
    let model = app.doc.model.clone();
    for (key, modifiers) in [
        (Key::N, egui::Modifiers::COMMAND),
        (Key::Escape, egui::Modifiers::NONE),
    ] {
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_test_ui(input, |_ui| {
            app.keyboard(&ctx);
            app.project_dialogs(&ctx);
        });
        output.textures_delta.clear();
        if key == Key::N {
            assert!(app.project.confirm.is_some());
        }
    }
    assert!(app.project.confirm.is_none());
    assert_eq!(app.doc.model, model);
    assert!(app.project.modified);
}

#[test]
fn importing_adds_geometry_in_one_undo_step_and_keeps_project_destination() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let before = app.doc.model.clone();
    let name = app.doc.name.clone();
    app.project.path = Some("original.bup".into());
    let mut imported = Model::default();
    imported.add_edge(DVec3::Y, DVec3::Y * 2.).unwrap();
    let result = crate::project_files::prepare_import(app.doc.model.clone(), &imported, false);
    deliver(&mut app, result, &ctx);
    assert_eq!(app.doc.model.edges.len(), 2);
    assert!(app.doc.model.edges.contains_key(&edge));
    assert_eq!(app.doc.name, name);
    assert_eq!(app.project.path, Some("original.bup".into()));
    assert!(app.project.modified);
    assert_eq!(app.doc.history.undo_label(), Some("Import SketchUp"));
    assert!(!app.selected.is_empty());
    let after = app.doc.model.clone();
    app.undo(&ctx, false);
    assert_eq!(app.doc.model, before);
    app.undo(&ctx, true);
    assert_eq!(app.doc.model, after);
}

#[test]
fn exporting_does_not_mark_saved_or_change_the_project_destination() {
    for modified in [false, true] {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.project.path = Some("original.bup".into());
        app.project.modified = modified;
        deliver(&mut app, Ok(Outcome::Exported), &ctx);
        assert_eq!(app.project.path, Some("original.bup".into()));
        assert_eq!(app.project.modified, modified);
    }
}

#[test]
fn invalid_import_keeps_current_geometry_selection_and_history() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.selected.insert(edge);
    let before = app.doc.model.clone();
    let mut invalid = Model::default();
    invalid.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    invalid.vertices.clear();
    let result = crate::project_files::prepare_import(app.doc.model.clone(), &invalid, false);
    deliver(&mut app, result, &ctx);
    assert_eq!(app.doc.model, before);
    assert!(app.selected.contains(&edge));
    assert!(app.doc.history.undo_label().is_none());
    assert!(app.project.error.is_some());
}

#[test]
fn cutting_plan_section_defaults_to_selection_and_keeps_project_actions_available() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    crate::test_ui::add_part(&mut app.doc.model);
    assert!(app.project.cutting_plan_layout.allow_rotation);
    app.prepare_cut_report(CutReport::CuttingPlan, &ctx);
    assert_eq!(app.main_section, MainSection::CutList);
    assert!(!app.project.blocked());
    assert!(!app.cut_report_selection());
    let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.selected.insert(edge);
    assert!(app.cut_report_selection());
}

#[test]
fn cutting_plan_remembers_scope_and_falls_back_when_no_parts_are_selected() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    crate::test_ui::add_part(&mut app.doc.model);
    app.project.cutting_plan_selection_preference = Some(true);
    app.prepare_cut_report(CutReport::CuttingPlan, &ctx);
    assert!(!app.cut_report_selection());
    assert_eq!(app.project.cutting_plan_selection_preference, Some(true));
    let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.selected.insert(edge);
    app.prepare_cut_report(CutReport::CuttingPlan, &ctx);
    assert!(app.cut_report_selection());
    app.project.cutting_plan_selection_preference = Some(false);
    app.prepare_cut_report(CutReport::CuttingPlan, &ctx);
    assert!(!app.cut_report_selection());
    app.new_model(&ctx);
    assert_eq!(app.project.cutting_plan_selection_preference, Some(false));
}

#[test]
fn cutting_plan_export_failure_preserves_project_selection_and_history() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    app.selected.insert(edge);
    app.project.path = Some("original.bup".into());
    app.project.modified = true;
    let before = app.doc.model.clone();
    app.queue_pdf_export(&ctx, pdf_export::Kind::CutReport(CutReport::CuttingPlan, true));
    for _ in 0..100 {
        app.poll_project(&ctx);
        if app.project.pending.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.project.error.as_deref().is_some_and(|error| {
        error.contains("No visible three-dimensional parts with assigned stock materials")
    }));
    assert_eq!(app.doc.model, before);
    assert_eq!(app.selected, BTreeSet::from([edge]));
    assert_eq!(app.project.path, Some("original.bup".into()));
    assert!(app.project.modified);
    assert!(app.doc.history.undo_label().is_none());
}

#[test]
fn exchange_formats_use_atomic_import_and_undo_redo() {
    for (extension, bytes) in [
        (
            "stl",
            include_bytes!("../../benchup-io/tests/fixtures/triangle-mm.stl").as_slice(),
        ),
        ("obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".as_slice()),
        (
            "dxf",
            include_bytes!("../../benchup-io/tests/fixtures/profile-mm.dxf").as_slice(),
        ),
    ] {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.project.import_format = extension.into();
        app.project.path = Some("existing.bup".into());
        let before = app.doc.model.clone();
        let imported = crate::mesh_exchange::import(bytes, extension, "Part").unwrap();
        let result = crate::project_files::prepare_import(before.clone(), &imported, false);
        deliver(&mut app, result, &ctx);
        let after = app.doc.model.clone();
        assert!(!app.selected.is_empty());
        assert_eq!(app.doc.history.undo_label(), Some("Import geometry"));
        assert_eq!(app.project.path, Some("existing.bup".into()));
        app.undo(&ctx, false);
        assert_eq!(app.doc.model, before);
        app.undo(&ctx, true);
        assert_eq!(app.doc.model, after);
        let selection = app.selected.clone();
        deliver(
            &mut app,
            crate::mesh_exchange::import(b"bad", extension, "Bad")
                .and_then(|m| crate::project_files::prepare_import(after.clone(), &m, false)),
            &ctx,
        );
        assert_eq!(app.doc.model, after);
        assert_eq!(app.selected, selection);
    }
}

#[test]
fn recent_project_uses_unsaved_changes_protection() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.project.path = Some("example.bup".into());
    app.remember_recent_project(None);
    app.project.modified = true;
    app.request_project(projects::Action::Recent(0), &ctx);
    assert!(matches!(app.project.confirm, Some(projects::Action::Recent(0))));
    assert!(app.project.pending.is_none());
}

#[test]
fn tools_pdf_loading_precedes_validation_and_blocks_duplicate_requests() {
    let ctx = egui::Context::default();
    for report in [CutReport::CuttingPlan, CutReport::WorkshopLabels] {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let before = app.doc.clone();
        app.queue_pdf_export(&ctx, pdf_export::Kind::CutReport(report, false));
        assert!(app.project.blocked());
        assert!(app.project.error.is_none(), "validation must happen after entering loading state");
        app.export_time_estimates(&ctx);
        app.queue_pdf_export(&ctx, pdf_export::Kind::CutReport(report, false));
        assert!(matches!(app.project.operation, projects::Operation::CutReport(value) if value == report));
        let result = app.project.pending.as_ref().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(result.is_err(), "empty projects produce a report warning");
        deliver(&mut app, result, &ctx);
        assert!(app.project.pending.is_none());
        assert!(app.project.error.is_some());
        assert_eq!(app.doc, before);
    }
}
