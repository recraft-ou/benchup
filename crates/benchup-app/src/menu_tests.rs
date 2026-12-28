use super::*;
use std::collections::BTreeMap;

fn each_shape(output: &egui::FullOutput, mut visit: impl FnMut(&egui::Shape)) {
    fn walk(shape: &egui::Shape, visit: &mut impl FnMut(&egui::Shape)) {
        if let egui::Shape::Vec(shapes) = shape {
            shapes.iter().for_each(|shape| walk(shape, visit));
        } else {
            visit(shape);
        }
    }
    output
        .shapes
        .iter()
        .for_each(|shape| walk(&shape.shape, &mut visit));
}

fn underlined_text(output: &egui::FullOutput) -> Vec<String> {
    let mut found = Vec::new();
    each_shape(output, |shape| {
        if let egui::Shape::Text(text) = shape
            && text
                .galley
                .job
                .sections
                .iter()
                .any(|s| s.format.underline != Stroke::NONE)
        {
            found.push(text.galley.job.text.clone());
        }
    });
    found
}

/// The shortcut painted on the same row as a menu label.
fn row_shortcut(output: &egui::FullOutput, label: &str) -> Option<String> {
    let row = menu_text_position(output, label);
    let mut found = None;
    each_shape(output, |shape| {
        if let egui::Shape::Text(text) = shape {
            let center = text.pos + text.galley.rect.center().to_vec2();
            if center.x > row.x && center.x < row.x + 320. && (center.y - row.y).abs() < 4. {
                found = Some(text.galley.job.text.clone());
            }
        }
    });
    found
}

fn point_at(h: &mut Harness, pos: Pos2) -> egui::FullOutput {
    h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE)
}

#[test]
fn every_kind_of_menu_row_has_the_same_compact_height() {
    let ctx = egui::Context::default();
    apply(&ctx);
    let mut heights = Vec::new();
    for frame in 0..3 {
        heights.clear();
        let _ = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 700.))),
                time: Some(f64::from(frame)),
                ..Default::default()
            },
            |ui| {
                let button = ui.button("Menu");
                crate::menu::popup(&button).open(true).show(|ui| {
                    let copy = BenchUpApp::menu_item_button(ui, "Copy", Some("copy"));
                    let copy = crate::menu::with_shortcut(
                        ui.ctx(),
                        copy,
                        egui::Modifiers::COMMAND,
                        Key::C,
                    );
                    heights.push(ui.add(copy).rect.height());
                    heights.push(ui.add(egui::Button::new("No icon")).rect.height());
                    heights.push(ui.selectable_label(true, "Choice").rect.height());
                    let mut checked = true;
                    heights.push(
                        BenchUpApp::menu_checkbox(ui, &mut checked, "Checked")
                            .rect
                            .height(),
                    );
                });
            },
        );
    }
    assert_eq!(heights, [crate::menu::ITEM_HEIGHT; 4]);
}

#[test]
fn dropdown_lists_use_the_shared_menu_style() {
    let ctx = egui::Context::default();
    apply(&ctx);
    let id = egui::Id::unique("menu_style_combo");
    let mut row = None;
    let mut radius = None;
    for frame in 0..3 {
        let _ = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 700.))),
                time: Some(f64::from(frame)),
                ..Default::default()
            },
            |ui| {
                let response = crate::theme::select_box(id)
                    .selected_text("Oak")
                    .show_ui(ui, |ui| {
                        row = Some(ui.selectable_label(false, "Walnut").rect.height());
                        radius = Some(ui.visuals().widgets.hovered.corner_radius);
                    })
                    .response;
                if frame == 0 {
                    egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&response));
                }
            },
        );
    }
    assert_eq!(row, Some(crate::menu::ITEM_HEIGHT));
    assert_eq!(
        radius,
        Some(egui::CornerRadius::same(crate::menu::ITEM_RADIUS))
    );
}

#[test]
fn menu_shortcuts_are_written_for_the_platform() {
    for (os, save, save_as) in [
        (egui::os::OperatingSystem::Mac, "⌘S", "⇧⌘S"),
        (egui::os::OperatingSystem::Windows, "Ctrl+S", "Ctrl+Shift+S"),
    ] {
        let mut h = Harness::new();
        h.ctx.set_os(os);
        let menu = h.open_main_menu_section(tr!("app.file"));
        assert_eq!(
            row_shortcut(&menu, tr!("common.save")).as_deref(),
            Some(save)
        );
        assert_eq!(
            row_shortcut(&menu, tr!("app.save_as")).as_deref(),
            Some(save_as)
        );
    }
}

