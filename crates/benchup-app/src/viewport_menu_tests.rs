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
        (tr!("pv.title"), tr!("sheet.project")),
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
    sheet_click(&mut h, tr!("sheet.local"));
    sheet_click(&mut h, tr!("pv.local"));
    sheet_click(&mut h, "Rail");
    assert!(h.app.doc.model.constraints.is_empty());
    sheet_click(&mut h, tr!("common.create"));
    assert_eq!(h.app.doc.model.constraints[&edge], benchup_core::Constraint::Variable("Rail".into()));
    assert_eq!(h.app.doc.model.edge_length(&h.app.doc.model.edges[&edge]), 1.5);
    let row = format!("{} · {} · #{edge}", tr!("app.length"), tr!("outliner.edge"));
    sheet_click(&mut h, &row);
    sheet_click(&mut h, tr!("pv.unlink"));
    assert!(!h.app.doc.model.constraints.is_empty());
    sheet_click(&mut h, tr!("pv.unlink"));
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
    // Explicit two-reference picking can still reach a closed part's edge.
    start_relation(&mut h);
    h.click(a);
    assert_eq!(h.app.pending_relation.unwrap().source, Some(parts[0].1));
    h.key(Key::Escape);
    // Returning to the first element immediately re-arms the chosen filter.
    assert_eq!(h.app.pending_relation.unwrap().source, None);
    assert!(h.app.selected.is_empty());
    assert_eq!(h.app.relation_edge_at(a, false), Some(parts[0].1));
    h.click(a);
    h.click(a);
    assert!(h.app.pending_relation.is_some());
    assert!(h.app.doc.model.relations.is_empty());
    h.click(b);
    assert!(h.app.pending_relation.is_none());
    assert!(h.app.doc.model.relations.is_empty());
    finish_relation(&mut h, tr!("sheet.same"));
    let source = parts[0].1;
    assert_eq!(h.app.doc.model.relations[&source].reference, parts[1].1);
    assert_eq!(h.app.doc.model.edit_context, None);
    let row = format!("{} · Rail · #{}", tr!("rel.coincident"),parts[1].1);
    sheet_click(&mut h,&row);
    sheet_click(&mut h,tr!("rel.reverse"));
    sheet_click(&mut h,tr!("common.apply"));
    let m = &h.app.doc.model;
    let (start,end) = m.points(&m.edges[&source]);
    assert!(start.x > end.x);
    sheet_click(&mut h,&row);
    sheet_click(&mut h,tr!("pv.unlink"));
    sheet_click(&mut h,tr!("pv.unlink"));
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

pub(super) fn sheet_click(h: &mut Harness, label: &str) {
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
    let pos=accessible_control_position(h,label);
    h.click(pos);
}

fn start_relation(h: &mut Harness) {
    if !h.app.variables_menu_open {
        sheet_click(h, tr!("pv.title"));
    }
    if h.app.constraint_target().is_some() {
        sheet_click(h, tr!("sheet.relate"));
    } else {
        sheet_click(h, tr!("sheet.add"));
        sheet_click(h, tr!("outliner.edge"));
        sheet_click(h, tr!("rel.link"));
    }
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
}

fn finish_relation(h:&mut Harness, action:&str) {
    let before=h.app.doc.model.clone();
    let pos=h.app.doc.history.position();
    sheet_click(h,action);
    sheet_click(h,tr!("sheet.move"));
    h.time+=1.;
    h.frame(vec![],Modifiers::NONE);
    assert_eq!(h.app.doc.model,before);
    assert_eq!(h.app.doc.history.position(),pos);
    sheet_click(h,tr!("sheet.return"));
    sheet_click(h,tr!("common.create"));
    assert_eq!(h.app.doc.history.position(),pos+1);
}

#[test]
fn constraint_add_clicks_a_closed_group_or_an_edge_without_opening_it() {
    let (mut h, assembly, edges) = relation_rails(&[0., 3.]);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    let original = h.app.doc.model.clone();
    let history = h.app.doc.history.position();
    sheet_click(&mut h, tr!("pv.title"));
    sheet_click(&mut h, tr!("sheet.add"));
    hover(&mut h, a);
    assert_eq!(h.app.hover, Some(assembly));
    assert!(h.app.relation_prompt().unwrap().contains(tr!("sheet.source_object")));
    h.click(a);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.constraint_target(), Some(assembly));
    assert_eq!(h.app.relationships.as_ref().unwrap().selection_target(), Some(assembly));
    sheet_click(&mut h, tr!("sheet.another"));
    sheet_click(&mut h, tr!("outliner.edge"));
    hover(&mut h, b);
    assert_eq!(h.app.hover, Some(edges[1]));
    assert!(h.app.relation_prompt().unwrap().contains(tr!("sheet.source_edge")));
    h.click(b);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.selected, [assembly].into());
    assert_eq!(h.app.constraint_target(), Some(edges[1]));
    assert_eq!(h.app.relationships.as_ref().unwrap().selection_target(), Some(edges[1]));
    sheet_click(&mut h, tr!("sheet.local"));
    h.key(Key::Escape);
    h.key(Key::Escape);
    assert_eq!(h.app.relation_edge_at(a, true), Some(edges[0]));
    sheet_click(&mut h, tr!("sheet.reference_object"));
    assert_eq!(h.app.relation_edge_at(a, false), Some(assembly));
    h.key(Key::Escape);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.doc.model, original);
    assert_eq!(h.app.doc.history.position(), history);
}

