use super::*;

#[test]
fn guides_can_be_clicked_shift_selected_deleted_and_restored_with_undo() {
    let mut h = Harness::new();
    let first = h
        .app
        .doc
        .model
        .add_guide(-DVec3::Y, Some(DVec3::X))
        .unwrap();
    let second = h.app.doc.model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
    h.app.set_tool(Tool::Select);
    // Click far along the infinite line, away from its stored origin.
    h.click(h.at(DVec3::new(2., -1., 0.)));
    assert_eq!(h.app.selected, BTreeSet::from([first]));
    let point = h.at(DVec3::new(2., 1., 0.));
    h.pointer_with_modifiers(
        point,
        egui::PointerButton::Primary,
        true,
        egui::Modifiers::SHIFT,
    );
    h.pointer_with_modifiers(
        point,
        egui::PointerButton::Primary,
        false,
        egui::Modifiers::SHIFT,
    );
    assert_eq!(h.app.selected, BTreeSet::from([first, second]));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let _ = text_position(&output, "2 guides selected");
    let loaded = Document::from_json(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    let restored = BenchUpApp::with_document(loaded, None, true);
    assert_eq!(restored.selected, BTreeSet::from([first, second]));
    h.key(Key::Delete);
    assert!(h.app.doc.model.guides.is_empty());
    assert!(h.app.selected.is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.guides.len(), 2);
    h.app.undo(&h.ctx, true);
    assert!(h.app.doc.model.guides.is_empty());
}

#[test]
fn hidden_guides_are_not_picked_and_selection_does_not_require_snapping() {
    let mut h = Harness::new();
    let id = h.app.doc.model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
    h.app.set_tool(Tool::Select);
    h.app.doc.snap_to_geometry = false;
    let point = h.at(DVec3::new(1., 1., 0.));
    h.click(point);
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    for hidden_by_option in [true, false] {
        h.app.selected.clear();
        h.app.doc.display.guides = !hidden_by_option;
        if !hidden_by_option {
            h.app.doc.model.hidden.insert(id);
        }
        h.click(point);
        assert!(h.app.selected.is_empty());
        let pixel = dv(point - h.app.viewport.min);
        assert!(
            h.app
                .pick_at(pixel, dv(h.app.viewport.size()), true)
                .is_none()
        );
    }
}

#[test]
fn marquee_selection_and_eraser_strokes_hit_the_visible_guide() {
    let mut h = Harness::new();
    let id = h
        .app
        .doc
        .model
        .add_guide(-DVec3::Y, Some(DVec3::X))
        .unwrap();
    h.app.set_tool(Tool::Select);
    let point = h.at(DVec3::new(1., -1., 0.));
    let start = point - egui::vec2(18., 18.);
    let end = point + egui::vec2(18., 18.);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    assert!(
        h.app
            .sweep_erase(point - egui::vec2(0., 20.), point + egui::vec2(0., 20.))
            .contains(&id)
    );
    h.app.set_tool(Tool::Erase);
    h.click(point);
    assert!(h.app.doc.model.guides.is_empty());
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.guides.contains_key(&id));
}

#[test]
fn selected_guides_move_with_an_exact_distance_and_do_not_snap_to_their_old_line() {
    let mut h = Harness::new();
    let id = h
        .app
        .doc
        .model
        .add_guide(-DVec3::Y, Some(DVec3::X))
        .unwrap();
    h.app.set_tool(Tool::Select);
    h.click(h.at(-DVec3::Y));
    h.app.set_tool(Tool::Move);
    h.click(h.at(DVec3::new(1., -1., 0.)));
    assert!(h.app.modeling.as_ref().unwrap().snap_excluded.contains(&id));
    h.frame(
        vec![egui::Event::PointerMoved(h.at(DVec3::new(1., -2., 0.)))],
        egui::Modifiers::NONE,
    );
    h.app.length_input = "500mm".into();
    h.key(Key::Enter);
    assert!(h.app.doc.model.guides[&id].origin.distance(-DVec3::Y * 1.5) < 1e-6);
    assert_eq!(h.app.doc.model.guides[&id].direction, Some(DVec3::X));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.guides[&id].origin, -DVec3::Y);
}

#[test]
fn selected_guides_render_a_distinct_highlight() {
    let mut h = Harness::new();
    let id = h.app.doc.model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
    h.app.set_tool(Tool::Select);
    h.click(h.at(DVec3::Y));
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    let rect = h.app.viewport;
    let mut color = Color32::TRANSPARENT;
    let output = h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
        color = Palette::for_ui(ui).accent;
        h.app.paint_construction_guides(ui.painter(), rect);
    });
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::LineSegment { stroke, .. } if stroke.color == color && stroke.width == 2.5)));
}

