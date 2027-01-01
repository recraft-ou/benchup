use super::*;

fn render(app: &mut BenchUpApp, ctx: &egui::Context, rect: Rect) {
    let _ = ctx.run_test_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200., 900.))),
            ..Default::default()
        },
        |ui| app.paint_scene(ui, rect),
    );
}

#[test]
fn source_picking_and_preview_markers_do_not_invalidate_render_or_shadow_geometry() {
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let first = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let second = ui_solid_box(&mut app.doc.model, DVec3::new(0.25, 0., 0.), DVec3::new(0.55, 0.1, 0.04));
    app.doc.model.add_connection(benchup_core::connections::Connection {
        members: [first, second], entry_face: None,
        operation: benchup_core::connections::ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1064., 748.));
    app.switch_main_section(MainSection::Joinery, &ctx);
    app.doc.display.shadows = true;
    app.doc.display.wood_joinery = true;
    render(&mut app, &ctx, rect);
    let revision = app.render_face_cache.revision();
    let shadow_builds = app.shadow_cache.builds;
    for i in 0..4 {
        app.prepare_picking();
        app.doc.camera.yaw += 0.01;
        render(&mut app, &ctx, rect);
        assert_eq!(app.render_face_cache.revision(), revision);
        assert_eq!(app.shadow_cache.builds, shadow_builds, "hover/orbit must reuse shadows");
        // A preview replaces topology before the next paint. Marker queries
        // must keep their hierarchy paired with its matching face snapshot.
        if i == 3 {
            let mut preview = app.doc.model.clone();
            let member = preview.connections.values().next().unwrap().members[0];
            preview.move_selection(&BTreeSet::from([member]), DVec3::X * 2.).unwrap();
            app.joinery_geometry.update(&preview);
            let _ = ctx.run_test_ui(egui::RawInput {
                events: vec![egui::Event::PointerMoved(rect.center())],
                ..Default::default()
            }, |ui| { app.joint_marker_under_pointer(ui.ctx(), rect); });
        }
    }
}

