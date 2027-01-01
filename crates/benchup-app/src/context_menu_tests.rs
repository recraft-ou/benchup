use super::*;

fn object(h: &mut Harness, name: &str, component: bool, offset: DVec3) -> u64 {
    let edge = h
        .app
        .doc
        .model
        .add_edge(offset, offset + DVec3::X * 2.)
        .unwrap();
    h.app
        .doc
        .model
        .make_object(&BTreeSet::from([edge]), component, name)
        .unwrap()
}

fn outliner_row(h: &mut Harness, label: &str) -> Pos2 {
    h.frame(vec![], egui::Modifiers::NONE);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    outliner_drag::outliner_position(h, &output, label)
}

fn part_submenu(h: &mut Harness, name: &str, submenu: &str) -> egui::FullOutput {
    let row = outliner_row(h, name);
    assignment_at(h, row, submenu)
}

fn assignment_at(h: &mut Harness, point: Pos2, submenu: &str) -> egui::FullOutput {
    let menu = open_context_menu(h, point);
    let item = menu_text_position(&menu, submenu);
    h.frame(vec![egui::Event::PointerMoved(item)], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE)
}

#[test]
fn quick_flip_menu_mirrors_selected_parts_together_and_respects_locks() {
    let mut h = Harness::with_outliner();
    let a = object(&mut h, "Group", false, DVec3::ZERO);
    let b = object(&mut h, "Component", true, DVec3::Y * 3.);
    let other = object(&mut h, "Other", false, DVec3::Y * 8.);
    let selected = BTreeSet::from([a, b]);
    h.app.selected = selected.clone();
    let before = h.app.doc.model.clone();
    let menu = part_submenu(&mut h, "Group", "Flip");
    h.click(flip_row(&menu, "World axes", "Y axis"));
    assert_eq!(h.app.selected, selected);
    assert_eq!(h.app.doc.history.undo_label(), Some("Flip Y"));
    assert_eq!(h.app.doc.model.objects[&b].kind, before.objects[&b].kind);
    for (part, y) in [(a, 0.), (b, -3.), (other, 8.)] {
        let center = h.app.doc.model.selection_center(&BTreeSet::from([part])).unwrap();
        assert_eq!(center, DVec3::new(1., y, 0.));
    }
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);

    h.app.doc.model.locked.insert(b);
    h.app.selected = selected;
    let locked = h.app.doc.model.clone();
    let menu = part_submenu(&mut h, "Group", "Flip");
    h.click(flip_row(&menu, "Object axes", "X axis"));
    assert_eq!(h.app.doc.model, locked);
    assert_eq!(h.app.doc.history.undo_label(), None);
}

#[test]
fn outliner_tag_submenu_swaps_and_clears_the_selection_in_one_edit() {
    let mut h = Harness::with_outliner();
    let a = object(&mut h, "First", false, DVec3::ZERO);
    let b = object(&mut h, "Second", true, DVec3::Y * 2.);
    let other = object(&mut h, "Other", false, DVec3::Y * 4.);
    let old = h.app.doc.model.add_tag("External").unwrap();
    let new = h.app.doc.model.add_tag("Internal").unwrap();
    h.app
        .doc
        .model
        .assign_tag(&BTreeSet::from([a, other]), Some(old))
        .unwrap();
    h.app.selected = BTreeSet::from([a, b]);
    let before = h.app.doc.model.clone();
    let menu = part_submenu(&mut h, "First", tr!("sidebar.tags"));
    h.click(menu_text_position(&menu, "Internal"));
    assert_eq!(h.app.doc.model.entity_tags[&a], new);
    assert_eq!(h.app.doc.model.entity_tags[&b], new);
    assert_eq!(h.app.doc.model.entity_tags[&other], old);
    assert_eq!(
        h.app.doc.history.undo_label(),
        Some(tr!("tag_menu.assign_tag"))
    );
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.selected.clear();
    let menu = part_submenu(&mut h, "First", tr!("sidebar.tags"));
    h.click(menu_text_position(&menu, tr!("common.clear")));
    assert!(!h.app.doc.model.entity_tags.contains_key(&a));
    assert_eq!(h.app.doc.model.entity_tags[&other], old);
}