#[test]
fn tool_menu_shows_a_customised_key_and_the_key_works_without_an_underline() {
    let mut h = Harness::new();
    let index = h
        .app
        .general_settings
        .tool_keys
        .iter()
        .position(|key| key == Tool::Scale.shortcut())
        .unwrap();
    h.app.general_settings.tool_keys[index] = "Q".into();

    let rail = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(underlined_text(&rail), [""; 0]);
    let advanced = text_position(&rail, tr!("tools.advanced"));
    let menu = point_at(&mut h, advanced);
    assert_eq!(underlined_text(&menu), [""; 0]);
    assert_eq!(
        row_shortcut(&menu, Tool::Scale.label()).as_deref(),
        Some("Q")
    );

    let away = h.app.viewport.center();
    point_at(&mut h, away);
    h.key(Key::Q);
    assert_eq!(h.app.tool, Tool::Scale);
    h.key(Key::M);
    assert_eq!(h.app.tool, Tool::Move);
}

#[test]
fn tool_tooltips_name_the_current_key() {
    let mut h = Harness::new();
    let rail = h.frame(vec![], egui::Modifiers::NONE);
    let orbit = text_position(&rail, Tool::Orbit.label());
    point_at(&mut h, orbit);
    h.time += 2.;
    h.frame(vec![], egui::Modifiers::NONE);
    let tooltip = h.frame(vec![], egui::Modifiers::NONE);
    let key = h.app.general_settings.tool_shortcut(Tool::Orbit);
    text_position(
        &tooltip,
        &tr!(
            "app.tool_with_shortcut",
            tool = Tool::Orbit.label(),
            shortcut = key
        ),
    );
}

#[test]
fn submenus_open_with_the_pointer_and_the_keyboard() {
    let mut h = Harness::new();
    let menu = h.open_main_menu_section(tr!("app.file"));
    assert!(find_text_position(&menu, tr!("app.sketchup_skp")).is_none());
    let import = menu_text_position(&menu, tr!("app.import"));
    let submenu = point_at(&mut h, import);
    menu_text_position(&submenu, tr!("app.sketchup_skp"));

    let mut h = Harness::new();
    h.open_main_menu();
    // Move from the logo into the menu, then open File and enter it.
    h.key(Key::ArrowDown);
    h.key(Key::ArrowRight);
    let file = h.frame(vec![], egui::Modifiers::NONE);
    menu_text_position(&file, tr!("common.open"));
}

#[test]
fn a_submenu_beside_the_window_edge_stays_on_screen() {
    let ctx = egui::Context::default();
    apply(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(420., 260.));
    let mut target = None;
    let mut submenu = None;
    for frame in 0..6 {
        let events = target.map(egui::Event::PointerMoved).into_iter().collect();
        let _ = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(f64::from(frame)),
                events,
                ..Default::default()
            },
            |ui| {
                let anchor = Rect::from_min_size(egui::pos2(380., 190.), egui::vec2(30., 20.));
                let button = ui.put(anchor, egui::Button::new("…"));
                crate::menu::popup(&button).open(true).show(|ui| {
                    let row = ui.cursor().min + egui::vec2(20., crate::menu::ITEM_HEIGHT / 2.);
                    BenchUpApp::menu_submenu(ui, "Exporter", Some("export"), |ui| {
                        for _ in 0..4 {
                            let _ = ui.button("Fichier Wavefront OBJ (*.obj)");
                        }
                        submenu = Some(ui.min_rect());
                    });
                    if frame > 1 {
                        target = Some(row);
                    }
                });
            },
        );
    }
    let submenu = submenu.expect("submenu opened");
    assert!(screen.contains_rect(submenu), "{submenu:?}");
}

#[test]
fn viewport_hint_draws_a_keycap_behind_each_key() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Erase);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let hint = crate::key_hint::plain(&h.ctx, Tool::Erase.instructions());
    assert!(hint.ends_with("Ctrl+Z to undo"), "{hint}");
    let pos = text_position(&output, &hint);
    let mut caps = 0;
    each_shape(&output, |shape| {
        if let egui::Shape::Rect(rect) = shape
            && (rect.rect.center().y - pos.y).abs() < 2.
            && rect.corner_radius == egui::CornerRadius::same(4)
        {
            caps += 1;
        }
    });
    assert_eq!(caps, 1);
}