#[test]
fn constraint_add_filters_hidden_and_locked_sources() {
    let (mut h, _, edges) = relation_rails(&[0., 1., 2., 3.]);
    let locked = h.app.doc.model.parent(edges[1]).unwrap();
    let hidden = h.app.doc.model.parent(edges[2]).unwrap();
    h.app.doc.model.locked.insert(locked);
    h.app.doc.model.hidden.insert(hidden);
    h.app.changed(&h.ctx);
    sheet_click(&mut h, tr!("pv.title"));
    sheet_click(&mut h, tr!("sheet.add"));
    sheet_click(&mut h, tr!("outliner.edge"));
    for y in [1., 2.] {
        let pos = h.at(DVec3::new(2., y, 0.));
        assert_eq!(h.app.relation_edge_at(pos, false), None);
        h.click(pos);
        assert_eq!(h.app.pending_relation.unwrap().source, None);
    }
    assert!(h.app.selected.is_empty());
    h.key(Key::Escape);
    assert!(h.app.pending_relation.is_none());
}

#[test]
fn relational_pick_from_fx_targets_sibling_parts_inside_a_closed_assembly() {
    let (mut h, assembly, edges) = relation_rails(&[0., 3.]);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    hover(&mut h, a);
    assert_eq!(h.app.hover, Some(assembly));
    start_relation(&mut h);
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
    finish_relation(&mut h,tr!("sheet.same"));
    assert_eq!(h.app.doc.model.relations[&edges[0]].reference, edges[1]);
    assert_eq!(h.app.picked_part_primitive, Some((assembly, edges[0])));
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
    start_relation(&mut h);
    hover(&mut h, b);
    assert_eq!(h.app.hover, Some(edges[1]));
    h.key(Key::Escape);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.doc.model.edit_context, Some(group));
    assert_eq!(h.app.selected, [edges[0]].into());
    assert!(h.app.doc.model.relations.is_empty());
    start_relation(&mut h);
    h.click(b);
    finish_relation(&mut h,tr!("sheet.rigid"));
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
    start_relation(&mut h);
    hover(&mut h, a);
    assert_eq!(h.app.hover, Some(edges[0]));
    h.key(Key::Tab);
    assert_eq!(h.app.hover, Some(edges[2]));
    assert_eq!(h.app.inspector, inspector);
    h.click(a);
    assert_eq!(h.app.pending_relation.unwrap().source, Some(edges[2]));
    h.click(b);
    finish_relation(&mut h,tr!("sheet.parallel"));
    assert_eq!(h.app.doc.model.relations[&edges[2]].reference, edges[3]);
}

#[test]
fn relational_pick_from_viewport_context_menu_uses_the_exact_edge() {
    let (mut h, assembly, edges) = relation_rails(&[0., 3.]);
    let a = h.at(DVec3::X * 2.);
    let b = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    h.click(a);
    let menu = open_context_menu(&mut h, b);
    assert_eq!(h.app.picked_part_primitive, Some((assembly, edges[1])));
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
    assert_eq!(h.app.picked_part_primitive, Some((assembly, edges[1])));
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
        assert_eq!(h.app.picked_part_primitive, Some((owner, id)));
        assert!(find_text_position(&menu, tr!("rel.title")).is_some());
        h.key(Key::Escape);
        h.frame(vec![], Modifiers::NONE);
        h.click(pos);
        assert_eq!(h.app.constraint_target(), Some(owner));
        assert!(h.app.picked_part_primitive.is_none());
    }
}