#[test]
fn outliner_material_submenu_offers_project_and_catalog_stock_and_respects_locks() {
    let mut h = Harness::with_outliner();
    let a = object(&mut h, "Beam", false, DVec3::ZERO);
    let other = object(&mut h, "Other", true, DVec3::Y * 2.);
    let oak = stock_settings::Stock {
        name: "Test oak".into(),
        ..Default::default()
    };
    let pine = stock_settings::Stock {
        name: "Test pine".into(),
        ..Default::default()
    };
    h.app.general_settings.stock.wood.push(pine.clone());
    h.app
        .doc
        .model
        .stock_materials
        .insert(oak.id, oak.definition());
    h.app
        .doc
        .model
        .objects
        .get_mut(&a)
        .unwrap()
        .stock_material_id = Some(oak.id);
    h.app.selected = BTreeSet::from([other]);
    let before = h.app.doc.model.clone();
    let choice = selection_toolbar::material_label(&pine.definition(), h.app.doc.display.units);
    let menu = part_submenu(&mut h, "Beam", tr!("sidebar.materials"));
    menu_text_position(&menu, &selection_toolbar::material_label(&oak.definition(), h.app.doc.display.units));
    h.click(menu_text_position(&menu, &choice));
    assert_eq!(h.app.doc.model.objects[&a].stock_material_id, Some(pine.id));
    assert_eq!(h.app.doc.model.objects[&other].stock_material_id, None);
    assert_eq!(h.app.doc.model.stock_materials[&pine.id], pine.definition());
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.doc.model.locked.insert(a);
    let menu = part_submenu(&mut h, "Beam · Locked", tr!("sidebar.materials"));
    assert!(find_text_position(&menu, &choice).is_none());
}

#[test]
fn outliner_shift_click_selects_and_adjusts_ranges_in_both_directions() {
    let mut h = Harness::with_outliner();
    let a = object(&mut h, "First", false, DVec3::ZERO);
    let b = object(&mut h, "Second", false, DVec3::Y * 2.);
    let c = object(&mut h, "Hidden", false, DVec3::Y * 4.);
    let d = object(&mut h, "Locked", false, DVec3::Y * 6.);
    let e = object(&mut h, "Last", false, DVec3::Y * 8.);
    h.app.doc.model.hidden.insert(c);
    h.app.doc.model.locked.insert(d);
    let modified_click = |h: &mut Harness, label, modifiers| {
        let pos = outliner_row(h, label);
        h.pointer_with_modifiers(pos, egui::PointerButton::Primary, true, modifiers);
        h.pointer_with_modifiers(pos, egui::PointerButton::Primary, false, modifiers);
    };

    modified_click(&mut h, "First", egui::Modifiers::NONE);
    modified_click(&mut h, "Last", egui::Modifiers::SHIFT);
    assert_eq!(h.app.selected, BTreeSet::from([a, b, c, d, e]));
    modified_click(&mut h, "Second", egui::Modifiers::SHIFT);
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    // Repeating Shift-click keeps the range selected instead of toggling it off.
    modified_click(&mut h, "Second", egui::Modifiers::SHIFT);
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    assert_eq!(h.app.doc.model.edit_context, None);

    modified_click(&mut h, "Last", egui::Modifiers::NONE);
    modified_click(&mut h, "Second", egui::Modifiers::SHIFT);
    assert_eq!(h.app.selected, BTreeSet::from([b, c, d, e]));

    modified_click(&mut h, "First", egui::Modifiers::NONE);
    modified_click(&mut h, "Last", egui::Modifiers::CTRL);
    assert_eq!(h.app.selected, BTreeSet::from([a, e]));
    modified_click(
        &mut h,
        "Hidden",
        egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
    );
    assert_eq!(h.app.selected, BTreeSet::from([a, c, d, e]));
    assert!(h.app.doc.model.is_hidden(c));
    assert!(h.app.doc.model.is_locked(d));
}