#[test]
fn eraser_strokes_highlight_the_guides_they_will_delete() {
    let mut h = Harness::new();
    let id = h.app.doc.model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
    h.app.set_tool(Tool::Erase);
    let point = h.at(DVec3::new(1., 1., 0.));
    let erased_color = |h: &mut Harness| {
        let rect = h.app.viewport;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)),
            time: Some(h.time),
            ..Default::default()
        };
        let output = h.ctx.run_test_ui(input, |ui| {
            h.app.paint_construction_guides(ui.painter(), rect);
        });
        output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::LineSegment { stroke, .. } if stroke.color == Color32::from_rgb(220, 91, 76)))
    };
    h.pointer(point - egui::vec2(0., 20.), egui::PointerButton::Primary, true, false);
    h.frame(
        vec![egui::Event::PointerMoved(point + egui::vec2(0., 20.))],
        egui::Modifiers::NONE,
    );
    assert!(h.app.doc.model.guides.contains_key(&id));
    assert!(erased_color(&mut h), "pending erase must tint the guide");
    h.pointer(point + egui::vec2(0., 20.), egui::PointerButton::Primary, false, false);
    assert!(!h.app.doc.model.guides.contains_key(&id));
    assert!(!erased_color(&mut h));
}

#[test]
fn tape_guide_from_an_edge_is_parallel_to_it_and_supports_exact_entry_and_undo() {
    let mut h = Harness::new();
    h.app
        .doc
        .model
        .add_edge(-DVec3::X * 2., DVec3::X * 2.)
        .unwrap();
    let geometry = h.app.doc.model.clone();
    h.app.set_tool(Tool::TapeMeasure);
    h.app.doc.snap_to_axes = false;
    h.click(h.at(DVec3::ZERO));
    h.frame(
        vec![egui::Event::PointerMoved(h.at(DVec3::new(0.5, -1., 0.)))],
        egui::Modifiers::NONE,
    );
    let tape_direction = h.app.snap.unwrap().point.normalize();
    assert!(tape_direction.x > 0.1 && tape_direction.y < -0.1);
    // Dragging away from a horizontal edge offsets a horizontal guide.
    let preview = h.app.measurement_guide().unwrap();
    assert!(preview.direction.unwrap().dot(DVec3::X).abs() > 1. - 1e-6);
    h.app.length_input = "250mm".into();
    h.key(Key::Enter);
    let guide = h.app.doc.model.guides.values().next().unwrap();
    assert!(guide.direction.unwrap().dot(DVec3::X).abs() > 1. - 1e-6);
    // Exact entry is the perpendicular offset from the edge.
    assert!((guide.origin.y + 0.25).abs() < 1e-6);
    assert!(guide.origin.z.abs() < 1e-6);
    assert_eq!(h.app.doc.model.edges, geometry.edges);
    assert_eq!(h.app.doc.model.vertices, geometry.vertices);
    assert!(h.app.doc.model.faces.is_empty());
    h.app.doc.model.validate().unwrap();
    let saved = Document::from_json(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    assert_eq!(saved.model.guides, h.app.doc.model.guides);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, geometry);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model.guides.len(), 1);
    // Exact entry after placement adjusts the same guide, without duplicating it.
    h.app.set_tool(Tool::TapeMeasure);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::new(0., -1., 0.)));
    h.app.length_input = "500mm".into();
    h.key(Key::Enter);
    assert_eq!(h.app.doc.model.guides.len(), 2);
    assert!(
        h.app
            .doc
            .model
            .guides
            .values()
            .any(|g| (g.origin.y + 0.5).abs() < 1e-6)
    );
}

#[test]
fn tape_can_follow_the_starting_edge_instead_of_forcing_a_perpendicular_offset() {
    let mut h = Harness::new();
    h.app
        .doc
        .model
        .add_edge(-DVec3::X * 2., DVec3::X * 2.)
        .unwrap();
    h.app.set_tool(Tool::TapeMeasure);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X));
    let guide = h.app.doc.model.guides.values().next().unwrap();
    assert!(guide.direction.unwrap().dot(DVec3::X) > 1. - 1e-6);
    assert!(guide.origin.distance(DVec3::X) < 1e-6);
}