#[test]
fn constraint_badges_hover_both_edges_and_edit_from_a_closed_assembly() {
    let (mut h, assembly, edges) = relation_rails(&[0., 3.]);
    let source = edges[0];
    h.app.doc.model.relate_edges(source, edges[1], benchup_core::RelationKind::Parallel).unwrap();
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let bounds = h.app.constraint_badges.obstacles();
    assert_eq!(bounds.len(), 2);
    let badge = bounds[1].center();
    assert!(badge.distance(h.at(DVec3::new(2., 3., 0.))) > 12.);
    hover(&mut h, badge);
    assert!(h.app.relation_overlay.is_some());
    assert!(h.app.selected.is_empty());
    h.click(badge);
    assert_eq!(h.app.selected, BTreeSet::from([assembly]));
    assert_eq!(h.app.constraint_target(), Some(edges[1]));
    assert_eq!(h.app.doc.model.edit_context, None);
    let row = accessible_control_position(&mut h, &format!("{} · Rail · #{source}", tr!("rel.parallel")));
    hover(&mut h, row);
    h.click(row);
    let remove = accessible_control_position(&mut h, tr!("pv.unlink"));
    h.click(remove);
    assert!(h.app.doc.model.relations.contains_key(&source));
    let confirm = accessible_control_position(&mut h, tr!("pv.unlink"));
    h.click(confirm);
    h.frame(vec![], Modifiers::NONE);
    assert!(h.app.constraint_badges.obstacles().is_empty());
    assert!(h.app.doc.model.relations.is_empty());
}

#[test]
fn constraint_badges_share_coincident_edges_and_follow_visibility() {
    let (mut h, _, edges) = relation_rails(&[0., 3.]);
    let m = &mut h.app.doc.model;
    m.relate_edges(edges[0], edges[1], benchup_core::RelationKind::Coincident).unwrap();
    m.define_length(None, "Rail", 4.).unwrap();
    m.constrain(edges[0], benchup_core::Constraint::Variable("Rail".into())).unwrap();
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let badges = h.app.constraint_badges.obstacles();
    assert_eq!(badges.len(), 2);
    assert!(!badges[0].intersects(badges[1]));
    h.app.doc.model.hidden.insert(edges[0]);
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    assert_eq!(h.app.constraint_badges.obstacles().len(), 1);
    h.app.doc.display.edges = false;
    h.frame(vec![], Modifiers::NONE);
    assert!(h.app.constraint_badges.obstacles().is_empty());
}