#[test]
fn outliner_modifier_clicks_toggle_visible_hidden_and_locked_items() {
    for modifiers in [egui::Modifiers::CTRL, egui::Modifiers::COMMAND] {
        let mut h = Harness::with_outliner();
        let a = object(&mut h, "First", false, DVec3::ZERO);
        let b = object(&mut h, "Second", false, DVec3::Y * 2.);
        let c = object(&mut h, "Hidden", false, DVec3::Y * 4.);
        let d = object(&mut h, "Locked", false, DVec3::Y * 6.);
        h.app.doc.model.hidden.insert(c);
        h.app.doc.model.locked.insert(d);
        let first = outliner_row(&mut h, "First");
        h.click(first);
        assert_eq!(h.app.selected, BTreeSet::from([a]));
        for (label, expected) in [
            ("Second", BTreeSet::from([a, b])),
            ("Hidden", BTreeSet::from([a, b, c])),
            ("Locked · Locked", BTreeSet::from([a, b, c, d])),
            ("Second", BTreeSet::from([a, c, d])),
            // A rapid second modifier-click must toggle, rather than enter the group.
            ("Second", BTreeSet::from([a, b, c, d])),
        ] {
            let pos = outliner_row(&mut h, label);
            h.pointer_with_modifiers(pos, egui::PointerButton::Primary, true, modifiers);
            h.pointer_with_modifiers(pos, egui::PointerButton::Primary, false, modifiers);
            assert_eq!(h.app.selected, expected, "{modifiers:?}");
            assert_eq!(h.app.doc.model.edit_context, None);
        }
        assert!(h.app.doc.model.hidden.contains(&c));
        assert!(h.app.doc.model.is_locked(d));

        let hidden = outliner_row(&mut h, "Hidden");
        let menu = open_context_menu(&mut h, hidden);
        assert_eq!(h.app.selected, BTreeSet::from([a, b, c, d]));
        h.click(text_position(&menu, "Unhide"));
        assert!(!h.app.doc.model.is_hidden(c));
        assert!(h.app.doc.model.is_locked(d));
    }
}

#[test]
fn outliner_and_viewport_offer_the_same_object_commands() {
    let mut h = Harness::with_outliner();
    let id = object(&mut h, "Beam", false, DVec3::ZERO);
    let row = outliner_row(&mut h, "Beam");
    let menu = open_context_menu(&mut h, row);
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    let commands = [
        "Rename…",
        "Edit Group",
        "Make Group…",
        "Create Component…",
        "Ungroup",
        "Explode",
        "Cut",
        "Copy",
        "Paste",
        "Paste in Place",
        "Delete",
        "Clean aligned vertices",
        "Hide",
        "Lock",
    ];
    for command in commands {
        text_position(&menu, command);
    }
    h.key(Key::Escape);
    let point = h.at(DVec3::X);
    let menu = open_context_menu(&mut h, point);
    for command in commands {
        text_position(&menu, command);
    }
}