#[test]
fn tape_endpoint_creates_a_snappable_full_line_and_hidden_guides_do_not_snap() {
    let mut h = Harness::new();
    let start = DVec3::new(-2., 0., 0.);
    h.app
        .doc
        .model
        .add_edge(start, DVec3::new(-1., 0., 0.))
        .unwrap();
    h.app.set_tool(Tool::TapeMeasure);
    h.click(h.at(start));
    let point = DVec3::new(-2., -1., 0.);
    h.click(h.at(point));
    let guide = h.app.doc.model.guides.values().next().unwrap();
    assert!(guide.direction.unwrap().dot(-DVec3::Y) > 1. - 1e-6);
    assert!(guide.origin.distance(point) < 1e-6);
    h.app.set_tool(Tool::Line);
    let snap = h.app.infer_snap(h.at(point), None, None, false).unwrap();
    assert_eq!(snap.kind, Inference::OnGuide);
    assert!(snap.point.distance(point) < 1e-6);
    h.app.doc.display.guides = false;
    assert!(h.app.construction_snap(h.at(point), None, None).is_none());
}

#[test]
fn tape_free_point_and_vertical_offsets_create_lines_and_exact_entry_keeps_the_direction() {
    for (key, target) in [(Key::ArrowLeft, DVec3::Y), (Key::ArrowUp, DVec3::Z)] {
        let mut h = Harness::new();
        h.app.set_tool(Tool::TapeMeasure);
        h.click(h.at(DVec3::ZERO));
        h.key(key);
        h.frame(
            vec![egui::Event::PointerMoved(h.at(target))],
            egui::Modifiers::NONE,
        );
        let preview = h.app.measurement_guide().unwrap();
        let direction = preview.direction.expect("a free start must preview a line");
        assert!(direction.dot(target) > 1. - 1e-6);
        h.app.length_input = "250mm".into();
        h.key(Key::Enter);
        let guide = h.app.doc.model.guides.values().next().unwrap();
        assert!(guide.origin.distance(target * 0.25) < 1e-6);
        assert_eq!(guide.direction, Some(direction));
        let saved = Document::from_json(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
        assert_eq!(saved.model.guides, h.app.doc.model.guides);
    }
}

#[test]
fn guide_preview_and_saved_line_render_cyan_across_the_viewport_in_both_themes() {
    fn cyan_points(shape: &egui::Shape, points: &mut Vec<Pos2>) {
        match shape {
            egui::Shape::LineSegment {
                points: ends,
                stroke,
            } if stroke.color == Color32::from_rgb(0, 174, 214) => points.extend(ends),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    cyan_points(shape, points);
                }
            }
            _ => {}
        }
    }
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let mut h = Harness::new();
        h.ctx.set_theme(theme);
        h.app.set_tool(Tool::TapeMeasure);
        h.click(h.at(DVec3::ZERO));
        let end = h.at(-DVec3::Y);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        for saved in [false, true] {
            if saved {
                // Restore the app interaction pass after inspecting paint-only output.
                h.frame(vec![], egui::Modifiers::NONE);
                h.click(end);
                h.app.set_tool(Tool::Select);
                h.app.selected.clear();
                h.app.hover = None;
            }
            let rect = h.app.viewport;
            let output = h.ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)),
                    time: Some(h.time),
                    ..Default::default()
                },
                |ui| h.app.paint_construction_guides(ui.painter(), rect),
            );
            let mut points = vec![];
            for shape in &output.shapes {
                cyan_points(&shape.shape, &mut points);
            }
            assert!(
                points.len() > 20,
                "a full dashed line must replace the small X (saved={saved})"
            );
            let bounds = Rect::from_points(&points);
            assert!(bounds.size().length() > rect.width().min(rect.height()) * 0.9);
        }
        h.app.doc.display.guides = false;
        let output = h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
            h.app
                .paint_construction_guides(ui.painter(), h.app.viewport)
        });
        let mut points = vec![];
        for shape in &output.shapes {
            cyan_points(&shape.shape, &mut points);
        }
        assert!(points.is_empty());
    }
}