#[test]
fn hints_mark_the_same_number_of_keys_in_every_language() {
    let catalog =
        |text: &str| -> BTreeMap<String, serde_json::Value> { serde_json::from_str(text).unwrap() };
    let catalogs = [
        catalog(include_str!("../../../assets/i18n/en_US.json")),
        catalog(include_str!("../../../assets/i18n/es_419.json")),
        catalog(include_str!("../../../assets/i18n/fr_FR.json")),
        catalog(include_str!("../../../assets/i18n/it_IT.json")),
        catalog(include_str!("../../../assets/i18n/pt_BR.json")),
        catalog(include_str!("../../../assets/i18n/vi_VN.json")),
        catalog(include_str!("../../../assets/i18n/zh_CN.json")),
    ];
    for key in [
        "app.click_to_finish_type_length_enter_esc_to",
        "app.click_the_opposite_corner_type_width_height_5m",
        "app.arc_choose_end",
        "app.move_the_cursor_to_orbit_hold_shift_to",
        "app.hold_v_orbit_status",
        "app.copy_option_toggles_move_click_to_place_type",
        "grain_direction.click_to_confirm",
        "design.assign_brush_hint",
        "shaping.select_hint",
        "sketch.adjust_thickness_status",
        "measurement_tools.create_guide_click_to_place_or_type_distance",
        "measurement_tools.create_guide_click_the_angle_point_or_type",
        "measurement_tools.create_guides_click_a_reference_edge_or_point",
        "measurement_tools.guide_created_type_a_value_enter_to_adjust",
        "measurement_tools.measure_only_click_measurement_points_ctrl_command_toggles",
        "measurement_tools.measurement_complete_click_to_start_another_ctrl_command",
        "tools.click_a_center_a_baseline_then_an_angle",
        "tools.click_a_reference_edge_or_point_ctrl_command",
        "tools.click_or_drag_across_edges_or_faces_to",
        "walk.walking_controls",
        "walk.seated_move_mouse_to_look_180_alt_stand_tab_sidebar_escape_exit_walk",
    ] {
        let counts = catalogs.each_ref().map(|catalog| {
            let names = catalog["tool_hint.key_names"].as_str().unwrap();
            crate::key_hint::key_count(catalog[key].as_str().unwrap(), names)
        });
        assert!(counts[0] > 0, "{key}");
        assert_eq!(counts, [counts[0]; 7], "{key}");
    }
}

#[test]
fn stage_labels_share_a_medium_weight_and_the_bar_keeps_its_layout() {
    let mut h = Harness::new();
    let family = |output: &egui::FullOutput, label: &str| {
        let mut found = None;
        each_shape(output, |shape| {
            if let egui::Shape::Text(text) = shape
                && text.galley.job.text == label
                && text.pos.y < 64.
            {
                found = Some(text.galley.job.sections[0].format.font_id.clone());
            }
        });
        found.unwrap_or_else(|| panic!("Missing stage {label}"))
    };
    let medium = crate::theme::medium(crate::theme::text_size::BODY);
    let left = |output: &egui::FullOutput| {
        let mut left = f32::INFINITY;
        each_shape(output, |shape| {
            if let egui::Shape::Rect(rect) = shape
                && rect.corner_radius == egui::CornerRadius::same(11)
                && rect.rect.bottom() < 64.
            {
                left = left.min(rect.rect.left());
            }
        });
        left
    };
    let design = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(family(&design, tr!("app.main_section.design")), medium);
    assert_eq!(family(&design, tr!("app.main_section.joinery")), medium);
    h.app.main_section = MainSection::Joinery;
    let joinery = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(family(&joinery, tr!("app.main_section.design")), medium);
    assert_eq!(family(&joinery, tr!("app.main_section.joinery")), medium);
    assert_eq!(left(&design), left(&joinery));
}

#[test]
fn the_active_viewport_segment_is_dark() {
    let mut h = Harness::new();
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let colors = ControlPalette::new(Appearance::of(&h.ctx));
    let label = text_position(&output, tr!("screenshots.front"));
    let mut fills = Vec::new();
    each_shape(&output, |shape| {
        if let egui::Shape::Rect(rect) = shape
            && rect.fill == colors.ink
            && (rect.rect.center().y - label.y).abs() < 4.
        {
            fills.push(rect.rect);
        }
    });
    assert!(!fills.is_empty());
    assert!(fills.iter().all(|rect| !rect.contains(label)));
}
