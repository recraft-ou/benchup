use super::*;
use benchup_core::Projection;

#[test]
fn viewport_camera_menu_runs_the_three_framing_commands() {
    let mut h = Harness::new();
    let edge = h.app.doc.model.add_edge(DVec3::X, DVec3::X * 4.).unwrap();
    h.app
        .doc
        .model
        .add_edge(DVec3::splat(100.), DVec3::splat(110.))
        .unwrap();
    h.app.doc.camera.target = DVec3::splat(50.);
    let before = h.app.doc.camera.clone();
    let origin = tr!("app.center_view_on_axis_origin_0_0_0");
    let selection = tr!("app.fit_selection_to_view");
    let model = tr!("app.fit_model_to_view");
    let button = accessible_control_position(&mut h, tr!("view_controls.camera"));

    h.click(button);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    for label in [origin, selection, model] {
        assert_menu_icon(&menu, label);
    }
    h.click(menu_text_position(&menu, selection));
    assert_eq!(h.app.doc.camera, before);
    assert!(egui::Popup::is_any_open(&h.ctx));
    h.click(menu_text_position(&menu, origin));
    assert_eq!(h.app.doc.camera.target, DVec3::ZERO);
    assert_eq!(h.app.doc.camera.distance, before.distance);
    assert!(!egui::Popup::is_any_open(&h.ctx));

    h.click(button);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&menu, model));
    let model_distance = h.app.doc.camera.distance;
    assert_ne!(h.app.doc.camera.target, DVec3::ZERO);
    assert!(!egui::Popup::is_any_open(&h.ctx));

    h.app.selected.insert(edge);
    h.click(button);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&menu, selection));
    assert!(h.app.doc.camera.distance < model_distance);
    assert_eq!(h.app.selected, BTreeSet::from([edge]));
    assert!(!egui::Popup::is_any_open(&h.ctx));
}

#[test]
fn fit_selection_frames_nested_geometry_and_annotations_without_unselected_entities() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let edge = model.add_edge(DVec3::ZERO, DVec3::X * 4.).unwrap();
    let inner = model
        .make_object(&BTreeSet::from([edge]), false, "Inner")
        .unwrap();
    let outer = model
        .make_object(&BTreeSet::from([inner]), false, "Outer")
        .unwrap();
    let dimension = model
        .add_dimension(DVec3::ZERO, DVec3::X * 4., DVec3::Y * 3.)
        .unwrap();
    let text = model
        .add_text(DVec3::ZERO, DVec3::Z * 2., "Selected note")
        .unwrap();
    model
        .add_edge(DVec3::splat(100.), DVec3::splat(110.))
        .unwrap();
    let before = model.clone();

    for projection in [Projection::Perspective, Projection::Parallel] {
        h.app.doc.camera.projection = projection;
        let yaw = h.app.doc.camera.yaw;
        let pitch = h.app.doc.camera.pitch;
        let fov = h.app.doc.camera.fov;
        for (selected, hi) in [
            (BTreeSet::from([outer]), DVec3::new(4., 0., 0.)),
            (BTreeSet::from([dimension]), DVec3::new(4., 3., 0.)),
            (BTreeSet::from([text]), DVec3::new(0., 0., 2.)),
            (
                BTreeSet::from([outer, dimension, text]),
                DVec3::new(4., 3., 2.),
            ),
        ] {
            h.app.selected = selected;
            h.app.fit(&h.ctx);
            let model_distance = h.app.doc.camera.distance;
            h.app.fit_selection(&h.ctx);
            let viewport = h.app.viewport;
            let rail = h.app.tool_rail_rect(viewport).unwrap();
            let center = egui::pos2(viewport.center().x, (viewport.top() + rail.top()) * 0.5);
            assert!(h.at(hi * 0.5).distance(center) < 0.01);
            assert!(h.app.doc.camera.distance < model_distance);
            assert_eq!(h.app.doc.camera.projection, projection);
            assert_eq!(h.app.doc.camera.yaw, yaw);
            assert_eq!(h.app.doc.camera.pitch, pitch);
            assert_eq!(h.app.doc.camera.fov, fov);
            assert_eq!(h.app.doc.model, before);
            assert!(h.app.project.modified);
        }
    }
}

#[test]
fn fit_selection_without_geometry_leaves_the_camera_and_project_unchanged() {
    let mut h = Harness::new();
    let before = h.app.doc.camera.clone();
    for selected in [BTreeSet::new(), BTreeSet::from([u64::MAX])] {
        h.app.selected = selected;
        h.app.fit_selection(&h.ctx);
        assert_eq!(h.app.doc.camera, before);
        assert!(!h.app.project.modified);
    }
}

#[test]
fn keyboard_view_actions_fit_the_selection_or_the_model_and_zoom_in_steps() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let edge = model.add_edge(DVec3::ZERO, DVec3::X * 4.).unwrap();
    let part = model.make_object(&BTreeSet::from([edge]), false, "Part").unwrap();
    model.add_edge(DVec3::splat(100.), DVec3::splat(110.)).unwrap();

    h.app.selected.clear();
    h.app.fit_selection_or_model(&h.ctx);
    let whole = h.app.doc.camera.clone();
    let viewport = h.app.viewport;
    let rail = h.app.tool_rail_rect(viewport).unwrap();
    let center = egui::pos2(viewport.center().x, (viewport.top() + rail.top()) * 0.5);
    assert!(h.at(DVec3::splat(55.)).distance(center) < 0.01, "the whole model is framed");
    h.app.selected = BTreeSet::from([part]);
    h.app.fit_selection_or_model(&h.ctx);
    assert!(h.at(DVec3::new(2., 0., 0.)).distance(center) < 0.01);
    assert!(h.app.doc.camera.distance < whole.distance);

    for reverse in [false, true] {
        h.app.general_settings.reverse_zoom = reverse;
        let before = h.app.doc.camera.distance;
        h.app.zoom_step(&h.ctx, true);
        let zoomed_in = h.app.doc.camera.distance;
        assert!(zoomed_in < before, "+ zooms in (reverse wheel {reverse})");
        h.app.zoom_step(&h.ctx, false);
        assert!(h.app.doc.camera.distance > zoomed_in, "- zooms out (reverse wheel {reverse})");
    }
}

#[test]
fn navigating_the_view_does_not_start_an_autosave_but_is_remembered_for_the_next_save() {
    let mut h = Harness::new();
    h.app.zoom_step(&h.ctx, true);
    assert!(h.app.project.modified);
    assert!(h.app.dirty_since.is_none(), "orbit, pan and zoom must not schedule disk writes");
    assert!(h.app.camera_unsaved);
}