#[test]
fn control_and_command_taps_toggle_guides_but_shortcuts_do_not() {
    for modifiers in [
        egui::Modifiers::CTRL,
        egui::Modifiers {
            mac_cmd: true,
            command: true,
            ..Default::default()
        },
    ] {
        let mut h = Harness::new();
        h.app.set_tool(Tool::TapeMeasure);
        h.frame(vec![], modifiers);
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(!h.app.create_guides);
        h.click(h.at(DVec3::ZERO));
        h.click(h.at(DVec3::Y));
        assert!(h.app.measurement.as_ref().unwrap().complete);
        assert!(h.app.doc.model.guides.is_empty());
        assert!(!h.app.project.modified);
        h.app.set_tool(Tool::Protractor);
        h.frame(vec![], modifiers);
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(h.app.create_guides);
        // The shortcut key arrives in a later frame than the modifier press.
        h.frame(vec![], modifiers);
        h.frame(
            vec![egui::Event::Key {
                key: Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            modifiers,
        );
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(h.app.create_guides);
    }
}

#[test]
fn protractor_creates_an_exact_angled_guide_and_deleting_guides_is_undoable() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Protractor);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X));
    h.app.length_input = "45deg".into();
    h.key(Key::Enter);
    let guide = h.app.doc.model.guides.values().next().unwrap();
    assert_eq!(guide.origin, DVec3::ZERO);
    let direction = guide.direction.unwrap();
    assert!((direction.x - 0.5_f64.sqrt()).abs() < 1e-6);
    assert!((direction.y.abs() - 0.5_f64.sqrt()).abs() < 1e-6);
    h.app.delete_construction_guides(&h.ctx);
    assert!(h.app.doc.model.guides.is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.guides.len(), 1);
}

#[test]
fn guide_intersections_and_explicit_axis_locks_remain_exact() {
    let mut h = Harness::new();
    let point = DVec3::new(1.2, -0.7, 0.);
    h.app.doc.model.add_guide(point, Some(DVec3::X)).unwrap();
    h.app.doc.model.add_guide(point, Some(DVec3::Y)).unwrap();
    let cursor = h.at(point) + egui::vec2(2., 2.);
    let snap = h.app.construction_snap(cursor, None, None).unwrap();
    assert_eq!(snap.kind, Inference::GuidePoint);
    assert!(snap.point.distance(point) < 1e-6);
    let origin = point - DVec3::Y;
    h.app.lock = Some(Axis::Y);
    let snap = h
        .app
        .construction_snap(cursor, Some(origin), Some(AxisConstraint::Axis(Axis::Y)))
        .unwrap();
    assert!((snap.point - origin).cross(DVec3::Y).length() < 1e-6);
}

#[test]
fn guide_snapping_is_independent_of_object_and_measurement_snapping() {
    let mut h = Harness::new();
    let point = DVec3::new(1.2, -0.7, 1.);
    h.app.doc.model.add_guide(point, Some(DVec3::X)).unwrap();
    h.app.doc.model.add_guide(point, Some(DVec3::Y)).unwrap();
    let measurement = point + DVec3::Y * 2.;
    h.app.doc.model.add_text(measurement, DVec3::Z, "Reference").unwrap();
    h.app.set_tool(Tool::Line);
    h.app.snap_to_edge = false;
    h.app.snap_to_face = false;
    h.app.snap_to_face_center = false;
    h.app.sync_geometry_snapping();
    assert!(!h.app.doc.snap_to_geometry);

    let cursor = h.at(point) + egui::vec2(2., 2.);
    h.app.update_pointer(cursor);
    let snap = h.app.snap.unwrap();
    assert_eq!(snap.kind, Inference::Crossing);
    assert!(snap.point.distance(point) < 1e-6);

    h.app.snap_to_guide = false;
    h.app.snap_to_measurements = true;
    h.app.sync_geometry_snapping();
    h.app.update_pointer(cursor);
    assert!(!h.app.snap.is_some_and(|snap| matches!(snap.kind, Inference::GuidePoint | Inference::Crossing | Inference::OnGuide)));
    let cursor = h.at(measurement);
    h.app.update_pointer(cursor);
    assert!(h.app.snap.unwrap().point.distance(measurement) < 1e-6);
}

#[test]
fn invalid_distances_and_cancel_do_not_leave_guides_behind() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::TapeMeasure);
    h.click(h.at(DVec3::ZERO));
    h.frame(
        vec![egui::Event::PointerMoved(h.at(DVec3::Y))],
        egui::Modifiers::NONE,
    );
    for input in ["invalid", "0m", "-2m"] {
        h.app.length_input = input.into();
        h.key(Key::Enter);
        assert!(h.app.doc.model.guides.is_empty());
        assert!(!h.app.measurement.as_ref().unwrap().complete);
        assert!(!h.app.project.modified);
    }
    h.key(Key::Escape);
    assert!(h.app.measurement.is_none());
    assert!(h.app.doc.model.guides.is_empty());
}

fn chain_harness() -> Harness {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Chain);
    h.app.doc.snap_to_axes = false;
    h.app.snap_to_grid = false;
    h
}
fn hover(h: &mut Harness, at: DVec3) {
    let at = h.at(at);
    h.frame(vec![egui::Event::PointerMoved(at)], egui::Modifiers::NONE);
}
fn only_chain(h: &Harness) -> (u64, benchup_core::ConstructionGuide) {
    let (id, guide) = h.app.doc.model.guides.iter().next().unwrap();
    assert_eq!(h.app.doc.model.guides.len(), 1);
    (*id, guide.clone())
}

