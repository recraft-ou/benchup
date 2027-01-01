use super::*;
use crate::test_ui::ContextExt as _;
use benchup_core::connections::{Connection, ConnectionOperation};
use eframe::App;

fn walk_fixture() -> Harness {
    let mut h = Harness::new();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    h.app.set_tool(Tool::Walk);
    h.frame(vec![], egui::Modifiers::NONE);
    h.click(h.at(DVec3::ZERO));
    h
}

#[test]
fn shift_crouches_ctrl_does_not_and_tab_still_toggles_while_crouching() {
    let mut h = walk_fixture();
    let standing = h.app.doc.camera.eye();
    h.frame(vec![], egui::Modifiers::CTRL);
    assert!(!h.app.walk.person.as_ref().unwrap().crouched);
    assert!(h.app.doc.camera.eye().abs_diff_eq(standing, 1e-8));
    h.frame(vec![], egui::Modifiers::SHIFT);
    assert!(h.app.walk.person.as_ref().unwrap().crouched);
    assert!((h.app.doc.camera.eye().z - h.app.general_settings.walk.eye_height * 0.6).abs() < 1e-8);
    let visible = h.app.inspector;
    h.frame(vec![egui::Event::Key { key: Key::Tab, physical_key: None,
        pressed: true, repeat: false, modifiers: egui::Modifiers::SHIFT }], egui::Modifiers::SHIFT);
    assert_eq!(h.app.inspector, !visible);
    assert!(h.app.walk.person.as_ref().unwrap().crouched);
    assert_eq!(h.app.tool, Tool::Walk);
    h.frame(vec![], egui::Modifiers::NONE);
    assert!(!h.app.walk.person.as_ref().unwrap().crouched);
    assert!(h.app.doc.camera.eye().abs_diff_eq(standing, 1e-8));
}

#[test]
fn tab_toggles_sidebar_while_walking_and_sitting_without_changing_camera() {
    let mut h = walk_fixture();
    for sitting in [false, true] {
        if sitting { h.frame(vec![], egui::Modifiers::ALT); }
        let camera = h.app.doc.camera.clone();
        let visible = h.app.inspector;
        h.key(Key::Tab);
        assert_eq!(h.app.inspector, !visible);
        assert_eq!(h.app.tool, Tool::Walk);
        assert_eq!(h.app.doc.camera, camera);
        assert_eq!(h.app.walk.person.as_ref().unwrap().sitting, sitting);
        h.key(Key::Tab);
        assert_eq!(h.app.inspector, visible);
        assert_eq!(h.app.doc.camera, camera);
    }
    assert!(h.app.doc.history.is_empty());
}

#[test]
fn walk_camera_updates_reuse_collision_and_document_geometry() {
    let mut h = walk_fixture();
    let builds = h.app.walk.world_builds;
    let revision = h.app.document_model.revision();
    h.app.general_settings.orbit_speed = 2.;
    let yaw = h.app.doc.camera.yaw;
    h.frame(vec![egui::Event::MouseMoved(egui::vec2(10., 0.))], egui::Modifiers::NONE);
    assert!((h.app.doc.camera.yaw - yaw + 0.091).abs() < 1e-8);
    for _ in 0..20 {
        h.frame(vec![egui::Event::MouseMoved(egui::vec2(3., 1.))], egui::Modifiers::NONE);
        assert_eq!(h.app.walk.world_builds, builds);
        assert_eq!(h.app.document_model.revision(), revision);
        assert!(!h.app.document_model_dirty);
    }
    h.key(Key::W);
    assert_eq!(h.app.walk.world_builds, builds);
    assert_eq!(h.app.document_model.revision(), revision);
    // A real model change must still invalidate the collision world.
    h.app.doc.model.add_edge(DVec3::Z * 3., DVec3::new(1., 0., 3.)).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    assert!(h.app.walk.world_builds > builds);
    assert!(h.app.walk.person.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn walking_look_sensitivity_applies_to_both_axes_without_repositioning() {
    let mut h = walk_fixture();
    for (sensitivity, yaw_delta, pitch_delta) in [(0.25, 0.0175, 0.007), (0.65, 0.0455, 0.0182), (1.5, 0.105, 0.042)] {
        let before = h.app.doc.camera.clone();
        h.app.general_settings.walk.look_sensitivity = sensitivity;
        h.frame(vec![egui::Event::MouseMoved(egui::vec2(10., 4.))], egui::Modifiers::NONE);
        assert!((h.app.doc.camera.yaw - before.yaw + yaw_delta).abs() < 1e-8);
        assert!((h.app.doc.camera.pitch - before.pitch - pitch_delta).abs() < 1e-8);
        assert!(h.app.doc.camera.eye().abs_diff_eq(before.eye(), 1e-8));
        assert_eq!(h.app.tool, Tool::Walk);
        assert!(h.app.walk.person.is_some());
    }
}

#[test]
fn walking_has_a_small_eye_bob_that_does_not_move_the_feet_and_settles_at_rest() {
    let mut h = walk_fixture();
    let event = |pressed| egui::Event::Key { key: Key::W, physical_key: None,
        pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    h.frame(vec![event(true)], egui::Modifiers::NONE);
    let mut lowest = 0_f64;
    for _ in 0..60 {
        h.frame(vec![], egui::Modifiers::NONE);
        let person = h.app.walk.person.as_ref().unwrap();
        let bob = h.app.doc.camera.eye().z - person.feet.z - h.app.general_settings.walk.eye_height;
        lowest = lowest.min(bob);
        assert!((-0.006000001..=1e-8).contains(&bob));
        assert_eq!(person.feet.z, 0.);
    }
    assert!(lowest < -0.002);
    h.frame(vec![event(false)], egui::Modifiers::NONE);
    let feet = h.app.walk.person.as_ref().unwrap().feet;
    for _ in 0..120 { h.frame(vec![], egui::Modifiers::NONE); }
    assert_eq!(h.app.walk.person.as_ref().unwrap().feet, feet);
    assert!((h.app.doc.camera.eye().z - h.app.general_settings.walk.eye_height).abs() < 1e-8);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn walk_mouse_look_needs_no_button_uses_raw_motion_and_releases_capture() {
    let mut h = Harness::new();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    let original = h.app.doc.camera.clone();
    h.app.set_tool(Tool::Walk);
    h.frame(vec![], egui::Modifiers::NONE);
    let pos = h.at(DVec3::ZERO);
    let placed = h.click(pos);
    assert!(window_commands(&placed).contains(&egui::ViewportCommand::CursorVisible(false)));
    let eye = h.app.doc.camera.eye();
    let yaw = h.app.doc.camera.yaw;
    h.frame(vec![egui::Event::PointerMoved(pos + egui::vec2(10., -5.))], egui::Modifiers::NONE);
    assert!(!h.ctx.input(|i| i.pointer.any_down()));
    assert!((h.app.doc.camera.yaw - yaw + 0.0455).abs() < 1e-8);
    assert!((h.app.doc.camera.pitch + 0.02275).abs() < 1e-8);
    assert!(h.app.doc.camera.eye().abs_diff_eq(eye, 1e-8));
    let yaw = h.app.doc.camera.yaw;
    let pitch = h.app.doc.camera.pitch;
    // Absolute and raw events often arrive together. Count raw motion once.
    h.frame(vec![egui::Event::PointerMoved(pos + egui::vec2(300., 100.)),
        egui::Event::MouseMoved(egui::vec2(12., 6.))], egui::Modifiers::NONE);
    assert!((h.app.doc.camera.yaw - yaw + 0.0546).abs() < 1e-8);
    assert!((h.app.doc.camera.pitch - pitch - 0.0273).abs() < 1e-8);
    let yaw = h.app.doc.camera.yaw;
    h.frame(vec![egui::Event::MouseMoved(egui::vec2(12., 0.))], egui::Modifiers::NONE);
    assert!((h.app.doc.camera.yaw - yaw + 0.0546).abs() < 1e-8);
    let before_dialog = h.app.doc.camera.clone();
    h.app.settings_open = true;
    let paused = h.frame(vec![egui::Event::MouseMoved(egui::vec2(100., 100.))], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, before_dialog);
    assert!(window_commands(&paused).contains(&egui::ViewportCommand::CursorVisible(true)));
    h.app.settings_open = false;
    h.frame(vec![], egui::Modifiers::NONE);
    let exited = h.frame(vec![egui::Event::Key {
        key: Key::Escape, physical_key: None, pressed: true, repeat: false,
        modifiers: egui::Modifiers::NONE,
    }], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, original);
    assert_eq!(h.app.tool, Tool::Select);
    assert!(window_commands(&exited).contains(&egui::ViewportCommand::CursorGrab(egui::CursorGrab::None)));
    assert!(window_commands(&exited).contains(&egui::ViewportCommand::CursorVisible(true)));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn seated_mouse_look_without_buttons_keeps_eye_fixed_and_yaw_within_180_degrees() {
    let mut h = Harness::new();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    h.app.set_tool(Tool::Walk);
    h.frame(vec![], egui::Modifiers::NONE);
    h.click(h.at(DVec3::ZERO));
    h.frame(vec![], egui::Modifiers::ALT);
    let eye = h.app.doc.camera.eye();
    let center = h.app.doc.camera.yaw;
    h.frame(vec![egui::Event::MouseMoved(egui::vec2(1000., 0.))], egui::Modifiers::NONE);
    assert!((h.app.doc.camera.yaw - center + std::f64::consts::FRAC_PI_2).abs() < 1e-8);
    assert!(h.app.doc.camera.eye().abs_diff_eq(eye, 1e-8));
    h.frame(vec![egui::Event::MouseMoved(egui::vec2(-2000., 0.))], egui::Modifiers::NONE);
    assert!((h.app.doc.camera.yaw - center - std::f64::consts::FRAC_PI_2).abs() < 1e-8);
    assert!(h.app.doc.camera.eye().abs_diff_eq(eye, 1e-8));
}

#[test]
fn walk_places_eye_on_a_face_and_movement_keys_do_not_edit() {
    let mut h = Harness::new();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    let original_camera = h.app.doc.camera.clone();
    h.app.set_tool(Tool::Walk);
    assert_eq!(h.app.tool, Tool::Walk);
    assert!(h.app.walk.person.is_none());
    h.click(h.at(DVec3::ZERO));
    assert!(h.app.walk.person.is_some());
    assert!((h.app.doc.camera.eye().z - h.app.general_settings.walk.eye_height).abs() < 1e-8);
    assert_eq!(h.app.doc.camera.projection, benchup_core::Projection::Perspective);
    let model = serde_json::to_string(&h.app.doc.model).unwrap();
    let start = h.app.doc.camera.eye();
    for key in [Key::W, Key::A, Key::S, Key::D, Key::ArrowUp, Key::ArrowLeft, Key::ArrowDown, Key::ArrowRight, Key::Space] {
        h.key(key);
        assert_eq!(h.app.tool, Tool::Walk);
    }
    assert_ne!(h.app.doc.camera.eye(), start);
    assert_eq!(serde_json::to_string(&h.app.doc.model).unwrap(), model);
    assert!(h.app.doc.history.is_empty());
    h.key(Key::Escape);
    assert_eq!(h.app.tool, Tool::Select);
    assert!(h.app.walk.person.is_none());
    assert_eq!(h.app.doc.camera, original_camera);
}

#[test]
fn leaving_design_exits_walk_and_prevents_reentry() {
    for section in [
        MainSection::Joinery,
        MainSection::Shaping,
        MainSection::CutList,
    ] {
        let mut h = Harness::new();
        crate::test_ui::add_part(&mut h.app.doc.model);
        let original_camera = h.app.doc.camera.clone();
        h.app.set_tool(Tool::Walk);
        h.click(h.at(DVec3::Y * 0.2));
        assert!(h.app.walk.person.is_some());
        let tab = accessible_control_position(&mut h, section.label());
        let output = h.click(tab);
        assert_eq!(h.app.main_section, section);
        assert_ne!(h.app.tool, Tool::Walk);
        assert!(h.app.walk.person.is_none());
        assert!(window_commands(&output).contains(&egui::ViewportCommand::CursorVisible(true)));

        let current_tool = h.app.tool;
        h.app.set_tool(Tool::Walk);
        assert_eq!(h.app.tool, current_tool);

        h.app.switch_main_section(MainSection::Design, &h.ctx);
        assert_eq!(h.app.doc.camera, original_camera);
        h.app.set_tool(Tool::Walk);
        assert_eq!(h.app.tool, Tool::Walk);
    }
}

#[test]
fn walk_click_in_empty_space_places_feet_at_the_ground_point() {
    let mut h = Harness::new();
    let point = DVec3::new(0.7, -0.4, 0.);
    for projection in [
        benchup_core::Projection::Perspective,
        benchup_core::Projection::Parallel,
    ] {
        h.app.doc.camera.set_standard_view(benchup_core::StandardView::Iso);
        h.app.doc.camera.projection = projection;
        h.app.set_tool(Tool::Walk);
        h.frame(vec![], egui::Modifiers::NONE);
        h.click(h.at(point));

        let person = h.app.walk.person.as_ref().unwrap();
        assert!(person.grounded);
        assert_eq!(person.feet.z, 0.);
        assert!(person.feet.abs_diff_eq(point, 1e-5));
        let eye = point + DVec3::Z * h.app.general_settings.walk.eye_height;
        assert!(h.app.doc.camera.eye().abs_diff_eq(eye, 1e-5));
        h.key(Key::Escape);
    }
}

#[test]
fn walk_exit_restores_original_camera_for_each_session() {
    let mut h = Harness::new();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    for projection in [benchup_core::Projection::Parallel, benchup_core::Projection::Perspective] {
        h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
        h.app.doc.camera.projection = projection;
        h.app.doc.camera.fov = 60_f64.to_radians();
        h.app.fit(&h.ctx);
        let original = h.app.doc.camera.clone();
        h.app.set_tool(Tool::Walk);
        h.click(h.at(DVec3::ZERO));
        h.key(Key::W);
        assert_ne!(h.app.doc.camera, original);
        h.app.exit_walk(&h.ctx);
        assert_eq!(h.app.tool, Tool::Select);
        assert!(h.app.walk.person.is_none());
        assert_eq!(h.app.doc.camera, original);
        // Canceling placement also leaves the original view intact.
        h.app.set_tool(Tool::Walk);
        h.key(Key::Escape);
        assert_eq!(h.app.doc.camera, original);
    }
}

#[test]
fn walk_alt_sits_once_per_press_and_locks_movement_and_jumping() {
    let mut h = Harness::new();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    h.app.set_tool(Tool::Walk);
    h.frame(vec![], egui::Modifiers::NONE);
    h.click(h.at(DVec3::ZERO));
    h.frame(vec![], egui::Modifiers::ALT);
    assert!(h.app.walk.person.as_ref().unwrap().sitting);
    let seated = h.app.doc.camera.eye();
    h.frame(vec![], egui::Modifiers::ALT);
    assert!(h.app.walk.person.as_ref().unwrap().sitting);
    h.key(Key::W);
    h.key(Key::Space);
    assert_eq!(h.app.doc.camera.eye(), seated);
    h.frame(vec![], egui::Modifiers::ALT);
    assert!(!h.app.walk.person.as_ref().unwrap().sitting);
    assert!((h.app.doc.camera.eye().z - h.app.general_settings.walk.eye_height).abs() < 1e-8);
}

#[test]
fn walk_rejects_walls_pauses_for_settings_and_revalidates_dimensions() {
    let mut h = Harness::new();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(0., -4., 0.), DVec3::new(0., 4., 0.),
        DVec3::new(0., 4., 4.), DVec3::new(0., -4., 4.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Right);
    h.app.fit(&h.ctx);
    h.app.set_tool(Tool::Walk);
    h.frame(vec![], egui::Modifiers::NONE);
    h.click(h.at(DVec3::new(0., 0., 2.)));
    assert!(h.app.walk.person.is_none());
    assert!(h.app.notice.as_ref().unwrap().text.contains("floor"));

    h.app.doc.model = Model::default();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    h.click(h.at(DVec3::ZERO));
    assert!(h.app.walk.person.is_some());
    let before = h.app.doc.camera.clone();
    h.app.settings_open = true;
    h.key(Key::W);
    assert_eq!(h.app.doc.camera, before);
    h.app.settings_open = false;
    h.app.general_settings.walk.width = 0.7;
    h.app.general_settings.walk.eye_height = 1.8;
    h.frame(vec![], egui::Modifiers::NONE);
    assert!(h.app.walk.person.is_some());
    assert!((h.app.doc.camera.eye().z - 1.8).abs() < 1e-8);
    h.app.fit(&h.ctx);
    let fitted = h.app.doc.camera.clone();
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Select);
    assert_eq!(h.app.doc.camera, fitted);
}

#[test]
fn grain_tool_anchors_on_a_part_and_uses_the_axis_locked_preview() {
    let mut h = Harness::new();
    h.size.y = 2400.;
    let model = &mut h.app.doc.model;
    properties_outline(model, &[DVec3::ZERO, DVec3::X * 4., DVec3::new(4., 4., 0.), DVec3::Y * 4.]);
    let part = model.make_object(&model.selectable_entities(), false, "Part").unwrap();
    model.add_edge(DVec3::Y * 5., DVec3::new(4., 5., 0.)).unwrap();
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    h.app.selected = BTreeSet::from([part]);
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.set_tool(Tool::GrainDirection);
    assert_eq!(h.app.tool, Tool::GrainDirection);

    h.click(h.at(DVec3::new(2., 5., 0.)));
    assert!(h.app.grain_anchor.is_none());
    h.click(h.at(DVec3::new(2., 2., 0.)));
    let anchor = h.app.grain_anchor.as_ref().unwrap();
    assert_eq!(anchor.part, part);
    assert!(anchor.point.abs_diff_eq(DVec3::new(2., 2., 0.), 1e-5));
    assert_eq!(h.app.doc.model.objects[&part].grain_axis(), None);

    h.key(Key::ArrowRight);
    let end = h.at(DVec3::new(3.5, 3.2, 0.));
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    assert_eq!(h.app.grain_preview(), Some((part, DVec3::X)));
    assert_eq!(h.app.doc.model.objects[&part].grain_axis(), None);
    h.click(end);
    assert_eq!(h.app.doc.model.objects[&part].grain_axis(), Some(DVec3::X));
    assert!(h.app.grain_anchor.is_none());
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Clear"));
    assert_eq!(h.app.doc.model.objects[&part].grain_axis(), None);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.objects[&part].grain_axis(), Some(DVec3::X));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.objects[&part].grain_axis(), None);
}

#[test]
fn grain_tool_previews_and_edits_multiple_selected_parts_in_one_step() {
    let mut h = Harness::new();
    h.size.y = 2400.;
    let model = &mut h.app.doc.model;
    let edge = model.add_edge(DVec3::ZERO, DVec3::X * 4.).unwrap();
    let first = model.make_object(&BTreeSet::from([edge]), true, "First").unwrap();
    let copy = model.copy_entities(&BTreeSet::from([first]));
    let pivot = DVec3::X * 6.;
    let peer = *model.paste_entities(&copy, pivot).first().unwrap();
    model.rotate_selection(&BTreeSet::from([peer]), pivot, DVec3::Z, 90.).unwrap();
    let edge = model.add_edge(DVec3::Y * 6., DVec3::new(4., 6., 0.)).unwrap();
    let group = model.make_object(&BTreeSet::from([edge]), false, "Separate").unwrap();
    let loose = model.add_edge(DVec3::Y * 8., DVec3::new(4., 8., 0.)).unwrap();
    let selection = BTreeSet::from([first, peer, group, loose]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    h.app.selected = selection.clone();

    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.set_tool(Tool::GrainDirection);
    h.click(h.at(DVec3::new(2., 0., 0.)));
    assert_eq!(h.app.selected, selection);
    h.key(Key::ArrowRight);
    let end = h.at(DVec3::new(3.5, 1., 0.));
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    let preview = h.app.grain_preview_axes();
    assert_eq!(preview.len(), 3);
    assert_eq!(preview[&first], DVec3::X);
    assert_eq!(preview[&group], DVec3::X);
    assert!(preview[&peer].abs_diff_eq(DVec3::Y, 1e-9));

    h.click(end);
    assert_eq!(h.app.selected, selection);
    let assigned = h.app.doc.model.clone();
    for (part, axis) in preview {
        assert!(assigned.objects[&part].world_grain_axis().unwrap().abs_diff_eq(axis, 1e-9));
    }
    assert_eq!(h.app.doc.history.position(), 1);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Clear"));
    assert!(h.app.doc.model.objects.values().all(|part| part.grain_axis().is_none()));
    assert_eq!(h.app.doc.history.position(), 2);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, assigned);
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.objects.values().all(|part| part.grain_axis().is_none()));
}

#[test]
fn view_menu_stays_open_while_toggling_display_preferences() {
    let mut h = Harness::new();
    assert!(!h.app.doc.display.grain_direction);
    assert!(h.app.doc.display.tool_tooltips);
    let selected_dimensions = h.app.doc.display.selected_dimensions;
    let output = h.open_main_menu_section("View");
    h.click(menu_text_position(&output, "Show Grain Direction"));
    assert!(h.app.doc.display.grain_direction);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&output, tr!("sidebar.selected_dimensions")));
    assert_ne!(h.app.doc.display.selected_dimensions, selected_dimensions);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let output = h.click(menu_text_position(&output, tr!("app.show_tool_tooltips")));
    assert!(!h.app.doc.display.tool_tooltips);
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape, egui::Shape::Text(text) if text.galley.job.text == Tool::Select.instructions()
    )));
    assert!(egui::Popup::is_any_open(&h.ctx));
    assert!(!h.app.project.modified);
    assert!(h.app.doc.history.is_empty());

    h.click(h.app.viewport.center());
    assert!(!egui::Popup::is_any_open(&h.ctx));
}

#[test]
fn grain_tool_can_anchor_on_an_edge_of_another_part_and_cancel() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let edge = model.add_edge(DVec3::ZERO, DVec3::X * 4.).unwrap();
    let first = model.make_object(&BTreeSet::from([edge]), false, "First").unwrap();
    let edge = model.add_edge(DVec3::Y * 2., DVec3::new(4., 2., 0.)).unwrap();
    let second = model.make_object(&BTreeSet::from([edge]), false, "Second").unwrap();
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    h.app.selected = BTreeSet::from([first]);
    h.app.set_tool(Tool::GrainDirection);
    h.frame(vec![], egui::Modifiers::NONE);

    h.click(h.at(DVec3::new(2., 2., 0.)));
    let anchor = h.app.grain_anchor.as_ref().unwrap();
    assert_eq!(anchor.part, second);
    assert_eq!(anchor.point, DVec3::new(2., 2., 0.));
    assert_eq!(h.app.selected, BTreeSet::from([second]));
    h.key(Key::Escape);
    assert!(h.app.grain_anchor.is_none());
    assert_eq!(h.app.tool, Tool::GrainDirection);
    assert!(h.app.doc.history.is_empty());
}

#[path = "lath_tests.rs"]
mod lath_tests;
#[path = "square_tests.rs"]
mod square_tests;
#[path = "compass_tool_tests.rs"]
mod compass_tool_tests;
#[path = "construction_guide_tests.rs"]
mod construction_guides;
#[path = "axis_lock_tests.rs"]
mod axis_locks;
#[path = "rotate_tool_tests.rs"]
mod rotate_tool;
#[path = "scale_tool_tests.rs"]
mod scale_tool;
#[path = "offset_tool_tests.rs"]
mod offset_tool;
#[path = "push_pull_tool_tests.rs"]
mod push_pull_tool;
#[path = "modeling_anchor_tests.rs"]
mod modeling_anchors;

#[path = "compass_tests.rs"]
mod compass;
#[path = "context_menu_tests.rs"]
mod context_menus;
#[path = "menu_tests.rs"]
mod menus;
#[path = "menu_visual_tests.rs"]
mod menu_visuals;
#[path = "drawing_inference_tests.rs"]
mod drawing_inference;
#[path = "feature_audit_tests.rs"]
mod feature_audit;
#[path = "feature_suggestion_tests.rs"]
mod feature_suggestion;
#[path = "grid_tests.rs"]
mod grid_snapping;
#[path = "viewport_menu_tests.rs"]
mod viewport_menus;
#[path = "fit_selection_tests.rs"]
mod fit_selection;
#[path = "outliner_drag_tests.rs"]
mod outliner_drag;
#[path = "precision_tests.rs"]
mod precision_input;
#[path = "self_snap_tests.rs"]
mod self_snapping;
#[path = "release_notes_tests.rs"]
mod release_notes;
#[path = "rendering_tests.rs"]
mod rendering;
#[path = "text_tools_tests.rs"]
mod text_tools;
#[path = "selection_click_tests.rs"]
mod selection_click;

/// World-space precision of a point that round-trips through `Harness::at`.
/// Pointer positions are `f32` pixels, so at the default camera one rounding
/// step of a viewport coordinate (about 6e-5 px) already moves the unprojected
/// point by about 1e-6 m. Exact geometric results stay at 1e-6; only values
/// read back from a simulated pointer use this tolerance.
const POINTER_EPSILON: f64 = 1e-5;

struct Harness {
    ctx: egui::Context,
    app: BenchUpApp,
    time: f64,
    size: Vec2,
    maximized: bool,
    /// Collected only for GPU captures; interaction tests discard them.
    textures: Option<egui::TexturesDelta>,
}

#[path = "arc_tool_tests.rs"]
mod arc_tool_tests;
#[path = "sketch_tool_tests.rs"]
mod sketch_tool_tests;
impl Harness {
    fn new() -> Self {
        Self::with_textures(None)
    }

    fn with_assembly_sheet() -> Self {
        let mut h = Self::new();
        h.app.doc.drawings = drawings::assembly_set();
        h
    }

    fn with_textures(textures: Option<egui::TexturesDelta>) -> Self {
        let ctx = egui::Context::default();
        // egui reports the host platform by default, which makes Ctrl/Option
        // modifiers and shortcut labels differ between macOS and Linux runs.
        // Tests that cover macOS behaviour select it explicitly.
        ctx.set_os(egui::os::OperatingSystem::Nix);
        apply(&ctx);
        // Keep UI interaction fixtures settled and all picker choices visible.
        ctx.style_mut_of(ctx.theme(), |style| {
            style.animation_time = 0.;
            style.spacing.combo_height = 1000.;
        });
        let mut harness = Self {
            ctx,
            app: BenchUpApp::with_document(Document::default(), None, true),
            time: 0.,
            size: egui::vec2(1440., 900.),
            maximized: false,
            textures,
        };
        // Interaction tests use an explicit, expanded legacy workspace so
        // control access and cached row positions do not depend on defaults.
        // Fresh-layout defaults and restoration have separate preference tests.
        use sidebar::InspectorSection::*;
        let order = [
            Outliner,
            EntityInfo,
            TimeCostEstimates,
            Materials,
            History,
            Router,
            Joints,
            MaterialEstimate,
        ];
        harness.app.inspector_order = order;
        harness.app.inspector_layout = sidebar::InspectorLayout::right_only(&order);
        for key in ["outliner", "entity_info",
            "time_cost_estimates", "materials", "history"] {
            sidebar::set_section_open(&harness.ctx, key, true);
        }
        for key in ["joints", "material_estimate"] {
            sidebar::set_section_open(&harness.ctx, key, false);
        }
        harness.frame(vec![], egui::Modifiers::NONE);
        harness.frame(vec![], egui::Modifiers::NONE);
        harness
    }

    fn with_outliner() -> Self {
        let mut h = Self::new();
        h.app.inspector_layout =
            sidebar::InspectorLayout::right_only(&[sidebar::InspectorSection::Outliner]);
        h.frame(vec![], egui::Modifiers::NONE);
        h
    }

    fn open_viewport_display_menu(&mut self) -> egui::FullOutput {
        if !self.app.display_menu_open {
            let button = accessible_control_position(self, "Display");
            self.click(button);
        }
        let output = self.frame(vec![], egui::Modifiers::NONE);
        assert!(self.app.display_menu_open);
        output
    }

    fn open_viewport_units_menu(&mut self) -> egui::FullOutput {
        let button = accessible_control_position(self, "Units");
        self.click(button);
        let output = self.frame(vec![], egui::Modifiers::NONE);
        assert!(self.app.units_menu_open);
        output
    }

    fn frame(
        &mut self,
        mut events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        self.frame_events(events)
    }
    // Replay backend events verbatim, without an artificial modifier event.
    fn frame_events(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        self.time += 0.01;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .maximized = Some(self.maximized);
        let app = &mut self.app;
        app.raw_input_hook(&self.ctx, &mut input);
        let mut output = self
            .ctx
            .run_ui(input, |ui| app.ui(ui, &mut eframe::Frame::_new_kittest()));
        match &mut self.textures {
            Some(collected) => collected.append(std::mem::take(&mut output.textures_delta)),
            None => output.textures_delta.clear(),
        }
        output
    }
    fn pointer(
        &mut self,
        pos: Pos2,
        button: egui::PointerButton,
        pressed: bool,
        shift: bool,
    ) -> egui::FullOutput {
        let modifiers = egui::Modifiers {
            shift,
            ..Default::default()
        };
        self.pointer_with_modifiers(pos, button, pressed, modifiers)
    }
    fn pointer_with_modifiers(
        &mut self,
        pos: Pos2,
        button: egui::PointerButton,
        pressed: bool,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        self.frame(
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                },
            ],
            modifiers,
        )
    }
    fn click(&mut self, pos: Pos2) -> egui::FullOutput {
        self.pointer(pos, egui::PointerButton::Primary, true, false);
        self.pointer(pos, egui::PointerButton::Primary, false, false)
    }
    // A point on the logo in the leading button.
    const MAIN_MENU_BUTTON: Pos2 = egui::pos2(35., 32.);

    fn open_main_menu(&mut self) -> egui::FullOutput {
        self.frame(vec![], egui::Modifiers::NONE);
        self.click(Self::MAIN_MENU_BUTTON);
        self.frame(vec![], egui::Modifiers::NONE)
    }

    fn open_main_menu_section(&mut self, section: &str) -> egui::FullOutput {
        let menu = self.open_main_menu();
        self.click(menu_text_position(&menu, section));
        self.frame(vec![], egui::Modifiers::NONE)
    }
    fn at(&self, p: DVec3) -> Pos2 {
        self.app.viewport.min
            + pv(self
                .app
                .doc
                .camera
                .project(p, dv(self.app.viewport.size()))
                .unwrap())
    }
    fn key(&mut self, key: Key) {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![event(true)], egui::Modifiers::NONE);
        self.frame(vec![event(false)], egui::Modifiers::NONE);
    }
}

fn window_commands(output: &egui::FullOutput) -> &[egui::ViewportCommand] {
    &output.viewport_output[&egui::ViewportId::ROOT].commands
}

fn native_motion_burst(from: Pos2, to: Pos2, count: usize) -> Vec<egui::Event> {
    (1..=count)
        .flat_map(|i| {
            [
                egui::Event::PointerMoved(from.lerp(to, i as f32 / count as f32)),
                egui::Event::MouseMoved(egui::vec2(1., -1.)),
            ]
        })
        .collect()
}

#[test]
fn native_mouse_burst_batches_snapping_and_preserves_the_first_line_click() {
    let mut h = Harness::new();
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    h.app.set_tool(Tool::Line);
    let start = h.at(DVec3::ZERO);
    let end = h.at(DVec3::new(2., 1., 0.));
    let mut events = native_motion_burst(start - egui::vec2(30., 20.), start, 400);
    for pressed in [true, false] {
        events.push(egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    events.extend(native_motion_burst(start, end, 400));
    h.app.picking_preparations = 0;
    h.frame(events, egui::Modifiers::NONE);
    assert!(h.app.line_start.unwrap().length() < 1e-6);
    assert!(h.app.snap.unwrap().point.distance(DVec3::new(2., 1., 0.)) < 1e-6);
    assert!(h.app.doc.model.edges.is_empty());
    assert!(
        h.app.picking_preparations <= 4,
        "A motion burst must not cause a snap query per native mouse event: {}",
        h.app.picking_preparations
    );
    h.click(end);
    assert_eq!(h.app.doc.model.edges.len(), 1);
    let edge = h.app.doc.model.edges.values().next().unwrap();
    let (a, b) = h.app.doc.model.points(edge);
    assert!(a.length() < 1e-6);
    assert!(b.distance(DVec3::new(2., 1., 0.)) < 1e-6);
}

#[test]
fn selection_rectangle_tracks_native_motion_without_hover_picking() {
    let mut h = Harness::new();
    let edge = h.app.doc.model.add_edge(-DVec3::X, DVec3::X).unwrap();
    let from = h.app.viewport.min + Vec2::splat(10.);
    let to = h.app.viewport.max - Vec2::splat(10.);
    h.pointer(from, egui::PointerButton::Primary, true, false);
    h.app.hover = Some(edge);
    h.app.picking_preparations = 0;
    h.frame(native_motion_burst(from, to, 400), egui::Modifiers::NONE);
    assert_eq!(h.app.picking_preparations, 0);
    assert_eq!(h.app.gesture.as_ref().unwrap().last, to);
    assert_eq!(h.app.hover, None);
    assert!(h.app.selected.is_empty());
    h.pointer(to, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.selected, BTreeSet::from([edge]));
}

#[test]
fn native_mouse_deltas_do_not_discard_freehand_samples() {
    let mut h = Harness::new();
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    h.app.set_tool(Tool::Freehand);
    let start = h.app.viewport.center();
    let end = start + egui::vec2(180., -60.);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(native_motion_burst(start, end, 20), egui::Modifiers::NONE);
    assert!(h.app.drawing.as_ref().unwrap().points.len() > 5);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert!(h.app.doc.model.edges.len() > 5);
}

#[test]
fn erase_and_freehand_hover_batch_motion_until_a_stroke_starts() {
    for tool in [Tool::Erase, Tool::Freehand] {
        let mut h = Harness::new();
        let edge = h.app.doc.model.add_edge(-DVec3::X, DVec3::X).unwrap();
        let before = h.app.doc.model.clone();
        h.app.set_tool(tool);
        let target = h.at(DVec3::ZERO);
        h.app.picking_preparations = 0;
        h.frame(
            native_motion_burst(target - egui::vec2(100., 50.), target, 400),
            egui::Modifiers::NONE,
        );
        assert!(
            (1..=2).contains(&h.app.picking_preparations),
            "{tool:?}: a motion burst must use bounded picking work across UI layout passes: {}",
            h.app.picking_preparations,
        );
        assert_eq!(h.app.hover, Some(edge), "{tool:?}");
        assert!(h.app.gesture.is_none());
        assert!(h.app.drawing.is_none());
        assert_eq!(h.app.doc.model, before);
    }
}

#[test]
fn erase_stroke_keeps_intermediate_motion_when_the_pointer_returns_to_its_start() {
    let mut h = Harness::new();
    let edge = h.app.doc.model.add_edge(-DVec3::X, DVec3::X).unwrap();
    let before = h.app.doc.model.clone();
    h.app.set_tool(Tool::Erase);
    let start = h.at(-DVec3::Y * 2.);
    let across = h.at(DVec3::Y * 2.);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    let mut events = native_motion_burst(start, across, 10);
    events.extend(native_motion_burst(across, start, 10));
    h.frame(events, egui::Modifiers::NONE);
    let GestureKind::Erase { ids } = &h.app.gesture.as_ref().unwrap().kind else {
        panic!("The erase stroke should remain active until release");
    };
    assert_eq!(ids, &BTreeSet::from([edge]));
    assert_eq!(h.app.doc.model, before);
    h.pointer(start, egui::PointerButton::Primary, false, false);
    assert!(h.app.doc.model.edges.is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn toolbar_window_actions_remain_accessible_at_minimum_width() {
    for width in [1440., 800.] {
        for (offset, maximized, command) in [
            (34., false, egui::ViewportCommand::Close),
            (74., false, egui::ViewportCommand::Maximized(true)),
            (74., true, egui::ViewportCommand::Maximized(false)),
            (114., false, egui::ViewportCommand::Minimized(true)),
        ] {
            let mut h = Harness::new();
            h.size.x = width;
            h.maximized = maximized;
            h.frame(vec![], egui::Modifiers::NONE);
            h.frame(vec![], egui::Modifiers::NONE);
            let output = h.click(egui::pos2(width - offset, 32.));
            assert_eq!(window_commands(&output), &[command], "width {width}");
            assert!(h.app.doc.model.edges.is_empty());
        }
    }
}

#[test]
fn theme_toggle_applies_before_the_next_frame() {
    let mut h = Harness::new();
    h.ctx.set_theme(egui::Theme::Light);
    for (label, before, after) in [
        ("Switch to dark mode", egui::Theme::Light, egui::Theme::Dark),
        ("Switch to light mode", egui::Theme::Dark, egui::Theme::Light),
    ] {
        let button = accessible_control_position(&mut h, label);
        h.click(button);
        assert_eq!(h.ctx.theme(), before);

        let output = h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(h.ctx.theme(), after);
        let toolbar_fill = crate::color_theme::Surfaces::new(Appearance::of(&h.ctx)).header;
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect.width() == h.size.x && (rect.rect.height() - APP_BAR_HEIGHT).abs() <= 1.
                    && rect.fill == toolbar_fill)
        }));
    }
}

#[test]
fn settings_switch_and_navigation_tabs_respond_to_clicks() {
    let mut h = Harness::new();
    h.app.settings_open = true;
    let autosave = h.app.general_settings.autosave;
    let mut select = |label: &str| {
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, label));
    };
    select(tr!("settings.autosave_project_locally"));
    select(tr!("settings.navigation"));
    select(tr!("settings.3d_mouse"));
    select(tr!("settings.walking_person"));
    assert_ne!(h.app.general_settings.autosave, autosave);
    assert!(h.app.general_settings.walking_tab);
    assert_eq!(
        h.app.general_settings.navigation_type,
        settings::NavigationType::SpaceMouse
    );
}

#[test]
fn choosing_a_theme_in_settings_recolors_only_its_mode_from_the_next_frame() {
    use ColorTheme::{BenchUp, Original};
    let mut h = Harness::new();
    for (label, light, dark) in [
        (tr!("settings.dark_theme"), Original, BenchUp),
        (tr!("settings.light_theme"), BenchUp, Original),
    ] {
        h.app.general_settings.light_theme = Original;
        h.app.general_settings.dark_theme = Original;
        h.ctx.set_theme(egui::Theme::Light);
        h.app.settings_open = true;
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let row = text_position(&output, label);
        let area = Rect::from_x_y_ranges(egui::Rangef::EVERYTHING, row.y..=row.y + 105.);
        for choice in ColorTheme::ALL {
            text_position_in(&output, choice.label(), area);
        }
        // The preview and its caption share a single click target.
        let caption = text_position_in(&output, BenchUp.label(), area);
        h.click(caption - egui::vec2(0., 30.));
        assert_eq!(h.app.general_settings.color_themes(), ColorThemes { light, dark });
        // Close the gallery before checking for stale colors, since it intentionally
        // displays the other palettes too.
        h.app.settings_open = false;

        for (mode, dark, theme) in
            [(egui::Theme::Light, false, light), (egui::Theme::Dark, true, dark)]
        {
            h.ctx.set_theme(mode);
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let fills: BTreeSet<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) => Some(rect.fill.to_array()),
                    _ => None,
                })
                .collect();
            let other = if theme == BenchUp { Original } else { BenchUp };
            let [current, other] = [theme, other].map(|theme| Appearance { theme, dark });
            let [r, g, b] =
                crate::environment::for_theme(&h.app.doc.display, current).background;
            let expected = [
                Surfaces::new(current).header,
                Palette::new(current).paper,
                Color32::from_rgb(r, g, b),
            ];
            for fill in expected {
                assert!(fills.contains(&fill.to_array()), "{current:?}: {fill:?}");
            }
            // Other roles can share a value between themes; panels never do.
            let stale = Palette::new(other).paper;
            assert!(!fills.contains(&stale.to_array()), "{current:?}: {stale:?}");
        }
    }
}

#[test]
fn illustrated_empty_workspace_actions_preserve_the_project() {
    for (section, heading) in [
        (MainSection::Design, tr!("empty.design")),
        (MainSection::Joinery, tr!("empty.joinery")),
        (MainSection::Shaping, tr!("empty.shaping")),
        (MainSection::Assembly, tr!("empty.hardware")),
        (MainSection::Estimate, tr!("empty.estimate")),
        (MainSection::Drawings, tr!("empty.drawings_model")),
        (MainSection::Cnc, tr!("cnc.empty")),
    ] {
        let mut h = Harness::new();
        if section == MainSection::Drawings {
            h.app.doc.drawings.sheets.push(Default::default());
        }
        h.app.switch_main_section(section, &h.ctx);
        h.frame(vec![], egui::Modifiers::NONE);
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let draw = section == MainSection::Design;
        let label = if draw { tr!("app.draw_rectangle") } else { tr!("empty.design_action") };
        if section == MainSection::Shaping {
            assert!(text_position(&frame, tr!("empty.edges")).x > h.app.viewport.right());
        }
        let button = text_position(&frame, label);
        assert!(text_position(&frame, heading).y < button.y, "{section:?}");
        h.click(button);
        assert_eq!(h.app.main_section, MainSection::Design, "{section:?}");
        if draw {
            assert_eq!(h.app.tool, Tool::Rectangle);
            let after = h.frame(vec![], egui::Modifiers::NONE);
            assert!(find_text_position(&after, heading).is_none());
        }
        assert!(!h.app.project.modified, "{section:?}");
    }
}

#[test]
fn illustrated_empty_drawings_wait_for_the_first_sheet() {
    let mut h = Harness::new();
    h.app.switch_main_section(MainSection::Drawings, &h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&frame, tr!("empty.drawings"));
    text_position(&frame, tr!("drawings.add"));
    assert!(h.app.doc.drawings.sheets.is_empty());
    assert!(!h.app.project.modified);
}

#[test]
fn illustrated_empty_sheet_and_first_view_use_drawing_history() {
    let mut h = Harness::new();
    ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::ONE);
    h.app.switch_main_section(MainSection::Drawings, &h.ctx);
    for label in [tr!("drawings.add"), tr!("drawings.blank"), tr!("empty.add_view"), crate::screenshots::view_labels()[1]] {
        h.frame(vec![], egui::Modifiers::NONE);
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        if label == tr!("drawings.add") {
            text_position(&frame, tr!("empty.sheets"));
        }
        h.click(text_position(&frame, label));
    }
    assert_eq!(h.app.doc.drawings.sheets.len(), 1);
    assert_eq!(h.app.doc.drawings.sheets[0].blocks.as_ref().unwrap().len(), 1);
    h.app.undo_drawing(&h.ctx, false);
    assert!(h.app.doc.drawings.sheets[0].blocks.as_ref().unwrap().is_empty());
    h.app.undo_drawing(&h.ctx, false);
    assert!(h.app.doc.drawings.sheets.is_empty());
}

#[test]
fn illustrated_empty_tabs_open_in_full_and_compact_layouts() {
    for width in [1440., 800.] {
        let mut h = Harness::new();
        h.size.x = width;
        h.ctx.enable_accesskit();
        h.frame(vec![], egui::Modifiers::NONE);
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let nodes = frame.platform_output.accesskit_update.unwrap().nodes;
        let mut previous_right = 0.;
        let planning_order = [
            MainSection::CutList, MainSection::Estimate, MainSection::Drawings, MainSection::Cnc,
        ];
        for section in MainSection::NUMBERED.into_iter().chain(planning_order) {
            let (_, node) = nodes.iter().find(|(_, node)| {
                node.label() == Some(section.label()) && node.bounds().is_some_and(|r| r.y1 <= 64.)
            }).unwrap_or_else(|| panic!("Missing {section:?} at {width}"));
            assert!(!node.is_disabled(), "{section:?} at {width}");
            let bounds = node.bounds().unwrap();
            assert!(bounds.x0 >= previous_right, "{section:?} out of order at {width}");
            previous_right = bounds.x1;
            h.click(egui::pos2(((bounds.x0 + bounds.x1) * 0.5) as f32, 32.));
            assert_eq!(h.app.main_section, section);
        }
        crate::test_ui::add_part(&mut h.app.doc.model);
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let nodes = frame.platform_output.accesskit_update.unwrap().nodes;
        for section in MainSection::PLANNING {
            assert!(nodes.iter().any(|(_, node)| node.label() == Some(section.label())
                && !node.is_disabled() && node.bounds().is_some_and(|r| r.y1 <= 64.)));
        }
    }
}

#[test]
fn illustrated_empty_planning_keeps_geometry_and_local_history() {
    let mut h = Harness::new();
    h.app.doc.model.add_guide(DVec3::ZERO, Some(DVec3::Y)).unwrap();
    h.app.prepare_cut_report(CutReport::CuttingPlan, &h.ctx);
    assert_eq!(h.app.main_section, MainSection::CutList);
    h.app.switch_main_section(MainSection::Design, &h.ctx);
    properties_outline(&mut h.app.doc.model, &[DVec3::ZERO, DVec3::X, DVec3::Y]);
    let face = *h.app.doc.model.faces.keys().next().unwrap();
    h.app.selected.insert(face);
    for section in MainSection::PLANNING {
        h.app.switch_main_section(section, &h.ctx);
        assert_eq!(h.app.main_section, section);
    }
    h.app.switch_main_section(MainSection::Design, &h.ctx);
    assert!(h.app.selected.contains(&face));
    let part = crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.outliner_filter = "no matches".into();
    h.app.parts_grouping = PartsGrouping::Tags;
    h.app.selected.clear();
    h.app.doc.model.hidden.insert(part);
    for section in MainSection::PLANNING {
        h.app.switch_main_section(section, &h.ctx);
        assert_eq!(h.app.main_section, section);
    }
    h.app.doc.model.hidden.remove(&part);
    h.app.selected.insert(part);
    h.app.erase_selected(&h.ctx);
    assert!(h.app.doc.model.objects.is_empty());
    assert_eq!(h.app.main_section, MainSection::Cnc);
    // Both workspaces have local undo stacks. Only explicit model history
    // navigation should replay the deletion while keeping the current stage.
    for section in [MainSection::Drawings, MainSection::Cnc] {
        h.app.switch_main_section(MainSection::Design, &h.ctx);
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.main_section, MainSection::Design);
        h.app.switch_main_section(section, &h.ctx);
        assert_eq!(h.app.main_section, section);
        let position = h.app.doc.history.position();
        h.app.undo(&h.ctx, true);
        assert_eq!(h.app.doc.history.position(), position);
        assert!(h.app.doc.model.objects.contains_key(&part));
        h.app.navigate_history(&h.ctx, position + 1);
        assert!(h.app.doc.model.objects.is_empty());
        assert_eq!(h.app.main_section, section);
    }
}

#[test]
fn app_bar_separates_numbered_workspaces_from_report_buttons() {
    for width in [1440., 800.] {
        let mut h = Harness::new();
        crate::test_ui::add_part(&mut h.app.doc.model);
        h.size.x = width;
        h.ctx.enable_accesskit();
        let first = h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let numbers: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.pos.y < 64. => {
                    text.galley.text().parse::<u8>().ok()
                }
                _ => None,
            })
            .collect();
        assert_eq!(numbers, [1, 2, 3, 4], "width {width}");
        let mut nodes = std::collections::BTreeMap::new();
        for frame in [first, output] {
            if let Some(update) = frame.platform_output.accesskit_update {
                nodes.extend(update.nodes);
            }
        }
        assert!(!nodes.values().any(|node| {
            node.label() == Some(MainSection::Plan.label())
                && node.bounds().is_some_and(|bounds| bounds.y1 <= 64.)
        }), "Plan should be hidden at width {width}");
        let mut previous_right = 0.;
        for label in ["Design", "Joinery", "Shaping", "Assembly", "Cut list", "Estimate", "Drawings"] {
            let (node, bounds) = nodes
                .values()
                .find_map(|node| {
                    let bounds = node.bounds()?;
                    (bounds.y1 <= 64. && node.label() == Some(label)).then_some((node, bounds))
                })
                .unwrap_or_else(|| panic!("Missing section {label} at width {width}"));
            assert!(!node.is_disabled(), "{label}");
            assert!(bounds.x0 >= previous_right, "{label}");
            if label == "Cut list" {
                assert!(
                    bounds.x0 - previous_right >= 20.,
                    "The two groups need a visible gap"
                );
            }
            previous_right = bounds.x1;
            // Compact tabs expand the active label. Check spacing on the
            // initial layout above, then click each tab at its current position.
            let frame = h.frame(vec![], egui::Modifiers::NONE);
            let bounds = frame.platform_output.accesskit_update.unwrap().nodes.into_iter()
                .find_map(|(_, node)| {
                    let bounds = node.bounds()?;
                    (bounds.y1 <= 64. && node.label() == Some(label)).then_some(bounds)
                })
                .unwrap_or_else(|| panic!("Missing section {label} at width {width}"));
            let center = egui::pos2(
                ((bounds.x0 + bounds.x1) / 2.) as f32,
                ((bounds.y0 + bounds.y1) / 2.) as f32,
            );
            let previous = h.app.main_section;
            h.click(center);
            if label == "Estimate" {
                assert_eq!(h.app.main_section, MainSection::Estimate);
                assert_eq!(h.app.viewport, Rect::NOTHING);
                let content = h.frame(vec![], egui::Modifiers::NONE);
                text_position(&content, tr!("estimate_page.breakdown"));
                text_position(&content, tr!("estimate_page.quote"));
                continue;
            }
            if label == "Drawings" {
                assert_eq!(h.app.main_section, MainSection::Drawings);
                assert_eq!(h.app.viewport, Rect::NOTHING);
                continue;
            }
            if label == "Shaping" {
                assert_eq!(h.app.main_section, MainSection::Shaping);
                assert!(h.app.viewport.is_positive());
                let content = h.frame(vec![], egui::Modifiers::NONE);
                text_position(&content, tr!("shaping.no_routes"));
                continue;
            }
            if label == "Assembly" {
                assert_eq!(h.app.main_section, MainSection::Assembly);
                assert!(h.app.viewport.is_positive());
                continue;
            }
            if label == "Joinery" {
                assert_eq!(h.app.main_section, MainSection::Joinery);
                assert!(h.app.viewport.is_positive());
                let content = h.frame(vec![], egui::Modifiers::NONE);
                text_position(&content, &tr!("joinery.wood_joinery").to_uppercase());
                continue;
            }
            if label == "Cut list" {
                assert_eq!(h.app.main_section, MainSection::CutList);
                assert!(h.app.project.workshop_labels_selection.is_none());
                assert_eq!(h.app.viewport, Rect::NOTHING);
                let tool = h.app.tool;
                h.click(egui::pos2(width / 2., 300.));
                h.key(Key::L);
                assert_eq!(h.app.tool, tool);
                let content = h.frame(vec![], egui::Modifiers::NONE);
                text_position(&content, tr!("cutting_view.empty_title"));
                text_position(&content, tr!("common.export_pdf"));
                let rotation = h.app.project.cutting_plan_layout.allow_rotation;
                h.click(text_position(&content, tr!("projects.allow_rotating_pieces_90_degrees")));
                assert_ne!(h.app.project.cutting_plan_layout.allow_rotation, rotation);
                assert!(!h.app.project.blocked());
                for (_, node) in content.platform_output.accesskit_update.unwrap().nodes {
                    if node.label() == Some("Design") {
                        let bounds = node.bounds().unwrap();
                        h.click(egui::pos2(((bounds.x0 + bounds.x1) * 0.5) as f32, 32.));
                        break;
                    }
                }
                assert_eq!(h.app.main_section, MainSection::Design);
                assert!(h.app.viewport.is_positive());
                continue;
            }
            assert!(window_commands(&h.click(center)).is_empty(), "{label}");
            assert_eq!(h.app.main_section, previous);
        }
    }
}

#[test]
fn drawings_preview_bar_navigates_and_zooms_without_editing_sheets() {
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    h.app.doc.name = "Desk".into();
    for title in ["Side panels", "Rack rails"] {
        h.app.doc.drawings.sheets.push(benchup_core::DrawingSheet {
            title: title.into(),
            ..Default::default()
        });
    }
    let drawings = h.app.doc.drawings.clone();
    let next = accessible_control_position(&mut h, tr!("drawings.next"));
    h.click(next);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(text_position(&frame, "Desk").y < APP_BAR_HEIGHT);
    assert!(text_position(&frame, "Side panels · Desk").y > APP_BAR_HEIGHT);
    let current_sheet = tr!(
        "drawings.sheet_position",
        current = 2,
        total = 3,
        title = "Side panels"
    );
    h.click(text_position(&frame, &current_sheet));
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&menu, "3 · Rack rails"));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(text_position(&frame, "Desk").y < APP_BAR_HEIGHT);
    assert!(text_position(&frame, "Rack rails · Desk").y > APP_BAR_HEIGHT);
    assert_eq!(h.app.doc.name, "Desk");
    let last_sheet = tr!(
        "drawings.sheet_position",
        current = 3,
        total = 3,
        title = "Rack rails"
    );
    assert!(find_text_position(&frame, &last_sheet).is_some());
    let previous = accessible_control_position(&mut h, tr!("drawings.previous"));
    h.click(previous);
    let zoom_in = accessible_control_position(&mut h, tr!("drawings.zoom_in"));
    h.click(zoom_in);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&frame, &current_sheet).is_some());
    h.click(text_position(&frame, "125%"));
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&menu, "200%"));
    let zoom_out = accessible_control_position(&mut h, tr!("drawings.zoom_out"));
    h.click(zoom_out);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&frame, "175%").is_some());
    h.click(text_position(&frame, tr!("drawings.fit_page")));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&frame, "100%").is_some());
    assert_eq!(h.app.doc.drawings, drawings);
    assert!(!h.app.project.modified);
}

fn drawing_submenu(h: &mut Harness, menu: &egui::FullOutput, title: &str) -> egui::FullOutput {
    let target = menu_text_position(menu, title);
    h.frame(vec![egui::Event::PointerMoved(target)], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE)
}

#[test]
fn drawings_general_tolerance_sidebar_edits_the_drawing_set_and_supports_undo() {
    let mut h = Harness::with_assembly_sheet();
    h.size = egui::vec2(1540., 1350.);
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    let original = h.app.doc.drawings.clone();
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let length = text_position(&frame, tr!("app.length"));
    let none = text_position(&frame, tr!("common.none"));
    assert!((length.y - none.y).abs() < 8.);
    h.click(none);
    let popup = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&popup, tr!("drawings.tolerance_symmetric")));
    assert_eq!(h.app.doc.drawings.tolerances.length, Some(benchup_core::document::DrawingTolerance::Symmetric(0.0005)));
    assert_eq!(h.app.doc.drawings.tolerances.angle, None);
    assert_eq!(h.app.doc.drawings.sheets, original.sheets);
    assert!(h.app.project.modified);
    let modified = h.app.doc.drawings.clone();
    h.app.undo_drawing(&h.ctx, false);
    assert_eq!(h.app.doc.drawings, original);
    h.app.undo_drawing(&h.ctx, true);
    assert_eq!(h.app.doc.drawings, modified);
}

#[test]
fn drawings_annotation_tools_are_directly_available_without_sheet_edits() {
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    let original = h.app.doc.drawings.clone();
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&frame, tr!("drawings.navigate")).is_none());
    assert!(find_text_position(&frame, tr!("drawings.annotate")).is_none());
    for removed in [tr!("drawings.drag_grid"), tr!("drawings.part_indicators"), tr!("sidebar.dimensions")] {
        assert!(find_text_position(&frame, removed).is_none());
    }
    // A line group has no face for a part indicator. A solid adds a
    // real Dimensions column to the parts table on the drawing itself.
    let unavailable = accessible_control_position(&mut h, tr!("drawings.part_indicator"));
    h.click(unavailable);
    assert_eq!(serde_json::to_value(&h.app.drawings.preferences).unwrap()["drawing_tool"], "select");
    assert_eq!(original, h.app.doc.drawings);
    assert!(!h.app.project.modified);

    let mut h = Harness::with_assembly_sheet();
    ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    h.app.main_section = MainSection::Drawings;
    let original = h.app.doc.drawings.clone();
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    let select = accessible_control_position(&mut h, tr!("tools.select"));
    let indicator = accessible_control_position(&mut h, tr!("drawings.part_indicator"));
    assert!(select.x < indicator.x);
    h.click(indicator);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert_eq!(serde_json::to_value(&h.app.drawings.preferences).unwrap()["drawing_tool"], "part_indicator");
    h.click(select);
    assert_eq!(serde_json::to_value(&h.app.drawings.preferences).unwrap()["drawing_tool"], "select");
    let leader = accessible_control_position(&mut h, tr!("drawings.leader"));
    h.click(leader);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert_eq!(serde_json::to_value(&h.app.drawings.preferences).unwrap()["drawing_tool"], "leader");
    h.key(Key::Escape);
    assert_eq!(serde_json::to_value(&h.app.drawings.preferences).unwrap()["drawing_tool"], "select");
    assert_eq!(original, h.app.doc.drawings);
    assert!(!h.app.project.modified);
}

#[test]
fn drawings_wheel_pans_and_ctrl_zooms_only_the_sheet() {
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    let original = h.app.doc.drawings.clone();
    let point = egui::pos2(720., 390.);
    h.frame(vec![egui::Event::PointerMoved(point)], egui::Modifiers::NONE);
    let mut wheel = |modifiers: egui::Modifiers, delta: Vec2| {
        h.frame(vec![egui::Event::PointerMoved(point), egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            source: egui::MouseWheelSource::Wheel,
            phase: egui::TouchPhase::Move,
            modifiers,
            delta,
        }], modifiers);
        h.frame(vec![], egui::Modifiers::NONE);
        let prefs = serde_json::to_value(&h.app.drawings.preferences).unwrap();
        (prefs["zoom"].as_f64().unwrap(), serde_json::from_value::<Vec2>(prefs["pan"].clone()).unwrap())
    };
    let down = egui::vec2(0., -65.);
    let (zoom, vertical) = wheel(egui::Modifiers::NONE, down);
    assert_eq!(zoom, 100.);
    assert!(vertical.x == 0. && vertical.y < 0.);
    let (zoom, horizontal) = wheel(egui::Modifiers::SHIFT, down);
    assert_eq!(zoom, 100.);
    assert!(horizontal.x < 0. && horizontal.y == vertical.y);
    let (_, back) = wheel(egui::Modifiers::SHIFT, egui::vec2(65., 0.));
    assert!((back - vertical).length() < 0.0001);
    let (larger, _) = wheel(egui::Modifiers::CTRL, -down);
    assert!(larger > 100.);
    let (zoom, restored) = wheel(egui::Modifiers::CTRL, down);
    assert!((zoom - 100.).abs() < 0.001);
    assert!((restored - vertical).length() < 0.0001);
    assert_eq!(original, h.app.doc.drawings);
    assert!(!h.app.project.modified);
}

#[test]
fn drawings_blank_sheet_inserts_views_and_sections_from_submenus() {
    use benchup_core::document::DrawingContent;
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    h.app.doc.drawings.sheets[0].blank = true;
    h.app.doc.drawings.sheets[0].blocks = Some(vec![]);
    let point = egui::pos2(720., 390.);
    let menu = open_context_menu(&mut h, point);
    assert!(find_text_position(&menu, tr!("drawings.table")).is_none());
    assert!(find_text_position(&menu, tr!("sidebar.back_edges")).is_none());
    assert_menu_icon(&menu, tr!("drawings.views"));
    assert_menu_icon(&menu, tr!("drawings.sections"));
    let views = drawing_submenu(&mut h, &menu, tr!("drawings.views"));
    h.click(menu_text_position(&views, tr!("screenshots.front")));
    let blocks = h.app.doc.drawings.sheets[0].blocks.as_ref().unwrap();
    assert!(matches!(blocks[0].content, DrawingContent::View { orientation: 2, .. }));
    // The sidebar reads the page rebuilt on the frame after insertion.
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, tr!("sidebar.back_edges")));
    let sheet = &h.app.doc.drawings.sheets[0];
    assert!(!sheet.back_edges);
    assert!(matches!(sheet.blocks.as_ref().unwrap()[0].content,
        DrawingContent::View { back_edges: Some(true), .. }));
    h.app.undo_drawing(&h.ctx, false);
    assert!(matches!(h.app.doc.drawings.sheets[0].blocks.as_ref().unwrap()[0].content,
        DrawingContent::View { back_edges: None, .. }));
    h.app.undo_drawing(&h.ctx, true);
    h.frame(vec![], egui::Modifiers::NONE);
    let menu = open_context_menu(&mut h, point);
    assert!(find_text_position(&menu, tr!("drawings.table")).is_none());
    let sections = drawing_submenu(&mut h, &menu, tr!("drawings.sections"));
    for label in [
        tr!("drawings.parts_schedule"), tr!("drawings.title_block"),
        tr!("drawings.assembly_sequence"), tr!("drawings.note"), tr!("drawings.table"),
    ] {
        assert_menu_icon(&sections, label);
    }
    h.click(menu_text_position(&sections, tr!("drawings.note")));
    let blocks = h.app.doc.drawings.sheets[0].blocks.as_ref().unwrap();
    assert_eq!(blocks.len(), 2);
    assert!(matches!(blocks[1].content, DrawingContent::Note(_)));
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&frame, tr!("sidebar.back_edges")).is_none());
    h.app.undo_drawing(&h.ctx, false);
    assert_eq!(h.app.doc.drawings.sheets[0].blocks.as_ref().unwrap().len(), 1);
}

#[test]
fn drawings_joint_sheet_is_added_for_the_selected_part_and_lists_its_neighbours() {
    let mut h = Harness::with_assembly_sheet();
    let mut board = |name: &str, origin: [i32; 3], size: [i32; 3]| {
        let call = benchup_tools::Call::new("", "create_board", serde_json::json!({
            "name": name, "origin_mm": origin, "size_mm": size
        }));
        benchup_tools::execute(&mut h.app.doc.model, &call, &mut Default::default()).created[0]
    };
    let post = board("Post", [0, 0, 0], [200, 200, 1200]);
    let plate = board("Plate", [0, -900, 1200], [200, 2000, 180]);
    let sill = board("Sill", [0, -900, -180], [200, 2000, 180]);
    h.app.selected = [post].into();
    h.app.main_section = MainSection::Drawings;
    h.frame(vec![], egui::Modifiers::NONE);
    let add = accessible_control_position(&mut h, tr!("drawings.add"));
    h.click(add);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&menu, tr!("drawings.joints_of_selected")));
    assert_eq!(h.app.doc.drawings.sheets.len(), 2);
    let sheet = &h.app.doc.drawings.sheets[1];
    assert_eq!((sheet.object, sheet.joint.as_ref()), (Some(post), Some(&Default::default())));
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    let sill_box = accessible_control_position(&mut h, "Sill");
    h.click(sill_box);
    let left_out = |h: &Harness| h.app.doc.drawings.sheets[1].joint.as_ref().unwrap().left_out.clone();
    assert_eq!(left_out(&h), [sill].into());
    // The last part at the joint stays.
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    let plate_box = accessible_control_position(&mut h, "Plate");
    h.click(plate_box);
    assert!(!left_out(&h).contains(&plate));
}

#[test]
fn drawings_view_scale_menu_edits_only_the_target_view() {
    use benchup_core::document::DrawingContent;
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    h.app.doc.drawings.sheets[0].scale = Some(20);
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let label = format!("{}   ·   1:20", tr!("screenshots.front"));
    let point = menu_text_position(&frame, &label);
    let menu = open_context_menu(&mut h, point);
    assert_menu_icon(&menu, tr!("tools.scale"));
    let scales = drawing_submenu(&mut h, &menu, tr!("tools.scale"));
    for item in [tr!("drawings.use_sheet_scale"), tr!("drawings.fit"), "1:1", "1:4", "1:8", "1:100"] {
        menu_text_position(&scales, item);
    }
    assert!(h.app.doc.drawings.sheets[0].blocks.is_none());
    h.click(menu_text_position(&scales, "1:4"));
    let sheet = &h.app.doc.drawings.sheets[0];
    assert_eq!(sheet.scale, Some(20));
    let blocks = sheet.blocks.as_ref().unwrap();
    assert!(matches!(blocks[1].content, DrawingContent::View { scale: Some(4), .. }));
    assert!(matches!(blocks[0].content, DrawingContent::View { scale: None, .. }));
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&frame, "1:4").is_none());
    assert!(find_text_position(&frame, tr!("sidebar.back_edges")).is_some());
    assert!(find_text_position(&frame, tr!("tools.scale")).is_some());
    let menu = open_context_menu(&mut h, point);
    let scales = drawing_submenu(&mut h, &menu, tr!("tools.scale"));
    h.click(menu_text_position(&scales, tr!("drawings.fit")));
    let view = |h: &Harness| h.app.doc.drawings.sheets[0].blocks.as_ref().unwrap()[1].content.clone();
    assert!(matches!(view(&h), DrawingContent::View { scale: Some(0), .. }));
    let menu = open_context_menu(&mut h, point);
    let scales = drawing_submenu(&mut h, &menu, tr!("tools.scale"));
    h.click(menu_text_position(&scales, tr!("drawings.use_sheet_scale")));
    assert!(matches!(view(&h), DrawingContent::View { scale: None, .. }));
    h.app.undo_drawing(&h.ctx, false);
    assert!(matches!(view(&h), DrawingContent::View { scale: Some(0), .. }));
    h.app.undo_drawing(&h.ctx, true);
    assert!(matches!(view(&h), DrawingContent::View { scale: None, .. }));
}

fn change_drawing_front_view(h: &mut Harness, sheet: usize, part: bool) {
    use benchup_core::document::DrawingContent;
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let face = if part { " · Y−" } else { "" };
    let label = format!("{}{face}   ·   {}", tr!("screenshots.front"), tr!("drawings.not_to_scale"));
    let target = menu_text_position(&frame, &label);
    let menu = open_context_menu(h, target);
    assert!(find_text_position(&menu, tr!("screenshots.back")).is_none());
    let menu = drawing_submenu(h, &menu, tr!("drawings.views"));
    for option in crate::screenshots::view_labels().iter().skip(1) {
        menu_text_position(&menu, option);
    }
    h.click(menu_text_position(&menu, tr!("screenshots.back")));
    let blocks = h.app.doc.drawings.sheets[sheet].blocks.as_ref().unwrap();
    assert!(matches!(blocks[1].content, DrawingContent::View { orientation: 3, .. }));
    assert!(matches!(blocks[0].content, DrawingContent::View { orientation: 1, .. }));
}

fn open_add_sheet_menu(h: &mut Harness) -> egui::FullOutput {
    let add = accessible_control_position(h, tr!("drawings.add"));
    h.click(add);
    h.frame(vec![], egui::Modifiers::NONE)
}

#[test]
fn drawings_add_configure_and_remove_a_part_sheet() {
    let mut h = Harness::with_assembly_sheet();
    let edge = h.app.doc.model.add_edge(DVec3::ZERO,DVec3::X).unwrap();
    h.app.doc.model.make_object(&BTreeSet::from([edge]), false, "Walnut stile").unwrap();
    h.app.main_section = MainSection::Drawings;
    let menu = open_add_sheet_menu(&mut h);
    assert!(find_text_position(&menu, tr!("drawings.include_joinery")).is_none());
    assert!(find_text_position(&menu, tr!("drawings.include_shaping")).is_none());
    h.click(menu_text_position(&menu, "Walnut stile"));
    assert_eq!(h.app.doc.drawings.sheets.len(),2);
    assert!(h.app.doc.drawings.sheets[1].title.is_empty());
    assert!(h.app.doc.drawings.sheets[1].machining.joinery);
    assert!(h.app.doc.drawings.sheets[1].machining.shaping);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, tr!("drawings.include_joinery")));
    assert!(!h.app.doc.drawings.sheets[1].machining.joinery);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, tr!("drawings.include_shaping")));
    assert!(!h.app.doc.drawings.sheets[1].machining.shaping);
    change_drawing_front_view(&mut h, 1, true);
    let menu = open_context_menu(&mut h, egui::pos2(720., 390.));
    let sections = drawing_submenu(&mut h, &menu, tr!("drawings.sections"));
    for label in [tr!("drawings.stock"), tr!("drawings.machining")] {
        assert_menu_icon(&sections, label);
    }
    h.key(Key::Escape);
    assert!(h.app.doc.drawings.sheets[0].blocks.is_none());
    let remove = accessible_control_position(&mut h, &tr!("tag_menu.delete", "Walnut stile"));
    h.click(remove);
    assert_eq!(h.app.doc.drawings.sheets.len(),1);
    assert!(h.app.project.modified);
    assert_eq!(h.app.doc.model.edges.len(),1);
}

#[test]
fn drawings_mark_out_a_timber_from_its_reference_faces() {
    let mut h = Harness::with_assembly_sheet();
    let rail = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(2., 0.15, 0.1));
    let model = &h.app.doc.model;
    let top = *model.faces.iter().find(|(_, face)| {
        face.vertices.iter().all(|v| (model.vertices[v].position.z - 0.1).abs() < 1e-9)
    }).unwrap().0;
    h.app.selected = BTreeSet::from([top]);
    h.app.set_reference_faces(context_menu::ContextAction::PrimaryFace, &h.ctx.clone());
    assert_eq!(h.app.doc.model.objects[&rail].reference_faces.primary, Some(DVec3::Z));
    h.app.main_section = MainSection::Drawings;
    let name = h.app.doc.model.objects[&rail].name.clone();
    let menu = open_add_sheet_menu(&mut h);
    h.click(menu_text_position(&menu, &name));
    assert!(h.app.doc.drawings.sheets[1].timber);
    for _ in 0..2 {
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, tr!("drawings.dimension_from_zero")));
        // Both ends on each of the four sides.
        assert_eq!(h.app.doc.drawings.sheets[1].annotations.len(), 8);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, tr!("drawings.timber")));
    let sheet = &h.app.doc.drawings.sheets[1];
    assert!(!sheet.timber && sheet.annotations.is_empty());
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&output, tr!("drawings.dimension_from_zero")).is_none());
}

#[test]
fn drawings_add_menu_preserves_the_selected_cut_list_mark_in_the_sheet_title() {
    let mut h = Harness::with_assembly_sheet();
    let model = &mut h.app.doc.model;
    let rail = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.5, 0.1, 0.04));
    let leg = ui_solid_box(model, DVec3::Y, DVec3::new(0.7, 1.1, 0.04));
    for id in [rail, leg] {
        let part = model.objects.get_mut(&id).unwrap();
        part.name = "Side panel".into();
        part.stock_material = Some(benchup_core::StockMaterial {
            name: "Oak".into(),
            dimensions: [400, 12200, 24400],
            species: None,
        });
    }
    h.app.main_section = MainSection::Drawings;
    let menu = open_add_sheet_menu(&mut h);
    // The vector bill of materials also contains both labels, independently
    // of the Add sheet filter. Inspect the menu buttons themselves.
    let listed = |frame: &egui::FullOutput, name: &str| {
        frame.platform_output.accesskit_update.as_ref().unwrap().nodes.iter()
            .any(|(_, node)| node.label() == Some(name) && node.role() == egui::accesskit::Role::Button)
    };
    assert!(listed(&menu, "P001 · Side panel"));
    assert!(listed(&menu, "P002 · Side panel"));
    h.click(menu_text_position(&menu, tr!("outliner.search_objects")));
    h.frame(vec![egui::Event::Text("p002".into())], egui::Modifiers::NONE);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    assert!(!listed(&menu, "P001 · Side panel"));
    assert!(listed(&menu, "P002 · Side panel"));
    h.click(menu_text_position(&menu, "P002 · Side panel"));

    let sheets = &h.app.doc.drawings.sheets;
    assert_eq!(sheets.len(), 2);
    assert_eq!(sheets[1].object, Some(rail));
    assert_eq!(sheets[1].title, "P002 · Side panel");
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let position = tr!("drawings.sheet_position", current = 2, total = 2, title = "P002 · Side panel");
    assert!(find_text_position(&output, &position).is_some());
    assert!(find_text_position(&output, tr!("drawings.include_joinery")).is_some());
    assert!(find_text_position(&output, tr!("drawings.include_shaping")).is_some());
}

#[test]
fn drawings_add_menu_disables_existing_sheet_sources() {
    let mut h = Harness::with_assembly_sheet();
    h.size.y = 1100.;
    let part = crate::test_ui::add_part(&mut h.app.doc.model);
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Spare rail")
        .unwrap();
    let edge = h.app.doc.model.add_edge(DVec3::Y, DVec3::Y + 2. * DVec3::X).unwrap();
    let long_rail = h.app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Long rail")
        .unwrap();
    h.app.doc.drawings.sheets.extend([
        benchup_core::DrawingSheet {
            exploded: true,
            ..Default::default()
        },
        benchup_core::DrawingSheet {
            title: "Detail".into(),
            object: Some(part),
            included: false,
            ..Default::default()
        },
    ]);
    h.app.main_section = MainSection::Drawings;
    let menu = open_add_sheet_menu(&mut h);
    let blank = menu_text_position(&menu, tr!("drawings.blank"));
    let add_all = menu_text_position(&menu, tr!("drawings.add_all"));
    let assembly = menu_text_position(&menu, tr!("drawings.assembly"));
    let exploded = menu_text_position(&menu, tr!("drawings.exploded"));
    assert!(blank.y < add_all.y && add_all.y < assembly.y && assembly.y < exploded.y);
    let nodes = &menu.platform_output.accesskit_update.as_ref().unwrap().nodes;
    let rail = format!("Rail · {}", tr!("common.pieces", count = 2));
    for label in [tr!("drawings.assembly"), tr!("drawings.exploded"), rail.as_str()] {
        assert!(
            nodes
                .iter()
                .any(|(_, node)| node.label() == Some(label) && node.is_disabled()),
            "{label} should be disabled",
        );
    }
    assert!(
        nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Long rail") && !node.is_disabled())
    );
    assert!(!nodes.iter().any(|(_, node)| node.label() == Some("Spare rail")));

    h.click(menu_text_position(&menu, tr!("outliner.search_objects")));
    h.frame(
        vec![egui::Event::Text("Spare".into())],
        egui::Modifiers::NONE,
    );
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&menu, "Long rail").is_none());
    h.click(menu_text_position(&menu, tr!("drawings.add_all")));
    let sheets = &h.app.doc.drawings.sheets;
    assert_eq!(sheets.len(), 4);
    assert_eq!(sheets[2].title, "Detail");
    assert!(!sheets[2].included);
    assert_eq!(sheets[3].object, Some(long_rail));

    let menu = open_add_sheet_menu(&mut h);
    let nodes = menu.platform_output.accesskit_update.unwrap().nodes;
    assert!(nodes.iter().any(|(_, node)| {
        node.label() == Some(tr!("drawings.add_all")) && node.is_disabled()
    }));
}

fn choose_rail_profile(h: &mut Harness, button: Pos2, profile: benchup_core::router::Profile) {
    h.frame(vec![egui::Event::PointerMoved(button)], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    let item = menu_text_position(&menu, profile.label());
    assert!(item.y < button.y);
    h.click(item);
}

#[test]
fn shaping_rail_applies_the_chosen_profile_to_successive_edges_without_selecting() {
    for profile in router::SHAPING_PROFILES {
        let mut h = Harness::new();
        h.app.doc.display.units.length = benchup_core::LengthUnit::Millimeters;
        h.app.main_section = MainSection::Shaping;
        ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(1., 1., 0.2));
        ui_solid_box(
            &mut h.app.doc.model,
            DVec3::new(1.25, 0., 0.),
            DVec3::new(2.25, 1., 0.2),
        );
        h.app.doc.camera = Camera {
            target: DVec3::new(1.125, 0.5, 0.1),
            distance: 4.,
            ..Default::default()
        };
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
        let button = text_position(&output, tr!("sidebar.profiles"));
        assert!(rail.contains(button));
        assert!(find_text_position(&output, tr!("app.tools")).is_none());
        let separators = rail_separator_positions(&output);
        let separators: Vec<_> = separators.into_iter().filter(|p| rail.contains(*p)).collect();
        assert_eq!(separators.len(), 1);
        assert!(button.x < text_position(&output, tr!("drill.tool")).x);
        let clean = text_position(&output, Tool::Clean.label());
        assert!(text_position(&output, Tool::Orbit.label()).x < clean.x);
        assert!(clean.x < separators[0].x);
        assert!(separators[0].x < button.x);
        choose_rail_profile(&mut h, button, profile);
        assert_eq!(h.app.tool, Tool::Router);
        assert!(h.app.router.brush);
        assert_eq!(h.app.router.settings.profile, profile);
        assert!(h.app.doc.history.is_empty());
        if profile == benchup_core::router::Profile::Roundover {
            for _ in 0..24 {
                h.frame(vec![], egui::Modifiers::NONE);
            }
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let radius = text_position(&output, tr!("router.radius"));
            h.click(radius + egui::vec2(0., 17.));
            h.frame(vec![], egui::Modifiers::NONE);
            h.frame(vec![egui::Event::Text("7".into())], egui::Modifiers::NONE);
            h.key(Key::Enter);
            assert_eq!(h.app.router.settings.width, 0.007);
            assert!(h.app.doc.history.is_empty());
        }
        let settings = h.app.router.settings.clone();
        let mut applied = BTreeSet::new();
        for (index, x) in [0.5, 1.75].into_iter().enumerate() {
            let point = h.at(DVec3::new(x, 0., 0.2));
            let edge = h.app.router_edge_at(point).unwrap();
            h.click(point);
            applied.insert(edge);
            assert_eq!(h.app.shaping_brush_profile(), Some(profile));
            assert!(h.app.selected.is_empty());
            assert!(h.app.shaping_feature().is_none());
            assert_eq!(h.app.doc.model.edit_context, None);
            assert_eq!(h.app.doc.history.position(), index + 1);
            assert_eq!(h.app.doc.model.routes[&edge], settings);
        }
        assert_eq!(applied.len(), 2);
        assert_eq!(h.app.doc.model.routes.len(), 2);
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.history.position(), 1);
        assert_eq!(h.app.doc.model.routes.len(), 1);
    }
}

#[test]
fn shaping_drill_grid_control_layout_and_alignment_clicks() {
    let mut h = Harness::new();
    h.size = egui::vec2(1600., 1100.);
    h.app.main_section = MainSection::Shaping;
    h.app.arm_drill();
    for _ in 0..24 { h.frame(vec![], egui::Modifiers::NONE); }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let manual = text_position(&frame, tr!("drill.manual"));
    let dynamic = text_position(&frame, tr!("drill.dynamic"));
    assert!((manual.y - dynamic.y).abs() < 1.);
    h.click(dynamic);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let count = text_position(&frame, tr!("time_estimates.count"));
    let spacing = text_position(&frame, tr!("grid_menu.spacing"));
    let angle = text_position(&frame, tr!("app.angle"));
    assert!((count.y - spacing.y).abs() < 1.);
    assert!((manual.x - count.x).abs() < 4.);
    assert!((dynamic.x - spacing.x).abs() < 4.);
    assert!((angle.x - (count.x + spacing.x) * 0.5).abs() < 2.);
    let axis = text_position(&frame, tr!("drill.axis"));
    let step = (spacing.x - count.x) * 0.30;
    for (offset, expected) in [
        (-1., drill_grid::Axis::X),
        (0., drill_grid::Axis::Y),
        (1., drill_grid::Axis::Z),
        (-2., drill_grid::Axis::Longest),
    ] {
        h.click(egui::pos2(spacing.x + offset * step, axis.y));
        assert_eq!(h.app.router.grid.axis, expected);
    }
    let align = text_position(&frame, tr!("drill.align"));
    h.click(egui::pos2(spacing.x, align.y));
    assert_eq!(h.app.router.grid.columns.align, drill_grid::Align::End);
    assert_eq!(h.app.router.grid.rows.align, drill_grid::Align::Center);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&frame, tr!("drill.inset"));
    h.click(manual);
    assert!(!h.app.router.grid.dynamic);
    assert_eq!(h.app.doc.history.position(), 0);
}

#[test]
fn shaping_drill_grid_matches_preview_and_commits_atomically() {
    let mut h = Harness::new();
    h.size.x = 1600.;
    h.app.main_section = MainSection::Shaping;
    ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let center = DVec3::new(0.15, 0.1, 0.02);
    h.app.doc.camera.target = center;
    h.app.doc.camera.distance = 0.65;
    h.app.arm_drill();
    assert!(!h.app.router.grid.dynamic);
    for _ in 0..24 { h.frame(vec![], egui::Modifiers::NONE); }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, tr!("drill.dynamic")));
    assert!(h.app.router.grid.dynamic);
    let point = h.at(center);
    let grid = &mut h.app.router.grid;
    grid.columns.count = 3;
    grid.columns.pitch = 0.05;
    grid.rows.pitch = 0.04;
    let frame = h.frame(vec![egui::Event::PointerMoved(point)], egui::Modifiers::NONE);
    let field = text_position(&frame, tr!("drill.axis"));
    h.frame(vec![egui::Event::PointerMoved(field)], egui::Modifiers::NONE);
    let layout = h.app.drill_placement().unwrap().layout(&h.app);
    let centers: Vec<_> = layout.centers().collect();
    assert_eq!(centers.len(), 6);
    assert!(centers[0].distance(DVec3::new(0.1, 0.08, 0.02)) < 1e-8);
    assert!(centers[5].distance(DVec3::new(0.2, 0.12, 0.02)) < 1e-8);
    let before = h.app.doc.model.clone();
    for bad in [0.002, 0.149] {
        h.app.router.grid.columns.pitch = bad;
        h.click(point);
        assert_eq!(h.app.doc.history.position(), 0);
        assert_eq!(h.app.doc.model, before);
    }
    h.app.router.grid.columns.pitch = 0.05;
    for through in [true, false] {
        h.app.router.through = through;
        h.click(point);
        let holes = h.app.doc.model.drills();
        assert_eq!(holes.len(), centers.len());
        for expected in &centers {
            assert!(holes.values().any(|hole| hole.center.distance(*expected) < 1e-7
                && hole.settings.depth.is_none() == through));
        }
        assert_eq!(h.app.doc.history.position(), 1);
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, before);
    }
}

#[test]
fn shaping_respaces_scaled_pointer_grid_around_original_center() {
    use benchup_core::drill::DrillSettings;
    use drill_grid::{Align, Grid};
    let mut h = Harness::new();
    h.size = egui::vec2(1600., 1280.);
    h.app.main_section = MainSection::Shaping;
    let m = &mut h.app.doc.model;
    let board = ui_solid_box(m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let center = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, center, false)).unwrap().id;
    let mut grid = Grid { dynamic: true, ..Default::default() };
    grid.columns.align = Align::Pointer;
    grid.rows.align = Align::Pointer;
    let settings = DrillSettings { diameter: 0.006, depth: None };
    let leader = m.drill_grid(face, center, grid, settings).unwrap();
    m.scale_selection(&[board].into(), DVec3::ZERO, 2.).unwrap();
    let last = m.drill_patterns[&leader].members[3];
    let member_center = m.drills()[&last].center;
    let center = center * 2.;
    h.app.doc.camera.target = center;
    h.app.doc.camera.distance = 1.3;
    for _ in 0..4 { h.frame(vec![], egui::Modifiers::NONE); }
    h.click(h.at(member_center));
    assert_eq!(h.app.selected_drill(), Some(leader));
    h.frame(vec![], egui::Modifiers::NONE);
    // Selecting a member opens the board for editing. Undo restores this scope.
    let original = h.app.doc.model.clone();
    assert_eq!(original.edit_context, Some(board));
    let draft = h.app.router_editor.drill.as_mut().unwrap();
    draft.grid.columns.count = 3;
    draft.grid.rows.pitch = 0.05;
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let points = h.app.drill_preview_key.as_ref().unwrap().layout_centers();
    assert_eq!(points.len(), 6);
    assert!((points.iter().copied().sum::<DVec3>() / 6.).distance(center) < 1e-7);
    assert!((points[0].distance(points[1]) - 0.064).abs() < 1e-7);
    h.click(text_position(&frame, tr!("common.apply")));
    h.frame(vec![], egui::Modifiers::NONE);
    let holes = h.app.doc.model.drills();
    assert_eq!(holes.len(), 6);
    for point in points {
        assert!(holes.values().any(|hole| hole.center.distance(point) < 1e-7));
    }
    let edited = h.app.doc.model.clone();
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model == original);
    h.app.undo(&h.ctx, true);
    assert!(h.app.doc.model == edited);
}

#[test]
fn shaping_drill_member_edits_one_pattern_and_manual_keeps_every_hole() {
    use benchup_core::drill::DrillSettings;

    let mut h = Harness::new();
    h.size = egui::vec2(1600., 1280.);
    h.app.main_section = MainSection::Shaping;
    let m = &mut h.app.doc.model;
    ui_solid_box(m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let center = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, center, false)).unwrap().id;
    let grid = drill_grid::Grid { dynamic: true, ..Default::default() };
    let settings = DrillSettings { diameter: 0.01, depth: None };
    let leader = m.drill_grid(face, center, grid, settings).unwrap();
    let last = m.drill_patterns[&leader].members[3];
    let member_center = m.drills()[&last].center;
    h.app.doc.camera.target = center;
    h.app.doc.camera.distance = 0.65;
    for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
    h.click(h.at(member_center));
    assert_eq!(h.app.selected_drill(), Some(leader));
    h.frame(vec![], egui::Modifiers::NONE);
    let builds = h.app.drill_overlay.mesh_builds;
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.drill_overlay.mesh_builds, builds);
    let draft = h.app.router_editor.drill.as_mut().unwrap();
    assert_eq!(draft.grid, grid);
    draft.grid.columns.count = 3;
    draft.grid.rows.pitch = 0.04;
    draft.grid.angle = 15.;
    let changed = draft.grid;
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(h.app.draft_preview().is_some());
    assert_eq!(h.app.doc.history.position(), 0);
    h.click(text_position(&frame, tr!("common.apply")));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let id = h.app.selected_drill().unwrap();
    assert_eq!(h.app.doc.model.drill_patterns[&id].grid, changed);
    assert_eq!(h.app.doc.model.drills().len(), 6);
    let edited = h.app.doc.model.clone();
    h.click(text_position(&frame, tr!("drill.manual")));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, tr!("common.apply")));
    assert!(h.app.doc.model.drill_patterns.is_empty());
    assert_eq!(h.app.doc.model.faces, edited.faces);
    assert_eq!(h.app.doc.history.position(), 2);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, edited);
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.inspect_drill(id, &h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    h.key(Key::Delete);
    assert!(h.app.doc.model.drills().is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, edited);
}

#[test]
fn drill_grid_aligns_to_edges_and_rotates_in_a_vertical_face() {
    use drill_grid::{Align, Axis, Grid};
    let mut model = Model::default();
    ui_solid_box(&mut model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.1));
    let point = DVec3::new(0.07, 0., 0.03);
    let face = model.faces.values().find(|f| model.face_contains(f, point, false)).unwrap();
    let plane = benchup_core::faces::plane(&model, &face.vertices).unwrap();
    let mut grid = Grid { dynamic: true, axis: Axis::X, ..Default::default() };
    grid.columns.align = Align::Start;
    grid.columns.inset = 0.02;
    grid.rows.align = Align::End;
    grid.rows.count = 1;
    grid.rows.inset = 0.01;
    let centers = |g: Grid| g.layout(&model, face.id, plane, point).centers().collect::<Vec<_>>();
    let points = centers(grid);
    assert_eq!(points.len(), 2);
    assert!(points[0].distance(DVec3::new(0.02, 0., 0.01)) < 1e-8);
    grid.columns.align = Align::Pointer;
    grid.rows.align = Align::Pointer;
    grid.angle = 90.;
    let rotated = centers(grid);
    assert!(((rotated[0] + rotated[1]) * 0.5).distance(point) < 1e-8);
    assert!((rotated[0] - rotated[1]).distance(DVec3::Z * 0.032) < 1e-8);
    grid.axis = Axis::Y;
    assert_eq!(centers(grid), rotated);
}

#[test]
fn shaping_drill_ctrl_wheel_is_limited_to_the_canvas_and_plain_wheel_zooms() {
    let mut h = Harness::new();
    h.app.main_section = MainSection::Shaping;
    h.app.arm_drill();
    h.frame(vec![], egui::Modifiers::NONE);
    let center = h.app.viewport.center();
    let wheel = |modifiers| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        source: egui::MouseWheelSource::Wheel,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0., -1.),
        modifiers,
    };
    let ctrl = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    h.app.router.diameter = 0.0005;
    h.frame(vec![egui::Event::PointerMoved(Pos2::ZERO), wheel(ctrl)], ctrl);
    assert_eq!(h.app.router.diameter, 0.0005);
    h.frame(vec![egui::Event::PointerMoved(center), wheel(ctrl)], ctrl);
    assert_eq!(h.app.router.diameter, *benchup_core::router::Settings::SIZE.start());
    let before = h.app.doc.camera.distance;
    h.frame(vec![wheel(egui::Modifiers::NONE)], egui::Modifiers::NONE);
    assert!(h.app.doc.camera.distance > before);
    assert_eq!(h.app.router.diameter, *benchup_core::router::Settings::SIZE.start());
}

#[test]
fn shaping_drill_click_persists_a_real_hole_and_undoes_once() {
    let mut h = Harness::new();
    h.size.x = 1600.;
    h.app.main_section = MainSection::Shaping;
    ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let center = DVec3::new(0.15, 0.1, 0.02);
    h.app.doc.camera.target = center;
    h.app.doc.camera.distance = 0.65;
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, tr!("drill.tool")));
    assert!(h.app.drilling());
    for _ in 0..24 { h.frame(vec![], egui::Modifiers::NONE); }
    let point = h.at(center);
    let frame = h.frame(vec![egui::Event::PointerMoved(point)], egui::Modifiers::NONE);
    text_position(&frame, tr!("joinery.diameter"));
    assert!(h.app.router.through);
    assert!(h.app.drill_placement().unwrap().offset(h.app.drill_settings()).is_none());
    assert!(h.app.snap.unwrap().point.distance(center) < 1e-5);
    let face = h.app.hover.unwrap();
    let camera = h.app.doc.camera.clone();
    let wheel = |y| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        source: egui::MouseWheelSource::Unknown,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0., y),
        modifiers: egui::Modifiers::CTRL,
    };
    let overlays = h.app.drill_overlay.mesh_builds;
    h.frame(vec![wheel(100.)], egui::Modifiers::CTRL);
    assert_eq!(h.app.router.diameter, 0.009);
    assert!(h.app.drill_overlay.mesh_builds > overlays);
    h.frame(vec![wheel(-100.), wheel(-100.)], egui::Modifiers::CTRL);
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.router.diameter, 0.007);
    assert_eq!(h.app.doc.camera, camera);
    let builds = h.app.scene_cache.mesh_builds;
    let overlays = h.app.drill_overlay.mesh_builds;
    let other = h.at(center + DVec3::X * 0.04);
    h.frame(vec![egui::Event::PointerMoved(other)], egui::Modifiers::NONE);
    assert_eq!(h.app.hover, Some(face));
    assert!(h.app.snap.unwrap().point.distance(center) > 0.03);
    assert_eq!(h.app.scene_cache.mesh_builds, builds);
    assert!(h.app.drill_overlay.mesh_builds > overlays);
    let before = h.app.doc.model.clone();
    h.click(point);
    assert_eq!(h.app.doc.history.position(), 1);
    assert_eq!(h.app.doc.model.faces[&face].holes.len(), 1);
    let holes = h.app.doc.model.drills();
    assert!((holes.values().next().unwrap().settings.diameter - 0.007).abs() < 1e-6);
    let bytes = crate::project_files::encode(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    let saved = crate::project_files::decode(&bytes).unwrap();
    assert_eq!(saved.model.faces, h.app.doc.model.faces);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model.faces, saved.model.faces);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let through = menu_text_position(&frame, tr!("drill.through"));
    h.frame(vec![egui::Event::PointerMoved(through)], egui::Modifiers::NONE);
    h.click(through);
    assert!(!h.app.router.through);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let depth_field = text_position(&frame, tr!("router.depth"));
    h.frame(vec![egui::Event::PointerMoved(other)], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(depth_field)], egui::Modifiers::NONE);
    for depth in [0.005, 0.014] {
        h.app.router.drill_depth = depth;
        h.frame(vec![], egui::Modifiers::NONE);
        let target = h.app.drill_placement().unwrap();
        assert_eq!(target.offset(h.app.drill_settings()), Some(-DVec3::Z * depth));
    }
    h.key(Key::Escape);
    assert_eq!(h.app.tool, Tool::Select);
}

#[test]
fn shaping_drill_select_edit_clean_and_undo() {
    let mut h = Harness::new();
    h.size.x = 1600.;
    h.app.main_section = MainSection::Shaping;
    let board = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let center = DVec3::new(0.15, 0.1, 0.02);
    h.app.doc.camera.target = center;
    h.app.doc.camera.distance = 0.65;
    let face = h.app.doc.model.faces.values().find(|f| h.app.doc.model.face_contains(f, center, false)).unwrap().id;
    let stock = h.app.doc.model.clone();
    h.app.doc.model.drill(face, center, 0.018, None).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    h.click(h.at(center));
    assert_eq!(h.app.doc.model.edit_context, Some(board));
    assert!(h.app.selected_drill().is_some());
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&frame, tr!("drill.through")));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&frame, tr!("router.depth"));
    let (target, settings) = h.app.draft_preview().unwrap();
    let offset = target.offset(settings).unwrap();
    assert!((offset + DVec3::Z * h.app.router.drill_depth).length() < 1e-8);
    assert_eq!(h.app.doc.history.position(), 0);
    h.click(text_position(&frame, tr!("common.apply")));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let id = h.app.selected_drill().unwrap();
    assert!(h.app.doc.model.drills()[&id].settings.depth.is_some());
    assert_eq!(h.app.doc.history.position(), 1);
    let edited = h.app.doc.model.clone();
    h.click(text_position(&frame, Tool::Clean.label()));
    h.click(h.at(center));
    assert_eq!(h.app.doc.model.faces, stock.faces);
    assert_eq!(h.app.doc.history.position(), 2);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, edited);
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.set_tool(Tool::Select);
    h.key(Key::ArrowDown);
    assert_eq!(h.app.selected_drill(), Some(id));
    h.key(Key::Delete);
    assert_eq!(h.app.doc.model.faces, stock.faces);
}

#[test]
fn design_protects_drilled_edges_and_faces() {
    for (depth, stretched) in [(None, false), (Some(0.01), false), (Some(0.01), true)] {
        let mut h = Harness::new();
        let model = &mut h.app.doc.model;
        let board = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
        let center = DVec3::new(0.15, 0.1, 0.02);
        let face = model.faces.values()
            .find(|face| model.face_contains(face, center, false)).unwrap().id;
        model.drill(face, center, 0.04, depth).unwrap();
        let drills = model.drills();
        let drill = drills.values().next().unwrap();
        let (a, b) = (drill.top[0], drill.top[1]);
        let rim = model.edges.values()
            .find(|edge| (edge.a, edge.b) == (a, b) || (edge.a, edge.b) == (b, a))
            .unwrap();
        let edge = rim.id;
        let floor = depth.map(|_| *drill.walls.iter()
            .find(|id| model.faces[id].vertices == drill.bottom)
            .unwrap());
        if stretched {
            for vertex in model.vertices.values_mut() {
                vertex.position.x *= 1.5;
            }
            assert!(model.drills().is_empty());
        }
        let (a, b) = model.points(&model.edges[&edge]);
        let midpoint = (a + b) * 0.5;
        let center = if stretched { center * DVec3::new(1.5, 1., 1.) } else { center };
        h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
        h.app.doc.camera.target = center;
        h.app.doc.camera.distance = 0.45;
        h.app.set_tool(Tool::Select);
        h.frame(vec![], egui::Modifiers::NONE);
        let position = h.at(midpoint);
        h.click(position);
        assert!(h.app.selected.is_empty());
        h.click(h.at(center + DVec3::Y * 0.06));
        assert_eq!(h.app.selected, BTreeSet::from([board]));

        h.app.set_tool(Tool::Erase);
        assert!(h.app.sweep_erase(position, position).is_empty());

        h.app.enter_object(board, &h.ctx);
        h.frame(vec![], egui::Modifiers::NONE);
        let position = h.at(midpoint);
        let pixel = dv(position - h.app.viewport.min);
        let size = dv(h.app.viewport.size());
        assert_eq!(h.app.pick_at(pixel, size, true), None);
        h.click(position);
        assert_eq!(h.app.doc.model.edit_context, Some(board));
        assert!(h.app.selected.is_empty());
        let floor_point = depth.map(|depth| h.at(center - DVec3::Z * depth));
        if let Some((floor, point)) = floor.zip(floor_point) {
            let hit = h.app.pick_viewport_hit(dv(point - h.app.viewport.min), size, true).unwrap();
            assert_eq!(hit.primitive, floor);
            h.click(point);
            assert!(h.app.selected.is_empty());
            assert_eq!(h.app.doc.model.edit_context, Some(board));
        }
        for tool in [Tool::PushPull, Tool::Offset, Tool::Move, Tool::Rotate, Tool::Scale] {
            h.app.set_tool(tool);
            h.app.begin_modeling(position, &h.ctx);
            assert!(h.app.modeling.is_none(), "{tool:?} acquired the drill rim");
            if let Some(point) = floor_point {
                h.app.begin_modeling(point, &h.ctx);
                assert!(h.app.modeling.is_none(), "{tool:?} acquired the drill floor");
            }
        }
        h.app.set_tool(Tool::Erase);
        assert!(h.app.sweep_erase(position, position).is_empty());
        if let Some(point) = floor_point {
            assert!(h.app.sweep_erase(point, point).is_empty());
        }
        let stock = h.app.doc.model.clone();
        h.app.selected = BTreeSet::from([edge]);
        h.key(Key::Delete);
        assert!(h.app.selected.is_empty());
        assert_eq!(h.app.doc.model, stock);
        assert!(h.app.doc.history.is_empty());
    }
}

#[test]
fn shaping_clean_removes_only_clicked_profiles_and_keeps_stock_undoable() {
    use benchup_core::router::{Profile, Settings};

    let mut h = Harness::new();
    h.app.main_section = MainSection::Shaping;
    let boards = [0., 1.25, 2.5].map(|x| {
        ui_solid_box(
            &mut h.app.doc.model,
            DVec3::new(x, 0., 0.),
            DVec3::new(x + 1., 1., 0.2),
        )
    });
    h.app.doc.camera = Camera {
        target: DVec3::new(1.75, 0.5, 0.1),
        distance: 6.,
        ..Default::default()
    };
    h.frame(vec![], egui::Modifiers::NONE);
    let targets = [0.5, 1.75, 3.].map(|x| DVec3::new(x, 0., 0.2));
    let edges = targets.map(|target| {
        let point = h.at(target);
        h.app.router_edge_at(point).unwrap()
    });
    assert_eq!(edges.map(|edge| h.app.doc.model.parent(edge)), boards.map(Some));
    let settings = Settings { profile: Profile::Roundover, ..Settings::default() };
    h.app.doc.model.routes.extend(edges.map(|edge| (edge, settings.clone())));
    h.app.doc.model.locked.insert(boards[2]);
    let before = h.app.doc.model.clone();

    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, Tool::Clean.label()));
    assert_eq!(h.app.tool, Tool::Clean);
    assert!(h.app.doc.history.is_empty());

    h.click(h.at(targets[2]));
    assert_eq!(h.app.doc.model, before);
    assert!(h.app.doc.history.is_empty());

    let mut expected = before.clone();
    for (i, (edge, target)) in edges.into_iter().zip(targets).take(2).enumerate() {
        let point = h.at(target);
        h.frame(vec![egui::Event::PointerMoved(point)], egui::Modifiers::NONE);
        assert_eq!(h.app.hover, Some(edge));
        h.click(point);
        expected.routes.remove(&edge);
        assert_eq!(h.app.doc.model, expected);
        assert_eq!(h.app.tool, Tool::Clean);
        assert!(h.app.selected.is_empty());
        assert_eq!(h.app.doc.history.position(), i + 1);
        h.click(h.at(target));
        assert!(h.app.hover.is_none());
        assert_eq!(h.app.doc.history.position(), i + 1);
    }
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.routes.get(&edges[1]), Some(&settings));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.undo(&h.ctx, true);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model, expected);
}

#[test]
fn shaping_rail_arms_the_tool_and_sidebar_applies_to_selected_edges_in_one_edit() {
    use benchup_core::router::Profile;

    for (use_rail, tool) in [
        (false, Tool::Select),
        (true, Tool::Select),
        (false, Tool::Clean),
        (true, Tool::Clean),
    ] {
        let mut h = Harness::new();
        h.size = egui::vec2(1440., 1000.);
        h.app.main_section = MainSection::Shaping;
        let model = &mut h.app.doc.model;
        let board = ui_solid_box(model, DVec3::ZERO, DVec3::new(1., 1., 0.2));
        assert!(model.enter_object(board));
        let edges = [0., 1.].map(|y| {
            model
                .edges
                .values()
                .find(|edge| {
                    let (a, b) = model.points(edge);
                    ((a + b) * 0.5).distance(DVec3::new(0.5, y, 0.2)) < 1e-8
                })
                .unwrap()
                .id
        });
        h.frame(vec![], egui::Modifiers::NONE);
        h.app.select_click(&h.ctx, Pos2::ZERO, Some(edges[0]), false);
        h.app.select_click(&h.ctx, Pos2::ZERO, Some(edges[1]), true);
        let selected = BTreeSet::from(edges);
        assert_eq!(h.app.selected, selected);
        if tool == Tool::Clean {
            h.app.set_tool(tool);
        }
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let profile = Profile::Chamfer;
        if use_rail {
            let button = text_position(&output, tr!("sidebar.profiles"));
            h.click(button);
            assert_eq!(h.app.shaping_brush_profile(), Some(Profile::Roundover));
            assert_eq!(h.app.selected, selected);
            assert!(h.app.doc.model.routes.is_empty());
            assert!(h.app.doc.history.is_empty());

            choose_rail_profile(&mut h, button, profile);
            assert_eq!(h.app.shaping_brush_profile(), Some(profile));
            assert_eq!(h.app.selected, selected);
            assert!(h.app.doc.model.routes.is_empty());
            assert!(h.app.doc.history.is_empty());
        }
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let sidebar = Rect::from_min_max(h.app.viewport.right_top(), h.size.to_pos2());
        h.click(text_position_in(&output, profile.label(), sidebar));
        assert_eq!(h.app.selected, selected);
        assert_eq!(h.app.doc.model.routes.len(), selected.len());
        if tool == Tool::Clean {
            assert_eq!(h.app.shaping_brush_profile(), Some(profile));
            assert!(!h.app.router.shaping_clean);
        }
        for edge in selected {
            assert_eq!(h.app.doc.model.routes[&edge].profile, profile);
        }
        assert_eq!(h.app.doc.history.position(), 1);
        h.app.undo(&h.ctx, false);
        assert!(h.app.doc.model.routes.is_empty());
    }
}

#[test]
fn shaping_viewport_context_menu_only_offers_shaping_actions() {
    use benchup_core::router::Profile;

    let mut h = Harness::new();
    h.app.main_section = MainSection::Shaping;
    ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(1., 1., 0.2));
    h.app.doc.camera = Camera {
        target: DVec3::new(0.5, 0.5, 0.1),
        distance: 3.,
        ..Default::default()
    };
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, tr!("sidebar.profiles")));
    h.click(h.at(DVec3::new(0.5, 0., 0.2)));
    let edge = *h.app.doc.model.routes.keys().next().unwrap();
    let point = h.at(DVec3::new(0.5, 0., 0.2));
    let menu = open_context_menu(&mut h, point);
    assert!(find_text_position(&menu, tr!("context_menu.rename")).is_none());
    assert!(find_text_position(&menu, tr!("context_menu.duplicate")).is_none());
    menu_text_position(&menu, tr!("router.edit"));
    menu_text_position(&menu, tr!("shaping.routing"));
    h.click(menu_text_position(&menu, tr!("router.removed")));
    assert!(!h.app.doc.model.routes.contains_key(&edge));
    assert!(h.app.doc.model.edges.contains_key(&edge));
    assert!(h.app.selected.is_empty());
    assert_eq!(h.app.shaping_brush_profile(), Some(Profile::Roundover));
}

#[test]
fn shaping_library_resizes_with_aligned_actions_and_selects_the_brush() {
    let mut h = Harness::new();
    h.app.main_section = MainSection::Shaping;
    h.size = egui::vec2(1440., 960.);
    h.app.open_profile_library();
    let mut distances = Vec::new();
    let mut select = Pos2::ZERO;
    for size in [egui::vec2(960., 600.), egui::vec2(1160., 790.)] {
        remember_modal_size(&h.ctx, "profile_library", size);
        for _ in 0..3 {
            h.frame(vec![], egui::Modifiers::NONE);
        }
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let search = text_position(&output, tr!("bits.search"));
        let new = text_position(&output, tr!("bits.new"));
        let duplicate = text_position(&output, tr!("context_menu.duplicate"));
        assert!((duplicate.y - new.y).abs() < 2., "{duplicate:?} {new:?}");
        distances.push(new.y - search.y);
        let footer = Rect::from_min_max(egui::pos2(800., new.y + 24.), egui::pos2(1300., 890.));
        select = text_position_in(&output, tr!("tools.select"), footer);
    }
    assert!((distances[1] - distances[0] - 190.).abs() < 2., "{distances:?}");
    h.click(select);
    assert!(h.app.profile_dialog.is_none());
    assert_eq!(h.app.shaping_brush_profile(), Some(benchup_core::router::Profile::Library));
    assert!(h.app.doc.history.is_empty());
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&output, tr!("bits.library")).is_some());
    assert!(find_text_position(&output, tr!("common.apply")).is_none());
    assert!(find_text_position(&output, tr!("common.cancel")).is_none());
}

#[test]
fn shaping_rail_reuses_bead_after_drill_on_a_narrow_viewport() {
    let mut h = Harness::new();
    h.app.main_section = MainSection::Shaping;
    h.size.x = 1000.;
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
    assert!(h.app.viewport.contains_rect(rail));
    let camera = h.app.doc.camera.clone();
    let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let profile = benchup_core::router::Profile::Bead;
    let button = text_position(&output, tr!("sidebar.profiles"));
    assert!(rail.contains(button));
    assert_eq!(h.app.doc.camera, camera);
    choose_rail_profile(&mut h, button, profile);
    h.click(text_position(&output, tr!("drill.tool")));
    assert!(h.app.drilling());
    h.click(button);
    assert_eq!(h.app.tool, Tool::Router);
    assert_eq!(h.app.shaping_brush_profile(), Some(profile));
    assert!(h.app.doc.history.is_empty());
}

#[test]
fn shaping_search_targets_routes_even_with_outliner_saved_open() {
    let mut h = Harness::new();
    h.app.main_section = MainSection::Shaping;
    sidebar::set_section_open(&h.ctx, "shaping/outliner", true);
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app.doc.model.routes.insert(edge, Default::default());
    h.frame(vec![], egui::Modifiers::NONE);
    let modifiers = egui::Modifiers::CTRL;
    h.frame(
        vec![egui::Event::Key {
            key: Key::F,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        modifiers,
    );
    let output = h.frame(vec![egui::Event::Text("test".into())], egui::Modifiers::NONE);
    assert!(find_text_position(&output, tr!("sidebar.outliner")).is_none());
    assert_eq!(h.app.shaping_filter, "test");
    assert!(h.app.outliner_filter.is_empty());
    assert!(!h.app.focus_outliner_search);
}

#[test]
fn shaping_saved_route_reopens_its_piece_and_edits_through_history() {
    use benchup_core::router::{Profile, Settings};
    let mut h = Harness::new();
    h.size = egui::vec2(1440., 1000.);
    h.app.main_section = MainSection::Shaping;
    let piece = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::ONE);
    let edge = *h.app.doc.model.edges.keys().next().unwrap();
    h.app.doc.model.routes.insert(edge, Settings::default());
    let label = format!("Solid box · Edge #{edge}");
    h.app.shaping_filter = "unmatched".into();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, tr!("shaping.no_matches"));
    assert!(find_text_position(&output, &label).is_none());
    h.app.shaping_filter = "SOLID BOX".into();
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, &label));
    assert_eq!(h.app.doc.model.edit_context, Some(piece));
    assert_eq!(h.app.selected, BTreeSet::from([edge]));
    assert!(h.app.doc.history.is_empty());
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let cove = text_position(&output, Profile::Cove.label());
    assert!(cove.x > h.app.viewport.right(), "profile editor is in the right sidebar");
    h.click(cove);
    assert_eq!(h.app.doc.model.routes[&edge].profile, Profile::Cove);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, tr!("router.radius"));
    h.click(text_position(&output, tr!("common.remove")));
    assert!(!h.app.doc.model.routes.contains_key(&edge));
    h.app.navigate_history(&h.ctx, 0);
    assert_eq!(h.app.doc.model.routes[&edge].profile, Profile::Chamfer);
}

#[test]
fn selecting_a_shaping_route_preserves_the_edit_context_display() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let rail = ui_solid_box(model, DVec3::ZERO, DVec3::ONE);
    ui_solid_box(model, DVec3::X * 2., DVec3::X * 2. + DVec3::ONE);
    let edge = model.objects[&rail].entities.iter().copied()
        .find(|id| model.edges.contains_key(id)).unwrap();
    model.routes.insert(edge, Default::default());
    h.app.changed(&h.ctx);
    h.app.switch_main_section(MainSection::Shaping, &h.ctx);
    h.app.enter_object(rail, &h.ctx);
    h.app.doc.display.group_emphasis = true;
    h.app.doc.display.wood_joinery = false;

    h.frame(vec![], egui::Modifiers::NONE);
    let before = h.app.scene_cache.key.as_ref().unwrap();
    assert_eq!(before.edit_context, Some(rail));
    assert!(before.selected.is_empty());
    assert!(before.display.group_emphasis);
    let display = before.display.clone();

    h.app.inspect_router_edge(edge, &h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    let after = h.app.scene_cache.key.as_ref().unwrap();
    assert!(after.selected.contains(&edge));
    assert_eq!(after.edit_context, Some(rail));
    assert!(after.display == display);
}

#[test]
fn shaping_route_hover_highlights_only_its_profile_without_replacing_the_active_route() {
    let mut h = Harness::new();
    h.size.y = 1000.;
    let model = &mut h.app.doc.model;
    let [rail, stile] = [DVec3::ZERO, DVec3::X * 2.].map(|origin| {
        ui_solid_box(model, origin, origin + DVec3::ONE)
    });
    let [rail_edge, stile_edge] = [(rail, "Rail"), (stile, "Stile")].map(|(part, name)| {
        let object = model.objects.get_mut(&part).unwrap();
        object.name = name.into();
        let edge = object.entities.iter().copied().find(|id| model.edges.contains_key(id)).unwrap();
        model.routes.insert(edge, Default::default());
        edge
    });
    h.app.changed(&h.ctx);
    h.app.switch_main_section(MainSection::Shaping, &h.ctx);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, &format!("Rail · Edge #{rail_edge}")));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let row = text_position(&frame, &format!("Stile · Edge #{stile_edge}"));

    h.frame(vec![egui::Event::PointerMoved(row)], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert!(scene.solid_sidebar_hover);
    assert!(scene.outliner_hover.contains(&stile_edge));
    assert!(!scene.outliner_hover.contains(&stile));
    assert!(!scene.outliner_hover.contains(&rail));
    let model = h.app.render_model.shared();
    let cuts = &model.routing_appearance;
    let profile_faces: BTreeSet<_> = cuts.faces.iter().copied()
        .filter(|id| cuts.sources.get(id) == Some(&stile_edge))
        .collect();
    assert!(!profile_faces.is_empty());
    let hovered_faces = model.faces.keys().copied()
        .filter(|id| h.app.render_entity_cache.in_set(*id, &scene.outliner_hover))
        .collect::<BTreeSet<_>>();
    assert_eq!(hovered_faces, profile_faces);
    assert_eq!(h.app.selected, BTreeSet::from([rail_edge]));
    assert_eq!(h.app.doc.model.edit_context, Some(rail));

    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert!(scene.outliner_hover.is_empty());
    assert!(!scene.solid_sidebar_hover);
}

#[test]
fn drawings_sheet_title_inclusion_and_trash_are_independent() {
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    for title in ["Rear assembly", "Side assembly"] {
        h.app.doc.drawings.sheets.push(benchup_core::DrawingSheet {
            title: title.into(),
            ..Default::default()
        });
    }
    let include = accessible_control_position(&mut h, &format!("{} · Rear assembly", tr!("drawings.include")));
    let trash = accessible_control_position(&mut h, &tr!("tag_menu.delete", "Rear assembly"));
    assert!(trash.x > include.x && (trash.y - include.y).abs() < 1.);
    h.click(include);
    assert!(!h.app.doc.drawings.sheets[1].included);
    change_drawing_front_view(&mut h, 0, false);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Rear assembly"));
    assert!(!h.app.doc.drawings.sheets[1].included);
    assert_eq!(h.app.doc.drawings.sheets.len(), 3);
    let first = accessible_control_position(&mut h, &tr!("tag_menu.delete", tr!("drawings.assembly")));
    h.click(first);
    change_drawing_front_view(&mut h, 0, false);
    assert_eq!(h.app.doc.drawings.sheets.len(), 2);
    assert_eq!(h.app.doc.drawings.sheets[0].title, "Rear assembly");
    assert!(h.app.doc.drawings.sheets[0].blocks.is_some());
    assert!(h.app.doc.drawings.sheets[1].blocks.is_none());
}

#[test]
fn drawings_sheet_context_menu_edits_the_clicked_card_and_supports_undo() {
    let mut h = Harness::with_assembly_sheet();
    h.size.y = 1050.;
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    h.app.doc.drawings.sheets.push(benchup_core::DrawingSheet {
        title: "Detail".into(),
        included: false,
        ..Default::default()
    });
    h.frame(vec![], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let caption = text_position(&frame, "Detail");
    let thumbnail = caption - Vec2::Y * 80.;
    let menu = open_context_menu(&mut h, thumbnail);
    let export = menu_text_position(&menu, tr!("drawings.export_sheet"));
    let include = menu_text_position(&menu, tr!("drawings.include"));
    assert!(export.y < include.y);
    assert!(!h.app.project.modified);
    h.click(include);
    assert!(h.app.doc.drawings.sheets[1].included);
    assert!(h.app.doc.drawings.sheets[0].included);
    h.app.undo_drawing(&h.ctx, false);
    assert!(!h.app.doc.drawings.sheets[1].included);

    let menu = open_context_menu(&mut h, caption);
    h.click(menu_text_position(&menu, tr!("context_menu.rename")));
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::Text("Rear detail".into())], egui::Modifiers::NONE);
    h.key(Key::Enter);
    assert_eq!(h.app.doc.drawings.sheets[1].title, "Rear detail");
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let selected = tr!("drawings.sheet_position", current = 1, total = 2, title = tr!("drawings.assembly"));
    assert!(find_text_position(&output, &selected).is_some());

    let menu = open_context_menu(&mut h, thumbnail);
    h.click(menu_text_position(&menu, tr!("context_menu.rename")));
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::Text("Discard".into())], egui::Modifiers::NONE);
    h.key(Key::Escape);
    assert_eq!(h.app.doc.drawings.sheets[1].title, "Rear detail");

    let menu = open_context_menu(&mut h, thumbnail);
    h.click(menu_text_position(&menu, tr!("common.delete")));
    assert_eq!(h.app.doc.drawings.sheets.len(), 1);
    assert_eq!(h.app.doc.drawings.sheets[0].title, "");
    h.app.undo_drawing(&h.ctx, false);
    assert_eq!(h.app.doc.drawings.sheets[1].title, "Rear detail");
    assert!(!h.app.doc.drawings.sheets[1].included);
}

#[test]
fn drawings_export_menu_waits_for_a_choice_and_can_be_dismissed() {
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.main_section = MainSection::Drawings;
    h.app.doc.drawings.sheets[0].included = false;
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, tr!("common.export_pdf")));
    assert!(!h.app.project.blocked());
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    let current = menu_text_position(&menu, tr!("drawings.current_sheet"));
    let all = menu_text_position(&menu, tr!("drawings.all_sheets"));
    assert!(current.y < all.y);
    h.key(Key::Escape);
    let closed = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&closed, tr!("drawings.current_sheet")).is_none());
    assert!(!h.app.project.blocked());
    assert!(!h.app.project.modified);
    assert!(!h.app.doc.drawings.sheets[0].included);
}

#[test]
fn drawings_remove_assembly_save_empty_set_and_add_again() {
    let mut h = Harness::with_assembly_sheet();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.doc.drawings.sheets.push(benchup_core::DrawingSheet {
        title: "Rear assembly".into(),
        ..Default::default()
    });
    h.app.main_section = MainSection::Drawings;
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let add = accessible_control_rect(&mut h, tr!("drawings.add"));
    let title = text_position(&output, &tr!("cutting_view.sheets").to_uppercase());
    let export = text_position(&output, tr!("common.export_pdf"));
    assert!(add.left() > title.x && add.right() < h.size.x / 2.);
    assert!((add.center().y - title.y).abs() < 4.);
    assert!(find_text_position(&output, tr!("drawings.add")).is_none());
    assert!(export.x > h.size.x / 2. && export.y > h.size.y - 65.);
    let remove = accessible_control_position(&mut h, &tr!("tag_menu.delete", tr!("drawings.assembly")));
    h.click(remove);
    assert_eq!(h.app.doc.drawings.sheets.len(), 1);
    assert_eq!(h.app.doc.drawings.sheets[0].title, "Rear assembly");
    change_drawing_front_view(&mut h, 0, false);
    let remove = accessible_control_position(&mut h, &tr!("tag_menu.delete", "Rear assembly"));
    h.click(remove);
    assert!(h.app.doc.drawings.sheets.is_empty());
    assert!(h.app.project.modified);
    let checkpoint = h.app.doc.checkpoint(&h.app.doc.model, &h.app.doc.history);
    assert_eq!(serde_json::to_value(checkpoint).unwrap()["metadata"]["drawings"]["sheets"], serde_json::json!([]));
    let bytes = crate::project_files::encode(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    h.app.doc = crate::project_files::decode(&bytes).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    assert!(h.app.doc.drawings.sheets.is_empty());
    let menu = open_add_sheet_menu(&mut h);
    h.click(menu_text_position(&menu, tr!("drawings.assembly")));
    assert_eq!(h.app.doc.drawings.sheets, vec![benchup_core::DrawingSheet::default()]);
}

#[test]
fn app_bar_tabs_and_buttons_share_their_heights() {
    let mut h = Harness::new();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.size.x = 1440.;
    h.ctx.enable_accesskit();
    let mut nodes = std::collections::BTreeMap::new();
    for _ in 0..2 {
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        if let Some(update) = frame.platform_output.accesskit_update {
            nodes.extend(update.nodes);
        }
    }
    let size = |label: &str| {
        nodes
            .values()
            .filter(|node| node.label() == Some(label))
            .filter_map(|node| node.bounds())
            .find(|bounds| bounds.y1 <= 64.)
            .map(|bounds| (bounds.width().round(), bounds.height().round()))
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    for label in ["Design", "Joinery", "Shaping", "Assembly", "Cut list", "Estimate", "Drawings"] {
        assert_eq!(size(label).1, 32., "{label}");
    }
    let theme = if h.ctx.global_style().visuals.dark_mode {
        tr!("app.switch_to_light_mode")
    } else {
        tr!("app.switch_to_dark_mode")
    };
    for label in [tr!("common.undo"), tr!("common.redo"), theme] {
        assert_eq!(size(label), (32., 32.), "{label}");
    }
    assert_eq!(size(tr!("app.suggest_a_feature")).1, 32.);
}

#[test]
fn app_bar_indicator_slides_and_retargets_between_sections() {
    let mut h = Harness::new();
    crate::test_ui::add_part(&mut h.app.doc.model);
    h.ctx
        .style_mut_of(h.ctx.theme(), |style| style.animation_time = 0.14);
    // The open stage is the one raised surface in the recessed bar.
    let dark = h.ctx.global_style().visuals.dark_mode;
    let controls = ControlPalette::new(dark);
    let fill = if dark { controls.subtle } else { controls.surface };
    let indicator = |output: egui::FullOutput| {
        let in_bar = |radius: u8| {
            output.shapes.iter().filter_map(move |shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.corner_radius == egui::CornerRadius::same(radius)
                        && rect.rect.bottom() < 64. =>
                {
                    Some((rect.rect, rect.fill))
                }
                _ => None,
            })
        };
        let bars: Vec<Rect> = in_bar(11).map(|(rect, _)| rect).collect();
        let mut rects = in_bar(8)
            .filter(|(rect, color)| *color == fill && bars.iter().any(|bar| bar.contains(rect.center())))
            .map(|(rect, _)| rect);
        let rect = rects.next().expect("stage indicator");
        assert!(rects.next().is_none());
        rect
    };
    let cut_list = accessible_control_position(&mut h, "Cut list");
    let design = indicator(h.frame(vec![], egui::Modifiers::NONE));
    let start = indicator(h.click(cut_list));
    assert_eq!(h.app.main_section, MainSection::CutList);
    assert!(start.center().x >= design.center().x && start.center().x < cut_list.x);
    let moving = indicator(h.frame(vec![], egui::Modifiers::NONE));
    assert!(moving.center().x > start.center().x && moving.center().x < cut_list.x);

    h.app.main_section = MainSection::Design;
    let reversal = indicator(h.frame(vec![], egui::Modifiers::NONE));
    assert!(reversal.center().x > design.center().x && reversal.center().x < cut_list.x);
    h.time += 0.2;
    assert_eq!(indicator(h.frame(vec![], egui::Modifiers::NONE)), design);

    h.app.main_section = MainSection::CutList;
    h.size.x = 800.;
    h.frame(vec![], egui::Modifiers::NONE);
    h.time += 0.2;
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let nodes = &frame
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes;
    let button = |label: &str| {
        nodes
            .iter()
            .find(|(_, node)| {
                node.label() == Some(label) && node.bounds().is_some_and(|r| r.y1 < 64.)
            })
            .unwrap()
    };
    let (design_id, _) = *button("Design");
    let bounds = button("Cut list").1.bounds().unwrap();
    let compact = indicator(frame);
    assert_eq!(
        compact,
        Rect::from_min_max(
            egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
            egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
        )
    );

    h.frame_events(vec![egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Focus,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: design_id,
            data: None,
        },
    )]);
    h.key(Key::Enter);
    assert_eq!(h.app.main_section, MainSection::Design);
    let moving = indicator(h.frame(vec![], egui::Modifiers::NONE));
    assert!(moving.center().x < compact.center().x);
}

#[test]
fn toolbar_background_drags_and_double_click_toggles_maximize() {
    let mut h = Harness::new();
    let pos = egui::pos2(950., 56.);
    h.pointer(pos, egui::PointerButton::Primary, true, false);
    let output = h.frame(
        vec![egui::Event::PointerMoved(pos + egui::vec2(20., 0.))],
        egui::Modifiers::NONE,
    );
    assert!(window_commands(&output).contains(&egui::ViewportCommand::StartDrag));

    for maximized in [false, true] {
        let mut h = Harness::new();
        h.maximized = maximized;
        h.click(pos);
        let output = h.click(pos);
        assert_eq!(
            window_commands(&output),
            &[egui::ViewportCommand::Maximized(!maximized)]
        );
    }
}

#[test]
fn undecorated_window_keeps_resize_grips_and_disables_them_when_maximized() {
    let mut h = Harness::new();
    let pos = egui::pos2(1438., 898.);
    let output = h.pointer(pos, egui::PointerButton::Primary, true, false);
    assert_eq!(
        window_commands(&output),
        &[egui::ViewportCommand::BeginResize(
            egui::ResizeDirection::SouthEast
        )]
    );
    h.pointer(pos, egui::PointerButton::Primary, false, false);
    h.maximized = true;
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.pointer(pos, egui::PointerButton::Primary, true, false);
    assert!(window_commands(&output).is_empty());
}

#[test]
fn shape_tools_create_faces_and_undo_as_one_operation() {
    for (key, tool, edges) in [
        (Key::R, Tool::Rectangle, 4),
        (Key::C, Tool::Circle, 48),
        (Key::G, Tool::Polygon, 6),
    ] {
        let mut h = Harness::new();
        h.key(key);
        assert_eq!(h.app.tool, tool);
        h.click(h.at(DVec3::ZERO));
        let end = h.at(DVec3::new(2., 1.5, 0.));
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        assert!(
            h.app.doc.model.edges.is_empty(),
            "preview must not edit geometry"
        );
        h.click(end);
        assert_eq!(h.app.doc.model.edges.len(), edges, "{tool:?}");
        assert_eq!(h.app.doc.model.faces.len(), 1, "{tool:?}");
        assert_eq!(h.app.doc.model.objects.len(), 1);
        let (&id, group) = h.app.doc.model.objects.first_key_value().unwrap();
        assert_eq!(group.kind, ObjectKind::Group);
        assert_eq!(group.name, tool.label());
        assert_eq!(group.entities.len(), edges + 1);
        assert_eq!(h.app.selected, BTreeSet::from([id]));
        assert!(h.app.object_rename.is_none(), "{tool:?}");
        h.app.doc.model.validate().unwrap();
        h.app.undo(&h.ctx, false);
        assert!(h.app.doc.model.edges.is_empty());
        assert!(h.app.doc.model.objects.is_empty());
        h.app.undo(&h.ctx, true);
        assert_eq!(h.app.doc.model.objects[&id].name, tool.label());
        assert_eq!(h.app.doc.model.edges.len(), edges);
        assert_eq!(h.app.doc.model.faces.len(), 1);
    }
}

#[test]
fn drawing_menu_switches_tools_and_remembers_the_choice() {
    let mut h = Harness::new();
    for tool in Tool::DRAWING {
        let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
        h.click(text_position(&output, tr!("sketch.tool")));
        let output = h.frame(vec![], egui::Modifiers::NONE);
        for option in Tool::DRAWING {
            assert_menu_icon(&output, option.label());
        }
        let freehand = menu_text_position(&output, Tool::Freehand.label());
        let stock = menu_text_position(&output, Tool::Sketch.label());
        assert!(stock.y - freehand.y > 32.);
        let pos = menu_text_position(&output, tool.label());
        let output = h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
        let target = menu_text_position(&output, tool.label());
        h.click(target);
        assert_eq!(h.app.tool, tool);
        assert_eq!(h.app.drawing_tool, tool);
        assert!(h.app.doc.model.edges.is_empty());
        h.key(Key::Space);
        assert_eq!(h.app.drawing_tool, tool);
    }
}

fn rail_separator_positions(output: &egui::FullOutput) -> Vec<Pos2> {
    fn collect(shape: &egui::Shape, positions: &mut Vec<Pos2>) {
        match shape {
            egui::Shape::LineSegment { points, .. }
                if points[0].x == points[1].x && points[1].y - points[0].y == 42. =>
            {
                positions.push(points[0] + (points[1] - points[0]) * 0.5);
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes { collect(shape, positions); }
            }
            _ => {}
        }
    }
    let mut positions = Vec::new();
    for shape in &output.shapes { collect(&shape.shape, &mut positions); }
    positions.sort_by(|a, b| a.x.total_cmp(&b.x));
    positions
}

#[test]
fn tool_rail_context_menu_adds_and_removes_separators_without_activating_tools() {
    // Cover a plain tool and a group with a hover flyout.
    for tool in [Tool::Move, Tool::Line] {
        let mut h = Harness::new();
        h.app.tool_rail_separators.clear();
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let label = if tool == Tool::Line { tr!("sketch.tool") } else { tool.label() };
        let point = text_position(&output, label);
        let menu = open_context_menu(&mut h, point);
        h.click(menu_text_position(&menu, tr!("tools.add_separator")));
        let slot = h.app.tool_rail_order.iter().position(|&item| item == tool).unwrap() + 1;
        assert_eq!(h.app.tool_rail_separators, vec![slot]);
        assert_eq!(h.app.tool, Tool::Select);

        let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
        let separator = rail_separator_positions(&output)[0];
        // The separator's column offers removal even above the visible line.
        let menu = open_context_menu(&mut h, egui::pos2(separator.x, separator.y - 25.));
        h.click(menu_text_position(&menu, tr!("tools.remove_separator")));
        assert!(h.app.tool_rail_separators.is_empty());
        assert_eq!(h.app.tool, Tool::Select);
        assert!(!h.app.project.modified);
        assert!(h.app.doc.history.is_empty());
    }
}

#[test]
fn tool_rail_blank_space_context_menu_adds_outer_separators() {
    let mut h = Harness::new();
    h.app.tool_rail_separators.clear();
    // The frame margins before the first and after the last tool are interactive.
    for (first, slot) in [(true, 0), (false, Tool::RAIL.len())] {
        h.frame(vec![], egui::Modifiers::NONE);
        let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
        let point = if first { rail.left_center() + Vec2::X * 3. }
            else { rail.right_center() - Vec2::X * 3. };
        let menu = open_context_menu(&mut h, point);
        h.click(menu_text_position(&menu, tr!("tools.add_separator")));
        assert!(h.app.tool_rail_separators.contains(&slot));
    }
    assert_eq!(h.app.tool_rail_separators, vec![0, Tool::RAIL.len()]);
    assert!(!h.app.project.modified);
}

#[test]
fn separators_drag_left_right_and_to_the_end_without_activating_tools() {
    for (source, target_tool, before) in [
        (0, Tool::Move, false),
        (3, Tool::Select, true),
        (0, Tool::Scale, false),
    ] {
        let mut h = Harness::new();
        h.app.tool_rail_separators = vec![source];
        let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
        let start = rail_separator_positions(&output)[0];
        let label = if target_tool == Tool::Scale { tr!("tools.advanced") } else { target_tool.label() };
        let end = text_position(&output, label) + egui::vec2(if before { -20. } else { 20. }, 0.);
        let insertion = h.app.tool_rail_order.iter().position(|&tool| tool == target_tool).unwrap()
            + usize::from(!before);
        let order = h.app.tool_rail_order.clone();
        h.pointer(start, egui::PointerButton::Primary, true, false);
        h.frame(vec![egui::Event::PointerMoved(start + egui::vec2(12., 0.))], egui::Modifiers::NONE);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        assert!(egui::DragAndDrop::has_payload_of_type::<RailSeparatorDrag>(&h.ctx));
        assert_eq!(h.app.tool_rail_separators, vec![source], "preview must not change saved positions");
        h.pointer(end, egui::PointerButton::Primary, false, false);
        assert_eq!(h.app.tool_rail_separators, vec![insertion]);
        assert_eq!(h.app.tool_rail_order, order);
        assert_eq!(h.app.tool, Tool::Select);
        assert!(!h.app.project.modified);
        assert!(h.app.doc.history.is_empty());
    }
}

#[test]
fn separator_drag_cancellation_and_occupied_boundaries_preserve_the_layout() {
    for cancel in [false, true] {
        let mut h = Harness::new();
        h.app.tool_rail_separators = vec![0, 1];
        let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
        let start = rail_separator_positions(&output)[0];
        let end = if cancel { egui::pos2(500., 400.) } else { text_position(&output, Tool::Select.label()) + Vec2::X * 20. };
        h.pointer(start, egui::PointerButton::Primary, true, false);
        h.frame(vec![egui::Event::PointerMoved(start + egui::vec2(12., 0.))], egui::Modifiers::NONE);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        h.pointer(end, egui::PointerButton::Primary, false, false);
        assert_eq!(h.app.tool_rail_separators, vec![0, 1]);
        assert_eq!(h.app.tool, Tool::Select);
        assert!(!h.app.project.modified);
    }
}

#[test]
fn dragging_rail_tools_preserves_separator_boundaries() {
    let mut h = Harness::new();
    h.app.tool_rail_separators = vec![1, 3];
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let start = text_position(&output, Tool::Move.label()) - egui::vec2(0., 12.);
    let end = text_position(&output, Tool::Select.label()) - Vec2::X * 20.;
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(start - Vec2::X * 12.)], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.tool_rail_order[0], Tool::Move);
    assert_eq!(h.app.tool_rail_separators, vec![1, 3]);
    assert_eq!(h.app.tool, Tool::Select);
    assert!(!h.app.project.modified);
}

#[test]
fn dragging_a_rail_tool_reorders_without_activating_it() {
    let mut h = Harness::new();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let start = text_position(&output, "Move") - egui::vec2(0., 12.);
    let end = text_position(&output, "Select") - Vec2::X * 20.;
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(start - Vec2::X * 12.)], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.tool_rail_order[0], Tool::Move);
    assert_eq!(h.app.tool, Tool::Select);
    assert!(!h.app.project.modified);
}

#[test]
fn tool_rail_flyouts_open_on_hover_without_changing_the_tool() {
    let mut h = Harness::new();
    for (label, option) in [
        ("Sketch", Tool::Rectangle),
        ("Advanced", Tool::Protractor),
        ("Advanced", Tool::Intersect),
        ("Advanced", Tool::Scale),
    ] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let rail = text_position(&output, label);
        h.frame(vec![egui::Event::PointerMoved(rail)], egui::Modifiers::NONE);
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        assert!(egui::Popup::is_any_open(&h.ctx));
        assert_menu_icon(&menu, option.label());
        assert_eq!(h.app.tool, Tool::Select);
    }
}

#[test]
fn tool_rail_flyouts_close_after_leaving_parent_and_menu() {
    let mut h = Harness::new();
    for (label, option) in [
        ("Sketch", Tool::Rectangle),
        ("Advanced", Tool::Protractor),
        ("Advanced", Tool::Intersect),
    ] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let rail = text_position(&output, label);
        h.frame(vec![egui::Event::PointerMoved(rail)], egui::Modifiers::NONE);
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        let item = menu_text_position(&menu, option.label());
        h.frame(vec![egui::Event::PointerMoved(item)], egui::Modifiers::NONE);
        assert!(egui::Popup::is_any_open(&h.ctx));
        h.frame(vec![egui::Event::PointerMoved(rail)], egui::Modifiers::NONE);
        assert!(egui::Popup::is_any_open(&h.ctx));
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(500., 400.))], egui::Modifiers::NONE);
        assert!(!egui::Popup::is_any_open(&h.ctx));
        h.frame(vec![egui::Event::PointerMoved(rail)], egui::Modifiers::NONE);
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(egui::Popup::is_any_open(&h.ctx));
        h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
        assert!(!egui::Popup::is_any_open(&h.ctx));
        assert_eq!(h.app.tool, Tool::Select);
    }
}

#[test]
fn clicking_a_tool_group_reactivates_its_last_used_tool() {
    for options in [
        &Tool::DRAWING[..],
        &Tool::MEASUREMENT_MENU[..],
        &Tool::SOLID[..],
        &Tool::ADVANCED[..],
    ] {
        let mut h = Harness::new();
        h.size.y = 2000.;
        for &tool in options {
            h.app.set_tool(tool);
            h.app.set_tool(Tool::Select);
            let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
            let label = if tool.is_advanced() {
                tr!("tools.advanced")
            } else {
                tr!("sketch.tool")
            };
            let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
            let button = output.shapes.iter().find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    let center = text.pos + text.galley.rect.center().to_vec2();
                    if text.galley.job.text == label && rail.contains(center) {
                        return Some(center);
                    }
                }
                None
            }).expect("group button on rail");
            h.click(button);
            assert_eq!(h.app.tool, tool, "clicking the group must reactivate {tool:?}");
            let menu = h.frame(vec![], egui::Modifiers::NONE);
            assert!(egui::Popup::is_any_open(&h.ctx));
            for &option in options {
                assert_menu_icon(&menu, option.label());
            }
            assert!(!h.app.project.modified);
            assert!(h.app.doc.history.is_empty());
        }
    }
}

#[test]
fn rail_drag_promotes_menu_items_and_groups_tools_after_hover() {
    let mut h = Harness::new();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let extrude = text_position(&output, Tool::PushPull.label());
    let advanced = text_position(&output, tr!("tools.advanced"));
    h.frame(vec![egui::Event::PointerMoved(advanced)], egui::Modifiers::NONE);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    let offset = menu_text_position(&menu, Tool::Offset.label());
    let drag = |h: &mut Harness, from: Pos2, to: Pos2| {
        h.pointer(from, egui::PointerButton::Primary, true, false);
        h.frame(vec![egui::Event::PointerMoved(from + Vec2::X * 10.)], egui::Modifiers::NONE);
        h.frame(vec![egui::Event::PointerMoved(to)], egui::Modifiers::NONE);
    };
    let edge = extrude + Vec2::X * 24.;
    drag(&mut h, offset, edge);
    h.pointer(edge, egui::PointerButton::Primary, false, false);
    assert_eq!(&h.app.tool_rail_order[3..5], &[Tool::PushPull, Tool::Offset]);

    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    h.time += 1.;
    let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let extrude = text_position(&output, Tool::PushPull.label());
    let move_button = text_position(&output, Tool::Move.label());
    drag(&mut h, extrude, move_button);
    h.time += 0.5;
    h.frame(vec![], egui::Modifiers::NONE);
    h.pointer(move_button, egui::PointerButton::Primary, false, false);
    assert!(h.app.rail_groups.iter().any(|g| g.members == [Tool::Move, Tool::PushPull]));
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    h.time += 1.;
    let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let offset = text_position(&output, Tool::Offset.label());
    let advanced = text_position(&output, tr!("tools.advanced"));
    drag(&mut h, offset, advanced);
    h.time += 0.5;
    h.frame(vec![], egui::Modifiers::NONE);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    let scale = menu_text_position(&menu, Tool::Scale.label()) - Vec2::Y * 4.;
    h.frame(vec![egui::Event::PointerMoved(scale)], egui::Modifiers::NONE);
    h.pointer(scale, egui::PointerButton::Primary, false, false);
    assert!(h.app.rail_groups.iter().any(|g| g.members.starts_with(&[Tool::Offset, Tool::Scale])));
    assert!(tool_rail::valid_layout(&h.app.tool_rail_order, &h.app.rail_groups));
    assert_eq!(h.app.tool, Tool::Select);
    assert!(!h.app.project.modified);
}

#[test]
fn rail_drag_cancel_leaves_the_source_in_its_menu() {
    for escape in [false, true] {
        let mut h = Harness::new();
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let advanced = text_position(&output, tr!("tools.advanced"));
        h.frame(vec![egui::Event::PointerMoved(advanced)], egui::Modifiers::NONE);
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        let source = menu_text_position(&menu, Tool::Scale.label());
        let groups = h.app.rail_groups.clone();
        h.pointer(source, egui::PointerButton::Primary, true, false);
        h.frame(vec![egui::Event::PointerMoved(source + Vec2::X * 12.)], egui::Modifiers::NONE);
        assert!(egui::DragAndDrop::has_payload_of_type::<tool_rail::RailDrag>(&h.ctx));
        let end = if escape {
            h.key(Key::Escape);
            text_position(&output, Tool::Move.label())
        } else {
            h.app.viewport.center()
        };
        h.pointer(end, egui::PointerButton::Primary, false, false);
        assert_eq!(h.app.tool_rail_order, Tool::RAIL);
        assert_eq!(h.app.rail_groups, groups);
        assert_eq!(h.app.tool, Tool::Select);
    }
}

#[test]
fn dragging_a_tool_group_reorders_without_reactivating_its_tool() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Circle);
    h.app.set_tool(Tool::Select);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let start = text_position(&output, tr!("sketch.tool")) - egui::vec2(0., 12.);
    let end = text_position(&output, Tool::Select.label()) - Vec2::X * 20.;
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(start - Vec2::X * 12.)], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.tool_rail_order[0], Tool::Line);
    assert_eq!(h.app.tool, Tool::Select);
    assert_eq!(h.app.drawing_tool, Tool::Circle);
    assert!(!h.app.project.modified);
}

#[test]
fn toolbar_order_and_measurement_flyout_defaults_and_remembers_the_choice() {
    let mut h = Harness::new();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let labels = [
        "Select",
        "Sketch",
        "Orbit",
        "Extrude",
        "Move",
        "Rotate",
        "Measure",
        "Advanced",
    ];
    let positions: Vec<_> = labels
        .iter()
        .map(|label| text_position(&output, label))
        .collect();
    let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
    assert!(positions.iter().all(|&pos| rail.contains(pos)));
    assert!(positions.windows(2).all(|pair| pair[0].x < pair[1].x));
    let separators = rail_separator_positions(&output);
    assert_eq!(separators.len(), 2);
    for (separator, index) in separators.iter().zip([3, 6]) {
        assert!(positions[index - 1].x < separator.x && separator.x < positions[index].x);
    }
    assert_eq!(h.app.measurement_tool, Tool::Dimensions);
    assert_eq!(h.app.solid_tool, Tool::Union);
    h.click(text_position(&output, "Measure"));
    assert_eq!(h.app.tool, Tool::TapeMeasure);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert_eq!(h.app.measurement_tool, Tool::Dimensions);
    let rail = text_position(&output, "Advanced");
    for tool in Tool::MEASUREMENT_MENU {
        h.click(rail);
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        for option in Tool::MEASUREMENT_MENU {
            assert_menu_icon(&menu, option.label());
        }
        h.click(menu_text_position(&menu, tool.label()));
        assert_eq!(h.app.tool, tool);
        assert_eq!(h.app.measurement_tool, tool);
        assert!(!egui::Popup::is_any_open(&h.ctx));
        h.key(Key::Space);
        assert_eq!(h.app.measurement_tool, tool);
    }
    h.key(Key::I);
    assert_eq!(h.app.measurement_tool, Tool::Dimensions);
    h.key(Key::T);
    assert_eq!(h.app.tool, Tool::TapeMeasure);
    assert_eq!(h.app.measurement_tool, Tool::Dimensions);
    h.key(Key::A);
    assert_eq!(h.app.measurement_tool, Tool::Protractor);
    assert!(h.app.doc.model.edges.is_empty());
}

#[test]
fn floating_toolbar_fits_the_viewport_and_scrolls_without_zooming_the_model() {
    let mut h = Harness::new();
    h.app.inspector = false;
    h.size.x = 560.;
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
    let hint = text_position(&output, tr!("tools.select_hint"));
    assert!((hint.x - rail.center().x).abs() < 1.);
    assert!(hint.y < rail.top());
    assert!(h.app.viewport.contains_rect(rail));
    assert!(h.app.compass_center().unwrap().y + COMPASS_RADIUS < rail.top());

    let camera = h.app.doc.camera.clone();
    h.frame(
        vec![
            egui::Event::PointerMoved(rail.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                delta: egui::vec2(0., -10000.),
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.doc.camera, camera);
    assert_eq!(h.app.tool, Tool::Select);
    let output = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let button = text_position(&output, tr!("tools.advanced"));
    assert!(rail.contains(button));
    h.click(button);
    assert_eq!(h.app.tool, Tool::Scale);
    assert!(h.app.doc.history.is_empty());
}

#[test]
fn freehand_drag_commits_a_stroke_and_escape_cancels_it() {
    let mut h = Harness::new();
    h.key(Key::D);
    let start = h.at(DVec3::ZERO);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    for point in [
        DVec3::new(1., 0.5, 0.),
        DVec3::new(2., 0.3, 0.),
        DVec3::new(3., 1., 0.),
    ] {
        let pos = h.at(point);
        h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
    }
    assert!(h.app.doc.model.edges.is_empty());
    let end = h.at(DVec3::new(3., 1., 0.));
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.doc.model.edges.len(), 3);
    h.app.doc.model.validate().unwrap();
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.edges.is_empty());
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.key(Key::Escape);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert!(h.app.doc.model.edges.is_empty());
    assert!(h.app.drawing.is_none());
}

#[test]
fn shape_previews_cancel_and_degenerate_rectangles_do_not_commit() {
    let mut h = Harness::new();
    h.key(Key::R);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X * 2.));
    assert!(h.app.doc.model.edges.is_empty());
    assert!(h.app.drawing.is_some());
    h.key(Key::Escape);
    assert!(h.app.drawing.is_none());
    h.click(h.at(DVec3::ZERO));
    h.key(Key::C);
    assert!(h.app.drawing.is_none());
    assert!(h.app.doc.model.edges.is_empty());
}

#[test]
fn shapes_stay_on_the_starting_face_plane() {
    let mut h = Harness::new();
    let corners = [
        DVec3::new(-4., 0., 0.),
        DVec3::new(4., 0., 0.),
        DVec3::new(4., 0., 5.),
        DVec3::new(-4., 0., 5.),
    ];
    for i in 0..4 {
        h.app
            .doc
            .model
            .add_edge(corners[i], corners[(i + 1) % 4])
            .unwrap();
    }
    h.key(Key::R);
    h.click(h.at(DVec3::new(-1., 0., 1.)));
    assert!(h.app.drawing.as_ref().unwrap().normal.dot(DVec3::Y).abs() > 0.99);
    let end = h.at(DVec3::new(1., 0., 3.));
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    let preview = h.app.drawing_points();
    assert!(
        preview.iter().all(|point| point.y.abs() < 1e-6),
        "preview={preview:?}, snap={:?}, normal={:?}",
        h.app.snap,
        h.app.drawing.as_ref().map(|d| d.normal)
    );
    h.click(end);
    assert_eq!(h.app.doc.model.edges.len(), 8);
    h.app.doc.model.validate().unwrap();
}

#[test]
fn click_line_precision_and_axis_lock_through_real_ui() {
    let mut h = Harness::new();
    h.key(Key::L);
    let start = h.at(DVec3::ZERO);
    h.click(start);
    assert_eq!(h.app.line_start, Some(DVec3::ZERO));
    h.key(Key::ArrowUp);
    assert_eq!(h.app.lock, Some(Axis::Z));
    let end = h.at(DVec3::Z * 3.);
    h.frame(
        vec![
            egui::Event::PointerMoved(end),
            egui::Event::Text("2.5".into()),
        ],
        egui::Modifiers::NONE,
    );
    h.key(Key::Enter);
    assert_eq!(h.app.doc.model.edges.len(), 1);
    let e = h.app.doc.model.edges.values().next().unwrap();
    let (a, b) = h.app.doc.model.points(e);
    assert!(a.distance(DVec3::ZERO) < 1e-7);
    assert!(b.distance(DVec3::Z * 2.5) < 1e-5);
    h.key(Key::Escape);
    assert!(h.app.line_start.is_none());
    assert_eq!(h.app.doc.model.edges.len(), 1);
}

#[test]
fn live_preview_and_click_snap_every_segment_in_a_line_chain() {
    let mut h = Harness::new();
    h.key(Key::L);
    h.click(h.at(DVec3::ZERO));
    for (index, axis) in [Axis::X, Axis::Y, Axis::Z].into_iter().enumerate() {
        let start = h.app.line_start.unwrap();
        let screen_start = h.at(start);
        let direction = (h.at(start + axis.vector()) - screen_start).normalized();
        // Include a short second segment inside the old 16-pixel dead zone.
        let distance = if index == 1 { 9. } else { 75. };
        let cursor =
            screen_start + direction * distance + egui::vec2(-direction.y, direction.x) * 0.5;
        h.frame(
            vec![egui::Event::PointerMoved(cursor)],
            egui::Modifiers::NONE,
        );
        let preview = h.app.snap.unwrap();
        assert_eq!(preview.kind, Inference::Axis(axis));
        assert!((preview.point - start).cross(axis.vector()).length() < 1e-6);
        assert!(preview.point.distance(start) > 1e-3);
        assert_eq!(
            h.app.doc.model.edges.len(),
            index,
            "Moving the preview must not create an edge"
        );
        h.click(cursor);
        assert!(
            h.app.line_start.unwrap().distance(preview.point) < 1e-6,
            "Click must apply the preview's snapped point"
        );
        assert_eq!(h.app.doc.model.edges.len(), index + 1);
    }
}

#[test]
fn perpendicular_preview_and_click_acquire_nearby_existing_edge() {
    let mut h = Harness::new();
    let start = DVec3::X * 4.;
    h.app.doc.model.add_edge(DVec3::ZERO, start).unwrap();
    h.app
        .doc
        .model
        .add_edge(DVec3::new(4.15, 1., 0.), DVec3::new(4.15, 7., 0.))
        .unwrap();
    let group = h.app.doc.model.make_object(
        &h.app.doc.model.selectable_entities(), false, "Connected edges",
    ).unwrap();
    assert!(h.app.doc.model.enter_object(group));
    h.key(Key::L);
    h.click(h.at(start));
    let target = DVec3::new(4.15, 3., 0.);
    let cursor = h.at(target);
    h.frame(
        vec![egui::Event::PointerMoved(cursor)],
        egui::Modifiers::NONE,
    );
    let preview = h.app.snap.unwrap();
    assert_eq!(preview.kind, Inference::OnEdge);
    assert!(preview.point.distance(target) < 1e-5);
    h.click(cursor);
    assert!(h.app.line_start.unwrap().distance(preview.point) < 1e-6);
    assert_eq!(h.app.doc.model.edges.len(), 4);
    h.app.doc.model.validate().unwrap();
}

#[test]
fn precision_commit_uses_current_pointer_even_when_it_moved_in_the_same_frame() {
    let mut h = Harness::new();
    h.key(Key::L);
    h.click(h.at(DVec3::ZERO));
    let start = h.app.line_start.unwrap();
    h.frame(
        vec![egui::Event::PointerMoved(h.at(start + DVec3::X * 3.))],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.snap.unwrap().kind, Inference::Axis(Axis::X));
    let current = h.at(start + DVec3::Y * 3.);
    h.frame(
        vec![
            egui::Event::PointerMoved(current),
            egui::Event::Text("2".into()),
            egui::Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.doc.model.edges.len(), 1);
    assert!(h.app.line_start.unwrap().distance(start + DVec3::Y * 2.) < 1e-6);
}

#[test]
fn mouse_inversions_apply_regardless_of_the_selected_settings_device() {
    for (kind, middle_mouse_pan) in [
        (settings::NavigationType::MouseTrackpad, false),
        (settings::NavigationType::MouseTrackpad, true),
        (settings::NavigationType::SpaceMouse, false),
        (settings::NavigationType::SpaceMouse, true),
    ] {
        for inverted in [false, true] {
            let mut h = Harness::new();
            h.app.general_settings.navigation_type = kind;
            h.app.general_settings.middle_mouse_pan = middle_mouse_pan;
            h.app.general_settings.orbit_speed = 1.7;
            h.app.general_settings.pan_speed = 0.5;
            h.app.general_settings.invert_orbit = inverted;
            h.app.general_settings.invert_pan = inverted;
            h.app.general_settings.reverse_zoom = inverted;
            h.app.general_settings.space_mouse.invert_orbit = !inverted;
            h.app.general_settings.space_mouse.invert_pan = !inverted;
            h.app.general_settings.space_mouse.invert_zoom = !inverted;
            let direction = if inverted { -1. } else { 1. };
            let start = h.app.viewport.center();
            let delta = egui::vec2(12., 8.);
            let orbit_modifiers = if middle_mouse_pan { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
            let pan_modifiers = if middle_mouse_pan { egui::Modifiers::NONE } else { egui::Modifiers::SHIFT };
            h.pointer(start, egui::PointerButton::Middle, true, middle_mouse_pan);
            let mut expected = h.app.doc.camera.clone();
            expected.orbit_around(dv(delta) * (1.7 * direction), DVec3::ZERO);
            h.frame(
                vec![egui::Event::PointerMoved(start + delta)],
                orbit_modifiers,
            );
            assert_eq!(h.app.doc.camera, expected);
            h.pointer(start + delta, egui::PointerButton::Middle, false, middle_mouse_pan);

            h.pointer(start, egui::PointerButton::Middle, true, !middle_mouse_pan);
            let mut expected = h.app.doc.camera.clone();
            expected.pan(
                dv(delta) * (0.5 * direction),
                h.app.viewport.height() as f64,
            );
            h.frame(
                vec![egui::Event::PointerMoved(start + delta)],
                pan_modifiers,
            );
            assert_eq!(h.app.doc.camera, expected);
            h.pointer(start + delta, egui::PointerButton::Middle, false, !middle_mouse_pan);

            let distance = h.app.doc.camera.distance;
            h.frame(
                vec![
                    egui::Event::PointerMoved(start),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        delta: egui::vec2(0., 60.),
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                egui::Modifiers::NONE,
            );
            assert_ne!(h.app.doc.camera.distance, distance);
            assert_eq!(h.app.doc.camera.distance > distance, inverted);
        }
    }
}

#[test]
fn trackpad_pan_orbit_and_pinch_preserve_pending_line_and_mouse_wheel_zoom() {
    use egui::{MouseWheelSource::*, TouchPhase::*};

    let mut h = Harness::new();
    h.ctx.set_os(egui::os::OperatingSystem::Mac);
    h.app.general_settings.trackpad_gestures = true;
    h.app.set_tool(Tool::Line);
    h.app.line_start = Some(DVec3::ZERO);
    let center = h.app.viewport.center();
    let delta = egui::vec2(16., 8.);
    let mut expected = h.app.doc.camera.clone();
    h.frame_events(vec![
        egui::Event::PointerMoved(center),
        viewport_scroll_event(Trackpad, Start, Vec2::ZERO, false),
        viewport_scroll_event(Trackpad, Move, delta, false),
    ]);
    expected.pan(dv(delta), h.app.viewport.height() as f64);
    assert_eq!(h.app.doc.camera, expected);

    h.frame_events(vec![
        viewport_scroll_event(Trackpad, End, Vec2::ZERO, false),
        viewport_scroll_event(Trackpad, Start, Vec2::ZERO, true),
        viewport_scroll_event(Trackpad, Move, delta, true),
    ]);
    expected.orbit_around(dv(delta), DVec3::ZERO);
    assert_eq!(h.app.doc.camera, expected);
    h.frame_events(vec![
        viewport_scroll_event(Trackpad, Move, delta, true),
        viewport_scroll_event(Trackpad, End, Vec2::ZERO, false),
        viewport_scroll_event(Momentum, Start, Vec2::ZERO, false),
        viewport_scroll_event(Momentum, Move, delta * 10., false),
    ]);
    expected.orbit_around(dv(delta), DVec3::ZERO);
    assert_eq!(h.app.doc.camera, expected);
    h.frame_events(vec![]);
    assert_eq!(h.app.doc.camera, expected);

    h.frame_events(vec![
        viewport_scroll_event(Momentum, End, Vec2::ZERO, false),
        egui::Event::Zoom(2.),
    ]);
    assert!((h.app.doc.camera.distance - expected.distance / 2.).abs() < 1e-5);
    let zoomed = h.app.doc.camera.clone();
    h.frame_events(vec![viewport_scroll_event(Wheel, Move, delta, false)]);
    assert_eq!(h.app.doc.camera.yaw, zoomed.yaw);
    assert!(h.app.doc.camera.distance < zoomed.distance);
    assert_eq!(h.app.line_start, Some(DVec3::ZERO));
    assert!(h.app.doc.model.edges.is_empty());
}

#[test]
fn trackpad_gestures_are_opt_in_and_only_start_on_the_canvas() {
    use egui::{MouseWheelSource::Trackpad, TouchPhase::*};

    let mut h = Harness::new();
    let center = h.app.viewport.center();
    let delta = egui::vec2(10., 8.);
    let before = h.app.doc.camera.clone();
    h.frame_events(vec![egui::Event::PointerMoved(center), egui::Event::Zoom(2.)]);
    assert_eq!(h.app.doc.camera, before);
    h.frame_events(vec![
        viewport_scroll_event(Trackpad, Start, Vec2::ZERO, false),
        viewport_scroll_event(Trackpad, Move, delta, false),
    ]);
    assert!(h.app.doc.camera.distance < before.distance);

    h.app.general_settings.trackpad_gestures = true;
    let before = h.app.doc.camera.clone();
    let view_buttons = h.app.viewport.min + egui::vec2(25., 23.);
    h.frame_events(vec![
        egui::Event::PointerMoved(view_buttons),
        viewport_scroll_event(Trackpad, Start, Vec2::ZERO, false),
        egui::Event::Zoom(2.),
    ]);
    h.frame_events(vec![
        egui::Event::PointerMoved(center),
        viewport_scroll_event(Trackpad, Move, delta, false),
        viewport_scroll_event(Trackpad, End, Vec2::ZERO, false),
    ]);
    assert_eq!(h.app.doc.camera, before);

    h.app.settings_open = true;
    h.frame_events(vec![egui::Event::Zoom(2.)]);
    assert_eq!(h.app.doc.camera, before);
}

fn viewport_scroll_event(
    source: egui::MouseWheelSource,
    phase: egui::TouchPhase,
    delta: Vec2,
    alt: bool,
) -> egui::Event {
    egui::Event::MouseWheel {
        unit: if source == egui::MouseWheelSource::Wheel {
            egui::MouseWheelUnit::Line
        } else {
            egui::MouseWheelUnit::Point
        },
        source,
        phase,
        delta,
        modifiers: egui::Modifiers { alt, ..Default::default() },
    }
}

#[test]
fn settings_fits_a_small_viewport_and_scrolls_to_the_last_section() {
    let mut h = Harness::new();
    let id = egui::Id::unique("general_settings");
    let preferred = egui::vec2(950., 720.);
    remember_modal_size(&h.ctx, "general_settings", preferred);
    h.app.settings_open = true;
    h.app.general_settings.section = settings::Section::StockPricing;
    h.app.general_settings.stock.wood.push(stock_settings::Stock::default());
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);

    h.size = egui::vec2(520., 360.);
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let modal = egui::AreaState::load(&h.ctx, id).unwrap().rect();
    assert!(
        Rect::from_min_size(Pos2::ZERO, h.size).contains_rect(modal),
        "{modal:?}"
    );
    let header = text_position(&output, "Language");
    let sidebar = text_position(&output, "WORKSPACE");
    let footer = text_position(&output, "Close");
    assert!(header.y < sidebar.y && sidebar.y < footer.y);
    assert!(modal.contains(header) && modal.contains(footer));
    h.frame(
        vec![
            egui::Event::PointerMoved(sidebar),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                delta: egui::vec2(0., -10000.),
                modifiers: egui::Modifiers::NONE,
            },
        ],
        egui::Modifiers::NONE,
    );
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let last_section = text_position(&output, "Export scales");
    assert!(last_section.y > header.y && last_section.y < footer.y);
    h.click(last_section);
    assert_eq!(h.app.general_settings.section, settings::Section::ExportScales);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Close"));
    assert!(!h.app.settings_open);
    assert_eq!(modal_size(&h.ctx, "general_settings"), Some(preferred));
}

#[test]
fn middle_mouse_setting_updates_the_shortcut_reference() {
    let mut h = Harness::new();
    for (pan, selected, option) in [
        (true, "Orbit (Shift to pan)", "Pan (Shift to orbit)"),
        (false, "Pan (Shift to orbit)", "Orbit (Shift to pan)"),
    ] {
        h.app.settings_open = true;
        h.app.general_settings.section = settings::Section::Navigation;
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, selected));
        // A popup's first frame is an invisible sizing pass; its options are
        // drawn from the next frame.
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, option));
        assert_eq!(h.app.general_settings.middle_mouse_pan, pan);
        h.app.settings_open = false;

        h.app.help = true;
        for (action, keys) in [
            ("Temporary orbit", if pan { "Shift + middle drag" } else { "Middle drag" }),
            ("Temporary pan", if pan { "Middle drag" } else { "Shift + middle drag" }),
        ] {
            h.app.shortcut_filter = action.into();
            h.frame(vec![], egui::Modifiers::NONE);
            let output = h.frame(vec![], egui::Modifiers::NONE);
            text_position(&output, action);
            text_position(&output, keys);
        }
        h.app.help = false;
    }
    assert!(!h.app.project.modified);
}

#[test]
fn middle_mouse_pan_switches_to_orbit_during_a_drag_and_updates_status() {
    let mut h = Harness::new();
    h.app.general_settings.middle_mouse_pan = true;
    h.key(Key::L);
    h.click(h.at(DVec3::ZERO));
    let start = h.app.viewport.center();
    let delta = egui::vec2(30., 15.);
    h.pointer(start, egui::PointerButton::Middle, true, false);

    let mut expected = h.app.doc.camera.clone();
    expected.pan(dv(delta), h.app.viewport.height() as f64);
    h.frame(vec![egui::Event::PointerMoved(start + delta)], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, expected);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Panning · Hold Shift to orbit");

    expected.orbit_around(dv(delta), h.app.orbit_center());
    h.frame(vec![egui::Event::PointerMoved(start + delta * 2.)], egui::Modifiers::SHIFT);
    assert_eq!(h.app.doc.camera, expected);
    let output = h.frame(vec![], egui::Modifiers::SHIFT);
    text_position(&output, "Orbiting · Release Shift to pan");

    expected.pan(dv(delta), h.app.viewport.height() as f64);
    h.frame(vec![egui::Event::PointerMoved(start + delta * 3.)], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, expected);
    assert!(matches!(h.app.gesture.as_ref().map(|g| &g.kind), Some(GestureKind::Navigate { pivot: None })));
    h.pointer(start + delta * 3., egui::PointerButton::Middle, false, false);
    assert!(h.app.gesture.is_none());
    assert_eq!(h.app.tool, Tool::Line);
    assert_eq!(h.app.line_start, Some(DVec3::ZERO));
    assert!(h.app.doc.model.edges.is_empty());
}

#[test]
fn leaving_hover_replays_static_scene_and_invalidates_on_camera_change() {
    use std::time::Instant;
    let mut h = Harness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/examples/Example.bup")).unwrap();
    let copy = h.app.doc.model.copy_entities(&h.app.doc.model.root_entities());
    for i in 1..4 {
        h.app.doc.model.paste_entities(&copy, DVec3::X * (20. * i as f64));
    }
    h.app.doc.display.endpoints = true;
    h.app.fit(&h.ctx);
    h.app.set_tool(Tool::Select);
    for _ in 0..5 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let vacant = h.app.viewport.min + h.app.viewport.size() * egui::vec2(0.25, 0.27);
    let candidates: Vec<_> = h.app.doc.model.vertices.values().map(|v| v.position).collect();
    let over = candidates.into_iter().find_map(|point| {
        let pos = h.at(point);
        h.app.update_pointer(pos);
        h.app.hover.map(|_| pos)
    }).expect("visible part in the example");
    let frame = |h: &mut Harness, p| {
        h.frame(vec![egui::Event::PointerMoved(p)], egui::Modifiers::NONE);
    };
    frame(&mut h, vacant);
    assert!(h.app.hover.is_none());
    let mut rebuilds = 0;
    for _ in 0..3 {
        frame(&mut h, over);
        assert!(h.app.hover.is_some());
        let builds = h.app.scene_cache.mesh_builds;
        let now = Instant::now();
        let (_, timings) = viewport_benchmark::profile_worker(true, || frame(&mut h, vacant));
        eprintln!("UNHOVER {:?} {timings:?}", now.elapsed());
        assert!(h.app.hover.is_none());
        rebuilds += h.app.scene_cache.mesh_builds - builds;
    }
    frame(&mut h, over);
    let builds = h.app.scene_cache.mesh_builds;
    h.app.doc.camera.distance *= 1.15;
    frame(&mut h, vacant);
    assert!(h.app.scene_cache.mesh_builds > builds);
    assert_eq!(rebuilds, 0, "unmodified scene already has a retained callback");
}

#[test]
fn navigation_clears_hover_and_freezes_tool_inference_until_release() {
    for tool in [
        Tool::Select,
        Tool::Line,
        Tool::Freehand,
        Tool::Erase,
        Tool::Paint,
    ] {
        let mut h = Harness::new();
        let edge = h.app.doc.model.add_edge(-DVec3::X, DVec3::X).unwrap();
        h.app.set_tool(tool);
        let start = h.at(DVec3::ZERO);
        h.frame(
            vec![egui::Event::PointerMoved(start)],
            egui::Modifiers::NONE,
        );
        h.app.hover = Some(edge);
        h.pointer(start, egui::PointerButton::Middle, true, false);
        assert!(h.app.hover.is_none(), "{tool:?}");
        let snap = h.app.snap.map(|s| s.point);
        let line_start = h.app.line_start;
        let before = h.app.doc.camera.clone();
        let end = start + egui::vec2(12., 8.);
        h.frame(
            vec![
                egui::Event::PointerMoved(start + egui::vec2(4., 2.)),
                egui::Event::PointerMoved(end),
            ],
            egui::Modifiers::NONE,
        );
        let mut expected = before;
        expected.orbit_around(DVec2::new(12., 8.), DVec3::ZERO);
        assert_eq!(h.app.doc.camera, expected);
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(h.app.hover.is_none(), "{tool:?}");
        assert!(h.app.flip_hover.is_none());
        assert_eq!(h.app.snap.map(|s| s.point), snap);
        assert_eq!(h.app.line_start, line_start);
        h.pointer(end, egui::PointerButton::Middle, false, false);
        assert_eq!(h.app.tool, tool);
        assert_eq!(h.app.doc.model.edges.len(), 1);

        h.app.set_tool(Tool::Select);
        h.frame(
            vec![egui::Event::PointerMoved(h.at(DVec3::ZERO))],
            egui::Modifiers::NONE,
        );
        assert_eq!(h.app.hover, Some(edge));
        h.key(Key::O);
        h.frame(
            vec![egui::Event::PointerMoved(h.at(DVec3::ZERO))],
            egui::Modifiers::NONE,
        );
        assert!(h.app.hover.is_none());
    }
}

#[test]
fn drawing_modifier_orbits_without_mouse_buttons_and_preserves_pending_points() {
    for modifiers in [
        egui::Modifiers::CTRL,
        egui::Modifiers::MAC_CMD,
        egui::Modifiers::COMMAND,
    ] {
        for tool in Tool::DRAWING {
            let mut h = Harness::new();
            if tool == Tool::Sketch {
                // Sketch only starts a rectangle when a stock board is available.
                h.app.general_settings.stock.wood = vec![stock_settings::Stock {
                    name: "Oak".into(),
                    thickness_mm: 18.,
                    width_mm: 200.,
                    length_mm: 1000.,
                    ..Default::default()
                }];
            }
            h.app.set_tool(tool);
            let start = h.at(DVec3::ZERO);
            if tool != Tool::Freehand {
                h.click(start);
            }
            if tool == Tool::Arc {
                h.click(h.at(DVec3::X));
                assert!(h.app.drawing.as_ref().unwrap().arc_end.is_some());
            }
            h.frame(
                vec![egui::Event::PointerMoved(start)],
                egui::Modifiers::NONE,
            );
            let line_start = h.app.line_start;
            let points = h.app.drawing_points();
            let snap = h.app.snap.map(|s| s.point);
            let before = h.app.doc.camera.clone();
            h.frame(vec![], modifiers);
            assert!(h.app.navigating(), "{tool:?}: {modifiers:?}");
            assert_eq!(h.app.doc.camera, before);
            let end = start + egui::vec2(12., 8.);
            h.frame(
                vec![
                    egui::Event::PointerMoved(start + egui::vec2(4., 2.)),
                    egui::Event::MouseMoved(egui::vec2(4., 2.)),
                    egui::Event::PointerMoved(end),
                ],
                modifiers,
            );
            let mut expected = before;
            expected.orbit_around(DVec2::new(12., 8.), DVec3::ZERO);
            assert_eq!(h.app.doc.camera, expected);
            assert!(h.app.gesture.is_none());
            assert_eq!(h.app.snap.map(|s| s.point), snap);
            assert_eq!(h.app.tool, tool);
            assert_eq!(h.app.line_start, line_start);
            assert_eq!(h.app.drawing_points(), points);
            assert!(h.app.doc.model.edges.is_empty());
            h.frame(vec![], egui::Modifiers::NONE);
            assert!(!h.app.navigating());
            h.frame(
                vec![egui::Event::PointerMoved(end + egui::vec2(6., 4.))],
                egui::Modifiers::NONE,
            );
            assert_eq!(h.app.doc.camera, expected);

            // The next normal drawing gesture uses the preserved starting point.
            let target = if tool == Tool::Sketch {
                // A stock-sized rectangle spans only a few pixels at this
                // distance; keep inference from flattening it onto an axis.
                h.app.doc.snap_to_axes = false;
                h.app.doc.snap_to_geometry = false;
                h.at(DVec3::new(0.8, 0.15, 0.))
            } else {
                h.at(DVec3::new(2., 3., 0.))
            };
            if tool == Tool::Freehand {
                h.pointer(start, egui::PointerButton::Primary, true, false);
                h.frame(
                    vec![egui::Event::PointerMoved(target)],
                    egui::Modifiers::NONE,
                );
                h.pointer(target, egui::PointerButton::Primary, false, false);
            } else {
                h.click(target);
            }
            if tool == Tool::Sketch {
                // The rectangle from the preserved start fits the stock, so the
                // next click chooses the thickness side and creates the board.
                assert!(h.app.sketch_thickness().is_some(), "{modifiers:?}");
                h.click(target + egui::vec2(0., 22.));
            }
            assert!(!h.app.doc.model.edges.is_empty(), "{tool:?}: {modifiers:?}");
            h.app.doc.model.validate().unwrap();
        }
    }
}

#[test]
fn drawing_modifier_moves_camera_once_with_either_mouse_button_held() {
    for button in [egui::PointerButton::Primary, egui::PointerButton::Middle] {
        let mut h = Harness::new();
        h.key(Key::L);
        let start = h.app.viewport.center();
        h.pointer_with_modifiers(start, button, true, egui::Modifiers::CTRL);
        let before = h.app.doc.camera.clone();
        let end = start + egui::vec2(12., 8.);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::CTRL);
        let mut expected = before;
        expected.orbit_around(DVec2::new(12., 8.), DVec3::ZERO);
        assert_eq!(h.app.doc.camera, expected);
        h.pointer_with_modifiers(end, button, false, egui::Modifiers::CTRL);
        assert_eq!(h.app.doc.camera, expected);
        assert!(h.app.doc.model.edges.is_empty());
    }
}

#[test]
fn drawing_modifier_does_not_orbit_over_panels_or_jump_on_reentry() {
    let mut h = Harness::new();
    h.app.general_settings.middle_mouse_pan = true;
    h.key(Key::L);
    let start = h.app.viewport.center();
    h.frame(
        vec![egui::Event::PointerMoved(start)],
        egui::Modifiers::NONE,
    );
    let end = start + egui::vec2(12., 8.);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::CTRL);
    let before = h.app.doc.camera.clone();
    let panel = egui::pos2(490., 32.);
    h.frame(
        vec![egui::Event::PointerMoved(panel)],
        egui::Modifiers::CTRL,
    );
    assert_eq!(h.app.doc.camera, before);
    h.frame(
        vec![egui::Event::PointerMoved(start)],
        egui::Modifiers::CTRL,
    );
    assert_eq!(h.app.doc.camera, before);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::CTRL);
    let mut expected = before;
    expected.orbit_around(DVec2::new(12., 8.), DVec3::ZERO);
    assert_eq!(h.app.doc.camera, expected);
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::CTRL);
    h.frame(
        vec![egui::Event::PointerMoved(start)],
        egui::Modifiers::CTRL,
    );
    assert_eq!(h.app.doc.camera, expected);
}

#[test]
fn drawing_modifier_release_stops_orbit_without_placing_a_point() {
    for modifiers in [egui::Modifiers::CTRL, egui::Modifiers::MAC_CMD] {
        let mut h = Harness::new();
        h.key(Key::L);
        h.click(h.at(DVec3::ZERO));
        h.key(Key::ArrowUp);
        h.app.length_input = "2.5".into();
        let start = h.app.viewport.center();
        h.pointer_with_modifiers(start, egui::PointerButton::Primary, true, modifiers);
        let end = start + egui::vec2(2., 1.);
        h.frame(vec![egui::Event::PointerMoved(end)], modifiers);
        let camera = h.app.doc.camera.clone();
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(!h.app.navigating());
        let release = end + egui::vec2(1., 0.);
        h.frame(
            vec![egui::Event::PointerMoved(release)],
            egui::Modifiers::NONE,
        );
        h.pointer(release, egui::PointerButton::Primary, false, false);
        assert_eq!(h.app.doc.camera, camera);
        assert!(h.app.doc.model.edges.is_empty());
        assert_eq!(h.app.line_start, Some(DVec3::ZERO));
        assert_eq!(h.app.lock, Some(Axis::Z));
        assert_eq!(h.app.length_input, "2.5");
    }
}

#[test]
fn pressing_drawing_modifier_during_a_point_click_cancels_placement() {
    for tool in [Tool::Line, Tool::Rectangle, Tool::Circle, Tool::Polygon] {
        for modifiers in [egui::Modifiers::CTRL, egui::Modifiers::MAC_CMD] {
            let mut h = Harness::new();
            h.app.set_tool(tool);
            h.click(h.at(DVec3::ZERO));
            let start = h.at(DVec3::new(2., 3., 0.));
            h.pointer(start, egui::PointerButton::Primary, true, false);
            let before = h.app.doc.camera.clone();
            let end = start + egui::vec2(2., 1.);
            h.frame(vec![egui::Event::PointerMoved(end)], modifiers);
            assert_ne!(h.app.doc.camera, before);
            h.frame(vec![], egui::Modifiers::NONE);
            h.pointer(end, egui::PointerButton::Primary, false, false);
            assert!(h.app.doc.model.edges.is_empty());
            assert!(h.app.line_start.is_some() || h.app.drawing.is_some());
        }
    }
}

#[test]
fn drawing_modifier_pauses_freehand_sampling_and_resumes_on_release() {
    for modifiers in [egui::Modifiers::CTRL, egui::Modifiers::MAC_CMD] {
        let mut h = Harness::new();
        h.key(Key::D);
        h.pointer(h.at(DVec3::ZERO), egui::PointerButton::Primary, true, false);
        let start = h.at(DVec3::X);
        h.frame(
            vec![egui::Event::PointerMoved(start)],
            egui::Modifiers::NONE,
        );
        let points = h.app.drawing.as_ref().unwrap().points.clone();
        let snap = h.app.snap.map(|s| s.point);
        let before = h.app.doc.camera.clone();
        let end = start + egui::vec2(12., 8.);
        h.frame(vec![egui::Event::PointerMoved(end)], modifiers);
        assert_ne!(h.app.doc.camera, before);
        assert_eq!(h.app.drawing.as_ref().unwrap().points, points);
        assert_eq!(h.app.snap.map(|s| s.point), snap);
        assert!(h.app.doc.model.edges.is_empty());
        h.frame(vec![], egui::Modifiers::NONE);
        let camera = h.app.doc.camera.clone();
        let target = h.at(DVec3::new(2., 3., 0.));
        h.frame(
            vec![egui::Event::PointerMoved(target)],
            egui::Modifiers::NONE,
        );
        assert!(h.app.drawing.as_ref().unwrap().points.len() > points.len());
        assert_eq!(h.app.doc.camera, camera);
        h.pointer(target, egui::PointerButton::Primary, false, false);
        assert!(!h.app.doc.model.edges.is_empty());
        h.app.doc.model.validate().unwrap();
    }
}

#[test]
fn finishing_freehand_after_orbit_does_not_add_the_orbit_endpoint() {
    for release_modifier_first in [false, true] {
        let mut h = Harness::new();
        h.key(Key::D);
        h.pointer(h.at(DVec3::ZERO), egui::PointerButton::Primary, true, false);
        let start = h.at(DVec3::X);
        h.frame(
            vec![egui::Event::PointerMoved(start)],
            egui::Modifiers::NONE,
        );
        let points = h.app.drawing.as_ref().unwrap().points.clone();
        assert_eq!(points.len(), 2);
        let end = start + egui::vec2(60., 30.);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::CTRL);
        let modifiers = if release_modifier_first {
            h.frame(vec![], egui::Modifiers::NONE);
            egui::Modifiers::NONE
        } else {
            egui::Modifiers::CTRL
        };
        h.pointer_with_modifiers(end, egui::PointerButton::Primary, false, modifiers);
        assert_eq!(h.app.doc.model.edges.len(), 1);
        let edge = h.app.doc.model.edges.values().next().unwrap();
        let (a, b) = h.app.doc.model.points(edge);
        assert!(a.distance(points[0]) < 1e-6);
        assert!(b.distance(points[1]) < 1e-6);
    }
}

#[test]
fn drawing_modifier_shift_pans_and_middle_navigation_still_works() {
    let mut h = Harness::new();
    h.key(Key::L);
    h.click(h.at(DVec3::ZERO));
    let before = h.app.doc.camera.clone();
    let start = h.app.viewport.center();
    let modifiers = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
    h.frame(
        vec![egui::Event::PointerMoved(start)],
        egui::Modifiers::NONE,
    );
    h.frame(vec![], modifiers);
    let end = start + egui::vec2(60., 30.);
    h.frame(vec![egui::Event::PointerMoved(end)], modifiers);
    assert_eq!(h.app.doc.camera.yaw, before.yaw);
    assert_eq!(h.app.doc.camera.pitch, before.pitch);
    assert_ne!(h.app.doc.camera.target, before.target);
    assert!(h.app.gesture.is_none());
    h.frame(vec![], egui::Modifiers::NONE);
    h.pointer(end, egui::PointerButton::Middle, true, false);
    let before = h.app.doc.camera.clone();
    let end = end + egui::vec2(12., 8.);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    assert_ne!(h.app.doc.camera.yaw, before.yaw);
    h.pointer(end, egui::PointerButton::Middle, false, false);
    assert_eq!(h.app.line_start, Some(DVec3::ZERO));
    assert!(h.app.doc.model.edges.is_empty());
}

#[test]
fn shift_orbit_pans_and_middle_navigation_preserves_pending_line() {
    let mut h = Harness::new();
    h.key(Key::L);
    let origin = h.at(DVec3::ZERO);
    h.click(origin);
    let before = h.app.doc.camera.clone();
    let target = h.app.line_start;
    let pos = h.app.viewport.center();
    h.pointer(pos, egui::PointerButton::Middle, true, true);
    let next = pos + egui::vec2(60., 30.);
    h.frame(
        vec![egui::Event::PointerMoved(next)],
        egui::Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert_eq!(h.app.doc.camera.yaw, before.yaw);
    assert_eq!(h.app.doc.camera.pitch, before.pitch);
    assert!(h.app.doc.camera.target.distance(before.target) > 0.1);
    let pivot = DVec3::ZERO;
    let pivot_screen = h.at(pivot);
    let radius = h.app.doc.camera.eye().distance(pivot);
    h.frame(
        vec![egui::Event::PointerMoved(next + egui::vec2(20., 0.))],
        egui::Modifiers::NONE,
    );
    assert_ne!(h.app.doc.camera.yaw, before.yaw);
    assert!(h.at(pivot).distance(pivot_screen) < 0.001);
    assert!((h.app.doc.camera.eye().distance(pivot) - radius).abs() < 1e-6);
    h.pointer(
        next + egui::vec2(20., 0.),
        egui::PointerButton::Middle,
        false,
        false,
    );
    assert_eq!(h.app.tool, Tool::Line);
    assert_eq!(h.app.line_start, target);
    assert!(h.app.doc.model.edges.is_empty());
}

#[test]
fn orbit_tool_shift_drag_only_translates_camera() {
    let mut h = Harness::new();
    h.app.general_settings.middle_mouse_pan = true;
    h.key(Key::O);
    let before = h.app.doc.camera.clone();
    let p = h.app.viewport.center();
    h.pointer(p, egui::PointerButton::Primary, true, true);
    h.frame(
        vec![egui::Event::PointerMoved(p + egui::vec2(-80., 40.))],
        egui::Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    h.pointer(
        p + egui::vec2(-80., 40.),
        egui::PointerButton::Primary,
        false,
        true,
    );
    assert_eq!(h.app.doc.camera.yaw, before.yaw);
    assert_eq!(h.app.doc.camera.pitch, before.pitch);
    assert_ne!(h.app.doc.camera.target, before.target);
    assert!(h.app.doc.model.edges.is_empty());
}

#[test]
fn design_checks_hover_distinguishes_pointer_from_selection() {
    let mut h = Harness::new();
    h.app.open_template(Document {
        model: benchup_core::design_checks::hall_bench().unwrap(),
        ..Default::default()
    }, "Bench", &h.ctx);
    h.app.open_design_checks();
    h.app.doc.camera.pitch = 0.39;
    h.app.doc.camera.yaw = -1.04;
    for _ in 0..3 { h.frame_events(vec![]); }
    let top = h.at(DVec3::new(0.45, 0.175, 0.45));
    let frame = h.frame_events(vec![egui::Event::PointerMoved(top)]);
    assert_eq!(frame.platform_output.cursor_icon, egui::CursorIcon::PointingHand);
    h.frame_events(vec![]);
    let id = h.app.checks.hovered_part.expect("hover the bench top");
    assert_eq!(h.app.doc.model.objects[&id].name, tr!("checks.top"));
    assert!(h.app.checks.orbit_selection().is_none());
    assert_eq!(h.app.scene_cache.key.as_ref().unwrap().review_hover, BTreeSet::from([id]));
    h.click(top);
    h.frame_events(vec![egui::Event::PointerGone]);
    assert_eq!(h.app.checks.hovered_part, None);
    assert_eq!(h.app.checks.orbit_selection(), Some(&BTreeSet::from([id])));
    h.app.checks.options.orbit = true;
    h.frame_events(vec![egui::Event::PointerMoved(top)]);
    assert_eq!(h.app.checks.hovered_part, None);
    assert!(h.app.selected.is_empty());
}

#[test]
fn design_checks_hover_links_all_related_rows_and_all_joint_members() {
    let mut h = Harness::new();
    h.app.open_template(Document {
        model: benchup_core::design_checks::hall_bench().unwrap(),
        ..Default::default()
    }, "Bench", &h.ctx);
    h.app.open_design_checks();
    h.app.doc.camera.pitch = 0.39;
    h.app.doc.camera.yaw = -1.04;
    for _ in 0..3 { h.frame_events(vec![]); }
    let top = h.at(DVec3::new(0.45, 0.175, 0.45));
    h.frame_events(vec![egui::Event::PointerMoved(top)]);
    let output = h.frame_events(vec![]);
    let mut sidebar = h.app.viewport;
    sidebar.max.x = sidebar.min.x;
    sidebar.min.x = 0.;
    let linked = |output: &egui::FullOutput, title| {
        let point = text_position_in(output, title, sidebar);
        output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Rect(r) if r.rect.contains(point) && r.rect.height() == 46. && r.stroke.width > 0.))
    };
    assert!(linked(&output, tr!("checks.thin")));
    assert!(linked(&output, tr!("checks.grain")));
    assert!(!linked(&output, tr!("checks.round")));
    let joint = text_position_in(&output, tr!("joinery.collision"), sidebar);
    h.frame_events(vec![egui::Event::PointerMoved(joint)]);
    let output = h.frame_events(vec![]);
    assert!(linked(&output, tr!("joinery.collision")));
    assert!(!linked(&output, tr!("checks.thin")));
    let members = &h.app.scene_cache.key.as_ref().unwrap().review_hover;
    assert_eq!(members.len(), 3);
    for id in members {
        let name = h.app.doc.model.objects[id].name.as_str();
        assert!([tr!("checks.fr"), tr!("checks.front"), tr!("checks.right")].contains(&name));
    }
    assert!(h.app.checks.orbit_selection().is_none());
    h.frame_events(vec![egui::Event::PointerGone]);
    assert!(h.app.scene_cache.key.as_ref().unwrap().review_hover.is_empty());
}

#[test]
fn design_checks_tab_shows_one_icon_per_open_severity_in_both_views() {
    use benchup_core::design_checks::{hall_bench, scan};
    let bench = hall_bench().unwrap();
    let report = scan(&bench, &bench.stock_materials);
    for (errors, warnings) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut model = bench.clone();
        for finding in &report.findings {
            match finding.kind.severity() {
                0 if !errors => model = finding.preview(&model, 0, &model.stock_materials).unwrap(),
                1 if !warnings => finding.record(&mut model, false),
                _ => {}
            }
        }
        let mut h = Harness::new();
        h.app.open_template(Document { model, ..Default::default() }, "Bench", &h.ctx);
        for checks in [false, true] {
            if checks { h.app.open_design_checks(); }
            for _ in 0..3 { h.frame_events(vec![]); }
            let output = h.frame_events(vec![]);
            let tabs = h.ctx.memory(|m| m.area_rect(egui::Id::unique("design/viewport-tabs"))).unwrap();
            let label = text_position_in(&output, tr!("joinery.checks"), tabs);
            let after_label = |p: Pos2| p.x > label.x && tabs.contains(p);
            let accent = Palette::new(Appearance::of(&h.ctx)).accent;
            let mut indicators = Vec::new();
            for shape in &output.shapes {
                match &shape.shape {
                    egui::Shape::Mesh(m) if after_label(m.calc_bounds().center()) => {
                        let error = m.vertices.iter().any(|v| v.color == accent);
                        indicators.push(if error { "error" } else { "warning" });
                    }
                    egui::Shape::Text(t) if after_label(t.pos + t.galley.rect.center().to_vec2()) => {
                        assert!(t.galley.job.text.parse::<usize>().is_err(), "unexpected count on Checks");
                    }
                    _ => {}
                }
            }
            let expected: Vec<_> = [errors.then_some("error"), warnings.then_some("warning")]
                .into_iter().flatten().collect();
            assert_eq!(indicators, expected, "Checks active={checks}, errors={errors}, warnings={warnings}");
        }
    }
}

#[test]
fn design_checks_aligns_lists_and_reassembles_without_wrapping_the_button() {
    let mut h = Harness::new();
    h.ctx.set_theme(egui::Theme::Light); // Nested headers have a visible background in light mode.
    h.size = egui::vec2(1120., 820.);
    h.app.open_template(Document {
        model: benchup_core::design_checks::hall_bench().unwrap(),
        ..Default::default()
    }, "Bench", &h.ctx);
    h.app.open_design_checks();
    let settled = |h: &mut Harness| {
        h.frame_events(vec![]);
        h.frame_events(vec![]);
        h.frame_events(vec![])
    };
    let output = settled(&mut h);
    let left = |label: &str| output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.job.text == label && t.pos.x < h.app.viewport.left() => Some(t.pos.x),
        _ => None,
    }).unwrap_or_else(|| panic!("missing row {label}"));
    assert!((left(tr!("checks.round")) - left(tr!("checks.grain"))).abs() < 1.);
    let search = h.ctx.read_response(egui::Id::unique("checks/search")).unwrap().rect;
    let group_top = output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Rect(r) if r.rect.top() >= search.bottom()
            && r.rect.x_range().contains(search.center().x)
            && (r.rect.right() - search.right()).abs() < 1. => Some(r.rect.top()),
        _ => None,
    }).min_by(f32::total_cmp).expect("first findings group");
    assert_eq!(group_top - search.bottom(), 8., "gap below the Checks search field");
    assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(t) if t.pos.x > h.app.viewport.right()
            && matches!(t.galley.job.text.as_str(), "‹" | "›"))));
    h.click(text_position(&output, tr!("checks.isolate")));
    let isolated = settled(&mut h);
    assert!(h.app.checks.inspection_model().is_some());
    h.click(text_position(&isolated, tr!("design.exploded_view")));
    let output = settled(&mut h);
    assert!(h.app.checks.exploded_model().is_none());
    assert_eq!(h.app.checks.separation, 0.);
    h.click(text_position_in(&output, tr!("app.model"), h.app.viewport));
    let output = settled(&mut h);
    let original = h.app.doc.camera.clone();
    let button = text_position(&output, tr!("design.exploded_view"));
    let isolate = text_position(&output, tr!("checks.isolate"));
    assert!(button.x > isolate.x && (button.y - isolate.y).abs() < 1.);
    h.click(button);
    for _ in 0..9 { h.frame_events(vec![]); }
    let output = settled(&mut h);
    let halfway = h.app.checks.separation;
    assert!((0.1..0.9).contains(&halfway));
    assert_eq!(h.app.doc.camera, original);
    assert!(h.app.checks.exploded_model().is_some());
    let reassemble = text_position(&output, tr!("design.reassemble"));
    assert!(reassemble.x > isolate.x);
    assert_eq!(text_position(&output, tr!("checks.isolate")), isolate);
    h.click(reassemble);
    for _ in 0..6 { h.frame_events(vec![]); }
    assert!(h.app.checks.separation > 0. && h.app.checks.separation < halfway);
    assert!(h.app.checks.exploded_model().is_some());
    for _ in 0..18 { h.frame_events(vec![]); }
    let output = settled(&mut h);
    assert_eq!(h.app.checks.separation, 0.);
    assert!(h.app.checks.exploded_model().is_none());
    assert_eq!(h.app.doc.camera, original);
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(t) if t.galley.job.text == tr!("design.exploded_view") && t.galley.rows.len() == 1)));
}

#[test]
fn orbit_uses_visible_objects_center_after_pan_and_zoom() {
    for button in [egui::PointerButton::Primary, egui::PointerButton::Middle] {
        for hidden in [false, true] {
            let mut h = Harness::new();
            if button == egui::PointerButton::Primary {
                h.key(Key::O);
            }
            let corners = [
                DVec3::new(-8., -6., 2.),
                DVec3::new(-2., -6., 2.),
                DVec3::new(-2., 0., 2.),
                DVec3::new(-8., 0., 2.),
            ];
            for i in 0..4 {
                h.app
                    .doc
                    .model
                    .add_edge(corners[i], corners[(i + 1) % 4])
                    .unwrap();
            }
            let group = h
                .app
                .doc
                .model
                .make_object(&h.app.doc.model.root_entities(), false, "Selected panel")
                .unwrap();
            let edge = h
                .app
                .doc
                .model
                .add_edge(DVec3::new(12., 4., 4.), DVec3::new(18., 8., 10.))
                .unwrap();
            let component = h
                .app
                .doc
                .model
                .make_object(&BTreeSet::from([edge]), true, "Other object")
                .unwrap();
            h.app.selected = BTreeSet::from([group]);
            h.app.doc.model.locked.insert(component);
            if hidden {
                h.app.doc.model.hidden.insert(component);
            }
            let pivot = if hidden {
                DVec3::new(-5., -3., 2.)
            } else {
                DVec3::new(5., 1., 6.)
            };
            let size = dv(h.app.viewport.size());
            h.app.doc.camera.pan(DVec2::new(150., 90.), size.y);
            h.app.doc.camera.zoom(180., size * 0.7, size);
            let before = h.app.doc.camera.clone();
            assert!(pivot.distance(before.target) > 0.1);
            let pivot_screen = h.at(pivot);
            let radius = before.eye().distance(pivot);
            assert!(pivot_screen.distance(h.app.viewport.center()) > 1.);

            // Off-center pointer positions and the current selection do not set the pivot.
            let start = h.app.viewport.center() + egui::vec2(100., 70.);
            h.pointer(start, button, true, false);
            assert!(h.app.doc.camera.eye().distance(before.eye()) < 1e-6);
            assert!(h.at(pivot).distance(pivot_screen) < 0.001);
            for delta in [
                egui::vec2(0.01, 0.),
                egui::vec2(40., -35.),
                egui::vec2(70., -65.),
            ] {
                h.frame(
                    vec![egui::Event::PointerMoved(start + delta)],
                    egui::Modifiers::NONE,
                );
                assert!(h.at(pivot).distance(pivot_screen) < 0.001);
                assert!((h.app.doc.camera.eye().distance(pivot) - radius).abs() < 1e-6);
                assert_eq!(h.app.doc.camera.distance, before.distance);
                if delta.x < 1. {
                    assert!(h.app.doc.camera.eye().distance(before.eye()) < 0.01);
                }
            }
            assert_ne!(h.app.doc.camera.yaw, before.yaw);
            assert_ne!(h.app.doc.camera.pitch, before.pitch);

            // Releasing Shift must preserve the new framing without a recentering jump.
            let panned = start + egui::vec2(120., -40.);
            h.frame(
                vec![egui::Event::PointerMoved(panned)],
                egui::Modifiers {
                    shift: true,
                    ..Default::default()
                },
            );
            let panned_screen = h.at(pivot);
            let panned_radius = h.app.doc.camera.eye().distance(pivot);
            assert!(panned_screen.distance(pivot_screen) > 1.);
            let end = panned + egui::vec2(20., 0.);
            h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
            assert!(h.at(pivot).distance(panned_screen) < 0.001);
            assert!((h.app.doc.camera.eye().distance(pivot) - panned_radius).abs() < 1e-6);
            assert_eq!(h.app.doc.camera.distance, before.distance);
            h.pointer(end, button, false, false);
        }
    }
}

#[test]
fn orbit_center_tracks_nested_visibility_and_display_overrides() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    model.add_edge(DVec3::ZERO, DVec3::X * 2.).unwrap();
    let far = model.add_edge(DVec3::X * 10., DVec3::X * 12.).unwrap();
    let inner = model
        .make_object(&BTreeSet::from([far]), true, "Nested component")
        .unwrap();
    let outer = model
        .make_object(&BTreeSet::from([inner]), false, "Outer group")
        .unwrap();
    // Grouping creates new IDs for the nested contents.
    let inner = *model.objects[&outer].entities.first().unwrap();
    let tag = model.add_tag("Assembly").unwrap();
    model.entity_tags.insert(outer, tag);
    model.locked.insert(outer);
    assert_eq!(h.app.orbit_center(), DVec3::X * 6.);

    for hidden in [outer, inner] {
        h.app.doc.model.hidden.insert(hidden);
        assert_eq!(h.app.orbit_center(), DVec3::X);
        h.app.doc.display.hidden_geometry = true;
        assert_eq!(h.app.orbit_center(), DVec3::X);
        h.app.doc.display.hidden_objects = true;
        assert_eq!(h.app.orbit_center(), DVec3::X * 6.);

        // Hidden tags still suppress objects when hidden objects are revealed.
        h.app.doc.model.tags.get_mut(&tag).unwrap().visible = false;
        assert_eq!(h.app.orbit_center(), DVec3::X);
        h.app.doc.model.tags.get_mut(&tag).unwrap().visible = true;
        h.app.doc.model.hidden.remove(&hidden);
        h.app.doc.display.hidden_objects = false;
        h.app.doc.display.hidden_geometry = false;
        assert_eq!(h.app.orbit_center(), DVec3::X * 6.);
    }
}

#[test]
fn orbit_center_ignores_hidden_geometry_and_disabled_dimensions() {
    let mut h = Harness::new();
    let edge = h
        .app
        .doc
        .model
        .add_edge(DVec3::X * 10., DVec3::X * 12.)
        .unwrap();
    h.app.doc.model.hidden.insert(edge);
    assert_eq!(h.app.orbit_center(), DVec3::ZERO);
    h.app.doc.display.hidden_objects = true;
    assert_eq!(h.app.orbit_center(), DVec3::ZERO);
    h.app.doc.display.hidden_geometry = true;
    assert_eq!(h.app.orbit_center(), DVec3::X * 11.);
    h.app.doc.display.hidden_geometry = false;

    let dimension = h
        .app
        .doc
        .model
        .add_dimension(DVec3::ZERO, DVec3::X * 2., DVec3::Y * 2.)
        .unwrap();
    assert_eq!(h.app.orbit_center(), DVec3::new(1., 1., 0.));
    h.app.doc.display.dimensions = false;
    assert_eq!(h.app.orbit_center(), DVec3::ZERO);
    h.app.doc.display.dimensions = true;
    h.app.doc.model.hidden.insert(dimension);
    assert_eq!(h.app.orbit_center(), DVec3::ZERO);
    let tag = h.app.doc.model.add_tag("Dimensions").unwrap();
    h.app.doc.model.entity_tags.insert(dimension, tag);
    h.app.doc.model.tags.get_mut(&tag).unwrap().visible = false;
    h.app.doc.model.hidden.remove(&dimension);
    assert_eq!(h.app.orbit_center(), DVec3::ZERO);
}

#[test]
fn orbit_center_tracks_geometry_changes_and_uses_origin_for_empty_models() {
    let mut h = Harness::new();
    h.app.doc.camera.pitch = -0.4;
    h.app.doc.camera.target = DVec3::new(3., 4., 20.);
    let before = h.app.doc.camera.clone();
    assert_eq!(h.app.orbit_center(), DVec3::ZERO);
    assert_eq!(h.app.doc.camera.target, before.target);
    assert_eq!(h.app.doc.camera.distance, before.distance);
    assert_eq!(h.app.doc.camera.yaw, before.yaw);
    assert_eq!(h.app.doc.camera.pitch, before.pitch);

    let first = h
        .app
        .doc
        .model
        .add_edge(DVec3::new(2., 4., 6.), DVec3::new(4., 8., 10.))
        .unwrap();
    assert_eq!(h.app.orbit_center(), DVec3::new(3., 6., 8.));
    h.app
        .doc
        .model
        .add_edge(DVec3::new(10., 12., 14.), DVec3::new(12., 16., 18.))
        .unwrap();
    assert_eq!(h.app.orbit_center(), DVec3::new(7., 10., 12.));
    h.app.doc.model.erase(&BTreeSet::from([first]));
    assert_eq!(h.app.orbit_center(), DVec3::new(11., 14., 16.));
    assert_eq!(h.app.doc.camera.target, before.target);
}

#[test]
fn eraser_sweep_is_one_undo_step_and_ui_panels_never_draw() {
    let mut h = Harness::new();
    h.app
        .doc
        .model
        .add_edge(-DVec3::X * 2., DVec3::X * 2.)
        .unwrap();
    h.app
        .doc
        .model
        .add_edge(DVec3::Y - DVec3::X * 2., DVec3::Y + DVec3::X * 2.)
        .unwrap();
    h.key(Key::E);
    let a = h.at(-DVec3::Y);
    let b = h.at(DVec3::Y * 2.);
    h.pointer(a, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(b)], egui::Modifiers::NONE);
    h.pointer(b, egui::PointerButton::Primary, false, false);
    assert!(h.app.doc.model.edges.is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edges.len(), 2);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edges.len(), 2);
    h.app.set_tool(Tool::Line);
    h.click(egui::pos2(1300., 500.));
    assert!(h.app.line_start.is_none());
}

#[test]
fn section_views_follow_number_keys_through_planning_without_sharing_modes_or_pivots() {
    let mut h = Harness::new();
    crate::test_ui::add_part(&mut h.app.doc.model);
    let view = |h: &Harness| SectionView::capture(&h.app.doc, h.app.orbit_origin);
    h.app.doc.camera.target = DVec3::new(2., -3., 4.);
    h.app.doc.camera.distance = 20.;
    h.app.doc.camera.fov = 1.1;
    h.app.doc.camera.projection = benchup_core::Projection::Parallel;
    h.app.doc.orbit_focus = Some(DVec3::X);
    h.app.orbit_origin = sidebar::OrbitOrigin::Focused;
    h.app.doc.display.grain_direction = false;
    let design = view(&h);

    h.key(Key::Num2);
    h.app.doc.camera = Camera {
        target: DVec3::splat(0.2), distance: 0.25, yaw: 2.1, pitch: 0.3, ..Default::default()
    };
    h.app.doc.orbit_focus = None;
    h.app.orbit_origin = sidebar::OrbitOrigin::View;
    h.app.doc.display.x_ray = true;
    h.app.doc.display.joinery_exploded = true;
    let joinery = view(&h);
    h.app.switch_main_section(MainSection::Drawings, &h.ctx);
    h.key(Key::Num3);
    assert_eq!(view(&h), design, "first visit starts from Design");
    h.app.doc.camera.orbit(DVec2::new(-80., 60.));
    h.app.doc.camera.distance = 6.;
    h.app.doc.orbit_focus = Some(DVec3::Y);
    h.app.doc.display.grain_direction = true;
    h.app.doc.display.face_style = benchup_core::FaceStyle::Monochrome;
    let shaping = view(&h);
    h.app.doc.display.units.length = benchup_core::LengthUnit::Inches;
    h.app.doc.display.grid = false;
    for stage in MainSection::PLANNING {
        h.app.switch_main_section(stage, &h.ctx);
        for (key, expected) in [(Key::Num2, &joinery), (Key::Num1, &design), (Key::Num3, &shaping)] {
            h.key(key);
            assert_eq!(&view(&h), expected);
            assert_eq!(h.app.doc.display.units.length, benchup_core::LengthUnit::Inches);
            assert!(!h.app.doc.display.grid);
        }
    }
    assert!(!h.app.project.modified);
    assert!(h.app.doc.history.is_empty());
}

#[test]
fn numbered_section_shortcuts_use_the_top_bar_transitions() {
    let mut h = Harness::new();
    crate::test_ui::add_part(&mut h.app.doc.model);
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app.selected.insert(edge);
    h.app.joinery.orbit = true;
    h.key(Key::Num2);
    assert_eq!(h.app.main_section, MainSection::Joinery);
    assert_eq!(h.app.tool, Tool::Orbit);
    assert!(h.app.selected.is_empty());

    h.app.inspector = false;
    h.app.router.shaping_orbit = false;
    h.key(Key::Num3);
    assert_eq!(h.app.main_section, MainSection::Shaping);
    assert_eq!(h.app.tool, Tool::Select);
    assert!(h.app.inspector);
    h.key(Key::Num4);
    assert_eq!(h.app.main_section, MainSection::Assembly);
    h.key(Key::Num1);
    assert_eq!(h.app.main_section, MainSection::Design);
    assert_eq!(h.app.selected, BTreeSet::from([edge]));

    for section in MainSection::PLANNING {
        h.app.switch_main_section(section, &h.ctx);
        assert_eq!(h.app.main_section, section);
        h.key(Key::Num1);
        assert_eq!(h.app.main_section, MainSection::Design, "{section:?}");
    }
    assert!(!h.app.project.modified);
    assert!(h.app.doc.history.is_empty());
}

#[test]
fn numbered_section_shortcuts_respect_modifiers_dialogs_start_and_existing_bindings() {
    let mut h = Harness::new();
    for modifiers in [egui::Modifiers::CTRL, egui::Modifiers::COMMAND, egui::Modifiers::ALT, egui::Modifiers::SHIFT] {
        let events = [true, false].map(|pressed| egui::Event::Key {
            key: Key::Num2, physical_key: None, pressed, repeat: false, modifiers,
        });
        h.frame(events.into(), modifiers);
        assert_eq!(h.app.main_section, MainSection::Design);
    }
    h.app.general_settings.volume.hotkey = Some("2".into());
    let visible = h.app.general_settings.volume.visible;
    h.key(Key::Num2);
    assert_eq!(h.app.general_settings.volume.visible, !visible);
    assert_eq!(h.app.main_section, MainSection::Design);

    h.app.project.start_open = true;
    h.key(Key::Num3);
    assert_eq!(h.app.main_section, MainSection::Design);
    h.app.project.start_open = false;
    crate::system_info::open(&h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    assert!(h.ctx.memory(|memory| memory.top_modal_layer().is_some()));
    h.key(Key::Num3);
    assert_eq!(h.app.main_section, MainSection::Design);
}

#[test]
fn model_name_is_read_only_and_does_not_capture_tool_shortcuts() {
    let mut h = Harness::new();
    let name = h.app.doc.name.clone();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, &name));
    assert!(!h.ctx.egui_wants_keyboard_input());
    h.key(Key::L);
    assert_eq!(h.app.tool, Tool::Line);
    h.frame(
        vec![egui::Event::Text("Sketch".into())],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.doc.name, name);
    assert_eq!(h.app.tool, Tool::Line);
}

#[test]
fn closing_shortcuts_preserves_unfinished_drawing_and_blocks_file_commands() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Line);
    h.app.line_start = Some(DVec3::X);
    h.app.lock = Some(Axis::Y);
    h.app.length_input = "2m".into();
    h.key(Key::F1);
    assert!(h.app.help);
    h.frame(
        vec![egui::Event::Key {
            key: Key::N,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        egui::Modifiers::COMMAND,
    );
    assert!(h.app.project.confirm.is_none());
    assert_eq!(h.app.line_start, Some(DVec3::X));
    h.key(Key::Escape);
    assert!(!h.app.help);
    assert_eq!(h.app.line_start, Some(DVec3::X));
    assert_eq!(h.app.lock, Some(Axis::Y));
    assert_eq!(h.app.length_input, "2m");
}

#[test]
fn window_focus_loss_cancels_gesture_without_erasing_geometry() {
    let mut h = Harness::new();
    h.app.doc.model.add_edge(-DVec3::X, DVec3::X).unwrap();
    h.key(Key::E);
    let p = h.at(DVec3::ZERO);
    h.pointer(p, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    assert!(h.app.gesture.is_none());
    assert_eq!(h.app.doc.model.edges.len(), 1);
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/*.png for visual inspection"]
fn gpu_renders_empty_and_modeled_workspace() {
    render_snapshots(gpu_test_state(), false, None);
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/empty-*.png for visual inspection"]
fn gpu_renders_illustrated_empty_stages() {
    let state = gpu_test_state();
    for stage in MainSection::NUMBERED.into_iter().chain(MainSection::PLANNING) {
        let name = format!("empty-{stage:?}");
        render_snapshots(state.clone(), false, Some(&name));
    }
}

#[test]
#[ignore = "Requires a GPU adapter; renders and compares every display setting independently"]
fn gpu_renders_individual_display_options() {
    render_snapshots(gpu_test_state(), true, None);
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/drill.png for visual inspection"]
fn gpu_renders_shaping_drill() {
    let state = gpu_test_state();
    for snapshot in ["drill", "drill-edit"] {
        render_snapshots(state.clone(), false, Some(snapshot));
    }
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/shaping.png for visual inspection"]
fn gpu_renders_shaping_workspace() {
    let state = gpu_test_state();
    for snapshot in ["shaping", "shaping-narrow"] {
        render_snapshots(state.clone(), false, Some(snapshot));
    }
}

#[test]
#[ignore = "Requires a GPU adapter; compares routed faces across stages in target/qa"]
fn gpu_renders_shaping_profiles() {
    let state = gpu_test_state();
    for snapshot in ["shaping-profiles", "design-profiles", "joinery-profiles"] {
        render_snapshots(state.clone(), false, Some(snapshot));
    }
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/joinery.png"]
fn gpu_renders_joinery_workspace() {
    render_snapshots(gpu_test_state(), false, Some("joinery"));
}

#[test]
#[ignore = "Requires an offscreen GPU adapter; writes Project Materials warning snapshots"]
fn gpu_renders_project_materials_warning() {
    let state = gpu_test_state();
    for snapshot in ["materials-warning-light", "materials-warning-dark"] {
        render_snapshots(state.clone(), false, Some(snapshot));
    }
}

#[test]
#[ignore = "Requires an offscreen GPU adapter; writes the material replacement submenu snapshot"]
fn gpu_renders_project_materials_replacement() {
    render_snapshots(gpu_test_state(), false, Some("materials-replacement"));
}

#[test]
#[ignore = "Requires a GPU adapter and BENCHUP_SELECTION_QA_PROJECT"]
fn gpu_restores_large_project_selection_across_sections() {
    render_snapshots(gpu_test_state(), false, Some("section-selection"));
}

#[test]
#[ignore = "Requires a GPU adapter and BENCHUP_SELECTION_QA_PROJECT"]
fn gpu_renders_section_orbit_controls() {
    let state = gpu_test_state();
    for snapshot in ["joinery-orbit", "shaping-orbit"] {
        render_snapshots(state.clone(), false, Some(snapshot));
    }
}

fn gpu_test_state() -> eframe::egui_wgpu::RenderState {
    use eframe::{egui_wgpu, wgpu};
    use std::sync::Arc;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("GPU adapter");
    eprintln!("GPU test adapter: {:?}", adapter.get_info());
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = egui_wgpu::Renderer::new(
        &device,
        format,
        egui_wgpu::RendererOptions {
            depth_stencil_format: Some(wgpu::TextureFormat::Depth32Float),
            ..Default::default()
        },
    );
    egui_wgpu::RenderState {
        adapter,
        available_adapters: vec![],
        instance,
        device,
        queue,
        target_format: format,
        renderer: Arc::new(egui::epaint::mutex::RwLock::new(renderer)),
    }
}

#[test]
fn close_snapped_outline_then_select_and_delete_face_or_edge() {
    let mut h = Harness::new();
    h.app.general_settings.auto_group_new_shapes = true;
    assert!(h.app.doc.snap_to_geometry);
    h.key(Key::L);
    for point in [
        DVec3::ZERO,
        DVec3::new(4., 0., 0.),
        DVec3::new(4., 3., 0.),
        DVec3::new(0., 3., 0.),
    ] {
        h.click(h.at(point));
    }
    h.click(h.at(DVec3::ZERO) + egui::vec2(3., 2.));
    assert_eq!(h.app.doc.model.faces.len(), 1);
    assert_eq!(h.app.doc.model.edges.len(), 4);
    assert!(h.app.line_start.is_none());
    assert!(h.app.gesture.is_none());
    assert_eq!(h.app.tool, Tool::Line);
    // Dismiss the completed root drawing's naming dialog first.
    assert!(h.app.object_rename.is_some());
    h.key(Key::Escape);
    // The next click starts a fresh line, just as it would after Escape.
    h.click(h.at(DVec3::new(6., 1., 0.)));
    assert_eq!(h.app.doc.model.edges.len(), 4);
    assert!(h.app.line_start.is_some());
    let face = *h.app.doc.model.faces.keys().next().unwrap();
    h.key(Key::Space);
    let group = h.app.doc.model.parent(face).unwrap();
    assert!(h.app.doc.model.enter_object(group));
    h.app.selected.clear();
    h.click(h.at(DVec3::new(2., 1.5, 0.)));
    assert_eq!(h.app.selected, BTreeSet::from([face]));
    h.key(Key::Delete);
    assert!(h.app.doc.model.faces.is_empty());
    assert_eq!(h.app.doc.model.edges.len(), 4);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.faces.len(), 1);
    h.click(h.at(DVec3::new(2., 0., 0.)));
    assert_eq!(h.app.selected.len(), 1);
    assert!(
        h.app
            .doc
            .model
            .edges
            .contains_key(h.app.selected.first().unwrap())
    );
    h.key(Key::Delete);
    assert_eq!(h.app.doc.model.edges.len(), 3);
    assert!(h.app.doc.model.faces.is_empty());
}

#[test]
fn closing_a_shape_against_existing_geometry_stops_drawing_like_escape() {
    let mut h = Harness::new();
    let a = DVec3::ZERO;
    let b = DVec3::X * 4.;
    let c = DVec3::new(4., 3., 0.);
    h.app.doc.model.add_edge(a, b).unwrap();
    h.app.doc.model.add_edge(b, c).unwrap();
    let group = h.app.doc.model.make_object(
        &h.app.doc.model.selectable_entities(), false, "Outline",
    ).unwrap();
    assert!(h.app.doc.model.enter_object(group));
    h.app.set_tool(Tool::Line);
    h.click(h.at(c));
    h.click(h.at(DVec3::Y * 3.));
    assert!(
        h.app.line_start.is_some(),
        "Open outlines must keep drawing"
    );
    assert!(h.app.doc.model.faces.is_empty());
    h.app.set_axis_lock(Some(Axis::Y), &h.ctx);
    h.click(h.at(a));
    assert_eq!(h.app.doc.model.faces.len(), 1);
    assert_eq!(h.app.doc.model.edges.len(), 4);
    assert!(h.app.line_start.is_none());
    assert!(h.app.lock.is_none());
    assert!(h.app.drawing.is_none());
    assert!(h.app.length_input.is_empty());
    assert_eq!(h.app.tool, Tool::Line);
    assert_eq!(h.app.doc.history.undo_label(), Some("Draw line"));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edges.len(), 3);
    assert!(h.app.doc.model.faces.is_empty());
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model.faces.len(), 1);
    assert!(h.app.line_start.is_none());
}

#[test]
fn snapping_menu_has_independent_targets_without_a_master_switch() {
    let mut h = Harness::new();
    assert!(h.app.doc.snap_to_geometry);
    assert!(h.app.doc.snap_to_axes);
    let snapping = accessible_control_position(&mut h, tr!("app.snapping"));
    h.click(snapping);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    fn has_master_switch(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Text(text) => text.galley.job.text == "Snap to objects",
            egui::Shape::Vec(shapes) => shapes.iter().any(has_master_switch),
            _ => false,
        }
    }
    assert!(
        !menu
            .shapes
            .iter()
            .any(|shape| has_master_switch(&shape.shape))
    );
    for label in ["Snap to edge", "Snap to face", "Snap to face center"] {
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&menu, label));
    }
    assert!(!h.app.doc.snap_to_geometry);
    assert!(!h.app.snap_to_edge);
    assert!(!h.app.snap_to_face);
    assert!(!h.app.snap_to_face_center);
    assert!(h.app.doc.snap_to_axes);
    assert!(!h.app.project.modified);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    let axes = text_position(&menu, "Snap to axes");
    h.click(axes);
    assert!(!h.app.doc.snap_to_axes);
    assert!(!h.app.doc.snap_to_geometry);
    h.click(axes);
    assert!(h.app.doc.snap_to_axes);
    // Isolate edge snapping from the independent world-axis targets.
    h.click(axes);
    h.key(Key::Escape);
    h.app
        .doc
        .model
        .add_edge(DVec3::new(0., 2., 2.), DVec3::new(6., 2., 2.))
        .unwrap();
    h.key(Key::L);
    let pointer = h.at(DVec3::new(1.5, 2., 2.));
    h.frame(
        vec![egui::Event::PointerMoved(pointer)],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.snap.unwrap().kind, Inference::Plane);
    h.click(snapping);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&menu, "Snap to edge"));
    assert!(h.app.doc.snap_to_geometry);
    assert!(h.app.snap_to_edge);
    assert!(!h.app.snap_to_face);
    assert!(!h.app.snap_to_face_center);
    h.key(Key::Escape);
    h.frame(
        vec![egui::Event::PointerMoved(pointer)],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.snap.unwrap().kind, Inference::OnEdge);
}

#[test]
fn eraser_hovers_and_erases_face_interiors_without_removing_boundary_edges() {
    let mut h = Harness::new();
    let face = modeling_rectangle(&mut h);
    let before = h.app.doc.model.clone();
    h.key(Key::E);
    let cursor = h.at(DVec3::new(2., 2., 0.));
    h.frame(
        vec![egui::Event::PointerMoved(cursor)],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.hover, Some(face));
    h.click(cursor);
    assert!(!h.app.doc.model.faces.contains_key(&face));
    assert_eq!(h.app.doc.model.edges, before.edges);
    assert_eq!(h.app.doc.model.vertices, before.vertices);
    assert_eq!(h.app.doc.history.undo_label(), Some("Erase geometry"));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.undo(&h.ctx, true);
    assert!(!h.app.doc.model.faces.contains_key(&face));
    assert_eq!(h.app.doc.model.edges, before.edges);
}

#[test]
fn eraser_stroke_within_a_face_previews_and_commits_one_undo_step() {
    let mut h = Harness::new();
    let face = modeling_rectangle(&mut h);
    let before = h.app.doc.model.clone();
    h.key(Key::E);
    let start = h.at(DVec3::new(1., 2., 0.));
    let end = h.at(DVec3::new(3., 2., 0.));
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    let GestureKind::Erase { ids } = &h.app.gesture.as_ref().unwrap().kind else {
        panic!("The erase stroke should remain active until release");
    };
    assert_eq!(ids, &BTreeSet::from([face]));
    assert_eq!(h.app.doc.model, before);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert!(h.app.doc.model.faces.is_empty());
    assert_eq!(h.app.doc.model.edges, before.edges);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    assert!(h.app.doc.history.undo_label().is_none());
}

#[test]
fn eraser_face_targets_respect_hidden_and_locked_objects() {
    for grouped in [false, true] {
        for hidden in [false, true] {
            let mut h = Harness::new();
            let face = modeling_rectangle(&mut h);
            let target = if grouped {
                h.app
                    .doc
                    .model
                    .make_object(&BTreeSet::from([face]), false, "Group")
                    .unwrap()
            } else {
                face
            };
            if hidden {
                h.app.doc.model.hidden.insert(target);
            } else {
                h.app.doc.model.locked.insert(target);
            }
            let before = h.app.doc.model.clone();
            h.key(Key::E);
            let cursor = h.at(DVec3::new(2., 2., 0.));
            h.frame(
                vec![egui::Event::PointerMoved(cursor)],
                egui::Modifiers::NONE,
            );
            assert_eq!(h.app.hover, None);
            h.click(cursor);
            assert_eq!(h.app.doc.model, before);
            assert!(h.app.doc.history.undo_label().is_none());
        }
    }
}

#[test]
fn eraser_does_not_delete_an_edge_hidden_behind_a_filled_face() {
    let mut h = Harness::new();
    let square = [
        DVec3::new(-3., -3., 2.),
        DVec3::new(3., -3., 2.),
        DVec3::new(3., 3., 2.),
        DVec3::new(-3., 3., 2.),
    ];
    for i in 0..4 {
        h.app
            .doc
            .model
            .add_edge(square[i], square[(i + 1) % 4])
            .unwrap();
    }
    let cursor = h.at(DVec3::Z * 2.);
    let hidden = h
        .app
        .doc
        .camera
        .ray(dv(cursor - h.app.viewport.min), dv(h.app.viewport.size()))
        .plane_z(0.)
        .unwrap();
    let hidden_edge = h
        .app
        .doc
        .model
        .add_edge(hidden - DVec3::X, hidden + DVec3::X)
        .unwrap();
    let before = h.app.doc.model.clone();
    h.key(Key::E);
    h.click(cursor);
    assert!(h.app.doc.model.faces.is_empty());
    assert!(h.app.doc.model.edges.contains_key(&hidden_edge));
    assert_eq!(h.app.doc.model.edges, before.edges);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/workshop-plan.png"]
fn plan_stage_gpu_preview() {
    render_snapshots(gpu_test_state(), false, Some("workshop-plan"));
}

#[test]
#[ignore = "Requires a GPU adapter and writes Side Table views to target/qa"]
fn gpu_side_table_edge_continuity() {
    let state = gpu_test_state();
    for snapshot in ["edges-normal", "edges-near", "edges-far", "edges-wood"] {
        render_snapshots(state.clone(), false, Some(snapshot));
    }
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/chain-tool.png"]
fn chain_tool_gpu_preview() {
    render_snapshots(gpu_test_state(), false, Some("chain-tool"));
}

#[test]
#[ignore = "Requires a GPU adapter; writes target/qa/species-woods.png"]
fn gpu_renders_species_woods() {
    render_snapshots(gpu_test_state(), false, Some("species-woods"));
}

fn render_snapshots(state: eframe::egui_wgpu::RenderState, audit: bool, only: Option<&str>) {
    use eframe::wgpu;
    let ctx = egui::Context::default();
    apply(&ctx);
    let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
    cc.wgpu_render_state = Some(state.clone());
    assert!(renderer::install(&cc));
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qa");
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut time = 0.;
    let snapshots: Vec<String> = if let Some(only) = only { vec![only.to_owned()] } else if audit {
        feature_audit::render_cases()
            .into_iter()
            .map(|c| c.name)
            .collect()
    } else {
        [
            "empty",
            "modeled",
            "face-selected",
            "axis-preview",
            "push-pull-preview",
            "painted",
            "context-menu",
            "component-dialog",
            "paste-preview",
            "group-edit",
            "nested-edit",
            "move-alignment",
            "rectangle-preview",
            "drawing-menu",
            "measure-tape",
            "measure-angle",
            "dimensions",
            "measurement-menu",
            "solid-menu",
            "solid-union",
            "solid-split",
            "flip-planes",
            "sidebar",
            "display-section",
            "display-xray",
            "compact",
            "axis-in-front",
            "axis-behind",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect()
    };
    let mut previous_audit: Option<(String, Vec<u8>)> = None;
    for snapshot in snapshots {
        let snapshot = snapshot.as_str();
        if audit {
            app = feature_audit::render_workspace(snapshot);
        }
        if snapshot == "species-woods" {
            // 15 x 15 cm members, 60 cm long, with the generic wood and every species wood, grain along x, seen from above one end: end grain and long grain of each.
            use stock_settings::{Stock, WoodType};
            app = BenchUpApp::with_document(Document::default(), None, true);
            app.doc.display.grid = false;
            app.doc.display.grain_direction = false;
            let kinds = std::iter::once(WoodType::Unspecified).chain(WoodType::ALL.into_iter().filter(|w| w.species() != 0));
            app.general_settings.stock.wood = kinds
                .map(|wood_type| Stock { wood_type, ..Default::default() })
                .collect();
            for (index, stock) in app.general_settings.stock.wood.clone().into_iter().enumerate() {
                let before = app.doc.model.root_entities();
                let y = index as f64 * 0.22;
                app.doc
                    .model
                    .draw_polyline(
                        &[
                            DVec3::new(0., y, 0.),
                            DVec3::new(0.6, y, 0.),
                            DVec3::new(0.6, y + 0.15, 0.),
                            DVec3::new(0., y + 0.15, 0.),
                            DVec3::new(0., y, 0.),
                        ],
                        false,
                    )
                    .unwrap();
                let face = *app.doc.model.faces.keys().max().unwrap();
                app.doc.model.push_pull(face, 0.15).unwrap();
                let created: std::collections::BTreeSet<u64> = app
                    .doc
                    .model
                    .root_entities()
                    .difference(&before)
                    .copied()
                    .collect();
                let part = app.doc.model.make_object(&created, false, "Member").unwrap();
                app.doc.model.objects.get_mut(&part).unwrap().stock_material_id = Some(stock.id);
                app.doc.model.set_grain_direction(part, Some(DVec3::X)).unwrap();
            }
            let distance = std::env::var("QA_DISTANCE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.85);
            let target_y = std::env::var("QA_Y").ok().and_then(|v| v.parse().ok()).unwrap_or(0.52);
            app.doc.camera.target = DVec3::new(0.12, target_y, 0.075);
            app.doc.camera.distance = distance;
            let angle = |name: &str, default: f64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
            app.doc.camera.yaw = angle("QA_YAW", std::f64::consts::FRAC_PI_2 * 0.35);
            app.doc.camera.pitch = angle("QA_PITCH", 0.5);
        }
        if let Some(section) = MainSection::NUMBERED.into_iter().chain(MainSection::PLANNING)
            .find(|s| snapshot == format!("empty-{s:?}"))
        {
            if section == MainSection::Drawings {
                app.doc.drawings.sheets.clear();
            } else if section == MainSection::CutList {
                properties_outline(&mut app.doc.model,
                    &[DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y]);
            }
            app.switch_main_section(section, &ctx);
        }
        if snapshot.starts_with("edges-") {
            let mut doc = crate::project_files::decode(include_bytes!("../../../assets/start/side-table.bup")).unwrap();
            doc.camera.yaw = -1.04;
            doc.camera.pitch = 0.49;
            doc.camera.distance = match snapshot {
                "edges-near" => 1.4,
                "edges-far" => 2.1,
                _ => 1.65,
            };
            doc.display.axes = false;
            doc.display.grain_direction = false;
            if snapshot != "edges-wood" { doc.display.face_style = benchup_core::FaceStyle::HiddenLine; }
            app = BenchUpApp::with_document(doc, None, true);
        }
        if matches!(snapshot, "section-selection" | "joinery-orbit" | "shaping-orbit") {
            let path = std::env::var_os("BENCHUP_SELECTION_QA_PROJECT").unwrap();
            let doc = crate::project_files::decode(&std::fs::read(path).unwrap()).unwrap();
            app = BenchUpApp::with_document(doc, None, true);
            app.navigate_context(None, &ctx);
            let root = *app.doc.model.objects.keys().find(|&&id| {
                app.doc.model.parent(id).is_none() && !app.doc.model.is_hidden(id)
            }).expect("QA project needs a visible top-level object");
            if snapshot != "section-selection" {
                let section = if snapshot == "joinery-orbit" { MainSection::Joinery } else { MainSection::Shaping };
                app.switch_main_section(section, &ctx);
                app.set_tool(Tool::Orbit);
            }
            app.selected.clear();
            if snapshot != "joinery-orbit" {
                app.selected.insert(root);
            }
        }
        if matches!(snapshot, "materials-warning-light" | "materials-warning-dark" | "materials-replacement") {
            ctx.set_theme(if snapshot == "materials-warning-dark" {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            app.doc.name = "Project Materials QA".into();
            app.doc.display.face_style = benchup_core::FaceStyle::Materials;
            app.inspector_width = MIN_INSPECTOR_WIDTH;
            app.inspector_layout = sidebar::InspectorLayout::right_only(&[
                sidebar::InspectorSection::Materials,
            ]);
            sidebar::set_section_open(&ctx, "materials", true);
            let stock = stock_settings::Stock {
                name: "Project oak".into(),
                ..Default::default()
            };
            app.doc.model.stock_materials.insert(stock.id, stock.definition());
            if snapshot == "materials-replacement" {
                let part = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(1., 0.3, 0.04));
                app.doc.model.objects.get_mut(&part).unwrap().stock_material_id = Some(stock.id);
                let ash = stock_settings::Stock { name: "White ash".into(), ..Default::default() };
                app.doc.model.stock_materials.insert(ash.id, ash.definition());
                app.general_settings.stock.wood = vec![stock, ash, stock_settings::Stock {
                    name: "Black walnut".into(), ..Default::default()
                }];
            }
        }
        if snapshot == "joinery" {
            use benchup_core::connections::{Connection, ConnectionOperation};
            let model = &mut app.doc.model;
            let rail = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
            let leg = ui_solid_box(model, DVec3::X * 0.25, DVec3::new(0.55, 0.1, 0.04));
            model.objects.get_mut(&rail).unwrap().name = "Rail".into();
            model.objects.get_mut(&leg).unwrap().name = "Leg".into();
            model.add_connection(Connection {
                members: [rail, leg], entry_face: None,
                operation: ConnectionOperation::Joinery(Default::default()),
            }).unwrap();
            app.switch_main_section(MainSection::Joinery, &ctx);
            app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 760.));
            app.selected = BTreeSet::from([rail, leg]);
            app.open_joinery(&ctx);
            app.view_transition = None;
        }
        if matches!(snapshot, "shaping-profiles" | "design-profiles" | "joinery-profiles") {
            app = BenchUpApp::with_document(shaping_profiles_document(), None, true);
            app.main_section = match snapshot {
                "shaping-profiles" => MainSection::Shaping,
                "joinery-profiles" => MainSection::Joinery,
                _ => MainSection::Design,
            };
        }
        if matches!(snapshot, "drill" | "drill-edit") {
            app = BenchUpApp::with_document(Document::default(), None, true);
            app.main_section = MainSection::Shaping;
            app.arm_drill();
            app.router.diameter = 0.035;
            ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(0.3, 0.18, 0.025));
            let center = DVec3::new(0.15, 0.09, 0.025);
            let face = app.doc.model.faces.values().find(|f| app.doc.model.face_contains(f, center, false)).unwrap().id;
            app.doc.model.drill(face, center, app.router.diameter, None).unwrap();
            if snapshot == "drill-edit" {
                let id = *app.doc.model.drills().keys().next().unwrap();
                app.inspect_drill(id, &ctx);
            }
            app.doc.camera.target = center;
            app.doc.camera.distance = 0.55;
            app.doc.display.grid = false;
        }
        if matches!(snapshot, "shaping" | "shaping-narrow") {
            use benchup_core::router::{Profile, Settings};
            app = BenchUpApp::with_document(Document::default(), None, true);
            app.main_section = MainSection::Shaping;
            app.inspector = true;
            let piece = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(1.2, 0.5, 0.12));
            let edge = app.doc.model.edges.values().find(|e| {
                let (a, b) = app.doc.model.points(e);
                a.z > 0.1 && b.z > 0.1 && (a.x - b.x).abs() > 1.
            }).unwrap().id;
            app.doc.model.routes.insert(edge, Settings { profile: Profile::Roundover, width: 0.025, ..Default::default() });
            app.navigate_context(Some(piece), &ctx);
            app.inspect_router_edge(edge, &ctx);
            app.doc.camera.target = DVec3::new(0.6, 0.25, 0.06);
            app.doc.camera.distance = 2.6;
            if let Some(path) = std::env::var_os("BENCHUP_SHAPING_QA_PROJECT") {
                let doc = crate::project_files::decode(&std::fs::read(path).unwrap()).unwrap();
                app = BenchUpApp::with_document(doc, None, true);
                app.main_section = MainSection::Shaping;
                let edge = *app
                    .doc
                    .model
                    .routes
                    .keys()
                    .next()
                    .expect("QA project needs a routed edge");
                app.navigate_context(app.doc.model.parent(edge), &ctx);
                app.inspect_router_edge(edge, &ctx);
            }
            if snapshot == "shaping-narrow" {
                app.set_tool(Tool::Router);
                app.router.brush = true;
                app.router.settings.profile = Profile::Roundover;
            }
        }
        if matches!(snapshot, "axis-in-front" | "axis-behind") {
            app = BenchUpApp::with_document(Document::default(), None, true);
            app.doc.display.grid = false;
            app.doc.camera.target = DVec3::Y * 3.;
            let toward_eye = (app.doc.camera.eye() - app.doc.camera.target).normalize();
            let right = DVec3::Z.cross(toward_eye).normalize();
            let up = toward_eye.cross(right);
            // Cover the same screen point with a face either behind or in
            // front of the Y axis. Both occlusion directions must work.
            let center = app.doc.camera.target
                + toward_eye * if snapshot == "axis-in-front" { -1. } else { 1. };
            let corners = [
                center - right - up,
                center + right - up,
                center + right + up,
                center - right + up,
            ];
            for i in 0..4 {
                app.doc
                    .model
                    .add_edge(corners[i], corners[(i + 1) % 4])
                    .unwrap();
            }
        }
        if snapshot == "modeled" {
            app.doc.name = "Courtyard study".into();
            let corners = [
                DVec3::new(-3., -2., 0.),
                DVec3::new(3., -2., 0.),
                DVec3::new(3., 2., 0.),
                DVec3::new(-3., 2., 0.),
            ];
            for i in 0..4 {
                let a = corners[i];
                let b = corners[(i + 1) % 4];
                app.doc.model.add_edge(a, b).unwrap();
                app.doc
                    .model
                    .add_edge(a + DVec3::Z * 3., b + DVec3::Z * 3.)
                    .unwrap();
                app.doc.model.add_edge(a, a + DVec3::Z * 3.).unwrap();
            }
            let ridge_a = DVec3::new(-3., 0., 5.);
            let ridge_b = DVec3::new(3., 0., 5.);
            app.doc.model.add_edge(ridge_a, ridge_b).unwrap();
            for (i, ridge) in [(0, ridge_a), (3, ridge_a), (1, ridge_b), (2, ridge_b)] {
                app.doc
                    .model
                    .add_edge(corners[i] + DVec3::Z * 3., ridge)
                    .unwrap();
            }
            app.selected
                .insert(*app.doc.model.edges.keys().next().unwrap());
            app.doc.camera.target = DVec3::new(0., 0., 2.);
            app.doc.camera.distance = 19.;
        }
        if snapshot == "face-selected" {
            let point = app
                .doc
                .camera
                .project(DVec3::new(0., -2., 1.5), dv(app.viewport.size()))
                .unwrap();
            let (id, _, _) = app
                .doc
                .model
                .nearest_face(app.doc.camera.ray(point, dv(app.viewport.size())))
                .unwrap();
            app.selected = BTreeSet::from([id]);
        }
        if snapshot == "axis-preview" {
            app.set_tool(Tool::Line);
            app.selected.clear();
            let start = DVec3::new(3., -2., 3.);
            app.line_start = Some(start);
            let cursor = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(start + DVec3::Z * 1.8, dv(app.viewport.size()))
                    .unwrap())
                + egui::vec2(2., 0.);
            app.update_pointer(cursor);
            assert_eq!(app.preview_alignment(), Some(Axis::Z));
        }
        if snapshot == "push-pull-preview" {
            app.doc = Document::default();
            let corners = [
                DVec3::new(-2., -2., 0.),
                DVec3::new(2., -2., 0.),
                DVec3::new(2., 2., 0.),
                DVec3::new(-2., 2., 0.),
            ];
            for i in 0..4 {
                app.doc
                    .model
                    .add_edge(corners[i], corners[(i + 1) % 4])
                    .unwrap();
            }
            app.set_tool(Tool::PushPull);
            app.selected.clear();
            let at = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(DVec3::ZERO, dv(app.viewport.size()))
                    .unwrap());
            app.begin_modeling(at, &ctx);
            let end = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(DVec3::Z * 2., dv(app.viewport.size()))
                    .unwrap());
            app.update_modeling(end);
            assert_eq!(
                app.modeling
                    .as_ref()
                    .unwrap()
                    .preview
                    .as_ref()
                    .unwrap()
                    .faces
                    .len(),
                6
            );
        }
        if snapshot == "painted" {
            let preview = app.modeling.take().unwrap().preview.unwrap();
            app.doc.model = preview;
            app.set_tool(Tool::Paint);
            app.selected.clear();
            for id in app.doc.model.faces.keys().copied().collect::<Vec<_>>() {
                app.doc.model.paint_face(id, [195, 96, 67]).unwrap();
            }
        }
        if snapshot == "context-menu" {
            app.set_tool(Tool::Select);
            app.selected = app.doc.model.selectable_entities();
            app.create_object(&ctx, false, "House");
        }
        if snapshot == "component-dialog" {
            egui::Popup::close_all(&ctx);
            app.object_creation = Some(ObjectCreation {
                component: true,
                name: "House component".into(),
            });
        }
        if snapshot == "paste-preview" {
            app.object_creation = None;
            app.context_action(&ctx, ContextAction::Copy);
            app.context_action(&ctx, ContextAction::Paste);
        }
        if snapshot == "group-edit" {
            app.doc = Document::default();
            app.doc.name = "Nested assemblies".into();
            app.set_tool(Tool::Select);
            let corners = [
                DVec3::new(-2., -2., 0.),
                DVec3::new(2., -2., 0.),
                DVec3::new(2., 2., 0.),
                DVec3::new(-2., 2., 0.),
            ];
            for i in 0..4 {
                app.doc
                    .model
                    .add_edge(corners[i], corners[(i + 1) % 4])
                    .unwrap();
            }
            let panel = app
                .doc
                .model
                .make_object(&app.doc.model.selectable_entities(), false, "Panel")
                .unwrap();
            let assembly = app
                .doc
                .model
                .make_object(&BTreeSet::from([panel]), true, "Assembly")
                .unwrap();
            let copy = app.doc.model.copy_entities(&BTreeSet::from([assembly]));
            app.doc.model.paste_entities(&copy, DVec3::X * 6.);
            app.doc.camera.target = DVec3::X * 2.;
            app.doc.camera.distance = 21.;
            app.enter_object(assembly, &ctx);
        }
        if snapshot == "nested-edit" {
            let assembly = app.doc.model.edit_context.unwrap();
            let panel = *app.doc.model.objects[&assembly]
                .entities
                .iter()
                .find(|id| app.doc.model.objects.contains_key(id))
                .unwrap();
            app.enter_object(panel, &ctx);
            let face = *app
                .doc
                .model
                .object_contents(panel)
                .unwrap()
                .faces
                .keys()
                .next()
                .unwrap();
            app.selected = BTreeSet::from([face]);
        }
        if snapshot == "move-alignment" {
            app.doc = Document::default();
            app.doc.camera.target = DVec3::new(0., 1., 2.);
            let start = DVec3::new(-4., -3., 2.);
            let moving = app
                .doc
                .model
                .add_edge(start, start + DVec3::X * 0.5)
                .unwrap();
            for reference in [DVec3::new(0., 4., 2.), DVec3::new(3., 0., 2.)] {
                app.doc
                    .model
                    .add_edge(reference, reference + DVec3::new(0.31, 0.27, 0.19))
                    .unwrap();
            }
            app.selected = BTreeSet::from([moving]);
            app.set_tool(Tool::Move);
            let anchor = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(start, dv(app.viewport.size()))
                    .unwrap());
            app.begin_modeling(anchor, &ctx);
        }
        if snapshot == "rectangle-preview" {
            app.doc = Document::default();
            app.set_tool(Tool::Rectangle);
            app.notice = None;
            app.selected.clear();
            let start = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(DVec3::new(-2., -1.5, 0.), dv(app.viewport.size()))
                    .unwrap());
            app.begin_drawing(start);
            let end = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(DVec3::new(2., 1.5, 0.), dv(app.viewport.size()))
                    .unwrap());
            app.update_pointer(end);
        }
        if snapshot == "drawing-menu" {
            app.drawing = None;
        }
        if snapshot == "measurement-menu" {
            egui::Popup::close_all(&ctx);
            app.set_tool(Tool::Dimensions);
        }
        if snapshot.starts_with("measure-") || snapshot == "dimensions" {
            egui::Popup::close_all(&ctx);
            app.doc = Document::default();
            app.doc.name = "Measured study".into();
            app.doc.camera.target = DVec3::new(2., 1., 0.);
            app.inspector = true;
            app.notice = None;
            app.selected.clear();
            let points = [
                DVec3::ZERO,
                DVec3::X * 4.,
                DVec3::new(4., 3., 0.),
                DVec3::Y * 3.,
            ];
            for i in 0..4 {
                app.doc
                    .model
                    .add_edge(points[i], points[(i + 1) % 4])
                    .unwrap();
            }
            let at = |point| {
                app.viewport.min
                    + pv(app
                        .doc
                        .camera
                        .project(point, dv(app.viewport.size()))
                        .unwrap())
            };
            let clicks = if snapshot == "measure-tape" {
                vec![at(points[0]), at(points[2])]
            } else {
                vec![at(points[0]), at(points[1]), at(points[3])]
            };
            if snapshot == "dimensions" {
                app.set_tool(Tool::Dimensions);
                let id = app
                    .doc
                    .model
                    .add_dimension(points[0], points[1], DVec3::new(0., -1.2, 0.))
                    .unwrap();
                app.doc
                    .model
                    .add_dimension(points[1], points[2], DVec3::X * 1.2)
                    .unwrap();
                app.selected = BTreeSet::from([id]);
            } else {
                app.set_tool(if snapshot == "measure-tape" {
                    Tool::TapeMeasure
                } else {
                    Tool::Protractor
                });
                for click in clicks {
                    app.measurement_click(click, &ctx);
                }
            }
        }
        if snapshot == "chain-tool" {
            egui::Popup::close_all(&ctx);
            app.doc = Document::default();
            app.inspector = true;
            app.notice = None;
            app.selected.clear();
            // A bent: two leaning legs, selected together with a chain.
            for (from, to) in [(-2.8, -0.2), (2.8, 0.2)] {
                let base = [from, from + 0.25, to + 0.25, to].map(|x| x - 0.125);
                let corners = [(base[0], 0.), (base[1], 0.), (base[2], 3.4), (base[3], 3.4)].map(|(x, z)| DVec3::new(x, 0., z));
                for i in 0..4 { app.doc.model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap(); }
            }
            app.doc.camera.target = DVec3::new(0., 0., 1.4);
            app.set_tool(Tool::Select);
            let settings = benchup_core::ChainSettings { ridge: 0.25, one_side_lighter: true, ..Default::default() };
            let chain = app.doc.model.add_chain(DVec3::X * -2.7, DVec3::X * 2.7, 2.2, settings).unwrap();
            app.selected = BTreeSet::from([chain]);
            app.selected.extend(app.doc.model.faces.keys().copied());
        }
        if snapshot.starts_with("solid-") || snapshot == "flip-planes" {
            egui::Popup::close_all(&ctx);
            app.doc = Document::default();
            app.doc.name = "Solid tools study".into();
            app.doc.camera.target = DVec3::new(2., 1., 1.);
            app.doc.camera.distance = 16.;
            app.inspector = true;
            app.notice = None;
            let a = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(3., 3., 2.));
            let b = ui_solid_box(
                &mut app.doc.model,
                DVec3::new(1.5, -1., 0.),
                DVec3::new(4.5, 2., 3.),
            );
            for (id, color) in [(a, [190, 85, 62]), (b, [84, 133, 160])] {
                let faces: Vec<_> = app
                    .doc
                    .model
                    .expand_entities(&BTreeSet::from([id]))
                    .into_iter()
                    .filter(|id| app.doc.model.faces.contains_key(id))
                    .collect();
                for face in faces {
                    app.doc.model.paint_face(face, color).unwrap();
                }
            }
            app.selected = BTreeSet::from([a, b]);
            if snapshot == "solid-menu" {
                app.set_tool(Tool::Union);
            } else if snapshot == "flip-planes" {
                app.selected = BTreeSet::from([a]);
                app.start_solid_tool(Tool::Flip, &ctx);
                app.flip_hover = Some(Axis::X);
            } else {
                app.start_solid_tool(
                    if snapshot == "solid-split" {
                        Tool::Split
                    } else {
                        Tool::Union
                    },
                    &ctx,
                );
                if snapshot == "solid-split" {
                    for id in app.selected.clone() {
                        let offset = match app.doc.model.objects[&id].name.as_str() {
                            "Split A" => DVec3::new(-1., 0., 0.),
                            "Split B" => DVec3::new(1., 0., 0.),
                            _ => DVec3::new(0., -1., 0.),
                        };
                        app.doc
                            .model
                            .move_selection(&BTreeSet::from([id]), offset)
                            .unwrap();
                    }
                }
                assert_eq!(
                    app.selected.len(),
                    if snapshot == "solid-split" { 3 } else { 1 }
                );
                app.selected.clear();
            }
        }
        if matches!(snapshot, "sidebar" | "display-section" | "display-xray") {
            egui::Popup::close_all(&ctx);
            app.set_tool(Tool::Select);
            app.inspector = true;
            app.selected.clear();
            app.notice = None;
            if snapshot == "sidebar" {
                app.doc = Document::default();
                app.doc.name = "Component collection".into();
                let object = ui_solid_box(&mut app.doc.model, DVec3::ZERO, DVec3::new(2., 2., 3.));
                let component = app
                    .doc
                    .model
                    .make_object(&BTreeSet::from([object]), true, "Cabinet")
                    .unwrap();
                let copy = app.doc.model.copy_entities(&BTreeSet::from([component]));
                let second = app.doc.model.paste_entities(&copy, DVec3::X * 4.);
                let tag = app.doc.model.add_tag("Furniture").unwrap();
                app.doc
                    .model
                    .assign_tag(&BTreeSet::from([component]), Some(tag))
                    .unwrap();
                app.doc.model.assign_tag(&second, Some(tag)).unwrap();
                app.doc.model.add_tag("Architecture").unwrap();
                app.doc.camera.target = DVec3::new(3., 1., 1.);
                app.doc.camera.distance = 16.;
            }
            app.doc.display.shadows = true;
            app.doc.display.section_planes = snapshot == "display-section";
            app.doc.display.section_cuts = snapshot == "display-section";
            app.doc.display.section_height = 1.5;
            app.doc.display.x_ray = snapshot == "display-xray";
            app.doc.display.back_edges = snapshot == "display-xray";
        }
        if snapshot == "workshop-plan" {
            ctx.set_theme(if std::env::var_os("BENCHUP_PLAN_QA_DARK").is_some() { egui::Theme::Dark } else { egui::Theme::Light });
            let fixture = std::env::var_os("BENCHUP_PLAN_QA_PROJECT").map(|p|std::fs::read(p).unwrap());
            let doc=crate::project_files::decode(fixture.as_deref().unwrap_or(include_bytes!("../../../assets/examples/Example.bup"))).unwrap();
            app = BenchUpApp::with_document(doc, None, true);
            app.main_section = MainSection::Plan;
            app.screenshot_gpu=Some((state.device.clone(),state.queue.clone()));
            app.plan_options = serde_json::from_value(serde_json::json!({"step":"stock","ideal_tools":false,"available":["measure"]})).unwrap();
        }
        if snapshot == "compact" {
            app.set_tool(Tool::Select);
            app.inspector = false;
        }
        let (width, height) = if snapshot == "compact" {
            (900_u32, 600_u32)
        } else if snapshot == "workshop-plan" && std::env::var_os("BENCHUP_PLAN_QA_NARROW").is_some() {
            (1060, 900)
        } else if snapshot == "shaping-narrow" {
            (1050, 800)
        } else if matches!(snapshot, "drill" | "drill-edit" | "shaping" | "shaping-profiles" | "design-profiles" | "joinery-profiles" | "workshop-plan") {
            (1870, 1025)
        } else {
            (1440_u32, 900_u32)
        };
        let device = &state.device;
        let queue = &state.queue;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("BenchUp QA screenshot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: state.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("QA depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth.create_view(&Default::default());
        let rail_menu = match snapshot {
            "drawing-menu" => Some(tr!("sketch.tool")),
            "solid-menu" | "measurement-menu" => Some(tr!("tools.advanced")),
            "materials-replacement" => Some("Project oak"),
            _ => None,
        };
        let rail_menu_point = rail_menu.map(|label| {
            time += 0.1;
            app.dirty_since = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Pos2::ZERO,
                        egui::vec2(width as f32, height as f32),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut eframe::Frame::_new_kittest()),
            );
            let point = text_position(&output, label);
            let mut renderer = state.renderer.write();
            for (id, deltas) in &output.textures_delta.set {
                for delta in deltas {
                    renderer.update_texture(device, queue, *id, delta);
                }
            }
            output.textures_delta.clear();
            point
        });
        let mut replacement_submenu = None;
        let mut audit_rect = Rect::NOTHING;
        let frame_count = if snapshot == "materials-replacement" { 6 } else { 4 };
        for frame in 0..frame_count {
            time += 0.1;
            app.dirty_since = None; // Snapshot edits must not write a user's saved model.
            if snapshot == "section-selection" {
                let section = [MainSection::Design, MainSection::Joinery, MainSection::Shaping, MainSection::Design][frame];
                let start = std::time::Instant::now();
                app.switch_main_section(section, &ctx);
                eprintln!("Restoring {section:?} took {:?}", start.elapsed());
                assert_eq!(app.selected.len(), usize::from(section == MainSection::Design));
            }
            let events = if let Some(point) = rail_menu_point.filter(|_| frame < 2) {
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: if snapshot == "materials-replacement" {
                            egui::PointerButton::Secondary
                        } else {
                            egui::PointerButton::Primary
                        },
                        pressed: frame == 0,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else if let Some(point) = replacement_submenu.take() {
                vec![egui::Event::PointerMoved(point)]
            } else if matches!(snapshot, "solid-union" | "solid-split" | "flip-planes") {
                vec![egui::Event::PointerMoved(egui::pos2(1100., 90.))]
            } else if snapshot == "drill" && frame > 0 {
                // Move across the same face without a camera change.
                let x = if frame == 1 { 0.07 } else { 0.23 };
                let point = app.viewport.min + pv(app.doc.camera
                    .project(DVec3::new(x, 0.09, 0.025), dv(app.viewport.size())).unwrap());
                vec![egui::Event::PointerMoved(point)]
            } else if snapshot == "context-menu" && frame < 2 {
                let point = app.viewport.min
                    + pv(app
                        .doc
                        .camera
                        .project(DVec3::new(0., -2., 1.5), dv(app.viewport.size()))
                        .unwrap());
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Secondary,
                        pressed: frame == 0,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else if snapshot == "paste-preview" {
                let point = app.viewport.min
                    + pv(app
                        .doc
                        .camera
                        .project(DVec3::new(6., 0., 0.), dv(app.viewport.size()))
                        .unwrap());
                vec![egui::Event::PointerMoved(point)]
            } else if snapshot == "move-alignment" {
                let cursor = app.viewport.min
                    + pv(app
                        .doc
                        .camera
                        .project(DVec3::new(3., 4., 2.), dv(app.viewport.size()))
                        .unwrap())
                    + egui::vec2(2., -2.);
                vec![egui::Event::PointerMoved(cursor)]
            } else {
                vec![]
            };
            let cpu_start = std::time::Instant::now();
            // Keep the font atlas and icon texture uploads for the GPU readback.
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Pos2::ZERO,
                        egui::vec2(width as f32, height as f32),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut eframe::Frame::_new_kittest()),
            );
            if frame == 3 && snapshot.starts_with("materials-warning-") {
                text_position(&output, tr!("design.materials_missing_from_settings"));
                text_position(&output, tr!("design.add_materials_to_settings"));
            }
            if snapshot == "materials-replacement" {
                if frame == 2 {
                    replacement_submenu = Some(menu_text_position(&output, tr!("design.replace_material_with")));
                } else if frame == frame_count - 1 {
                    menu_text_position(&output, "Black walnut (0.019 × 0.089 × 2.440 m)");
                }
            }
            if audit && frame == 3 {
                // CNC renders the assembly in the left panel and sheets in the center.
                // Its Design viewport is empty, so compare the relevant region instead.
                audit_rect = if snapshot.starts_with("audit-cnc_exploded-") {
                    output.shapes.iter().find_map(|shape| match &shape.shape {
                        egui::Shape::Callback(c) if c.rect.left() < app.left_inspector_width => Some(c.rect),
                        _ => None,
                    }).expect("CNC assembly viewport")
                } else if app.main_section == MainSection::Cnc {
                    Rect::from_min_max(
                        egui::pos2(app.left_inspector_width, 0.),
                        egui::pos2(width as f32 - app.inspector_width, height as f32),
                    )
                } else {
                    app.viewport
                };
                eprintln!(
                    "DISPLAY_CPU {snapshot} {:.3} ms",
                    cpu_start.elapsed().as_secs_f64() * 1000.
                );
            }
            let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
            let screen = eframe::egui_wgpu::ScreenDescriptor {
                size_in_pixels: [width, height],
                pixels_per_point: output.pixels_per_point,
            };
            let mut renderer = state.renderer.write();
            for (id, deltas) in &output.textures_delta.set {
                for delta in deltas {
                    renderer.update_texture(device, queue, *id, delta);
                }
            }
            let mut encoder = device.create_command_encoder(&Default::default());
            let buffers = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
            {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("QA scene"),
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
            }
            queue.submit(buffers.into_iter().chain([encoder.finish()]));
            for id in &output.textures_delta.free {
                renderer.free_texture(id);
            }
            output.textures_delta.clear();
        }
        let stride = (width * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("QA readback"),
            size: stride as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let (send, receive) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                send.send(result).unwrap()
            });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .unwrap();
        receive.recv().unwrap().unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        let rgba: Vec<u8> = mapped
            .chunks(stride as usize)
            .flat_map(|row| row[..width as usize * 4].iter().copied())
            .collect();
        if audit {
            let (pair, index) = snapshot.rsplit_once('-').unwrap();
            if index == "0" {
                previous_audit = Some((pair.into(), rgba.clone()));
            } else {
                let (previous_pair, before) = previous_audit.take().unwrap();
                assert_eq!(previous_pair, pair);
                let mut changed = 0;
                for y in audit_rect.top().ceil() as usize..audit_rect.bottom().floor() as usize
                {
                    for x in
                        audit_rect.left().ceil() as usize..audit_rect.right().floor() as usize
                    {
                        let offset = (y * width as usize + x) * 4;
                        changed +=
                            usize::from(rgba[offset..offset + 3] != before[offset..offset + 3]);
                    }
                }
                if !fasteners::AVAILABLE && matches!(pair,
                    "audit-fasteners" | "audit-fastener_preview" | "audit-fastener_face_handles"
                ) {
                    // Retained project settings must have no visual effect while
                    // Automatic Fasteners is temporarily unavailable.
                    assert_eq!(changed, 0, "{pair} exposed disabled fastener visuals");
                } else {
                    assert!(changed > 0, "{pair} did not change any viewport pixels");
                }
                eprintln!("DISPLAY_RENDER {pair} changed={changed}");
            }
        }
        if snapshot == "face-selected" {
            let point = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(DVec3::new(0., -2., 1.5), dv(app.viewport.size()))
                    .unwrap());
            let offset = (point.y as usize * width as usize + point.x as usize) * 4;
            assert_eq!(
                &rgba[offset..offset + 3],
                // The selected highlight is shaded by the view's key light.
                &[192, 159, 142],
                "Selected face must render a filled interior"
            );
        }
        if matches!(snapshot, "axis-in-front" | "axis-behind") {
            let point = app.viewport.min
                + pv(app
                    .doc
                    .camera
                    .project(DVec3::Y * 3., dv(app.viewport.size()))
                    .unwrap());
            let green_axis = (-2..=2).any(|dy| {
                (-2..=2).any(|dx| {
                    let x = point.x.round() as i32 + dx;
                    let y = point.y.round() as i32 + dy;
                    let offset = (y as usize * width as usize + x as usize) * 4;
                    let [r, g, b] =
                        [rgba[offset], rgba[offset + 1], rgba[offset + 2]].map(i32::from);
                    g > r + 12 && g > b + 12
                })
            });
            assert_eq!(
                green_axis,
                snapshot == "axis-in-front",
                "{snapshot}: Y axis must respect face depth"
            );
        }
        assert!(
            rgba.chunks(4)
                .any(|pixel| pixel[0] < 100 && pixel[1] < 100 && pixel[2] < 100),
            "UI should contain visible dark content"
        );
        let file = std::fs::File::create(out_dir.join(format!("{snapshot}.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgba)
            .unwrap();
        if snapshot.starts_with("edges-") {
            // Trace actual ink across each projected tabletop edge. The far
            // underside lies behind the top and should have no visible ink.
            let ink = |a: DVec3, b: DVec3| {
                let [a, b] = [a, b].map(|p| app.viewport.min
                    + pv(app.doc.camera.project(p, dv(app.viewport.size())).unwrap()));
                (5..95).filter(|&i| {
                    let p = a.lerp(b, i as f32 / 100.);
                    (-1..=1).any(|dy| (-1..=1).any(|dx| {
                        let offset = ((p.y as i32 + dy) * width as i32 + p.x as i32 + dx) as usize * 4;
                        rgba[offset..offset+3].iter().all(|&c| c < 115)
                    }))
                }).count()
            };
            let top = [DVec3::new(0.,0.,0.55), DVec3::new(0.5,0.,0.55),
                DVec3::new(0.5,0.5,0.55), DVec3::new(0.,0.5,0.55)];
            let visible = [0,1,2,3].map(|i| ink(top[i], top[(i+1)%4]));
            let hidden = ink(top[2] - DVec3::Z * 0.03, top[3] - DVec3::Z * 0.03);
            // The floating tool hint covers the foot at the closest zoom.
            let leg = ink(DVec3::new(0.48, 0.02, 0.10), DVec3::new(0.48, 0.02, 0.52));
            assert!(visible.iter().all(|&n| n >= 88) && leg >= 88, "{snapshot} top {visible:?}, leg {leg}");
            // The projection of a hidden edge can cross a visible outline.
            assert!(hidden < 6, "{snapshot} exposed the underside in {hidden} samples");
        }
        drop(mapped);
        buffer.unmap();
    }
}

fn accessible_control_position(h: &mut Harness, label: &str) -> Pos2 {
    accessible_control_rect(h, label).center()
}

fn accessible_control_rect(h: &mut Harness, label: &str) -> Rect {
    h.ctx.enable_accesskit();
    let mut nodes = std::collections::BTreeMap::new();
    for _ in 0..2 {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        if let Some(update) = output.platform_output.accesskit_update {
            nodes.extend(update.nodes);
        }
    }
    let bounds = nodes
        .values()
        .find(|node| node.label() == Some(label))
        .unwrap_or_else(|| panic!("Missing accessible control: {label}"))
        .bounds()
        .unwrap();
    Rect::from_min_max(
        egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
        egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
    )
}

fn find_text_position(output: &egui::FullOutput, label: &str) -> Option<Pos2> {
    fn locate(shape: &egui::Shape, label: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| locate(shape, label)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|shape| locate(&shape.shape, label))
}

fn text_position(output: &egui::FullOutput, label: &str) -> Pos2 {
    find_text_position(output, label).unwrap_or_else(|| panic!("Missing UI text: {label}"))
}

fn text_position_in(output: &egui::FullOutput, label: &str, area: Rect) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                let center = text.pos + text.galley.rect.center().to_vec2();
                area.contains(center).then_some(center)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing UI text in {area:?}: {label}"))
}

fn menu_text_position(output: &egui::FullOutput, label: &str) -> Pos2 {
    fn locate(shape: &egui::Shape, label: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            egui::Shape::Vec(shapes) => shapes.iter().rev().find_map(|shape| locate(shape, label)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .rev()
        .find_map(|shape| locate(&shape.shape, label))
        .unwrap_or_else(|| panic!("Missing submenu text: {label}"))
}

fn assert_menu_icon(output: &egui::FullOutput, label: &str) {
    // The rail tile can display the same text as a flyout row. Check the
    // row, not whichever copy of its label was painted last.
    let text = output
        .shapes
        .iter()
        .rev()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.job.text == label
                    && text.galley.job.sections.first().is_some_and(|s| s.format.font_id.size == 13.) =>
            {
                Some(text)
            }
            _ => None,
        })
        .expect("Menu label must be painted");
    let center = text.pos + text.galley.rect.center().to_vec2();
    let icon_rect =
        Rect::from_center_size(egui::pos2(text.pos.x - 20., center.y), egui::vec2(30., 30.));
    assert!(
        output.shapes.iter().any(|shape| {
            !matches!(shape.shape, egui::Shape::Text(_) | egui::Shape::Noop)
                && icon_rect.contains_rect(shape.shape.visual_bounding_rect())
                && shape.shape.visual_bounding_rect().is_positive()
        }),
        "Missing icon beside {label} in {icon_rect:?}"
    );
}

fn open_context_menu(h: &mut Harness, point: Pos2) -> egui::FullOutput {
    // Let egui retire the hit-test layer of a previously closed popup/window.
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    h.pointer(point, egui::PointerButton::Secondary, true, false);
    h.pointer(point, egui::PointerButton::Secondary, false, false);
    h.frame(vec![], egui::Modifiers::NONE)
}

#[test]
fn hovering_the_logo_opens_the_main_menu_and_escape_dismisses_it() {
    let mut h = Harness::new();
    h.frame(vec![], egui::Modifiers::NONE);
    let hover_logo = vec![egui::Event::PointerMoved(Harness::MAIN_MENU_BUTTON)];
    h.frame(hover_logo.clone(), egui::Modifiers::NONE);
    assert!(egui::Popup::is_any_open(&h.ctx));
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&menu, tr!("app.file"));

    h.key(Key::Escape);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    h.frame(
        vec![egui::Event::PointerMoved(h.app.viewport.center())],
        egui::Modifiers::NONE,
    );
    h.frame(hover_logo, egui::Modifiers::NONE);
    assert!(egui::Popup::is_any_open(&h.ctx));
}

#[test]
fn main_menu_switches_from_start_to_project_commands() {
    let mut h = Harness::new();
    h.app.request_project(projects::Action::New, &h.ctx);
    assert!(h.app.project.start_open);
    let sections = [tr!("app.edit"), tr!("app.view"), tr!("app.tools")];
    let project_commands = [tr!("common.save"), tr!("app.save_as"), tr!("app.export")];
    let menu = h.open_main_menu();
    menu_text_position(&menu, tr!("app.help"));
    for label in sections {
        assert!(find_text_position(&menu, label).is_none(), "{label}");
    }
    h.click(menu_text_position(&menu, tr!("app.file")));
    let file = h.frame(vec![], egui::Modifiers::NONE);
    for label in [tr!("common.open"), tr!("app.settings"), tr!("app.import")] {
        menu_text_position(&file, label);
    }
    for label in project_commands {
        assert!(find_text_position(&file, label).is_none(), "{label}");
    }
    h.frame(vec![egui::Event::PointerMoved(menu_text_position(&file, tr!("app.import")))], egui::Modifiers::NONE);
    let import = h.frame(vec![], egui::Modifiers::NONE);
    for label in [tr!("app.sketchup_skp"), tr!("app.stl_stl_millimetres"), tr!("app.wavefront_obj_obj_metres"), tr!("app.dxf_2d_dxf")] {
        menu_text_position(&import, label);
    }

    h.key(Key::Escape);
    let blank = accessible_control_position(&mut h, tr!("start.blank"));
    h.click(blank);
    assert!(!h.app.project.start_open);
    let menu = h.open_main_menu();
    for label in sections {
        menu_text_position(&menu, label);
    }
    h.click(menu_text_position(&menu, tr!("app.file")));
    let file = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&file, tr!("app.new_project"));
    for label in project_commands {
        menu_text_position(&file, label);
    }
}

#[test]
fn main_menu_chevron_opens_all_sections_at_wide_and_minimum_widths() {
    for width in [1440., 800.] {
        let mut h = Harness::new();
        h.size.x = width;
        let chevron = accessible_control_position(&mut h, tr!("app.main_menu"));
        h.click(chevron);
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        let positions = [
            tr!("app.file"),
            tr!("app.edit"),
            tr!("app.view"),
            tr!("app.tools"),
            tr!("app.help"),
        ]
        .map(|label| menu_text_position(&menu, label));
        assert!(positions.windows(2).all(|pair| pair[0].y < pair[1].y));
        h.key(Key::Escape);
        assert!(!egui::Popup::is_any_open(&h.ctx));
    }
}

#[test]
fn clicking_the_open_main_menu_keeps_nested_menus_open() {
    let mut h = Harness::new();
    let menu = h.open_main_menu_section(tr!("app.file"));
    let import = menu_text_position(&menu, tr!("app.import"));

    h.frame(vec![egui::Event::PointerMoved(import)], egui::Modifiers::NONE);
    let submenu = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&submenu, tr!("app.sketchup_skp"));

    assert!(window_commands(&h.click(Harness::MAIN_MENU_BUTTON)).is_empty());
    let submenu = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&submenu, tr!("app.sketchup_skp"));

    h.click(h.app.viewport.center());
    assert!(!egui::Popup::is_any_open(&h.ctx));
}

#[test]
fn dragging_from_the_main_menu_button_activates_a_command_on_release() {
    for switch_menu in [false, true] {
        let mut h = Harness::new();
        h.pointer(Harness::MAIN_MENU_BUTTON, egui::PointerButton::Primary, true, false);
        assert!(egui::Popup::is_any_open(&h.ctx));
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        let help = menu_text_position(&menu, tr!("app.help"));
        if switch_menu {
            let file = menu_text_position(&menu, tr!("app.file"));
            h.frame(vec![egui::Event::PointerMoved(file)], egui::Modifiers::NONE);
            let file_menu = h.frame(vec![], egui::Modifiers::NONE);
            menu_text_position(&file_menu, tr!("app.new_project"));
        }
        h.frame(vec![egui::Event::PointerMoved(help)], egui::Modifiers::NONE);
        let help_menu = h.frame(vec![], egui::Modifiers::NONE);
        let shortcuts = menu_text_position(&help_menu, tr!("app.keyboard_shortcuts"));
        let output = h.frame(vec![egui::Event::PointerMoved(shortcuts)], egui::Modifiers::NONE);
        assert!(window_commands(&output).is_empty());
        assert!(!h.app.help);
        h.pointer(shortcuts, egui::PointerButton::Primary, false, false);
        assert!(h.app.help);
        assert!(!egui::Popup::is_any_open(&h.ctx));
    }
}

#[test]
fn main_menu_press_can_select_in_a_nested_submenu_or_release_outside() {
    for select_item in [false, true] {
        let mut h = Harness::new();
        let initial_cuts = h.app.doc.display.section_cuts;

        h.pointer(Harness::MAIN_MENU_BUTTON, egui::PointerButton::Primary, true, false);
        let menu = h.frame(vec![], egui::Modifiers::NONE);
        let view = menu_text_position(&menu, tr!("app.view"));
        h.frame(vec![egui::Event::PointerMoved(view)], egui::Modifiers::NONE);
        let view_menu = h.frame(vec![], egui::Modifiers::NONE);
        let sections = menu_text_position(&view_menu, tr!("view_controls.sections"));
        h.frame(vec![egui::Event::PointerMoved(sections)], egui::Modifiers::NONE);
        let submenu = h.frame(vec![], egui::Modifiers::NONE);
        let cuts = menu_text_position(&submenu, tr!("view_controls.section_cuts"));
        let target = if select_item { cuts } else { h.app.viewport.center() };

        h.frame(vec![egui::Event::PointerMoved(target)], egui::Modifiers::NONE);
        assert_eq!(h.app.doc.display.section_cuts, initial_cuts);
        h.pointer(target, egui::PointerButton::Primary, false, false);
        assert_eq!(h.app.doc.display.section_cuts, initial_cuts ^ select_item);
        assert_eq!(egui::Popup::is_any_open(&h.ctx), select_item);
    }
}

#[test]
fn menus_block_background_hover_and_restore_it_after_closing() {
    for context_menu in [true, false] {
        let mut h = Harness::new();
        let menu = if context_menu {
            let point = h.app.viewport.center();
            open_context_menu(&mut h, point)
        } else {
            let output = h.frame(vec![], egui::Modifiers::NONE);
            h.click(text_position(&output, tr!("sketch.tool")));
            h.frame(vec![], egui::Modifiers::NONE)
        };
        let target = if context_menu {
            text_position(&menu, "Delete")
        } else {
            menu_text_position(&menu, Tool::Circle.label())
        };
        assert!(h.app.viewport.contains(target));
        let point = h
            .app
            .doc
            .camera
            .ray(dv(target - h.app.viewport.min), dv(h.app.viewport.size()))
            .plane_z(0.)
            .unwrap();
        let edge = h
            .app
            .doc
            .model
            .add_edge(point - DVec3::X, point + DVec3::X)
            .unwrap();
        h.app.picking_preparations = 0;
        h.frame(
            vec![egui::Event::PointerMoved(target)],
            egui::Modifiers::NONE,
        );
        assert_eq!(h.app.hover, None);
        assert_eq!(h.app.picking_preparations, 0);

        // Covering an existing highlight must also clear it without mouse motion.
        h.app.hover = Some(edge);
        h.app.flip_hover = Some(Axis::X);
        h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(h.app.hover, None);
        assert_eq!(h.app.flip_hover, None);

        h.key(Key::Escape);
        h.frame(vec![], egui::Modifiers::NONE);
        h.frame(
            vec![egui::Event::PointerMoved(target)],
            egui::Modifiers::NONE,
        );
        assert_eq!(h.app.hover, Some(edge));
    }
}

#[test]
fn context_menu_preserves_multiselection_groups_and_ungroups_through_pointer_input() {
    let mut h = Harness::new();
    let a = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let b = h
        .app
        .doc
        .model
        .add_edge(DVec3::Y * 2., DVec3::new(2., 2., 0.))
        .unwrap();
    h.app.selected = BTreeSet::from([a, b]);
    let point = h.at(DVec3::X);
    let menu = open_context_menu(&mut h, point);
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    for label in [
        "Make Group…",
        "Create Component…",
        "Ungroup",
        "Explode",
        "Cut",
        "Copy",
        "Paste",
        "Paste in Place",
        "Delete",
        "Hide",
        "Lock",
    ] {
        text_position(&menu, label);
    }
    h.click(text_position(&menu, "Make Group…"));
    assert!(h.app.doc.model.objects.is_empty());
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    let creation = h.app.object_creation.as_mut().unwrap();
    assert!(!creation.component);
    h.frame(
        vec![egui::Event::Text("Assembly".into())],
        egui::Modifiers::NONE,
    );
    let dialog = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&dialog, "Make Group");
    h.click(text_position(&dialog, "Create"));
    assert_eq!(h.app.doc.model.objects.len(), 1);
    let group = *h.app.selected.first().unwrap();
    assert_eq!(h.app.doc.model.objects[&group].entities.len(), 2);
    assert_eq!(h.app.doc.model.objects[&group].name, "Assembly");
    let menu = open_context_menu(&mut h, point);
    h.click(text_position(&menu, "Ungroup"));
    assert!(h.app.doc.model.objects.is_empty());
    assert_eq!(h.app.selected.len(), 2);
    assert_eq!(h.app.doc.history.undo_label(), Some("Ungroup"));
}

#[test]
fn context_menu_creates_named_component_and_explodes_it() {
    let mut h = Harness::new();
    h.app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let point = h.at(DVec3::X);
    let menu = open_context_menu(&mut h, point);
    h.click(text_position(&menu, "Create Component…"));
    assert!(h.app.object_creation.is_some());
    assert!(h.app.doc.model.objects.is_empty());
    h.frame(
        vec![egui::Event::Text("Beam".into())],
        egui::Modifiers::NONE,
    );
    let dialog = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&dialog, "Create"));
    let id = *h.app.selected.first().unwrap();
    assert_eq!(h.app.doc.model.objects[&id].name, "Beam");
    assert!(matches!(
        h.app.doc.model.objects[&id].kind,
        ObjectKind::Component { .. }
    ));
    let menu = open_context_menu(&mut h, point);
    h.click(text_position(&menu, "Explode"));
    assert!(h.app.doc.model.objects.is_empty());
    h.app.doc.model.validate().unwrap();
}

#[test]
fn clipboard_events_support_in_place_paste_click_placement_cut_cancel_and_undo() {
    let mut h = Harness::new();
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    let id = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    h.app.selected.insert(id);
    h.frame(vec![egui::Event::Copy], egui::Modifiers::NONE);
    assert!(h.app.clipboard.is_some());
    h.frame(
        vec![egui::Event::Paste(String::new())],
        egui::Modifiers::SHIFT,
    );
    assert!(h.app.paste_preview.is_none());
    assert_eq!(h.app.doc.model.edges.len(), 2);
    let edge = &h.app.doc.model.edges[h.app.selected.first().unwrap()];
    assert_eq!(h.app.doc.model.points(edge), (DVec3::ZERO, DVec3::X * 2.));
    h.frame(
        vec![egui::Event::Paste(String::new())],
        egui::Modifiers::NONE,
    );
    assert!(h.app.paste_preview.is_some());
    h.key(Key::Escape);
    assert!(h.app.paste_preview.is_none());
    assert_eq!(h.app.doc.model.edges.len(), 2);
    h.frame(
        vec![egui::Event::Paste(String::new())],
        egui::Modifiers::NONE,
    );
    h.click(h.at(DVec3::new(4., 3., 0.)));
    assert!(h.app.paste_preview.is_none());
    assert_eq!(h.app.tool, Tool::Select);
    assert_eq!(h.app.doc.model.edges.len(), 3);
    let edge = &h.app.doc.model.edges[h.app.selected.first().unwrap()];
    let (a, b) = h.app.doc.model.points(edge);
    assert!(((a + b) * 0.5).distance(DVec3::new(4., 3., 0.)) < 1e-5);
    h.frame(vec![egui::Event::Cut], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.model.edges.len(), 2);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edges.len(), 3);
    h.app.doc.model.validate().unwrap();
}

#[test]
fn context_menu_lock_protects_delete_and_hide_can_be_reversed_from_outliner() {
    let mut h = Harness::new();
    let id = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let point = h.at(DVec3::X);
    let menu = open_context_menu(&mut h, point);
    h.click(text_position(&menu, "Lock"));
    assert!(h.app.doc.model.locked.contains(&id));
    h.key(Key::Delete);
    h.frame(vec![egui::Event::Cut], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.model.edges.len(), 1);
    let menu = open_context_menu(&mut h, point);
    h.click(text_position(&menu, "Unlock"));
    assert!(h.app.doc.model.locked.is_empty());
    let menu = open_context_menu(&mut h, point);
    h.click(text_position(&menu, "Hide"));
    assert!(h.app.selected.is_empty());
    assert!(h.app.doc.model.hidden.contains(&id));
    sidebar::set_section_open(&h.ctx, "outliner_geometry/None", true);
    let tree = h.frame(vec![], egui::Modifiers::NONE);
    let row = text_position(&tree, &format!("#{id}"));
    let menu = open_context_menu(&mut h, row);
    h.click(text_position(&menu, "Unhide"));
    assert!(h.app.doc.model.hidden.is_empty());
    h.click(point);
    assert_eq!(h.app.selected, BTreeSet::from([id]));
}

fn modeling_rectangle(h: &mut Harness) -> u64 {
    let points = [
        DVec3::ZERO,
        DVec3::new(4., 0., 0.),
        DVec3::new(4., 4., 0.),
        DVec3::new(0., 4., 0.),
    ];
    for i in 0..4 {
        h.app
            .doc
            .model
            .add_edge(points[i], points[(i + 1) % 4])
            .unwrap();
    }
    *h.app.doc.model.faces.keys().next().unwrap()
}

fn modeling_number(h: &mut Harness, value: &str) {
    h.frame(vec![egui::Event::Text(value.into())], egui::Modifiers::NONE);
    h.key(Key::Enter);
}

#[test]
fn push_pull_selected_single_face_group_without_opening_it() {
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    let group = h.app.doc.model.make_object(
        &h.app.doc.model.selectable_entities(), false, "Panel",
    ).unwrap();
    h.app.selected = BTreeSet::from([group]);
    let face = *h.app.doc.model.faces.keys().next().unwrap();
    h.key(Key::P);
    assert_eq!(h.app.selected_modeling_face(), Some(face));
    let before = h.app.doc.model.clone();
    let at = h.at(DVec3::new(2., 2., 0.));
    h.click(at);
    assert_eq!(h.app.modeling.as_ref().unwrap().face, Some(face));
    assert_eq!(h.app.doc.model.edit_context, None);
    h.frame(vec![egui::Event::PointerMoved(h.at(DVec3::new(2., 2., 1.)))], egui::Modifiers::NONE);
    assert!(h.app.modeling.as_ref().unwrap().preview.as_ref().unwrap()
        .object_contents(group).unwrap().faces.len() > 1);
    assert_eq!(h.app.doc.model, before);
    h.key(Key::Escape);
    assert_eq!(h.app.doc.model, before);
    assert_eq!(h.app.selected, BTreeSet::from([group]));
    h.click(at);
    modeling_number(&mut h, "2");
    assert_eq!(h.app.doc.model.object_contents(group).unwrap().faces.len(), 6);
    assert_eq!(h.app.doc.model.edit_context, None);
    assert_eq!(h.app.selected, BTreeSet::from([group]));
    assert_eq!(h.app.selected_modeling_face(), None, "Solid groups need explicit face editing");
    h.app.doc.model.validate().unwrap();
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn push_pull_pointer_preview_numeric_commit_cancel_and_undo() {
    let mut h = Harness::new();
    let face = modeling_rectangle(&mut h);
    h.app.doc.camera.fit(h.app.doc.model.bounds(), dv(h.app.viewport.size()));
    h.app.doc.snap_to_geometry = false;
    let original = h.app.doc.model.clone();
    h.key(Key::P);
    let at = h.at(DVec3::new(2., 2., 0.));
    h.click(at);
    assert!(h.app.modeling.is_some());
    let end = h.at(DVec3::new(2., 2., 2.));
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    assert_eq!(
        h.app.doc.model, original,
        "Preview must not change saved geometry"
    );
    let edit = h.app.modeling.as_ref().unwrap();
    assert!(edit.preview.as_ref().unwrap().faces.len() > 1);
    modeling_number(&mut h, "2");
    assert!(h.app.modeling.is_none());
    assert_eq!(h.app.doc.model.faces.len(), 6);
    assert_eq!(h.app.doc.history.undo_label(), Some("Extrude"));
    assert_ne!(h.app.selected, BTreeSet::from([face]));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, original);
    h.click(at);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.key(Key::Escape);
    assert!(h.app.modeling.is_none());
    assert_eq!(h.app.doc.model, original);
    assert!(h.app.doc.history.undo_label().is_none());
}

#[test]
fn push_pull_locked_axes_constrain_pointer_previews_and_typed_commits() {
    for (axis, key, input, distance) in [
        (Axis::X, Key::ArrowRight, "-2m", -2.),
        (Axis::Y, Key::ArrowLeft, "2m", 2.),
        (Axis::Z, Key::ArrowUp, "2m", 2.),
    ] {
        let mut h = Harness::new();
        let points = [
            DVec3::new(1., 1., 3.),
            DVec3::new(4., 1., 0.),
            DVec3::new(4., 4., -3.),
            DVec3::new(1., 4., 0.),
        ];
        for i in 0..4 {
            h.app
                .doc
                .model
                .add_edge(points[i], points[(i + 1) % 4])
                .unwrap();
        }
        h.app.doc.snap_to_geometry = false;
        h.app.doc.snap_to_axes = false;
        let before = h.app.doc.model.clone();
        h.key(Key::P);
        h.key(key);
        assert_eq!(h.app.lock, Some(axis));
        h.click(h.at(DVec3::new(2.5, 2.5, 0.)));
        let anchor = h.app.modeling.as_ref().unwrap().anchor;
        h.frame(
            vec![egui::Event::PointerMoved(
                h.at(anchor + axis.vector() * 1.5),
            )],
            egui::Modifiers::NONE,
        );
        let edit = h.app.modeling.as_ref().expect("locked pull must remain active");
        assert_eq!(edit.direction, axis.vector());
        assert!((edit.value - 1.5).abs() < 1e-5);
        let check = |model: &Model, delta: DVec3| {
            let cap = model
                .faces
                .values()
                .find(|face| {
                    face.vertices.iter().all(|id| {
                            points.iter().any(|point| {
                                model.vertices[id].position.distance(*point + delta) < 1e-5
                            })
                        })
                })
                .unwrap_or_else(|| panic!("missing cap for {delta:?}: {:?}", model.vertices));
            assert_eq!(cap.vertices.len(), 4);
            model.validate().unwrap();
        };
        check(edit.preview.as_ref().unwrap(), axis.vector() * 1.5);
        assert_eq!(h.app.doc.model, before);
        // Clicking commits the same directional extrusion as the preview.
        h.click(h.at(anchor + axis.vector() * 1.5));
        check(&h.app.doc.model, axis.vector() * 1.5);
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, before);
        // Undo resets tool constraints; acquire the lock for the next gesture.
        h.key(key);
        h.click(h.at(DVec3::new(2.5, 2.5, 0.)));
        h.app.length_input = input.into();
        h.app.update_modeling(h.at(anchor + axis.vector()));
        check(
            h.app.modeling.as_ref().unwrap().preview.as_ref().unwrap(),
            axis.vector() * distance,
        );
        h.key(Key::Enter);
        assert!(h.app.modeling.is_none());
        check(&h.app.doc.model, axis.vector() * distance);
        assert_eq!(h.app.doc.history.undo_label(), Some("Extrude"));
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, before);
    }
}

#[test]
fn push_pull_switches_and_clears_axis_locks_during_a_pull() {
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    h.key(Key::P);
    h.click(h.at(DVec3::new(2., 2., 0.)));
    let normal_direction = h.app.modeling.as_ref().unwrap().direction;
    let before = h.app.doc.model.clone();
    h.app.length_input = "2m".into();
    for (key, axis) in [(Key::ArrowRight, Axis::X), (Key::ArrowLeft, Axis::Y)] {
        h.key(Key::ArrowDown);
        h.key(key);
        let edit = h.app.modeling.as_ref().unwrap();
        assert_eq!(h.app.lock, Some(axis));
        assert_eq!(edit.direction, axis.vector());
        assert!(
            edit.preview.is_none(),
            "A parallel lock must not extrude along the normal"
        );
        assert!(edit.error.unwrap().contains("parallel"));
        h.key(Key::Enter);
        assert!(h.app.modeling.is_some());
        assert_eq!(h.app.doc.model, before);
        assert!(h.app.doc.history.undo_label().is_none());
    }
    h.key(Key::ArrowDown);
    h.key(Key::ArrowUp);
    assert_eq!(h.app.modeling.as_ref().unwrap().direction, DVec3::Z);
    assert!(h.app.modeling.as_ref().unwrap().preview.is_some());
    h.key(Key::ArrowUp);
    assert_eq!(h.app.lock, None);
    assert_eq!(h.app.modeling.as_ref().unwrap().direction, normal_direction);
    h.key(Key::ArrowRight);
    h.key(Key::ArrowDown);
    assert_eq!(h.app.lock, None);
    assert_eq!(h.app.modeling.as_ref().unwrap().direction, normal_direction);
    // Toolbar locks must refresh even while the pointer is outside the viewport.
    h.frame(
        vec![egui::Event::PointerMoved(egui::pos2(2., 2.))],
        egui::Modifiers::NONE,
    );
    h.app.set_axis_lock(Some(Axis::X), &h.ctx);
    assert_eq!(h.app.modeling.as_ref().unwrap().direction, DVec3::X);
    assert!(h.app.modeling.as_ref().unwrap().preview.is_none());
    h.key(Key::Enter);
    assert_eq!(h.app.doc.model, before);
    assert!(h.app.modeling.is_some());
    h.app.set_axis_lock(Some(Axis::Z), &h.ctx);
    h.key(Key::Enter);
    assert!(h.app.modeling.is_none());
    h.app.doc.model.validate().unwrap();
}

#[test]
fn offset_then_push_down_previews_and_commits_an_open_recess() {
    let mut h = Harness::new();
    let rim = modeling_rectangle(&mut h);
    h.key(Key::F);
    let offset_at = h.at(DVec3::new(2., 0.25, 0.));
    h.click(offset_at);
    modeling_number(&mut h, "0.5");
    let before = h.app.doc.model.clone();
    assert_eq!(before.faces[&rim].holes.len(), 1);

    h.key(Key::P);
    let at = h.at(DVec3::new(2., 2., 0.));
    h.click(at);
    let inner = h.app.modeling.as_ref().unwrap().face.unwrap();
    let end = h.at(DVec3::new(2., 2., -1.));
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    let preview = h.app.modeling.as_ref().unwrap().preview.as_ref().unwrap();
    assert!(!preview.faces.contains_key(&inner));
    let ray = benchup_core::Ray {
        origin: DVec3::new(2., 2., 10.),
        direction: -DVec3::Z,
    };
    let (_, _, point) = preview.nearest_face(ray).unwrap();
    assert!(point.distance(DVec3::new(2., 2., -1.)) < 1e-6);
    assert_eq!(h.app.doc.model, before);
    h.key(Key::Escape);
    assert_eq!(h.app.doc.model, before);

    h.click(at);
    modeling_number(&mut h, "-1");
    assert!(h.app.modeling.is_none());
    assert!(!h.app.doc.model.faces.contains_key(&inner));
    assert_eq!(h.app.doc.model.faces.len(), 6);
    let (floor, _, point) = h.app.doc.model.nearest_face(ray).unwrap();
    assert!(point.distance(DVec3::new(2., 2., -1.)) < 1e-6);
    assert_eq!(h.app.selected, BTreeSet::from([floor]));
    assert_eq!(h.app.doc.history.undo_label(), Some("Extrude"));
    h.app.doc.model.validate().unwrap();
    let after = h.app.doc.model.clone();
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model, after);
}

#[test]
fn move_and_scale_real_pointer_clicks_and_axis_locked_numeric_distance() {
    let mut h = Harness::new();
    let face = modeling_rectangle(&mut h);
    h.app.selected = BTreeSet::from([face]);
    h.key(Key::M);
    let start = h.at(DVec3::new(2., 2., 0.));
    h.click(start);
    h.key(Key::ArrowUp);
    let end = h.at(DVec3::new(2., 2., 2.));
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    modeling_number(&mut h, "3");
    assert!(
        h.app
            .doc
            .model
            .vertices
            .values()
            .all(|v| (v.position.z - 3.).abs() < 1e-6)
    );
    assert_eq!(h.app.doc.history.undo_label(), Some("Move"));
    h.key(Key::S);
    let reference = h.at(DVec3::new(3., 3., 3.));
    h.click(reference);
    modeling_number(&mut h, "0.5");
    assert!((h.app.doc.model.face_area(&h.app.doc.model.faces[&face]) - 4.).abs() < 1e-7);
    assert_eq!(h.app.doc.history.undo_label(), Some("Scale"));
    h.key(Key::M);
    let start = h.at(DVec3::new(2., 2., 3.));
    h.click(start);
    let end = h.at(DVec3::new(4., 2., 3.));
    h.click(end);
    assert!(h.app.modeling.is_none());
    let center = h.app.doc.model.selection_center(&h.app.selected).unwrap();
    assert!((center - DVec3::new(4., 2., 3.)).length() < 1e-6);
}

#[test]
fn offset_and_paint_through_viewport_preserve_history_and_saved_color() {
    let mut h = Harness::new();
    let face = modeling_rectangle(&mut h);
    h.key(Key::F);
    let at = h.at(DVec3::new(2., 0.25, 0.));
    h.click(at);
    modeling_number(&mut h, "0.5");
    assert!(h.app.modeling.is_none());
    assert_eq!(h.app.doc.model.edges.len(), 8);
    assert_eq!(h.app.doc.history.undo_label(), Some("Offset"));
    h.key(Key::B);
    assert!(h.app.inspector);
    h.app.paint_color = [45, 103, 188];
    let inside = h.at(DVec3::new(2., 2., 0.));
    h.click(inside);
    let colors = h.app.doc.model.face_colors.clone();
    assert_eq!(colors.len(), 1);
    assert_eq!(colors.values().next(), Some(&[45, 103, 188]));
    assert_eq!(h.app.doc.history.undo_label(), Some("Paint face"));
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.face_colors.is_empty());
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model.face_colors, colors);
    h.app.doc.model.locked.insert(face);
    h.app.paint_color = [0, 0, 0];
    let border = h.at(DVec3::new(2., 0.25, 0.));
    h.click(border);
    assert!(
        !h.app
            .doc
            .model
            .face_colors
            .values()
            .any(|c| *c == [0, 0, 0])
    );
}

#[test]
fn system_clipboard_geometry_can_be_pasted_into_a_different_window() {
    let mut source = Harness::new();
    source
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    source.app.selected = source.app.doc.model.selectable_entities();
    let copied = source.frame(vec![egui::Event::Copy], egui::Modifiers::NONE);
    let text = copied
        .platform_output
        .commands
        .iter()
        .find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap();
    let mut destination = Harness::new();
    destination.frame(vec![egui::Event::Paste(text)], egui::Modifiers::SHIFT);
    assert_eq!(destination.app.doc.model.edges.len(), 1);
    destination.app.doc.model.validate().unwrap();
    let before = destination.app.doc.model.clone();
    destination.frame(
        vec![egui::Event::Paste("benchup-geometry-v1\n{}".into())],
        egui::Modifiers::SHIFT,
    );
    assert_eq!(destination.app.doc.model, before);
}

#[test]
fn move_preview_and_commit_combine_two_reference_axes_and_undo_exactly() {
    let mut h = Harness::new();
    let start = DVec3::new(-4., -3., 2.);
    let target = DVec3::new(3., 4., 2.);
    let moving = h
        .app
        .doc
        .model
        .add_edge(start, start + DVec3::X * 0.5)
        .unwrap();
    let vertex = h.app.doc.model.edges[&moving].a;
    for reference in [DVec3::new(0., 4., 2.), DVec3::new(3., 0., 2.)] {
        h.app
            .doc
            .model
            .add_edge(reference, reference + DVec3::new(0.31, 0.27, 0.19))
            .unwrap();
    }
    h.app.selected = BTreeSet::from([moving]);
    let before = h.app.doc.model.clone();
    h.key(Key::M);
    let anchor = h.at(start);
    h.click(anchor);
    let cursor = h.at(target) + egui::vec2(2., -2.);
    h.frame(
        vec![egui::Event::PointerMoved(cursor)],
        egui::Modifiers::NONE,
    );
    let edit = h.app.modeling.as_ref().unwrap();
    assert_eq!(edit.guides.len(), 2);
    assert!(edit.guides.iter().any(|g| g.axis == Axis::X));
    assert!(edit.guides.iter().any(|g| g.axis == Axis::Y));
    assert!((edit.preview.as_ref().unwrap().vertices[&vertex].position - target).length() < 1e-7);
    assert_eq!(h.app.doc.model, before);
    h.click(cursor);
    assert!(h.app.modeling.is_none());
    assert!((h.app.doc.model.vertices[&vertex].position - target).length() < 1e-7);
    assert_eq!(h.app.doc.history.undo_label(), Some("Move"));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

fn double_click_object(h: &mut Harness, world: DVec3) {
    h.time += 0.4;
    let point = h.at(world);
    h.click(point);
    h.click(point);
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
}

#[test]
fn joinery_keeps_a_double_clicked_part_selected_without_opening_it() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let edge = model.add_edge(DVec3::ZERO, DVec3::X * 2.).unwrap();
    let part = model.make_object(&BTreeSet::from([edge]), false, "Part").unwrap();
    let child = *model.objects[&part].entities.first().unwrap();
    h.app.changed(&h.ctx);
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);

    double_click_object(&mut h, DVec3::X);
    assert_eq!(h.app.selected, BTreeSet::from([part]));
    assert_eq!(h.app.doc.model.edit_context, None);

    h.app.context_action(&h.ctx, ContextAction::EditObject);
    assert!(!h.app.prepare_outliner_selection(child, &h.ctx));
    assert_eq!(h.app.doc.model.edit_context, None);

    h.app.switch_main_section(MainSection::Design, &h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    double_click_object(&mut h, DVec3::X);
    assert_eq!(h.app.doc.model.edit_context, Some(part));
}

#[test]
fn double_click_enters_nested_objects_and_escape_and_breadcrumb_leave_levels() {
    for component in [false, true] {
        let mut h = Harness::new();
        let edge = h
            .app
            .doc
            .model
            .add_edge(DVec3::ZERO, DVec3::X * 2.)
            .unwrap();
        h.app
            .doc
            .model
            .make_object(&BTreeSet::from([edge]), !component, "Inner")
            .unwrap();
        let outer = h
            .app
            .doc
            .model
            .make_object(&h.app.doc.model.selectable_entities(), component, "Outer")
            .unwrap();
        let inner = *h.app.doc.model.objects[&outer]
            .entities
            .iter()
            .find(|id| h.app.doc.model.objects.contains_key(id))
            .unwrap();
        double_click_object(&mut h, DVec3::X);
        assert_eq!(h.app.doc.model.edit_context, Some(outer));
        assert!(h.app.selected.is_empty());
        h.click(h.at(DVec3::X));
        assert_eq!(h.app.selected, BTreeSet::from([inner]));
        double_click_object(&mut h, DVec3::X);
        assert_eq!(h.app.doc.model.edit_path(), vec![outer, inner]);
        let selection = h.app.doc.model.selectable_entities();
        assert!(!selection.is_empty());
        h.app.selected = selection.clone();
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        text_position(&frame, "Outer");
        h.click(text_position(&frame, "Inner"));
        assert_eq!(h.app.selected, selection);
        assert_eq!(h.app.doc.model.edit_context, Some(inner));
        h.key(Key::Escape);
        assert_eq!(h.app.doc.model.edit_context, Some(outer));
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&frame, "Model"));
        assert!(h.app.doc.model.edit_context.is_none());
    }
}

#[test]
fn editing_group_children_supports_line_delete_clipboard_and_undo_without_affecting_outside() {
    let mut h = Harness::new();
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    let edge = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let group = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Editable")
        .unwrap();
    let outside = h
        .app
        .doc
        .model
        .add_edge(DVec3::Y * 3., DVec3::new(2., 3., 0.))
        .unwrap();
    double_click_object(&mut h, DVec3::X);
    h.key(Key::L);
    h.click(h.at(DVec3::ZERO));
    h.key(Key::ArrowUp);
    h.frame(
        vec![egui::Event::PointerMoved(h.at(DVec3::Z))],
        egui::Modifiers::NONE,
    );
    h.click(h.at(DVec3::Z));
    assert_eq!(
        h.app.doc.model.object_contents(group).unwrap().edges.len(),
        2
    );
    assert_eq!(h.app.doc.model.parent(outside), None);
    h.key(Key::Escape); // Cancel the unfinished chain first.
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    h.key(Key::Space);
    h.time += 0.4;
    h.click(h.at(DVec3::Z * 0.5));
    assert_eq!(h.app.selected.len(), 1);
    assert!(!h.app.selected.contains(&group));
    h.frame(vec![egui::Event::Copy], egui::Modifiers::NONE);
    h.frame(
        vec![egui::Event::Paste(String::new())],
        egui::Modifiers::SHIFT,
    );
    assert_eq!(
        h.app.doc.model.object_contents(group).unwrap().edges.len(),
        3
    );
    h.key(Key::Delete);
    assert_eq!(
        h.app.doc.model.object_contents(group).unwrap().edges.len(),
        2
    );
    assert!(h.app.doc.model.edges.contains_key(&outside));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    assert_eq!(
        h.app.doc.model.object_contents(group).unwrap().edges.len(),
        3
    );
    h.app.doc.model.validate().unwrap();
}

#[test]
fn double_click_component_allows_push_pull_and_updates_its_other_instance() {
    let mut h = Harness::new();
    let points = [
        DVec3::ZERO,
        DVec3::X * 2.,
        DVec3::new(2., 2., 0.),
        DVec3::Y * 2.,
    ];
    for i in 0..4 {
        h.app
            .doc
            .model
            .add_edge(points[i], points[(i + 1) % 4])
            .unwrap();
    }
    let component = h
        .app
        .doc
        .model
        .make_object(&h.app.doc.model.selectable_entities(), true, "Panel")
        .unwrap();
    let copy = h.app.doc.model.copy_entities(&BTreeSet::from([component]));
    let peer = *h
        .app
        .doc
        .model
        .paste_entities(&copy, DVec3::X * 5.)
        .first()
        .unwrap();
    double_click_object(&mut h, DVec3::new(1., 1., 0.));
    assert_eq!(h.app.doc.model.edit_context, Some(component));
    h.key(Key::P);
    h.click(h.at(DVec3::new(1., 1., 0.)));
    assert!(h.app.modeling.is_some());
    h.frame(
        vec![
            egui::Event::PointerMoved(h.at(DVec3::new(1., 1., 1.))),
            egui::Event::Text("1".into()),
        ],
        egui::Modifiers::NONE,
    );
    h.key(Key::Enter);
    assert_eq!(
        h.app
            .doc
            .model
            .object_contents(component)
            .unwrap()
            .faces
            .len(),
        6
    );
    assert_eq!(
        h.app.doc.model.object_contents(peer).unwrap().faces.len(),
        6
    );
    assert!(
        h.app
            .selected
            .iter()
            .all(|id| h.app.doc.model.parent(*id) == Some(component))
    );
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edit_context, Some(component));
    assert_eq!(
        h.app
            .doc
            .model
            .object_contents(component)
            .unwrap()
            .faces
            .len(),
        1
    );
    assert_eq!(
        h.app.doc.model.object_contents(peer).unwrap().faces.len(),
        1
    );
    h.app.doc.model.validate().unwrap();
}

#[test]
fn locked_objects_cannot_be_opened_and_single_click_outside_closes_the_current_level() {
    let mut h = Harness::new();
    let edge = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let group = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Locked")
        .unwrap();
    h.app.doc.model.locked.insert(group);
    double_click_object(&mut h, DVec3::X);
    assert!(h.app.doc.model.edit_context.is_none());
    h.app.doc.model.locked.clear();
    double_click_object(&mut h, DVec3::X);
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    h.time += 0.4;
    h.click(h.at(DVec3::Y * 4.));
    assert!(h.app.doc.model.edit_context.is_none());
}

#[test]
fn outside_click_leaves_one_nested_level_without_selecting_outside_geometry() {
    for component in [false, true] {
        let mut h = Harness::new();
        let edge = h
            .app
            .doc
            .model
            .add_edge(DVec3::ZERO, DVec3::X * 2.)
            .unwrap();
        let inner = h
            .app
            .doc
            .model
            .make_object(&BTreeSet::from([edge]), component, "Inner")
            .unwrap();
        let outer = h
            .app
            .doc
            .model
            .make_object(&BTreeSet::from([inner]), false, "Outer")
            .unwrap();
        let inner = *h.app.doc.model.objects[&outer]
            .entities
            .iter()
            .next()
            .unwrap();
        // Keep the outside edge clear of the floating selection toolbar, which
        // appears beside the selected inner edge.
        let outside_point = -DVec3::Y * 4. + DVec3::X;
        h.app
            .doc
            .model
            .add_edge(-DVec3::Y * 4., -DVec3::Y * 4. + DVec3::X * 2.)
            .unwrap();
        double_click_object(&mut h, DVec3::X);
        double_click_object(&mut h, DVec3::X);
        assert_eq!(h.app.doc.model.edit_path(), vec![outer, inner]);
        h.time += 0.4;
        h.click(h.at(DVec3::X));
        assert_eq!(h.app.doc.model.edit_context, Some(inner));
        assert!(!h.app.selected.is_empty());
        h.time += 0.4;
        h.click(h.at(outside_point));
        assert_eq!(h.app.doc.model.edit_context, Some(outer));
        assert!(h.app.selected.is_empty());
        h.click(h.at(outside_point));
        assert!(h.app.doc.model.edit_context.is_none());
        assert!(h.app.selected.is_empty());
    }
}

#[test]
fn shift_click_and_box_selection_outside_keep_the_group_open() {
    let mut h = Harness::new();
    let edge = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let group = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Group")
        .unwrap();
    double_click_object(&mut h, DVec3::X);
    let outside = h.at(DVec3::Y * 4.);
    h.pointer(outside, egui::PointerButton::Primary, true, true);
    h.pointer(outside, egui::PointerButton::Primary, false, true);
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    h.pointer(outside, egui::PointerButton::Primary, true, false);
    h.pointer(
        outside + egui::vec2(30., 30.),
        egui::PointerButton::Primary,
        false,
        false,
    );
    assert_eq!(h.app.doc.model.edit_context, Some(group));
}

#[test]
fn tape_measure_snaps_reads_distance_and_restarts_without_editing_geometry() {
    let mut h = Harness::new();
    h.app.create_guides = false;
    let (a, b) = (DVec3::new(0., 0., 2.), DVec3::new(3., 4., 2.));
    h.app.doc.model.add_edge(a, b).unwrap();
    let before = h.app.doc.model.clone();
    h.key(Key::T);
    h.click(h.at(a));
    h.frame(
        vec![egui::Event::PointerMoved(h.at(b))],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.measurement_value().as_deref(), Some("5.000 m"));
    h.click(h.at(b));
    assert!(h.app.measurement.as_ref().unwrap().complete);
    h.frame(
        vec![egui::Event::PointerMoved(h.at(DVec3::X))],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.measurement_value().as_deref(), Some("5.000 m"));
    assert_eq!(h.app.doc.model, before);
    assert!(h.app.doc.history.undo_label().is_none());
    h.click(h.at(a));
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 1);
    h.key(Key::Escape);
    assert!(h.app.measurement.is_none());
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn protractor_uses_three_snapped_points_and_measures_in_three_dimensions() {
    let mut h = Harness::new();
    h.app.create_guides = false;
    let center = DVec3::ZERO;
    let baseline = DVec3::Z * 3.;
    let target = DVec3::new(2., 0., 2.);
    h.app.doc.model.add_edge(center, baseline).unwrap();
    h.app.doc.model.add_edge(center, target).unwrap();
    let before = h.app.doc.model.clone();
    h.key(Key::A);
    h.click(h.at(center));
    h.click(h.at(baseline));
    h.frame(
        vec![egui::Event::PointerMoved(h.at(target))],
        egui::Modifiers::NONE,
    );
    assert_eq!(h.app.measurement_value().as_deref(), Some("45.00°"));
    h.click(h.at(target));
    assert!(h.app.measurement.as_ref().unwrap().complete);
    assert_eq!(h.app.measurement_value().as_deref(), Some("45.00°"));
    assert_eq!(h.app.doc.model.edges, before.edges);
    assert_eq!(h.app.doc.model.faces, before.faces);
    assert_eq!(h.app.doc.model.dimensions.len(), 1);
    assert_eq!(h.app.doc.history.undo_label(), Some("Add angle dimension"));
    h.key(Key::M);
    assert!(h.app.measurement.is_none());
    assert_eq!(h.app.doc.model.dimensions.len(), 1);
}

#[test]
fn dimensions_commit_only_after_placement_and_support_selection_delete_and_undo() {
    let mut h = Harness::new();
    let edge = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 4.)
        .unwrap();
    h.key(Key::I);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X * 4.));
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 2);
    assert!(h.app.doc.model.dimensions.is_empty());
    let placement = h.at(DVec3::new(2., -1.5, 0.));
    h.click(placement);
    assert!(h.app.measurement.is_none());
    assert_eq!(h.app.doc.model.dimensions.len(), 1);
    assert_eq!(h.app.doc.model.edges.len(), 1);
    assert_eq!(h.app.doc.history.undo_label(), Some("Add dimension"));
    let id = *h.app.doc.model.dimensions.keys().next().unwrap();
    let dimension = &h.app.doc.model.dimensions[&id];
    assert!((dimension.length(&h.app.doc.model) - 4.).abs() < 1e-7);
    assert!(dimension.offset.length() > 0.1);
    let [_, _, a, b] = dimension.layout(&h.app.doc.model);
    h.key(Key::Space);
    h.click(h.at((a + b) * 0.5));
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    h.key(Key::Delete);
    assert!(h.app.doc.model.dimensions.is_empty());
    assert!(h.app.doc.model.edges.contains_key(&edge));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.dimensions.len(), 1);
    h.app
        .doc
        .model
        .scale_selection(&BTreeSet::from([edge]), DVec3::ZERO, 2.)
        .unwrap();
    assert!((h.app.doc.model.dimensions[&id].length(&h.app.doc.model) - 8.).abs() < 1e-7);
}

#[test]
fn measurement_cancellation_and_middle_navigation_preserve_pending_points_and_context() {
    let mut h = Harness::new();
    let edge = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 4.)
        .unwrap();
    let group = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Measured group")
        .unwrap();
    assert!(h.app.doc.model.enter_object(group));
    h.key(Key::I);
    h.click(h.at(DVec3::ZERO));
    let start = h.app.measurement.as_ref().unwrap().points.clone();
    let from = h.app.viewport.center();
    let to = from + egui::vec2(20., 15.);
    h.pointer(from, egui::PointerButton::Middle, true, false);
    h.frame(vec![egui::Event::PointerMoved(to)], egui::Modifiers::NONE);
    h.pointer(to, egui::PointerButton::Middle, false, false);
    assert_eq!(h.app.measurement.as_ref().unwrap().points, start);
    assert_eq!(h.app.tool, Tool::Dimensions);
    h.key(Key::Escape);
    assert!(h.app.measurement.is_none());
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    assert!(h.app.doc.model.dimensions.is_empty());
}

/// Repeatable CPU workload; run explicitly to compare interaction costs.
#[test]
#[ignore]
fn pointer_workload_benchmark() {
    use std::time::Instant;
    for count in [10, 100] {
        let mut h = Harness::new();
        for i in 0..count {
            let x = (i % 10) as f64 * 1.2 - 6.;
            let y = (i / 10) as f64 * 1.2 - 6.;
            let points = [
                DVec3::new(x, y, 0.),
                DVec3::new(x + 1., y, 0.),
                DVec3::new(x + 1., y + 1., 0.),
                DVec3::new(x, y + 1., 0.),
            ];
            for j in 0..4 {
                h.app
                    .doc
                    .model
                    .add_edge(points[j], points[(j + 1) % 4])
                    .unwrap();
            }
        }
        h.app
            .doc
            .camera
            .fit(h.app.doc.model.bounds(), dv(h.app.viewport.size()));
        h.app.set_tool(Tool::Line);
        let positions: Vec<_> = (0..100)
            .map(|i| {
                let t = i as f32 / 100.;
                h.app.viewport.min + h.app.viewport.size() * egui::vec2(0.1 + t * 0.8, 0.37)
            })
            .collect();
        let start = Instant::now();
        for &pos in &positions {
            h.app.update_pointer(pos);
            std::hint::black_box(h.app.snap);
        }
        let pointer = start.elapsed();
        let start = Instant::now();
        for &pos in &positions {
            std::hint::black_box(
                h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE),
            );
        }
        eprintln!(
            "{count} faces / {} points: pointer {:?}/event, UI {:?}/frame",
            h.app.doc.model.vertices.len(),
            pointer / 100,
            start.elapsed() / 100
        );
    }
}

/// Exercise imported topology without timing its construction or triangulation.
#[test]
#[ignore = "Explicit large-model CPU benchmark; timings depend on hardware"]
fn imported_model_workload_benchmark() {
    use std::time::Instant;
    let mut h = Harness::new();
    h.app.doc.model = crate::picking::tests::triangle_grid(4096);
    h.app.fit(&h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    for tool in [Tool::Select, Tool::Line, Tool::Paint, Tool::Orbit] {
        h.app.set_tool(tool);
        let start = Instant::now();
        for i in 0..20 {
            let point = h.app.viewport.min
                + h.app.viewport.size() * egui::vec2(0.2 + i as f32 * 0.025, 0.47);
            std::hint::black_box(h.frame(
                vec![egui::Event::PointerMoved(point)],
                egui::Modifiers::NONE,
            ));
        }
        eprintln!(
            "4096 imported faces, {tool:?}: {:?}/frame",
            start.elapsed() / 20
        );
    }
}

#[test]
#[ignore = "Explicit axes on/off comparison on a grouped import"]
fn axes_workload_benchmark() {
    use std::time::Instant;
    let mut h = Harness::new();
    let mut json = serde_json::to_value(crate::picking::tests::triangle_grid(4096)).unwrap();
    // Imported assemblies commonly have many groups; avoid constructing them
    // with interactive operations so setup is separate from measured frames.
    for i in 0..512u64 {
        let id = 30000 + i;
        let children: Vec<_> = (i * 8..i * 8 + 8)
            .flat_map(|triangle| (4..=7).map(move |entity| triangle * 7 + entity))
            .collect();
        json["objects"][id.to_string()] = serde_json::json!({
            "id": id, "name": "Tile", "kind": "Group", "entities": children
        });
    }
    json["next_id"] = 30512.into();
    h.app.doc.model = serde_json::from_value(json).unwrap();
    h.app.doc.model.validate().unwrap();
    h.app.set_tool(Tool::Orbit);
    h.app.fit(&h.ctx);
    for axes in [false, true] {
        h.app.doc.display.axes = axes;
        h.frame(vec![], egui::Modifiers::NONE);
        let start = Instant::now();
        for _ in 0..10 {
            std::hint::black_box(h.frame(vec![], egui::Modifiers::NONE));
        }
        eprintln!(
            "4096 faces / 512 groups, axes={axes}: {:?}/frame",
            start.elapsed() / 10
        );
    }
}

#[test]
fn every_tool_survives_interrupted_gestures_resize_and_focus_loss() {
    for populated in [false, true] {
        for tool in Tool::ALL {
            let mut h = Harness::new();
            if populated {
                ui_solid_pair(&mut h);
            }
            h.app.set_tool(tool);
            let a = h.app.viewport.center();
            let b = a + egui::vec2(31., -19.);
            h.pointer(a, egui::PointerButton::Primary, true, false);
            h.frame(vec![egui::Event::PointerMoved(b)], egui::Modifiers::NONE);
            h.frame(
                vec![egui::Event::WindowFocused(false)],
                egui::Modifiers::NONE,
            );
            h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
            h.pointer(b, egui::PointerButton::Primary, false, false);
            h.key(Key::Escape);
            h.frame(
                vec![egui::Event::WindowFocused(true)],
                egui::Modifiers::NONE,
            );
            h.pointer(a, egui::PointerButton::Middle, true, false);
            h.frame(vec![egui::Event::PointerMoved(b)], egui::Modifiers::SHIFT);
            h.pointer(b, egui::PointerButton::Middle, false, false);
            for size in [egui::vec2(800., 600.), egui::vec2(1440., 900.)] {
                h.size = size;
                h.frame(vec![], egui::Modifiers::NONE);
            }
            h.app.set_tool(Tool::Select);
            h.app
                .doc
                .model
                .validate()
                .unwrap_or_else(|error| panic!("{tool:?}, populated={populated}: {error}"));
            assert!(h.app.doc.camera.valid(), "{tool:?}, populated={populated}");
            assert!(h.app.gesture.is_none(), "{tool:?}, populated={populated}");
            let json = serde_json::to_string(&h.app.doc).unwrap();
            Document::from_json(&json).unwrap();
        }
    }
}

#[test]
fn display_styles_and_effects_survive_camera_changes_and_round_trip() {
    let mut h = Harness::new();
    ui_solid_pair(&mut h);
    for style in benchup_core::FaceStyle::ALL {
        for effects in [false, true] {
            let d = &mut h.app.doc.display;
            d.face_style = style;
            d.x_ray = effects;
            d.hidden_geometry = effects;
            d.hidden_objects = effects;
            d.back_edges = effects;
            d.profiles = effects;
            d.depth_cue = effects;
            d.endpoints = effects;
            d.extensions = effects;
            d.color_by_tag = effects;
            d.section_planes = effects;
            d.section_cuts = effects;
            d.shadows = effects;
            d.fog = effects;
            for pitch in [-1.5, 0., 1.5] {
                h.app.doc.camera.pitch = pitch;
                h.frame(vec![], egui::Modifiers::NONE);
                assert!(h.app.doc.camera.valid());
            }
            let restored =
                Document::from_json(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
            assert_eq!(restored.display, h.app.doc.display);
            restored.model.validate().unwrap();
        }
    }
}

/// Measure Move separately from drawing/picking; timings exclude model creation.
#[test]
#[ignore]
fn move_workload_benchmark() {
    use std::time::Instant;
    for count in [10, 100] {
        let mut h = Harness::new();
        for i in 0..count {
            let x = (i % 10) as f64 * 1.2 - 6.;
            let y = (i / 10) as f64 * 1.2 - 6.;
            let points = [
                DVec3::new(x, y, 0.),
                DVec3::new(x + 1., y, 0.),
                DVec3::new(x + 1., y + 1., 0.),
                DVec3::new(x, y + 1., 0.),
            ];
            let mut edges = BTreeSet::new();
            for j in 0..4 {
                edges.insert(
                    h.app
                        .doc
                        .model
                        .add_edge(points[j], points[(j + 1) % 4])
                        .unwrap(),
                );
            }
            h.app.doc.model.make_object(&edges, false, "Tile").unwrap();
        }
        h.app
            .doc
            .camera
            .fit(h.app.doc.model.bounds(), dv(h.app.viewport.size()));
        h.app.set_tool(Tool::Move);
        h.app.selected = h.app.doc.model.objects.keys().take(1).copied().collect();
        h.app.begin_modeling(h.at(DVec3::new(-6., -6., 0.)), &h.ctx);
        assert!(h.app.modeling.is_some());
        h.app.modeling.as_mut().unwrap().direction = DVec3::X;
        let positions: Vec<_> = (0..40)
            .map(|i| {
                h.app.viewport.min + h.app.viewport.size() * egui::vec2(0.15 + i as f32 / 60., 0.37)
            })
            .collect();
        let edit = h.app.modeling.as_ref().unwrap();
        let start = Instant::now();
        for &pos in &positions {
            std::hint::black_box(infer_move_with_snapping(
                &edit.base,
                &h.app.doc.camera,
                dv(h.app.viewport.size()),
                dv(pos - h.app.viewport.min),
                edit.anchor,
                None,
                true,
                true,
            ));
        }
        let inference = start.elapsed() / 40;
        let start = Instant::now();
        for i in 0..40 {
            std::hint::black_box(
                BenchUpApp::modeling_result(Tool::Move, edit, 0.1 + i as f64 * 0.01).unwrap(),
            );
        }
        let transform = start.elapsed() / 40;
        let start = Instant::now();
        for &pos in &positions {
            h.app.update_modeling(pos);
        }
        eprintln!("Prepared Move update: {:?}/event", start.elapsed() / 40);
        let start = Instant::now();
        for &pos in &positions {
            std::hint::black_box(
                h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE),
            );
        }
        eprintln!(
            "Move {count} objects / {} points: uncached inference {inference:?}, validated transform {transform:?}, UI {:?}/frame",
            h.app.doc.model.vertices.len(),
            start.elapsed() / 40
        );
    }
}

fn begin_move_copy(h: &mut Harness, mac: bool) -> Model {
    h.ctx.set_os(if mac {
        egui::os::OperatingSystem::Mac
    } else {
        egui::os::OperatingSystem::Windows
    });
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    h.app.selected = BTreeSet::from([edge]);
    let before = h.app.doc.model.clone();
    h.key(Key::M);
    let start = h.at(DVec3::ZERO);
    h.click(start);
    h.key(Key::ArrowRight);
    let end = h.at(DVec3::X * 6.);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    let modifier = if mac {
        egui::Modifiers::ALT
    } else {
        egui::Modifiers::CTRL
    };
    h.frame(vec![], modifier);
    assert!(h.app.move_copy);
    assert!(h.app.modeling.as_ref().unwrap().copy);
    h.frame(vec![], egui::Modifiers::NONE);
    assert!(
        h.app.move_copy,
        "releasing the modifier must keep Copy enabled"
    );
    before
}

fn assert_copy_positions(h: &Harness, expected: &[f64]) {
    let mut positions: Vec<_> = h
        .app
        .doc
        .model
        .edges
        .values()
        .map(|e| h.app.doc.model.vertices[&e.a].position.x)
        .collect();
    positions.sort_by(f64::total_cmp);
    assert_eq!(positions.len(), expected.len());
    for (actual, expected) in positions.into_iter().zip(expected) {
        assert!((actual - expected).abs() < 1e-5, "{actual} != {expected}");
    }
    h.app.doc.model.validate().unwrap();
}

#[test]
fn move_copy_of_objects_previews_the_committed_result_and_follows_the_toggle() {
    let mut h = Harness::new();
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    let part = h.app.doc.model.make_object(&BTreeSet::from([edge]), true, "Part").unwrap();
    h.app.selected = BTreeSet::from([part]);
    let before = h.app.doc.model.clone();
    h.key(Key::M);
    let start = h.at(DVec3::ZERO);
    h.click(start);
    h.key(Key::ArrowRight);
    h.frame(vec![], egui::Modifiers::CTRL);
    for x in [2., 6., 4.] {
        let end = h.at(DVec3::X * x);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        let edit = h.app.modeling.as_ref().unwrap();
        assert!(edit.copy && edit.copy_preview.as_ref().unwrap().is_some());
        let committed = BenchUpApp::modeling_result(Tool::Move, edit, edit.value).unwrap();
        assert_eq!(edit.preview.as_ref().unwrap(), &committed);
        assert_eq!(committed.objects.len(), 2);
    }
    // Back to a plain move: the copy disappears from the preview.
    h.frame(vec![], egui::Modifiers::CTRL);
    let edit = h.app.modeling.as_ref().unwrap();
    assert!(!edit.copy);
    assert_eq!(edit.preview.as_ref().unwrap().objects.len(), 1);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn move_copy_modifier_toggles_live_preview_on_windows_and_mac() {
    for mac in [false, true] {
        let mut h = Harness::new();
        let before = begin_move_copy(&mut h, mac);
        let modifier = if mac {
            egui::Modifiers::ALT
        } else {
            egui::Modifiers::CTRL
        };
        let preview = h.app.modeling.as_ref().unwrap().preview.as_ref().unwrap();
        assert_eq!(preview.edges.len(), 2);
        assert_eq!(h.app.doc.model, before);
        h.frame(vec![], modifier);
        assert!(!h.app.move_copy);
        assert_eq!(
            h.app
                .modeling
                .as_ref()
                .unwrap()
                .preview
                .as_ref()
                .unwrap()
                .edges
                .len(),
            1
        );
        h.frame(vec![], modifier);
        assert!(
            !h.app.move_copy,
            "holding the modifier must not toggle repeatedly"
        );
        h.frame(vec![], egui::Modifiers::NONE);
        h.frame(vec![], modifier);
        h.frame(vec![], egui::Modifiers::NONE);
        modeling_number(&mut h, "6");
        assert_copy_positions(&h, &[0., 6.]);
        assert_eq!(
            h.app.doc.model.edges[before.edges.keys().next().unwrap()],
            *before.edges.values().next().unwrap()
        );
        assert_eq!(h.app.selected.len(), 1);
        assert!(h.app.selected.iter().all(|id| !before.contains_entity(id)));
        assert_eq!(h.app.doc.history.undo_label(), Some("Move copy"));
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, before);
        h.app.undo(&h.ctx, true);
        assert_copy_positions(&h, &[0., 6.]);
    }
}

#[test]
fn move_copy_arrays_divide_repeat_revise_and_undo_as_one_operation() {
    let mut h = Harness::new();
    let before = begin_move_copy(&mut h, false);
    let end = h.at(DVec3::X * 6.);
    h.click(end);
    assert_copy_positions(&h, &[0., 6.]);
    for (input, positions) in [
        ("/3", vec![0., 2., 4., 6.]),
        ("/2", vec![0., 3., 6.]),
        ("3x", vec![0., 6., 12., 18.]),
        ("x2", vec![0., 6., 12.]),
        ("3/", vec![0., 2., 4., 6.]),
        ("2*", vec![0., 6., 12.]),
        ("*3", vec![0., 6., 12., 18.]),
        ("/1", vec![0., 6.]),
    ] {
        modeling_number(&mut h, input);
        assert_copy_positions(&h, &positions);
        assert!(h.app.length_input.is_empty());
    }
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    assert_eq!(h.app.doc.history.undo_label(), None);
    h.app.undo(&h.ctx, true);
    assert_copy_positions(&h, &[0., 6.]);
    assert!(h.app.last_move_copy.is_none());
}

#[test]
fn move_copy_invalid_arrays_are_atomic_and_escape_keeps_placed_copies() {
    let mut h = Harness::new();
    begin_move_copy(&mut h, false);
    modeling_number(&mut h, "6");
    let placed = h.app.doc.model.clone();
    for input in ["/0", "/-2", "/2.5", "/1001", "/", "2x3", "1e3x", "6"] {
        h.app.length_input.clear();
        modeling_number(&mut h, input);
        assert_eq!(h.app.doc.model, placed, "invalid input {input}");
        assert!(h.app.last_move_copy.is_some());
    }
    h.key(Key::Escape);
    assert_eq!(h.app.doc.model, placed);
    assert!(h.app.last_move_copy.is_none());
    assert!(!h.app.move_copy);
    assert!(h.app.length_input.is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edges.len(), 1);
}

#[test]
fn move_copy_cancel_tool_switch_and_other_edits_clear_array_state() {
    let mut h = Harness::new();
    let before = begin_move_copy(&mut h, false);
    h.key(Key::Escape);
    assert_eq!(h.app.doc.model, before);
    assert!(h.app.modeling.is_none());
    assert!(!h.app.move_copy);
    assert_eq!(h.app.doc.history.undo_label(), None);

    let start = h.at(DVec3::ZERO);
    h.click(start);
    h.key(Key::ArrowRight);
    let end = h.at(DVec3::X * 6.);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::CTRL);
    h.frame(vec![], egui::Modifiers::NONE);
    modeling_number(&mut h, "6");
    assert!(h.app.last_move_copy.is_some());
    h.key(Key::Delete);
    assert!(h.app.last_move_copy.is_none());
    assert_eq!(h.app.doc.model.edges.len(), 1);
    h.key(Key::Space);
    assert!(!h.app.move_copy);
}

#[test]
fn move_copy_uses_option_on_mac_and_preserves_clipboard_shortcuts() {
    let mut h = Harness::new();
    h.ctx.set_os(egui::os::OperatingSystem::Mac);
    h.key(Key::M);
    for modifier in [egui::Modifiers::CTRL, egui::Modifiers::MAC_CMD] {
        h.frame(vec![], modifier);
        assert!(!h.app.move_copy);
        h.frame(vec![], egui::Modifiers::NONE);
    }
    h.ctx.set_os(egui::os::OperatingSystem::Windows);
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    h.app.selected.insert(edge);
    h.frame(vec![egui::Event::Copy], egui::Modifiers::CTRL);
    assert!(!h.app.move_copy);
    assert!(h.app.clipboard.is_some());
}

#[test]
fn move_copy_arrays_preserve_nested_objects_colors_and_component_links() {
    for component in [false, true] {
        let mut h = Harness::new();
        let face = modeling_rectangle(&mut h);
        h.app.doc.model.face_colors.insert(face, [12, 34, 56]);
        let inner = h
            .app
            .doc
            .model
            .make_object(&h.app.doc.model.selectable_entities(), false, "Inner")
            .unwrap();
        let outer = h
            .app
            .doc
            .model
            .make_object(&BTreeSet::from([inner]), component, "Outer")
            .unwrap();
        let before = h.app.doc.model.clone();
        let kind = before.objects[&outer].kind.clone();
        h.app.selected = BTreeSet::from([outer]);
        h.key(Key::M);
        h.frame(vec![], egui::Modifiers::CTRL);
        h.frame(vec![], egui::Modifiers::NONE);
        let anchor = h.at(DVec3::ZERO);
        h.click(anchor);
        h.key(Key::ArrowUp);
        let end = h.at(DVec3::Z * 6.);
        h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
        modeling_number(&mut h, "6");
        modeling_number(&mut h, "/3");
        assert_eq!(h.app.doc.model.root_entities().len(), 4);
        assert_eq!(h.app.doc.model.objects.len(), 8);
        assert_eq!(h.app.doc.model.faces.len(), 4);
        assert!(
            h.app
                .doc
                .model
                .face_colors
                .values()
                .all(|color| *color == [12, 34, 56])
        );
        assert_eq!(h.app.doc.model.face_colors.len(), 4);
        let mut heights = Vec::new();
        for root in h.app.doc.model.root_entities() {
            assert_eq!(h.app.doc.model.objects[&root].kind, kind);
            let children = &h.app.doc.model.objects[&root].entities;
            assert_eq!(children.len(), 1);
            assert!(
                h.app
                    .doc
                    .model
                    .objects
                    .contains_key(children.first().unwrap())
            );
            heights.push(
                h.app
                    .doc
                    .model
                    .selection_center(&BTreeSet::from([root]))
                    .unwrap()
                    .z,
            );
        }
        heights.sort_by(f64::total_cmp);
        assert_eq!(heights, vec![0., 2., 4., 6.]);
        h.app.doc.model.validate().unwrap();
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, before);
    }
}

#[test]
fn move_copy_arrays_inside_component_stay_in_context_and_update_peers() {
    let mut h = Harness::new();
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    let component = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), true, "Assembly")
        .unwrap();
    let source = h.app.doc.model.copy_entities(&BTreeSet::from([component]));
    let peer = *h
        .app
        .doc
        .model
        .paste_entities(&source, DVec3::Y * 4.)
        .first()
        .unwrap();
    assert!(h.app.doc.model.enter_object(component));
    h.app.selected = h.app.doc.model.selectable_entities();
    let before = h.app.doc.model.clone();
    h.key(Key::M);
    let anchor = h.at(DVec3::ZERO);
    h.click(anchor);
    h.key(Key::ArrowRight);
    let end = h.at(DVec3::X * 6.);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::CTRL);
    h.frame(vec![], egui::Modifiers::NONE);
    modeling_number(&mut h, "6");
    modeling_number(&mut h, "/3");
    assert_eq!(h.app.doc.model.edit_context, Some(component));
    assert_eq!(h.app.doc.model.objects[&component].entities.len(), 4);
    assert_eq!(h.app.doc.model.objects[&peer].entities.len(), 4);
    assert!(
        h.app
            .selected
            .iter()
            .all(|id| h.app.doc.model.parent(*id) == Some(component))
    );
    assert_eq!(h.app.doc.model.root_entities().len(), 2);
    h.app.doc.model.validate().unwrap();
    h.key(Key::Escape);
    assert_eq!(h.app.doc.model.edit_context, Some(component));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn move_copy_array_can_be_entered_in_the_measurements_field() {
    let mut h = Harness::new();
    h.app.doc.display.dimension_input_overlay = false;
    begin_move_copy(&mut h, false);
    modeling_number(&mut h, "6");
    // The Measurements field lives in the top toolbar and shows the array hint.
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "/3 or 3x"));
    assert!(
        h.ctx.egui_wants_keyboard_input(),
        "click should focus the Measurements field"
    );
    modeling_number(&mut h, "/3");
    assert_copy_positions(&h, &[0., 2., 4., 6.]);
    assert!(h.app.length_input.is_empty());
}

#[test]
fn floating_dimension_boxes_replace_the_measurements_field() {
    let mut h = Harness::new();
    assert!(h.app.doc.display.dimension_input_overlay);
    begin_move_copy(&mut h, false);
    modeling_number(&mut h, "6");
    let output = h.frame(vec![], egui::Modifiers::NONE);
    fn shows(shape: &egui::Shape, label: &str) -> bool {
        match shape {
            egui::Shape::Text(text) => text.galley.job.text == label,
            egui::Shape::Vec(shapes) => shapes.iter().any(|shape| shows(shape, label)),
            _ => false,
        }
    }
    assert!(
        !output.shapes.iter().any(|shape| shows(&shape.shape, "/3 or 3x")),
        "the field is hidden"
    );
    assert!(!h.ctx.egui_wants_keyboard_input());
    // Typing still reaches the dimension without the field.
    modeling_number(&mut h, "/3");
    assert_copy_positions(&h, &[0., 2., 4., 6.]);
}

fn ui_solid_box(model: &mut Model, min: DVec3, max: DVec3) -> u64 {
    let mut body = Model::default();
    let corners = [
        min,
        DVec3::new(max.x, min.y, min.z),
        DVec3::new(max.x, max.y, min.z),
        DVec3::new(min.x, max.y, min.z),
    ];
    for i in 0..4 {
        body.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
    }
    let face = *body.faces.keys().next().unwrap();
    let normal = benchup_core::faces::plane(&body, &body.faces[&face].vertices)
        .unwrap()
        .normal;
    body.push_pull(face, (max.z - min.z) / normal.z).unwrap();
    let entities = model.paste_entities(&body, DVec3::ZERO);
    model.make_object(&entities, false, "Solid box").unwrap()
}

fn properties_output(h: &mut Harness) -> egui::FullOutput {
    h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
        h.app.entity_info_contents(ui);
    })
}

#[test]
fn fit_commands_frame_geometry_above_the_tools_toolbar() {
    let mut h = Harness::new();
    let lo = DVec3::new(-2., -1., 0.);
    let hi = DVec3::new(2., 1., 9.);
    let object = ui_solid_box(&mut h.app.doc.model, lo, hi);
    h.app.selected.insert(object);
    let center = (lo + hi) * 0.5;
    for viewport_size in [
        egui::vec2(1400., 250.),
        egui::vec2(420., 220.),
        egui::vec2(480., 90.),
    ] {
        let viewport = Rect::from_min_size(egui::pos2(25., 60.), viewport_size);
        h.app.viewport = viewport;
        let mut usable = viewport;
        if let Some(rail) = h.app.tool_rail_rect(viewport) {
            usable.max.y = rail.top();
        }
        for projection in [
            benchup_core::Projection::Perspective,
            benchup_core::Projection::Parallel,
        ] {
            h.app.doc.camera.projection = projection;
            for fit_selection in [false, true] {
                if fit_selection {
                    h.app.fit_selection(&h.ctx);
                } else {
                    h.app.fit(&h.ctx);
                }
                let view = h.app.doc.camera.view(dv(viewport_size));
                let project = |point| viewport.min + pv(view.project(point).unwrap());
                assert!(project(center).distance(usable.center()) < 0.001);
                for [x, y, z] in [
                    [lo.x, lo.y, lo.z],
                    [lo.x, lo.y, hi.z],
                    [lo.x, hi.y, lo.z],
                    [lo.x, hi.y, hi.z],
                    [hi.x, lo.y, lo.z],
                    [hi.x, lo.y, hi.z],
                    [hi.x, hi.y, lo.z],
                    [hi.x, hi.y, hi.z],
                ] {
                    assert!(usable.contains(project(DVec3::new(x, y, z))));
                }
            }
        }
    }
}

fn properties_outline(model: &mut Model, points: &[DVec3]) -> u64 {
    let before: BTreeSet<_> = model.faces.keys().copied().collect();
    for i in 0..points.len() {
        match model.add_edge(points[i], points[(i + 1) % points.len()]) {
            Ok(_) | Err("That edge already exists") => {}
            Err(error) => panic!("Could not create properties fixture: {error}"),
        }
    }
    *model.faces.keys().find(|id| !before.contains(id)).unwrap()
}

#[test]
fn properties_display_part_dimensions_at_the_configured_precision() {
    let mut h = Harness::new();
    h.app.doc.display.face_style = benchup_core::FaceStyle::Shaded;
    let id = ui_solid_box(
        &mut h.app.doc.model,
        DVec3::ZERO,
        DVec3::new(1.234, 0.28, 0.019),
    );
    h.app.doc.display.units.length = benchup_core::LengthUnit::Meters;
    h.app.doc.display.units.precision.length = Some(3);
    h.app.selected = BTreeSet::from([id]);

    let output = properties_output(&mut h);
    for value in ["1.234", "0.280", "0.019"] {
        text_position(&output, value);
    }
    assert!(find_text_position(&output, "Solid box").is_none());
    assert!(find_text_position(&output, "Duplicate").is_none());
    assert!(find_text_position(&output, "Hide").is_none());
    text_position(&output, "Surface area");

    h.app.doc.display.units.precision.length = Some(4);
    let output = properties_output(&mut h);
    for value in ["1.2340", "0.2800", "0.0190"] {
        text_position(&output, value);
    }

    let output = h.frame(vec![], egui::Modifiers::NONE);
    let hide = text_position(&output, "Hide");
    assert!(hide.y > h.size.y - 70.);
    assert!(text_position(&output, "Duplicate").x < hide.x);

    sidebar::set_section_open(&h.ctx, "entity_info", false);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let name = text_position(&output, "Solid box");
    let category = text_position(&output, "Boards");
    assert!(name.y < category.y);
    assert!(category.y < text_position(&output, &tr!("sidebar.properties").to_uppercase()).y);
    assert!(category.y < text_position(&output, "PARTS").y);
    assert_eq!(text_position(&output, "Hide"), hide);

    h.click(text_position(&output, "Duplicate"));
    assert_eq!(h.app.tool, Tool::Move);
    let copy = *h.app.selected.first().unwrap();
    assert_ne!(copy, id);
    assert!(h.app.doc.model.objects.contains_key(&copy));
    assert_eq!(
        h.app.modeling.as_ref().unwrap().entities,
        BTreeSet::from([copy]),
    );
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let identical_parts = text_position(&output, "2 identical parts");
    assert!(identical_parts.y < text_position(&output, &tr!("sidebar.properties").to_uppercase()).y);
    h.click(hide);
    assert!(h.app.doc.model.hidden.contains(&copy));
    assert_eq!(h.app.selected, BTreeSet::from([copy]));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.selected_part_id(), Some(copy));
    h.click(text_position(&output, "Unhide"));
    assert!(!h.app.doc.model.is_hidden(copy));
    assert_eq!(h.app.selected, BTreeSet::from([copy]));
}

#[test]
fn inspector_hide_retains_selection_until_deselected_and_restores_it_per_section() {
    // Run the recovery round trip with its own autosave token and edit base.
    const CHILD: &str = "BENCHUP_INSPECTOR_HIDE_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let directory = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app::tests::inspector_hide_retains_selection_until_deselected_and_restores_it_per_section"])
            .env(CHILD, "1")
            .env("BENCHUP_DATA_DIR", directory.path())
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
        return;
    }
    let mut h = Harness::new();
    let first = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::splat(0.2));
    let second = ui_solid_box(&mut h.app.doc.model, DVec3::X, DVec3::X + DVec3::splat(0.2));
    h.app.doc.model.objects.get_mut(&first).unwrap().name = "First part".into();
    h.app.doc.model.objects.get_mut(&second).unwrap().name = "Second part".into();
    h.app.selected.insert(first);
    storage::save(&h.app.doc).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Hide"));
    assert!(h.app.doc.model.is_hidden(first));
    assert!(h.app.doc.model.selectable_entities().contains(&second));
    assert!(!h.app.doc.model.selectable_entities().contains(&first));
    assert_eq!(h.app.selected, BTreeSet::from([first]));

    for (expected, show_unhide) in [(BTreeSet::from([first, second]), false), (BTreeSet::from([first]), true)] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let second_row = text_position(&output, "Second part");
        for pressed in [true, false] {
            h.pointer_with_modifiers(second_row, egui::PointerButton::Primary, pressed, egui::Modifiers::CTRL);
        }
        assert_eq!(h.app.selected, expected);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(find_text_position(&output, "Unhide").is_some(), show_unhide);
    }

    h.app.switch_main_section(MainSection::CutList, &h.ctx);
    assert!(h.app.selected.is_empty());
    h.app.selected.insert(second);
    h.app.persist_inspector_changes(&h.ctx, None, false);
    let saved = storage::load().unwrap().unwrap();
    let mut restored = BenchUpApp::with_document(saved, None, true);
    restored.restore_initial_section_selection();
    assert_eq!(restored.selected, BTreeSet::from([first]));
    assert!(restored.doc.model.is_hidden(first));
    restored.switch_main_section(MainSection::CutList, &h.ctx);
    assert_eq!(restored.selected, BTreeSet::from([second]));

    h.app.switch_main_section(MainSection::Design, &h.ctx);
    assert_eq!(h.app.selected, BTreeSet::from([first]));
    h.frame(vec![], egui::Modifiers::NONE);
    let empty = h.app.viewport.min + egui::vec2(55., 155.);
    h.click(empty);
    assert!(h.app.selected.is_empty());
    assert!(h.app.doc.model.is_hidden(first));
    let mut restored = BenchUpApp::with_document(storage::load().unwrap().unwrap(), None, true);
    restored.restore_initial_section_selection();
    assert!(restored.selected.is_empty());
    assert!(restored.doc.model.is_hidden(first));
}

#[test]
fn inspector_hide_does_not_restore_objects_hidden_by_other_actions() {
    let ctx = egui::Context::default();
    let mut doc = Document::default();
    let part = ui_solid_box(&mut doc.model, DVec3::ZERO, DVec3::splat(0.2));
    let tag = doc.model.add_tag("Visibility test").unwrap();
    doc.model.entity_tags.insert(part, tag);
    let mut app = BenchUpApp::with_document(doc, None, true);
    app.selected.insert(part);
    app.context_action(&ctx, ContextAction::HideFromInspector);
    app.switch_main_section(MainSection::Shaping, &ctx);
    let before = app.doc.model.clone();
    app.doc.model.tags.get_mut(&tag).unwrap().visible = false;
    app.finish_context_state_edit("Hide tag", before, &ctx);
    app.switch_main_section(MainSection::Design, &ctx);
    assert!(app.selected.is_empty());

    let before = app.doc.model.clone();
    app.doc.model.tags.get_mut(&tag).unwrap().visible = true;
    app.finish_context_state_edit("Show tag", before, &ctx);
    app.selected.insert(part);
    app.context_action(&ctx, ContextAction::Unhide);
    app.context_action(&ctx, ContextAction::Hide);
    assert!(app.selected.is_empty());
    // Parts can select an already-hidden object for Unhide. That selection
    // must be discarded on restoration without an inspector Hide action.
    app.selected.insert(part);
    app.switch_main_section(MainSection::Shaping, &ctx);
    app.switch_main_section(MainSection::Design, &ctx);
    assert!(app.selected.is_empty());
}

#[test]
fn estimates_ignore_a_saved_parts_selection() {
    let mut h = Harness::new();
    let part = crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.selected.insert(part);
    h.app.doc.section_selections
        .entry(MainSection::Estimate.selection_key().into())
        .or_default()
        .selected
        .insert(part);
    h.app.switch_main_section(MainSection::Estimate, &h.ctx);
    assert_eq!(h.app.main_section, MainSection::Estimate);
    assert!(h.app.selected.is_empty());
    h.app.switch_main_section(MainSection::Design, &h.ctx);
    assert!(h.app.selected.contains(&part));
}

#[test]
fn parts_grouping_owns_pointer_input_in_each_parts_header() {
    for stage in [MainSection::Design, MainSection::CutList] {
        let mut h = Harness::new();
        crate::test_ui::add_part(&mut h.app.doc.model);
        h.app.switch_main_section(stage, &h.ctx);
        h.ctx.enable_accesskit();
        let first = h.frame(vec![], egui::Modifiers::NONE);
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let has_add = [&first, &frame].iter().any(|output| {
            output.platform_output.accesskit_update.as_ref().is_some_and(|update| {
                update.nodes.iter().any(|(_, node)| node.label() == Some(tr!("outliner.place_component")))
            })
        });
        assert_eq!(has_add, stage == MainSection::Design, "{stage:?}");
        let label = text_position(&frame, tr!("design.shape"));
        let button = frame.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(r) if r.rect.contains(label) && r.rect.width() > 50.
                && (r.rect.height() - 30.).abs() <= 1. => Some(r.rect),
            _ => None,
        }).unwrap_or_else(|| panic!("Missing grouping button in {stage:?}"));
        let title = text_position(&frame, "PARTS");
        assert!((button.center().y - title.y).abs() <= 2.);
        let inside = button.shrink(1.);
        let chevron = button.right_center() - egui::vec2(15., 0.);
        for point in [
            inside.left_top(), inside.center_top(), inside.right_top(),
            inside.left_center(), label, chevron, inside.right_center(),
            inside.left_bottom(), inside.center_bottom(), inside.right_bottom(),
        ] {
            let hovered = h.frame(vec![egui::Event::PointerMoved(point)], egui::Modifiers::NONE);
            assert_eq!(hovered.platform_output.cursor_icon, egui::CursorIcon::Default, "{stage:?} at {point:?}");
            h.click(point);
            let open = h.frame(vec![], egui::Modifiers::NONE);
            text_position(&open, tr!("sidebar.tags"));
            h.key(Key::Escape);
            h.frame(vec![], egui::Modifiers::NONE);
        }
        h.pointer(label, egui::PointerButton::Primary, true, false);
        let to = label + egui::vec2(0., 45.);
        h.frame(vec![egui::Event::PointerMoved(to)], egui::Modifiers::NONE);
        assert!(!h.app.inspector_layout.is_dragging() && !h.app.cut_list_sidebar.is_dragging());
        h.pointer(to, egui::PointerButton::Primary, false, false);
        h.key(Key::Escape);
        let hovered = h.frame(vec![egui::Event::PointerMoved(title)], egui::Modifiers::NONE);
        assert_eq!(hovered.platform_output.cursor_icon, egui::CursorIcon::Grab);
        if stage == MainSection::Design {
            h.click(title);
            assert_eq!(sidebar::remembered_section_open(&h.ctx, "outliner"), Some(false));
        }
    }
}

#[test]
fn joinery_scroll_keeps_header_scope_and_actions_stationary_at_both_ends() {
    use benchup_core::connections::{Connection, ConnectionOperation};
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let rail = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let leg = ui_solid_box(model, DVec3::X * 0.25, DVec3::new(0.55, 0.1, 0.04));
    model.objects.get_mut(&rail).unwrap().name = "Rail".into();
    model.objects.get_mut(&leg).unwrap().name = "Leg".into();
    let id = model.add_connection(Connection {
        members: [rail, leg], entry_face: None,
        operation: ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    h.app.changed(&h.ctx);
    assert!(h.app.open_saved_joint(id, &h.ctx));
    h.app.view_transition = None;
    let heading = tr!("joinery.apply_to").to_uppercase();
    let first_board = format!("{}\u{a0}\u{a0}●", tr!("core.joinery.first_board"));
    let second_board = format!("{}\u{a0}\u{a0}●", tr!("core.joinery.second_board"));
    let positions = |frame: &egui::FullOutput| {
        ["RAIL → LEG", &heading, tr!("joinery.only_this"),
            tr!("common.apply"), tr!("joinery.revert"), &first_board, &second_board,
            tr!("common.delete")].map(|label| {
            frame.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.pos.x > 1140. && t.galley.job.text == label => {
                    let bounds = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(shape.clip_rect.expand(1.).contains_rect(bounds), "{label} {bounds:?} {:?}", shape.clip_rect);
                    Some(bounds.center())
                }
                _ => None,
            }).unwrap_or_else(|| panic!("Missing fixed control {label}"))
        })
    };
    for height in [900., 480., 360.] {
        h.size.y = height;
        for _ in 0..4 { h.frame(vec![], egui::Modifiers::NONE); }
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let fixed = positions(&frame);
        assert!(fixed[3].y > height - 65. && fixed[3].y < height);
        let wheel = |h: &mut Harness, dy| h.frame(vec![
            egui::Event::PointerMoved(egui::pos2(1290., fixed[6].y + 34.)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point, phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown, delta: egui::vec2(0., dy),
                modifiers: egui::Modifiers::NONE,
            },
        ], egui::Modifiers::NONE);
        let mut offsets = Vec::new();
        for dy in [-3., -1500., -6., 4., 1500., 4.] {
            let mut frame = wheel(&mut h, dy);
            for _ in 0..24 {
                assert_eq!(positions(&frame), fixed, "height {height}, wheel {dy}");
                frame = h.frame(vec![], egui::Modifiers::NONE);
            }
            h.app.persist_inspector_changes(&h.ctx, None, false);
            let saved = serde_json::to_value(&h.app.inspector_preferences).unwrap();
            let offset = saved["scroll_positions"]["joinery_stage/editor/fields"][1].as_f64().unwrap_or(0.);
            offsets.push(offset);
        }
        assert!(offsets[0] > 0. && offsets[1] > offsets[0] && offsets[2] == offsets[1]
            && offsets[3] < offsets[2] && offsets[5] == 0., "height {height}: {offsets:?}");
    }
}

#[test]
fn hovering_a_design_part_uses_the_solid_viewport_highlight() {
    let mut h = Harness::with_outliner();
    let model = &mut h.app.doc.model;
    let part = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    model.objects.get_mut(&part).unwrap().name = "Rail".into();
    h.app.changed(&h.ctx);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let row = text_position(&frame, "Rail");

    h.frame(vec![egui::Event::PointerMoved(row)], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert_eq!(scene.outliner_hover, BTreeSet::from([part]));
    assert!(scene.solid_sidebar_hover);
    assert!(h.app.selected.is_empty());

    h.frame(vec![egui::Event::PointerMoved(egui::pos2(5., 5.))], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert!(scene.outliner_hover.is_empty());
    assert!(!scene.solid_sidebar_hover);
}

#[test]
fn hovering_joinery_board_fields_uses_the_solid_viewport_highlight() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let size = DVec3::new(0.3, 0.1, 0.04);
    let rail = ui_solid_box(model, DVec3::ZERO, size);
    let leg = ui_solid_box(model, DVec3::X * 0.25, DVec3::X * 0.25 + size);
    model.objects.get_mut(&rail).unwrap().name = "Rail".into();
    model.objects.get_mut(&leg).unwrap().name = "Leg".into();
    h.app.changed(&h.ctx);
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    h.app.selected = BTreeSet::from([rail]);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let first = text_position(&frame, &tr!("joinery.named_board", name = "Rail", id = rail));
    let second = text_position(&frame, tr!("joinery.choose_board"));

    let check_hover = |h: &mut Harness, pos, id| {
        h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
        let scene = h.app.scene_cache.key.as_ref().unwrap();
        assert_eq!(scene.outliner_hover, BTreeSet::from([id]));
        assert!(scene.solid_sidebar_hover);
        assert_eq!(h.app.selected, BTreeSet::from([rail]));
    };
    check_hover(&mut h, first, rail);
    h.click(second);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    let option = menu_text_position(&menu, &tr!("joinery.named_board", name = "Leg", id = leg));
    check_hover(&mut h, option, leg);

    h.frame(vec![egui::Event::PointerMoved(egui::pos2(5., 5.))], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert!(scene.outliner_hover.is_empty());
    assert!(!scene.solid_sidebar_hover);
}

#[test]
fn the_outliner_part_menu_deletes_only_the_named_joint() {
    let mut h = Harness::with_outliner();
    let model = &mut h.app.doc.model;
    let rail = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.6, 0.1, 0.04));
    let left = ui_solid_box(model, DVec3::new(-0.25, 0., 0.), DVec3::new(0.05, 0.1, 0.04));
    let right = ui_solid_box(model, DVec3::new(0.55, 0., 0.), DVec3::new(0.85, 0.1, 0.04));
    for (id, name) in [(rail, "Rail"), (left, "Left leg"), (right, "Right leg")] {
        model.objects.get_mut(&id).unwrap().name = name.into();
    }
    let [first, second] = [[left, rail], [right, rail]].map(|members| {
        model.add_connection(Connection {
            members, entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap()
    });
    h.app.changed(&h.ctx);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let menu = open_context_menu(&mut h, text_position(&frame, "Rail"));
    let label = format!("{} · {}", tr!("joinery.delete_joint"),
        tr!("joinery.named_board", name = "Left leg", id = left));
    h.click(menu_text_position(&menu, &label));
    assert!(!h.app.doc.model.connections.contains_key(&first));
    assert!(h.app.doc.model.connections.contains_key(&second));
    assert_eq!(h.app.doc.model.objects.len(), 3);
    assert!(h.app.selected.is_empty());
}

#[test]
fn joinery_viewport_context_menu_keeps_the_pair_and_only_offers_joinery_actions() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let a = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let b = ui_solid_box(model, DVec3::new(0.25, 0., 0.), DVec3::new(0.55, 0.1, 0.04));
    let id = model.add_connection(Connection {
        members: [a, b], entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    h.app.changed(&h.ctx);
    assert!(h.app.open_saved_joint(id, &h.ctx));
    h.app.view_transition = None;
    h.app.doc.display.x_ray = false;
    h.frame(vec![], egui::Modifiers::NONE);
    let target = h.app.viewport.center();
    let menu = open_context_menu(&mut h, target);
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    assert!(find_text_position(&menu, tr!("context_menu.rename")).is_none());
    assert!(find_text_position(&menu, tr!("context_menu.duplicate")).is_none());
    menu_text_position(&menu, tr!("joinery.explode"));
    menu_text_position(&menu, tr!("joinery.delete_joint"));
    h.click(menu_text_position(&menu, tr!("joinery.see_inside")));
    assert!(h.app.doc.display.x_ray);
    assert!(h.app.doc.model.connections.contains_key(&id));
}

#[test]
fn the_joinery_list_menu_deletes_a_joint_without_opening_it() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let a = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let b = ui_solid_box(model, DVec3::new(0.25, 0., 0.), DVec3::new(0.55, 0.1, 0.04));
    model.objects.get_mut(&a).unwrap().name = "Rail".into();
    model.objects.get_mut(&b).unwrap().name = "Leg".into();
    let id = model.add_connection(Connection {
        members: [a, b], entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
    }).unwrap();
    h.app.changed(&h.ctx);
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let row = text_position(&frame, "Rail → Leg");
    h.frame(vec![egui::Event::PointerMoved(row)], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert_eq!(scene.outliner_hover, BTreeSet::from([a, b]));
    assert!(scene.solid_sidebar_hover);
    assert!(h.app.selected.is_empty());
    assert!(h.app.joinery_edit_members().is_none());
    h.frame(vec![egui::Event::PointerMoved(egui::pos2(5., 5.))], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert!(scene.outliner_hover.is_empty());
    assert!(!scene.solid_sidebar_hover);
    let menu = open_context_menu(&mut h, row);
    h.click(menu_text_position(&menu, tr!("joinery.delete_joint")));
    assert!(!h.app.doc.model.connections.contains_key(&id));
    assert_eq!(h.app.doc.model.objects.len(), 2);
    assert!(h.app.selected.is_empty());
}

#[test]
fn joinery_location_highlights_saved_joints_and_flush_contacts_while_editing() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let pairs = [0., 1., 2.].map(|offset| {
        let origin = DVec3::X * offset;
        let rail = ui_solid_box(model, origin, origin + DVec3::new(0.3, 0.1, 0.04));
        let leg_start = if offset == 2. { 0.3 } else { 0.25 };
        let leg = ui_solid_box(
            model,
            origin + DVec3::X * leg_start,
            origin + DVec3::new(0.36, 0.1, 0.4),
        );
        model.objects.get_mut(&rail).unwrap().name = format!("Rail {offset}");
        model.objects.get_mut(&leg).unwrap().name = format!("Leg {offset}");
        [rail, leg]
    });
    let [active, _] = [pairs[0], pairs[1]].map(|members| {
        model.add_connection(Connection {
            members,
            entry_face: None,
            operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap()
    });
    h.app.changed(&h.ctx);
    assert!(h.app.open_saved_joint(active, &h.ctx));
    sidebar::set_section_open(&h.ctx, "joinery_stage/contacts", true);
    h.frame(vec![], egui::Modifiers::NONE);
    let baseline = h.frame(vec![], egui::Modifiers::NONE);
    let green = Palette::for_painter(&h.ctx.debug_painter()).green;
    let inset_highlight_count = |output: &egui::FullOutput| {
        output.shapes.iter().find_map(|shape| {
            let egui::Shape::Mesh(mesh) = &shape.shape else { return None; };
            crate::theme::JOINERY_PART_COLORS.iter()
                .all(|&color| mesh.vertices.iter().any(|v| v.color == color))
                .then(|| mesh.vertices.iter().filter(|v| v.color == green).count())
        }).expect("Location mesh with the active joint's colors")
    };
    let active_marker = |output: &egui::FullOutput| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle) if circle.radius == 5. && circle.stroke.color == ACCENT => {
                Some(circle.center)
            }
            _ => None,
        }).expect("Location marker for the active joint")
    };
    let marker = active_marker(&baseline);
    assert_eq!(inset_highlight_count(&baseline), 0);
    let [rail, leg] = pairs[2];
    let contact = format!("{} → {}",
        tr!("joinery.named_board", name = "Rail 2", id = rail),
        tr!("joinery.named_board", name = "Leg 2", id = leg),
    );
    for row in ["Rail 1 → Leg 1", contact.as_str()] {
        let hovered = h.frame(
            vec![egui::Event::PointerMoved(text_position(&baseline, row))],
            egui::Modifiers::NONE,
        );
        assert_eq!(inset_highlight_count(&hovered), 8);
        assert_eq!(active_marker(&hovered), marker);
        assert_eq!(h.app.joinery_edit_members(), Some(pairs[0]));
    }
    h.frame(vec![egui::Event::PointerMoved(egui::pos2(5., 5.))], egui::Modifiers::NONE);
    let cleared = h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    assert_eq!(inset_highlight_count(&cleared), 0);
    assert_eq!(active_marker(&cleared), marker);
}

#[test]
fn saved_joint_can_be_deleted_from_the_sidebar_footer_with_or_without_overlap() {
    for separated in [false, true] {
        let mut h = Harness::new();
        h.size.y = 480.;
        let model = &mut h.app.doc.model;
        let a = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
        let b = ui_solid_box(model, DVec3::new(0.25, 0., 0.), DVec3::new(0.55, 0.1, 0.04));
        let id = model.add_connection(Connection {
            members: [a, b], entry_face: None,
            operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap();
        if separated {
            model.move_selection(&BTreeSet::from([b]), DVec3::Y).unwrap();
        }
        let original = model.clone();
        h.app.changed(&h.ctx);
        assert!(h.app.open_saved_joint(id, &h.ctx));
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let delete = text_position(&output, tr!("common.delete"));
        assert!(delete.y > h.size.y - 90. && delete.y < h.size.y, "{delete:?}");
        let apply = find_text_position(&output, tr!("common.apply"));
        assert_eq!(apply.is_none(), separated);
        if let Some(apply) = apply {
            assert!(delete.x < apply.x);
        }
        h.click(delete);
        assert!(!h.app.doc.model.connections.contains_key(&id));
        assert!(h.app.selected.is_empty());
        assert!(h.app.joinery_edit_members().is_none());
        assert_eq!(h.app.doc.model.vertices, original.vertices);
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model.connections, original.connections);
    }
}

#[test]
fn joinery_actions_require_two_editable_overlapping_boards_and_follow_deselection() {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let size = DVec3::new(0.3, 0.1, 0.04);
    let a = ui_solid_box(model, DVec3::ZERO, size);
    let b = ui_solid_box(model, DVec3::X * 0.25, DVec3::X * 0.25 + size);
    let c = ui_solid_box(model, DVec3::Y, DVec3::Y + size);
    h.app.changed(&h.ctx);
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    h.app.joinery.apply_matching = true;
    let check = |h: &mut Harness, selected: &[u64], ready: bool| {
        h.app.selected = selected.iter().copied().collect();
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let prompt = find_text_position(&output, tr!("joinery.select_connected_parts"));
        assert_eq!(prompt.is_some(), selected.is_empty());
        if let Some(prompt) = prompt {
            let first = format!("{}\u{a0}\u{a0}●", tr!("core.joinery.first_board"));
            assert!(prompt.y < text_position(&output, &first).y);
            // The separate Joints list can still show its own empty-state hint.
            let hint = tr!("joinery.select_exactly_two_boards_and_reopen_wood_joinery");
            assert!(find_text_position(&output, hint).is_none_or(|p| p.x < h.app.viewport.left()));
        }
        for label in [&*tr!("joinery.apply_to").to_uppercase(), tr!("joinery.only_this"),
            tr!("common.apply"), tr!("joinery.revert"), tr!("joinery.no_identical")] {
            assert_eq!(find_text_position(&output, label).is_some(), ready, "{selected:?} {label}");
        }
        assert!(find_text_position(&output, tr!("joinery.create_joinery")).is_none());
        if ready {
            let button = text_position(&output, tr!("common.apply"));
            assert!(button.y > h.size.y - 80. && button.y < h.size.y, "{button:?}");
        }
        assert!(h.app.joinery.apply_matching, "no peers must not reset the saved preference");
        output
    };
    for selection in [vec![], vec![a], vec![a,c], vec![a,b,c]] {
        check(&mut h, &selection, false);
    }
    check(&mut h, &[a,b], true);
    let initial = h.app.joinery.settings.clone();
    h.app.joinery.settings.clearance = 0.0006;
    let output = check(&mut h, &[a,b], true);
    h.click(text_position(&output, tr!("joinery.revert")));
    assert_eq!(h.app.joinery.settings, initial);
    assert!(h.app.doc.model.connections.is_empty());
    let output = check(&mut h, &[a,b], true);
    h.click(text_position(&output, tr!("common.apply")));
    assert!(h.app.doc.model.has_joinery_between([a,b]));
    check(&mut h, &[a,b], true);
    check(&mut h, &[], false);
    h.app.doc.model.locked.insert(b);
    h.app.changed(&h.ctx);
    check(&mut h, &[a,b], false);
}

#[test]
fn joinery_editor_switches_to_guidance_without_resizing_the_sidebar() {
    let mut h = Harness::new();
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    let layout = h.app.joinery_sidebar.saved();
    let widths = [h.app.left_inspector_width, h.app.inspector_width];
    let editor = &tr!("joinery.wood_joinery").to_uppercase();
    let first_board = format!("{}\u{a0}\u{a0}●", tr!("core.joinery.first_board"));
    let title = tr!("joinery.no_parts_to_join");
    let hint = tr!("joinery.add_touching_parts");
    let check = |h: &mut Harness, has_geometry: bool| {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(find_text_position(&output, editor).is_some(), has_geometry);
        assert_eq!(find_text_position(&output, &first_board).is_some(), has_geometry);
        if has_geometry {
            assert!(find_text_position(&output, title).is_none());
            assert!(find_text_position(&output, hint).is_none());
        } else {
            let title = text_position(&output, title);
            let hint = text_position(&output, hint);
            assert!(title.x > h.app.viewport.right() && hint.x > h.app.viewport.right());
            assert!(title.y < hint.y);
        }
        text_position(&output, &tr!("sidebar.joints").to_uppercase());
        text_position(&output, &tr!("joinery.contacts").to_uppercase());
        let right = h.size.x - h.app.viewport.right();
        assert!((right - widths[1]).abs() <= 1., "right inset {right}");
        assert_eq!(h.app.joinery_sidebar.saved(), layout);
        assert_eq!([h.app.left_inspector_width, h.app.inspector_width], widths);
    };
    check(&mut h, false);
    h.key(Key::Tab);
    let hidden = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&hidden, title).is_none());
    assert!((h.size.x - h.app.viewport.right()).abs() <= 1.);
    h.key(Key::Tab);
    check(&mut h, false);
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app.changed(&h.ctx);
    assert!(h.app.selected.is_empty());
    check(&mut h, true);
    h.app.joinery.search = "nothing matches".into();
    check(&mut h, true);
    h.app.selected = BTreeSet::from([edge]);
    h.app.erase_selected(&h.ctx);
    check(&mut h, false);
    h.app.undo(&h.ctx, false);
    check(&mut h, true);
    h.app.undo(&h.ctx, true);
    check(&mut h, false);
    h.app.joinery.search.clear();
    let part = crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.changed(&h.ctx);
    check(&mut h, true);
    h.app.selected = BTreeSet::from([part]);
    h.app.erase_selected(&h.ctx);
    check(&mut h, false);
}

#[test]
fn stage_empty_lists_show_project_guidance_without_draw_or_import_buttons() {
    for stage in [MainSection::Design, MainSection::Joinery, MainSection::Shaping] {
        let mut h = Harness::with_outliner();
        h.app.switch_main_section(stage, &h.ctx);
        h.frame(vec![], egui::Modifiers::NONE);
        let empty = h.frame(vec![], egui::Modifiers::NONE);
        text_position(&empty, tr!("outliner.no_objects_or_geometry_yet"));
        text_position(&empty, tr!("outliner.draw_geometry_or_import_a_model_to_see"));
        assert!(find_text_position(&empty, "Draw geometry").is_none());
        assert!(find_text_position(&empty, "Import model").is_none());
    }
}

#[test]
fn stage_empty_lists_show_guidance_without_selection_buttons() {
    for stage in [MainSection::Joinery, MainSection::Shaping] {
        let mut h = Harness::new();
        ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::splat(0.1));
        h.app.switch_main_section(stage, &h.ctx);
        h.frame(vec![], egui::Modifiers::NONE);
        let stock = h.frame(vec![], egui::Modifiers::NONE);
        assert!(find_text_position(&stock, tr!("outliner.no_objects_or_geometry_yet")).is_none());
        let (action, no_match) = if stage == MainSection::Joinery {
            (tr!("sidebar.choose_boards"), tr!("outliner.no_matching_objects"))
        } else {
            (tr!("sidebar.choose_edge"), tr!("shaping.no_matches"))
        };
        assert!(find_text_position(&stock, action).is_none());
        if stage == MainSection::Joinery {
            text_position(&stock, tr!("sidebar.no_joints"));
            h.app.joinery.search = "xyz".into();
        } else {
            text_position(&stock, tr!("shaping.no_routes"));
            h.app.shaping_filter = "xyz".into();
        }
        let filtered = h.frame(vec![], egui::Modifiers::NONE);
        text_position(&filtered, no_match);
        assert!(find_text_position(&filtered, action).is_none());
    }
}

#[test]
fn shaping_sharp_edges_footer_keeps_its_header_and_search_fixed() {
    let mut h = Harness::new();
    h.size.y = 640.;
    ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::splat(0.1));
    let edge = *h.app.doc.model.edges.keys().next().unwrap();
    h.app.switch_main_section(MainSection::Shaping, &h.ctx);

    let title = &tr!("shaping.sharp_edges").to_uppercase();
    let collapsed = h.frame(vec![], egui::Modifiers::NONE);
    let button = text_position(&collapsed, title);
    assert!(button.y > h.size.y * 0.8);
    h.click(button);
    h.frame(vec![], egui::Modifiers::NONE);
    let open = h.frame(vec![], egui::Modifiers::NONE);
    let header = text_position(&open, title);
    let search = egui::Id::unique(shaping_stage::SHARP_EDGES_SEARCH_ID);
    let field = h.ctx.read_response(search).unwrap().rect;
    assert!(header.y > h.size.y * 0.5 && header.y < button.y);
    assert!(field.top() > header.y);
    text_position(&open, tr!("shaping.no_routes"));

    let row = text_position(&open, &tr!("router.edge", id = edge));
    h.frame(vec![egui::Event::PointerMoved(row)], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert_eq!(scene.outliner_hover, BTreeSet::from([edge]));
    assert!(scene.solid_sidebar_hover);
    assert!(h.app.selected.is_empty());

    h.frame(vec![
        egui::Event::PointerMoved(field.center_bottom() + egui::vec2(0., 20.)),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            delta: egui::vec2(0., -500.),
            modifiers: egui::Modifiers::NONE,
        },
    ], egui::Modifiers::NONE);
    let scrolled = h.frame(vec![], egui::Modifiers::NONE);
    h.app.persist_inspector_changes(&h.ctx, None, false);
    let saved = serde_json::to_value(&h.app.inspector_preferences).unwrap();
    assert!(saved["scroll_positions"]["shaping_stage/sharp_edges/footer_rows"][1]
        .as_f64().unwrap() > 0.);
    assert_eq!(text_position(&scrolled, title), header);
    assert_eq!(h.ctx.read_response(search).unwrap().rect, field);

    h.app.sharp_edges_filter = "nothing matches".into();
    h.frame(vec![], egui::Modifiers::NONE);
    let filtered = h.frame(vec![], egui::Modifiers::NONE);
    assert!(text_position(&filtered, tr!("shaping.no_matches")).y > field.bottom());
    text_position(&filtered, tr!("shaping.no_routes"));
}

#[test]
fn joinery_contacts_footer_fits_the_empty_message_and_recovers_contacts() {
    let mut h = Harness::new();
    h.size.y = 640.;
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    sidebar::set_section_open(&h.ctx, "joinery_stage/contacts", true);
    // The empty project has only the left sidebar alongside the 300 pt viewport.
    let narrow = 460.;
    for width in [1440., narrow, 1440.] {
        h.size.x = width;
        for _ in 0..4 {
            h.frame(vec![], egui::Modifiers::NONE);
        }
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let (clip, label) = frame.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == tr!("joinery.no_contacts") => {
                Some((shape.clip_rect, text))
            }
            _ => None,
        }).unwrap();
        let bounds = label.galley.rect.translate(label.pos.to_vec2());
        assert!(clip.expand(1.).contains_rect(bounds), "{clip:?} clips {bounds:?}");
        assert_eq!(label.galley.rows.len() > 1, width == narrow);
        let bottom_margin = h.size.y - bounds.bottom();
        let left_margin = bounds.left(); // The left sidebar starts at x = 0.
        assert!((bottom_margin - left_margin).abs() <= 1.,
            "bottom margin {bottom_margin}, left margin {left_margin}");
        let after_wheel = h.frame(vec![
            egui::Event::PointerMoved(bounds.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                delta: egui::vec2(-80., -80.),
                modifiers: egui::Modifiers::NONE,
            },
        ], egui::Modifiers::NONE);
        assert_eq!(text_position(&after_wheel, tr!("joinery.no_contacts")), bounds.center());
        h.app.persist_inspector_changes(&h.ctx, None, false);
        let saved = serde_json::to_value(&h.app.inspector_preferences).unwrap();
        assert!(saved["scroll_positions"].get("joinery_stage/contacts/footer_rows").is_none());
    }

    let model = &mut h.app.doc.model;
    let rail = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let leg = ui_solid_box(model, DVec3::X * 0.25, DVec3::new(0.55, 0.1, 0.04));
    h.app.changed(&h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    let restored = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.cached_contact_count(), Some(1));
    assert!(find_text_position(&restored, tr!("joinery.no_contacts")).is_none());
    let names = [rail, leg].map(|id| {
        let name = &h.app.doc.model.objects[&id].name;
        if name.trim().is_empty() { tr!("outliner.entity_number", id = id) }
        else { tr!("joinery.named_board", name = name, id = id) }
    });
    h.click(text_position(&restored, &names.join(" → ")));
    assert_eq!(h.app.joinery_edit_members(), Some([rail, leg]));
}

#[test]
fn joinery_contacts_footer_keeps_room_for_joints_and_opens_filtered_pair() {
    let mut h = Harness::new();
    h.size.y = 640.;
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    let mut pairs = Vec::new();
    for index in 0..12 {
        let model = &mut h.app.doc.model;
        let x = DVec3::X * f64::from(index);
        let rail = ui_solid_box(model, x, x + DVec3::new(0.3, 0.1, 0.04));
        let leg = ui_solid_box(model, x + DVec3::X * 0.25, x + DVec3::new(0.55, 0.1, 0.04));
        model.objects.get_mut(&rail).unwrap().name = format!("Rail {index}");
        model.objects.get_mut(&leg).unwrap().name = format!("Leg {index}");
        pairs.push([rail, leg]);
    }
    let title = &tr!("joinery.contacts").to_uppercase();
    let collapsed = h.frame(vec![], egui::Modifiers::NONE);
    let button = text_position(&collapsed, title);
    assert!(button.y > h.size.y * 0.8);
    h.click(button);
    h.frame(vec![], egui::Modifiers::NONE);
    let open = h.frame(vec![], egui::Modifiers::NONE);
    let header = text_position(&open, title);
    assert!(header.y > h.size.y * 0.5 && header.y < button.y);
    assert!(text_position(&open, &tr!("sidebar.joints").to_uppercase()).y < header.y);
    assert_eq!(h.app.cached_contact_count(), Some(pairs.len()));
    let search = egui::Id::unique("joinery_stage/contacts/search");
    let field = h.ctx.read_response(search).unwrap().rect;
    let pointer = field.center_bottom() + egui::vec2(0., 20.);
    h.frame(vec![
        egui::Event::PointerMoved(pointer),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            delta: egui::vec2(0., -500.),
            modifiers: egui::Modifiers::NONE,
        },
    ], egui::Modifiers::NONE);
    let scrolled = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(text_position(&scrolled, title), header);
    assert_eq!(h.ctx.read_response(search).unwrap().rect, field);
    h.app.joinery.contacts_search = "Rail 11".into();
    h.frame(vec![], egui::Modifiers::NONE);
    let filtered = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(text_position(&filtered, title), header);
    let label = |i: usize| {
        let [rail, leg] = pairs[i];
        format!("Rail {i} (#{rail}) → Leg {i} (#{leg})")
    };
    assert!(find_text_position(&filtered, &label(0)).is_none());
    let row = text_position(&filtered, &label(11));
    assert!(row.y > header.y && row.y < h.size.y);
    h.frame(vec![egui::Event::PointerMoved(row)], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert_eq!(scene.outliner_hover, BTreeSet::from(pairs[11]));
    assert!(scene.solid_sidebar_hover);
    assert!(h.app.selected.is_empty());
    assert!(h.app.joinery_edit_members().is_none());
    h.frame(vec![egui::Event::PointerMoved(egui::pos2(5., 5.))], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    assert!(h.app.scene_cache.key.as_ref().unwrap().outliner_hover.is_empty());
    h.click(row);
    assert_eq!(h.app.selected, pairs[11].into_iter().collect());
    assert_eq!(h.app.joinery_edit_members(), Some(pairs[11]));
    assert!(!h.app.project.modified);
}

#[test]
fn joints_section_opens_the_selected_parts_saved_joint() {
    use benchup_core::{
        connections::{Connection, ConnectionOperation},
        joinery::JointSettings,
    };

    let mut h = Harness::new();
    h.size.y = 1400.;
    h.app.doc.display.face_style = benchup_core::FaceStyle::Shaded;
    sidebar::set_section_open(&h.ctx, "joints", true);
    let model = &mut h.app.doc.model;
    let top = ui_solid_box(model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04));
    let leg = ui_solid_box(model, DVec3::X * 0.25, DVec3::new(0.55, 0.1, 0.04));
    model.objects.get_mut(&leg).unwrap().name = "Leg".into();
    let joint = model
        .add_connection(Connection {
            members: [top, leg],
            entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()),
        })
        .unwrap();
    let before = model.clone();
    let pair = BTreeSet::from([top, leg]);
    h.app.selected = pair.clone();
    assert_eq!(h.app.selected_joint_ids(), vec![joint]);
    h.app.selected.clear();
    assert!(h.app.selected_joint_ids().is_empty());
    h.app.selected.insert(top);

    let output = h.frame(vec![], egui::Modifiers::NONE);
    let row = text_position(&output, "Mortise and tenon\nWith Leg");
    assert!(text_position(&output, &tr!("sidebar.joints").to_uppercase()).y < row.y);

    h.frame(vec![egui::Event::PointerMoved(row)], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert_eq!(scene.outliner_hover, pair);
    assert!(scene.solid_sidebar_hover);
    assert_eq!(h.app.selected, BTreeSet::from([top]));
    assert_eq!(h.app.main_section, MainSection::Design);

    h.frame(vec![egui::Event::PointerMoved(egui::pos2(5., 5.))], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerGone], egui::Modifiers::NONE);
    let scene = h.app.scene_cache.key.as_ref().unwrap();
    assert!(scene.outliner_hover.is_empty());
    assert!(!scene.solid_sidebar_hover);

    h.click(row);
    assert_eq!(h.app.selected, pair);
    assert_eq!(h.app.main_section, MainSection::Joinery);
    assert_eq!(h.app.joinery_edit_members(), Some([top, leg]));
    assert_eq!(h.app.tool, Tool::Orbit);
    h.app.switch_main_section(MainSection::Design, &h.ctx);
    assert_eq!(h.app.selected, BTreeSet::from([top]));
    assert_eq!(h.app.doc.model, before);
    assert!(!h.app.project.modified);
}

#[test]
fn properties_show_edge_lengths_totals_units_and_geometry_changes() {
    let mut h = Harness::new();
    let edge = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::new(3., 0., 4.))
        .unwrap();
    h.app.selected = BTreeSet::from([edge]);
    let output = properties_output(&mut h);
    text_position(&output, "Length");
    text_position(&output, "5.000 m");

    let other = h
        .app
        .doc
        .model
        .add_edge(DVec3::splat(10.), DVec3::new(10., 12., 10.))
        .unwrap();
    h.app.selected.insert(other);
    h.app.doc.display.units.length = benchup_core::LengthUnit::Millimeters;
    h.app.doc.display.units.precision.length = Some(1);
    let output = properties_output(&mut h);
    text_position(&output, "Total edge length");
    text_position(&output, "7000.0 mm");

    let end = h.app.doc.model.edges[&edge].b;
    h.app.doc.model.vertices.get_mut(&end).unwrap().position = DVec3::new(0., 0., 10.);
    h.app.selected = BTreeSet::from([edge]);
    text_position(&properties_output(&mut h), "10000.0 mm");
}

#[test]
fn properties_include_holes_in_the_perimeter_without_side_lists() {
    let mut h = Harness::new();
    // A tilted square ensures lengths are measured in 3D, not projected onto XY.
    let face = properties_outline(
        &mut h.app.doc.model,
        &[
            DVec3::ZERO,
            DVec3::new(3., 0., 4.),
            DVec3::new(3., 5., 4.),
            DVec3::new(0., 5., 0.),
        ],
    );
    properties_outline(
        &mut h.app.doc.model,
        &[
            DVec3::new(0.6, 1., 0.8),
            DVec3::new(1.2, 1., 1.6),
            DVec3::new(1.2, 2., 1.6),
            DVec3::new(0.6, 2., 0.8),
        ],
    );
    assert_eq!(h.app.doc.model.faces[&face].holes.len(), 1);
    h.app.selected = BTreeSet::from([face]);
    h.app.doc.display.units.precision.length = Some(2);
    let output = properties_output(&mut h);
    text_position(&output, "Perimeter");
    text_position(&output, "24.00 m");
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape, egui::Shape::Text(text) if text.galley.job.text.contains("side lengths")
            || text.galley.job.text == "Side lengths"
    )));
    text_position(&output, "Surface area");
}

#[test]
fn properties_keep_face_perimeters_separate_from_selected_edge_lengths() {
    let mut h = Harness::new();
    let first = properties_outline(
        &mut h.app.doc.model,
        &[DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.), DVec3::Y],
    );
    let second = properties_outline(
        &mut h.app.doc.model,
        &[
            DVec3::X,
            DVec3::new(2., 0., 0.),
            DVec3::new(2., 1., 0.),
            DVec3::new(1., 1., 0.),
        ],
    );
    let edge = *h.app.doc.model.edges.keys().next().unwrap();
    h.app.selected = BTreeSet::from([first, second, edge]);
    let output = properties_output(&mut h);
    text_position(&output, "Length");
    text_position(&output, "1.000 m");
    text_position(&output, "Total perimeter");
    text_position(&output, "8.000 m");
}

#[test]
fn selected_object_volume_is_reused_across_inspector_redraws_and_selection_changes() {
    let mut h = Harness::new();
    let a = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::splat(2.));
    let b = ui_solid_box(&mut h.app.doc.model, DVec3::splat(4.), DVec3::splat(5.));
    h.app.tool = Tool::Union;
    h.app.solid_first = Some(a);
    for id in [a, a, b, b, a] {
        h.app.selected = BTreeSet::from([id]);
        let _ = h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
            h.app.entity_info_contents(ui);
        });
    }
    // Both inspector paths share the result, even when selecting another body.
    assert_eq!(h.app.solid_volume_cache.computations, 2);
    h.app.doc.camera.distance *= 2.;
    h.app.doc.display.units.precision.length = Some(1);
    let _ = h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
        h.app.entity_info_contents(ui);
    });
    assert_eq!(h.app.solid_volume_cache.computations, 2);
}

#[test]
fn volume_cache_tracks_direct_geometry_edits_undo_context_and_replacement_models() {
    let mut model = Model::default();
    let id = ui_solid_box(&mut model, DVec3::ZERO, DVec3::splat(2.));
    let original = model.clone();
    let mut cache = solid_tools::VolumeCache::default();
    assert!((cache.volume(&model, id).unwrap() - 8.).abs() < 1e-6);
    for vertex in model.vertices.values_mut() {
        vertex.position.x *= 2.;
    }
    assert!((cache.volume(&model, id).unwrap() - 16.).abs() < 1e-6);
    model = original;
    assert!((cache.volume(&model, id).unwrap() - 8.).abs() < 1e-6);
    model.enter_object(id);
    let error = cache.volume(&model, id);
    assert!(error.is_err());
    assert_eq!(cache.volume(&model, id), error);
    assert_eq!(cache.computations, 4);

    // Opening another project may reuse the same entity IDs.
    let mut replacement = Model::default();
    let replacement_id = ui_solid_box(&mut replacement, DVec3::ZERO, DVec3::splat(3.));
    assert_eq!(replacement_id, id);
    assert!((cache.volume(&replacement, id).unwrap() - 27.).abs() < 1e-6);
    replacement.faces.clear();
    let error = cache.volume(&replacement, id);
    assert!(error.is_err());
    assert_eq!(cache.volume(&replacement, id), error);
    assert_eq!(cache.computations, 6);
}

#[test]
fn axis_lengths_only_measure_solids_in_mixed_and_nested_selections() {
    let mut model = Model::default();
    let size = DVec3::new(1., 2., 3.);
    let solid = ui_solid_box(&mut model, DVec3::ZERO, size);
    let dimension = model
        .add_dimension(DVec3::ZERO, DVec3::X, DVec3::Y * 100.)
        .unwrap();
    let text = model
        .add_text(DVec3::ZERO, DVec3::splat(200.), "Note")
        .unwrap();
    let wire = model
        .add_edge(DVec3::splat(300.), DVec3::splat(301.))
        .unwrap();
    let open = ui_solid_box(&mut model, DVec3::splat(20.), DVec3::splat(25.));
    let missing_face = *model
        .expand_entities(&BTreeSet::from([open]))
        .iter()
        .find(|id| model.faces.contains_key(id))
        .unwrap();
    model.faces.remove(&missing_face);
    model
        .objects
        .get_mut(&open)
        .unwrap()
        .entities
        .remove(&missing_face);
    let mut cache = solid_tools::VolumeCache::default();
    for selected in [
        BTreeSet::from([solid]),
        BTreeSet::from([solid, dimension, text, wire, open]),
    ] {
        assert_eq!(cache.solid_selection_size(&model, &selected), Some(size));
    }
    for id in [dimension, text, wire, open, missing_face] {
        assert_eq!(
            cache.solid_selection_size(&model, &BTreeSet::from([id])),
            None
        );
    }
    let contents = model.objects[&solid].entities.clone();
    let loose = model.copy_entities(&contents);
    let assembly = model
        .make_object(
            &BTreeSet::from([solid, dimension, text, wire, open]),
            false,
            "Mixed assembly",
        )
        .unwrap();
    assert_eq!(
        cache.solid_selection_size(&model, &BTreeSet::from([assembly])),
        Some(size)
    );
    // A fully selected ungrouped body still qualifies; an isolated face does not.
    assert_eq!(
        cache.solid_selection_size(&loose, &loose.root_entities()),
        Some(size)
    );
    let face = *loose.faces.keys().next().unwrap();
    assert_eq!(
        cache.solid_selection_size(&loose, &BTreeSet::from([face])),
        None
    );
}

#[test]
fn solid_axis_lengths_refresh_after_geometry_edits_and_model_restoration() {
    let mut model = Model::default();
    let solid = ui_solid_box(&mut model, DVec3::ZERO, DVec3::new(1., 2., 3.));
    let selected = BTreeSet::from([solid]);
    let original = model.clone();
    let mut cache = solid_tools::VolumeCache::default();
    for _ in 0..2 {
        assert_eq!(
            cache.solid_selection_size(&model, &selected),
            Some(DVec3::new(1., 2., 3.))
        );
    }
    for vertex in model.vertices.values_mut() {
        vertex.position.z *= 2.;
    }
    assert_eq!(
        cache.solid_selection_size(&model, &selected),
        Some(DVec3::new(1., 2., 6.))
    );
    assert_eq!(
        cache.solid_selection_size(&original, &selected),
        Some(DVec3::new(1., 2., 3.))
    );
}

fn ui_solid_pair(h: &mut Harness) -> (u64, u64) {
    let a = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::splat(2.));
    let b = ui_solid_box(
        &mut h.app.doc.model,
        DVec3::new(1., 0., 0.),
        DVec3::new(3., 2., 2.),
    );
    (a, b)
}
#[test]
fn solid_flyout_contains_all_six_tools_and_union_applies_to_selection_with_undo() {
    let mut h = Harness::new();
    let (a, b) = ui_solid_pair(&mut h);
    h.app.selected = BTreeSet::from([a, b]);
    let before = h.app.doc.model.clone();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(text_position(&output, "Advanced"))], egui::Modifiers::NONE);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.model, before, "hovering must not apply the remembered operation");
    for label in ["Flip", "Combine", "Union", "Intersect", "Trim", "Split"] {
        assert_menu_icon(&menu, label);
    }
    h.click(menu_text_position(&menu, "Union"));
    assert_eq!(h.app.tool, Tool::Union);
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "Choosing an operation should close its flyout"
    );
    assert_eq!(h.app.solid_tool, Tool::Union);
    assert_eq!(h.app.doc.model.objects.len(), 1);
    assert_eq!(h.app.doc.history.undo_label(), Some("Union"));
    let result = *h.app.selected.first().unwrap();
    assert!((h.app.doc.model.solid_volume(result).unwrap() - 12.).abs() < 1e-6);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(text_position(&output, "Advanced"))], egui::Modifiers::NONE);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&menu, "Combine"));
    assert_eq!(h.app.solid_tool, Tool::OuterShell);
}

#[test]
fn clicking_a_solid_tool_group_applies_the_remembered_operation_to_selection() {
    let mut h = Harness::new();
    let (a, b) = ui_solid_pair(&mut h);
    h.app.set_tool(Tool::Intersect);
    h.app.set_tool(Tool::Select);
    h.app.selected = BTreeSet::from([a, b]);
    let before = h.app.doc.model.clone();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Advanced"));
    assert_eq!(h.app.tool, Tool::Intersect);
    assert_eq!(h.app.doc.history.undo_label(), Some("Intersect"));
    assert_eq!(h.app.doc.model.objects.len(), 1);
    let result = *h.app.selected.first().unwrap();
    assert!((h.app.doc.model.solid_volume(result).unwrap() - 4.).abs() < 1e-6);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn trim_picks_cutter_then_target_and_cancel_never_edits_geometry() {
    let mut h = Harness::new();
    let (a, b) = ui_solid_pair(&mut h);
    let before = h.app.doc.model.clone();
    h.app.start_solid_tool(Tool::Trim, &h.ctx);
    let cutter = h.at(DVec3::new(0.5, 0., 1.));
    h.click(cutter);
    assert_eq!(h.app.solid_first, Some(a));
    assert_eq!(h.app.doc.model, before);
    h.key(Key::Escape);
    assert!(h.app.solid_first.is_none());
    assert_eq!(h.app.doc.model, before);
    h.click(cutter);
    let target = h.at(DVec3::new(2.5, 0., 1.));
    h.click(target);
    assert!(h.app.doc.model.objects.contains_key(&a));
    assert!(!h.app.doc.model.objects.contains_key(&b));
    assert_eq!(h.app.doc.history.undo_label(), Some("Trim"));
    let result = *h.app.selected.first().unwrap();
    assert!((h.app.doc.model.solid_volume(result).unwrap() - 4.).abs() < 1e-6);
}
#[test]
fn split_and_intersection_keep_the_expected_editable_bodies() {
    for (tool, count, volume) in [(Tool::Split, 3, 12.), (Tool::Intersect, 1, 4.)] {
        let mut h = Harness::new();
        let (a, b) = ui_solid_pair(&mut h);
        h.app.selected = BTreeSet::from([a, b]);
        h.app.start_solid_tool(tool, &h.ctx);
        assert_eq!(h.app.selected.len(), count);
        let actual: f64 = h
            .app
            .selected
            .iter()
            .map(|id| h.app.doc.model.solid_volume(*id).unwrap())
            .sum();
        assert!((actual - volume).abs() < 1e-6);
        h.app.doc.model.validate().unwrap();
    }
}
#[test]
fn intersect_accepts_a_preselected_face_and_group_or_a_face_as_the_first_click() {
    for preselect_both in [false, true] {
        let mut h = Harness::new();
        let object = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::splat(2.));
        let mut sheet = Model::default();
        let points = [
            DVec3::new(-1., -1., 1.),
            DVec3::new(3., -1., 1.),
            DVec3::new(3., 3., 1.),
            DVec3::new(-1., 3., 1.),
        ];
        for i in 0..4 {
            sheet.add_edge(points[i], points[(i + 1) % 4]).unwrap();
        }
        let ids = h.app.doc.model.paste_entities(&sheet, DVec3::ZERO);
        let face = *ids
            .iter()
            .find(|id| h.app.doc.model.faces.contains_key(id))
            .unwrap();
        let before = h.app.doc.model.clone();
        if preselect_both {
            h.app.selected = BTreeSet::from([object, face]);
            h.app.start_solid_tool(Tool::Intersect, &h.ctx);
        } else {
            h.app.start_solid_tool(Tool::Intersect, &h.ctx);
            // Look straight down so the exposed sheet and solid are unambiguous.
            h.app.doc.camera.pitch = 1.55;
            h.app.doc.camera.target = DVec3::new(1., 1., 0.);
            h.click(h.at(DVec3::new(-0.5, 1., 1.)));
            assert_eq!(h.app.solid_first, Some(face));
            assert_eq!(h.app.doc.model, before);
            h.click(h.at(DVec3::new(1., 1., 2.)));
        }
        assert!(h.app.solid_first.is_none());
        assert_eq!(h.app.doc.history.undo_label(), Some("Intersect"));
        let result = h.app.doc.model.copy_entities(&h.app.selected);
        assert_eq!(result.faces.len(), 1);
        assert!(
            (result
                .faces
                .values()
                .map(|f| result.face_area(f))
                .sum::<f64>()
                - 4.)
                .abs()
                < 1e-6
        );
        h.app.doc.model.validate().unwrap();
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, before);
    }
}

fn open_selection_toolbar_menu(h: &mut Harness, label: &str) -> egui::FullOutput {
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let toolbar = h.ctx.memory(|m| m.area_rect(selection_toolbar::layer_id().id)).unwrap();
    h.click(text_position_in(&output, label, toolbar));
    h.frame(vec![], egui::Modifiers::NONE)
}

#[test]
fn selection_toolbar_assigns_and_clears_a_material_on_a_mixed_selection() {
    let mut h = Harness::new();
    let (first, second) = ui_solid_pair(&mut h);
    let oak = benchup_core::MaterialId::new_v4();
    h.app.doc.model.stock_materials.insert(
        oak,
        benchup_core::StockMaterial {
            name: "White oak".into(),
            dimensions: [190, 900, 12000],
            species: None,
        },
    );
    h.app.doc.model.objects.get_mut(&first).unwrap().stock_material_id = Some(oak);
    let before = h.app.doc.model.clone();
    let selected = BTreeSet::from([first, second]);
    h.app.selected = selected.clone();
    let menu = open_selection_toolbar_menu(&mut h, tr!("app.mixed"));
    h.click(menu_text_position(&menu, "White oak"));
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert_eq!(h.app.selected, selected);
    assert_eq!(h.app.doc.model.objects[&second].stock_material_id, Some(oak));
    let assigned = h.app.doc.model.clone();
    let menu = open_selection_toolbar_menu(&mut h, "White oak");
    h.click(menu_text_position(&menu, tr!("stock_settings.unassigned")));
    assert!(!egui::Popup::is_any_open(&h.ctx));
    for id in selected {
        assert!(h.app.doc.model.objects[&id].stock_material_id.is_none());
    }
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, assigned);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

fn flip_row(menu: &egui::FullOutput, heading: &str, axis: &str) -> Pos2 {
    let title = menu_text_position(menu, heading);
    let area = Rect::from_min_size(title - egui::vec2(55., 0.), egui::vec2(110., 140.));
    text_position_in(menu, axis, area)
}

#[test]
fn selection_toolbar_reuses_flip_preview_and_escape_preserves_selection() {
    let mut h = Harness::new();
    h.app.doc.model = crate::picking::tests::triangle_grid(2048);
    let part = ui_solid_box(&mut h.app.doc.model, DVec3::Z, DVec3::new(0.3, 0.1, 1.04));
    h.app.doc.camera.target = DVec3::new(0.15, 0.05, 1.04);
    h.app.doc.camera.distance = 0.65;
    h.app.selected.insert(part);
    let menu = open_selection_toolbar_menu(&mut h, "Flip");
    let builds = h.app.scene_cache.resident_builds();
    assert!(builds > 0);
    for (index, (heading, name, reference)) in [
        ("Object axes", "X axis", "X axis"),
        ("World axes", "X axis", "X = 0"),
        ("World axes", "Y axis", "Y = 0"),
    ]
    .into_iter()
    .enumerate()
    {
        let pos = flip_row(&menu, heading, name);
        h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
        for _ in 0..3 {
            let output = h.frame(vec![], egui::Modifiers::NONE);
            text_position_in(&output, &format!("{heading} · {reference}"), h.app.viewport);
        }
        assert_eq!(h.app.selection_toolbar.flip_preview_builds(), index + 1);
        assert_eq!(h.app.scene_cache.resident_builds(), builds);
    }
    h.key(Key::Escape);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert_eq!(h.app.selected, BTreeSet::from([part]));
    assert!(h.app.doc.history.is_empty());
}

#[test]
fn quick_flip_toolbar_flips_selected_objects_in_place_with_one_undo() {
    let mut h = Harness::new();
    let (a, b) = ui_solid_pair(&mut h);
    h.app
        .doc
        .model
        .rotate_selection(&BTreeSet::from([b]), DVec3::ZERO, DVec3::Z, 90.)
        .unwrap();
    h.app.selected = BTreeSet::from([a, b]);
    let before = h.app.doc.model.clone();
    let menu = open_selection_toolbar_menu(&mut h, "Flip");
    h.click(flip_row(&menu, "Object axes", "X axis"));
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    for (part, axis) in [(a, 0), (b, 1)] {
        let ids = BTreeSet::from([part]);
        let center = before.selection_center(&ids).unwrap();
        for id in before.selection_vertices(&ids) {
            let mut expected = before.vertices[&id].position;
            expected[axis] = 2. * center[axis] - expected[axis];
            assert!(
                h.app.doc.model.vertices[&id]
                    .position
                    .abs_diff_eq(expected, 1e-9)
            );
        }
    }
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn quick_flip_workbench_top_crosses_world_planes_and_preserves_dimensions() {
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/workbench.bup"))
        .unwrap();
    let top = doc
        .model
        .objects
        .values()
        .find(|o| o.name == "Top")
        .unwrap()
        .id;
    let selection = BTreeSet::from([top]);
    let vertices = doc.model.selection_vertices(&selection);
    for (index, (axis, name)) in [
        (Axis::X, "X axis"),
        (Axis::Y, "Y axis"),
        (Axis::Z, "Z axis"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut h = Harness::new();
        h.app.doc = doc.clone();
        h.app.selected = selection.clone();
        let direction = FlipDirection::Model(axis);
        let preview = doc.model.flip_targets(&selection, direction).unwrap();
        for corner in preview[0].corners(0.) {
            assert_eq!(corner[index], 0.);
        }
        let menu = open_selection_toolbar_menu(&mut h, "Flip");
        h.click(flip_row(&menu, "World axes", name));
        assert_eq!(h.app.selected, selection);
        let model = &h.app.doc.model;
        assert_eq!(model.constraints.len(), doc.model.constraints.len());
        assert_eq!(model.length_variables, doc.model.length_variables);
        for (&id, vertex) in &doc.model.vertices {
            let mut expected = vertex.position;
            if vertices.contains(&id) {
                expected[index] *= -1.;
                assert!(
                    preview[0]
                        .mirror(vertex.position)
                        .abs_diff_eq(expected, 1e-9)
                );
            }
            assert!(
                model.vertices[&id].position.abs_diff_eq(expected, 1e-9),
                "{name} · {id}"
            );
        }
        let mut resized = model.clone();
        let mut reference = doc.model.clone();
        for (variable, length) in [("Width", 1.7), ("Height", 1.05), ("Depth", 0.7)] {
            resized
                .define_length(Some(variable), variable, length)
                .unwrap();
            reference
                .define_length(Some(variable), variable, length)
                .unwrap();
        }
        for (&id, vertex) in &reference.vertices {
            let mut expected = vertex.position;
            if vertices.contains(&id) {
                expected[index] *= -1.;
            }
            assert!(resized.vertices[&id].position.abs_diff_eq(expected, 1e-9));
        }
        resized.validate().unwrap();
        let mut restored = model.clone();
        restored.flip_in_direction(&selection, direction).unwrap();
        assert_eq!(restored.constraints, doc.model.constraints);
        assert_eq!(restored.vertices, doc.model.vertices);
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, doc.model);
    }
}

#[test]
fn quick_flip_toolbar_mirrors_rotated_groups_on_world_and_object_axes_and_undo() {
    for heading in ["Object axes", "World axes"] {
        for (index, (label, axis)) in [
            ("Flip X", "X axis"),
            ("Flip Y", "Y axis"),
            ("Flip Z", "Z axis"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut h = Harness::new();
            let model = &mut h.app.doc.model;
            let part = ui_solid_box(model, DVec3::ZERO, DVec3::new(4., 2., 1.));
            let group = model
                .make_object(&BTreeSet::from([part]), false, "Assembly")
                .unwrap();
            let child = *model.objects[&group].entities.first().unwrap();
            let selected = BTreeSet::from([group]);
            model
                .rotate_selection(&selected, DVec3::ONE, DVec3::new(1., 2., 3.), 37.)
                .unwrap();
            let before = model.clone();
            let center = if heading == "Object axes" {
                before.selection_center(&selected).unwrap()
            } else {
                DVec3::ZERO
            };
            h.app.selected = selected.clone();
            let menu = open_selection_toolbar_menu(&mut h, "Flip");
            let row = flip_row(&menu, heading, axis);
            h.frame(vec![egui::Event::PointerMoved(row)], egui::Modifiers::NONE);
            h.frame(vec![], egui::Modifiers::NONE);
            assert_eq!(h.app.doc.model, before);
            assert!(h.app.doc.history.is_empty());
            h.click(row);
            assert!(!egui::Popup::is_any_open(&h.ctx));

            assert_eq!(h.app.tool, Tool::Select);
            assert_eq!(h.app.selected, selected);
            let (normal, undo_label) = if heading == "Object axes" {
                (
                    before.objects[&group].transform.unwrap().basis.col(index),
                    format!("{label} · Object axes"),
                )
            } else {
                ([DVec3::X, DVec3::Y, DVec3::Z][index], label.to_owned())
            };
            assert_eq!(h.app.doc.history.undo_label(), Some(undo_label.as_str()));
            assert_eq!(h.app.doc.model.parent(child), Some(group));
            for id in before.selection_vertices(&selected) {
                let point = before.vertices[&id].position;
                let expected = point - 2. * normal * (point - center).dot(normal);
                assert!(
                    h.app.doc.model.vertices[&id]
                        .position
                        .abs_diff_eq(expected, 1e-9)
                );
            }
            h.app.doc.model.validate().unwrap();
            let after = h.app.doc.model.clone();
            h.app.undo(&h.ctx, false);
            assert_eq!(h.app.doc.model, before);
            h.app.undo(&h.ctx, true);
            assert_eq!(h.app.doc.model, after);
        }
    }
}

#[test]
fn flip_uses_keyboard_inspector_and_clickable_planes_without_detaching_objects() {
    let mut h = Harness::new();
    let (a, _) = ui_solid_pair(&mut h);
    h.app.selected = BTreeSet::from([a]);
    h.app.start_solid_tool(Tool::Flip, &h.ctx);
    let vertices = h.app.doc.model.selection_vertices(&h.app.selected);
    let before = h.app.doc.model.clone();
    let center = h.app.doc.model.selection_center(&h.app.selected).unwrap();
    h.key(Key::ArrowRight);
    for &id in &vertices {
        let (p, q) = (
            before.vertices[&id].position,
            h.app.doc.model.vertices[&id].position,
        );
        assert!((q - DVec3::new(2. * center.x - p.x, p.y, p.z)).length() < 1e-7);
    }
    assert!(h.app.doc.model.objects.contains_key(&a));
    assert_eq!(h.app.doc.history.undo_label(), Some("Flip X"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Y / green"));
    assert_eq!(h.app.doc.history.undo_label(), Some("Flip Y"));
    let point = h.at(center + DVec3::new(0., 0.6, 0.4));
    let axis = h.app.flip_plane_at(point).unwrap();
    h.click(point);
    assert_eq!(
        h.app.doc.history.undo_label(),
        Some(match axis {
            Axis::X => "Flip X",
            Axis::Y => "Flip Y",
            Axis::Z => "Flip Z",
        })
    );
    h.app.doc.model.validate().unwrap();
}

#[test]
fn dimensions_locked_during_selection_or_placement_keep_three_lines_and_a_label() {
    fn has_label(shape: &egui::Shape, label: &str, at: Pos2) -> bool {
        match shape {
            egui::Shape::Text(text) => {
                text.galley.job.text == label
                    && (text.pos + text.galley.size() * 0.5).distance(at) < 1.
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(|shape| has_label(shape, label, at)),
            _ => false,
        }
    }

    // Occlusion clipping can tessellate annotation strokes into meshes.
    fn colored_points(shape: &egui::Shape, color: Color32, points: &mut Vec<Pos2>) {
        match shape {
            egui::Shape::LineSegment {
                points: ends,
                stroke,
            } if stroke.color == color => {
                points.extend([ends[0], ends[0].lerp(ends[1], 0.5), ends[1]]);
            }
            egui::Shape::Mesh(mesh) => points.extend(
                mesh.vertices
                    .iter()
                    .filter(|v| v.color == color)
                    .map(|v| v.pos),
            ),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    colored_points(shape, color, points);
                }
            }
            _ => {}
        }
    }

    let a = DVec3::new(-1., -1., 1.);
    let diagonal = DVec3::new(2., 3., 3.);
    let placement = DVec3::new(3., -2., 3.);
    for lock_stage in [0, 1, 2] {
        for (key, axis, b, expected, placement) in [
            (Key::ArrowRight, Axis::X, diagonal, 3., placement),
            (Key::ArrowLeft, Axis::Y, diagonal, 4., placement),
            (Key::ArrowUp, Axis::Z, diagonal, 2., placement),
            (
                Key::ArrowRight,
                Axis::X,
                DVec3::new(-1., 2., 5.),
                5.,
                DVec3::new(1., 0.5, 3.),
            ),
            (
                Key::ArrowLeft,
                Axis::Y,
                DVec3::new(2., -1., 5.),
                5.,
                DVec3::new(0.5, 1., 3.),
            ),
            (
                Key::ArrowUp,
                Axis::Z,
                DVec3::new(2., 3., 1.),
                5.,
                DVec3::new(0.5, 1., 3.),
            ),
        ] {
            let mut h = Harness::new();
            h.app.doc.model.add_edge(a, b).unwrap();
            h.key(Key::I);
            if lock_stage == 0 {
                h.key(key);
            }
            h.click(h.at(a));
            if lock_stage == 1 {
                h.key(key);
            }
            let second = h.at(b);
            h.frame(
                vec![egui::Event::PointerMoved(second)],
                egui::Modifiers::NONE,
            );
            assert!(h.app.snap.unwrap().point.distance(b) < 1e-6);
            if lock_stage < 2 {
                assert_eq!(
                    h.app.measurement_value(),
                    Some(h.app.doc.display.units.format_length(expected))
                );
            }
            h.click(second);
            if lock_stage == 2 {
                h.key(key);
            }
            assert_eq!(
                h.app.measurement_value(),
                Some(h.app.doc.display.units.format_length(expected))
            );
            let points = &h.app.measurement.as_ref().unwrap().points;
            assert_eq!(points.len(), 2);
            assert!(points[0].distance(a) < 1e-6);
            assert!(points[1].distance(b) < 1e-6);

            let placement = h.at(placement);
            let preview = h.frame(
                vec![egui::Event::PointerMoved(placement)],
                egui::Modifiers::NONE,
            );
            let dimension = benchup_core::Dimension {
                id: 0,
                start: benchup_core::DimensionAnchor {
                    point: a,
                    weights: vec![],
                },
                end: benchup_core::DimensionAnchor {
                    point: b,
                    weights: vec![],
                },
                offset: h.app.measurement.as_ref().unwrap().offset,
                axis: Some(axis),
                plane: None,
                vertex: None,
            };
            let layout = dimension.layout(&h.app.doc.model).map(|point| h.at(point));
            let lines = [
                [layout[0], layout[2]],
                [layout[1], layout[3]],
                [layout[2], layout[3]],
            ];
            assert!(
                lines
                    .iter()
                    .all(|[a, b]| a.is_finite() && b.is_finite() && a.distance(*b) > 1.)
            );
            let mut ink = vec![];
            for shape in &preview.shapes {
                colored_points(&shape.shape, axis_color(axis), &mut ink);
            }
            for [a, b] in lines {
                assert!(
                    ink.iter().any(|p| p.distance(a) < 2.)
                        && ink.iter().any(|p| p.distance(b) < 2.),
                    "Missing dimension stroke {a:?}–{b:?}, axis {axis:?}, stage {lock_stage}"
                );
            }
            let label_at = lines[2][0].lerp(lines[2][1], 0.5);
            assert!(preview.shapes.iter().any(|shape| has_label(
                &shape.shape,
                &h.app.doc.display.units.format_length(expected),
                label_at
            )));

            let placed = h.click(placement);
            let dimension = h.app.doc.model.dimensions.values().next().unwrap();
            let (start, end) = dimension.points(&h.app.doc.model);
            assert!(start.distance(a) < 1e-6);
            assert!(end.distance(b) < 1e-6);
            assert_eq!(dimension.axis, Some(axis));
            assert_eq!(dimension.start.weights.len(), 1);
            assert_eq!(dimension.end.weights.len(), 1);
            assert!((dimension.length(&h.app.doc.model) - expected).abs() < 1e-6);
            if (b - a).dot(axis.vector()).abs() < 1e-7 {
                let [_, _, line_start, line_end] = dimension.layout(&h.app.doc.model);
                assert!((line_start - start).cross(axis.vector()).length() < 1e-6);
                assert!((line_end - end).cross(axis.vector()).length() < 1e-6);
                assert!((line_start - start).length() > 1.);
                assert!((line_end - end).length() > 1.);
            }
            let placed_layout = dimension.layout(&h.app.doc.model).map(|point| h.at(point));
            assert_eq!(placed_layout, layout);
            let accent = Palette::new(Appearance::of(&h.ctx)).accent;
            let mut ink = vec![];
            for shape in &placed.shapes {
                colored_points(&shape.shape, accent, &mut ink);
            }
            for [a, b] in lines {
                assert!(
                    ink.iter().any(|p| p.distance(a) < 2.)
                        && ink.iter().any(|p| p.distance(b) < 2.)
                );
            }
            assert!(placed.shapes.iter().any(|shape| has_label(
                &shape.shape,
                &h.app.doc.display.units.format_length(expected),
                label_at
            )));
        }
    }
}

#[test]
fn dimensions_axis_lock_updates_preview_and_placement_without_moving_endpoints() {
    let (a, b) = (DVec3::new(-1., -1., 1.), DVec3::new(2., 3., 3.));
    for (key, axis, expected) in [
        (Key::ArrowRight, Axis::X, 3.),
        (Key::ArrowLeft, Axis::Y, 4.),
        (Key::ArrowUp, Axis::Z, 2.),
    ] {
        let mut h = Harness::new();
        h.app.doc.model.add_edge(a, b).unwrap();
        let before = h.app.doc.model.clone();
        h.key(Key::I);
        h.click(h.at(a));
        h.click(h.at(b));
        let placement = h.at(DVec3::new(3., -2., 3.));
        h.frame(
            vec![egui::Event::PointerMoved(placement)],
            egui::Modifiers::NONE,
        );
        let endpoints = h.app.measurement.as_ref().unwrap().points.clone();
        h.key(key);
        assert_eq!(h.app.lock, Some(axis));
        assert_eq!(
            h.app.measurement_value(),
            Some(h.app.doc.display.units.format_length(expected))
        );
        assert_eq!(h.app.measurement.as_ref().unwrap().points, endpoints);
        h.click(placement);
        let dimension = h.app.doc.model.dimensions.values().next().unwrap();
        assert_eq!(dimension.axis, Some(axis));
        assert!((dimension.length(&h.app.doc.model) - expected).abs() < 1e-6);
        let [start, end, line_start, line_end] = dimension.layout(&h.app.doc.model);
        assert!((start - a).length() < 1e-6);
        assert!((end - b).length() < 1e-6);
        assert!((line_end - line_start).cross(axis.vector()).length() < 1e-6);
        assert!((line_start - start).dot(axis.vector()).abs() < 1e-6);
        assert!((line_end - end).dot(axis.vector()).abs() < 1e-6);
        assert_eq!(dimension.start.weights.len(), 1);
        assert_eq!(dimension.end.weights.len(), 1);
        h.app.doc.model.validate().unwrap();
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model, before);
        h.app.undo(&h.ctx, true);
        assert_eq!(
            h.app.doc.model.dimensions.values().next().unwrap().axis,
            Some(axis)
        );
    }
}

#[test]
fn dimensions_axis_lock_switches_and_clears_during_placement() {
    let mut h = Harness::new();
    let (a, b) = (DVec3::new(-1., -1., 1.), DVec3::new(2., 3., 3.));
    h.app.doc.model.add_edge(a, b).unwrap();
    h.key(Key::I);
    h.click(h.at(a));
    h.click(h.at(b));
    let aligned = h.app.measurement_value();
    h.key(Key::ArrowRight);
    assert_eq!(h.app.measurement_value().as_deref(), Some("3.000 m"));
    h.key(Key::ArrowDown);
    h.key(Key::ArrowLeft);
    assert_eq!(h.app.measurement_value().as_deref(), Some("4.000 m"));
    h.key(Key::ArrowDown);
    h.key(Key::ArrowUp);
    assert_eq!(h.app.measurement_value().as_deref(), Some("2.000 m"));
    h.key(Key::ArrowUp);
    assert_eq!(h.app.lock, None);
    assert_eq!(h.app.measurement_value(), aligned);
    h.key(Key::ArrowRight);
    h.key(Key::ArrowDown);
    assert_eq!(h.app.lock, None);
    assert_eq!(h.app.measurement_value(), aligned);
    h.click(h.at(DVec3::new(3., -2., 3.)));
    let dimension = h.app.doc.model.dimensions.values().next().unwrap();
    assert_eq!(dimension.axis, None);
    assert!((dimension.length(&h.app.doc.model) - a.distance(b)).abs() < 1e-6);
}

#[test]
fn fractional_unit_controls_update_tape_measurements_without_model_edits() {
    use benchup_core::{LengthFormat, LengthUnit};

    let mut h = Harness::new();
    h.ctx.style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.);
    h.open_viewport_units_menu();
    let model = h.app.doc.model.clone();
    for (current, choice) in [
        ("Meters (m)", "Inches (in)"),
        ("Decimal", "Fractional"),
        ("1/16 in", "1/32 in"),
    ] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, current));
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, choice));
    }
    assert_eq!(h.app.doc.display.units.length_format, LengthFormat::Fractional);
    assert_eq!(h.app.doc.display.units.fraction_denominator, 32);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&output, "18 3/4 in");
    h.app.set_tool(Tool::TapeMeasure);
    h.app.measurement = Some(measurement_tools::Measurement {
        points: vec![DVec3::ZERO, DVec3::X * (5.5 * 0.0254)],
        complete: true,
        ..Default::default()
    });
    assert_eq!(h.app.measurement_value().as_deref(), Some("5 1/2 in"));
    h.app.doc.display.units.length = LengthUnit::Feet;
    assert_eq!(h.app.measurement_value().as_deref(), Some("0 ft 5 1/2 in"));
    assert_eq!(h.app.doc.model, model);
    assert!(!h.app.project.modified);
}

#[test]
fn units_menu_controls_change_measurements_without_editing_geometry() {
    use benchup_core::{AngleUnit, AreaUnit, LengthUnit, UnitSettings, VolumeUnit};

    let mut h = Harness::new();
    h.ctx.style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.);
    h.open_viewport_display_menu();
    let display = accessible_control_position(&mut h, "Display");
    let units = accessible_control_position(&mut h, "Units");
    assert!(units.x > display.x && (units.y - display.y).abs() < 4.);
    h.open_viewport_units_menu();
    assert!(!h.app.display_menu_open);
    let model = h.app.doc.model.clone();
    for (current, choice) in [
        ("Meters (m)", "Feet (ft)"),
        ("Square meters (m²)", "Square feet (ft²)"),
        ("Cubic meters (m³)", "Liters (L)"),
        ("Degrees (°)", "Radians (rad)"),
    ] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, current));
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, choice));
    }
    assert_eq!(
        h.app.doc.display.units,
        UnitSettings {
            length: LengthUnit::Feet,
            area: AreaUnit::SquareFeet,
            volume: VolumeUnit::Liters,
            angle: AngleUnit::Radians,
            ..Default::default()
        }
    );
    assert_eq!(h.app.doc.model, model);
    assert!(!h.app.project.modified);
    h.open_viewport_display_menu();
    assert!(!h.app.units_menu_open);
    h.key(Key::Escape);

    let solid = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::ONE);
    h.app.selected = BTreeSet::from([solid]);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "1000.000 L");
    text_position(&output, "64.583 ft²");

    h.app.set_tool(Tool::TapeMeasure);
    h.app.measurement = Some(measurement_tools::Measurement {
        points: vec![DVec3::ZERO, DVec3::X * 0.3048],
        complete: true,
        ..Default::default()
    });
    assert_eq!(h.app.measurement_value().as_deref(), Some("1.000 ft"));
    h.app.set_tool(Tool::Protractor);
    h.app.measurement = Some(measurement_tools::Measurement {
        points: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
        complete: true,
        ..Default::default()
    });
    assert_eq!(h.app.measurement_value().as_deref(), Some("1.5708 rad"));
}

#[test]
fn precision_controls_independently_update_measurement_displays() {
    fn control_on_row(shape: &egui::Shape, y: f32) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(text)
                if matches!(text.galley.job.text.as_str(), "0.000" | "0.00") =>
            {
                let center = text.pos + text.galley.size() * 0.5;
                ((center.y - y).abs() < 8.).then_some(center)
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| control_on_row(shape, y)),
            _ => None,
        }
    }

    let mut h = Harness::new();
    h.ctx.style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.);
    h.open_viewport_units_menu();
    let model = h.app.doc.model.clone();
    for (label, choice) in [
        ("Meters (m)", "0"),
        ("Square meters (m²)", "0.0"),
        ("Cubic meters (m³)", "0.0000"),
        ("Degrees (°)", "0.000000"),
    ] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let y = text_position(&output, label).y;
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| control_on_row(&shape.shape, y))
            .unwrap();
        h.click(pos);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(menu_text_position(&output, choice));
    }
    assert_eq!(
        h.app.doc.display.units.precision,
        benchup_core::UnitPrecision {
            length: Some(0),
            area: Some(1),
            volume: Some(4),
            angle: Some(6),
        }
    );
    assert_eq!(h.app.doc.model, model);
    assert!(!h.app.project.modified);
    h.key(Key::Escape);

    let solid = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::ONE);
    h.app.selected = BTreeSet::from([solid]);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "6.0 m²");
    text_position(&output, "1.0000 m³");

    h.app.set_tool(Tool::TapeMeasure);
    h.app.measurement = Some(measurement_tools::Measurement {
        points: vec![DVec3::ZERO, DVec3::X * 1.23456],
        complete: true,
        ..Default::default()
    });
    assert_eq!(h.app.measurement_value().as_deref(), Some("1 m"));
    h.app.set_tool(Tool::Protractor);
    h.app.doc.display.units.angle = benchup_core::AngleUnit::Radians;
    h.app.measurement = Some(measurement_tools::Measurement {
        points: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
        complete: true,
        ..Default::default()
    });
    assert_eq!(h.app.measurement_value().as_deref(), Some("1.570796 rad"));
}

#[test]
fn sidebar_sections_collapse_and_display_controls_change_saved_settings() {
    let mut h = Harness::new();
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    // Make all sections accessible in the viewport without scrolling.
    h.size.y = 2600.;
    let materials = &tr!("design.project_materials").to_uppercase();
    let hint = tr!("app.select_an_entity_to_see_its_details");
    let geometry_hint = tr!("app.select_an_entity_to_see_its_details");
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let selection_y = text_position(&output, &tr!("sidebar.properties").to_uppercase()).y;
    let hint_y = text_position(&output, hint).y;
    assert!(selection_y < hint_y);
    assert!(find_text_position(&output, geometry_hint).is_some());

    let output = h.open_main_menu_section("View");
    h.click(menu_text_position(&output, "Axes"));
    h.key(Key::Escape);
    assert!(!h.app.doc.display.axes);
    assert!(h.app.project.modified);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let materials_y = text_position(&output, materials).y;
    h.click(text_position(&output, &tr!("sidebar.properties").to_uppercase()));
    for _ in 0..30 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(text_position(&output, materials).y < materials_y);
    assert!(find_text_position(&output, hint).is_none());
    text_position(&output, &tr!("design.material_estimate").to_uppercase());
    h.click(text_position(&output, &tr!("sidebar.properties").to_uppercase()));
    for _ in 0..30 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, hint);
    assert!(find_text_position(&output, &tr!("sidebar.joints").to_uppercase()).is_some());
    h.app.doc.display.face_style = benchup_core::FaceStyle::Shaded;
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&output, materials).is_some());
    assert!(find_text_position(&output, hint).is_some());
    text_position(&output, geometry_hint);
    h.click(text_position(&output, &tr!("sidebar.joints").to_uppercase()));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(
        text_position(&output, &tr!("sidebar.joints").to_uppercase()).y
            < text_position(&output, "Select a part to see its joints.").y
    );
    let saved = Document::from_json(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    assert!(!saved.display.axes);
}

#[test]
fn materials_mode_defaults_to_independent_project_materials_and_estimate_sections() {
    let mut h = Harness::new();
    h.size.y = 1400.;
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.app.inspector_order = sidebar::InspectorSection::ALL;
    h.app.inspector_layout = Default::default();
    sidebar::set_section_open(&h.ctx, "materials", false);

    let materials = &tr!("design.project_materials").to_uppercase();
    let estimate = &tr!("design.material_estimate").to_uppercase();
    let empty_palette = tr!("design.no_project_materials");
    let total = tr!("design.estimated_cost");
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let selection_y = text_position(&output, &tr!("sidebar.properties").to_uppercase()).y;
    assert!(text_position(&output, materials).y < selection_y);
    assert!(selection_y < text_position(&output, estimate).y);
    assert!(find_text_position(&output, total).is_none());

    h.click(text_position(&output, estimate));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, total);
    assert!(find_text_position(&output, empty_palette).is_none());

    h.click(text_position(&output, materials));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, empty_palette);
    text_position(&output, total);

    h.click(text_position(&output, estimate));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, empty_palette);
    assert!(find_text_position(&output, total).is_none());
}

#[test]
fn sidebar_headers_dock_and_rejoin_in_memory_and_keep_their_disclosure_state() {
    use sidebar::InspectorSection;

    let mut h = Harness::new();
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.ctx.style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.);
    h.size.y = 3000.;
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, &tr!("sidebar.properties").to_uppercase()));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let from = text_position(&output, &tr!("sidebar.properties").to_uppercase());
    let to = text_position(&output, "PARTS") - egui::vec2(0., 12.);
    h.pointer(from, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(to)], egui::Modifiers::NONE);
    h.pointer(to, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.inspector_order[0], InspectorSection::EntityInfo);
    assert!(!h.app.project.modified);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(text_position(&output, &tr!("sidebar.properties").to_uppercase()).y < text_position(&output, "PARTS").y);
    // A section alone in its area opens automatically and cannot collapse.
    h.click(text_position(&output, &tr!("sidebar.properties").to_uppercase()));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, tr!("app.select_an_entity_to_see_its_details"));

    let from = text_position(&output, &tr!("sidebar.properties").to_uppercase());
    let materials = &tr!("design.project_materials").to_uppercase();
    let mut to = text_position(&output, materials) + egui::vec2(0., 8.);
    to.x = h.size.x - h.app.inspector_width * 0.5;
    h.pointer(from, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(to)], egui::Modifiers::NONE);
    h.pointer(to, egui::PointerButton::Primary, false, false);
    assert_eq!(
        h.app.inspector_order,
        [
            InspectorSection::Outliner,
            InspectorSection::TimeCostEstimates,
            InspectorSection::EntityInfo,
            InspectorSection::Materials,
            InspectorSection::History,
            InspectorSection::Router,
            InspectorSection::Joints,
            InspectorSection::MaterialEstimate,
        ]
    );
    let order = h.app.inspector_order;
    h.app.inspector = false;
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.inspector = true;
    h.app.new_model(&h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.inspector_order, order);
    let fresh = BenchUpApp::with_document(Document::default(), None, true);
    assert_eq!(fresh.inspector_order, InspectorSection::ALL);
}

#[test]
fn sidebar_drag_moves_the_entire_panel_and_snaps_its_neighbors_and_drop() {
    let mut h = Harness::new();
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.size.y = 2000.;
    let materials = &tr!("design.project_materials").to_uppercase();
    let hint = tr!("app.select_an_entity_to_see_its_details");
    h.ctx
        .style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.2);
    for _ in 0..30 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, materials));
    for _ in 0..30 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let from = text_position(&output, &tr!("sidebar.properties").to_uppercase());
    let body_offset = text_position(&output, hint) - from;
    let neighbor_start = text_position(&output, materials).y;
    let mut to = text_position(&output, materials) + egui::vec2(0., 30.);
    to.x = h.size.x - h.app.inspector_width * 0.5;
    let viewport = h.app.viewport;
    let order = h.app.inspector_order;
    h.pointer(from, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(to)], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(text_position(&output, &tr!("sidebar.properties").to_uppercase()).distance(to) < 1.);
    assert!((text_position(&output, hint) - to - body_offset).length() < 1.);
    let neighbor_first = text_position(&output, materials).y;
    for _ in 0..8 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let neighbor_middle = text_position(&output, materials).y;
    for _ in 0..25 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let neighbor_end = text_position(&output, materials).y;
    assert!(neighbor_first < neighbor_start - 1.);
    assert!((neighbor_middle - neighbor_first).abs() < 0.01);
    assert!((neighbor_end - neighbor_first).abs() < 0.01);
    assert!(text_position(&output, &tr!("sidebar.properties").to_uppercase()).distance(to) < 1.);
    assert_eq!(h.app.inspector_order, order);
    assert_eq!(h.app.viewport.right_bottom(), viewport.right_bottom());
    assert_eq!(h.app.viewport.left_top(), viewport.left_top() + egui::vec2(EMPTY_INSPECTOR_WIDTH, 0.));
    h.pointer(to, egui::PointerButton::Primary, false, false);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let dropping = text_position(&output, &tr!("sidebar.properties").to_uppercase());
    for _ in 0..30 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let dropped = text_position(&output, &tr!("sidebar.properties").to_uppercase());
    assert!(dropping.distance(dropped) < 0.01);
    assert!(dropped.y > text_position(&output, materials).y);
    assert!((dropped.x - from.x).abs() < 1.);
    assert!(!h.app.project.modified);
}

#[test]
fn sidebar_header_drag_cancels_on_escape_or_release_outside_the_inspector() {
    let mut h = Harness::new();
    h.size.y = 2000.;
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let from = text_position(&output, &tr!("sidebar.properties").to_uppercase());
    let to = text_position(&output, "PARTS") - egui::vec2(0., 50.);
    let order = h.app.inspector_order;
    h.pointer(from, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(to)], egui::Modifiers::NONE);
    h.key(Key::Escape);
    h.pointer(to, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.inspector_order, order);

    for _ in 0..30 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let from = text_position(&output, &tr!("sidebar.properties").to_uppercase());
    let outside = h.app.viewport.center();
    h.pointer(from, egui::PointerButton::Primary, true, false);
    h.frame(
        vec![egui::Event::PointerMoved(outside)],
        egui::Modifiers::NONE,
    );
    assert!(egui::DragAndDrop::has_payload_of_type::<
        sidebar::InspectorSection,
    >(&h.ctx));
    h.pointer(outside, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.inspector_order, order);
}

#[test]
fn inspector_toggle_slides_both_sidebars_and_restores_their_widths() {
    for stage in MainSection::NUMBERED {
        let mut h = Harness::new();
        h.app.inspector_layout = Default::default();
        crate::test_ui::add_part(&mut h.app.doc.model);
        h.app.switch_main_section(stage, &h.ctx);
        h.ctx
            .style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.2);
        h.frame(vec![], egui::Modifiers::NONE);
        let open = h.app.viewport;
        let widths = (h.app.left_inspector_width, h.app.inspector_width);

        h.key(Key::Tab);
        assert!(!h.app.inspector);
        let closing = h.app.viewport;
        for _ in 0..25 {
            h.frame(vec![], egui::Modifiers::NONE);
        }
        let closed = h.app.viewport;
        assert!(closed.left() < closing.left() && closing.left() < open.left());
        assert!(open.right() < closing.right() && closing.right() < closed.right());

        h.key(Key::Tab);
        assert!(h.app.inspector);
        let opening = h.app.viewport;
        assert!(closed.left() < opening.left() && opening.left() < open.left());
        assert!(open.right() < opening.right() && opening.right() < closed.right());
        for _ in 0..25 {
            h.frame(vec![], egui::Modifiers::NONE);
        }
        assert_eq!(h.app.viewport, open);
        assert_eq!((h.app.left_inspector_width, h.app.inspector_width), widths);
    }
}

#[test]
fn expanding_edge_style_in_the_display_menu_keeps_the_viewport_width_stable() {
    let mut h = Harness::new();
    h.ctx.style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.);
    h.size.y = 2600.;
    for _ in 0..3 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let right = h.app.viewport.right();
    h.open_viewport_display_menu();
    for _ in 0..2 {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, "Edge style"));
        for _ in 0..5 {
            h.frame(vec![], egui::Modifiers::NONE);
            assert!((h.app.viewport.right() - right).abs() < 0.1);
        }
    }
}

#[test]
fn library_placement_follows_the_pointer_in_move_and_finishes_in_one_click() {
    let mut h = Harness::new();
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let component = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), true, "Beam")
        .unwrap();
    let before = h.app.doc.model.clone();
    let add = accessible_control_position(&mut h, tr!("outliner.place_component"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let title = text_position(&output, &tr!("cutting_view.parts").to_uppercase());
    assert!(add.x > title.x && (add.y - title.y).abs() < 4.);
    h.click(add);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(menu_text_position(&output, "Beam"));
    assert!(!h.app.component_library_open);
    assert_eq!(h.app.tool, Tool::Move);
    assert!(h.app.paste_preview.is_some());
    h.key(Key::Escape);
    assert!(h.app.paste_preview.is_none());
    assert_eq!(h.app.doc.model, before);

    h.app.begin_component_placement(component, &h.ctx);
    let destination = DVec3::new(2., 2., 0.);
    for target in [DVec3::new(0., 3., 0.), destination] {
        let cursor = h.at(target);
        h.frame(
            vec![egui::Event::PointerMoved(cursor)],
            egui::Modifiers::NONE,
        );
        let preview = h.app.paste_preview.as_ref().unwrap();
        assert!(preview.point.distance(target) < 1e-5);
        assert_eq!(h.app.doc.model, before);
    }

    h.click(h.at(destination));
    assert_eq!(h.app.doc.model.objects.len(), 2);
    assert_eq!(h.app.tool, Tool::Move);
    assert!(h.app.paste_preview.is_none());
    assert!(h.app.modeling.is_none());
    let placed = *h.app.selected.first().unwrap();
    assert_ne!(placed, component);
    assert_eq!(h.app.selected, BTreeSet::from([placed]));
    assert!(h.app.doc.model.objects.contains_key(&placed));
    let center = h.app.doc.model.selection_center(&h.app.selected).unwrap();
    assert!(center.distance(destination + DVec3::X * 0.5) < 1e-5);
    let positioned = h.app.doc.model.clone();
    let cursor = h.at(DVec3::new(3., 3., 0.));
    h.frame(
        vec![egui::Event::PointerMoved(cursor)],
        egui::Modifiers::NONE,
    );
    assert!(h.app.modeling.is_none());
    assert_eq!(h.app.doc.model, positioned);
    assert!(
        h.app
            .doc
            .model
            .objects
            .values()
            .all(|o| o.kind == before.objects[&component].kind)
    );
    h.app.doc.model.validate().unwrap();
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn component_library_search_can_be_cleared_and_places_a_single_match_with_enter() {
    let mut h = Harness::new();
    for (x, name) in [(0., "Oak shelf"), (2., "Ash leg")] {
        let start = DVec3::X * x;
        let edge = h.app.doc.model.add_edge(start, start + DVec3::Y).unwrap();
        h.app.doc.model.make_object(&BTreeSet::from([edge]), true, name).unwrap();
    }
    let before = h.app.doc.model.clone();
    let add = accessible_control_position(&mut h, tr!("outliner.place_component"));
    h.click(add);
    let initial = h.frame(vec![], egui::Modifiers::NONE);
    assert!(menu_text_position(&initial, "Ash leg").y < menu_text_position(&initial, "Oak shelf").y);

    let output = h.frame(vec![egui::Event::Text("missing".into())], egui::Modifiers::NONE);
    assert!(find_text_position(&output, tr!("sidebar.no_matching_components")).is_some());
    let clear = accessible_control_position(&mut h, tr!("common.clear_search"));
    h.click(clear);
    assert!(h.app.component_filter.is_empty());
    assert!(h.app.component_library_open);

    h.frame(vec![egui::Event::Text("SHELF oak".into())], egui::Modifiers::NONE);
    h.key(Key::Enter);
    assert!(!h.app.component_library_open);
    assert_eq!(h.app.tool, Tool::Move);
    let preview = h.app.paste_preview.as_ref().unwrap();
    assert_eq!(preview.clipboard.model.objects.len(), 1);
    assert_eq!(preview.clipboard.model.objects.values().next().unwrap().name, "Oak shelf");
    assert_eq!(h.app.doc.model, before);
    assert!(!h.app.project.modified);
}

#[test]
fn display_and_tags_menus_fit_their_content_up_to_the_window_height_limit() {
    fn popup_height(output: &egui::FullOutput, label: &str) -> f32 {
        let anchor = menu_text_position(output, label);
        fn height(shape: &egui::Shape, anchor: Pos2) -> Option<f32> {
            match shape {
                egui::Shape::Rect(rect)
                    if rect.corner_radius == egui::CornerRadius::same(crate::menu::MENU_RADIUS)
                        && rect.blur_width == 0.
                        && rect.rect.contains(anchor) => {
                    Some(rect.rect.height())
                }
                egui::Shape::Vec(shapes) => shapes.iter()
                    .filter_map(|shape| height(shape, anchor))
                    .min_by(f32::total_cmp),
                _ => None,
            }
        }
        output.shapes.iter()
            .filter_map(|s| height(&s.shape, anchor))
            .min_by(f32::total_cmp)
            .unwrap_or_else(|| panic!("Missing popup frame around {label} at {anchor:?}"))
    }

    let mut h = Harness::new();
    h.ctx.style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.);
    h.size.y = 400.;
    h.app.display_menu_open = true;
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let short_display = popup_height(&output, "Style");
    assert!(short_display <= h.size.y * 0.66 + 1.);

    h.size.y = 900.;
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let tall_display = popup_height(&output, "Style");
    assert!(tall_display > short_display);
    assert!(tall_display < h.size.y * 0.66);

    h.click(menu_text_position(&output, "Camera"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let camera_height = popup_height(&output, "Camera");
    assert!(camera_height < tall_display);

    sidebar::set_section_open(&h.ctx, "display_environment", false);
    h.click(menu_text_position(&output, "Environment"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(popup_height(&output, "Environment") < camera_height);
    h.click(menu_text_position(&output, "Style"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!((popup_height(&output, "Style") - tall_display).abs() <= 2.);

    h.app.display_menu_open = false;
    h.app.tags_menu_open = true;
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let empty_tags = popup_height(&output, "Add tag");
    assert!(
        empty_tags < 150.,
        "The empty Tags menu should fit its message"
    );
    menu_text_position(&output, tr!("tag_menu.no_tags_yet"));
    h.app.doc.model.add_tag("Sample").unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let single_tag = popup_height(&output, "Add tag");
    assert!(single_tag < 220., "A single tag should fit in a compact menu");
    let color = accessible_control_position(&mut h, "Color: Sample");
    h.click(color);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let color_editor = popup_height(&output, "Add tag");
    assert!((color_editor - single_tag).abs() <= 2.);
    assert!(color_editor <= h.size.y * 0.66 + 1.);
    let close = accessible_control_position(&mut h, "Close color editor");
    h.click(close);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!((popup_height(&output, "Add tag") - single_tag).abs() <= 2.);

    let delete = accessible_control_position(&mut h, &tr!("tag_menu.delete", "Sample"));
    h.click(delete);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(h.app.doc.model.tags.is_empty());
    assert!((popup_height(&output, "Add tag") - empty_tags).abs() <= 2.);

    for index in 0..40 {
        h.app.doc.model.add_tag(&format!("Tag {index}")).unwrap();
    }
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let full_tags = popup_height(&output, "Add tag");
    assert!((full_tags - h.size.y * 0.66).abs() <= 2.);
}

#[test]
fn display_menu_camera_buttons_set_projection_without_resizing() {
    let mut h = Harness::new();
    h.ctx.style_mut_of(h.ctx.theme(), |s| s.animation_time = 0.);
    h.size.y = 4000.;
    h.frame(vec![], egui::Modifiers::NONE);
    let width = h.app.viewport.right();
    let output = h.open_viewport_display_menu();
    h.click(text_position(&output, "Camera"));
    for (label, projection) in [
        ("Parallel", benchup_core::Projection::Parallel),
        ("Perspective", benchup_core::Projection::Perspective),
    ] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&output, label));
        assert_eq!(h.app.doc.camera.projection, projection);
    }
    assert!((h.app.viewport.right() - width).abs() < 0.1);
    assert!(h.app.project.modified);
    h.key(Key::Escape);
    assert!(!h.app.display_menu_open);
}

#[test]
fn tools_menu_shows_only_screenshot() {
    let mut h = Harness::new();
    let output = h.open_main_menu();
    let edit = menu_text_position(&output, "Edit");
    let tools = menu_text_position(&output, "Tools");
    let help = menu_text_position(&output, "Help");
    assert!(edit.y < tools.y && tools.y < help.y);
    h.click(tools);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&output, tr!("app.screenshot"));
    for label in [
        tr!("app.wood_joinery"),
        tr!("wood_glue.automatic"),
        tr!("app.generate_time_cost_estimates"),
        tr!("app.print_workshop_labels"),
        tr!("app.prepare_cutting_plan"),
    ] {
        assert!(find_text_position(&output, label).is_none(), "Unexpected menu entry: {label}");
    }
}

#[test]
fn workshop_labels_use_the_shared_cut_report_scope() {
    let mut h = Harness::new();
    crate::test_ui::add_part(&mut h.app.doc.model);
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app.selected.insert(edge);
    h.app.prepare_cut_report(CutReport::WorkshopLabels, &h.ctx);
    assert_eq!(h.app.project.workshop_labels_selection, Some(false));

    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Workshop Labels");
    let output = h.click(text_position(&output, tr!("projects.selected_parts_assemblies_visible_only")));
    h.click(text_position(&output, "Cancel"));
    assert!(h.app.project.workshop_labels_selection.is_none());
    assert!(h.app.project.pending.is_none());
    assert!(!h.app.project.modified);
    assert_eq!(h.app.project.cutting_plan_selection_preference, Some(true));

    h.app.prepare_cut_report(CutReport::CuttingPlan, &h.ctx);
    assert_eq!(h.app.main_section, MainSection::CutList);
    assert!(h.app.cut_report_selection());
}

#[test]
fn tools_screenshot_dialog_supports_multiple_views_and_cancels_without_editing() {
    let mut h = Harness::new();
    let before = h.app.doc.clone();
    let output = h.open_main_menu_section("Tools");
    h.click(text_position(&output, "Screenshot"));
    assert!(h.app.screenshot.open);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Generate screenshot");
    text_position(&output, "Preview viewport");
    assert!(h.app.screenshot.settings.views[1]);
    assert!(h.app.screenshot.settings.views[2]);
    assert!(!h.app.screenshot.settings.views[3]);
    h.click(text_position(&output, "Back"));
    assert!(h.app.screenshot.settings.views[3]);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "One image per view"));
    assert!(!h.app.screenshot.settings.combined);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Cancel"));
    assert!(!h.app.screenshot.open);
    assert!(h.app.screenshot.settings.views[3]);
    assert_eq!(h.app.doc, before);
    assert!(h.app.project.pending.is_none());
    assert!(h.app.doc.history.undo_label().is_none());
}

#[test]
fn selection_heading_stays_visible_in_shape_and_materials_modes() {
    let mut h = Harness::new();
    h.size.y = 1400.;
    let part = ui_solid_box(
        &mut h.app.doc.model,
        DVec3::ZERO,
        DVec3::new(1.234, 0.28, 0.019),
    );
    h.app.doc.model.objects.get_mut(&part).unwrap().name = "Wood stock".into();
    h.app.selected = BTreeSet::from([part]);

    for style in [
        benchup_core::FaceStyle::Shaded,
        benchup_core::FaceStyle::Materials,
    ] {
        h.app.doc.display.face_style = style;
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let title = text_position(&output, "Wood stock");
        let category = text_position(&output, "Boards");
        let selection = text_position(&output, &tr!("sidebar.properties").to_uppercase());
        assert!(title.y < category.y && category.y < selection.y);
        if style == benchup_core::FaceStyle::Materials {
            assert!(selection.y < text_position(&output, "Grain").y);
            for label in [
                "1234 × 280 × 19",
                "Material",
                "Stock, mm",
                "Treatment details",
            ] {
                assert!(find_text_position(&output, label).is_none(), "{label}");
            }
        }
    }
}

#[test]
fn empty_selection_heading_keeps_the_selected_height_and_centers_its_label() {
    let mut h = Harness::new();
    let part = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::ONE);
    let draw = |h: &mut Harness, selected: bool| {
        h.app.selected = if selected { BTreeSet::from([part]) } else { BTreeSet::new() };
        let mut bounds = Rect::NOTHING;
        let output = h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.set_width(300.);
            bounds = ui.scope(|ui| h.app.sidebar_selection_heading(ui, selected.then_some(part)))
                .response.rect;
        });
        (bounds, output)
    };
    let (selected, _) = draw(&mut h, true);
    let (empty, output) = draw(&mut h, false);
    assert!((selected.height() - empty.height()).abs() < 1.);
    let text = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.job.text == tr!("app.nothing_selected") => Some(text),
        _ => None,
    }).unwrap();
    let content_center = empty.center().y;
    assert!((text.pos.y + text.galley.size().y / 2. - content_center).abs() < 2.,
        "label {:?}, size {:?}, empty {:?}, selected {:?}, center {}",
        text.pos, text.galley.size(), empty, selected, content_center);
}

#[test]
fn project_materials_replacement_from_context_menu_is_atomic_and_saved() {
    let mut h = Harness::new();
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.app.inspector_layout =
        sidebar::InspectorLayout::right_only(&[sidebar::InspectorSection::Materials]);
    h.size.y = 1400.;
    let oak = stock_settings::Stock {
        name: "Oak".into(),
        ..Default::default()
    };
    let thick_oak = stock_settings::Stock {
        id: benchup_core::MaterialId::new_v4(),
        thickness_mm: 38.,
        ..oak.clone()
    };
    let ash = stock_settings::Stock {
        name: "Ash".into(),
        ..Default::default()
    };
    let maple = stock_settings::Stock {
        name: "Maple".into(),
        ..Default::default()
    };
    let walnut = stock_settings::Stock {
        name: "Walnut".into(),
        ..Default::default()
    };
    h.app.general_settings.stock.wood =
        vec![oak.clone(), thick_oak.clone(), ash.clone(), walnut.clone()];
    let catalog = h.app.general_settings.stock.wood.clone();
    let model = &mut h.app.doc.model;
    for stock in [&oak, &thick_oak, &ash, &maple] {
        model.stock_materials.insert(stock.id, stock.definition());
    }
    let board = ui_solid_box(model, DVec3::ZERO, DVec3::ONE);
    let inherited = ui_solid_box(model, DVec3::X * 2., DVec3::X * 2. + DVec3::ONE);
    let unrelated = ui_solid_box(model, DVec3::X * 4., DVec3::X * 4. + DVec3::ONE);
    model.set_grain_direction(board, Some(DVec3::Y)).unwrap();
    model.objects.get_mut(&inherited).unwrap().name = "Inherited".into();
    model.objects.get_mut(&unrelated).unwrap().name = "Unrelated".into();
    let group = model
        .make_object(&BTreeSet::from([inherited, unrelated]), false, "Assembly")
        .unwrap();
    let member = |name| {
        *model.objects[&group]
            .entities
            .iter()
            .find(|&&id| {
                model
                    .objects
                    .get(&id)
                    .is_some_and(|object| object.name == name)
            })
            .unwrap()
    };
    let inherited = member("Inherited");
    let unrelated = member("Unrelated");
    for (id, material) in [(board, oak.id), (group, thick_oak.id), (unrelated, ash.id)] {
        model.objects.get_mut(&id).unwrap().stock_material_id = Some(material);
    }
    h.app.selected = BTreeSet::from([group]);

    let open_menu = |h: &mut Harness| {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let oak = text_position(&output, "Oak");
        h.frame(vec![egui::Event::PointerMoved(oak)], egui::Modifiers::NONE);
        let output = open_context_menu(h, oak);
        assert!(egui::Popup::is_any_open(&h.ctx), "The material row must open a context menu at {oak:?}");
        let item = menu_text_position(&output, tr!("design.replace_material_with"));
        h.frame(vec![egui::Event::PointerMoved(item)], egui::Modifiers::NONE);
        h.frame(vec![], egui::Modifiers::NONE)
    };
    let walnut_label = selection_toolbar::material_label(&walnut.definition(), h.app.doc.display.units);
    h.app.doc.model.locked.insert(inherited);
    let locked = h.app.doc.model.clone();
    let output = open_menu(&mut h);
    assert!(find_text_position(&output, &walnut_label).is_none());
    h.key(Key::Escape);
    assert_eq!(h.app.doc.model, locked);

    h.app.doc.model.locked.clear();
    let before = h.app.doc.model.clone();
    let history = h.app.doc.history.position();
    let selected = h.app.selected.clone();
    let output = open_menu(&mut h);
    let ash_label = selection_toolbar::material_label(&ash.definition(), h.app.doc.display.units);
    menu_text_position(&output, &ash_label);
    assert_eq!(
        output
            .shapes
            .iter()
            .filter(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == ash_label)
            })
            .count(),
        1
    );
    menu_text_position(
        &output,
        &selection_toolbar::material_label(&maple.definition(), h.app.doc.display.units),
    );
    menu_text_position(&output, &walnut_label);
    for stock in [&oak, &thick_oak] {
        assert!(
            find_text_position(
                &output,
                &selection_toolbar::material_label(&stock.definition(), h.app.doc.display.units)
            )
            .is_none()
        );
    }
    h.key(Key::Escape);
    assert_eq!(h.app.doc.model, before);
    assert_eq!(h.app.doc.history.position(), history);

    let output = open_menu(&mut h);
    h.click(menu_text_position(&output, &walnut_label));
    let mut expected = before.clone();
    for id in [board, group] {
        expected.objects.get_mut(&id).unwrap().stock_material_id = Some(walnut.id);
        expected.default_grain_to_longest_axis(id);
    }
    expected
        .stock_materials
        .insert(walnut.id, walnut.definition());
    assert_eq!(
        materials_sidebar::inherited_material(&h.app.doc.model, inherited).0,
        Some(walnut.id)
    );
    assert_eq!(h.app.doc.model, expected);
    assert_eq!(h.app.selected, selected);
    assert_eq!(h.app.general_settings.stock.wood, catalog);
    assert_eq!(h.app.doc.history.position(), history + 1);
    assert!(h.app.project.modified);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model, expected);

    let persisted =
        crate::project_files::encode(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    let mut reopened = crate::project_files::decode(&persisted).unwrap();
    assert_eq!(reopened.model, expected);
    assert!(reopened.history.seek(&mut reopened.model, history));
    assert_eq!(reopened.model, before);
}

#[test]
fn project_materials_warning_disappears_after_adding_missing_stock() {
    let mut h = Harness::new();
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.size.y = 1400.;
    let existing = stock_settings::Stock::default();
    let missing = stock_settings::Stock {
        name: "Project oak".into(),
        ..Default::default()
    };
    h.app.general_settings.stock.wood.push(existing.clone());
    for stock in [&existing, &missing] {
        h.app
            .doc
            .model
            .stock_materials
            .insert(stock.id, stock.definition());
    }
    let model = h.app.doc.model.clone();
    let warning = tr!("design.materials_missing_from_settings");
    let action = tr!("design.add_materials_to_settings");
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let modified = h.app.project.modified;
    text_position(&output, warning);
    h.click(text_position(&output, action));

    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&output, warning).is_none());
    assert!(find_text_position(&output, action).is_none());
    let catalog = &h.app.general_settings.stock.wood;
    assert_eq!(catalog.iter().filter(|stock| stock.id == existing.id).count(), 1);
    let added = catalog.iter().find(|stock| stock.id == missing.id).unwrap();
    assert_eq!(added.definition(), missing.definition());
    assert_eq!(h.app.doc.model, model);
    assert_eq!(h.app.project.modified, modified);
}

#[test]
fn adding_project_stock_to_settings_keeps_its_species() {
    let mut h = Harness::new();
    let id = benchup_core::MaterialId::new_v4();
    let material = benchup_core::StockMaterial {
        name: "Log".into(),
        dimensions: [1524, 2200, 65000],
        species: Some("pine".into()),
    };
    h.app.doc.model.stock_materials.insert(id, material);
    h.app.add_project_materials_to_settings();
    let added = h.app.general_settings.stock.wood.iter().find(|stock| stock.id == id).unwrap();
    assert_eq!(added.wood_type, stock_settings::WoodType::Pine);
}

#[test]
fn assigning_stock_in_design_gives_the_part_grain_along_its_length() {
    let mut h = Harness::new();
    let part = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(0.2, 3., 0.1));
    let stock = stock_settings::Stock::default();
    h.app.general_settings.stock.wood.push(stock.clone());
    h.app.assign_design_material(&[part], Some(stock.id), &h.ctx);
    assert_eq!(h.app.doc.model.objects[&part].grain_axis(), Some(DVec3::Y));
}

#[test]
fn project_materials_add_opens_settings_and_catalog_stock_can_be_used_as_a_brush() {
    let mut h = Harness::new();
    h.app.doc.display.face_style = benchup_core::FaceStyle::Materials;
    h.size.y = 1400.;
    let object = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::ONE);
    let stock = stock_settings::Stock {
        name: "Test oak".into(),
        ..Default::default()
    };
    let material_id = stock.id;
    let definition = stock.definition();
    h.app.general_settings.stock.wood.push(stock);
    h.app.general_settings.section = settings::Section::Colors;
    sidebar::set_section_open(&h.ctx, "settings/stock/wood", false);

    let output = h.frame(vec![], egui::Modifiers::NONE);
    let before = h.app.doc.model.clone();
    h.click(text_position(&output, tr!("design.add")));
    assert!(h.app.settings_open);
    assert_eq!(
        h.app.general_settings.section,
        settings::Section::StockPricing
    );
    assert_eq!(h.app.doc.model, before);
    assert!(!h.app.project.modified);
    assert_eq!(h.app.general_settings.stock.wood.len(), 1);

    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, tr!("stock_settings.add_wood_stock"));
    h.click(text_position(&output, tr!("stock_settings.search_wood")));
    h.frame(
        vec![egui::Event::Text("TeSt oak".into())],
        egui::Modifiers::NONE,
    );
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Test oak");
    assert_eq!(h.app.doc.model, before);
    assert_eq!(h.app.general_settings.catalog.search[0], "TeSt oak");
    h.click(text_position(&output, tr!("stock_settings.add_to_project")));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, tr!("stock_settings.in_project"));
    assert!(find_text_position(&output, tr!("stock_settings.add_to_project")).is_none());
    assert_eq!(h.app.doc.model.stock_materials[&material_id], definition);
    assert_eq!(h.app.doc.model.objects[&object].stock_material_id, None);

    h.app.settings_open = false;
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Test oak"));
    assert_eq!(h.app.active_material_brush(), Some(material_id));
    h.app.paint_stock_material(
        benchup_core::Ray {
            origin: DVec3::new(0.5, 0.5, 2.),
            direction: -DVec3::Z,
        },
        false,
        &h.ctx,
    );
    assert_eq!(
        h.app.doc.model.objects[&object].stock_material_id,
        Some(material_id)
    );
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.objects[&object].stock_material_id, None);
    h.app.undo(&h.ctx, true);
    assert_eq!(
        h.app.doc.model.objects[&object].stock_material_id,
        Some(material_id)
    );
}

#[test]
fn settings_finishing_editor_selects_products_for_defaults() {
    let mut h = Harness::new();
    h.size.y = 4000.;
    let product = finish_settings::Finish {
        name: "Golden oak".into(),
        ..Default::default()
    };
    let product_id = product.id;
    h.app.general_settings.stock.finishes = vec![
        product,
        finish_settings::Finish {
            name: "Clear topcoat".into(),
            finish_type: finish_settings::FinishType::Varnish,
            ..Default::default()
        },
    ];
    h.app.time_estimates.stain.enabled = true;
    h.app.general_settings.section = settings::Section::SurfaceTreatment;
    h.app.settings_open = true;
    // Let the newly opened settings modal complete its sizing pass.
    h.frame(vec![], egui::Modifiers::NONE);
    let before = h.app.doc.model.clone();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, tr!("time_estimates.finishing")));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, tr!("time_estimates.stain")));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "No product"));
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(
        vec![egui::Event::Text("GoLdEn STAIN".into())],
        egui::Modifiers::NONE,
    );
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Golden oak");
    assert!(!output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Clear topcoat")
    }));
    assert_eq!(
        h.app.doc.model, before,
        "Searching must not edit the document"
    );
    assert_eq!(h.app.time_estimates.stain.product_id, None);
    let filter_key = "settings/treatment/stain";
    assert_eq!(h.app.finish_product_filters[filter_key], "GoLdEn STAIN");
    h.key(Key::Enter);
    assert_eq!(h.app.time_estimates.stain.product_id, Some(product_id));
    assert_eq!(h.app.doc.model, before);
    assert!(!h.app.project.modified);

    // The selection follows the catalog ID through renames and removals.
    h.app.general_settings.stock.finishes[0].name = "Renamed stain".into();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Renamed stain");
    h.app.general_settings.stock.finishes.clear();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Unavailable product"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "No products match your search.");
    h.click(text_position(&output, "Clear"));
    assert!(h.app.finish_product_filters[filter_key].is_empty());
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "No product"));
    assert_eq!(h.app.time_estimates.stain.product_id, None);
    assert!(!h.app.project.modified);
}

#[test]
fn default_wood_stock_requires_confirmation_and_reports_a_complete_catalog() {
    let mut h = Harness::new();
    h.size = egui::vec2(1400., 1000.);
    h.app.settings_open = true;
    h.app.general_settings.section = settings::Section::StockPricing;
    h.app.general_settings.stock.initialize_wood_stock();
    let stock = &mut h.app.general_settings.stock;
    stock.wood.remove(1);
    stock.wood.pop();
    stock.wood[0].price = 12.5;
    let before = stock.clone();
    h.app.general_settings.catalog.search[0] = "Pine".into();
    let open = |h: &mut Harness| {
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let single = text_position(&output, tr!("stock_settings.add_wood_stock"));
        let defaults = text_position(&output, tr!("stock_settings.default_wood"));
        assert!(
            single.x < defaults.x && single.y > defaults.y,
            "{single:?} {defaults:?}"
        );
        h.click(defaults);
        h.frame(vec![], egui::Modifiers::NONE)
    };

    let output = open(&mut h);
    text_position(&output, tr!("stock_settings.default_wood_confirmation"));
    text_position(&output, "2×4");
    text_position(&output, "Western red cedar");
    text_position(&output, "38.1 × 88.9 × 2438.4");
    text_position(&output, "Add 2 items to the catalog?");
    assert_eq!(h.app.general_settings.stock, before);
    let cancel = text_position(&output, tr!("common.cancel"));
    assert!(text_position(&output, "Add 2 items").x < cancel.x);
    h.click(cancel);
    assert!(h.app.material_confirmation.is_none());
    assert_eq!(h.app.general_settings.stock, before);

    open(&mut h);
    h.key(Key::Escape);
    assert!(h.app.material_confirmation.is_none());
    assert!(h.app.settings_open);
    assert_eq!(h.app.general_settings.stock, before);

    let output = open(&mut h);
    h.click(text_position(&output, "Add 2 items"));
    assert!(h.app.material_confirmation.is_none());
    let complete = h.app.general_settings.stock.clone();
    assert_eq!(&complete.wood[..8], before.wood.as_slice());
    assert_eq!(complete.wood.len(), 10);
    assert_eq!(complete.wood[8].name, "2×4");
    assert_eq!(complete.wood[9].name, "Western red cedar");

    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "2 items added to the catalog");
    assert_eq!(h.app.general_settings.catalog.search[0], "Pine");
    assert_eq!(
        h.app.general_settings.catalog.selected[0],
        Some(before.wood[4].id)
    );
    h.time += 4.;
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, tr!("stock_settings.default_wood_complete"));
    assert!(find_text_position(&output, tr!("stock_settings.default_wood")).is_none());
    assert!(h.app.material_confirmation.is_none());
    assert!(h.app.settings_open);
    assert_eq!(h.app.general_settings.stock, complete);
    assert!(!h.app.project.modified);
}

#[test]
fn empty_wood_catalog_previews_all_defaults_in_catalog_units() {
    let mut h = Harness::new();
    h.app.open_material_settings(&h.ctx);
    let stock = &mut h.app.general_settings.stock;
    stock.wood.clear();
    stock.wood_defaults_initialized = true;
    stock.units = benchup_core::LengthUnit::Inches;
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(
        &output,
        tr!("stock_settings.add_default_wood_stock"),
    ));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Dimensions (in)");
    text_position(&output, "3.5 × 3.5 × 96");
    assert!(h.app.general_settings.stock.wood.is_empty());
    h.click(text_position(&output, "Add 10 items"));
    assert_eq!(h.app.general_settings.stock.wood_definitions().len(), 10);
    assert!(h.app.doc.model.stock_materials.is_empty());
    assert!(!h.app.project.modified);
}

#[test]
fn material_removal_warns_about_other_projects_and_requires_confirmation() {
    let mut h = Harness::new();
    let stock = stock_settings::Stock::default();
    let id = stock.id;
    h.app.general_settings.stock.wood.push(stock.clone());
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let object = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Board")
        .unwrap();
    h.app
        .doc
        .model
        .objects
        .get_mut(&object)
        .unwrap()
        .stock_material_id = Some(id);
    h.app.doc.name = "Cabinet".into();
    h.app.sync_stock_materials(&h.ctx);
    let cabinet = h.app.doc.clone();
    h.app.replace_project(Document::default(), None, &h.ctx);
    h.app.settings_open = true;
    h.app.general_settings.section = settings::Section::StockPricing;
    h.app.material_confirmation = Some(stock_settings::MaterialConfirmation::Remove(id));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Cabinet · 1 assigned object");
    h.click(text_position(&output, "Cancel"));
    assert!(h.app.material_confirmation.is_none());
    assert!(h.app.settings_open);
    assert_eq!(h.app.general_settings.stock.wood.len(), 1);
    h.app.material_confirmation = Some(stock_settings::MaterialConfirmation::Remove(id));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Remove material"));
    assert!(h.app.material_confirmation.is_none());
    assert!(h.app.general_settings.stock.wood.is_empty());
    h.app.replace_project(cabinet, None, &h.ctx);
    assert_eq!(h.app.doc.model.objects[&object].stock_material_id, Some(id));
    assert_eq!(h.app.doc.model.stock_materials[&id], stock.definition());

    // Settings can be opened from every section, so the confirmation must too.
    h.app.general_settings.stock.wood.push(stock);
    h.app.main_section = MainSection::CutList;
    h.app.material_confirmation = Some(stock_settings::MaterialConfirmation::Remove(id));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Cancel"));
    assert!(h.app.material_confirmation.is_none());
    assert_eq!(h.app.general_settings.stock.wood.len(), 1);
}

#[test]
fn push_pull_snaps_to_another_groups_edge_and_honors_preferences() {
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    let source = h
        .app
        .doc
        .model
        .make_object(&h.app.doc.model.selectable_entities(), false, "Source")
        .unwrap();
    let a = DVec3::new(5., 0., 2.5);
    let b = DVec3::new(5., 4., 2.5);
    let edge = h.app.doc.model.add_edge(a, b).unwrap();
    let target_group = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), false, "Target")
        .unwrap();
    h.app.doc.model.edit_context = Some(source);
    h.app.set_tool(Tool::PushPull);
    h.app.doc.snap_to_axes = false;
    h.app.begin_modeling(h.at(DVec3::new(2., 2., 0.)), &h.ctx);
    assert!(h.app.modeling.is_some());
    let target = a.lerp(b, 0.3); // Neither endpoint nor midpoint; off the pull axis.
    let at = h.at(target);
    h.app.update_modeling(at);
    let edit = h.app.modeling.as_ref().unwrap();
    assert_eq!(edit.snap.unwrap().kind, Inference::OnEdge);
    assert!((edit.value.abs() - 2.5).abs() < 1e-7);
    let preview = edit.preview.as_ref().unwrap();
    assert!(
        preview
            .vertices
            .values()
            .any(|v| (v.position.z - 2.5).abs() < 1e-7 && v.position.x <= 4.)
    );

    h.app.snap_to_edge = false;
    h.app.update_modeling(at);
    assert!(h.app.modeling.as_ref().unwrap().snap.is_none());
    h.app.snap_to_edge = true;
    h.app.doc.snap_to_geometry = false;
    h.app.update_modeling(at);
    assert!(h.app.modeling.as_ref().unwrap().snap.is_none());
    h.app.doc.snap_to_geometry = true;
    h.app.doc.model.hidden.insert(target_group);
    h.app.update_modeling(at);
    assert!(h.app.modeling.as_ref().unwrap().snap.is_none());
    h.app.doc.model.hidden.remove(&target_group);
    h.app.update_modeling(at);
    assert_eq!(
        h.app.modeling.as_ref().unwrap().snap.unwrap().kind,
        Inference::OnEdge
    );
    h.app.commit_modeling(&h.ctx);
    assert!(h.app.modeling.is_none());
    assert!(
        h.app
            .doc
            .model
            .vertices
            .values()
            .any(|v| (v.position.z - 2.5).abs() < 1e-7 && v.position.x <= 4.)
    );
    assert_eq!(h.app.doc.history.undo_label(), Some("Extrude"));
}

#[test]
fn push_pull_face_snapping_yields_to_typed_distances() {
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    let points = [
        DVec3::new(5., 0., 3.),
        DVec3::new(9., 0., 3.),
        DVec3::new(9., 4., 3.),
        DVec3::new(5., 4., 3.),
    ];
    for i in 0..4 {
        h.app
            .doc
            .model
            .add_edge(points[i], points[(i + 1) % 4])
            .unwrap();
    }
    h.app.set_tool(Tool::PushPull);
    h.app.begin_modeling(h.at(DVec3::new(2., 2., 0.)), &h.ctx);
    let at = h.at(DVec3::new(6.5, 1.5, 3.));
    h.app.update_modeling(at);
    assert_eq!(
        h.app.modeling.as_ref().unwrap().snap.unwrap().kind,
        Inference::OnFace
    );
    assert!((h.app.modeling.as_ref().unwrap().value.abs() - 3.).abs() < 1e-7);
    h.app.snap_to_face = false;
    h.app.update_modeling(at);
    assert!(h.app.modeling.as_ref().unwrap().snap.is_none());
    h.app.snap_to_face = true;
    h.app.length_input = "1m".into();
    h.app.update_modeling(at);
    assert!(h.app.modeling.as_ref().unwrap().snap.is_none());
    h.app.commit_modeling(&h.ctx);
    let cap = h.app.selected.iter().next().unwrap();
    assert!(
        h.app.doc.model.faces[cap]
            .vertices
            .iter()
            .all(|id| (h.app.doc.model.vertices[id].position.z - 1.).abs() < 1e-7)
    );
}

#[test]
fn system_information_opens_from_help_and_copies_the_report() {
    let mut h = Harness::new();
    let output = h.open_main_menu_section("Help");
    h.click(menu_text_position(&output, "System information"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let copy = text_position(&output, "Copy to clipboard");
    let copied = h.click(copy);
    let report = copied
        .platform_output
        .commands
        .iter()
        .find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .expect("copy button sends report to clipboard");
    assert!(report.contains(concat!("BenchUp ", env!("CARGO_PKG_VERSION"))));
    assert!(report.contains("Architecture:"));
    assert!(report.contains("Window:"));
    assert!(
        !report.contains(&h.app.doc.name),
        "diagnostics omit document names"
    );
}

#[test]
fn history_navigation_updates_model_and_clears_transient_selection() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let initial = app.doc.model.clone();
    for y in [0., 1., 2.] {
        let before = app.doc.model.clone();
        app.doc
            .model
            .add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X)
            .unwrap();
        app.finish_edit("Draw line", before, &ctx);
    }
    let latest = app.doc.model.clone();
    app.selected
        .insert(*app.doc.model.edges.keys().next().unwrap());
    app.navigate_history(&ctx, 0);
    assert_eq!(app.doc.model, initial);
    assert!(app.selected.is_empty());
    assert!(app.project.modified);
    assert_eq!(app.doc.history.position(), 0);
    app.navigate_history(&ctx, 3);
    assert_eq!(app.doc.model, latest);
    app.undo(&ctx, false);
    assert_eq!(app.doc.history.position(), 2);
    app.undo(&ctx, true);
    assert_eq!(app.doc.model, latest);
}

#[test]
fn history_hover_preview_leaves_document_history_and_dirty_state_unchanged() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let initial = app.doc.model.clone();
    for y in [0., 1.] {
        let before = app.doc.model.clone();
        app.doc.model.add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X).unwrap();
        app.finish_edit("Draw line", before, &ctx);
    }
    app.project.modified = false;
    let document = serde_json::to_string(&app.doc).unwrap();
    let dirty_since = app.dirty_since;
    app.preview_history(0);
    assert_eq!(app.history_preview.as_ref(), Some(&initial));
    assert_eq!(serde_json::to_string(&app.doc).unwrap(), document);
    assert_eq!(app.dirty_since, dirty_since);
    assert!(!app.project.modified);
    // Hovering the current state cancels the preview.
    app.preview_history(2);
    assert!(app.history_preview.is_none());
    app.preview_history(0);
    app.navigate_history(&ctx, 0);
    assert!(app.history_preview.is_none());
    assert_eq!(app.doc.model, initial);
    assert_eq!(app.doc.history.position(), 0);
    assert!(app.project.modified);
}

#[test]
fn text_leader_axis_locks_preserve_attachment_and_constrain_label_placement() {
    let anchor = DVec3::new(0.2, 0.3, 0.4);
    for (key, axis) in [
        (Key::ArrowRight, Axis::X),
        (Key::ArrowLeft, Axis::Y),
        (Key::ArrowUp, Axis::Z),
    ] {
        let mut h = Harness::new();
        h.app.set_tool(Tool::Text);
        h.app.measurement = Some(measurement_tools::Measurement {
            points: vec![anchor],
            ..Default::default()
        });
        let pos = h.at(anchor + DVec3::new(2., 3., 4.));
        h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
        h.key(key);
        assert_eq!(h.app.lock, Some(axis));
        let measurement = h.app.measurement.as_ref().unwrap();
        assert_eq!(measurement.points, vec![anchor]);
        assert!(measurement.offset.cross(axis.vector()).length() < 1e-7);
        h.key(Key::ArrowDown);
        assert_eq!(h.app.lock, None);
        h.app.update_text_pointer(pos);
        assert!(
            h.app
                .measurement
                .as_ref()
                .unwrap()
                .offset
                .cross(axis.vector())
                .length()
                > 1e-4
        );
    }
}

#[test]
fn tape_measure_and_protractor_pointer_respect_each_explicit_axis() {
    let origin = DVec3::new(0.2, 0.3, 0.4);
    for tool in [Tool::TapeMeasure, Tool::Protractor] {
        for (key, axis) in [
            (Key::ArrowRight, Axis::X),
            (Key::ArrowLeft, Axis::Y),
            (Key::ArrowUp, Axis::Z),
        ] {
            let mut h = Harness::new();
            h.app.set_tool(tool);
            h.app.measurement = Some(measurement_tools::Measurement {
                points: vec![origin],
                normal: DVec3::Z,
                ..Default::default()
            });
            let pos = h.at(origin + DVec3::new(2., 3., 4.));
            h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
            h.key(key);
            h.app.update_measurement(pos);
            let delta = h
                .app
                .snap
                .expect("axis-constrained measurement preview")
                .point
                - origin;
            assert!(delta.cross(axis.vector()).length() < 1e-7);
            assert_eq!(h.app.measurement.as_ref().unwrap().points, vec![origin]);
        }
    }
}

#[test]
fn push_pull_grid_steps_preserve_normal_and_yield_to_typed_distance() {
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    h.app.doc.display.grid_auto_size = false;
    h.app.doc.display.grid_spacing = 0.5;
    h.app.set_tool(Tool::PushPull);
    h.app.begin_modeling(h.at(DVec3::new(2., 2., 0.)), &h.ctx);
    let target = h.at(DVec3::new(2., 2., 1.37));
    h.app.update_modeling(target);
    let free = h.app.modeling.as_ref().unwrap().value;
    h.app.snap_to_grid = true;
    h.app.update_modeling(target);
    let edit = h.app.modeling.as_ref().unwrap();
    assert!((edit.value - (free / 0.5).round() * 0.5).abs() < 1e-7);
    assert!(edit.direction.cross(DVec3::Z).length() < 1e-7);
    h.app.snap_to_grid = false;
    h.app.update_modeling(target);
    assert!((h.app.modeling.as_ref().unwrap().value - free).abs() < 1e-7);
    h.app.snap_to_grid = true;
    h.app.length_input = "1.37m".into();
    h.app.update_modeling(target);
    let edit = h.app.modeling.as_ref().unwrap();
    assert!(
        edit.preview
            .as_ref()
            .unwrap()
            .vertices
            .values()
            .any(|v| (v.position.z - 1.37).abs() < 1e-7)
    );
}

#[test]
fn push_pull_axis_references_work_independently_of_object_snapping() {
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    h.app.set_tool(Tool::PushPull);
    h.app.begin_modeling(h.at(DVec3::new(2., 2., 0.)), &h.ctx);
    h.app.doc.snap_to_geometry = false;
    h.app.snap_to_edge = false;
    h.app.snap_to_face = false;
    h.app.doc.snap_to_axes = true;
    let target = h.at(DVec3::new(0., 0., 2.5));
    h.app.update_modeling(target);
    assert!(matches!(
        h.app.modeling.as_ref().unwrap().snap.unwrap().kind,
        Inference::OnAxis(Axis::Z) | Inference::Axis(Axis::Z)
    ));
    assert!((h.app.modeling.as_ref().unwrap().value.abs() - 2.5).abs() < 1e-6);
    h.app.doc.snap_to_axes = false;
    h.app.update_modeling(target);
    assert!(h.app.modeling.as_ref().unwrap().snap.is_none());
}

#[test]
fn move_hover_previews_the_anchor_used_by_first_click() {
    for (point, kind) in [
        (DVec3::new(2., 2., 0.), Inference::Endpoint),
        (DVec3::new(3., 2., 0.), Inference::OnEdge),
    ] {
        let mut h = Harness::new();
        h.app.doc.model.add_edge(DVec3::new(2., 2., 0.), DVec3::new(6., 2., 0.)).unwrap();
        h.app.tool = Tool::Move;
        h.app.doc.snap_to_geometry = true;
        h.app.snap_to_edge = true;
        let pos = h.at(point);
        h.app.update_pointer(pos);
        let snap = h.app.snap.expect("Move must preview an anchor before clicking");
        assert_eq!(snap.kind, kind);
        // An edge position is reconstructed from f32 screen coordinates.
        // Endpoints remain exact; continuous edge anchors round-trip to the cursor.
        assert!(h.at(snap.point).distance(pos) < 0.001);
        if kind == Inference::Endpoint {
            assert_eq!(snap.point, point);
        }
        assert!(h.app.modeling.is_none());
        h.app.begin_modeling(pos, &h.ctx);
        assert!(h.app.modeling.as_ref().unwrap().anchor.distance(snap.point) < 1e-7);
    }
}


#[test]
fn web_physical_control_keys_toggle_move_copy_and_allow_arrays() {
    for key in [Key::ControlLeft, Key::ControlRight] {
        let mut h = Harness::new();
        begin_move_copy(&mut h, false);
        // Return to Move before sending the browser's physical Ctrl key event.
        h.frame(vec![], egui::Modifiers::CTRL);
        h.frame(vec![], egui::Modifiers::NONE);
        assert!(!h.app.move_copy);
        h.frame(vec![egui::Event::Key {
            key, physical_key: Some(key), pressed: true, repeat: false,
            modifiers: egui::Modifiers::CTRL,
        }], egui::Modifiers::CTRL);
        assert!(h.app.move_copy);
        assert!(h.app.modeling.as_ref().unwrap().copy);
        h.frame(vec![egui::Event::Key {
            key, physical_key: Some(key), pressed: false, repeat: false,
            modifiers: egui::Modifiers::NONE,
        }], egui::Modifiers::NONE);
        assert!(h.app.move_copy);
        modeling_number(&mut h, "6");
        modeling_number(&mut h, "/5");
        assert_copy_positions(&h, &[0., 1.2, 2.4, 3.6, 4.8, 6.]);
        modeling_number(&mut h, "*5");
        assert_copy_positions(&h, &[0., 6., 12., 18., 24., 30.]);
    }
}

#[path = "image_tool_tests.rs"]
mod image_tool_tests;

#[test]
fn space_mouse_navigates_only_when_the_viewport_accepts_input() {
    let mut h = Harness::new();
    h.app.general_settings.space_mouse.enabled = false;
    h.frame(vec![], egui::Modifiers::NONE);
    let tilt = space_mouse::Axes { rotation: DVec3::new(0.5, 0., 0.5), ..Default::default() };

    // Disabled, inside a modal, or walking: the cap never moves the camera.
    let before = h.app.doc.camera.clone();
    h.app.space_mouse.inject(tilt, 0);
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, before);
    h.app.general_settings.space_mouse.enabled = true;
    h.app.space_mouse.inject(tilt, 0);
    h.app.settings_open = true;
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, before);
    h.app.settings_open = false;

    h.app.space_mouse.inject(tilt, 0);
    h.frame(vec![], egui::Modifiers::NONE);
    let moved = h.app.doc.camera.clone();
    assert!(moved.pitch > before.pitch);
    assert!(moved.yaw > before.yaw);
    assert!(h.app.doc.history.is_empty());

    // Releasing the cap stops navigation and unlocks the pivot.
    h.app.space_mouse.inject(space_mouse::Axes::default(), 0);
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, moved);
    assert!(h.app.space_mouse.pivot.is_none());
}

#[test]
fn space_mouse_fit_button_frames_the_model() {
    let mut h = Harness::new();
    h.app.general_settings.space_mouse.enabled = false;
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 0.), DVec3::new(10., -10., 0.),
        DVec3::new(10., 10., 0.), DVec3::new(-10., 10., 0.),
    ]);
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.doc.camera.target = DVec3::new(500., 0., 0.);
    h.app.general_settings.space_mouse.enabled = true;
    h.app.space_mouse.inject(space_mouse::Axes::default(), 1 << 1);
    h.frame(vec![], egui::Modifiers::NONE);
    let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
    let center = egui::pos2(h.app.viewport.center().x, (h.app.viewport.top() + rail.top()) * 0.5);
    assert!(h.at(DVec3::ZERO).distance(center) < 0.01);
}

#[test]
fn measurement_anchor_survives_hidden_dimensions_and_completed_measurements() {
    let mut h = Harness::new();
    h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.doc.display.dimensions = false;
    let endpoint = h.at(DVec3::ZERO);
    let pointer = endpoint + egui::vec2(2., 2.);
    for tool in [Tool::Dimensions, Tool::TapeMeasure, Tool::Protractor] {
        h.app.set_tool(tool);
        let output = h.frame(vec![egui::Event::PointerMoved(pointer)], egui::Modifiers::NONE);
        assert!(h.app.snap.unwrap().point.abs_diff_eq(DVec3::ZERO, 1e-8));
        assert!(has_anchor_ring(&output, endpoint), "{tool:?}");
    }

    h.app.doc.display.dimensions = true;
    h.app.set_tool(Tool::TapeMeasure);
    h.app.create_guides = false;
    h.click(endpoint);
    h.click(h.at(DVec3::X));
    assert!(h.app.measurement.as_ref().unwrap().complete);
    let output = h.frame(vec![egui::Event::PointerMoved(pointer)], egui::Modifiers::NONE);
    assert!(has_anchor_ring(&output, endpoint));
}

#[test]
fn free_dimension_placement_shows_the_anchor_at_the_pointer() {
    let mut h = Harness::new();
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.set_tool(Tool::Dimensions);
    h.app.snap_to_measurements = false;
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X));
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 2);

    let pointer = h.at(DVec3::Y);
    let output = h.frame(vec![egui::Event::PointerMoved(pointer)], egui::Modifiers::NONE);
    assert!(h.app.snap.is_none());
    assert!(has_anchor_ring(&output, pointer));
}

fn has_anchor_ring(output: &egui::FullOutput, point: Pos2) -> bool {
    output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Circle(circle)
            if circle.center.distance(point) < 0.01 && circle.radius == 4.
                && circle.stroke.width == 1.5)
    })
}

#[test]
fn protractor_automatically_keeps_a_persistent_selectable_undoable_dimension() {
    let mut h = Harness::new();
    h.app.create_guides = false;
    h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X * 4.).unwrap();
    h.app.doc.model.add_edge(DVec3::ZERO, DVec3::Y * 4.).unwrap();
    h.key(Key::A);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X * 4.));
    assert!(h.app.doc.model.dimensions.is_empty());
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 2);
    h.app.doc.display.dimensions = false;
    h.click(h.at(DVec3::Y * 4.));
    assert!(h.app.measurement.as_ref().unwrap().complete);
    let id = *h.app.doc.model.dimensions.keys().next().unwrap();
    assert_eq!(h.app.doc.model.dimensions[&id].angle(&h.app.doc.model), Some(90.));
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    assert!(h.app.doc.display.dimensions);
    assert!(h.app.project.modified);
    assert_eq!(h.app.measurement.as_ref().unwrap().dimension_id, Some(id));
    for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
    assert_eq!(h.app.doc.model.dimensions.len(), 1);
    h.key(Key::Escape);
    assert!(h.app.measurement.is_none());
    assert!(h.app.doc.model.dimensions.contains_key(&id));
    assert_eq!(h.app.doc.history.undo_label(), Some("Add angle dimension"));
    assert!(h.app.doc.model.guides.is_empty());
    let saved = Document::from_json(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    h.key(Key::Space);
    let label = h.app.doc.model.dimensions[&id].label_position(&h.app.doc.model);
    h.app.selected.clear();
    h.click(h.at(label));
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    h.key(Key::Delete);
    assert!(h.app.doc.model.dimensions.is_empty());
    assert!(h.app.doc.history.undo(&mut h.app.doc.model));
    assert!(h.app.doc.model.dimensions.contains_key(&id));
    h.app.replace_project(saved, None, &h.ctx);
    assert_eq!(h.app.doc.model.dimensions[&id].angle(&h.app.doc.model), Some(90.));
    assert!(h.app.measurement.is_none());
}

#[test]
fn protractor_automatically_keeps_precise_angles_and_adjusts_them_without_duplicates() {
    for create_guides in [false, true] {
        let mut h = Harness::new();
        h.app.set_tool(Tool::Protractor);
        h.app.create_guides = create_guides;
        h.app.measurement = Some(measurement_tools::Measurement {
            points: vec![DVec3::ZERO, DVec3::X * 4.],
            normal: DVec3::Z,
            ..Default::default()
        });
        h.app.length_input = "30".into();
        h.app.commit_measurement_value(&h.ctx);
        assert_eq!(h.app.doc.model.guides.len(), usize::from(create_guides));
        assert_eq!(h.app.doc.model.dimensions.len(), 1);
        let id = h.app.measurement.as_ref().unwrap().dimension_id.unwrap();
        assert!((h.app.doc.model.dimensions[&id].angle(&h.app.doc.model).unwrap() - 30.).abs() < 1e-8);
        assert_eq!(h.app.doc.history.undo_label(), Some("Add angle dimension"));
        assert!(h.app.measurement_precision_available());
        h.app.length_input = "60".into();
        h.app.commit_measurement_value(&h.ctx);
        assert_eq!(h.app.doc.model.dimensions.len(), 1);
        assert_eq!(h.app.measurement.as_ref().unwrap().dimension_id, Some(id));
        assert!((h.app.doc.model.dimensions[&id].angle(&h.app.doc.model).unwrap() - 60.).abs() < 1e-8);
        assert_eq!(h.app.doc.model.guides.len(), usize::from(create_guides));
        assert_eq!(h.app.doc.history.undo_label(), Some("Adjust angle dimension"));
        h.app.undo(&h.ctx, false);
        assert!((h.app.doc.model.dimensions[&id].angle(&h.app.doc.model).unwrap() - 30.).abs() < 1e-8);
        assert_eq!(h.app.doc.model.guides.len(), usize::from(create_guides));
        h.app.undo(&h.ctx, false);
        assert!(h.app.doc.model.dimensions.is_empty());
        assert!(h.app.doc.model.guides.is_empty());
    }
}

#[test]
fn cancelling_an_unfinished_angle_leaves_no_dimension() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Protractor);
    h.click(h.at(DVec3::ZERO));
    h.click(h.at(DVec3::X));
    h.key(Key::Escape);
    assert!(h.app.measurement.is_none());
    assert!(h.app.doc.model.dimensions.is_empty());
    assert!(h.app.doc.model.guides.is_empty());
    assert!(!h.app.project.modified);
}

#[test]
fn wood_glue_pointer_clicks_and_automatic_selection_record_one_edit_each() {
    let mut h = Harness::new();
    h.size.y = 2000.;
    h.app.doc.model = Model::default();
    let board = |model: &mut Model, x: f64| {
        let mut stock = Model::default();
        let points = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
        for i in 0..4 {
            stock.add_edge(points[i], points[(i + 1) % 4]).unwrap();
        }
        let entities = model.paste_entities(&stock, DVec3::X * x);
        let board = model.make_object(&entities, false, "Stock").unwrap();
        let face = *model.objects[&board].entities.iter().find(|id| model.faces.contains_key(id)).unwrap();
        (board, face)
    };
    let (a, face) = board(&mut h.app.doc.model, 0.);
    let (b, contact_face) = board(&mut h.app.doc.model, 0.5);
    h.app.doc.camera = Camera::default();
    h.app.set_tool(Tool::WoodGlue);
    h.frame(vec![], egui::Modifiers::NONE);
    let pos = h.at(DVec3::new(0.25, 0.5, 0.));
    let initial = h.app.doc.history.position();
    h.click(pos);
    assert!(h.app.doc.model.wood_glue.contains_key(&face));
    assert_eq!(h.app.doc.model.wood_glue_area(), 1.);
    assert_eq!(h.app.doc.history.position(), initial + 1);
    h.click(pos);
    assert!(!h.app.doc.model.wood_glue.contains_key(&face));
    assert_eq!(h.app.doc.model.wood_glue_area(), 0.);
    assert_eq!(h.app.doc.history.position(), initial + 2);
    assert_eq!(h.app.doc.history.undo_label(), Some("Remove wood glue"));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.wood_glue_area(), 1.);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model.wood_glue_area(), 0.);
    h.click(pos);
    assert_eq!(h.app.doc.model.wood_glue_area(), 1.);
    assert_eq!(h.app.doc.history.position(), initial + 3);
    h.app.set_tool(Tool::Select);
    h.app.selected = BTreeSet::from([a, b]);
    h.app.glue_selection(&h.ctx);
    assert_eq!(h.app.tool, Tool::Select);
    assert!((h.app.doc.model.wood_glue_area() - 1.0).abs() < 1e-9);
    h.app.glue_selection(&h.ctx);
    assert_eq!(h.app.doc.history.position(), initial + 4);
    // Clicking a face with automatic partial coverage also toggles it off,
    // even when the pointer is outside the coated contact patch.
    h.app.set_tool(Tool::WoodGlue);
    h.click(h.at(DVec3::new(1.25, 0.5, 0.)));
    assert!(!h.app.doc.model.wood_glue.contains_key(&contact_face));
    assert_eq!(h.app.doc.model.wood_glue_area(), 1.);
    assert_eq!(h.app.doc.history.position(), initial + 5);
    h.app.undo(&h.ctx, false);
    assert!((h.app.doc.model.wood_glue_area() - 1.0).abs() < 1e-9);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.wood_glue_area(), 1.);
}

#[test]
fn route_profiles_are_applied_and_removed_through_history() {
    for grouped in [false, true] {
        let mut h = Harness::new();
        let mut model = Model::default();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices)
            .unwrap()
            .normal;
        model.push_pull(face, 0.2 / normal.z).unwrap();
        let board = grouped.then(|| {
            model
                .make_object(&model.root_entities(), false, "Stock")
                .unwrap()
        });
        let edge_midpoints = [DVec3::new(0.5, 0., 0.2), DVec3::new(0., 0.5, 0.2)];
        let edges = edge_midpoints.map(|point| {
            model
                .edges
                .values()
                .find(|edge| {
                    let (a, b) = model.points(edge);
                    ((a + b) * 0.5).distance(point) < 1e-8
                })
                .unwrap()
                .id
        });
        let stock = model.vertices.clone();
        h.app.doc.model = model;
        h.app.inspector_width = 420.;
        h.size.y = 2000.;
        h.app.doc.camera = Camera {
            target: DVec3::new(0.5, 0.5, 0.1),
            distance: 3.,
            ..Default::default()
        };
        h.app.set_tool(Tool::Router);
        h.frame(vec![], egui::Modifiers::NONE);
        let inspector = h.frame(vec![], egui::Modifiers::NONE);
        text_position(&inspector, &tr!("router.router").to_uppercase());
        let initial = h.app.doc.history.position();
        let pos = h.at(edge_midpoints[0]);
        h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
        assert_eq!(h.app.hover, Some(edges[0]));
        assert_eq!(h.app.doc.history.position(), initial);
        h.click(pos);
        assert!(h.app.doc.model.routes.is_empty());
        assert_eq!(h.app.doc.model.edit_context, board);
        assert_eq!(h.app.selected, BTreeSet::from([edges[0]]));
        assert_eq!(h.app.tool, Tool::Select);
        assert_eq!(h.app.doc.history.position(), initial);
        // The first layout measures the expanded Router. The next paints at its scroll offset.
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(
            &output,
            benchup_core::router::Profile::Chamfer.label(),
        ));
        assert_eq!(
            h.app.doc.model.routes[&edges[0]].profile,
            benchup_core::router::Profile::Chamfer
        );
        assert_eq!(h.app.doc.history.position(), initial + 1);
        h.click(h.at(edge_midpoints[1]));
        assert!(!h.app.doc.model.routes.contains_key(&edges[1]));
        h.frame(vec![], egui::Modifiers::NONE);
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let roundover = benchup_core::router::Profile::Roundover.label();
        let card = text_position(&output, roundover);
        let before_hover = h.app.doc.model.clone();
        let rendered_revision = h.app.render_model.revision();
        let output = h.frame(vec![egui::Event::PointerMoved(card)], egui::Modifiers::NONE);
        assert_eq!(h.app.render_model.revision(), rendered_revision);
        assert_eq!(
            h.app.router.settings.profile,
            benchup_core::router::Profile::Chamfer
        );
        assert_eq!(h.app.doc.model, before_hover);
        assert_eq!(h.app.doc.history.position(), initial + 1);
        h.click(text_position(&output, roundover));
        assert_eq!(
            h.app.doc.model.routes[&edges[1]].profile,
            benchup_core::router::Profile::Roundover
        );
        assert_eq!(h.app.doc.history.position(), initial + 2);
        let viewport = h.app.viewport.center();
        h.frame(
            vec![egui::Event::PointerMoved(viewport)],
            egui::Modifiers::NONE,
        );
        assert_eq!(h.app.doc.model.vertices, stock);
        h.app.switch_main_section(MainSection::Shaping, &h.ctx);
        h.app.set_tool(Tool::Clean);
        h.frame(vec![], egui::Modifiers::NONE);
        h.click(h.at(edge_midpoints[0]));
        assert!(!h.app.doc.model.routes.contains_key(&edges[0]));
        assert!(h.app.doc.model.routes.contains_key(&edges[1]));
        assert_eq!(h.app.doc.history.position(), initial + 3);
        h.app.undo(&h.ctx, false);
        assert_eq!(
            h.app.doc.model.routes[&edges[0]].profile,
            benchup_core::router::Profile::Chamfer
        );
        h.app.undo(&h.ctx, true);
        assert!(!h.app.doc.model.routes.contains_key(&edges[0]));
        assert!(h.app.doc.model.evaluate_joinery().errors.is_empty());
        assert_eq!(h.app.doc.model.vertices, stock);
        if let Some(board) = board {
            assert!(h.app.doc.model.objects.contains_key(&board));
        }
    }
}

#[test]
fn selecting_loose_and_grouped_edges_preserves_collapsed_router_and_properties() {
    for grouped in [false, true] {
        let mut h = Harness::new();
        let mut model = Model::default();
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let owner = if grouped {
            model
                .make_object(&model.root_entities(), false, "Edge group")
                .unwrap()
        } else {
            edge
        };
        h.app.doc.model = model;
        h.app.doc.camera = Camera {
            target: DVec3::X * 0.5,
            distance: 3.,
            ..Default::default()
        };
        h.app.set_tool(Tool::Select);
        h.app.inspector = false;
        sidebar::set_section_open(&h.ctx, "entity_info", false);
        sidebar::set_section_open(&h.ctx, "router", false);
        h.frame(vec![], egui::Modifiers::NONE);
        let before = h.app.doc.model.clone();
        h.click(h.at(DVec3::X * 0.5));
        h.frame(vec![], egui::Modifiers::NONE);
        assert_eq!(h.app.tool, Tool::Select);
        assert!(!h.app.inspector);
        assert_eq!(h.app.selected, BTreeSet::from([owner]));
        assert_eq!(h.app.doc.model, before);
        assert!(h.app.doc.history.is_empty());
        let _ = h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
            assert_eq!(
                sidebar::restored_header_open(ui, "entity_info", false),
                Some(false)
            );
            assert_eq!(
                sidebar::restored_header_open(ui, "router", false),
                Some(false)
            );
        });
    }
}


#[test]
fn design_routing_preserves_stock_selection_and_protects_the_profile() {
    for grouped in [false, true] {
        let mut h = Harness::new();
        let mut model = Model::default();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices)
            .unwrap()
            .normal;
        model.push_pull(face, 0.2 / normal.z).unwrap();
        let group = grouped.then(|| {
            model
                .make_object(&model.root_entities(), false, "Stock")
                .unwrap()
        });
        let edge = model
            .edges
            .values()
            .find(|edge| {
                let (a, b) = model.points(edge);
                ((a + b) * 0.5).distance(DVec3::new(0.5, 0., 0.2)) < 1e-8
            })
            .unwrap()
            .id;
        let top = model
            .faces
            .values()
            .find(|face| {
                face.vertices
                    .iter()
                    .all(|id| (model.vertices[id].position.z - 0.2).abs() < 1e-8)
            })
            .unwrap()
            .id;
        model.routes.insert(
            edge,
            benchup_core::router::Settings {
                profile: benchup_core::router::Profile::Roundover,
                width: 0.08,
                ..Default::default()
            },
        );
        h.app.doc.model = model;
        h.app.doc.camera = Camera {
            target: DVec3::new(0.5, 0.5, 0.1),
            distance: 3.,
            ..Default::default()
        };
        h.app.set_tool(Tool::Select);
        h.frame(vec![], egui::Modifiers::NONE);
        let stock = h.app.doc.model.clone();
        h.click(h.at(DVec3::new(0.5, 0.5, 0.2)));
        assert_eq!(h.app.selected, BTreeSet::from([group.unwrap_or(top)]));
        let rendered = h.app.render_model.shared();
        let selected = rendered.routing_appearance.selection_entities(&h.app.selected);
        let visible = rendered.expand_entities(&selected);
        assert!(visible.iter().any(|id| rendered.faces.contains_key(id)));
        assert_eq!(h.app.doc.model, stock);

        let evaluation = h.app.doc.model.evaluate_joinery();
        assert!(evaluation.errors.is_empty(), "{:?}", evaluation.errors);
        let machined = &evaluation.model;
        let cut = &machined.routing_appearance;
        let point_and_normal = cut.faces.iter().filter_map(|id| {
            let face = &machined.faces[id];
            let triangle = machined.face_triangles(face).into_iter().next()?;
            let point = triangle.into_iter().sum::<DVec3>() / 3.;
            let normal = benchup_core::faces::plane(machined, &face.vertices)?.normal;
            Some((point, normal))
        }).max_by(|(_, a), (_, b)| {
            let front_and_above = DVec3::new(0., -1., 1.);
            a.dot(front_and_above).total_cmp(&b.dot(front_and_above))
        }).unwrap();
        let (profile, normal) = point_and_normal;
        h.app.doc.camera = Camera {
            target: profile,
            distance: 0.15,
            yaw: normal.y.atan2(normal.x),
            pitch: normal.z.asin(),
            ..Default::default()
        };
        h.app.selected.clear();
        for context in std::iter::once(None).chain(group.map(Some)) {
            if let Some(board) = context {
                h.app.enter_object(board, &h.ctx);
            }
            h.time += 1.;
            h.frame(vec![], egui::Modifiers::NONE);
            let position = h.at(profile);
            let pixel = dv(position - h.app.viewport.min);
            let size = dv(h.app.viewport.size());
            let hit = h.app.pick_viewport_hit(pixel, size, true).unwrap();
            assert!(h.app.protected_machining_hit(hit), "profile hit resolved to {}", hit.primitive);
            h.click(position);
            assert_eq!(h.app.doc.model.edit_context, context);
            assert!(h.app.selected.is_empty());
            assert!(h.app.doc.history.is_empty());
        }
    }
}

#[test]
fn view_menu_localizes_display_options_and_toggles_selected_dimensions_without_model_edits() {
    struct ResetLanguage;
    impl Drop for ResetLanguage {
        fn drop(&mut self) {
            benchup_core::i18n::set_language("en");
        }
    }
    let _reset = ResetLanguage;
    let mut h = Harness::new();
    for (language, view, wireframe, selection) in [
        ("en_US", "View", "Wireframe other objects while moving", "Show Dimensions on Selection"),
        ("zh_CN", "视图", "移动时以线框形式显示其他对象", "显示所选对象的尺寸"),
        ("pt_BR", "Visualizar", "Exibir outros objetos em aramado ao mover", "Mostrar dimensões da seleção"),
        ("fr_FR", "Affichage", "Autres objets en filaire pendant le déplacement", "Afficher les dimensions de la sélection"),
        ("it_IT", "Vista", "Wireframe per gli altri oggetti durante lo spostamento", "Mostra le dimensioni della selezione"),
        ("vi_VN", "Xem", "Hiển thị khung dây cho đối tượng khác khi di chuyển", "Hiện kích thước của vùng chọn"),
        ("es_419", "Vista", "Estructura alámbrica de otros objetos al mover", "Mostrar dimensiones de la selección"),
        ("en_US", "View", "Wireframe other objects while moving", "Show Dimensions on Selection"),
    ] {
        h.app.general_settings.language = language.into();
        benchup_core::i18n::set_language(language);
        let before = h.app.doc.display.selected_dimensions;
        let output = h.open_main_menu_section(view);
        menu_text_position(&output, wireframe);
        menu_text_position(&output, tr!("sidebar.placed_dimensions"));
        menu_text_position(&output, tr!("sidebar.floating_dimension_input"));
        h.click(menu_text_position(&output, selection));
        h.key(Key::Escape);
        assert_eq!(h.app.doc.display.selected_dimensions, !before);
        assert!(!h.app.project.modified);
        assert!(h.app.doc.history.is_empty());
    }
}

#[test]
fn selected_dimensions_measure_geometry_in_design_only() {
    let mut h = Harness::new();
    let face = properties_outline(&mut h.app.doc.model, &[
        DVec3::ZERO, DVec3::X * 3., DVec3::new(3., 5., 0.), DVec3::Y * 5.,
    ]);
    let edge = h.app.doc.model.edges.values()
        .find(|edge| (h.app.doc.model.edge_length(edge) - 3.).abs() < 1e-7)
        .unwrap()
        .id;
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.doc.display.units.precision.length = Some(2);
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
    h.app.doc.camera.fit(h.app.doc.model.bounds(), dv(rect.size()));
    let render = |h: &mut Harness| {
        h.ctx.run_test_ui(
            egui::RawInput { screen_rect: Some(rect), ..Default::default() },
            |ui| h.app.paint_scene(ui, rect),
        )
    };
    h.app.selected = BTreeSet::from([edge]);
    let output = render(&mut h);
    text_position(&output, "3.00 m");
    assert!(find_text_position(&output, "5.00 m").is_none());

    h.app.selected = BTreeSet::from([face]);
    let output = render(&mut h);
    text_position(&output, "3.00 m");
    text_position(&output, "5.00 m");

    h.app.main_section = MainSection::Shaping;
    assert!(find_text_position(&render(&mut h), "3.00 m").is_none());
    h.app.main_section = MainSection::Design;
    h.app.doc.display.selected_dimensions = false;
    assert!(find_text_position(&render(&mut h), "3.00 m").is_none());
    h.app.doc.display.selected_dimensions = true;
    h.app.selected.clear();
    assert!(find_text_position(&render(&mut h), "3.00 m").is_none());
    assert!(h.app.doc.model.dimensions.is_empty());
    assert!(h.app.doc.history.is_empty());
    assert!(!h.app.project.modified);
}

#[test]
fn selected_part_dimensions_measure_world_axes_even_in_top_view() {
    let mut h = Harness::new();
    h.app.doc.display.selected_dimensions = true;
    let part = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(3., 5., 2.));
    h.app.selected = BTreeSet::from([part]);
    h.app.doc.model.rotate_selection(&h.app.selected, DVec3::ZERO, DVec3::Z, 19.).unwrap();
    h.app.doc.camera.projection = benchup_core::Projection::Parallel;
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.doc.display.units.precision.length = Some(2);
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
    h.app.doc.camera.fit(h.app.doc.model.bounds(), dv(rect.size()));
    let output = h.ctx.run_test_ui(
        egui::RawInput { screen_rect: Some(rect), ..Default::default() },
        |ui| h.app.paint_scene(ui, rect),
    );
    for length in ["4.46 m", "5.70 m", "2.00 m"] {
        text_position(&output, length);
    }
    assert!(h.app.doc.model.dimensions.is_empty());
}

#[test]
fn selected_diagonal_edge_dimensions_stay_visible_in_front_of_covering_faces() {
    let mut h = Harness::new();
    h.app.doc.display.selected_dimensions = true;
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::new(3., 4., 0.)).unwrap();
    properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-10., -10., 1.),
        DVec3::new(10., -10., 1.),
        DVec3::new(10., 10., 1.),
        DVec3::new(-10., 10., 1.),
    ]);
    h.app.selected = BTreeSet::from([edge]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.doc.display.units.precision.length = Some(2);
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
    h.app.doc.camera.fit(h.app.doc.model.bounds(), dv(rect.size()));
    let output = h.ctx.run_test_ui(
        egui::RawInput { screen_rect: Some(rect), ..Default::default() },
        |ui| h.app.paint_scene(ui, rect),
    );
    text_position(&output, "3.00 m");
    text_position(&output, "4.00 m");
    assert!(find_text_position(&output, "5.00 m").is_none());
}

#[test]
fn cursor_orbit_origin_pivots_on_the_surface_under_the_pointer() {
    let mut h = Harness::new();
    let square = [DVec3::ZERO, DVec3::X * 4., DVec3::new(4., 4., 0.), DVec3::Y * 4., DVec3::ZERO];
    h.app.doc.model.draw_polyline(&square, false).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.orbit_origin = sidebar::OrbitOrigin::Cursor;
    let target = DVec3::new(1., 1., 0.);
    let pivot = h.app.orbit_center_at(Some(h.at(target)));
    assert!(pivot.distance(target) < 1e-3, "{pivot:?}");
    // Over empty space, or with no pointer (the compass), it falls back to the visible model center.
    h.app.orbit_origin = sidebar::OrbitOrigin::VisibleModel;
    let fallback = h.app.orbit_center();
    h.app.orbit_origin = sidebar::OrbitOrigin::Cursor;
    assert_eq!(h.app.orbit_center_at(None), fallback);
    assert_eq!(h.app.orbit_center_at(Some(h.at(DVec3::new(40., 40., 0.)))), fallback);
}

#[test]
fn orbit_origin_choices_use_current_project_and_selection() {
    let mut h = Harness::new();
    let edge = h.app.doc.model.add_edge(DVec3::X * 2., DVec3::X * 4.).unwrap();
    h.app.doc.model.add_edge(DVec3::X * 10., DVec3::X * 12.).unwrap();
    h.app.doc.camera.target = DVec3::new(20., 30., 40.);
    h.app.orbit_origin = sidebar::OrbitOrigin::World;
    assert_eq!(h.app.orbit_center(), DVec3::ZERO);
    h.app.orbit_origin = sidebar::OrbitOrigin::View;
    assert_eq!(h.app.orbit_center(), h.app.doc.camera.target);
    h.app.orbit_origin = sidebar::OrbitOrigin::Focused;
    assert_eq!(h.app.orbit_center(), h.app.doc.camera.target);
    h.app.doc.orbit_focus = Some(DVec3::new(4., 5., 6.));
    assert_eq!(h.app.orbit_center(), DVec3::new(4., 5., 6.));
    let saved = serde_json::to_string(&h.app.doc).unwrap();
    let restored: Document = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.orbit_focus, h.app.doc.orbit_focus);
    let mut legacy = serde_json::to_value(&h.app.doc).unwrap();
    legacy.as_object_mut().unwrap().remove("orbit_focus");
    let restored: Document = serde_json::from_value(legacy).unwrap();
    assert_eq!(restored.orbit_focus, None);
    assert_eq!(Document::default().orbit_focus, None);
    h.app.orbit_origin = sidebar::OrbitOrigin::Selection;
    assert_eq!(h.app.orbit_center(), DVec3::X * 7.);
    h.app.selected.insert(edge);
    assert_eq!(h.app.orbit_center(), DVec3::X * 3.);
    h.app.orbit_origin = sidebar::OrbitOrigin::VisibleModel;
    assert_eq!(h.app.orbit_center(), DVec3::X * 7.);
}


fn shaping_profiles_document() -> Document {
    use benchup_core::router::{Profile, Settings};
    let mut doc = Document::default();
    doc.display.grain_direction = true;
    doc.display.axes = false;
    doc.display.grid = false;
    doc.camera = Camera {
        target: DVec3::new(0.51, 0.075, 0.38),
        distance: 1.65,
        yaw: -1.3,
        pitch: 0.39,
        projection: benchup_core::Projection::Parallel,
        ..Default::default()
    };
    let profiles = Profile::ALL.into_iter().filter(|&p| p != Profile::None);
    for (i, profile) in profiles.enumerate() {
        let min = DVec3::new((i % 2) as f64 * 0.56, 0., (3. - (i / 2) as f64) * 0.22);
        let max = min + DVec3::new(0.46, 0.15, 0.1);
        let board = ui_solid_box(&mut doc.model, min, max);
        doc.model.set_grain_direction(board, Some(DVec3::X)).unwrap();
        let midpoint = DVec3::new(min.x + 0.23, min.y, max.z);
        let edge = doc.model.edges.values().find(|edge| {
            let (a, b) = doc.model.points(edge);
            ((a + b) * 0.5).distance(midpoint) < 1e-8
        }).unwrap().id;
        doc.model.routes.insert(edge, Settings {
            profile, width: 0.045, depth: 0.027, offset: 0.018, ..Default::default()
        });
    }
    doc
}

#[test]
fn design_and_shaping_keep_colors_in_both_shaded_face_styles() {
    use benchup_core::FaceStyle;

    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let size = DVec3::new(0.46, 0.15, 0.1);
    let tinted = ui_solid_box(model, DVec3::ZERO, size);
    let partly_painted = ui_solid_box(model, DVec3::Y, DVec3::Y + size);
    let unassigned = ui_solid_box(model, DVec3::Y * 2., DVec3::Y * 2. + size);
    let material = benchup_core::MaterialId::new_v4();
    for id in [tinted, partly_painted] {
        model.objects.get_mut(&id).unwrap().stock_material_id = Some(material);
    }
    let tint = [123, 83, 56];
    let paint = [23, 87, 213];
    let face = |model: &Model, part| {
        *model.objects[&part]
            .entities
            .iter()
            .find(|id| model.faces.contains_key(id))
            .unwrap()
    };
    let samples = [
        (face(model, tinted), tint, true),
        (face(model, partly_painted), paint, false),
        (face(model, unassigned), tint, false),
    ];
    for part in [tinted, unassigned] {
        for &id in &model.objects[&part].entities {
            if model.faces.contains_key(&id) {
                model.face_colors.insert(id, tint);
            }
        }
    }
    model.face_colors.insert(samples[1].0, paint);

    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    h.app.viewport = rect;
    for stage in [MainSection::Design, MainSection::Shaping] {
        h.app.switch_main_section(stage, &h.ctx);
        assert_eq!(h.app.main_section, stage);
        for face_style in [FaceStyle::Materials, FaceStyle::Shaded] {
            h.app.doc.display.face_style = face_style;
            let raw = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
            let _ = h.ctx.run_test_ui(raw, |ui| h.app.paint_scene(ui, rect));
            let model = h.app.render_model.shared();
            let key = h.app.scene_cache.key.as_ref().unwrap();
            assert_eq!(key.display.face_style, face_style);
            let mut materials = surface_appearance::Materials::new(
                &model,
                &h.app.entity_cache,
                key.surface_catalog.as_deref(),
            );
            for (face, expected_color, textured) in samples {
                let (finish, color) = materials.appearance(face, &key.display, true);
                assert_eq!(color, Some(expected_color));
                if textured && face_style == FaceStyle::Materials {
                    assert!(finish.is_some_and(|material| material.params[0] > 0));
                } else {
                    assert!(finish.is_none());
                }
            }
        }
    }
}

#[test]
fn machined_faces_keep_their_stock_material_across_stages() {
    let mut h = Harness::new();
    h.app.doc = shaping_profiles_document();
    let paint = [123, 83, 56];
    let material = benchup_core::MaterialId::new_v4();
    for object in h.app.doc.model.objects.values_mut() {
        object.stock_material_id = Some(material);
    }
    for &face in h.app.doc.model.faces.keys() {
        h.app.doc.model.face_colors.insert(face, paint);
    }
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    h.app.viewport = rect;
    for stage in [MainSection::Shaping, MainSection::Design, MainSection::Joinery, MainSection::Shaping] {
        h.app.switch_main_section(stage, &h.ctx);
        let _ = h.ctx.run_test_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ui| {
            h.app.paint_scene(ui, rect);
        });
        let model = h.app.render_model.shared();
        let key = h.app.scene_cache.key.as_ref().unwrap();
        assert!(!model.routing_appearance.faces.is_empty());
        let mut materials = surface_appearance::Materials::new(&model, &h.app.render_entity_cache, key.surface_catalog.as_deref());
        for &face in model.faces.keys() {
            let (finish, color) = materials.appearance(face, &key.display, true);
            assert_eq!(color, Some(paint));
            assert!(finish.is_some_and(|material| material.params[0] > 0));
        }
    }
}

#[test]
fn shaping_grain_marks_skip_cut_faces_for_every_profile() {
    let doc = shaping_profiles_document();
    let evaluated = doc.model.evaluate_joinery();
    assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
    let model = evaluated.model;
    let mut cache = renderer::FaceCache::default();
    cache.update(&model);
    let axes = model.objects.keys().map(|&id| (id, DVec3::X)).collect();
    let (cut, stock): (Vec<_>, Vec<_>) = model.faces.values().map(|face| renderer::FaceDraw {
        face,
        cached: cache.get(face.id),
        color: Color32::WHITE,
        surface: None,
        smooth: None,
        shadow: None,
    }).partition(|draw| model.routing_appearance.faces.contains(&draw.face.id));
    assert!(!cut.is_empty());
    for preview in [false, true] {
        let mut display = doc.display.clone();
        display.grain_direction = !preview;
        let empty = Default::default();
        let directions = if preview { &axes } else { &empty };
        let marks = |faces: &[renderer::FaceDraw<'_>]| {
            let mut mesh = renderer::Mesh::new(&doc.camera, DVec2::new(1200., 800.));
            mesh.draw_faces(faces);
            grain_direction::paint(&mut mesh, &model, faces, &display, directions);
            mesh.stroke_triangles()
        };
        assert!(marks(&cut).is_empty());
        assert!(!marks(&stock).is_empty());
    }
}

#[test]
fn shaping_preview_and_applied_profiles_keep_end_boundaries_and_silhouettes() {
    let doc = shaping_profiles_document();
    let (&roundover, _) = doc.model.routes.iter().find(|(_, settings)| {
        settings.profile == benchup_core::router::Profile::Roundover
    }).unwrap();
    let (start, end) = doc.model.points(&doc.model.edges[&roundover]);
    let end_x = start.x.max(end.x);
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    for preview in [true, false] {
        let mut h = Harness::new();
        h.app.doc = doc.clone();
        if preview {
            h.app.history_preview = Some(doc.model.clone());
            h.app.doc.model.routes.clear();
        }
        h.app.doc.display.hidden_geometry = true;
        h.app.doc.display.profiles = true;
        h.app.viewport = rect;
        let _ = h.ctx.run_test_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ui| {
            h.app.paint_scene(ui, rect);
        });
        let model = h.app.render_model.shared();
        let cut = &model.routing_appearance;
        assert_eq!(cut.edge_controls.len(), doc.model.routes.len());
        assert!(!cut.faces.is_empty() && !cut.edges.is_empty());
        let outlines = display_scene::profile_edges(
            &model, &doc.camera, &h.app.render_face_cache, &h.app.render_entity_cache, &h.app.doc.display,
        );
        let strokes: BTreeSet<_> = renderer::stroke_edges(&model).map(|e| e.id).collect();
        assert!(outlines.is_subset(&strokes));
        assert_eq!(strokes.intersection(&cut.edges).copied().collect::<BTreeSet<_>>(),
            cut.sharp_edges.union(&cut.smooth_edges).copied().collect::<BTreeSet<_>>());
        assert!(cut.sharp_edges.iter().any(|id| {
            let (a, b) = model.points(&model.edges[id]);
            cut.sources[id] == roundover && [a, b].iter().all(|p| (p.x - end_x).abs() < 1e-7)
        }), "the shaped end of the roundover should keep its outline");

        let seam = cut.smooth_edges.iter().find(|&&id| cut.sources[&id] == roundover).unwrap();
        let edge = &model.edges[seam];
        let faces = &h.app.render_face_cache;
        let &[first, second] = faces.adjacent_faces(edge.a, edge.b) else {
            panic!("a smooth seam should have two neighbors");
        };
        let first = faces.get(first).winding_normal;
        let second = faces.get(second).winding_normal;
        let mut display = h.app.doc.display.clone();
        display.profiles = false;
        let visible = |toward_eye| display_scene::edge_is_profile(
            &model, edge, toward_eye, faces, &h.app.render_entity_cache, &display,
        );
        assert!(!visible(first + second), "hide a joint between two front-facing facets");
        assert!(visible(first - second), "ink the seam when it forms the silhouette");

        for &id in strokes.difference(&cut.edges) {
            let (a, b) = model.points(&model.edges[&id]);
            let (start, end) = doc.model.points(&doc.model.edges[&cut.sources[&id]]);
            let axis = (end - start).normalize();
            assert!([a, b].iter().all(|&p| (p - start).cross(axis).length() < 1e-7));
        }
    }
}

#[test]
fn precision_routed_edge_selection_shows_only_original_endpoints() {
    let mut h = Harness::new();
    let mut model = Model::default();
    let face = properties_outline(&mut model, &[DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y]);
    let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices).unwrap().normal;
    model.push_pull(face, 0.2 / normal.z).unwrap();
    let edge = *model.edges.keys().next().unwrap();
    let (a, b) = model.points(&model.edges[&edge]);
    model.routes.insert(edge, benchup_core::router::Settings {
        profile: benchup_core::router::Profile::Roundover, ..Default::default()
    });
    h.app.doc.model = model;
    h.app.doc.display.axes = false;
    h.app.doc.display.grid = false;
    h.app.doc.camera = Camera { target: DVec3::new(0.5, 0.5, 0.1), distance: 3., ..Default::default() };
    h.app.set_tool(Tool::Select);
    h.app.main_section = MainSection::Shaping;
    h.app.selected = BTreeSet::from([edge]);
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    h.app.viewport = rect;
    let output = h.ctx.run_test_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ui| {
        h.app.paint_scene(ui, rect);
    });
    fn handles(shape: &egui::Shape, points: &mut Vec<Pos2>) {
        match shape {
            egui::Shape::Circle(circle) if circle.radius == 3. && circle.fill != Color32::TRANSPARENT => points.push(circle.center),
            egui::Shape::Vec(shapes) => { for shape in shapes { handles(shape, points); } }
            _ => {}
        }
    }
    let mut points = Vec::new();
    for shape in &output.shapes { handles(&shape.shape, &mut points); }
    assert_eq!(points.len(), 2);
    for (actual, source) in points.into_iter().zip([a, b]) {
        let expected = rect.min + pv(h.app.doc.camera.project(source, dv(rect.size())).unwrap());
        assert!(actual.distance(expected) < 0.01);
    }
    let rendered = h.app.render_model.shared();
    assert!(!rendered.routing_appearance.faces.is_empty());
    assert!(rendered.routing_appearance.faces.iter().all(|id| rendered.faces.contains_key(id)));
}

#[test]
fn focus_picker_highlights_like_pointer_without_selecting() {
    let mut h = Harness::new();
    let face = properties_outline(&mut h.app.doc.model, &[
        DVec3::new(-2., -2., 0.), DVec3::new(2., -2., 0.),
        DVec3::new(2., 2., 0.), DVec3::new(-2., 2., 0.),
    ]);
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    let pos = h.at(DVec3::ZERO);
    h.app.set_tool(Tool::Select);
    h.app.update_pointer(pos);
    let pointer_hover = h.app.hover;
    assert_eq!(pointer_hover, Some(face));
    h.app.set_tool(Tool::Orbit);
    h.app.setting_orbit_focus = true;
    h.app.update_pointer(pos);
    assert_eq!(h.app.hover, pointer_hover);
    assert!(h.app.selected.is_empty());
    h.app.setting_orbit_focus = false;
    h.app.update_pointer(pos);
    assert_eq!(h.app.hover, None);
}

fn orbit_key_event(pressed: bool, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::Key {
        key: Key::V,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }];
    if pressed {
        events.push(egui::Event::Text(if modifiers.shift { "V" } else { "v" }.into()));
    }
    events
}

#[test]
fn holding_v_orbits_and_pans_from_any_tool_without_clicking() {
    for tool in [Tool::Select, Tool::Move, Tool::PushPull, Tool::Line, Tool::TapeMeasure, Tool::Erase] {
        for shift in [false, true] {
            let modifiers = if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
            let mut h = Harness::new();
            h.app.set_tool(tool);
            let start = h.app.viewport.center();
            h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
            let before = h.app.doc.camera.clone();
            h.frame(orbit_key_event(true, modifiers), modifiers);
            assert!(h.app.navigating(), "{tool:?}");
            assert_eq!(h.app.doc.camera, before);
            // The key stays held across frames without further key events.
            h.frame(vec![], modifiers);
            let end = start + egui::vec2(12., 8.);
            h.frame(vec![egui::Event::PointerMoved(end)], modifiers);
            let mut expected = before.clone();
            if shift {
                expected.pan(DVec2::new(12., 8.), h.app.viewport.height() as f64);
            } else {
                expected.orbit_around(DVec2::new(12., 8.), DVec3::ZERO);
            }
            assert_eq!(h.app.doc.camera, expected, "{tool:?} shift={shift}");
            assert_eq!(h.app.tool, tool);
            assert!(h.app.length_input.is_empty());
            assert!(h.app.gesture.is_none());

            h.frame(orbit_key_event(false, modifiers), modifiers);
            assert!(!h.app.navigating());
            assert_eq!(h.app.tool, tool, "Releasing V must resume the previous tool");
            h.frame(vec![egui::Event::PointerMoved(end + egui::vec2(6., 4.))], egui::Modifiers::NONE);
            assert_eq!(h.app.doc.camera, expected);
        }
    }
}

#[test]
fn the_floating_object_panel_requires_a_design_object_selection() {
    for (stage, object, expected) in [
        (MainSection::Design, true, true),
        (MainSection::Design, false, false),
        (MainSection::Joinery, true, false),
        (MainSection::Shaping, true, false),
    ] {
        let mut h = Harness::new();
        let part = ui_solid_box(&mut h.app.doc.model, DVec3::splat(-10.), DVec3::splat(10.));
        h.app.main_section = stage;
        h.app.selected = if object {
            BTreeSet::from([part])
        } else {
            BTreeSet::from([*h.app.doc.model.edges.keys().next().unwrap()])
        };
        h.frame(vec![], egui::Modifiers::NONE);
        h.frame(vec![], egui::Modifiers::NONE);
        let layer = selection_toolbar::layer_id();
        let visible = h.ctx.memory(|memory| memory.area_rect(layer.id))
            .is_some_and(|area| h.ctx.layer_id_at(area.center()) == Some(layer));
        assert_eq!(visible, expected, "{stage:?}, object={object}");
    }
}

#[test]
fn holding_v_navigates_across_the_selection_toolbar() {
    for modifiers in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
        let mut h = Harness::new();
        let part = ui_solid_box(
            &mut h.app.doc.model,
            DVec3::splat(-10.),
            DVec3::splat(10.),
        );
        h.app.selected = BTreeSet::from([part]);
        h.frame(vec![], modifiers);
        h.frame(vec![], modifiers);

        let layer = selection_toolbar::layer_id();
        let toolbar = h.ctx.memory(|memory| memory.area_rect(layer.id)).unwrap();
        let end = toolbar.left_center() + egui::vec2(8., 0.);
        let start = end - egui::vec2(12., 0.);
        assert_eq!(h.ctx.layer_id_at(end), Some(layer));
        assert_ne!(h.ctx.layer_id_at(start), Some(layer));

        h.frame(vec![egui::Event::PointerMoved(start)], modifiers);
        let before = h.app.doc.camera.clone();
        let canvas_frame = h.frame(orbit_key_event(true, modifiers), modifiers);
        let toolbar_frame = h.frame(vec![egui::Event::PointerMoved(end)], modifiers);
        assert_eq!(canvas_frame.platform_output.cursor_icon, egui::CursorIcon::None);
        assert_eq!(toolbar_frame.platform_output.cursor_icon, egui::CursorIcon::None);

        let mut expected = before;
        if modifiers.shift {
            expected.pan(DVec2::new(12., 0.), h.app.viewport.height() as f64);
        } else {
            expected.orbit_around(DVec2::new(12., 0.), DVec3::ZERO);
        }
        assert_eq!(h.app.doc.camera, expected);
        assert_eq!(h.app.selected, BTreeSet::from([part]));

        let compass = h.app.compass_center().unwrap();
        let compass_frame = h.frame(vec![egui::Event::PointerMoved(compass)], modifiers);
        assert_eq!(compass_frame.platform_output.cursor_icon, egui::CursorIcon::None);

        h.frame(orbit_key_event(false, modifiers), modifiers);
        let released = h.frame(vec![egui::Event::PointerMoved(start)], modifiers);
        assert_ne!(released.platform_output.cursor_icon, egui::CursorIcon::None);
        assert_eq!(h.app.doc.camera, expected);
    }
}

#[test]
fn holding_v_preserves_a_pending_line_and_its_dimension_input() {
    let mut h = Harness::new();
    h.key(Key::L);
    let start = h.at(DVec3::ZERO);
    h.click(start);
    let line_start = h.app.line_start;
    assert!(line_start.is_some());
    h.frame(orbit_key_event(true, egui::Modifiers::NONE), egui::Modifiers::NONE);
    assert!(h.app.navigating());
    assert!(h.app.length_input.is_empty(), "V must not type into the dimension");
    h.frame(vec![egui::Event::PointerMoved(start + egui::vec2(10., 0.))], egui::Modifiers::NONE);
    h.frame(orbit_key_event(false, egui::Modifiers::NONE), egui::Modifiers::NONE);
    assert_eq!(h.app.line_start, line_start);
    assert!(h.app.doc.model.edges.is_empty());

    // Letters typed after a value belong to the dimension instead.
    h.frame(vec![egui::Event::Text("3".into())], egui::Modifiers::NONE);
    h.frame(orbit_key_event(true, egui::Modifiers::NONE), egui::Modifiers::NONE);
    assert!(!h.app.navigating());
    assert_eq!(h.app.length_input, "3v");
}

#[test]
fn hold_v_orbit_respects_the_setting_and_command_paste() {
    let mut h = Harness::new();
    h.app.general_settings.hold_v_to_orbit = false;
    let start = h.app.viewport.center();
    h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
    let before = h.app.doc.camera.clone();
    h.frame(orbit_key_event(true, egui::Modifiers::NONE), egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(start + egui::vec2(12., 8.))], egui::Modifiers::NONE);
    assert!(!h.app.navigating());
    assert_eq!(h.app.doc.camera, before);
    h.frame(orbit_key_event(false, egui::Modifiers::NONE), egui::Modifiers::NONE);

    h.app.general_settings.hold_v_to_orbit = true;
    h.frame(orbit_key_event(true, egui::Modifiers::COMMAND), egui::Modifiers::COMMAND);
    assert!(!h.app.navigating(), "Cmd/Ctrl + V stays Paste");
}

#[test]
fn tapping_v_keeps_a_custom_v_tool_shortcut_but_holding_orbits() {
    let mut h = Harness::new();
    let index = settings::TOOLS.iter().position(|(tool, _)| *tool == Tool::Rotate).unwrap();
    h.app.general_settings.tool_keys[index] = "V".into();
    let start = h.app.viewport.center();
    h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
    h.frame(orbit_key_event(true, egui::Modifiers::NONE), egui::Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Select);
    h.frame(orbit_key_event(false, egui::Modifiers::NONE), egui::Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Rotate, "A tap selects the tool assigned to V");

    h.app.set_tool(Tool::Select);
    h.frame(orbit_key_event(true, egui::Modifiers::NONE), egui::Modifiers::NONE);
    h.frame(vec![egui::Event::PointerMoved(start + egui::vec2(12., 8.))], egui::Modifiers::NONE);
    h.frame(orbit_key_event(false, egui::Modifiers::NONE), egui::Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Select, "Orbiting with V is not a tap");
}

#[test]
fn holding_v_cancels_an_interrupted_selection_click() {
    let mut h = Harness::new();
    let start = h.app.viewport.center();
    h.pointer(start, egui::PointerButton::Primary, true, false);
    assert!(matches!(h.app.gesture.as_ref().unwrap().kind, GestureKind::Select { .. }));
    h.frame(orbit_key_event(true, egui::Modifiers::NONE), egui::Modifiers::NONE);
    assert!(matches!(h.app.gesture.as_ref().unwrap().kind, GestureKind::DrawingNavigate));
}

#[test]
fn hold_v_replays_key_transitions_in_pointer_event_order() {
    for shift in [false, true] {
        let modifiers = if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
        let mut h = Harness::new();
        let start = h.app.viewport.center();
        h.frame(vec![egui::Event::PointerMoved(start)], modifiers);
        let before = h.app.doc.camera.clone();
        let mut events = orbit_key_event(true, modifiers);
        events.push(egui::Event::PointerMoved(start + egui::vec2(12., 8.)));
        events.extend(orbit_key_event(false, modifiers));
        // Motion after release belongs to the tool, even within the same frame.
        events.push(egui::Event::PointerMoved(start + egui::vec2(24., 16.)));
        h.frame_events(events);
        let mut expected = before;
        if shift {
            expected.pan(DVec2::new(12., 8.), h.app.viewport.height() as f64);
        } else {
            expected.orbit_around(DVec2::new(12., 8.), DVec3::ZERO);
        }
        assert_eq!(h.app.doc.camera, expected);
        assert!(!h.app.navigating());
        assert!(!h.app.orbit_key_down);
    }
}

#[test]
fn v_release_waits_for_same_frame_motion_before_deciding_custom_shortcut() {
    for press_in_same_frame in [false, true] {
        let mut h = Harness::new();
        let index = settings::TOOLS.iter().position(|(tool, _)| *tool == Tool::Rotate).unwrap();
        h.app.general_settings.tool_keys[index] = "V".into();
        h.app.set_tool(Tool::Line);
        let start = h.at(DVec3::ZERO);
        h.click(start);
        let line_start = h.app.line_start;
        assert!(line_start.is_some());
        let before = h.app.doc.camera.clone();
        let mut events = Vec::new();
        if press_in_same_frame {
            events.extend(orbit_key_event(true, egui::Modifiers::NONE));
        } else {
            h.frame_events(orbit_key_event(true, egui::Modifiers::NONE));
        }
        events.push(egui::Event::PointerMoved(start + egui::vec2(12., 8.)));
        events.extend(orbit_key_event(false, egui::Modifiers::NONE));
        h.frame_events(events);
        assert_ne!(h.app.doc.camera, before);
        assert_eq!(h.app.tool, Tool::Line);
        assert_eq!(h.app.line_start, line_start);
        assert!(h.app.length_input.is_empty());
        assert!(h.app.doc.model.edges.is_empty());
        assert!(!h.app.navigating());
    }
}

#[test]
fn v_press_and_release_in_one_frame_cancel_an_interrupted_click() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Line);
    let start = h.at(DVec3::ZERO);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    let mut events = orbit_key_event(true, egui::Modifiers::NONE);
    events.extend(orbit_key_event(false, egui::Modifiers::NONE));
    events.push(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.frame_events(events);
    assert!(h.app.line_start.is_none());
    assert!(h.app.doc.model.edges.is_empty());
    assert!(h.app.gesture.is_none());
}

fn space_key_event(pressed: bool) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }];
    if pressed {
        events.push(egui::Event::Text(" ".into()));
    }
    events
}

#[test]
fn holding_space_and_dragging_pans_from_any_tool() {
    for tool in [
        Tool::Select, Tool::Move, Tool::PushPull, Tool::Line, Tool::Rectangle,
        Tool::TapeMeasure, Tool::Erase, Tool::Orbit,
    ] {
        let mut h = Harness::new();
        ui_solid_box(&mut h.app.doc.model, DVec3::splat(-10.), DVec3::splat(10.));
        h.app.set_tool(tool);
        let model = h.app.doc.model.clone();
        let start = h.app.viewport.center();
        h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
        let before = h.app.doc.camera.clone();

        // Holding Space offers the hand, but only a drag moves the view.
        h.frame(space_key_event(true), egui::Modifiers::NONE);
        let hover = start + egui::vec2(5., 5.);
        let output = h.frame(vec![egui::Event::PointerMoved(hover)], egui::Modifiers::NONE);
        assert_eq!(h.app.doc.camera, before, "{tool:?}");
        assert_eq!(output.platform_output.cursor_icon, egui::CursorIcon::Grab, "{tool:?}");

        // Space stays held for as many drags as needed.
        let mut expected = before;
        let mut from = hover;
        for delta in [egui::vec2(12., 8.), egui::vec2(-30., 4.)] {
            h.pointer(from, egui::PointerButton::Primary, true, false);
            let output = h.frame(vec![egui::Event::PointerMoved(from + delta)], egui::Modifiers::NONE);
            expected.pan(dv(delta), h.app.viewport.height() as f64);
            assert_eq!(h.app.doc.camera, expected, "{tool:?}");
            assert_eq!(output.platform_output.cursor_icon, egui::CursorIcon::Grabbing, "{tool:?}");
            from += delta;
            h.pointer(from, egui::PointerButton::Primary, false, false);
        }

        h.frame(space_key_event(false), egui::Modifiers::NONE);
        assert_eq!(h.app.tool, tool, "Releasing Space must resume the previous tool");
        h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
        assert_eq!(h.app.doc.camera, expected, "{tool:?}");
        assert!(h.app.gesture.is_none());
        assert!(h.app.selected.is_empty(), "{tool:?}: panning must not select");
        assert_eq!(h.app.doc.model, model, "{tool:?}: panning must not edit");
        assert!(h.app.doc.history.undo_label().is_none());
    }
}

#[test]
fn releasing_space_during_a_drag_keeps_panning_until_the_button_is_released() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Line);
    let start = h.app.viewport.center();
    h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
    let mut expected = h.app.doc.camera.clone();
    h.frame(space_key_event(true), egui::Modifiers::NONE);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(space_key_event(false), egui::Modifiers::NONE);
    let end = start + egui::vec2(20., 10.);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    expected.pan(DVec2::new(20., 10.), h.app.viewport.height() as f64);
    assert_eq!(h.app.doc.camera, expected);
    // Pressing Space again belongs to the same pan.
    h.key(Key::Space);
    assert_eq!(h.app.tool, Tool::Line);
    assert!(h.app.panning());
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.tool, Tool::Line);
    assert!(h.app.line_start.is_none(), "The interrupted drag must not draw");
    h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, expected);
}

#[test]
fn tapping_space_keeps_its_shortcut_but_a_long_press_does_not_change_tools() {
    for assigned in [Tool::Select, Tool::Rotate] {
        let mut h = Harness::new();
        if assigned != Tool::Select {
            let index = |tool| settings::TOOLS.iter().position(|(t, _)| *t == tool).unwrap();
            h.app.general_settings.tool_keys.swap(index(Tool::Select), index(assigned));
        }
        h.app.set_tool(Tool::Line);
        h.frame(space_key_event(true), egui::Modifiers::NONE);
        assert_eq!(h.app.tool, Tool::Line, "Space may still become a pan");
        h.frame(space_key_event(false), egui::Modifiers::NONE);
        assert_eq!(h.app.tool, assigned);

        h.app.set_tool(Tool::Line);
        let start = h.at(DVec3::ZERO);
        h.click(start);
        let line_start = h.app.line_start;
        assert!(line_start.is_some());
        h.frame(space_key_event(true), egui::Modifiers::NONE);
        h.time += 1.;
        h.frame(space_key_event(false), egui::Modifiers::NONE);
        assert_eq!(h.app.tool, Tool::Line, "A held Space is not a tap");
        assert_eq!(h.app.line_start, line_start);
    }
}

#[test]
fn a_space_tap_selects_while_the_view_is_animating() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Line);
    let front = accessible_control_position(&mut h, "Front");
    h.click(front);
    assert!(h.app.view_transition.is_some());
    h.key(Key::Space);
    assert_eq!(h.app.tool, Tool::Select);
}

#[test]
fn panning_with_space_preserves_a_pending_line_and_its_dimension_input() {
    let mut h = Harness::new();
    h.key(Key::L);
    let start = h.at(DVec3::ZERO);
    h.click(start);
    let line_start = h.app.line_start;
    assert!(line_start.is_some());
    let before = h.app.doc.camera.clone();
    h.frame(space_key_event(true), egui::Modifiers::NONE);
    // A held key repeats, delivering its text again.
    for _ in 0..3 {
        h.frame(vec![
            egui::Event::Key {
                key: Key::Space,
                physical_key: None,
                pressed: true,
                repeat: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Text(" ".into()),
        ], egui::Modifiers::NONE);
    }
    let end = start + egui::vec2(25., 5.);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    h.frame(space_key_event(false), egui::Modifiers::NONE);
    assert_ne!(h.app.doc.camera, before);
    assert_eq!(h.app.tool, Tool::Line);
    assert_eq!(h.app.line_start, line_start);
    assert!(h.app.length_input.is_empty(), "Space must not type into the dimension");
    assert!(h.app.doc.model.edges.is_empty());

    // The next plain click continues the line.
    h.click(h.at(DVec3::X * 2.));
    assert_eq!(h.app.doc.model.edges.len(), 1);
}

#[test]
fn space_pan_replays_key_and_pointer_events_in_order_within_one_frame() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Line);
    let start = h.at(DVec3::ZERO);
    h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
    let mut expected = h.app.doc.camera.clone();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let end = start + egui::vec2(12., 8.);
    let mut events = space_key_event(true);
    events.extend([button(start, true), egui::Event::PointerMoved(end), button(end, false)]);
    events.extend(space_key_event(false));
    h.frame_events(events);
    expected.pan(DVec2::new(12., 8.), h.app.viewport.height() as f64);
    assert_eq!(h.app.doc.camera, expected);
    assert_eq!(h.app.tool, Tool::Line);
    assert!(h.app.line_start.is_none());

    // A click after the release belongs to the tool again.
    h.click(end);
    assert!(h.app.line_start.is_some());
    assert_eq!(h.app.doc.camera, expected);
}

#[test]
fn losing_focus_while_holding_space_does_not_leave_panning_stuck() {
    let mut h = Harness::new();
    let part = ui_solid_box(&mut h.app.doc.model, DVec3::splat(-10.), DVec3::splat(10.));
    let start = h.at(DVec3::ZERO);
    h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
    h.frame(space_key_event(true), egui::Modifiers::NONE);
    // The release goes to the other window.
    h.frame(vec![egui::Event::WindowFocused(false)], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::WindowFocused(true)], egui::Modifiers::NONE);
    let before = h.app.doc.camera.clone();
    h.click(start);
    assert_eq!(h.app.doc.camera, before);
    assert_eq!(h.app.selected, BTreeSet::from([part]));
}

#[test]
fn space_selects_on_press_when_hold_space_to_pan_is_off() {
    let mut h = Harness::new();
    h.app.general_settings.hold_space_to_pan = false;
    h.app.set_tool(Tool::Line);
    let start = h.app.viewport.center();
    h.frame(vec![egui::Event::PointerMoved(start)], egui::Modifiers::NONE);
    let before = h.app.doc.camera.clone();
    h.frame(space_key_event(true), egui::Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Select);
    assert!(!h.app.navigating());
    let end = start + egui::vec2(20., 10.);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    h.frame(space_key_event(false), egui::Modifiers::NONE);
    assert_eq!(h.app.doc.camera, before);
}

#[test]
fn dimension_placement_aligns_to_a_parallel_annotation_beyond_its_measured_span() {
    for (enabled, hidden, plane_locked) in [(true, false, false), (true, false, true), (false, false, false), (true, true, false)] {
        let mut h = Harness::new();
        let reference = h.app.doc.model.add_dimension(
            DVec3::ZERO, DVec3::X * 3., -DVec3::Y * 2.,
        ).unwrap();
        // Different lengths must retain their original measured endpoints;
        // only the annotation placement should align.
        let start = DVec3::X * 3.;
        let end = DVec3::X * 5.7;
        h.app.doc.model.add_edge(start, end).unwrap();
        if hidden { h.app.doc.model.hidden.insert(reference); }
        h.app.snap_to_measurements = enabled;
        h.app.doc.snap_to_axes = false;
        h.app.set_tool(Tool::Dimensions);
        h.click(h.at(start));
        h.click(h.at(end));
        if plane_locked {
            h.key(Key::ArrowRight);
            h.key(Key::ArrowLeft);
        }
        let center = (start + end) * 0.5;
        let on_line = h.at(center - DVec3::Y * 2.);
        let screen_direction = (h.at(DVec3::X * 3. - DVec3::Y * 2.)
            - h.at(-DVec3::Y * 2.)).normalized();
        let pointer = on_line + egui::vec2(-screen_direction.y, screen_direction.x) * 4.;
        h.frame(vec![egui::Event::PointerMoved(pointer)], egui::Modifiers::NONE);
        let offset = h.app.measurement.as_ref().unwrap().offset;
        let should_snap = enabled && !hidden;
        assert_eq!(offset.distance(-DVec3::Y * 2.) < 1e-6, should_snap,
            "enabled={enabled}, hidden={hidden}, locked={plane_locked}: {offset:?}");
        if should_snap {
            assert_eq!(h.app.snap.unwrap().kind, Inference::OnGuide);
        }
        h.click(pointer);
        let dimension = h.app.doc.model.dimensions.values()
            .find(|dimension| dimension.id != reference).unwrap();
        assert_eq!(dimension.points(&h.app.doc.model), (start, end));
        assert!((dimension.length(&h.app.doc.model) - 2.7).abs() < 1e-6);
        if should_snap {
            assert!(dimension.offset.distance(-DVec3::Y * 2.) < 1e-6);
        }
    }
}

#[test]
fn zoom_ignores_hidden_and_out_of_scope_foreground_surfaces() {
    for state in ["visible", "hidden face", "hidden group", "outside edit group"] {
        let mut h = Harness::new();
        let size = dv(h.app.viewport.size());
        let pixel = size * 0.5;
        let camera = h.app.doc.camera.clone();
        let eye = camera.eye();
        let forward = (camera.target - eye).normalize();
        let right = forward.cross(DVec3::Z).normalize();
        let up = right.cross(forward).normalize();
        let mut surface = |center: DVec3| {
            let before = h.app.doc.model.selectable_entities();
            let corners = [center - right - up, center + right - up,
                center + right + up, center - right + up];
            for i in 0..4 {
                h.app.doc.model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
            }
            let entities = h.app.doc.model.selectable_entities().difference(&before).copied().collect();
            h.app.doc.model.make_object(&entities, false, "Zoom target").unwrap()
        };
        let near = eye + forward * 0.02;
        let far = eye + forward * 3.;
        let near_group = surface(near);
        let far_group = surface(far);
        match state {
            "hidden face" => {
                let face = h.app.doc.model.expand_entities(&BTreeSet::from([near_group])).into_iter()
                    .find(|id| h.app.doc.model.faces.contains_key(id)).unwrap();
                h.app.doc.model.hidden.insert(face);
            }
            "hidden group" => { h.app.doc.model.hidden.insert(near_group); }
            "outside edit group" => { assert!(h.app.doc.model.enter_object(far_group)); }
            _ => {}
        }
        let scroll = 120.;
        let mut expected = camera;
        expected.zoom_to_surface(scroll * h.app.general_settings.mouse_zoom_speed(),
            pixel, size, Some(if state == "visible" { near } else { far }));
        let pointer = h.app.viewport.min + pv(pixel);
        h.app.zoom_camera_at(scroll, pointer);
        assert!((h.app.doc.camera.distance - expected.distance).abs() < 1e-7, "{state}");
        assert!(h.app.doc.camera.target.distance(expected.target) < 1e-7, "{state}");
    }
}

#[test]
fn toggling_the_printer_volume_frames_it_and_leaves_the_camera_alone_when_hidden() {
    let mut h = Harness::new();
    h.app.general_settings.volume = printer_volume::Settings {
        visible: false,
        entries: vec![printer_volume::Entry { size_m: [0.256, 0.256, 0.256], ..Default::default() }],
        ..Default::default()
    };
    let before = h.app.doc.camera.clone();

    h.app.toggle_printer_volume(&h.ctx);
    assert!(h.app.general_settings.volume.visible);

    // The framed target is the volume's centre: X/Y on the origin, half the
    // height up, because the base sits on Z = 0.
    let target = h.app.doc.camera.target;
    assert!(target.x.abs() < 1e-9, "x {}", target.x);
    assert!(target.y.abs() < 1e-9, "y {}", target.y);
    assert!((target.z - 0.128).abs() < 1e-9, "z {}", target.z);
    assert!(
        h.app.doc.camera.distance < before.distance,
        "fitting should move the camera closer: {} -> {}",
        before.distance,
        h.app.doc.camera.distance
    );

    // Hiding the box must not disturb the view.
    let framed = h.app.doc.camera.clone();
    h.app.toggle_printer_volume(&h.ctx);
    assert!(!h.app.general_settings.volume.visible);
    assert_eq!(h.app.doc.camera.target, framed.target);
    assert_eq!(h.app.doc.camera.distance, framed.distance);
}

#[test]
fn reference_volume_is_below_sections_and_toggles_from_the_view_menu() {
    let mut h = Harness::new();
    h.app.general_settings.volume.add_entry();
    h.app.general_settings.volume.entries[1].name = "Room".into();
    let output = h.open_main_menu_section(tr!("app.view"));
    let sections = text_position(&output, tr!("view_controls.sections"));
    let reference = text_position(&output, tr!("settings.printer_and_tool_volume"));
    assert!(reference.y > sections.y);
    h.click(reference);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let label = tr!("reference_volume.entry", number = 1);
    h.click(text_position(&output, &label));
    assert!(h.app.general_settings.volume.visible);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Room"));
    assert!(h.app.general_settings.volume.visible);
    assert_eq!(h.app.general_settings.volume.selected, Some(h.app.general_settings.volume.entries[1].id));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&output, "Room"));
    assert!(!h.app.general_settings.volume.visible);
}

#[test]
fn volume_warning_is_gated_on_visibility_and_geometry() {
    let mut h = Harness::new();
    h.app.general_settings.volume = printer_volume::Settings {
        visible: true,
        entries: vec![printer_volume::Entry { size_m: [0.256, 0.256, 0.256], ..Default::default() }],
        ..Default::default()
    };
    assert!(!h.app.volume_exceeded(&h.ctx, 1), "an empty model fits the volume");

    // A board well past the 256 mm cube.
    h.app
        .doc
        .model
        .add_edge(DVec3::new(-2., -2., 0.), DVec3::new(2., 2., 2.))
        .unwrap();
    // A new scene revision is what invalidates the memoized answer.
    assert!(
        h.app.volume_exceeded(&h.ctx, 2),
        "geometry outside the volume must raise the warning"
    );
    // Same revision reuses the cached answer.
    assert!(h.app.volume_exceeded(&h.ctx, 2));

    h.app.general_settings.volume.visible = false;
    assert!(
        !h.app.volume_exceeded(&h.ctx, 3),
        "hiding the box must also hide the warning"
    );
}

#[test]
fn shortcut_toggles_the_printer_volume_through_the_keyboard() {
    // V is also the hold-to-orbit key; a tap must still reach its shortcut.
    for hold_v_to_orbit in [true, false] {
        let mut h = Harness::new();
        h.app.general_settings.hold_v_to_orbit = hold_v_to_orbit;
        h.app.general_settings.volume = printer_volume::Settings {
            visible: false,
            hotkey: Some("V".into()),
            ..Default::default()
        };
        let event = |pressed| egui::Event::Key {
            key: Key::V,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let press = |h: &mut Harness| {
            h.frame(vec![event(true)], egui::Modifiers::NONE);
            h.frame(vec![event(false)], egui::Modifiers::NONE);
        };

        press(&mut h);
        assert!(h.app.general_settings.volume.visible, "V shows the volume ({hold_v_to_orbit})");
        press(&mut h);
        assert!(!h.app.general_settings.volume.visible, "V hides it again ({hold_v_to_orbit})");
    }
}

/// The volume is a viewport reference, never document content. These tests pin the
/// boundary so saving, exporting, selecting and copying can never pick it up.
#[test]
fn volume_settings_never_enter_the_saved_document() {
    let mut h = Harness::new();
    h.app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let before = serde_json::to_string(&h.app.doc).unwrap();

    h.app.general_settings.volume.visible = true;
    h.app.general_settings.volume.entries[0].size_m = [7., 7., 7.];
    h.app.general_settings.volume.hotkey = Some("V".into());

    let after = serde_json::to_string(&h.app.doc).unwrap();
    assert_eq!(
        before, after,
        "volume settings must not reach the document that is saved"
    );
    for key in ["size_m", "hotkey"] {
        assert!(
            !after.contains(key),
            "saved document must not contain {key}"
        );
    }
}

#[test]
fn the_volume_is_never_selectable() {
    fn select_all(h: &mut Harness) {
        // egui needs the matching release, like Harness::key does.
        let modifiers = egui::Modifiers::CTRL;
        for pressed in [true, false] {
            h.frame(
                vec![egui::Event::Key {
                    key: Key::A,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
        }
    }

    let mut h = Harness::new();
    h.app.general_settings.volume = printer_volume::Settings {
        visible: true,
        ..Default::default()
    };
    // Only the volume is on screen; select all must still find nothing.
    select_all(&mut h);
    assert!(
        h.app.selected.is_empty(),
        "the volume must not be selectable: {:?}",
        h.app.selected
    );

    // With real geometry, select all still selects only model entities.
    h.app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    select_all(&mut h);
    assert_eq!(h.app.selected, h.app.doc.model.selectable_entities());
    assert!(
        h.app
            .selected
            .iter()
            .all(|id| h.app.doc.model.contains_entity(id)),
        "every selected id must be a model entity"
    );
}

#[test]
fn copying_with_only_the_volume_visible_captures_nothing() {
    let mut h = Harness::new();
    h.app.general_settings.volume = printer_volume::Settings {
        visible: true,
        ..Default::default()
    };
    h.frame(vec![egui::Event::Copy], egui::Modifiers::NONE);
    assert!(
        h.app.clipboard.is_none(),
        "copy must ignore the volume and stay empty with no selection"
    );

    let id = h
        .app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    h.app.selected.insert(id);
    h.frame(vec![egui::Event::Copy], egui::Modifiers::NONE);
    let clipboard = h.app.clipboard.as_ref().expect("the selected edge is copied");
    assert_eq!(clipboard.model.edges.len(), 1);
    assert_eq!(
        clipboard.model.vertices.len(),
        2,
        "only the selected edge's vertices travel, no volume geometry"
    );
}

#[test]
fn exports_contain_only_model_geometry() {
    let mut h = Harness::new();
    h.app
        .doc
        .model
        .add_edge(DVec3::ZERO, DVec3::X * 2.)
        .unwrap();
    let hidden = crate::interchange::export_obj(&h.app.doc.model).unwrap();

    h.app.general_settings.volume = printer_volume::Settings {
        visible: true,
        entries: vec![printer_volume::Entry { size_m: [3., 3., 3.], ..Default::default() }],
        ..Default::default()
    };
    let shown = crate::interchange::export_obj(&h.app.doc.model).unwrap();

    assert_eq!(
        hidden, shown,
        "showing the volume must not change exported geometry"
    );
    let vertices = shown.lines().filter(|line| line.starts_with("v ")).count();
    assert_eq!(vertices, 2, "only the model's own two vertices are exported");
}

#[test]
fn project_start_cards_and_units_work_at_two_window_widths() {
    use benchup_core::LengthUnit;

    for width in [1440., 800.] {
        let mut h = Harness::new();
        h.size = egui::vec2(width, 1500.);
        h.app.request_project(projects::Action::New, &h.ctx);
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let actions = [
            tr!("start.blank"),
            tr!("shortcuts.open_project"),
            tr!("app.import"),
        ]
        .map(|label| text_position(&frame, label));
        assert!(actions.windows(2).all(|pair| pair[0].x < pair[1].x));
        let gallery = text_position(&frame, tr!("start.browse_templates"));
        assert!(actions.iter().all(|action| action.y < gallery.y));
        assert!(find_text_position(&frame, "Design").is_none());
        assert!(find_text_position(&frame, tr!("projects.recent_projects")).is_none());

        let units_label = text_position(&frame, tr!("drawings.project_units"));
        let units_help = text_position(&frame, tr!("start.project_units_help"));
        let units = [
            LengthUnit::Millimeters,
            LengthUnit::Inches,
            LengthUnit::Meters,
        ]
        .map(|unit| text_position(&frame, unit.symbol()));
        assert!(units_label.y < units_help.y && units_help.y < units[0].y);
        assert!(
            units
                .windows(2)
                .all(|pair| { pair[0].x < pair[1].x && (pair[0].y - pair[1].y).abs() < 1. })
        );

        let bookshelf = text_position(&frame, tr!("start.shelf"));
        let bookshelf_note = text_position(&frame, tr!("start.shelf_note"));
        let bookshelf_parts = text_position(&frame, &tr!("design.part_count", count = 9));
        assert!(bookshelf.y < bookshelf_note.y && bookshelf_note.y < bookshelf_parts.y);
        let birdhouse = text_position(&frame, tr!("start.birdhouse"));
        let birdhouse_note = text_position(&frame, tr!("start.birdhouse_note"));
        let box_card = text_position(&frame, tr!("start.box"));
        let box_note = text_position(&frame, tr!("start.box_note"));
        assert!((birdhouse.y - box_card.y).abs() < 1.);
        assert!((birdhouse_note.y - box_note.y).abs() < 1.);

        let cards = [
            tr!("start.birdhouse"),
            tr!("start.box"),
            tr!("start.table"),
            tr!("start.shelf"),
        ]
        .map(|label| accessible_control_rect(&mut h, label));
        for pair in cards.windows(2) {
            assert!(
                pair[0].bottom() <= pair[1].top()
                    || ((pair[0].top() - pair[1].top()).abs() < 1.
                        && pair[0].right() < pair[1].left()),
                "{width}: example cards are out of order: {pair:?}",
            );
        }
        assert!((cards[0].top() - cards[1].top()).abs() < 1.);
        assert!((cards[0].bottom() - cards[1].bottom()).abs() < 1.);

        let bench_rect = accessible_control_rect(&mut h, tr!("start.bench"));
        assert!(
            bench_rect.left() >= 0. && bench_rect.right() <= width + 0.5,
            "{width}: workbench card extends outside the window: {bench_rect:?}",
        );
        h.click(units[1]);
        assert_eq!(
            h.app.general_settings.default_units.length,
            LengthUnit::Inches
        );
        assert!(!h.app.project.modified);
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        text_position(&frame, "31.5 × 11.02 × 62.99 in");

        let name = tr!("start.birdhouse");
        let card = accessible_control_position(&mut h, name);
        h.click(card);
        assert!(!h.app.project.start_open);
        assert_eq!(h.app.doc.name, name);
        assert_eq!(h.app.outliner_part_count(), 6);
        assert_eq!(h.app.doc.display.units.length, LengthUnit::Inches);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn project_start_shows_three_recent_projects_above_templates() {
    let mut h = Harness::new();
    h.app.request_project(projects::Action::New, &h.ctx);
    for name in ["Entry shelf", "Record cabinet", "Garden bench", "Kitchen island"] {
        h.app.doc.name = name.into();
        h.app.project.path = Some(format!("{name}.bup").into());
        h.app.remember_recent_project(None);
    }

    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let recent = text_position(&frame, tr!("projects.recent_projects"));
    let gallery = text_position(&frame, tr!("start.browse_templates"));
    let mut last_y = recent.y;
    for name in ["Kitchen island", "Garden bench", "Record cabinet"] {
        let current_y = text_position(&frame, name).y;
        assert!(last_y < current_y && current_y < gallery.y);
        last_y = current_y;
    }
    assert!(find_text_position(&frame, "Entry shelf").is_none());
    assert_eq!(h.app.project.recent.len(), 4);
}

#[test]
fn plan_stage_cut_method_progress_and_undo_follow_the_open_document() {
    use benchup_core::document::PlanStep;
    let mut h = Harness::new();
    h.size = egui::vec2(1440., 900.);
    h.app.main_section = MainSection::Plan;
    let id = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(0.5, 0.2, 0.02));
    h.app.doc.model.objects.get_mut(&id).unwrap().stock_material = Some(benchup_core::StockMaterial {
        name: "Oak".into(), dimensions: [200, 12200, 24400], species: None,
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let frame = loop {
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        if find_text_position(&frame, tr!("plan.cut")).is_some() { break frame; }
        assert!(std::time::Instant::now() < deadline, "Cut list never became ready");
        std::thread::yield_now();
    };
    h.click(text_position(&frame, tr!("plan.cut")));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, "Track saw"));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&frame, tr!("plan.guided_help"));
    h.click(text_position(&frame, tr!("plan.mark_done")));
    assert_eq!(h.app.doc.model.plan_progress.get(&PlanStep::Cut), Some(&true));
    assert!(h.app.project.modified);
    let mut saved: Document = serde_json::from_str(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    assert!(saved.history.undo(&mut saved.model));
    assert!(saved.model.plan_progress.is_empty());
    assert!(saved.history.redo(&mut saved.model));
    assert_eq!(saved.model.plan_progress, h.app.doc.model.plan_progress);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&frame, tr!("plan.done")));
    assert!(h.app.doc.model.plan_progress.is_empty());
    assert!(Document::default().model.plan_progress.is_empty());
}

#[test]
fn plan_stage_scrolls_from_the_toolbar_while_the_right_footer_stays_fixed() {
    let mut h = Harness::new();
    h.size = egui::vec2(1440., 540.);
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/examples/Example.bup")).unwrap();
    h.app.main_section = MainSection::Plan;
    h.app.plan_options = serde_json::from_value(serde_json::json!({"step": "cut"})).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let frame = loop {
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        if find_text_position(&frame, tr!("plan.cut_help")).is_some() { break frame; }
        assert!(std::time::Instant::now() < deadline, "Expected the cut step to load");
        std::thread::yield_now();
    };

    let footer = text_position(&frame, tr!("common.export_pdf"));
    let labels = text_position(&frame, tr!("common.labels"));
    assert!(labels.x < footer.x && (labels.y - footer.y).abs() < 1.);
    assert!(text_position(&frame, tr!("app.main_section.cut_list")).y < 64.);
    assert!(footer.x > h.size.x * 0.75 && footer.y > h.size.y - 120.);
    assert!(find_text_position(&frame, tr!("plan.reports")).is_none());
    let toolbar = text_position(&frame, tr!("plan.plan_with"));
    h.frame(vec![
        egui::Event::PointerMoved(toolbar),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            delta: egui::vec2(0., -300.),
            modifiers: egui::Modifiers::NONE,
        },
    ], egui::Modifiers::NONE);
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&frame, tr!("plan.plan_with")).is_none_or(|p| p.y < toolbar.y - 1.));
    assert_eq!(text_position(&frame, tr!("common.export_pdf")), footer);
}

/// A prism on an outline in XY, 1 m high, as one part.
fn prism(points: &[DVec3]) -> (Model, u64) {
    let mut model = Model::default();
    let face = properties_outline(&mut model, points);
    let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices).unwrap().normal;
    model.push_pull(face, normal.z).unwrap();
    let ids = model.faces.keys().chain(model.edges.keys()).copied().collect();
    let part = model.make_object(&ids, false, "Prism").unwrap();
    (model, part)
}

fn circle(sides: usize) -> Vec<DVec3> {
    (0..sides).map(|i| {
        let angle = i as f64 / sides as f64 * std::f64::consts::TAU;
        DVec3::new(angle.cos(), angle.sin(), 0.)
    }).collect()
}

#[test]
fn smooth_curves_hide_facet_lines_and_blend_shading_but_keep_corners() {
    let smooth = |model: &Model| {
        let mut cache = renderer::FaceCache::default();
        cache.update(model);
        let count = model.edges.values().filter(|e| cache.is_smooth(e.a, e.b)).count();
        (cache, count)
    };
    let (mut model, _) = prism(&circle(24));
    let (mut cache, count) = smooth(&model);
    assert_eq!(count, 24, "only the lines along the cylinder");
    for (id, face) in &model.faces {
        let cached = cache.get(*id);
        assert_eq!(cached.is_curved(), cached.normal.z.abs() < 0.5, "caps stay flat");
        if cached.is_curved() {
            for vertex in &face.vertices {
                let p = model.vertices[vertex].position;
                let round = DVec3::new(p.x, p.y, 0.).normalize();
                assert!(renderer::shading_normal(&model, *id, cached, p).dot(round).abs() > 1. - 1e-9);
            }
        }
    }
    // An edit refreshes the retained result as a fresh cache would.
    let side = *model.faces.iter().find(|(id, _)| cache.get(**id).is_curved()).unwrap().0;
    model.faces.remove(&side);
    cache.update(&model);
    assert_eq!(model.edges.values().filter(|e| cache.is_smooth(e.a, e.b)).count(), 22);
    assert_eq!(smooth(&model).1, 22);

    assert_eq!(smooth(&prism(&circle(12)).0).1, 0, "30 degree corners keep their lines");
    // Two faces that nearly fold back on each other are a sharp edge, not a curve.
    let (wedge, _) = prism(&[DVec3::ZERO, DVec3::new(1., -0.05, 0.), DVec3::new(1., 0.05, 0.)]);
    assert_eq!(smooth(&wedge).1, 0);
}

#[test]
fn menu_limits_the_finish_to_the_selected_side_and_back() {
    use benchup_core::surface_treatment::Settings;
    let ctx = egui::Context::default();
    let (mut model, part) = prism(&[DVec3::ZERO, DVec3::X, DVec3::new(1., 0.1, 0.), DVec3::new(0., 0.1, 0.)]);
    let mut settings = Settings::default();
    settings.stain.enabled = true;
    settings.stain.appearance.tint = Some([124, 40, 30]);
    settings.stain.appearance.strength = Some(100);
    model.objects.get_mut(&part).unwrap().surface_treatment = settings;
    model.objects.get_mut(&part).unwrap().stock_material_id = Some(benchup_core::MaterialId::new_v4());
    let front = *model.faces.keys()
        .find(|id| benchup_tools::scene::outward_normal(&model, **id).unwrap().y < -0.9).unwrap();
    let colors = |model: &Model| {
        let mut entities = renderer::EntityCache::default();
        entities.update(model);
        let catalog = surface_appearance::Catalog::from_defaults_for_test(&Settings::default());
        let mut materials = surface_appearance::Materials::new(model, &entities, Some(&catalog));
        model.faces.keys().map(|id| (*id, materials.for_face(*id).unwrap().color)).collect::<std::collections::BTreeMap<_, _>>()
    };
    let all_round = colors(&model);
    let doc = Document { model, ..Default::default() };
    let mut app = BenchUpApp::with_document(doc, None, true);
    app.selected = BTreeSet::from([front]);
    app.context_action(&ctx, ContextAction::FinishSide);
    let one_side = colors(&app.doc.model);
    assert_eq!(one_side[&front], all_round[&front]);
    assert!(one_side.iter().all(|(id, color)| *id == front || *color != all_round[id]));
    let saved = serde_json::to_string(&app.doc).unwrap();
    assert_eq!(colors(&Document::from_json(&saved).unwrap().model), one_side);
    app.selected = BTreeSet::from([part]);
    app.context_action(&ctx, ContextAction::FinishAllSides);
    assert_eq!(colors(&app.doc.model), all_round);
}

#[test]
fn header_and_part_rows_keep_their_compact_heights() {
    let mut h = Harness::new();
    let names = ["Alpha", "Bravo", "Charlie", "Delta"];
    let parts = names.map(|name| {
        let index = h.app.doc.model.objects.len();
        let min = DVec3::X * index as f64 * 2.;
        let part = ui_solid_box(&mut h.app.doc.model, min, min + DVec3::ONE);
        h.app.doc.model.objects.get_mut(&part).unwrap().name = name.into();
        part
    });
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let bar = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if rect.rect.min == Pos2::ZERO
                    && rect.rect.width() == h.size.x
                    && rect.rect.height() < 100. =>
            {
                Some(rect.rect.height())
            }
            _ => None,
        })
        .unwrap();
    // The panel's own separator line takes the last point.
    assert_eq!(bar + 1., 56.);

    let rows = names.map(|name| text_position(&output, name));
    for pair in rows.windows(2) {
        assert!(
            ((pair[1].y - pair[0].y).abs() - 29.).abs() < 0.01,
            "{rows:?}"
        );
    }
    // The whole row stays clickable, up to its top and bottom edges.
    for (row, part) in rows.into_iter().zip(parts) {
        for offset in [-12.5, 12.5] {
            h.app.selected.clear();
            h.click(row + egui::vec2(0., offset));
            h.frame(vec![], egui::Modifiers::NONE);
            assert_eq!(h.app.selected, BTreeSet::from([part]), "{row:?} {offset}");
        }
    }
}

#[test]
fn part_selection_count_and_action_share_the_row_in_long_languages() {
    for (language, width) in [
        ("fr_FR", 300.),
        ("vi_VN", 300.),
        ("fr_FR", 260.),
        ("en_US", 300.),
    ] {
        let mut h = Harness::new();
        h.app.general_settings.language = language.into();
        benchup_core::i18n::set_language(language);
        let part = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::ONE);
        h.app.selected = BTreeSet::from([part]);
        let output = h.ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.set_width(width);
            h.app.outliner_contents(ui, false);
        });
        let bounds = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == label => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{language}: {label}"))
        };
        let count = bounds(&tr!("design.parts_selected", count = 1));
        let action = bounds(tr!("design.select_identical"));
        assert!(
            count.right() < action.left(),
            "{language}: {count:?} {action:?}"
        );
        assert!(action.right() <= width + 20., "{language}: {action:?}");
        assert!((count.center().y - action.center().y).abs() < 2.);
    }
    benchup_core::i18n::set_language("en_US");
}

#[test]
fn cnc_from_cut_list_preserves_selection_and_refreshes_the_report() {
    let mut h = Harness::new();
    let part = crate::test_ui::add_part(&mut h.app.doc.model);
    h.app.switch_main_section(MainSection::CutList, &h.ctx);
    h.app.selected = BTreeSet::from([part]);
    h.app.cnc_selection = true;
    let _ = h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(t) if t.pos.y > 64. && t.galley.text() == tr!("cnc.title"))));
    let button = accessible_control_position(&mut h, MainSection::Cnc.label());
    h.click(button);
    assert_eq!(h.app.main_section, MainSection::Cnc);
    assert_eq!(h.app.selected, BTreeSet::from([part]));
    let report = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&report, tr!("cnc.export"));
    let missing_material = |frame: &egui::FullOutput| {
        frame.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(t) if t.galley.text().contains(tr!("cnc.material"))))
    };
    assert!(missing_material(&report));
    assert!(!h.app.project.modified);
    h.app.doc.model.objects.get_mut(&part).unwrap().stock_material = Some(benchup_core::StockMaterial {
        name: "Ply".into(),
        dimensions: [180, 12200, 24400],
        species: Default::default(),
    });
    let assigned = h.frame(vec![], egui::Modifiers::NONE);
    assert!(!missing_material(&assigned));
    h.app.selected.clear();
    let empty = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&empty, tr!("empty.cnc_selection"));
    h.click(text_position(&empty, tr!("cutting_view.show_project")));
    assert!(!h.app.cnc_selection);
    let all = h.frame(vec![], egui::Modifiers::NONE);
    assert!(find_text_position(&all, tr!("empty.cnc_selection")).is_none());
}

#[test]
fn cnc_depth_values_align_in_the_operations_panel() {
    let mut h = Harness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup")).unwrap();
    h.app.doc.display.units.length = benchup_core::LengthUnit::Inches;
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for width in [1024., 1280., 1600.] {
        h.size = egui::vec2(width, 960.);
        for _ in 0..3 {
            let _ = h.frame(vec![], egui::Modifiers::NONE);
        }
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        text_position(&frame, tr!("cnc.top"));
        let header = text_position(&frame, tr!("router.depth"));
        let ends: Vec<_> = frame.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.pos.x > header.x - 80. && t.pos.y > header.y
                && t.galley.text().ends_with(" in") => Some(t.visual_bounding_rect().right()),
            _ => None,
        }).collect();
        assert!(ends.len() >= 2, "{width} {ends:?}");
        assert!(ends.iter().all(|x| (x - ends[0]).abs() <= 1. && *x <= width), "{width} {ends:?}");
    }
}

#[test]
fn cnc_sheet_edits_undo_and_redo_independently_of_design() {
    let mut h = Harness::new();
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
    let model = h.app.doc.model.clone();
    h.key(Key::ArrowRight);
    let moved = h.app.doc.cnc_plan.clone().unwrap();
    h.app.undo(&h.ctx, false);
    assert_ne!(h.app.doc.cnc_plan.as_ref(), Some(&moved));
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.cnc_plan.as_ref(), Some(&moved));
    assert!(h.app.doc.model == model);
}

#[test]
fn cnc_sheet_headers_and_details_stay_visible_across_tabs() {
    let mut h = Harness::new();
    h.size = egui::vec2(1536., 960.);
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for _ in 0..4 { h.frame(vec![], egui::Modifiers::NONE); }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let area = Rect::from_min_max(egui::pos2(300., 103.), egui::pos2(1236., 820.));
    for name in ["White oak", "Black walnut", "Birch plywood"] {
        text_position_in(&frame, name, area);
    }
    let header = text_position_in(&frame, &format!("{} 01", tr!("cnc.sheet")), area);
    assert!(header.y - area.top() > 25., "{header:?}");
    for tab in [tr!("cnc.batch"), tr!("cnc.sheet"), tr!("cnc.selection_tab")] {
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let tabs = Rect::from_min_max(egui::pos2(1237., 100.), egui::pos2(1536., 158.));
        h.click(text_position_in(&frame, tab, tabs));
        for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let layout = text_position(&frame, &tr!("cnc.plan").to_uppercase());
        let ops = text_position(&frame, &tr!("cnc.operations").to_uppercase());
        let reference = text_position(&frame, &tr!("cnc.frame").to_uppercase());
        assert!(layout.y < ops.y && ops.y < reference.y, "{tab}");
    }
    assert!(h.app.doc.cnc_plan.is_none());
}

#[test]
fn cnc_hover_connects_rows_to_sheets_without_changing_selection() {
    let mut h = Harness::new();
    h.size = egui::vec2(1536., 960.);
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for _ in 0..4 { h.frame(vec![], egui::Modifiers::NONE); }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let row = text_position(&frame, "P346-1");
    let hover = |h: &mut Harness, pos| {
        h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
        h.frame(vec![], egui::Modifiers::NONE)
    };
    let marked = |frame: &egui::FullOutput| frame.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.stroke.color == Color32::from_rgb(0, 139, 159) => Some(r.rect),
        _ => None,
    });
    let frame = hover(&mut h, row);
    let lid = frame.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Mesh(m) if m.vertices.iter().any(|v| v.color == Color32::from_rgb(164, 232, 238)) => Some(m.calc_bounds().center()),
        _ => None,
    }).expect("sheet highlights the lid");
    assert!(lid.x > 300.);
    assert!(marked(&hover(&mut h, egui::pos2(333., 450.))).is_none());
    assert!(marked(&hover(&mut h, lid)).unwrap().contains(row));
    assert!(marked(&hover(&mut h, egui::pos2(333., 450.))).is_none());
    assert!(h.app.doc.cnc_focus.is_none());
    assert!(h.app.doc.cnc_plan.is_none());
    assert!(!h.app.project.modified);
}

#[test]
fn cnc_sheet_selection_marks_only_the_sheet_shown_in_the_inspector() {
    let mut h = Harness::new();
    h.size = egui::vec2(1536., 960.);
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for _ in 0..4 { h.frame(vec![], egui::Modifiers::NONE); }
    let canvas = Rect::from_min_max(egui::pos2(300., 103.), egui::pos2(1236., 820.));
    let inspector = Rect::from_min_max(egui::pos2(1237., 140.), h.size.to_pos2());
    let outlines = |frame: &egui::FullOutput| frame.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.stroke.width == 2.5 && canvas.contains(r.rect.center()) => Some(r.rect),
        _ => None,
    }).collect::<Vec<_>>();
    for n in [2, 3] {
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        let label = format!("{} {n:02}", tr!("cnc.sheet"));
        let point = text_position_in(&frame, &label, canvas) + egui::vec2(45., 150.);
        h.click(point);
        for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
        let frame = h.frame(vec![], egui::Modifiers::NONE);
        text_position_in(&frame, &label, inspector);
        let marked = outlines(&frame);
        assert_eq!(marked.len(), 1);
        assert!(marked[0].contains(point));
    }
    h.click(egui::pos2(332., 355.));
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    assert!(outlines(&frame).is_empty());
    assert!(h.app.doc.cnc_plan.is_none());
    assert!(!h.app.project.modified);
}

#[test]
fn cnc_sheet_actions_open_on_primary_click_and_trim_in_one_edit() {
    let mut h = Harness::new();
    h.size = egui::vec2(1536., 960.);
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for _ in 0..4 { h.frame(vec![], egui::Modifiers::NONE); }
    let more = accessible_control_position(&mut h, &format!("{} · {} 01", tr!("cnc.sheet_menu"),tr!("cnc.sheet")));
    h.click(more);
    let menu = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&menu, tr!("cnc.trim"));
    h.key(Key::Escape);
    for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position_in(&frame, tr!("cnc.batch"), Rect::from_min_max(egui::pos2(1240.,810.), h.size.to_pos2())));
    for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
    let batch = h.frame(vec![], egui::Modifiers::NONE);
    h.click(text_position(&batch, tr!("cnc.trim_all")));
    let trimmed = h.app.doc.cnc_plan.clone().unwrap();
    assert!(trimmed.sheets.iter().all(|s| s.height < 600.));
    h.app.undo(&h.ctx, false);
    let before = h.app.doc.cnc_plan.as_ref().unwrap();
    assert!(before.sheets.iter().all(|s| s.height == 2440.));
    assert_eq!(before.placements, trimmed.placements);
}

#[test]
fn cnc_sheet_context_removes_only_the_target_and_undo_restores_it() {
    let mut h = Harness::new();
    h.size = egui::vec2(1536., 960.);
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for _ in 0..4 { h.frame(vec![], egui::Modifiers::NONE); }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let point = text_position(&frame, &format!("{} 02", tr!("cnc.sheet"))) + egui::vec2(45., 96.);
    let menu = open_context_menu(&mut h, point);
    menu_text_position(&menu, tr!("cnc.duplicate"));
    menu_text_position(&menu, tr!("cnc.trim"));
    h.click(menu_text_position(&menu, tr!("cnc.delete_sheet")));
    for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
    let dialog = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&dialog, tr!("cnc.remove"));
    h.click(menu_text_position(&dialog, tr!("common.remove")));
    let after = h.app.doc.cnc_plan.clone().unwrap();
    assert_eq!(after.sheets.len(), 2);
    assert!(after.placements.values().any(|a| a.sheet.is_none()));
    h.app.undo(&h.ctx, false);
    let before = h.app.doc.cnc_plan.as_ref().unwrap();
    assert_eq!(before.sheets.len(), 3);
    assert_eq!(after.sheets, [before.sheets[0].clone(), before.sheets[2].clone()]);
    for (id, a) in &before.placements {
        assert_eq!(after.placements[id].sheet, match a.sheet {Some(2)=>Some(1),Some(1)=>None,x=>x});
    }
}

#[test]
fn cnc_search_and_row_actions_preserve_batch_and_fixed_footer() {
    let mut h = Harness::new();
    h.size = egui::vec2(1280., 800.);
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    for _ in 0..3 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&frame, "P79-1");
    let bottom = Rect::from_min_max(egui::pos2(980., 658.), h.size.to_pos2());
    text_position_in(&frame, tr!("cnc.check"), bottom);
    let fixed = text_position_in(&frame, tr!("cnc.export"), bottom);
    h.click(text_position_in(&frame, tr!("cnc.batch"), bottom));
    for _ in 0..3 { h.frame(vec![], egui::Modifiers::NONE); }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let footer = text_position(&frame, tr!("cnc.export"));
    assert_eq!(footer, fixed);
    assert!(footer.y > 740. && footer.y < h.size.y, "{footer:?}");
    text_position(&frame, tr!("cnc.stock_rule"));

    h.app.request_outliner_search(&h.ctx);
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::Text("#186".into())], egui::Modifiers::NONE);
    let filtered = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.outliner_filter, "#186");
    assert!(find_text_position(&filtered, "P79-1").is_none());
    let back = text_position(&filtered, "P186-1");
    assert_eq!(footer, text_position(&filtered, tr!("cnc.export")));
    assert!(!h.app.cnc_selection);
    assert!(!h.app.project.modified);

    let menu = open_context_menu(&mut h, back);
    menu_text_position(&menu, tr!("cnc.copy_id"));
    menu_text_position(&menu, tr!("cnc.copy_size"));
    h.click(menu_text_position(&menu, tr!("cnc.design")));
    assert_eq!(h.app.main_section, MainSection::Design);
    assert_eq!(h.app.selected, BTreeSet::from([186]));
    assert_eq!(h.app.outliner_filter, "#186");
}

#[test]
fn cnc_view_orbits_without_editing_the_document_or_design_camera() {
    let mut h = Harness::new();
    h.size = egui::vec2(1280., 800.);
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup")).unwrap();
    h.app.replace_project(doc, None, &h.ctx);
    h.app.switch_main_section(MainSection::Cnc, &h.ctx);
    let camera = h.app.doc.camera.clone();
    for _ in 0..3 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let view = frame.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Callback(c) if c.rect.left() < 100. && c.rect.height() > 110. => Some(c.rect),
        _ => None,
    }).expect("CNC assembly viewport");
    assert!(view.bottom() < text_position(&frame, "P79-1").y);
    let toggle = view.right_top() + egui::vec2(-20., 20.);
    let orbit = view.left_top() + egui::vec2(12., 12.);
    for (point, cursor) in [
        (orbit, egui::CursorIcon::Grab),
        (toggle, egui::CursorIcon::PointingHand),
    ] {
        let frame = h.frame(vec![egui::Event::PointerMoved(point)], egui::Modifiers::NONE);
        assert_eq!(frame.platform_output.cursor_icon, cursor);
    }
    h.click(toggle);
    assert!(h.app.doc.display.cnc_exploded);
    assert!(!h.app.doc.display.design_exploded);
    assert!(h.app.doc.cnc_plan.is_none());
    h.click(toggle);
    assert!(!h.app.doc.display.cnc_exploded);
    let start = view.center();
    let end = start + egui::vec2(62., -12.);
    h.pointer(start, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(end)], egui::Modifiers::NONE);
    h.pointer(end, egui::PointerButton::Primary, false, false);
    assert!(h.app.cnc_angles.is_some());
    assert_eq!(h.app.doc.camera, camera);
    assert!(h.app.doc.cnc_focus.is_none());
    assert!(!h.app.project.modified);
}

#[test]
fn exploded_design_keeps_main_menu_and_navigation_shortcuts_available() {
    let mut h = Harness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
        .unwrap();
    h.app.doc.display.design_exploded = true;
    h.frame(vec![], egui::Modifiers::NONE);
    h.key(Key::O);
    assert_eq!(h.app.tool, Tool::Orbit);
    h.key(Key::R);
    assert_eq!(h.app.tool, Tool::Orbit);
    h.key(Key::Space);
    assert_eq!(h.app.tool, Tool::Select);
    let menu = h.open_main_menu();
    menu_text_position(&menu, tr!("app.file"));
    assert!(h.app.design_exploded());
}

#[test]
fn birdhouse_diameter_edit_through_shaping_keeps_selected_rim_and_history() {
    let mut h = Harness::new();
    h.size = egui::vec2(1600., 1280.);
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
        .unwrap();
    h.app.doc.display.units.length = benchup_core::LengthUnit::Centimeters;
    h.app.main_section = MainSection::Shaping;
    let (id, hole) = h.app.doc.model.drills().into_iter().next().unwrap();
    let vertex = hole.top[0];
    let value = h.app.doc.model.vertices[&vertex].position.y;
    h.app
        .doc
        .model
        .constrain(
            vertex,
            benchup_core::Constraint::Coordinate { axis: 1, value },
        )
        .unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    h.app.inspect_drill(id, &h.ctx);
    for _ in 0..3 {
        h.frame(vec![], egui::Modifiers::NONE);
    }
    let start = h.app.doc.history.position();
    let before = h.app.doc.model.clone();
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let label = menu_text_position(&frame, tr!("joinery.diameter"));
    h.click(label + egui::vec2(140., 0.));
    h.frame(vec![], egui::Modifiers::NONE);
    modeling_number(&mut h, "3.6");
    let frame = h.frame(vec![], egui::Modifiers::NONE);
    let (target, settings) = h.app.draft_preview().unwrap();
    assert!((settings.diameter - 0.036).abs() < 1e-7);
    assert!(target.offset(settings).is_none());
    assert!(before == h.app.doc.model);
    h.click(text_position(&frame, tr!("common.apply")));
    h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.doc.history.position(), start + 1);
    assert_eq!(h.app.selected_drill(), Some(id));
    let edited = h.app.doc.model.clone();
    assert_eq!(edited.constraints, before.constraints);
    let holes = edited.drills();
    assert_eq!(holes[&id].top, hole.top);
    assert!(holes[&id].center.distance(hole.center) < 1e-7);
    assert!((holes[&id].settings.diameter - settings.diameter).abs() < 1e-7);
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model == before);
    h.app.undo(&h.ctx, true);
    assert!(h.app.doc.model == edited);
}
