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
        (tr!("pv.title"), tr!("pv.add")),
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
                && !h.app.variables_menu_open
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
        (tr!("pv.title"), tr!("pv.add")),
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

#[test]
fn parametric_menu_binds_selection_and_card_unlinks_with_undo() {
    let mut h = Harness::new();
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app.doc.model.define_length(None, "Rail", 1.5).unwrap();
    h.app.set_tool(Tool::Select);
    h.app.selected.insert(edge);
    h.app.changed(&h.ctx);
    let trigger = accessible_control_position(&mut h, tr!("pv.title"));
    assert!(trigger.x < accessible_control_position(&mut h, tr!("sidebar.tags")).x);
    h.click(trigger);
    let output = h.frame(vec![], Modifiers::NONE);
    h.click(menu_text_position(&output, tr!("pv.use")));
    assert_eq!(h.app.doc.model.constraints[&edge], benchup_core::Constraint::Variable("Rail".into()));
    assert_eq!(h.app.doc.model.edge_length(&h.app.doc.model.edges[&edge]), 1.5);
    h.click(trigger);
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
    assert!(!h.app.variables_menu_open);
    let remove = accessible_control_position(&mut h, tr!("pv.unlink"));
    h.click(remove);
    assert!(h.app.doc.model.constraints.is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.constraints[&edge], benchup_core::Constraint::Variable("Rail".into()));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.edge_length(&h.app.doc.model.edges[&edge]), 1.);
}

#[test]
fn relational_pick_closed_parts_reverse_unlink_and_undo() {
    let mut h = Harness::new();
    let mut parts = Vec::new();
    for y in [0., 3.] {
        let m = &mut h.app.doc.model;
        let edge = m.add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X * 4.).unwrap();
        let group = m.make_object(&[edge].into(), false, "Rail").unwrap();
        parts.push((group, *m.objects[&group].entities.first().unwrap()));
    }
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.set_tool(Tool::Select);
    h.app.changed(&h.ctx);
    h.app.fit(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    h.click(a);
    assert_eq!(h.app.picked_part_edge, Some(parts[0]));
    let trigger = accessible_control_position(&mut h, tr!("pv.title"));
    h.click(trigger);
    let button = accessible_control_position(&mut h, tr!("rel.coincident"));
    h.click(button);
    let pick = h.app.pending_relation.unwrap();
    assert_eq!(pick.source, Some(parts[0].1));
    assert_eq!(pick.kind, benchup_core::RelationKind::Coincident);
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
    assert!(!h.app.variables_menu_open);
    h.key(Key::Escape);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.picked_part_edge, Some(parts[0]));
    h.click(trigger);
    let button = accessible_control_position(&mut h, tr!("rel.coincident"));
    h.click(button);
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
    h.click(a);
    assert!(h.app.pending_relation.is_some());
    assert!(h.app.doc.model.relations.is_empty());
    h.click(b);
    assert!(h.app.pending_relation.is_none());
    let source = parts[0].1;
    assert_eq!(h.app.doc.model.relations[&source].reference, parts[1].1);
    assert_eq!(h.app.doc.model.edit_context, None);
    let reverse = accessible_control_position(&mut h, tr!("rel.reverse"));
    h.click(reverse);
    let m = &h.app.doc.model;
    let (start,end) = m.points(&m.edges[&source]);
    assert!(start.x > end.x);
    let remove = accessible_control_position(&mut h, tr!("pv.unlink"));
    h.click(remove);
    assert!(h.app.doc.model.relations.is_empty());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.relations[&source].reference, parts[1].1);
}

fn relation_rails(rows: &[f64]) -> (Harness, u64, Vec<u64>) {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let mut parts = BTreeSet::new();
    for &y in rows {
        let start = DVec3::Y * y;
        let id = model.add_edge(start, start + DVec3::X * 4.).unwrap();
        parts.insert(model.make_object(&[id].into(), false, "Rail").unwrap());
    }
    let assembly = model.make_object(&parts, false, "Cabinet").unwrap();
    let edges = rows
        .iter()
        .map(|&y| {
            model
                .edges
                .values()
                .find(|e| model.points(e).0.y == y)
                .unwrap()
                .id
        })
        .collect();
    h.app
        .doc
        .camera
        .set_standard_view(benchup_core::StandardView::Top);
    h.app.set_tool(Tool::Select);
    h.app.changed(&h.ctx);
    h.app.fit(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    (h, assembly, edges)
}

fn start_relation(h: &mut Harness, label: &str) {
    let trigger = accessible_control_position(h, tr!("pv.title"));
    h.click(trigger);
    let option = accessible_control_position(h, label);
    h.click(option);
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
    assert!(!h.app.variables_menu_open);
}

#[test]
fn relational_pick_from_fx_targets_sibling_parts_inside_a_closed_assembly() {
    let (mut h, assembly, edges) = relation_rails(&[0., 3.]);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    hover(&mut h, a);
    assert_eq!(h.app.hover, Some(assembly));
    start_relation(&mut h, tr!("rel.coincident"));
    assert_eq!(h.app.pending_relation.unwrap().source, None);
    let near = a + egui::vec2(0., 10.);
    hover(&mut h, near);
    assert_eq!(h.app.hover, Some(edges[0]));
    h.click(near);
    assert_eq!(h.app.pending_relation.unwrap().source, Some(edges[0]));
    assert!(h.app.selected.is_empty());
    hover(&mut h, a);
    assert_eq!(h.app.hover, None);
    hover(&mut h, b);
    assert_eq!(h.app.hover, Some(edges[1]));
    h.click(b);
    assert_eq!(h.app.doc.model.relations[&edges[0]].reference, edges[1]);
    assert_eq!(h.app.picked_part_edge, Some((assembly, edges[0])));
    assert_eq!(h.app.doc.model.edit_context, None);
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.relations.is_empty());
    assert_eq!(
        h.app
            .doc
            .model
            .points(&h.app.doc.model.edges[&edges[0]])
            .0
            .y,
        0.
    );
}