#[test]
fn three_clicks_draw_a_chain_in_the_upright_plane_and_typing_adjusts_it() {
    let mut h = chain_harness();
    h.click(h.at(DVec3::X * -2.));
    h.click(h.at(DVec3::X * 2.));
    // The pointer beside the middle gives the height; the crown stays above the middle.
    hover(&mut h, DVec3::new(0.7, 0., 1.5));
    let preview = h.app.measurement_guide().unwrap();
    assert!((preview.chain_height().unwrap() - 1.5).abs() < 1e-3, "{preview:?}");
    h.click(h.at(DVec3::new(0.7, 0., 1.5)));
    let (id, guide) = only_chain(&h);
    let chain = guide.chain.as_ref().unwrap();
    assert!((chain.top - DVec3::new(0., 0., 1.5)).length() < 1e-3, "{chain:?}");
    assert!((guide.origin - DVec3::X * -2.).length() < 1e-3 && (chain.end - DVec3::X * 2.).length() < 1e-3);
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    let drawn = h.app.doc.model.clone();
    h.app.length_input = "2225mm".into();
    h.key(Key::Enter);
    let (same, adjusted) = only_chain(&h);
    assert_eq!(same, id);
    assert!((adjusted.chain_height().unwrap() - 2.225).abs() < 1e-9);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, drawn);
    assert!(h.app.measurement.is_none());
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.guides.is_empty());
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model, drawn);
}

#[test]
fn a_chain_height_can_be_typed_before_the_last_click() {
    let mut h = chain_harness();
    h.click(h.at(DVec3::X * -2.));
    h.click(h.at(DVec3::X * 2.));
    h.app.length_input = "1800mm".into();
    h.key(Key::Enter);
    assert!((only_chain(&h).1.chain_height().unwrap() - 1.8).abs() < 1e-9);
    // Below the feet is no chain, and the click does not count.
    let mut h = chain_harness();
    h.click(h.at(DVec3::X * -2.));
    h.click(h.at(DVec3::X * 2.));
    h.click(h.at(DVec3::Z * -1.));
    assert!(h.app.doc.model.guides.is_empty());
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 2);
}

#[test]
fn a_chain_catches_heights_and_is_caught_by_other_tools() {
    let mut h = chain_harness();
    h.app.doc.model.add_edge(DVec3::new(-0.5, 3., 1.25), DVec3::new(0.5, 3., 1.25)).unwrap();
    h.click(h.at(DVec3::X * -2.));
    h.click(h.at(DVec3::X * 2.));
    h.click(h.at(DVec3::new(0.5, 3., 1.25)));
    let (id, guide) = only_chain(&h);
    assert!((guide.chain_height().unwrap() - 1.25).abs() < 1e-9);
    let near = |h: &Harness, p: DVec3| h.app.construction_snap(h.at(p) + egui::vec2(2., -2.), None, None);
    for p in guide.snap_points() {
        // The marks are close together on screen, so point straight at each.
        let snap = h.app.construction_snap(h.at(p), None, None).unwrap();
        assert!(snap.kind == Inference::GuidePoint && snap.point.distance(p) < 1e-9, "{p}");
    }
    let along = guide.points()[60];
    let snap = near(&h, along).unwrap();
    assert_eq!(snap.kind, Inference::OnGuide);
    // On the curve, not merely near it.
    let (a, b) = (guide.points(), snap.point);
    assert!(a.windows(2).any(|p| (p[0].distance(b) + b.distance(p[1]) - p[0].distance(p[1])).abs() < 1e-9));
    // A plane lock catches where the curve passes through the plane.
    let level = DVec3::new(0., 0., along.z);
    let snap = h.app.construction_snap(h.at(along), Some(level), Some(AxisConstraint::Plane(Axis::Z))).unwrap();
    assert!((snap.point.z - along.z).abs() < 1e-9 && snap.point.distance(along) < 1e-3, "{snap:?}");
    h.app.doc.model.hidden.insert(id);
    assert!(near(&h, along).is_none());
}