fn side_table_badges() -> Harness {
    let mut h = Harness::new();
    h.app.doc =
        crate::project_files::decode(include_bytes!("../../../assets/start/side-table.bup"))
            .unwrap();
    h.app.doc.display.x_ray = false;
    h.app.set_tool(Tool::Select);
    h.app.changed(&h.ctx);
    h.app.fit(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    h
}

#[test]
fn exploded_inspection_clears_relationships_and_their_hit_targets() {
    let mut h = side_table_badges();
    h.click(h.app.constraint_badges.obstacles()[0].center());
    let output = h.frame(vec![], Modifiers::NONE);
    assert!(h.app.relationships.is_some());
    let selection = h.app.selected.clone();
    let button = find_text_position(&output, tr!("design.exploded_view")).unwrap();
    h.click(button);
    assert!(h.app.design_exploded());
    assert!(h.app.relationships.is_none());
    assert!(h.app.constraint_badges.obstacles().is_empty());
    assert_eq!(h.app.selected, selection);
}

#[test]
fn constraint_badges_follow_surface_visibility_while_orbiting_the_table() {
    let mut h = side_table_badges();
    h.app.set_tool(Tool::Orbit);
    let start = h.app.viewport.center();
    for projection in [
        benchup_core::Projection::Parallel,
        benchup_core::Projection::Perspective,
    ] {
        h.app.doc.camera.projection = projection;
        // Start above the front right corner. Both anchored edges are exposed.
        h.app.doc.camera.pitch = 0.62;
        h.app.doc.camera.yaw = -0.9;
        h.frame(vec![], Modifiers::NONE);
        assert_eq!(h.app.constraint_badges.obstacles().len(), 2);
        h.pointer(start, PointerButton::Primary, true, false);
        // Look across the table from the opposite corner, just below the
        // tabletop. Its top front edge is now hidden by the board.
        let end = start + egui::vec2(-415., -100.);
        let output = h.frame(vec![Event::PointerMoved(end)], Modifiers::NONE);
        assert!(h.app.navigating());
        assert!(h.app.constraint_badges.obstacles().len() < 2);
        let hidden = h.app.constraint_badges.obstacles().to_vec();
        h.pointer(end, PointerButton::Primary, false, false);
        assert_eq!(h.app.constraint_badges.obstacles(), hidden);
        if hidden.is_empty() {
            assert!(find_text_position(&output, "fx").is_none());
        }
        h.app.doc.display.x_ray = true;
        h.frame(vec![], Modifiers::NONE);
        assert_eq!(h.app.constraint_badges.obstacles().len(), 2);
        h.app.doc.display.x_ray = false;
    }
}

#[test]
fn constraint_badges_move_to_visible_spans_and_leave_no_hit_target_behind_a_board() {
    let (mut h, _, edges) = relation_rails(&[0.]);
    h.app.doc.camera.projection = benchup_core::Projection::Parallel;
    let m = &mut h.app.doc.model;
    m.define_length(None, "Rail", 4.).unwrap();
    m.constrain(edges[0], benchup_core::Constraint::Variable("Rail".into()))
        .unwrap();
    let cover = ui_solid_box(m, DVec3::new(1.25, -0.5, 0.5), DVec3::new(2.75, 0.5, 1.));
    h.app.changed(&h.ctx);
    h.app.fit(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let midpoint = h.at(DVec3::X * 2.);
    let badge = h.app.constraint_badges.obstacles()[0];
    assert!((badge.center().x - midpoint.x).abs() > (h.at(DVec3::X * 1.25).x - midpoint.x).abs());
    h.app.doc.model.hidden.insert(cover);
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let pos = h.app.constraint_badges.obstacles()[0].center();
    assert!((pos.x - midpoint.x).abs() < 1.);
    assert!(h.app.constraint_badge_at(pos));
    ui_solid_box(
        &mut h.app.doc.model,
        DVec3::new(-1., -1., 1.1),
        DVec3::new(5., 1., 1.2),
    );
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    assert!(h.app.constraint_badges.obstacles().is_empty());
    assert!(!h.app.constraint_badge_at(pos));
    h.app.doc.display.face_style = benchup_core::FaceStyle::Wireframe;
    h.frame(vec![], Modifiers::NONE);
    assert!(h.app.constraint_badge_at(pos));
}

#[test]
fn constraint_badges_track_the_rendered_camera_during_orbit_without_stealing_drags() {
    for (tool, button) in [
        (Tool::Select, PointerButton::Middle),
        (Tool::Orbit, PointerButton::Primary),
    ] {
        let mut h = side_table_badges();
        h.app.set_tool(tool);
        h.frame(vec![], Modifiers::NONE);
        let initial = h.app.constraint_badges.obstacles().to_vec();
        assert_eq!(initial.len(), 2);
        let start = initial[0].center();
        let yaw = h.app.doc.camera.yaw;
        h.pointer(start, button, true, false);
        let end = start + egui::vec2(-42., -35.);
        let output = h.frame(vec![Event::PointerMoved(end)], Modifiers::NONE);
        assert!(h.app.navigating());
        assert_ne!(h.app.doc.camera.yaw, yaw);
        let during = h.app.constraint_badges.obstacles().to_vec();
        assert_eq!(during.len(), 2);
        assert_ne!(initial, during);
        for &rect in &during {
            text_position_in(&output, "fx", rect);
        }
        h.pointer(end, button, false, false);
        assert_eq!(h.app.constraint_badges.obstacles(), during);
        assert!(h.app.selected.is_empty());
    }
}

#[test]
fn relationship_badge_traces_shared_reference_edits_preview_and_undo() {
    use benchup_core::RelationKind::{Distance, Parallel};
    let (mut h, assembly, edges) = relation_rails(&[0., 3., 6.]);
    let [a, b, c] = [edges[0], edges[1], edges[2]];
    h.app.doc.display.units.length = benchup_core::LengthUnit::Meters;
    h.app.doc.model.relate_edges(a, b, Distance).unwrap();
    h.app.doc.model.relate_edges(c, b, Parallel).unwrap();
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let original = h.app.doc.model.clone();
    let position = h.app.doc.history.position();
    let badge = h.app.constraint_badges.obstacles()[1].center();
    h.click(badge);
    assert_eq!(h.app.constraint_target(), Some(b));
    let _ = accessible_control_position(&mut h, &format!("{} · Rail · #{c}", tr!("rel.parallel")));
    let line = h.at(DVec3::new(2., 0.75, 0.));
    assert!(h.app.constraint_badge_at(line));
    h.click(line);
    assert_eq!(h.app.selected, BTreeSet::from([assembly]));
    let edit = |h: &mut Harness, text: &str| {
        let pos = accessible_control_position(h, &format!("{} (m)", tr!("rel.distance")));
        hover(h, pos);
        h.click(pos);
        let modifiers = Modifiers::COMMAND;
        for pressed in [true, false] {
            h.frame(vec![Event::Key {
                key: Key::A, pressed, physical_key: None, repeat: false, modifiers,
            }], modifiers);
        }
        h.frame(vec![Event::Text(text.into())], Modifiers::NONE);
        h.frame(vec![], Modifiers::NONE);
    };
    edit(&mut h, "2");
    assert_eq!(h.app.doc.model, original);
    assert_eq!(h.app.doc.history.position(), position);
    let preview = h.app.relationship_preview().unwrap();
    assert_eq!(preview.relations[&a].gap(preview), 2.);
    assert_eq!(preview.points(&preview.edges[&a]).0.y, 1.);
    let cancel = accessible_control_position(&mut h, tr!("common.cancel"));
    h.click(cancel);
    assert!(h.app.relationship_preview().is_none());
    assert_eq!(h.app.doc.model, original);
    let row = accessible_control_position(&mut h, &format!("{} · Rail · #{a}", tr!("rel.distance")));
    h.click(row);
    edit(&mut h, "-1");
    assert!(h.app.relationship_preview().is_none());
    edit(&mut h, "4");
    let apply = accessible_control_position(&mut h, tr!("common.apply"));
    h.click(apply);
    assert_eq!(h.app.doc.history.position(), position + 1);
    assert_eq!(h.app.doc.model.relations[&a].gap(&h.app.doc.model), 4.);
    assert_eq!(h.app.doc.model.relations[&c], original.relations[&c]);
    let bytes = crate::project_files::encode(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
    let restored = crate::project_files::decode(&bytes).unwrap();
    assert_eq!(restored.model.relations, h.app.doc.model.relations);
    let undo = accessible_control_position(&mut h, tr!("common.undo"));
    h.click(undo);
    assert_eq!(h.app.doc.model, original);
    h.key(Key::Escape);
    assert!(h.app.relationships.is_none());
}

pub(super) fn distance_relationship_workspace() -> (Harness, u64, Pos2) {
    let (mut h, _, edges) = relation_rails(&[0., 3.]);
    let (a, b) = (edges[0], edges[1]);
    h.app
        .doc
        .model
        .relate_edges(a, b, benchup_core::RelationKind::Distance)
        .unwrap();
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    h.click(h.app.constraint_badges.obstacles()[0].center());
    let line = h.at(DVec3::new(2., 0.75, 0.));
    (h, b, line)
}

#[test]
fn relationship_visibility_keeps_rows_editable_without_invisible_hit_targets() {
    let (mut h, b, line) = distance_relationship_workspace();
    let toggle = accessible_control_position(&mut h, tr!("rel.hide_on_model"));
    assert!(h.app.constraint_badge_at(line));
    let original = h.app.doc.model.clone();
    let pos = h.app.doc.history.position();
    h.click(toggle);
    assert!(!h.app.doc.display.show_relationships);
    let row =
        accessible_control_position(&mut h, &format!("{} · Rail · #{b}", tr!("rel.distance")));
    assert!(!h.app.constraint_badge_at(line));
    assert_eq!(h.app.constraint_badges.obstacles().len(), 1);
    h.click(row);
    let toggle = accessible_control_position(&mut h, tr!("rel.show_on_model"));
    h.click(toggle);
    let cancel = accessible_control_position(&mut h, tr!("common.cancel"));
    h.click(cancel);
    assert!(h.app.doc.display.show_relationships);
    // Cancel invalidates the editor's hit targets. The overview rebuilds them on repaint.
    h.frame(vec![], Modifiers::NONE);
    assert!(h.app.constraint_badge_at(line));
    assert_eq!(h.app.doc.history.position(), pos);
    assert_eq!(h.app.doc.model, original);
}

#[test]
fn relationship_editor_keeps_visibility_by_the_title_and_actions_separate() {
    let (mut h, b, _) = distance_relationship_workspace();
    let row = format!("{} · Rail · #{b}", tr!("rel.distance"));
    sheet_click(&mut h, &row);
    let hide = accessible_control_rect(&mut h, tr!("rel.hide_on_model"));
    let output = hover(&mut h, Pos2::ZERO);
    let title = find_text_position(&output, tr!("sheet.edit_relation")).unwrap();
    assert!(title.x < hide.left() && (title.y - hide.center().y).abs() < 2.);
    assert!(hide.contains(find_text_position(&output, tr!("rel.hide_links")).unwrap()));
    h.click(hide.center());
    let show = accessible_control_rect(&mut h, tr!("rel.show_on_model"));
    let output = hover(&mut h, Pos2::ZERO);
    assert!(show.contains(find_text_position(&output, tr!("rel.show_links")).unwrap()));
    assert_eq!(hide.right(), show.right());

    let unlink = accessible_control_rect(&mut h, tr!("pv.unlink"));
    let apply = accessible_control_rect(&mut h, tr!("common.apply"));
    let cancel = accessible_control_rect(&mut h, tr!("common.cancel"));
    assert!(unlink.right() + 24. < apply.left());
    assert!(apply.right() < cancel.left());
    assert_eq!(unlink.center().y, apply.center().y);
    assert_eq!(apply.center().y, cancel.center().y);

    // A fixed Button::fill silently disables hover feedback.
    let preview = accessible_control_rect(&mut h, tr!("sheet.try"));
    let fill = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(r)
                    if r.rect.contains(preview.center())
                        && (r.rect.width() - preview.width()).abs() < 3. =>
                {
                    Some(r.fill)
                }
                _ => None,
            })
            .expect("trial button background")
    };
    let hovered = hover(&mut h, preview.center());
    assert_ne!(fill(&output), fill(&hovered));
}