#[test]
fn outliner_context_menu_expands_and_collapses_selected_subtrees() {
    let mut h = Harness::with_outliner();
    h.ctx
        .style_mut_of(h.ctx.theme(), |style| style.animation_time = 0.);
    let child = object(&mut h, "Child", true, DVec3::ZERO);
    let parent = h
        .app
        .doc
        .model
        .make_object(&BTreeSet::from([child]), false, "Parent")
        .unwrap();
    let child = *h.app.doc.model.objects[&parent].entities.first().unwrap();
    let edge = *h.app.doc.model.objects[&child].entities.first().unwrap();
    let other = object(&mut h, "Other", false, DVec3::Y * 4.);
    let other_edge = *h.app.doc.model.objects[&other].entities.first().unwrap();
    object(&mut h, "Unrelated", false, DVec3::Y * 6.);
    h.app.doc.model.hidden.insert(parent);
    h.app.doc.model.locked.insert(parent);
    let model = h.app.doc.model.clone();
    h.app.selected = BTreeSet::from([parent, other]);
    let label = "Parent · Locked";
    let row = outliner_row(&mut h, label);
    let menu = open_context_menu(&mut h, row);
    h.click(text_position(&menu, "Expand Children"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, "Child · Locked");
    text_position(&output, &format!("#{edge} · Locked"));
    text_position(&output, &format!("#{other_edge}"));
    assert_eq!(h.app.selected, BTreeSet::from([parent, other]));

    let row = outliner_row(&mut h, label);
    let menu = open_context_menu(&mut h, row);
    h.click(text_position(&menu, "Collapse Children"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    text_position(&output, label);
    fn contains(shape: &egui::Shape, label: &str) -> bool {
        match shape {
            egui::Shape::Text(text) => text.galley.job.text == label,
            egui::Shape::Vec(shapes) => shapes.iter().any(|shape| contains(shape, label)),
            _ => false,
        }
    }
    for label in ["Child · Locked", "Geometry"] {
        assert!(
            !output
                .shapes
                .iter()
                .any(|shape| contains(&shape.shape, label))
        );
    }
    assert_eq!(h.app.doc.model, model);
    assert_eq!(h.app.doc.history.undo_label(), None);
    assert!(!h.app.project.modified);
    assert!(h.app.dirty_since.is_none());
}

#[test]
fn geometry_context_menu_selects_the_children_and_runs_shared_commands() {
    let mut h = Harness::with_outliner();
    h.ctx
        .style_mut_of(h.ctx.theme(), |style| style.animation_time = 0.);
    let part = object(&mut h, "Part", false, DVec3::ZERO);
    let part_edge = *h.app.doc.model.objects[&part].entities.first().unwrap();
    let loose = [DVec3::Y * 2., DVec3::Y * 4.]
        .map(|start| h.app.doc.model.add_edge(start, start + DVec3::X).unwrap());
    h.app.doc.model.edit_context = Some(part);
    h.app.selected = BTreeSet::from([part_edge]);

    let row = outliner_row(&mut h, "Geometry");
    let menu = open_context_menu(&mut h, row);
    assert_eq!(h.app.doc.model.edit_context, None);
    assert_eq!(h.app.selected, BTreeSet::from(loose));
    assert!(find_text_position(&menu, tr!("context_menu.copy_dimensions")).is_none());
    for command in ["Make Group…", "Copy", "Hide"] {
        text_position(&menu, command);
    }
    h.click(text_position(&menu, "Expand Children"));
    let output = h.frame(vec![], egui::Modifiers::NONE);
    for id in loose {
        text_position(&output, &format!("#{id}"));
    }

    let row = outliner_row(&mut h, "Geometry");
    let menu = open_context_menu(&mut h, row);
    h.click(text_position(&menu, "Collapse Children"));
    assert_eq!(
        crate::app::sidebar::remembered_section_open(&h.ctx, "outliner_geometry/None"),
        Some(false)
    );
    assert!(h.app.doc.history.undo_label().is_none());

    let row = outliner_row(&mut h, "Geometry");
    let menu = open_context_menu(&mut h, row);
    h.click(text_position(&menu, "Hide"));
    assert_eq!(h.app.doc.model.hidden, BTreeSet::from(loose));
    assert_eq!(h.app.doc.history.undo_label(), Some("Hide"));
}

#[test]
fn outliner_context_menu_preserves_multiselection_and_runs_shared_commands() {
    let mut h = Harness::with_outliner();
    let a = object(&mut h, "First", false, DVec3::ZERO);
    let b = object(&mut h, "Second", false, DVec3::Y * 2.);
    h.app.selected = BTreeSet::from([a, b]);
    let row = outliner_row(&mut h, "First");
    let menu = open_context_menu(&mut h, row);
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    // The sidebar can also show these labels behind the popup.
    h.click(menu_text_position(&menu, "Hide"));
    assert_eq!(h.app.doc.model.hidden, BTreeSet::from([a, b]));
    assert!(h.app.selected.is_empty());
    assert_eq!(h.app.doc.history.undo_label(), Some("Hide"));

    let row = outliner_row(&mut h, "First");
    let menu = open_context_menu(&mut h, row);
    assert_eq!(h.app.selected, BTreeSet::from([a]));
    h.click(menu_text_position(&menu, "Unhide"));
    assert_eq!(h.app.doc.model.hidden, BTreeSet::from([b]));
    assert_eq!(h.app.doc.history.undo_label(), Some("Unhide"));
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model.hidden, BTreeSet::from([a, b]));
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model.hidden, BTreeSet::from([b]));
}

#[test]
fn renaming_from_either_menu_is_undoable_and_can_be_cancelled() {
    for component in [false, true] {
        let mut h = Harness::with_outliner();
        let id = object(&mut h, "Beam", component, DVec3::ZERO);
        let row = outliner_row(&mut h, "Beam");
        let point = if component { h.at(DVec3::X) } else { row };
        let menu = open_context_menu(&mut h, point);
        h.click(text_position(&menu, "Rename…"));
        assert_eq!(h.app.object_rename, Some((id, "Beam".into())));
        h.frame(
            vec![egui::Event::Text("  Joist  ".into())],
            egui::Modifiers::NONE,
        );
        let dialog = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&dialog, "Save"));
        assert!(h.app.object_rename.is_none());
        assert_eq!(h.app.doc.model.objects[&id].name, "Joist");
        assert_eq!(h.app.doc.history.undo_label(), Some("Rename"));
        h.app.doc.model.validate().unwrap();
        h.app.undo(&h.ctx, false);
        assert_eq!(h.app.doc.model.objects[&id].name, "Beam");
        h.app.undo(&h.ctx, true);
        assert_eq!(h.app.doc.model.objects[&id].name, "Joist");

        h.app.object_rename = Some((id, "Discard".into()));
        let dialog = h.frame(vec![], egui::Modifiers::NONE);
        h.click(text_position(&dialog, "Cancel"));
        assert!(h.app.object_rename.is_none());
        assert_eq!(h.app.doc.model.objects[&id].name, "Joist");

        h.app.object_rename = Some((id, "Discard".into()));
        h.key(Key::Escape);
        assert!(h.app.object_rename.is_none());
        assert_eq!(h.app.doc.model.objects[&id].name, "Joist");
    }
}

