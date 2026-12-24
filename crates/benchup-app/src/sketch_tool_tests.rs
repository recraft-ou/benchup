use super::*;

fn setup() -> Harness {
    let mut h = Harness::new();
    h.app.doc.camera.projection = benchup_core::Projection::Parallel;
    h.app
        .doc
        .camera
        .set_standard_view(benchup_core::StandardView::Top);
    h.app.doc.camera.target = DVec3::ZERO;
    h.app.doc.camera.distance = 4.;
    h.app.general_settings.stock.wood = vec![stock_settings::Stock {
        name: "Oak".into(),
        thickness_mm: 18.5,
        width_mm: 200.,
        length_mm: 1000.,
        ..Default::default()
    }];
    h.app.set_tool(Tool::Rectangle);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, tr!("sketch.tool")));
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&menu, Tool::Sketch.label()));
    assert_eq!(h.app.tool, Tool::Sketch);
    assert_eq!(h.app.drawing_tool, Tool::Sketch);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    h.frame(vec![], egui::Modifiers::NONE);
    h
}

#[test]
fn sketch_rejects_oversize_pointer_and_typed_dimensions_before_placement() {
    let mut h = setup();
    let before = h.app.doc.model.clone();
    let units = h.app.doc.display.units;
    let warning = tr!(
        "sketch.exceeds_stock",
        width = units.format_length(0.2),
        length = units.format_length(1.)
    );
    h.click(h.at(DVec3::ZERO));

    // Two sides wider than the stock, even though both are under its length.
    let output = h.click(h.at(DVec3::new(0.6, 0.4, 0.)));
    assert!(h.app.viewport.contains(text_position(&output, &warning)));
    assert!(h.app.sketch_thickness().is_none());
    assert_eq!(h.app.doc.model, before);

    h.app.length_input = "1001mm,200mm".into();
    h.key(Key::Enter);
    assert!(h.app.sketch_thickness().is_none());
    assert_eq!(h.app.doc.model, before);
    assert!(h.app.doc.history.undo_label().is_none());

    // Equality is valid, with the stock's length along either rectangle edge.
    for input in ["1000mm,200mm", "200mm,1000mm"] {
        h.app.length_input = input.into();
        let points = h.app.precise_drawing_points().unwrap();
        assert!(h.app.sketch_rectangle(&points).unwrap().fits);
    }
}

#[test]
fn sketch_keeps_the_closest_axis_when_the_length_exceeds_stock() {
    for (pointer, length_edge) in [
        (DVec3::new(1.2, 0.15, 0.), 0),
        (DVec3::new(0.15, 1.2, 0.), 1),
    ] {
        let mut h = setup();
        h.app.general_settings.stock.wood[0].dimension_locks.width = true;
        let before = h.app.doc.model.clone();
        let units = h.app.doc.display.units;
        let warning = tr!(
            "sketch.exceeds_stock",
            width = units.format_length(0.2),
            length = units.format_length(1.)
        );
        h.click(h.at(DVec3::ZERO));

        // Rotating the board would let the width lock absorb the oversize side.
        let output = h.click(h.at(pointer));
        let points = h.app.precise_drawing_points().unwrap();
        let rectangle = h.app.sketch_rectangle(&points).unwrap();
        assert_eq!(rectangle.length_edge, length_edge);
        assert!(!rectangle.fits);
        assert!(h.app.viewport.contains(text_position(&output, &warning)));
        assert!(h.app.sketch_thickness().is_none());
        assert_eq!(h.app.doc.model, before);
        assert!(h.app.doc.history.undo_label().is_none());

        h.click(h.at(pointer * 0.7));
        assert!(h.app.sketch_thickness().is_some());
    }
}

#[test]
fn sketch_creates_one_stock_board_after_the_thickness_click() {
    let mut h = setup();
    let stock = h.app.sketch_stock().unwrap().clone();
    let a = h.at(DVec3::ZERO);
    let b = h.at(DVec3::new(0.8, 0.15, 0.));
    h.click(a);
    h.click(b);
    assert!(h.app.doc.model.objects.is_empty());
    assert!(h.app.doc.model.faces.is_empty());
    assert!(h.app.doc.history.undo_label().is_none());
    assert!(h.app.sketch_thickness().is_some());

    // In the top view, downward pointer movement chooses the side away
    // from the eye. The chosen side leaves the first two dimensions fixed.
    h.click(b + egui::vec2(0., 22.));
    assert!(h.app.drawing.is_none());
    assert_eq!(h.app.doc.model.objects.len(), 1);
    let id = *h.app.selected.first().unwrap();
    let board = &h.app.doc.model.objects[&id];
    assert_eq!(board.stock_material_id, Some(stock.id));
    assert_eq!(
        h.app.doc.model.object_stock_material(board),
        Some(&stock.definition())
    );
    assert!(board.world_grain_axis().unwrap().dot(DVec3::X).abs() > 0.9999);
    assert_eq!(h.app.doc.model.faces.len(), 6);
    assert_eq!(h.app.doc.model.edges.len(), 12);
    let (lo, hi) = h.app.doc.model.selection_bounds(&h.app.selected).unwrap();
    assert!(lo.z < 0. && hi.z.abs() < 1e-7);
    assert!(((hi.z - lo.z) - stock.thickness_mm / 1000.).abs() < 1e-10);
    assert!((hi.x - lo.x - 0.8).abs() < 1e-5);
    assert!((hi.y - lo.y - 0.15).abs() < 1e-5);

    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.objects.is_empty());
    assert!(h.app.doc.model.faces.is_empty());
    assert!(h.app.doc.history.undo_label().is_none());
}