#[test]
fn relationship_sheet_header_drag_preserves_camera_and_stays_in_viewport() {
    let (mut h, b, _) = distance_relationship_workspace();
    let panel = |h: &Harness| {
        egui::AreaState::load(&h.ctx, selection_toolbar::layer_id().id)
            .unwrap()
            .rect()
    };
    let row = format!("{} · Rail · #{b}", tr!("rel.distance"));
    let item = accessible_control_position(&mut h, &row);
    let original = panel(&h);
    let camera = h.app.doc.camera.clone();
    let history = h.app.doc.history.position();
    let header = original.min + egui::vec2(85., 32.);
    assert_eq!(hover(&mut h, header).platform_output.cursor_icon, egui::CursorIcon::Default);
    h.click(header);
    assert_eq!(h.app.constraint_sheet_position, None);
    let delta = egui::vec2(
        if original.center().x > h.app.viewport.center().x {
            -120.
        } else {
            120.
        },
        -40.,
    );
    h.pointer(header, PointerButton::Primary, true, false);
    let moving = hover(&mut h, header + delta);
    assert_eq!(
        moving.platform_output.cursor_icon,
        egui::CursorIcon::Grabbing
    );
    assert_eq!(panel(&h).min, original.min + delta);
    assert_eq!(h.app.constraint_sheet_position, None);
    h.pointer(header + delta, PointerButton::Primary, false, false);
    assert!(h.app.constraint_sheet_position.is_some());
    assert_eq!(accessible_control_position(&mut h, &row), item + delta);
    h.click(item + delta);
    let _ = accessible_control_position(&mut h, tr!("common.cancel"));
    let back = panel(&h).min + egui::vec2(85., 32.);
    assert_eq!(hover(&mut h, back).platform_output.cursor_icon, egui::CursorIcon::Default);
    let grip = panel(&h).center_top() + egui::vec2(0., 8.);
    h.pointer(grip, PointerButton::Primary, true, false);
    for corner in [Pos2::ZERO, h.size.to_pos2()] {
        hover(&mut h, corner);
        assert!(h.app.viewport.contains_rect(panel(&h)));
        assert!(panel(&h).center().distance(corner) < h.app.viewport.center().distance(corner));
    }
    h.pointer(h.size.to_pos2(), PointerButton::Primary, false, false);
    let saved = h.app.constraint_sheet_position;
    assert_eq!(h.app.doc.camera, camera);
    h.size = egui::vec2(1120., 720.);
    // Let the Area remeasure at the compact width before looking up the close button.
    h.frame(vec![], Modifiers::NONE);
    h.frame(vec![], Modifiers::NONE);
    assert!(h.app.viewport.contains_rect(panel(&h)));
    assert_eq!(h.app.constraint_sheet_position, saved);
    // The native window also has a control named Close. Target the sheet's ×.
    h.click(panel(&h).right_top() + egui::vec2(-32., 33.));
    assert!(h.app.relationships.is_none());
    assert_eq!(h.app.doc.history.position(), history);
}