#[test]
fn outliner_context_menu_lock_disables_rename_and_delete_until_unlocked() {
    let mut h = Harness::with_outliner();
    let id = object(&mut h, "Beam", false, DVec3::ZERO);
    h.app.doc.model.locked.insert(id);
    let row = outliner_row(&mut h, "Beam · Locked");
    let menu = open_context_menu(&mut h, row);
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    h.click(text_position(&menu, "Rename…"));
    assert!(h.app.object_rename.is_none());
    h.click(text_position(&menu, "Delete"));
    assert!(h.app.doc.model.objects.contains_key(&id));
    h.key(Key::Escape);
    let row = outliner_row(&mut h, "Beam · Locked");
    let menu = open_context_menu(&mut h, row);
    h.click(text_position(&menu, "Unlock"));
    assert!(!h.app.doc.model.is_locked(id));
}

#[test]
fn creation_and_rename_fields_focus_and_select_the_name_on_every_open() {
    for component in [false, true] {
        let mut h = Harness::with_outliner();
        h.app
            .doc
            .model
            .add_edge(DVec3::ZERO, DVec3::X * 2.)
            .unwrap();
        let point = h.at(DVec3::X);
        for _ in 0..2 {
            let menu = open_context_menu(&mut h, point);
            let action = if component {
                "Create Component…"
            } else {
                "Make Group…"
            };
            h.click(text_position(&menu, action));
            h.frame(vec![], egui::Modifiers::NONE);
            let input_id = egui::Id::unique("create_object_name");
            assert_eq!(h.ctx.memory(|memory| memory.focused()), Some(input_id));
            h.frame(
                vec![egui::Event::Text("Assembly".into())],
                egui::Modifiers::NONE,
            );
            assert_eq!(h.app.object_creation.as_ref().unwrap().name, "Assembly");
            let dialog = h.frame(vec![], egui::Modifiers::NONE);
            h.click(text_position(&dialog, "Cancel"));
            assert!(h.app.object_creation.is_none());
        }

        let id = object(&mut h, "Beam", component, DVec3::Y * 2.);
        for _ in 0..2 {
            let row = outliner_row(&mut h, "Beam");
            let menu = open_context_menu(&mut h, row);
            h.click(text_position(&menu, "Rename…"));
            h.frame(vec![], egui::Modifiers::NONE);
            let input_id = egui::Id::unique("rename_object_name");
            assert_eq!(h.ctx.memory(|memory| memory.focused()), Some(input_id));
            h.frame(
                vec![egui::Event::Text("Joist".into())],
                egui::Modifiers::NONE,
            );
            assert_eq!(h.app.object_rename, Some((id, "Joist".into())));
            // Autofocus is a one-time request, so Tab can still leave the field.
            h.key(Key::Tab);
            h.frame(vec![], egui::Modifiers::NONE);
            assert_ne!(h.ctx.memory(|memory| memory.focused()), Some(input_id));
            let dialog = h.frame(vec![], egui::Modifiers::NONE);
            h.click(text_position(&dialog, "Cancel"));
            assert!(h.app.object_rename.is_none());
        }
    }
}