#[test]
fn chain_settings_are_remembered_and_drawn() {
    let mut h = chain_harness();
    h.app.chain_settings = benchup_core::ChainSettings { own_weight: true, ridge: 0.25, one_side_lighter: true, marks: false };
    h.click(h.at(DVec3::X * -2.));
    h.click(h.at(DVec3::X * 2.));
    h.click(h.at(DVec3::Z * 1.5));
    let (_, guide) = only_chain(&h);
    assert_eq!(guide.chain.as_ref().unwrap().settings, h.app.chain_settings);
    assert!(guide.lighter().is_some());
}

#[test]
fn the_selected_chain_is_changed_as_one_undo_step_and_measured_against_timbers() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let id = model.add_chain(DVec3::X * -2.7, DVec3::X * 2.7, 2.225, Default::default()).unwrap();
    let corners = [(-3., -0.1), (3., -0.1), (3., 3.), (-3., 3.)].map(|(x, z)| DVec3::new(x, 0., z));
    for i in 0..4 { model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap(); }
    let face = *model.faces.keys().next().unwrap();
    h.app.selected = BTreeSet::from([id]);
    h.frame(vec![], egui::Modifiers::NONE);
    assert!(h.app.chain_fit(id).is_none());
    let before = h.app.doc.model.clone();
    let settings = benchup_core::ChainSettings { ridge: 0.5, ..Default::default() };
    h.app.change_chain(id, 5., 2., settings, &h.ctx.clone());
    let guide = &h.app.doc.model.guides[&id];
    assert!((guide.chain_width().unwrap() - 5.).abs() < 1e-9 && (guide.chain_height().unwrap() - 2.).abs() < 1e-9);
    // Both feet moved, and the next chain gets the same load.
    assert!((guide.origin.x + 2.5).abs() < 1e-9);
    assert_eq!(h.app.chain_settings, settings);
    h.app.selected = BTreeSet::from([id, face]);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.chain_fit(id).unwrap().inside, 1.);
    let _ = text_position(&output, "100 % inside the selected parts");
    h.app.undo(&h.ctx.clone(), false);
    assert_eq!(h.app.doc.model, before);
    h.app.doc.model.locked.insert(id);
    let locked = h.app.doc.model.clone();
    h.app.change_chain(id, 4., 1., settings, &h.ctx.clone());
    assert_eq!(h.app.doc.model, locked);
}

#[test]
fn a_chain_is_drawn_between_the_clicked_feet_with_all_snapping_on() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Chain);
    h.app.doc.snap_to_axes = true;
    for snap_to_grid in [false, true] {
        h.app.snap_to_grid = snap_to_grid;
        h.app.doc.model.clear_guides();
        h.click(h.at(DVec3::X * -2.));
        h.click(h.at(DVec3::X * 2.));
        h.click(h.at(DVec3::Z * 2.));
        let (_, guide) = only_chain(&h);
        assert!((guide.chain_width().unwrap() - 4.).abs() < 0.02, "{guide:?}");
        assert!((guide.chain_height().unwrap() - 2.).abs() < 0.02, "{guide:?}");
    }
}

/// The trial: rafters and a collar around the chain, and the chain selected.
fn bent() -> (Harness, u64) {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    for (a, b, depth) in [((-2.7, 0.), (0., 3.6), 0.2), ((2.7, 0.), (0., 3.6), 0.2), ((-1.05, 2.225), (1.05, 2.225), 0.18)] {
        let (a, b) = (DVec3::new(a.0, 0., a.1), DVec3::new(b.0, 0., b.1));
        let n = (b - a).normalize().cross(DVec3::Y) * depth * 0.5;
        let ring = [a + n, b + n, b - n, a - n];
        let mut part = Model::default();
        part.draw_polyline(&[ring[0], ring[1], ring[2], ring[3], ring[0]], false).unwrap();
        let face = *part.faces.keys().next().unwrap();
        part.push_pull_along(face, DVec3::Y * 0.15).unwrap();
        let roots = model.paste_entities(&part, DVec3::ZERO);
        model.make_object(&roots, false, "Timber").unwrap();
    }
    let id = model.add_chain(DVec3::X * -2.7, DVec3::X * 2.7, 2.225, Default::default()).unwrap();
    h.app.selected = BTreeSet::from([id]);
    h.frame(vec![], egui::Modifiers::NONE);
    (h, id)
}
fn on_chain(h: &Harness, id: u64, x: f64) -> DVec3 {
    *h.app.doc.model.guides[&id].points().iter().min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs())).unwrap()
}