#[test]
fn joint_guide_cache_tracks_section_selection_and_visibility_without_changing_preferences() {
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    let first = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let second = ui_solid_box(&mut app.doc.model, DVec3::new(0.25, 0., 0.), DVec3::new(0.55, 0.1, 0.04));
    app.doc.model.add_connection(benchup_core::connections::Connection {
        members: [first, second], entry_face: None,
        operation: benchup_core::connections::ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    app.doc.display.wood_joinery = true;
    for section in [MainSection::Design, MainSection::Joinery, MainSection::Shaping, MainSection::Joinery] {
        app.switch_main_section(section, &ctx);
        for selection in [BTreeSet::new(), BTreeSet::from([first]), BTreeSet::from([first, second]), BTreeSet::new()] {
            app.selected = selection;
            app.connection_sidebar_selection(&ctx);
            render(&mut app, &ctx, rect);
            assert_eq!(app.scene_cache.key.as_ref().unwrap().display.wood_joinery,
                matches!(section, MainSection::Joinery | MainSection::Shaping) && app.selected.is_empty());
            assert!(app.doc.display.wood_joinery);
        }
    }
    app.switch_main_section(MainSection::Shaping, &ctx);
    app.doc.display.joinery_exploded = true;
    render(&mut app, &ctx, rect);
    let display = &app.scene_cache.key.as_ref().unwrap().display;
    assert!(display.wood_joinery);
    assert!(!display.joinery_exploded);
    assert!(app.doc.display.joinery_exploded);

    app.doc.display.wood_joinery = false;
    render(&mut app, &ctx, rect);
    assert!(!app.scene_cache.key.as_ref().unwrap().display.wood_joinery);
}

#[test]
fn joint_indicators_keep_large_shaping_scenes_resident_when_selection_changes() {
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(1024);
    let first = ui_solid_box(&mut doc.model, DVec3::Z, DVec3::new(0.3, 0.1, 1.04));
    let second = ui_solid_box(&mut doc.model, DVec3::new(0.25, 0., 1.), DVec3::new(0.55, 0.1, 1.04));
    doc.model.add_connection(benchup_core::connections::Connection {
        members: [first, second], entry_face: None,
        operation: benchup_core::connections::ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    doc.display.wood_joinery = true;
    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    app.switch_main_section(MainSection::Shaping, &ctx);
    for selection in [BTreeSet::new(), BTreeSet::from([first]), BTreeSet::new()] {
        app.selected = selection;
        app.doc.camera.yaw += 0.1;
        render(&mut app, &ctx, rect);
        assert_eq!(app.scene_cache.resident_builds(), 1);
        assert_eq!(app.scene_cache.mesh_builds, 0);
    }
}

#[test]
fn shaping_keeps_joint_cuts_when_editing_a_routed_board() {
    use benchup_core::{connections::{Connection, ConnectionOperation}, router::Settings};

    let mut doc = Document::default();
    let board = ui_solid_box(&mut doc.model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let mate = ui_solid_box(&mut doc.model, DVec3::new(0.25, 0., 0.), DVec3::new(0.55, 0.1, 0.04));
    doc.model.add_connection(Connection {
        members: [board, mate],
        entry_face: None,
        operation: ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    let route = doc.model.objects[&board].entities.iter()
        .filter_map(|id| doc.model.edges.get(id))
        .find(|edge| {
            let (a, b) = doc.model.points(edge);
            [a, b].iter().all(|p| p.x.abs() < 1e-9 && (p.z - 0.04).abs() < 1e-9)
        }).unwrap().id;
    doc.model.routes.insert(route, Settings::default());
    let saved = doc.model.clone();
    let joined = saved.evaluate_joinery();
    assert!(joined.errors.is_empty(), "{:?}", joined.errors);
    let mut routed_stock = saved.clone();
    routed_stock.connections.clear();
    let routed_stock = routed_stock.evaluate_joinery();
    let joined_volume = joined.model.solid_volume(board).unwrap();
    let routed_volume = routed_stock.model.solid_volume(board).unwrap();
    assert!(joined_volume < routed_volume - 1e-9);

    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    app.viewport = rect;
    let mut last_revision = 0;
    for (stage, expected_volume) in [
        (MainSection::Design, routed_volume),
        (MainSection::Shaping, joined_volume),
        (MainSection::Design, routed_volume),
        (MainSection::Shaping, joined_volume),
    ] {
        app.switch_main_section(stage, &ctx);
        if stage == MainSection::Shaping {
            app.apply_shaping_menu_action(BTreeSet::from([route]), router::ShapingMenuAction::Edit, &ctx);
            assert_eq!(app.shaping_feature().map(|(edge, _)| edge), Some(route));
        } else {
            app.navigate_context(Some(board), &ctx);
        }
        assert_eq!(app.doc.model.edit_context, Some(board));
        render(&mut app, &ctx, rect);
        let rendered = app.render_model.shared();
        assert!(app.render_model.revision() > last_revision);
        last_revision = app.render_model.revision();
        let part = rendered.copy_entities(&BTreeSet::from([board]));
        assert!((part.solid_volume(board).unwrap() - expected_volume).abs() < 1e-9);
        assert!(rendered.routing_appearance.edge_controls.contains_key(&route));

        app.zoom_camera_at(0., rect.center());
        let picked = &app.joinery_geometry.result.as_ref().unwrap().model;
        assert_eq!(picked, rendered.as_ref());
        assert_eq!(app.doc.model.connections, saved.connections);
        assert_eq!(app.doc.model.faces, saved.faces);
    }
}

#[test]
fn unchanged_views_skip_mesh_builds_and_appearance_changes_invalidate_them() {
    let ctx = egui::Context::default();
    ctx.set_theme(egui::Theme::Light);
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let object = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::splat(2.));
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    render(&mut app, &ctx, rect);
    render(&mut app, &ctx, rect);
    // Moving a pane changes its scissor/viewport, not the normalized mesh.
    render(&mut app, &ctx, rect.translate(egui::vec2(10., 20.)));
    assert_eq!(app.scene_cache.mesh_builds, 1);

    app.doc.display.ground_shadow = false;
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.mesh_builds, 1);

    let changes: &[fn(&mut BenchUpApp)] = &[
        |app| app.hover = Some(*app.doc.model.objects.keys().next().unwrap()),
        |app| {
            app.selected
                .insert(*app.doc.model.objects.keys().next().unwrap());
        },
        |app| {
            app.outliner_hover
                .insert(*app.doc.model.faces.keys().next().unwrap());
        },
        |app| app.doc.camera.yaw += 0.2,
        |app| app.doc.display.x_ray = !app.doc.display.x_ray,
        |app| {
            app.doc
                .model
                .vertices
                .values_mut()
                .next()
                .unwrap()
                .position
                .x += 0.1
        },
        |app| app.doc.model.faces.clear(),
    ];
    for change in changes {
        let previous = app.scene_cache.mesh_builds;
        change(&mut app);
        render(&mut app, &ctx, rect);
        render(&mut app, &ctx, rect);
        assert_eq!(app.scene_cache.mesh_builds, previous + 1);
    }
    assert!(app.selected.contains(&object));
    let previous = app.scene_cache.mesh_builds;
    ctx.set_theme(egui::Theme::Dark);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.mesh_builds, previous + 1);
    render(&mut app, &ctx, rect.shrink(10.));
    assert_eq!(app.scene_cache.mesh_builds, previous + 2);
    ctx.set_pixels_per_point(1.5);
    render(&mut app, &ctx, rect.shrink(10.));
    assert_eq!(app.scene_cache.mesh_builds, previous + 3);
    // The retained mesh includes the grid, even with a custom background.
    app.doc.display.background = [97, 111, 105];
    render(&mut app, &ctx, rect.shrink(10.));
    let previous = app.scene_cache.mesh_builds - 3;
    crate::theme::set_color_themes(&ctx, ColorThemes::both(ColorTheme::Workshop));
    render(&mut app, &ctx, rect.shrink(10.));
    assert_eq!(app.scene_cache.mesh_builds, previous + 4);
    let previous = previous + 1;

    // A different project can reuse entity IDs while changing the geometry.
    app.doc.model = Model::default();
    let replacement = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::splat(3.));
    assert_eq!(replacement, object);
    render(&mut app, &ctx, rect.shrink(10.));
    assert_eq!(app.scene_cache.mesh_builds, previous + 4);
}

#[test]
fn closing_part_editing_replays_the_unhighlighted_parent_view() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let part = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::splat(2.));
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    render(&mut app, &ctx, rect);
    let projection = app.scene_cache.image_projection();

    // Double-clicking the part paints a highlighted parent frame first.
    app.selected.insert(part);
    app.hover = Some(part);
    render(&mut app, &ctx, rect);
    app.enter_object(part, &ctx);
    assert_eq!(app.doc.model.edit_context, Some(part));
    render(&mut app, &ctx, rect);
    let builds = app.scene_cache.mesh_builds;

    app.close_edit_context(&ctx);
    render(&mut app, &ctx, rect);
    let key = app.scene_cache.key.as_ref().unwrap();
    assert_eq!(key.edit_context, None);
    assert!(key.selected.is_empty() && key.hover.is_none());
    assert_eq!(app.scene_cache.image_projection(), projection);
    assert_eq!(app.scene_cache.mesh_builds, builds);

    app.enter_object(part, &ctx);
    render(&mut app, &ctx, rect);
    app.doc.model.vertices.values_mut().next().unwrap().position.x += 0.1;
    app.changed(&ctx);
    let builds = app.scene_cache.mesh_builds;
    app.close_edit_context(&ctx);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.mesh_builds, builds + 1);
}