#[test]
fn duplicate_follows_the_pointer_and_undoes_placement_and_creation() {
    let mut h = Harness::new();
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    let source = object(&mut h, "Beam", false, DVec3::ZERO);
    h.app.selected = BTreeSet::from([source]);
    let before = h.app.doc.model.clone();
    h.app.clipboard = Some(GeometryClipboard { model: Model::default(), anchor: DVec3::splat(7.) });
    h.frame(vec![], egui::Modifiers::NONE);
    let point = h.at(DVec3::X);
    let menu = open_context_menu(&mut h, point);
    h.click(menu_text_position(&menu, tr!("context_menu.duplicate")));
    assert_eq!(h.app.tool, Tool::Move);
    assert_eq!(h.app.doc.model.objects.len(), 2);
    let duplicate = *h.app.selected.first().unwrap();
    assert_ne!(duplicate, source);
    assert_eq!(h.app.selected, BTreeSet::from([duplicate]));
    assert_eq!(h.app.doc.model.objects[&source], before.objects[&source]);
    assert_eq!(h.app.doc.model.objects[&duplicate].name, "Beam");
    assert_eq!(h.app.clipboard.as_ref().unwrap().anchor, DVec3::splat(7.));
    assert_eq!(h.app.doc.history.undo_label(), Some("Duplicate"));
    let duplicated = h.app.doc.model.clone();
    h.frame(vec![], egui::Modifiers::NONE);
    let cursor = h.at(DVec3::new(0., 3., 0.));
    h.frame(
        vec![egui::Event::PointerMoved(cursor)],
        egui::Modifiers::NONE,
    );
    let edit = h.app.modeling.as_ref().unwrap();
    assert_eq!(edit.entities, BTreeSet::from([duplicate]));
    let center = edit
        .preview
        .as_ref()
        .unwrap()
        .selection_center(&edit.entities)
        .unwrap();
    assert!(h.at(center).distance(cursor) < 0.1);
    assert_eq!(h.app.doc.model, duplicated);

    h.click(cursor);
    assert!(h.app.modeling.is_none());
    assert_eq!(h.app.doc.history.undo_label(), Some("Move"));
    assert_eq!(h.app.doc.model.objects[&source], before.objects[&source]);
    let placed = h.app.doc.model.clone();
    assert!(placed.selection_center(&h.app.selected).unwrap().distance(center) < 1e-6);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, duplicated);
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.undo(&h.ctx, true);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model, placed);
}

#[test]
fn clean_aligned_vertices_is_one_undoable_shared_menu_action() {
    let mut h = Harness::new();
    for i in 0..4 {
        h.app.doc.model.add_edge(DVec3::X*i as f64,DVec3::X*(i+1) as f64).unwrap();
    }
    let object=h.app.doc.model.make_object(&h.app.doc.model.root_entities(),false,"Straight run").unwrap();
    h.app.selected=BTreeSet::from([object]);
    let before=h.app.doc.model.clone();
    h.app.context_action(&h.ctx,context_menu::ContextAction::CleanAligned);
    assert_eq!(h.app.doc.model.edges.len(),1);
    assert_eq!(h.app.selected,BTreeSet::from([object]));
    assert_eq!(h.app.doc.history.undo_label(),Some("Clean aligned vertices"));
    let cleaned=h.app.doc.model.clone();
    h.app.undo(&h.ctx,false);
    assert_eq!(h.app.doc.model,before);
    h.app.undo(&h.ctx,true);
    assert_eq!(h.app.doc.model,cleaned);
}