#[test]
fn relational_pick_crosses_an_open_group_and_cancels_without_losing_context() {
    let (mut h, _, edges) = relation_rails(&[0., 3.]);
    let group = h.app.doc.model.parent(edges[0]).unwrap();
    h.app.navigate_context(Some(group), &h.ctx);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    h.click(a);
    assert_eq!(h.app.selected, [edges[0]].into());
    start_relation(&mut h, tr!("rel.rigid"));
    hover(&mut h, b);
    assert_eq!(h.app.hover, Some(edges[1]));
    h.key(Key::Escape);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    assert_eq!(h.app.selected, [edges[0]].into());
    assert!(h.app.doc.model.relations.is_empty());
    start_relation(&mut h, tr!("rel.rigid"));
    h.click(b);
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    assert_eq!(h.app.doc.model.relations[&edges[0]].reference, edges[1]);
}

#[test]
fn relational_pick_cycles_nearby_visible_edges_without_toggling_the_inspector() {
    let (mut h, _, edges) = relation_rails(&[0., 0.02, 0.04, 3.]);
    let hidden = h.app.doc.model.parent(edges[1]).unwrap();
    h.app.doc.model.hidden.insert(hidden);
    h.app.changed(&h.ctx);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    let inspector = h.app.inspector;
    start_relation(&mut h, tr!("rel.parallel"));
    hover(&mut h, a);
    assert_eq!(h.app.hover, Some(edges[0]));
    h.key(Key::Tab);
    assert_eq!(h.app.hover, Some(edges[2]));
    assert_eq!(h.app.inspector, inspector);
    h.click(a);
    assert_eq!(h.app.pending_relation.unwrap().source, Some(edges[2]));
    h.click(b);
    assert_eq!(h.app.doc.model.relations[&edges[2]].reference, edges[3]);
}

#[test]
fn relational_pick_from_viewport_context_menu_uses_the_exact_edge() {
    let (mut h, assembly, edges) = relation_rails(&[0., 3.]);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    h.click(a);
    let menu = open_context_menu(&mut h, b);
    assert_eq!(h.app.picked_part_edge, Some((assembly, edges[1])));
    let submenu = drawing_submenu(&mut h, &menu, tr!("rel.title"));
    h.click(menu_text_position(&submenu, tr!("rel.distance")));
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
    let pick = h.app.pending_relation.unwrap();
    assert_eq!(pick.source, Some(edges[1]));
    assert_eq!(pick.kind, benchup_core::RelationKind::Distance);
    let menu = open_context_menu(&mut h, a);
    assert!(find_text_position(&menu, tr!("context_menu.rename")).is_none());
    assert!(h.app.pending_relation.is_none());
    assert!(h.app.doc.model.relations.is_empty());
    assert_eq!(h.app.picked_part_edge, Some((assembly, edges[1])));
}

#[test]
fn relational_pick_birdhouse_menu_keeps_stock_edge_on_machined_boards() {
    let mut h = Harness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
    h.app.set_tool(Tool::Select);
    h.app.changed(&h.ctx);
    h.app.fit(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    // Outside front edge of the roof and left edge of the front panel.
    for id in [384, 809] {
        let model = &h.app.doc.model;
        let owner = model.root_entity(id);
        let (a, b) = model.points(&model.edges[&id]);
        let pos = h.at((a + b) * 0.5);
        let menu = open_context_menu(&mut h, pos);
        assert_eq!(h.app.selected, [owner].into());
        assert_eq!(h.app.picked_part_edge, Some((owner, id)));
        assert!(find_text_position(&menu, tr!("rel.title")).is_some());
        h.key(Key::Escape);
        h.frame(vec![], Modifiers::NONE);
        h.click(pos);
        assert_eq!(h.app.picked_part_edge, Some((owner, id)));
    }
}