#[test]
fn transient_previews_bypass_reuse_and_return_to_the_static_path_after_cancel() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::splat(2.));
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    render(&mut app, &ctx, rect);
    app.line_start = Some(DVec3::ZERO);
    render(&mut app, &ctx, rect);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.mesh_builds, 3);
    assert!(app.scene_cache.key.is_none());
    app.line_start = None;
    render(&mut app, &ctx, rect);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.mesh_builds, 4);
}

#[test]
fn joinery_and_annotations_remain_retained_while_the_outliner_is_open() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let members = [
        ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04)),
        ui_solid_box(&mut app.doc.model, DVec3::new(0.2, 0., 0.), DVec3::new(0.5, 0.1, 0.04)),
    ];
    app.selected = BTreeSet::from(members);
    app.doc.model.add_connection(benchup_core::connections::Connection {
        members, entry_face: None,
        operation: benchup_core::connections::ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    app.doc.display.wood_joinery = true;
    app.doc.model.add_dimension(DVec3::ZERO, DVec3::X, DVec3::Y).unwrap();
    let text = app.doc.model.add_text(DVec3::ZERO, DVec3::Y, "Board").unwrap();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    let render_with_outliner = |app: &mut BenchUpApp| {
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            app.outliner_contents(ui, false);
            app.paint_scene(ui, rect);
        });
    };
    render_with_outliner(&mut app);
    // Allow an initial font-atlas resize to settle before checking retention.
    render_with_outliner(&mut app);
    let builds = app.scene_cache.mesh_builds;
    for _ in 0..4 { render_with_outliner(&mut app); }
    assert_eq!(app.scene_cache.mesh_builds, builds);
    app.doc.model.texts.get_mut(&text).unwrap().text = "Changed".into();
    render_with_outliner(&mut app);
    assert_eq!(app.scene_cache.mesh_builds, builds + 1);
}