#[test]
fn clean_aligned_vertices_handles_multiple_groups_and_edges_in_one_undo_step() {
    let mut h = Harness::new();
    let mut run = Model::default();
    let middle = DVec3::new(1., 0.000_000_05, 0.);
    run.add_edge(DVec3::ZERO, middle).unwrap();
    run.add_edge(middle, DVec3::X * 2.).unwrap();
    let mut selected = BTreeSet::new();
    for (i, name) in ["First run", "Second run"].into_iter().enumerate() {
        let edges = h.app.doc.model.paste_entities(&run, DVec3::Y * i as f64 * 2.);
        let group = h.app.doc.model.make_object(&edges, false, name).unwrap();
        selected.insert(group);
    }
    selected.extend(h.app.doc.model.paste_entities(&run, DVec3::Y * 4.));
    h.app.selected = selected;
    let before = h.app.doc.model.clone();

    h.app.context_action(&h.ctx, context_menu::ContextAction::CleanAligned);
    assert_eq!(h.app.doc.model.edges.len(), 3);
    assert_eq!(h.app.selected.len(), 3);
    assert_eq!(h.app.doc.history.undo_label(), Some("Clean aligned vertices"));
    let cleaned = h.app.doc.model.clone();
    h.app.undo(&h.ctx, false);
    assert_eq!(h.app.doc.model, before);
    h.app.undo(&h.ctx, true);
    assert_eq!(h.app.doc.model, cleaned);
}

fn copied_dimensions(output: &egui::FullOutput) -> &str {
    output
        .platform_output
        .commands
        .iter()
        .find_map(|command| {
            if let egui::OutputCommand::CopyText(text) = command {
                Some(text.as_str())
            } else {
                None
            }
        })
        .expect("plain text copied to the system clipboard")
}

#[test]
fn copy_dimensions_uses_local_axes_fractional_units_and_preserves_locked_parts() {
    let mut h = Harness::with_outliner();
    let model = &mut h.app.doc.model;
    let corner = DVec3::new(5.5, 1.5, 0.75) * 0.0254;
    let edge = model.add_edge(DVec3::ZERO, corner).unwrap();
    let part = model
        .make_object(&BTreeSet::from([edge]), false, "Post")
        .unwrap();
    model
        .rotate_selection(&BTreeSet::from([part]), DVec3::ZERO, DVec3::Z, 35.)
        .unwrap();
    model.locked.insert(part);
    let before = model.clone();
    h.app.doc.display.units.length = benchup_core::LengthUnit::Inches;
    h.app.doc.display.units.length_format = benchup_core::LengthFormat::Fractional;
    let row = outliner_row(&mut h, "Post · Locked");
    let menu = open_context_menu(&mut h, row);
    let output = h.click(text_position(&menu, tr!("context_menu.copy_dimensions")));
    assert_eq!(copied_dimensions(&output), "5 1/2 in × 1 1/2 in × 3/4 in");
    assert_eq!(h.app.doc.model, before);
    assert_eq!(h.app.selected, BTreeSet::from([part]));
    assert!(!h.app.project.modified);
    assert!(h.app.clipboard.is_none());
}

#[test]
fn copy_dimensions_from_viewport_lists_each_selected_part_once() {
    let mut h = Harness::with_outliner();
    let a = object(&mut h, "Beam", false, DVec3::ZERO);
    let b = object(&mut h, "Rail", true, DVec3::Y * 2.);
    h.app.doc.display.units.length = benchup_core::LengthUnit::Millimeters;
    h.app.doc.display.units.precision.length = Some(1);
    h.app.selected = BTreeSet::from([a, b]);
    h.frame(vec![], egui::Modifiers::NONE);
    let point = h.at(DVec3::X);
    let menu = open_context_menu(&mut h, point);
    let output = h.click(text_position(&menu, tr!("context_menu.copy_dimensions")));
    assert_eq!(
        copied_dimensions(&output),
        "Beam\t2000.0 mm × 0.0 mm × 0.0 mm\nRail\t2000.0 mm × 0.0 mm × 0.0 mm",
    );
    assert_eq!(h.app.selected, BTreeSet::from([a, b]));
    assert!(h.app.doc.history.undo_label().is_none());
}