#[test]
fn sketch_handles_an_empty_catalog_and_rechecks_stock_on_placement() {
    let mut h = setup();
    let stock = h.app.general_settings.stock.wood.pop().unwrap();
    let a = h.at(DVec3::ZERO);
    let b = h.at(DVec3::new(0.8, 0.15, 0.));
    let output = h.click(a);
    let warning = tr!("sketch.no_stock", tool = Tool::Sketch.label());
    assert!(h.app.viewport.contains(text_position(&output, &warning)));
    assert!(h.app.drawing.is_none());

    h.app.general_settings.stock.wood.push(stock);
    h.click(a);
    h.click(b);
    assert!(h.app.sketch_thickness().is_some());
    h.app.general_settings.stock.wood[0].width_mm = 100.;
    h.click(b);
    assert!(h.app.sketch_thickness().is_some());
    assert!(h.app.doc.model.objects.is_empty());
    assert!(h.app.doc.history.undo_label().is_none());
    h.key(Key::Escape);
    assert!(h.app.drawing.is_none());
}

#[test]
fn sketch_applies_stock_locks_to_the_preview_and_finished_board() {
    for (pointer, expected_length_axis) in [
        (DVec3::new(0.8, 0.15, 0.), DVec3::X),
        (DVec3::new(-0.15, 0.8, 0.), DVec3::Y),
    ] {
        let mut h = setup();
        let stock = &mut h.app.general_settings.stock.wood[0];
        stock.dimension_locks.width = true;
        stock.dimension_locks.length = true;
        h.click(h.at(DVec3::ZERO));
        let point = h.at(pointer);
        h.frame(
            vec![egui::Event::PointerMoved(point)],
            egui::Modifiers::NONE,
        );
        h.app.length_input = "700mm,400mm".into();
        if expected_length_axis == DVec3::Y {
            h.app.length_input = "400mm,700mm".into();
        }
        let points = h.app.precise_drawing_points().unwrap();
        let rectangle = h.app.sketch_rectangle(&points).unwrap();
        assert!(rectangle.fits);
        assert_eq!(rectangle.edge_locks, [true; 2]);
        let [a, b, _, d] = rectangle.corners;
        let (length, width) = if rectangle.length_edge == 0 {
            (b - a, d - a)
        } else {
            (d - a, b - a)
        };
        assert!((length.length() - 1.).abs() < 1e-10);
        assert!((width.length() - 0.2).abs() < 1e-10);
        h.key(Key::Enter);
        h.click(point + egui::vec2(0., 22.));
        let (lo, hi) = h.app.doc.model.selection_bounds(&h.app.selected).unwrap();
        assert!(((hi - lo).dot(expected_length_axis) - 1.).abs() < 1e-10);
        assert!(((hi - lo).dot(DVec3::Z.cross(expected_length_axis)).abs() - 0.2).abs() < 1e-10);
        let board = &h.app.doc.model.objects[h.app.selected.first().unwrap()];
        assert!(
            board
                .world_grain_axis()
                .unwrap()
                .dot(expected_length_axis)
                .abs()
                > 0.9999
        );
    }
}

#[test]
fn sketch_viewport_overrides_allow_a_smaller_width_and_thickness() {
    let mut h = setup();
    let stock = &mut h.app.general_settings.stock.wood[0];
    stock.dimension_locks.width = true;
    let id = stock.id;
    h.app.sketch_stock_lock_overrides.insert(
        id,
        stock_settings::DimensionLockOverrides {
            width: Some(false),
            thickness: Some(false),
            ..Default::default()
        },
    );
    h.click(h.at(DVec3::ZERO));
    let point = h.at(DVec3::new(0.8, 0.15, 0.));
    h.click(point);
    let choice = h.app.sketch_thickness().unwrap();
    assert!(h.app.sketch_thickness_input_available());
    h.app.update_sketch_thickness(point + egui::vec2(0., 1.));
    let depth = h
        .app
        .sketch_depth(
            h.app.sketch_thickness().unwrap(),
            h.app.sketch_stock().unwrap(),
        )
        .unwrap();
    assert!(depth > 0. && depth < 0.0185);
    assert_eq!(
        h.app
            .sketch_depth(choice, h.app.sketch_stock().unwrap())
            .unwrap(),
        0.
    );
    h.app.length_input = "20mm".into();
    h.key(Key::Enter);
    assert!(h.app.doc.model.objects.is_empty());
    h.app.length_input = "10mm".into();
    h.key(Key::Enter);
    let (lo, hi) = h.app.doc.model.selection_bounds(&h.app.selected).unwrap();
    assert!((hi.y - lo.y - 0.15).abs() < 1e-5);
    assert!((hi.z - lo.z - 0.01).abs() < 1e-10);
    assert!(h.app.sketch_stock().unwrap().dimension_locks.width);
    assert!(h.app.sketch_stock().unwrap().dimension_locks.thickness);
}