#[test]
fn inspector_and_viewports_share_source_validation_and_same_frame_edits_invalidate_it() {
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.doc.model.add_edge(DVec3::ZERO,DVec3::X).unwrap();
    let ctx = egui::Context::default();
    let mut revision = 0;
    let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
        revision = app.document_revision(ui.ctx());
        app.doc.camera.yaw += 0.1;
        app.camera_changed(ui.ctx());
        assert_eq!(app.document_revision(ui.ctx()),revision);
        app.doc.model.vertices.values_mut().next().unwrap().position.z += 0.1;
        app.changed(ui.ctx());
        let changed = app.document_revision(ui.ctx());
        assert!(changed > revision);
        revision = changed;
    });
    // Direct collection edits between frames still trigger validation.
    app.doc.model.vertices.values_mut().next().unwrap().position.y += 0.1;
    let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
        assert!(app.document_revision(ui.ctx()) > revision);
    });
}

#[test]
fn removing_the_last_connection_discards_its_render_guides_and_warnings() {
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let first = ui_solid_box(&mut app.doc.model,DVec3::ZERO,DVec3::new(0.3,0.1,0.04));
    let second = ui_solid_box(&mut app.doc.model,DVec3::new(0.25,0.,0.),DVec3::new(0.55,0.1,0.04));
    app.doc.model.add_connection(benchup_core::connections::Connection {
        members:[first,second],entry_face:None,
        operation:benchup_core::connections::ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO,egui::vec2(800.,600.));
    render(&mut app,&ctx,rect);
    assert!(app.joinery_geometry.result.is_some());
    app.doc.model.connections.clear();
    app.changed(&ctx);
    render(&mut app,&ctx,rect);
    assert!(app.joinery_geometry.result.is_none());
}

#[test]
fn drawing_previews_keep_the_resident_scene_and_refresh_after_commit() {
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(1024);
    doc.camera.fit(doc.model.bounds(), DVec2::new(800., 600.));
    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    app.set_tool(Tool::Line);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
    app.line_start = Some(DVec3::ZERO);
    for point in [DVec3::X, DVec3::Y, DVec3::Z] {
        app.snap = Some(Snap {
            point,
            kind: Inference::Plane,
        });
        render(&mut app, &ctx, rect);
        assert_eq!(app.scene_cache.resident_builds(), 1);
    }
    app.doc
        .model
        .add_edge(DVec3::new(-3., -2., 0.), DVec3::new(-2., -2., 0.))
        .unwrap();
    app.changed(&ctx);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
}

#[test]
fn printer_volume_toggles_and_resizes_keep_large_scene_geometry_resident() {
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(1024);
    doc.camera.fit(doc.model.bounds(), DVec2::new(800., 600.));
    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
    for (visible, size) in [(true, [0.256; 3]), (true, [1.; 3]), (false, [1.; 3])] {
        app.general_settings.volume.visible = visible;
        app.general_settings.volume.entries[0].size_m = size;
        render(&mut app, &ctx, rect);
        app.doc.camera.yaw += 0.1;
        render(&mut app, &ctx, rect);
        app.selected = app.doc.model.faces.keys().take(1).copied().collect();
        render(&mut app, &ctx, rect);
        assert_eq!(app.scene_cache.resident_builds(), 1, "the reference must not rebuild world geometry");
        assert_eq!(app.scene_cache.mesh_builds, 0, "the reference must not send the large model through CPU projection");
    }
}

#[test]
fn tape_preview_and_saved_guides_keep_the_resident_scene() {
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(1024);
    doc.camera.fit(doc.model.bounds(), DVec2::new(800., 600.));
    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    app.set_tool(Tool::TapeMeasure);
    app.measurement = Some(measurement_tools::Measurement {
        points: vec![DVec3::ZERO],
        normal: DVec3::Z,
        ..Default::default()
    });
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
    for point in [DVec3::X, DVec3::Y, DVec3::new(0.3, 0.4, 0.)] {
        app.snap = Some(Snap {
            point,
            kind: Inference::Plane,
        });
        render(&mut app, &ctx, rect);
        assert_eq!(app.scene_cache.resident_builds(), 1);
    }
    assert_eq!(
        app.measurement_value().unwrap(),
        app.doc.display.units.format_length(0.5)
    );
    app.doc.model.add_guide(DVec3::X, Some(DVec3::Y)).unwrap();
    app.changed(&ctx);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
    app.snap = Some(Snap {
        point: DVec3::X,
        kind: Inference::OnGuide,
    });
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
}

#[test]
fn linear_dimension_labels_follow_the_camera_without_rebuilding_edge_dense_scenes() {
    fn label(shapes: &[egui::Shape], text: &str) -> Option<Pos2> {
        shapes.iter().find_map(|shape| match shape {
            egui::Shape::Text(t) if t.galley.job.text == text => Some(t.pos),
            egui::Shape::Vec(v) => label(v, text),
            _ => None,
        })
    }
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(700);
    doc.display.hidden_geometry = true;
    doc.display.hidden_objects = true;
    let id = doc.model.add_dimension(DVec3::Z, DVec3::new(20., 0., 1.), -DVec3::Y).unwrap();
    let text = doc.display.units.format_length(20.);
    doc.camera.fit(doc.model.bounds(), DVec2::new(800., 600.));
    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    let paint = |app: &mut BenchUpApp| {
        let output = ctx.run_test_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() },
            |ui| app.paint_scene(ui, rect));
        output.shapes.iter().find_map(|s| label(std::slice::from_ref(&s.shape), &text))
    };
    let initial = paint(&mut app).unwrap();
    app.doc.camera.yaw += 0.2;
    app.selected.insert(id);
    assert_ne!(paint(&mut app).unwrap(), initial);
    assert_eq!(app.scene_cache.resident_builds(), 1);
    assert_eq!(app.scene_cache.mesh_builds, 0);
    app.doc.display.dimensions = false;
    assert_eq!(paint(&mut app), None);
}