#[test]
fn relationship_scroll_keeps_header_legend_and_camera_fixed() {
    let (mut h, _, edges) = relation_rails(&[0., 2., 4., 6., 8., 10., 12.]);
    let root = edges[0];
    for &edge in &edges[1..] {
        h.app
            .doc
            .model
            .relate_edges(edge, root, benchup_core::RelationKind::Parallel)
            .unwrap();
    }
    h.app.changed(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    h.click(h.app.constraint_badges.obstacles()[1].center());
    assert_eq!(h.app.constraint_target(), Some(root));
    let header = accessible_control_position(&mut h, tr!("rel.hide_on_model"));
    let row = |id| format!("{} · Rail · #{id}", tr!("rel.parallel"));
    let middle = accessible_control_position(&mut h, &row(edges[2]));
    let before = hover(&mut h, middle);
    let legend = find_text_position(&before, tr!("rel.reference_edge")).unwrap();
    let camera = h.app.doc.camera.clone();
    h.frame(
        vec![viewport_scroll_event(
            egui::MouseWheelSource::Wheel,
            egui::TouchPhase::Move,
            egui::vec2(0., -16.),
            false,
        )],
        Modifiers::NONE,
    );
    for _ in 0..15 {
        h.frame(vec![], Modifiers::NONE);
    }
    let end = accessible_control_position(&mut h, &row(edges[6]));
    assert!(end.y > middle.y && end.y < legend.y);
    assert_eq!(
        header,
        accessible_control_position(&mut h, tr!("rel.hide_on_model"))
    );
    let after = h.frame(vec![], Modifiers::NONE);
    assert_eq!(
        legend,
        find_text_position(&after, tr!("rel.reference_edge")).unwrap()
    );
    assert_eq!(h.app.doc.camera, camera);
    h.click(end);
    let back = accessible_control_position(&mut h, tr!("common.cancel"));
    h.click(back);
    assert_eq!(end, accessible_control_position(&mut h, &row(edges[6])));
}

#[test]
fn relational_pick_face_point_and_whole_group_from_the_same_viewport() {
    let mut h = Harness::new();
    let m = &mut h.app.doc.model;
    let [a, b] = [0., 4.].map(|y| {
        let p = DVec3::Y * y;
        let e = m.add_edge(p, p + DVec3::X * 3.).unwrap();
        let f = m.add_edge(p + DVec3::X * 3., p + DVec3::Y * 2.).unwrap();
        let g = m.add_edge(p + DVec3::Y * 2., p).unwrap();
        let face = *m.faces.keys().next_back().unwrap();
        m.make_object(&[e, f, g, face].into(), false, "Panel").unwrap()
    });
    let [fa, fb] = [a, b].map(|id| *m.objects[&id].entities.iter().find(|id| m.faces.contains_key(id)).unwrap());
    let corner = m.faces[&fb].vertices.iter().find(|v| m.vertices[v].position == DVec3::Y * 4.).copied().unwrap();
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.set_tool(Tool::Select);
    h.app.changed(&h.ctx);
    h.app.fit(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let face = h.at(DVec3::new(0.9, 4.5, 0.));
    let point = h.at(DVec3::Y * 4.);
    for (id, kind, pixel, expected) in [
        (fa, benchup_core::RelationKind::Parallel, face, fb),
        (fa, benchup_core::RelationKind::Distance, point, corner),
        (a, benchup_core::RelationKind::Rigid, face, b),
    ] {
        h.app.begin_relation(Some(id), kind, &h.ctx);
        assert_eq!(h.app.relation_edge_at(pixel, false), Some(expected));
        h.app.cancel_relation(&h.ctx);
    }
    sheet_click(&mut h, tr!("pv.title"));
    sheet_click(&mut h, tr!("sheet.add"));
    sheet_click(&mut h, tr!("outliner.edge"));
    assert_eq!(h.app.relation_edge_at(face, false), None);
    sheet_click(&mut h, tr!("outliner.face"));
    assert_eq!(h.app.relation_edge_at(face, false), Some(fb));
    h.click(face);
    assert_eq!(h.app.constraint_target(), Some(fb));
    h.key(Key::Escape);
    sheet_click(&mut h, tr!("pv.point"));
    assert_eq!(h.app.relation_edge_at(face, false), None);
    assert_eq!(h.app.relation_edge_at(point, true), Some(corner));
    h.click(point);
    assert_eq!(h.app.constraint_target(), Some(corner));
    assert_eq!(h.app.doc.model.edit_context, None);
    sheet_click(&mut h, tr!("pv.title"));
    h.app.navigate_context(Some(a), &h.ctx);
    h.frame(vec![], Modifiers::NONE);
    h.click(h.at(DVec3::new(0.9, 0.5, 0.)));
    assert_eq!(h.app.constraint_target(), Some(fa));
    start_relation(&mut h);
    h.click(face);
    sheet_click(&mut h, tr!("sheet.parallel"));
    sheet_click(&mut h, tr!("common.create"));
    assert_eq!(h.app.doc.model.relations[&fa].reference, fb);
    h.app.undo(&h.ctx, false);
    assert!(h.app.doc.model.relations.is_empty());
}

fn closed_group_reference_workspace() -> (Harness, u64, u64, u64, Pos2) {
    let mut h = Harness::new();
    let model = &mut h.app.doc.model;
    let [(a, _), (b, edge)] = [0., 3.].map(|y| {
        let start = DVec3::Y * y;
        let id = model.add_edge(start, start + DVec3::X * 4.).unwrap();
        let part = model.make_object(&[id].into(), false, "Rail").unwrap();
        let group = model.make_object(&[part].into(), false, "Frame").unwrap();
        let child = *model.objects[&group].entities.first().unwrap();
        let edge = *model.objects[&child].entities.first().unwrap();
        (group, edge)
    });
    h.app.doc.camera.set_standard_view(benchup_core::StandardView::Top);
    h.app.set_tool(Tool::Select);
    h.app.changed(&h.ctx);
    h.app.fit(&h.ctx);
    h.frame(vec![], Modifiers::NONE);
    let first = h.at(DVec3::X * 2.);
    let second = h.at(DVec3::X * 2. + DVec3::Y * 3.);
    h.click(first);
    assert_eq!(h.app.constraint_target(), Some(a));
    sheet_click(&mut h, tr!("pv.title"));
    h.frame(vec![Event::PointerGone], Modifiers::NONE);
    assert_eq!(h.app.selected, [a].into());
    assert_eq!(h.app.scene_cache.key.as_ref().unwrap().selected, [a].into());
    sheet_click(&mut h, tr!("sheet.rigid"));
    assert_eq!(h.app.pending_relation.unwrap().source, Some(a));
    assert_eq!(h.app.relation_edge_at(first, false), None);
    assert_eq!(h.app.relation_edge_at(second, false), Some(b));
    (h, a, b, edge, second)
}

#[test]
fn constraint_toolbar_uses_closed_assemblies_for_both_sides() {
    let (mut h, a, b, _, second) = closed_group_reference_workspace();
    h.click(second);
    sheet_click(&mut h, tr!("common.create"));
    assert_eq!(h.app.doc.model.relations[&a].reference, b);
    assert_eq!(h.app.doc.model.relations[&a].kind, benchup_core::RelationKind::Rigid);
}

#[test]
fn constraint_reference_mode_limits_pointer_and_tab_to_nested_edges() {
    let (mut h, a, b, edge, second) = closed_group_reference_workspace();
    let before = h.app.doc.model.clone();
    for _ in 0..4 {
        let id = h.app.relation_edge_at(second, true).unwrap();
        assert!(before.objects.contains_key(&id));
    }
    sheet_click(&mut h, tr!("outliner.edge"));
    assert_eq!(h.app.selected, [a].into());
    assert_eq!(h.app.doc.model.edit_context, None);
    let source = h.at(DVec3::X * 2.);
    let endpoint = h.at(DVec3::Y * 3.);
    assert_eq!(h.app.relation_edge_at(source, false), None);
    assert_eq!(h.app.relation_edge_at(endpoint, false), Some(edge));
    assert_eq!(h.app.relation_edge_at(second, true), Some(edge));
    let output = hover(&mut h, second);
    assert_eq!(output.platform_output.cursor_icon, egui::CursorIcon::Crosshair);
    assert_eq!(h.app.scene_cache.key.as_ref().unwrap().selected, [a].into());
    assert_eq!(h.app.hover, Some(edge));
    sheet_click(&mut h, tr!("sheet.reference_object"));
    assert_eq!(h.app.hover, None);
    assert_eq!(h.app.relation_edge_at(second, false), Some(b));
    sheet_click(&mut h, tr!("outliner.edge"));
    h.click(second);
    sheet_click(&mut h, tr!("common.create"));
    assert_eq!(h.app.doc.model.relations[&a].reference, edge);
    assert_eq!(h.app.doc.model.relations[&a].kind, benchup_core::RelationKind::Rigid);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn constraint_scope_button_picks_only_the_reference_part_or_its_parents() {
    let (mut h, a, b, edge, second) = closed_group_reference_workspace();
    let first = h.at(DVec3::X * 2.);
    let rail = h.app.doc.model.parent(edge).unwrap();
    let button = format!("{} · Rail · #{rail}", tr!("sheet.select_element"));
    sheet_click(&mut h, tr!("outliner.edge"));
    h.click(second);
    let before = h.app.doc.model.clone();
    sheet_click(&mut h, &button);
    assert_eq!(h.app.relation_edge_at(first, false), None);
    h.click(first);
    assert!(h.app.pending_relation.is_some());
    let output = hover(&mut h, second);
    assert_eq!(output.platform_output.cursor_icon, egui::CursorIcon::Crosshair);
    assert_eq!(h.app.hover, Some(rail));
    assert_eq!(h.app.scene_cache.key.as_ref().unwrap().outliner_hover, [rail].into());
    h.key(Key::Tab);
    assert_eq!(h.app.hover, Some(b));
    assert_eq!(h.app.scene_cache.key.as_ref().unwrap().outliner_hover, [b].into());
    h.key(Key::Escape);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.relationship_preview().unwrap().relations[&a].scopes, [None; 2]);
    sheet_click(&mut h, &button);
    hover(&mut h, second);
    h.key(Key::Tab);
    h.click(second);
    assert!(h.app.pending_relation.is_none());
    assert_eq!(h.app.doc.model, before);
    let preview = h.app.relationship_preview().unwrap();
    assert_eq!(preview.relations[&a].scopes, [None, Some(b)]);
    assert_eq!(preview.relations[&a].reference, edge);
    sheet_click(&mut h, tr!("common.create"));
    assert_eq!(h.app.doc.model.relations[&a].scopes, [None, Some(b)]);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
}