#[test]
fn braces_are_placed_on_both_sides_and_tab_offers_the_next_slope() {
    let (mut h, id) = bent();
    h.app.start_chain_placing(id, chain_placing::ChainTimber::Brace);
    let at = on_chain(&h, id, 0.9);
    hover(&mut h, at);
    let first = h.app.brace_label().unwrap();
    assert!(!first.contains("Best fit"), "a traditional slope comes first: {first}");
    assert_eq!(h.app.chain_placing.as_ref().unwrap().outlines.len(), 1);
    let inspector = h.app.inspector;
    while !h.app.brace_label().unwrap().starts_with("3:4:5") {
        h.key(Key::Tab);
    }
    assert!(h.app.brace_label().unwrap().contains("36.9°"));
    assert_eq!(h.app.inspector, inspector, "Tab must not also hide the inspector");
    let before = h.app.doc.model.clone();
    h.click(h.at(at));
    let made = |h: &Harness| h.app.doc.model.objects.values().filter(|o| o.name == "Brace").count();
    assert_eq!(made(&h), 2);
    assert!(h.app.chain_placing.is_some(), "ready for the next brace");
    h.app.undo(&h.ctx.clone(), false);
    assert_eq!(h.app.doc.model, before);
    // Over wood there is nothing to place.
    let crown = on_chain(&h, id, 0.);
    h.click(h.at(crown));
    assert_eq!(h.app.doc.model, before);
    h.key(Key::Escape);
    assert!(h.app.chain_placing.is_none() && h.app.tool == Tool::Chain);
    assert_eq!(h.app.chain_timbers.slope.as_deref(), Some("3:4:5"));
}

#[test]
fn a_curved_timber_takes_two_clicks_on_the_chain() {
    let (mut h, id) = bent();
    h.app.chain_timbers.mirror = false;
    h.app.start_chain_placing(id, chain_placing::ChainTimber::Curved);
    let before = h.app.doc.model.clone();
    let (a, b) = (on_chain(&h, id, -1.8), on_chain(&h, id, 1.8));
    h.click(h.at(a));
    assert_eq!(h.app.doc.model, before);
    hover(&mut h, b);
    assert_eq!(h.app.chain_placing.as_ref().unwrap().outlines.len(), 1);
    // Esc forgets the first end only.
    h.key(Key::Escape);
    assert!(h.app.chain_placing.as_ref().unwrap().start.is_none());
    h.click(h.at(a));
    h.click(h.at(b));
    let made: BTreeSet<u64> = h.app.doc.model.objects.values().filter(|o| o.name == "Curved timber").map(|o| o.id).collect();
    assert_eq!(made.len(), 1);
    assert!(h.app.doc.model.solid_volume(*made.first().unwrap()).unwrap() > 0.1);
    h.app.undo(&h.ctx.clone(), false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn a_hidden_timber_is_not_braced_and_a_locked_chain_offers_nothing() {
    let (mut h, id) = bent();
    let rafter = *h.app.doc.model.objects.keys().nth(1).unwrap();
    h.app.doc.model.hidden.insert(rafter);
    h.app.start_chain_placing(id, chain_placing::ChainTimber::Brace);
    let at = on_chain(&h, id, 0.9);
    hover(&mut h, at);
    assert!(h.app.chain_placing.as_ref().unwrap().problem.is_some());
    let before = h.app.doc.model.clone();
    h.click(h.at(at));
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn knekts_are_offered_for_a_roof_and_added_as_one_undo_step() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let mut parts = BTreeSet::new();
    let mut timber = |ring: [(f64, f64); 4], y: [f64; 2], name: &str| {
        let mut part = Model::default();
        let ring = ring.map(|p| DVec3::new(p.0, y[0], p.1));
        part.draw_polyline(&[ring[0], ring[1], ring[2], ring[3], ring[0]], false).unwrap();
        let face = *part.faces.keys().next().unwrap();
        part.push_pull_along(face, DVec3::Y * (y[1] - y[0])).unwrap();
        let roots = model.paste_entities(&part, DVec3::ZERO);
        parts.insert(model.make_object(&roots, false, name).unwrap());
    };
    for y in [0., 2.] {
        timber([(0., 3.888), (5.4, -0.432), (5.4, -0.208), (0., 4.112)], [y - 0.075, y + 0.075], "Rafter");
        timber([(0., -0.975), (4.9, -0.975), (4.9, -0.725), (0., -0.725)], [y - 0.1, y + 0.1], "Tie beam");
    }
    timber([(4.9, -0.325), (5.1, -0.325), (5.1, -0.125), (4.9, -0.125)], [-0.6, 2.6], "Wall plate");
    h.app.selected = parts.iter().copied().take(4).collect();
    h.frame(vec![], egui::Modifiers::NONE);
    let ctx = h.ctx.clone();
    assert!(!h.app.knekts_offered(&ctx), "no wall plate");
    h.app.selected = parts.clone();
    assert!(h.app.knekts_offered(&ctx));
    h.app.context_action(&ctx, context_menu::ContextAction::AddKnekts);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let _ = text_position(&output, "Rail inside the wall plate");
    assert!(h.app.knekt_draft.is_some());
    let before = h.app.doc.model.clone();
    let settings = benchup_core::KnektSettings { inside: 1.1, ..Default::default() };
    assert!(h.app.add_knekts(settings, &ctx));
    assert_eq!(h.app.knekt_settings, settings, "kept for the next row");
    assert_eq!(h.app.selected.len(), 2 + 2 + 1 + 4);
    h.app.undo(&ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.selected = parts;
    assert!(!h.app.add_knekts(benchup_core::KnektSettings { inside: 0.2, ..settings }, &ctx));
    assert_eq!(h.app.doc.model, before);
}

fn type_text(h: &mut Harness, text: &str) {
    for c in text.chars() {
        h.frame(vec![egui::Event::Text(c.to_string())], egui::Modifiers::NONE);
    }
}

#[test]
fn a_proportion_can_be_typed_for_the_protractor_but_not_for_a_length() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Protractor);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X));
    type_text(&mut h, "3:4:5");
    assert_eq!(h.app.length_input, "3:4:5");
    h.key(Key::Enter);
    let direction = h.app.doc.model.guides.values().next().unwrap().direction.unwrap();
    assert!((direction.x - 0.8).abs() < 1e-9 && (direction.y.abs() - 0.6).abs() < 1e-9, "{direction}");
    // Lengths have no use for it.
    h.app.set_tool(Tool::TapeMeasure);
    h.click(h.at(DVec3::ZERO));
    type_text(&mut h, "3:4");
    assert_eq!(h.app.length_input, "34");
}