#[test]
fn unused_grain_overlay_keeps_gpu_geometry_without_changing_the_preference() {
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(1024);
    doc.display.grain_direction = true;
    doc.camera.fit(doc.model.bounds(), DVec2::new(800., 600.));
    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    render(&mut app, &ctx, rect);
    app.doc.camera.yaw += 0.1;
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
    assert_eq!(app.scene_cache.mesh_builds, 0);
    assert!(app.doc.display.grain_direction);
    assert!(
        !display_scene::effective_display(&app.doc.display, &app.doc.model, true).grain_direction
    );
    let group = app
        .doc
        .model
        .make_object(&app.doc.model.selectable_entities(), false, "Grained part")
        .unwrap();
    app.doc
        .model
        .set_grain_direction(group, Some(DVec3::X))
        .unwrap();
    assert!(
        display_scene::effective_display(&app.doc.display, &app.doc.model, true).grain_direction
    );
    assert!(app.doc.display.grain_direction);
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.mesh_builds, 1);

    app.doc.model.set_grain_direction(group, None).unwrap();
    assert!(
        !display_scene::effective_display(&app.doc.display, &app.doc.model, true).grain_direction
    );
    assert!(app.doc.display.grain_direction);
}

#[test]
fn eraser_hover_stroke_delete_and_undo_keep_resident_geometry_inside_a_group() {
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(1024);
    let group = doc
        .model
        .make_object(&doc.model.selectable_entities(), false, "Assembly")
        .unwrap();
    doc.camera.fit(doc.model.bounds(), DVec2::new(800., 600.));
    doc.selection_context = Some(group);
    let mut app = BenchUpApp::with_document(doc, None, true);
    app.set_tool(Tool::Erase);
    let edge = *app.doc.model.edges.keys().next().unwrap();
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    render(&mut app, &ctx, rect);
    app.hover = Some(edge);
    render(&mut app, &ctx, rect);
    app.gesture = Some(Gesture {
        button: egui::PointerButton::Primary,
        start: rect.center(),
        last: rect.center(),
        kind: GestureKind::Erase {
            ids: BTreeSet::from([edge]),
        },
    });
    render(&mut app, &ctx, rect);
    app.gesture = None;
    render(&mut app, &ctx, rect);
    assert_eq!(app.scene_cache.resident_builds(), 1);
    assert_eq!(app.scene_cache.mesh_builds, 0);
    let before = app.doc.model.clone();
    app.doc.model.erase(&BTreeSet::from([edge]));
    render(&mut app, &ctx, rect);
    assert_eq!(
        app.scene_cache.resident_builds(),
        1,
        "Deletion must mask the existing GPU buffers"
    );
    app.doc.model = before;
    render(&mut app, &ctx, rect);
    assert_eq!(
        app.scene_cache.resident_builds(),
        1,
        "Undo must restore the same GPU buffers"
    );
}

