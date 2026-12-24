use super::*;
use egui::{Event, Modifiers, PointerButton};

fn hover(h: &mut Harness, pos: Pos2) -> egui::FullOutput {
    h.frame(vec![Event::PointerMoved(pos)], Modifiers::NONE);
    h.frame(vec![], Modifiers::NONE)
}

#[test]
fn hover_switches_all_menus_in_both_directions_and_leaves_plain_buttons_alone() {
    let mut h = Harness::new();
    let menus = [
        (tr!("sidebar.tags"), tr!("tag_menu.add_tag")),
        (tr!("sidebar.display"), tr!("sidebar.reset_display")),
        (tr!("sidebar.units"), tr!("units_menu.precision")),
        (tr!("sidebar.grid"), tr!("settings.show_grid")),
        (tr!("view_controls.color"), tr!("view_controls.paint_by")),
        (tr!("app.snapping"), tr!("app.snap_to_edge")),
        (tr!("view_controls.camera"), tr!("app.fit_model_to_view")),
    ]
    .map(|(label, item)| (accessible_control_position(&mut h, label), item));
    let inspector = accessible_control_position(&mut h, tr!("app.toggle_model_inspector_tab"));
    let tool = h.app.tool;
    let visible = h.app.inspector;
    for &(pos, item) in menus.iter().chain(menus.iter().rev()) {
        let output = h.frame(vec![Event::PointerMoved(pos)], Modifiers::NONE);
        for &(_, label) in &menus {
            assert_eq!(
                find_text_position(&output, label).is_some(),
                item == label,
                "{item} / {label}"
            );
        }
        assert!(
            !h.app.tags_menu_open
                && !h.app.units_menu_open
                && !h.app.grid_menu_open
                && !h.app.display_menu_open
        );
    }
    {
        hover(&mut h, inspector);
        h.time += 0.25;
        let output = h.frame(vec![], Modifiers::NONE);
        assert!(
            !menus
                .iter()
                .any(|(_, item)| find_text_position(&output, item).is_some())
        );
        assert_eq!(h.app.tool, tool);
        assert_eq!(h.app.inspector, visible);
    }
    assert!(!h.app.project.modified);
    h.click(inspector);
    assert_eq!(h.app.inspector, !visible);
}

#[test]
fn grid_menu_sits_next_to_units_and_groups_controls_by_mode() {
    let mut h = Harness::new();
    let units = accessible_control_rect(&mut h, tr!("sidebar.units"));
    let grid = accessible_control_rect(&mut h, tr!("sidebar.grid"));
    assert!((units.center().y - grid.center().y).abs() < 4.);
    assert!((0. ..=12.).contains(&(grid.left() - units.right())));

    h.click(grid.center());
    assert!(h.app.grid_menu_open);
    assert!(h.app.viewport_menu_open(&h.ctx));
    h.app.doc.display.grid_spacing = 0.25;
    h.app.doc.display.grid_max_length = 8.;
    let output = h.frame(vec![], Modifiers::NONE);
    let show = menu_text_position(&output, tr!("settings.show_grid"));
    let spacing = menu_text_position(&output, tr!("grid_menu.spacing"));
    let coverage = menu_text_position(&output, tr!("grid_menu.coverage"));
    let fade = menu_text_position(&output, tr!("settings.fade_grid_beyond_visible_model"));
    assert!(show.y < spacing.y && spacing.y < coverage.y);
    assert!(coverage.y < fade.y);
    assert!(find_text_position(&output, tr!("settings.snap_to_grid")).is_none());
    menu_text_position(&output, tr!("grid_menu.spacing_follows_zoom"));
    assert!(find_text_position(&output, tr!("settings.grid_spacing")).is_none());
    assert!(find_text_position(&output, tr!("grid_menu.side_length")).is_none());

    h.click(show);
    assert!(!h.app.doc.display.grid);

    h.click(menu_text_position(&output, tr!("grid_menu.fixed")));
    assert!(!h.app.doc.display.grid_auto_size);
    let output = h.frame(vec![], Modifiers::NONE);
    menu_text_position(&output, tr!("settings.grid_spacing"));
    assert!(find_text_position(&output, tr!("grid_menu.spacing_follows_zoom")).is_none());

    h.click(menu_text_position(&output, tr!("grid_menu.fixed_size")));
    assert!(!h.app.doc.display.grid_infinite);
    let output = h.frame(vec![], Modifiers::NONE);
    menu_text_position(&output, tr!("grid_menu.side_length"));

    h.click(menu_text_position(&output, tr!("grid_menu.infinite")));
    let output = h.frame(vec![], Modifiers::NONE);
    assert!(find_text_position(&output, tr!("grid_menu.side_length")).is_none());
    h.click(menu_text_position(&output, tr!("grid_menu.automatic")));
    let output = h.frame(vec![], Modifiers::NONE);
    assert!(find_text_position(&output, tr!("settings.grid_spacing")).is_none());
    assert!(h.app.doc.display.grid_infinite && h.app.doc.display.grid_auto_size);
    assert_eq!(h.app.doc.display.grid_spacing, 0.25);
    assert_eq!(h.app.doc.display.grid_max_length, 8.);

    h.click(units.center());
    assert!(h.app.units_menu_open);
    assert!(!h.app.grid_menu_open);
    assert!(!h.app.project.modified);
}