#[test]
fn a_measured_line_gets_marks_that_other_tools_catch() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::TapeMeasure);
    h.click(h.at(DVec3::X * -2.));
    h.click(h.at(DVec3::X * 1.));
    let line = |h: &Harness| h.app.doc.model.guides.iter().next().map(|(id, g)| (*id, g.clone())).unwrap();
    let (id, guide) = line(&h);
    assert!(guide.start.unwrap().distance(DVec3::X * -2.) < 1e-6 && guide.marks().is_empty());
    let third = DVec3::X * -1.;
    assert_eq!(h.app.construction_snap(h.at(third) + egui::vec2(2., -2.), None, None).unwrap().kind, Inference::OnGuide);
    // Ticking the box marks the line just drawn, and the next ones.
    h.app.change_guide_marks(true, &h.ctx);
    assert!(h.app.guide_marks && line(&h).1.show_marks);
    let snap = h.app.construction_snap(h.at(third) + egui::vec2(2., -2.), None, None).unwrap();
    assert!(snap.kind == Inference::GuidePoint && snap.point.distance(third) < 1e-6, "{snap:?}");
    // Away from a mark the line itself is caught as before.
    let snap = h.app.construction_snap(h.at(DVec3::X * 3.), None, None).unwrap();
    assert_eq!(snap.kind, Inference::OnGuide);
    // A typed length moves the end; the marks go with it.
    h.app.length_input = "6m".into();
    h.key(Key::Enter);
    let (_, longer) = line(&h);
    assert!(longer.origin.distance(DVec3::X * 4.) < 1e-6);
    assert!(longer.show_marks && longer.marks().iter().any(|p| p.distance(DVec3::ZERO) < 1e-6), "{longer:?}");
    h.app.undo(&h.ctx, false);
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.guides[&id].marks().is_empty());
    // The selected line is the one that changes with another tool.
    h.app.set_tool(Tool::Select);
    h.app.selected = BTreeSet::from([id]);
    h.app.change_guide_marks(true, &h.ctx);
    assert_eq!(h.app.doc.model.guides[&id].marks().len(), 5);
}

#[test]
fn a_line_beside_an_edge_has_no_marks() {
    let mut h = Harness::new();
    h.app.guide_marks = true;
    h.app.doc.model.add_edge(DVec3::X * -2., DVec3::X * 2.).unwrap();
    h.app.set_tool(Tool::TapeMeasure);
    h.click(h.at(DVec3::X * 0.7));
    h.click(h.at(DVec3::new(0.7, 1., 0.)));
    let guide = h.app.doc.model.guides.values().next().unwrap();
    assert!(guide.direction.unwrap().y.abs() < 1e-9 && guide.start.is_none() && guide.marks().is_empty(), "{guide:?}");
}