#[test]
fn shaping_drill_preview_reuses_large_scene_buffers() {
    let mut doc = Document::default();
    doc.model = crate::picking::tests::triangle_grid(2048);
    let board = ui_solid_box(&mut doc.model, DVec3::Z, DVec3::new(0.3, 0.1, 1.04));
    let center = DVec3::new(0.15, 0.05, 1.04);
    let mut app = BenchUpApp::with_document(doc, None, true);
    let ctx = egui::Context::default();
    app.switch_main_section(MainSection::Shaping, &ctx);
    app.arm_drill();
    app.doc.camera.target = center;
    app.doc.camera.distance = 0.65;
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    app.viewport = rect;
    render(&mut app, &ctx, rect);
    app.router.through = false;
    app.router.grid.dynamic = true;
    for offset in [0., 20., 40.] {
        app.router.drill_depth = 0.005 + f64::from(offset) * 0.0005;
        app.update_pointer(rect.center() + egui::vec2(offset, 0.));
        assert_eq!(app.doc.model.parent(app.hover.unwrap()), Some(board));
        assert!(app.snap.is_some());
        render(&mut app, &ctx, rect);
        assert_eq!(app.scene_cache.resident_builds(), 1);
        assert_eq!(app.scene_cache.mesh_builds, 0);
    }
    let overlays = app.drill_overlay.mesh_builds;
    app.update_pointer(rect.center());
    render(&mut app, &ctx, rect);
    assert_eq!(app.drill_overlay.mesh_builds, overlays);
    app.router.grid.columns.count += 1;
    render(&mut app, &ctx, rect);
    assert!(app.drill_overlay.mesh_builds > overlays);
    assert_eq!(app.scene_cache.resident_builds(), 1);
}