#[test]
fn grid_menu_fits_both_length_fields_and_fade_in_a_short_window() {
    let mut h = Harness::new();
    h.size.y = 330.;
    h.app.doc.display.grid_auto_size = false;
    h.app.doc.display.grid_infinite = false;
    let grid = accessible_control_position(&mut h, tr!("sidebar.grid"));
    h.click(grid);
    let output = h.frame(vec![], Modifiers::NONE);
    menu_text_position(&output, tr!("settings.grid_spacing"));
    menu_text_position(&output, tr!("grid_menu.side_length"));
    let fade = menu_text_position(&output, tr!("settings.fade_grid_beyond_visible_model"));
    h.click(fade);
    assert!(!h.app.doc.display.grid_fade_beyond_model);
}

#[test]
fn tags_paint_and_snapping_menus_are_disabled_in_joinery_and_shaping_select() {
    for (label, item) in [
        (tr!("sidebar.tags"), tr!("tag_menu.add_tag")),
        (tr!("view_controls.color"), tr!("view_controls.paint_by")),
        (tr!("app.snapping"), tr!("app.snap_to_edge")),
    ] {
        let mut h = Harness::new();
        for section in [MainSection::Joinery, MainSection::Shaping] {
            h.app.switch_main_section(MainSection::Design, &h.ctx);
            let button = accessible_control_position(&mut h, label);
            h.click(button);
            menu_text_position(&h.frame(vec![], Modifiers::NONE), item);

            h.app.switch_main_section(section, &h.ctx);
            let output = h.frame(vec![Event::PointerGone], Modifiers::NONE);
            assert!(
                find_text_position(&output, item).is_none(),
                "{label} in {section:?}"
            );
            assert!(!h.app.viewport_menu_open(&h.ctx));

            let button = accessible_control_position(&mut h, label);
            assert!(find_text_position(&hover(&mut h, button), item).is_none());
            h.click(button);
            let output = h.frame(vec![Event::PointerGone], Modifiers::NONE);
            assert!(find_text_position(&output, item).is_none());
            assert!(!h.app.viewport_menu_open(&h.ctx));
        }
    }
}

#[test]
fn snapping_menu_opens_with_drill_and_closes_when_leaving_the_tool() {
    let mut h = Harness::new();
    h.app.switch_main_section(MainSection::Shaping, &h.ctx);
    h.app.arm_drill();

    let button = accessible_control_position(&mut h, tr!("app.snapping"));
    h.click(button);
    let item = tr!("app.snap_to_edge");
    let output = h.frame(vec![], Modifiers::NONE);
    menu_text_position(&output, item);
    menu_text_position(&output, tr!("app.snap_to_grid"));
    assert!(h.app.viewport_menu_open(&h.ctx));

    h.app.set_tool(Tool::Select);
    let output = h.frame(vec![Event::PointerGone], Modifiers::NONE);
    assert!(find_text_position(&output, item).is_none());
    assert!(!h.app.viewport_menu_open(&h.ctx));
}