#[test]
fn design_viewport_assigns_tags_to_selected_parts_and_material_to_a_single_part() {
    let mut h = Harness::new();
    let a = object(&mut h, "Rail", false, DVec3::ZERO);
    let b = object(&mut h, "Leg", true, DVec3::Y * 2.);
    let tag = h.app.doc.model.add_tag("Interior").unwrap();
    let stock = stock_settings::Stock {
        name: "Maple board".into(),
        ..Default::default()
    };
    h.app.general_settings.stock.wood.push(stock.clone());
    h.app.selected = BTreeSet::from([a, b]);
    let point = h.at(DVec3::X);
    let menu = assignment_at(&mut h, point, tr!("sidebar.tags"));
    h.click(menu_text_position(&menu, "Interior"));
    assert_eq!(h.app.doc.model.entity_tags[&a], tag);
    assert_eq!(h.app.doc.model.entity_tags[&b], tag);
    h.app.selected = BTreeSet::from([b]);
    let menu = assignment_at(&mut h, point, tr!("sidebar.materials"));
    let choice = selection_toolbar::material_label(&stock.definition(), h.app.doc.display.units);
    h.click(menu_text_position(&menu, &choice));
    assert_eq!(h.app.doc.model.objects[&a].stock_material_id, Some(stock.id));
    assert!(h.app.doc.model.objects[&b].stock_material_id.is_none());
}

#[test]
fn design_viewport_omits_assignment_menus_for_loose_geometry() {
    let mut h = Harness::new();
    h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X * 2.).unwrap();
    let point = h.at(DVec3::X);
    let menu = open_context_menu(&mut h, point);
    menu_text_position(&menu, tr!("context_menu.copy"));
    for label in [tr!("sidebar.tags"), tr!("sidebar.materials")] {
        assert!(find_text_position(&menu, label).is_none(), "{label}");
    }
}

#[test]
fn face_svg_viewport_menu_keeps_closed_group_and_mixed_face_selection() {
    let mut h = Harness::new();
    let x = DVec3::X * 2.;
    let y = DVec3::Y;
    let mut model =
        Model::solid_from_rectangle([DVec3::ZERO, x, x + y, y], DVec3::Z * 0.2).unwrap();
    let group = model
        .make_object(&model.root_entities(), false, "Panel")
        .unwrap();
    let center = DVec3::new(0.8, 0.5, 0.2);
    let top = model
        .faces
        .values()
        .find(|f| model.face_contains(f, center, false))
        .unwrap()
        .id;
    h.app.doc.model = model;
    h.app
        .doc
        .camera
        .set_standard_view(benchup_core::StandardView::Top);
    h.app.fit(&h.ctx);
    let pos = h.at(center);
    let menu = open_context_menu(&mut h, pos);
    menu_text_position(&menu, tr!("face_svg.single"));
    assert_eq!(h.app.selected, BTreeSet::from([group]));
    assert!(
        matches!(h.app.context_face, Some((owner, face_svg::Target::Stock(id))) if owner == group && id == top)
    );
    h.key(Key::Escape);

    let edge = h.at(DVec3::new(0.8, 0., 0.2));
    let menu = open_context_menu(&mut h, edge);
    assert!(find_text_position(&menu, tr!("face_svg.single")).is_none());
    assert!(h.app.context_face.is_none());
    h.key(Key::Escape);

    h.app.enter_object(group, &h.ctx);
    let second = *h.app.doc.model.faces.keys().find(|&&id| id != top).unwrap();
    let edge = *h.app.doc.model.edges.keys().next().unwrap();
    let selection = BTreeSet::from([top, second, edge]);
    h.app.selected = selection.clone();
    let before = h.app.doc.model.clone();
    let menu = open_context_menu(&mut h, pos);
    h.click(menu_text_position(&menu, tr!("face_svg.multiple")));
    let dialog = h.frame(vec![], egui::Modifiers::NONE);
    assert_eq!(h.app.project.face_svg_dialog.as_ref().unwrap().len(), 2);
    text_position(&dialog, tr!("face_svg.combined"));
    h.click(text_position(&dialog, tr!("face_svg.separate")));
    assert!(h.app.project.face_svg_separate);
    h.key(Key::Escape);
    assert!(h.app.project.face_svg_dialog.is_none());
    assert!(h.app.project.pending.is_none());
    assert_eq!(h.app.selected, selection);
    assert_eq!(h.app.doc.model, before);
}