#[test]
fn hover_replay_checks_tool_display_selection_and_geometry() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let board = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(0.6, 0.4, 0.02));
    app.doc.display.endpoints = true;
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 600.));
    for tool in [Tool::Select, Tool::Move, Tool::Line, Tool::Paint] {
        app.set_tool(tool);
        app.selected.clear();
        app.hover = None;
        render(&mut app, &ctx, rect);
        let baseline = app.scene_cache.image_projection();
        let saved = app.scene_cache.key.clone().unwrap();
        assert_eq!(saved.tool, tool);
        app.hover = Some(board);
        render(&mut app, &ctx, rect);
        let builds = app.scene_cache.mesh_builds;
        app.hover = None;
        render(&mut app, &ctx, rect);
        assert_eq!(app.scene_cache.mesh_builds, builds, "{tool:?}");
        assert!(app.scene_cache.key.as_ref() == Some(&saved));
        assert_eq!(app.scene_cache.image_projection(), baseline);

        app.hover = Some(board);
        render(&mut app, &ctx, rect);
        let builds = app.scene_cache.mesh_builds;
        app.hover = None;
        app.doc.display.grid = !app.doc.display.grid;
        render(&mut app, &ctx, rect);
        assert!(app.scene_cache.mesh_builds > builds, "display {tool:?}");

        app.hover = Some(board);
        render(&mut app, &ctx, rect);
        let builds = app.scene_cache.mesh_builds;
        app.hover = None;
        app.selected.insert(board);
        render(&mut app, &ctx, rect);
        assert!(app.scene_cache.mesh_builds > builds, "selection {tool:?}");

        app.selected.clear();
        render(&mut app, &ctx, rect);
        app.hover = Some(board);
        render(&mut app, &ctx, rect);
        let builds = app.scene_cache.mesh_builds;
        app.hover = None;
        app.doc.model.move_selection(&[board].into(), DVec3::Y * 0.1).unwrap();
        app.changed(&ctx);
        render(&mut app, &ctx, rect);
        assert!(app.scene_cache.mesh_builds > builds, "edit {tool:?}");
    }
}

#[test]
fn relation_highlights_change_independently_of_cached_and_resident_scene_frames() {
    for large in [false, true] {
        let mut doc = Document::default();
        if large {
            doc.model = crate::picking::tests::triangle_grid(2048);
        }
        let first = doc.model.add_edge(DVec3::Z, DVec3::Z + DVec3::X).unwrap();
        let second = doc.model.add_edge(DVec3::Z + DVec3::Y, DVec3::ONE).unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        app.viewport = rect;
        app.doc.camera.target = DVec3::new(0.5, 0.5, 1.);
        app.doc.camera.distance = 3.;
        app.begin_relation(None, benchup_core::RelationKind::Rigid, &ctx);
        render(&mut app, &ctx, rect);
        let builds = app.scene_cache.mesh_builds;
        let resident = app.scene_cache.resident_builds();
        app.hover = Some(first);
        render(&mut app, &ctx, rect);
        let overlays = |app: &BenchUpApp| app.relation_overlay.as_ref().unwrap().cache.mesh_builds;
        let single = overlays(&app);
        assert!(single > 0);
        app.begin_relation(Some(first), benchup_core::RelationKind::Rigid, &ctx);
        app.hover = Some(second);
        render(&mut app, &ctx, rect);
        let pair = overlays(&app);
        assert!(pair > single);
        render(&mut app, &ctx, rect);
        assert_eq!(overlays(&app), pair);
        assert_eq!(app.scene_cache.mesh_builds, builds);
        assert_eq!(app.scene_cache.resident_builds(), resident);
    }
}