#[test]
fn preview_crosses_the_gap_and_stays_open_in_a_nested_picker() {
    let mut h = Harness::new();
    let units = accessible_control_position(&mut h, tr!("sidebar.units"));
    let output = hover(&mut h, units);
    let meters = menu_text_position(&output, "Meters (m)");
    hover(&mut h, units + egui::vec2(0., 19.));
    h.time += 0.08;
    hover(&mut h, meters);
    h.time += 0.25;
    let output = h.frame(vec![], Modifiers::NONE);
    h.click(menu_text_position(&output, "Meters (m)"));
    let output = h.frame(vec![], Modifiers::NONE);
    let feet = menu_text_position(&output, "Feet (ft)");
    hover(&mut h, feet);
    h.time += 0.25;
    let output = h.frame(vec![], Modifiers::NONE);
    h.click(menu_text_position(&output, "Feet (ft)"));
    assert_eq!(
        h.app.doc.display.units.length,
        benchup_core::LengthUnit::Feet
    );
    let output = h.frame(vec![], Modifiers::NONE);
    menu_text_position(&output, tr!("units_menu.precision"));
    let outside = h.app.viewport.left_bottom() + egui::vec2(10., -10.);
    let output = hover(&mut h, outside);
    menu_text_position(&output, tr!("units_menu.precision"));
    h.time += 0.25;
    let output = h.frame(vec![], Modifiers::NONE);
    assert!(find_text_position(&output, tr!("units_menu.precision")).is_none());
}

#[test]
fn escape_and_click_to_close_do_not_reopen_until_reentry() {
    let mut h = Harness::new();
    let display = accessible_control_position(&mut h, tr!("sidebar.display"));
    let label = tr!("sidebar.reset_display");
    h.app.set_tool(Tool::Line);
    h.app.line_start = Some(DVec3::ZERO);
    menu_text_position(&hover(&mut h, display), label);
    h.key(Key::Escape);
    assert_eq!(h.app.line_start, Some(DVec3::ZERO));
    assert!(find_text_position(&hover(&mut h, display), label).is_none());
    h.key(Key::Escape);
    assert_eq!(h.app.line_start, None);
    let outside = h.app.viewport.left_bottom();
    hover(&mut h, outside);
    menu_text_position(&hover(&mut h, display), label);
    h.click(display);
    assert!(h.app.display_menu_open);
    h.click(display);
    assert!(!h.app.display_menu_open);
    assert!(find_text_position(&hover(&mut h, display), label).is_none());
    h.click(display);
    assert!(h.app.display_menu_open);
    h.click(outside);
    assert!(!h.app.display_menu_open);
}

#[test]
fn dragging_over_a_trigger_does_not_open_it_on_release() {
    let mut h = Harness::new();
    let tags = accessible_control_position(&mut h, tr!("sidebar.tags"));
    let from = tags - egui::vec2(100., 0.);
    h.pointer(from, PointerButton::Primary, true, false);
    hover(&mut h, tags);
    h.pointer(tags, PointerButton::Primary, false, false);
    let output = hover(&mut h, tags);
    assert!(find_text_position(&output, tr!("tag_menu.add_tag")).is_none());
}

#[test]
fn touch_opens_on_tap_and_stays_open_after_pointer_gone() {
    let mut h = Harness::new();
    let pos = accessible_control_position(&mut h, tr!("sidebar.tags"));
    let touch = |phase| Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(
        vec![
            touch(egui::TouchPhase::Start),
            Event::PointerMoved(pos),
            button(true),
        ],
        Modifiers::NONE,
    );
    let output = h.frame(vec![], Modifiers::NONE);
    assert!(find_text_position(&output, tr!("tag_menu.add_tag")).is_none());
    h.frame(
        vec![
            touch(egui::TouchPhase::End),
            button(false),
            Event::PointerGone,
        ],
        Modifiers::NONE,
    );
    h.time += 0.5;
    let output = h.frame(vec![], Modifiers::NONE);
    assert!(h.app.tags_menu_open);
    menu_text_position(&output, tr!("tag_menu.add_tag"));
}

#[test]
fn keyboard_can_enter_navigate_and_dismiss_without_a_pointer() {
    let ctx = egui::Context::default();
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    let mut frame = |key: Option<Key>| {
        ctx.run_test_ui(
            egui::RawInput {
                events: key
                    .into_iter()
                    .flat_map(|key| {
                        [true, false].map(|pressed| Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        })
                    })
                    .collect(),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| app.viewport_menus(ui));
            },
        )
    };
    frame(None);
    frame(Some(Key::Tab));
    frame(None);
    let trigger = ctx.memory(|m| m.focused()).unwrap();
    frame(Some(Key::Enter));
    let output = frame(None);
    menu_text_position(&output, tr!("app.fit_model_to_view"));
    frame(Some(Key::ArrowDown));
    frame(None);
    assert_ne!(ctx.memory(|m| m.focused()).unwrap(), trigger);
    frame(Some(Key::Escape));
    let output = frame(None);
    assert!(find_text_position(&output, tr!("app.fit_model_to_view")).is_none());
}
