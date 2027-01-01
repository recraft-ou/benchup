use super::*;

fn material() -> benchup_core::StockMaterial {
    benchup_core::StockMaterial {
        name: "Catalog oak".into(),
        dimensions: [1000, 12200, 24400],
        species: None,
    }
}

fn assign_raw(model: &mut Model) {
    let roots = model.root_entities();
    let id = model.make_object(&roots, false, "").unwrap();
    model.objects.get_mut(&id).unwrap().stock_material = Some(material());
}

fn blank(size: DVec3) -> Model {
    let mut model = Model::default();
    let corners = [
        DVec3::ZERO,
        DVec3::X * size.x,
        DVec3::new(size.x, size.y, 0.),
        DVec3::Y * size.y,
    ];
    for i in 0..4 {
        model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
    }
    let face = *model.faces.keys().next().unwrap();
    let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices)
        .unwrap()
        .normal;
    model.push_pull(face, size.z / normal.z).unwrap();
    model
}

fn add_board(model: &mut Model, size: DVec3, offset: DVec3, name: &str, component: bool) -> u64 {
    let entities = model.paste_entities(&blank(size), offset);
    let id = model.make_object(&entities, component, name).unwrap();
    model.objects.get_mut(&id).unwrap().stock_material = Some(material());
    id
}

#[test]
fn assigned_grain_along_the_short_side_controls_stock_fit_by_default() {
    let mut model = Model::default();
    let board = add_board(&mut model, DVec3::new(0.9, 0.7, 0.03), DVec3::ZERO, "Panel", false);
    model.objects.get_mut(&board).unwrap().stock_material.as_mut().unwrap().dimensions = [500, 8000, 10000];
    model.set_grain_direction(board, Some(DVec3::Y)).unwrap();
    let settings = LayoutSettings::default();
    let plan = CuttingPlan::collect_with_layout(&model, &BTreeSet::new(), settings).unwrap();
    assert_eq!(plan.groups[0].dimensions, [300, 9000, 7000]);
    assert_eq!(plan.groups[0].grain, Grain::AlongLength);
    let required = plan.material_requirements(settings);
    assert_eq!((required[0].quantity, required[0].excluded), (0, 1));

    let settings = LayoutSettings { respect_grain: false, ..settings };
    let plan = CuttingPlan::collect_with_layout(&model, &BTreeSet::new(), settings).unwrap();
    assert_eq!(plan.groups[0].dimensions, [300, 7000, 9000]);
    let required = plan.material_requirements(settings);
    assert_eq!((required[0].quantity, required[0].excluded), (1, 0));
}

#[test]
fn project_material_summary_matches_purchasing_quantities_and_reports_missing_stock() {
    let mut model = Model::default();
    let size = DVec3::new(0.3, 0.1, 0.04);
    add_board(&mut model, size, DVec3::ZERO, "Assigned", false);
    let missing = add_board(&mut model, size, DVec3::X, "Unassigned", false);
    model.objects.get_mut(&missing).unwrap().stock_material = None;
    let too_thick = DVec3::new(0.3, 0.2, 0.15);
    add_board(&mut model, too_thick, DVec3::Y, "Oversized", false);
    let settings = LayoutSettings::default();
    let (plan, unassigned) = CuttingPlan::project_materials(&model, settings);
    assert_eq!(unassigned, 1);
    assert_eq!(plan.skipped, 0);
    let rows = plan.material_requirements(settings);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].parts, rows[0].quantity, rows[0].excluded), (2, 1, 1));

    for object in model.objects.values_mut() {
        object.stock_material = None;
    }
    let (plan, unassigned) = CuttingPlan::project_materials(&model, settings);
    assert!(plan.groups.is_empty());
    assert_eq!(unassigned, 3);
}

#[test]
fn cut_allowance_increases_blank_length_and_stock_to_buy() {
    let mut model = Model::default();
    let boards = [0.8254, 0.783, 0.8254, 0.783].map(|length| {
        let offset = DVec3::Y * model.objects.len() as f64;
        let id = add_board(&mut model, DVec3::new(length, 0.089, 0.019), offset, "Upright", false);
        model.objects.get_mut(&id).unwrap().stock_material.as_mut().unwrap().dimensions = [190, 890, 16180];
        id
    });
    let selected = BTreeSet::new();
    let settings = LayoutSettings::default();
    let plan = CuttingPlan::collect_with_layout(&model, &selected, settings).unwrap();
    assert_eq!(plan.view(settings).sections[0].sheets(), 2);

    let bounds = model.bounds();
    // Allow only three of the four boards. The unmodified short board can still
    // share a stock board with one long blank when the other parts are paired.
    for (id, allowance) in boards.into_iter().zip([66, 80, 66, 0]) {
        model.objects.get_mut(&id).unwrap().cut_allowance_tenths_mm = allowance;
    }
    let section = &CuttingPlan::collect_with_layout(&model, &selected, settings)
        .unwrap().view(settings).sections[0];
    let mut rows: Vec<_> = section.rows.iter().map(|row| (row.dimensions, row.quantity)).collect();
    rows.sort_unstable();
    assert_eq!(rows, [([190, 890, 7830], 1), ([190, 890, 7910], 1), ([190, 890, 8320], 2)]);
    assert_eq!(section.sheets(), 3);
    assert_eq!(section.excluded(), 0);
    let estimate = CuttingPlan::collect_assigned(&model, &selected, settings).unwrap();
    assert_eq!(estimate.material_requirements(settings)[0].quantity, 3);
    assert_eq!(model.bounds(), bounds);
}

#[test]
fn diagonal_and_through_thickness_grain_use_the_part_frame() {
    let mut model = Model::default();
    let board = add_board(&mut model, DVec3::new(0.3, 0.1, 0.04), DVec3::ZERO, "Board", false);
    model.set_grain_direction(board, Some(DVec3::X + DVec3::Y)).unwrap();
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups[0].dimensions, [400, 2828, 2828]);
    assert!(!plan.groups[0].rectangular);

    model.set_grain_direction(board, Some(DVec3::Z)).unwrap();
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups[0].grain, Grain::ThroughThickness);
    assert_eq!(plan.material_requirements(LayoutSettings::default())[0].excluded, 1);
    let pdf = String::from_utf8(plan.pdf("End grain", false, true)).unwrap();
    assert!(pdf.contains("Grain runs through the thickness"));
}

#[test]
fn cutting_plan_draws_actual_joinery_only_on_the_machined_pieces() {
    use benchup_core::{connections::{Connection, ConnectionOperation}, joinery::JointSettings};
    let mut model = Model::default();
    let size = DVec3::new(0.3, 0.1, 0.04);
    let a = add_board(&mut model, size, DVec3::ZERO, "Tenon", false);
    let b = add_board(&mut model, size, DVec3::X * 0.25, "Mortise", false);
    let plain = add_board(&mut model, size, DVec3::Y, "Plain", false);
    model.add_connection(Connection {
        members: [a, b], entry_face: None,
        operation: ConnectionOperation::Joinery(JointSettings::default()),
    }).unwrap();
    for board in [a, b, plain] {
        model.set_grain_direction(board, Some(DVec3::X)).unwrap();
    }
    let before = model.clone();
    let options = LayoutSettings { show_joinery: true, ..Default::default() };
    let plan = CuttingPlan::collect_with_layout(&model, &BTreeSet::new(), options).unwrap();
    assert_eq!(plan.groups.len(), 1);
    let group = &plan.groups[0];
    assert_eq!(group.parts, ["Tenon", "Mortise", "Plain"]);
    assert_eq!(group.joinery.keys().copied().collect::<Vec<_>>(), [0, 1]);
    assert!(!plan.joinery_omitted);
    assert!(group.joinery.values().flatten().flatten().all(|[x, y]| *x <= 3000 && *y <= 1000));

    let pdf = plan.pdf_with_layout("Workshop joinery", false, true, options, test_units(), &StockUnits::new());
    let text = std::str::from_utf8(&pdf).unwrap();
    assert_eq!(text.matches("[1.6 1.4] 0 d").count(), 2);
    assert!(text.contains("Dashed outlines show joinery"));
    assert!(text.contains("Assigned grain follows the length of the stock"));
    let hidden = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert!(hidden.groups[0].joinery.is_empty());
    let hidden = String::from_utf8(hidden.pdf("Workshop joinery", false, true)).unwrap();
    assert!(!hidden.contains("[1.6 1.4] 0 d"));
    assert_eq!(model, before);
    if let Some(dir) = std::env::var_os("BENCHUP_PDF_QA_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("cutting-plan-joinery.pdf"), pdf).unwrap();
    }
}

#[test]
fn groups_twenty_rails_and_two_posts_with_nominal_stock_and_real_cut_lengths() {
    let mut model = Model::default();
    for i in 0..20 {
        add_board(
            &mut model,
            DVec3::new(0.038, 0.089, 0.6),
            DVec3::X * i as f64,
            "Rail",
            true,
        );
    }
    for i in 0..2 {
        add_board(
            &mut model,
            DVec3::new(0.089, 0.089, 2.1),
            DVec3::Y * (i + 1) as f64,
            "Post",
            false,
        );
    }
    let before = model.clone();
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups.len(), 2);
    assert_eq!(plan.groups[0].dimensions, [380, 890, 6000]);
    assert_eq!(plan.groups[0].parts.len(), 20);
    assert_eq!(plan.groups[1].dimensions, [890, 890, 21000]);
    assert_eq!(plan.groups[1].parts.len(), 2);
    assert!(plan.groups.iter().all(|group| group.rectangular));
    assert_eq!(plan.skipped, 0);
    let pdf = String::from_utf8(plan.pdf("Workbench", false, false)).unwrap();
    for text in [
        "22 pieces",
        "2x4 nominal",
        "4x4 nominal",
        "38 mm \\327 89 mm",
        "89 mm \\327 89 mm",
        "600 mm",
        "2100 mm",
    ] {
        assert!(pdf.contains(text), "Missing {text}");
    }
    assert!(!pdf.contains("TOTAL LENGTH"));
    assert_eq!(model, before, "Planning must never edit the document");

    let labels = String::from_utf8(plan.workshop_labels_pdf("Workbench", false, test_units()).unwrap()).unwrap();
    // Posts sort before rails by name, even though the raw groups are ordered
    // by dimensions. Every repeated piece gets a label with its group's mark.
    let cut_list_order = ["(P001) Tj", "(Post) Tj", "(P002) Tj", "(Rail) Tj"]
        .map(|text| pdf.find(text).unwrap());
    assert!(cut_list_order.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(labels.matches("(P001) Tj").count(), 2);
    assert_eq!(labels.matches("(Post) Tj").count(), 2);
    assert_eq!(labels.matches("(89 mm \\327 89 mm \\327 2100 mm) Tj").count(), 2);
    assert_eq!(labels.matches("(P002) Tj").count(), 20);
    assert_eq!(labels.matches("(Rail) Tj").count(), 20);
    assert_eq!(labels.matches("(38 mm \\327 89 mm \\327 600 mm) Tj").count(), 20);
    assert_eq!(labels.matches("re S Q").count(), 22);
    assert_eq!(labels.matches("/Type /Page ").count(), 2);
    assert_eq!(labels.matches("/Logo Do").count(), 2);
}

#[test]
fn nested_assembly_and_part_selection_count_each_instance_once() {
    let mut model = Model::default();
    let a = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::ZERO,
        "Rail",
        true,
    );
    let source = model.copy_entities(&BTreeSet::from([a]));
    let b = *model.paste_entities(&source, DVec3::X).first().unwrap();
    let assembly = model
        .make_object(&BTreeSet::from([a, b]), false, "Frame")
        .unwrap();
    // Grouping remaps child entity IDs; use the resulting instances.
    let children: Vec<_> = model.objects[&assembly]
        .entities
        .iter()
        .copied()
        .filter(|id| model.objects.contains_key(id))
        .collect();
    let (a, b) = (children[0], children[1]);
    add_board(
        &mut model,
        DVec3::new(0.1, 0.1, 1.),
        DVec3::Y,
        "Other project part",
        false,
    );
    let plan = CuttingPlan::collect(&model, &BTreeSet::from([assembly, a])).unwrap();
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].parts.len(), 2);
    assert!(
        plan.groups[0]
            .parts
            .iter()
            .all(|name| name.contains("Frame") && name.contains("Rail"))
    );
    let plan = CuttingPlan::collect(&model, &BTreeSet::from([b])).unwrap();
    assert_eq!(plan.groups[0].parts.len(), 1);
    let face = *model
        .expand_entities(&BTreeSet::from([a]))
        .iter()
        .find(|id| model.faces.contains_key(id))
        .unwrap();
    let plan = CuttingPlan::collect(&model, &BTreeSet::from([face])).unwrap();
    assert_eq!(plan.groups[0].parts.len(), 1);
    assert_eq!(plan.groups[0].dimensions, [380, 890, 6000]);
    model.hidden.insert(b);
    let plan = CuttingPlan::collect(&model, &BTreeSet::from([assembly])).unwrap();
    assert_eq!(
        plan.groups[0].parts.len(),
        1,
        "Selected assemblies exclude hidden children"
    );
    let labels = String::from_utf8(plan.workshop_labels_pdf("Frame", true, test_units()).unwrap()).unwrap();
    assert!(labels.contains("Selected parts"));
    assert_eq!(labels.matches("(P001) Tj").count(), 1);
    assert!(labels.contains("(Frame/Rail) Tj"));
    assert!(CuttingPlan::collect(&model, &BTreeSet::from([b])).is_err());
}

#[test]
fn dimensions_follow_rotation_translation_scaling_and_axis_permutations() {
    let mut original = blank(DVec3::new(0.038, 0.089, 0.6));
    assign_raw(&mut original);
    for rotation in [
        glam::DQuat::IDENTITY,
        glam::DQuat::from_rotation_y(0.71) * glam::DQuat::from_rotation_z(0.31),
        glam::DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2),
    ] {
        let mut model = original.clone();
        for vertex in model.vertices.values_mut() {
            vertex.position = rotation * (vertex.position * 2.) + DVec3::new(1000., -1000., 2000.);
        }
        let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
        assert_eq!(plan.groups[0].dimensions, [760, 1780, 12000]);
        assert!(plan.groups[0].rectangular);
    }
}

#[test]
fn short_steps_keep_the_group_width_and_cut_direction_even_when_selected_alone() {
    let mut model = Model::default();
    let mut entities = BTreeSet::new();
    for (index, length) in [1.2, 1.1, 1., 0.9, 0.8, 0.2].into_iter().enumerate() {
        entities.extend(model.paste_entities(
            &blank(DVec3::new(0.038, 0.3, length)),
            DVec3::X * (index * 2) as f64,
        ));
    }
    let steps = model.make_object(&entities, false, "Steps").unwrap();
    model.objects.get_mut(&steps).unwrap().stock_material = Some(material());
    let short_face = *model.objects[&steps]
        .entities
        .iter()
        .find(|id| {
            model.faces.get(id).is_some_and(|face| {
                face.vertices
                    .iter()
                    .all(|vertex| model.vertices[vertex].position.x > 9.9)
            })
        })
        .unwrap();
    // A different hierarchy with the same leaf name has its own orientation.
    let other = add_board(
        &mut model,
        DVec3::new(0.038, 0.3, 0.2),
        DVec3::X * 20.,
        "Steps",
        false,
    );
    model
        .make_object(&BTreeSet::from([other]), false, "Other")
        .unwrap();
    // Hidden geometry must not determine the group's cutting direction.
    let hidden = add_board(
        &mut model,
        DVec3::new(0.038, 2., 0.2),
        DVec3::X * 30.,
        "Steps",
        false,
    );
    model.hidden.insert(hidden);

    for rotation in [
        glam::DQuat::IDENTITY,
        glam::DQuat::from_rotation_y(0.71) * glam::DQuat::from_rotation_z(0.31),
    ] {
        let mut rotated = model.clone();
        for vertex in rotated.vertices.values_mut() {
            vertex.position = rotation * vertex.position;
        }
        let before = rotated.clone();
        let plan = CuttingPlan::collect(&rotated, &BTreeSet::new()).unwrap();
        let steps: Vec<_> = plan
            .groups
            .iter()
            .filter(|group| group.parts == ["Steps"])
            .map(|group| group.dimensions)
            .collect();
        assert_eq!(
            steps,
            [2000, 8000, 9000, 10000, 11000, 12000].map(|length| [380, 3000, length])
        );
        let other = plan
            .groups
            .iter()
            .find(|group| group.parts == ["Other/Steps"])
            .unwrap();
        assert_eq!(other.dimensions, [380, 2000, 3000]);
        let selected = CuttingPlan::collect(&rotated, &BTreeSet::from([short_face])).unwrap();
        assert_eq!(selected.groups.len(), 1);
        assert_eq!(selected.groups[0].dimensions, [380, 3000, 2000]);
        assert_eq!(selected.groups[0].parts, ["Steps"]);
        assert_eq!(rotated, before, "Planning must never edit the document");
        for group_stock in [false, true] {
            let pdf = String::from_utf8(plan.pdf("Steps", false, group_stock)).unwrap();
            assert!(pdf.contains("(38 mm \\327 300 mm)"));
            assert!(pdf.contains("(200 mm)"));
            if group_stock {
                assert!(pdf.contains("Material: Catalog oak"));
                assert!(pdf.contains("- 300 mm \\327 200 mm"));
            }
        }
    }
}

#[test]
fn whole_project_excludes_hidden_parts_but_keeps_visible_locked_parts_outside_the_edit_context() {
    let mut model = Model::default();
    let a = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::ZERO,
        "A",
        false,
    );
    let b = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::X,
        "B",
        false,
    );
    let c = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::Y,
        "Visible locked board",
        false,
    );
    model.hidden.insert(b);
    model.locked.insert(c);
    model.edit_context = Some(a);
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups[0].parts.len(), 2);
    assert!(plan.groups[0].parts.iter().all(|part| part.as_str() != "B"));
    let pdf = String::from_utf8(plan.pdf("Visible boards", false, false)).unwrap();
    assert!(!pdf.contains("Whole project"));
    assert!(!pdf.contains("BENCHUP / WOODWORKING"));
    assert!(!pdf.contains("includes hidden"));
}

#[test]
fn disconnected_raw_geometry_is_split_and_edge_selection_expands_only_its_body() {
    let mut model = blank(DVec3::new(0.02, 0.1, 0.8));
    model.paste_entities(&blank(DVec3::new(0.02, 0.1, 0.8)), DVec3::X);
    assign_raw(&mut model);
    let edge = *model.edges.keys().next().unwrap();
    assert_eq!(
        CuttingPlan::collect(&model, &BTreeSet::new())
            .unwrap()
            .groups[0]
            .parts
            .len(),
        2
    );
    let plan = CuttingPlan::collect(&model, &BTreeSet::from([edge])).unwrap();
    assert_eq!(plan.groups[0].parts.len(), 1);
    assert_eq!(plan.groups[0].dimensions, [200, 1000, 8000]);
}

#[test]
fn empty_flat_and_line_only_selections_report_no_parts_instead_of_exporting_the_project() {
    assert!(CuttingPlan::collect(&Model::default(), &BTreeSet::new()).is_err());
    let mut model = Model::default();
    let line = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    assert!(CuttingPlan::collect(&model, &BTreeSet::new()).is_err());
    add_board(
        &mut model,
        DVec3::new(0.02, 0.1, 0.8),
        DVec3::Y,
        "Board",
        false,
    );
    assert!(CuttingPlan::collect(&model, &BTreeSet::from([line])).is_err());
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups[0].parts.len(), 1);
    assert_eq!(plan.skipped, 1);
    let mut flat = blank(DVec3::new(0.02, 0.1, 0.8));
    for vertex in flat.vertices.values_mut() {
        vertex.position.z = 0.;
    }
    assert!(CuttingPlan::collect(&flat, &BTreeSet::new()).is_err());
    // A slanted triangle has nonzero world bounds but no material thickness.
    let mut triangle = Model::default();
    let corners = [DVec3::ZERO, DVec3::new(1., 0., 1.), DVec3::new(0., 1., 1.)];
    for i in 0..3 {
        triangle.add_edge(corners[i], corners[(i + 1) % 3]).unwrap();
    }
    assert!(CuttingPlan::collect(&triangle, &BTreeSet::new()).is_err());
}

#[test]
fn open_or_irregular_geometry_is_separated_and_marked_as_a_bounding_blank() {
    let mut model = blank(DVec3::new(0.02, 0.1, 0.8));
    let mut open = model.clone();
    open.faces.pop_first();
    model.paste_entities(&open, DVec3::X);
    assign_raw(&mut model);
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups.len(), 2);
    assert_eq!(plan.groups[0].dimensions, plan.groups[1].dimensions);
    assert_ne!(plan.groups[0].rectangular, plan.groups[1].rectangular);
    let pdf = String::from_utf8(plan.pdf("Open shape", true, false)).unwrap();
    assert!(pdf.contains("CHECK SHAPE"));
    assert!(pdf.contains("bounding blank only"));
}

#[test]
fn notches_and_holes_purchase_the_same_full_blank_as_an_uncut_panel() {
    for cutout in ["none", "corner", "hole"] {
        let mut model = Model::default();
        let outline = if cutout == "corner" {
            vec![
                (0., 0.), (2., 0.), (2., 1.9), (1.9, 1.9), (1.9, 2.), (0., 2.),
            ]
        } else {
            vec![(0., 0.), (2., 0.), (2., 2.), (0., 2.)]
        };
        let mut ring = |points: &[(f64, f64)]| {
            for i in 0..points.len() {
                let (x, y) = points[i];
                let (next_x, next_y) = points[(i + 1) % points.len()];
                model
                    .add_edge(DVec3::new(x, y, 0.), DVec3::new(next_x, next_y, 0.))
                    .unwrap();
            }
        };
        ring(&outline);
        if cutout == "hole" {
            ring(&[(0.9, 0.9), (1., 0.9), (1., 1.), (0.9, 1.)]);
            let inner = model
                .faces
                .values()
                .find(|face| model.face_area(face) < 0.02)
                .unwrap()
                .id;
            model.erase(&BTreeSet::from([inner]));
        }
        let face = *model.faces.keys().next().unwrap();
        model.push_pull(face, 0.018).unwrap();
        assign_raw(&mut model);
        let object = model.objects.values_mut().next().unwrap();
        object.stock_material.as_mut().unwrap().dimensions = [180, 20000, 20000];
        let before = model.clone();
        // Whole-project and object selections must each count one full blank.
        for selected in [BTreeSet::new(), model.objects.keys().copied().collect()] {
            let plan = CuttingPlan::collect(&model, &selected).unwrap();
            assert_eq!(plan.groups.len(), 1, "{cutout}");
            assert_eq!(plan.groups[0].dimensions, [180, 20000, 20000], "{cutout}");
            assert_eq!(plan.groups[0].rectangular, cutout == "none");
            let required = plan.material_requirements(LayoutSettings::default());
            assert_eq!(required[0].quantity, 1, "{cutout}");
            assert_eq!(required[0].excluded, 0, "{cutout}");
            let pdf = String::from_utf8(plan.pdf("Panel", false, true)).unwrap();
            assert!(pdf.contains("Stock required: 1 sheet"), "{cutout}");
            assert!(!pdf.contains("DOES NOT FIT SELECTED STOCK"), "{cutout}");
        }
        assert_eq!(model, before);
    }
}

#[test]
fn fractional_dimensions_are_retained_and_nominal_labels_never_replace_actual_sizes() {
    let mut units = test_units();
    units.precision.length = Some(1);
    assert_eq!(cut_length(units, 381), "38.1 mm");
    assert_eq!(cut_length(units, 6004), "600.4 mm");
    assert_eq!(nominal_stock(381, 889), Some("2x4"));
    assert_eq!(nominal_stock(889, 889), Some("4x4"));
    assert_eq!(
        nominal_stock(508, 1016),
        None,
        "Full two by four inches is not dressed 2x4"
    );
    assert_eq!(nominal_stock(400, 900), None);
    let mut model = blank(DVec3::new(0.0381, 0.0889, 0.6004));
    assign_raw(&mut model);
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups[0].dimensions, [381, 889, 6004]);
    for group_stock in [false, true] {
        let pdf = String::from_utf8(plan.pdf_with_layout("Fractional cuts", false, group_stock, LayoutSettings::default(), units, &StockUnits::new())).unwrap();
        assert!(!pdf.contains("Dimensions in mm or cm"));
        assert!(pdf.contains("(38.1 mm \\327 88.9 mm)"));
        assert!(pdf.contains("(600.4 mm)"));
        if group_stock {
            assert!(pdf.contains("Stock: 2440.0 mm \\327 1220.0 mm"));
            assert!(pdf.contains("- 88.9 mm \\327 600.4 mm"));
        }
    }
}

#[test]
fn cut_report_and_labels_use_project_fractions_and_area_units() {
    let mut model = blank(DVec3::new(0.0381, 0.0889, 0.6096));
    assign_raw(&mut model);
    let units = UnitSettings {
        length: benchup_core::LengthUnit::Inches,
        length_format: benchup_core::LengthFormat::Fractional,
        area: benchup_core::AreaUnit::SquareFeet,
        ..Default::default()
    };
    for report in [CutReport::CuttingPlan, CutReport::WorkshopLabels] {
        let bytes = crate::project_files::render_cut_report(
            report, "Shelf", &model, &BTreeSet::new(), LayoutSettings::default(), units, &StockUnits::new(),
        ).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("1 1/2 in \\327 3 1/2 in"));
        assert!(text.contains("24 in"));
        assert!(!text.contains(" mm"));
        if report == CutReport::CuttingPlan {
            assert!(text.contains("0.583 ft"));
            assert!(text.contains("Kerf: 1/8 in"));
        }
    }
}

#[test]
fn pdf_escapes_names_paginates_the_summary_and_has_valid_cross_reference_offsets() {
    assert_eq!(
        pdf_string("Café (A) \\ new\nline"),
        "Caf\\351 \\050A\\051 \\134 new line"
    );
    let plan = CuttingPlan {
        groups: (0..70)
            .map(|i| CutGroup { mirrored: Vec::new(),
                material_id: None,
                material: material(),
                dimensions: [380, 890, 6000 + i * 10],
                rectangular: i % 2 == 0,
                grain: Default::default(),
                joinery: Default::default(),
                objects: Vec::new(),
                parts: vec![format!(
                    "{} (Part {}) \\ Café",
                    "LongAssemblyName".repeat(30),
                    i
                )],
            })
            .collect(),
        skipped: 3,
        joinery_omitted: false,
    };
    let bytes = plan.pdf("Bench (rev 2) \\ Shop", true, false);
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.starts_with("%PDF-1.4"));
    assert!(text.ends_with("%%EOF\n"));
    assert!(text.contains("Bench \\050rev 2\\051 \\134 Shop"));
    assert!(text.contains("Selected parts"));
    let pages = text.matches("/Type /Page /").count();
    assert!(pages > 1);
    assert!(!text.contains("PART REFERENCES"));
    assert!(text.contains("LongAssemblyName"));
    assert!(!text.contains("BENCHUP / WOODWORKING"));
    assert_eq!(
        text.matches("Finished sizes - verify before cutting")
            .count(),
        pages
    );
    let xref: usize = text
        .split("startxref\n")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(&bytes[xref..xref + 4], b"xref");
    let xref_table = &text[xref..];
    let size: usize = xref_table
        .lines()
        .nth(1)
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    for (i, line) in xref_table.lines().skip(3).take(size - 1).enumerate() {
        let offset: usize = line[..10].parse().unwrap();
        assert!(text[offset..].starts_with(&format!("{} 0 obj\n", i + 1)));
    }
    // Content stream lengths must count exact bytes, including trailing newlines.
    for stream in text.split("<< /Length ").skip(1) {
        let length: usize = stream.split_whitespace().next().unwrap().parse().unwrap();
        let data = stream.split_once("stream\n").unwrap().1;
        assert!(data[length..].starts_with("endstream"));
    }
}

#[test]
fn visibility_respects_hidden_ancestors_and_tags_for_both_export_scopes() {
    for mode in [
        "object",
        "ancestor",
        "object_tag",
        "ancestor_tag",
        "geometry",
        "geometry_tag",
    ] {
        let mut model = Model::default();
        let board = add_board(
            &mut model,
            DVec3::new(0.038, 0.089, 0.6),
            DVec3::ZERO,
            "Excluded board",
            false,
        );
        let assembly = model
            .make_object(&BTreeSet::from([board]), false, "Assembly")
            .unwrap();
        let board = *model.objects[&assembly]
            .entities
            .iter()
            .find(|id| model.objects.contains_key(id))
            .unwrap();
        add_board(
            &mut model,
            DVec3::new(0.038, 0.089, 0.6),
            DVec3::Y,
            "Visible board",
            false,
        );
        let targets = match mode {
            "ancestor" | "ancestor_tag" => BTreeSet::from([assembly]),
            "geometry" | "geometry_tag" => model
                .expand_entities(&BTreeSet::from([board]))
                .into_iter()
                .filter(|id| !model.objects.contains_key(id))
                .collect(),
            _ => BTreeSet::from([board]),
        };
        if mode.ends_with("_tag") {
            let tag = model.add_tag("Hidden stock").unwrap();
            model.assign_tag(&targets, Some(tag)).unwrap();
            model.tags.get_mut(&tag).unwrap().visible = false;
        } else {
            model.hidden.extend(targets);
        }
        let before = model.clone();
        let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
        assert_eq!(plan.groups[0].parts.len(), 1, "{mode}");
        assert!(plan.groups[0].parts[0].contains("Visible board"), "{mode}");
        assert_eq!(
            plan.skipped, 0,
            "Hidden items should not count as unusable parts: {mode}"
        );
        assert!(
            CuttingPlan::collect(&model, &BTreeSet::from([assembly])).is_err(),
            "{mode}"
        );
        assert_eq!(model, before);
    }
}

#[test]
fn only_assigned_objects_are_included_and_materials_keep_equal_cuts_separate() {
    let mut model = Model::default();
    let a = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::ZERO,
        "Assigned",
        false,
    );
    let b = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::X,
        "Unassigned",
        false,
    );
    model.objects.get_mut(&b).unwrap().stock_material = None;
    assert!(
        CuttingPlan::collect(&model, &BTreeSet::from([b]))
            .unwrap_err()
            .contains("Assign a material")
    );
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.skipped, 1);
    let mut other = material();
    other.name = "Catalog pine".into();
    model.objects.get_mut(&b).unwrap().stock_material = Some(other);
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups.len(), 2);
    let pdf = String::from_utf8(plan.pdf("Materials", false, true)).unwrap();
    assert!(pdf.contains("Material: Catalog oak"));
    assert!(pdf.contains("Material: Catalog pine"));
    assert!(!pdf.contains("Suggested stock"));
    // Assignment survives document round-trips and copies, and defaults for old data.
    let saved = serde_json::to_string(&model).unwrap();
    let restored: Model = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored, model);
    let copy = model.copy_entities(&BTreeSet::from([a]));
    assert!(
        copy.objects
            .values()
            .any(|o| o.stock_material == Some(material()))
    );
    let mut legacy = serde_json::to_value(&model.objects[&a]).unwrap();
    legacy.as_object_mut().unwrap().remove("stock_material");
    let legacy: benchup_core::Object = serde_json::from_value(legacy).unwrap();
    assert!(legacy.stock_material.is_none());
}

#[test]
fn assembly_material_is_inherited_and_child_assignment_overrides_it() {
    let mut model = blank(DVec3::new(0.038, 0.089, 0.6));
    assign_raw(&mut model);
    let roots = model.root_entities();
    let assembly = model.make_object(&roots, false, "Assembly").unwrap();
    let mut parent_material = material();
    parent_material.name = "Parent".into();
    model.objects.get_mut(&assembly).unwrap().stock_material = Some(parent_material.clone());
    let child = *model.objects[&assembly].entities.first().unwrap();
    assert_eq!(
        CuttingPlan::collect(&model, &BTreeSet::new())
            .unwrap()
            .groups[0]
            .material,
        material()
    );
    model.objects.get_mut(&child).unwrap().stock_material = None;
    assert_eq!(
        CuttingPlan::collect(&model, &BTreeSet::new())
            .unwrap()
            .groups[0]
            .material,
        parent_material
    );
}

#[test]
fn cut_list_sorts_by_group_then_descending_quantity_and_cut_length() {
    let plan = CuttingPlan {
        groups: [
            ("Zeta", 4, 8000),
            ("Beta", 2, 6000),
            ("Alpha", 1, 7000),
            ("Beta", 2, 9000),
            ("Beta", 3, 5000),
        ]
        .into_iter()
        .map(|(name, quantity, length)| CutGroup { mirrored: Vec::new(),
            material_id: None,
            material: material(),
            dimensions: [380, 890, length],
            rectangular: true,
            grain: Default::default(),
            joinery: Default::default(),
            objects: Vec::new(),
            parts: vec![name.into(); quantity],
        })
        .collect(),
        skipped: 0,
        joinery_omitted: false,
    };
    for group_stock in [false, true] {
        let pdf = String::from_utf8(plan.pdf_with_layout(
            "Sorted cuts",
            false,
            group_stock,
            LayoutSettings {
                board_length_mm: 1000.,
                ..LayoutSettings::default()
            },
            test_units(),
            &StockUnits::new(),
        ))
        .unwrap();
        let mut remaining = pdf.as_str();
        for (index, length) in [700, 500, 900, 600, 800].into_iter().enumerate() {
            remaining = remaining
                .split_once(&format!("(P{:03})", index + 1))
                .expect("Part labels follow the sorted rows")
                .1;
            let (row, tail) = remaining.split_once(&format!("({length} mm)")).unwrap();
            assert!(!row.contains("(P00"), "Cut lengths follow the sorted rows");
            remaining = tail;
        }
        if group_stock {
            for (index, (length, quantity)) in [(700,1), (500,3), (900,2), (600,2), (800,4)].into_iter().enumerate() {
                assert!(pdf.contains(&format!("P{:03} \\327{quantity} - 89 mm \\327 {length} mm", index + 1)));
            }
        }
    }
}

#[test]
fn stock_grouping_preserves_visible_only_collection() {
    let mut model = Model::default();
    let size = DVec3::new(0.018, 0.3, 0.6);
    add_board(&mut model, size, DVec3::ZERO, "Visible panel", false);
    let hidden = add_board(&mut model, size, DVec3::X, "Hidden panel", false);
    model.hidden.insert(hidden);
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    let pdf = String::from_utf8(plan.pdf("Cabinet", false, true)).unwrap();
    assert!(pdf.contains("Material: Catalog oak"));
    assert!(pdf.contains("1 piece | Net cut area: 0.180 m\\262"));
}

#[test]
fn stock_pdf_includes_colored_coded_diagrams_and_uses_the_selected_kerf() {
    let plan = CuttingPlan {
        groups: vec![CutGroup { mirrored: Vec::new(),
            material_id: None,
            material: benchup_core::StockMaterial {
                name: "Oak board".into(),
                dimensions: [380, 890, 10000],
                species: None,
            },
            dimensions: [380, 890, 5000],
            rectangular: true,
            grain: Default::default(),
            joinery: Default::default(),
            objects: Vec::new(),
            parts: vec!["A".into(), "B".into()],
        }],
        skipped: 0,
        joinery_omitted: false,
    };
    let settings = LayoutSettings {
        board_length_mm: 1000.,
        kerf_mm: 3.,
        ..LayoutSettings::default()
    };
    let with_kerf =
        String::from_utf8(plan.pdf_with_layout("Bench", false, true, settings, test_units(), &StockUnits::new())).unwrap();
    assert!(with_kerf.contains("Stock required: 2 boards"));
    let required = plan.material_requirements(settings);
    assert_eq!(required.len(), 1);
    assert_eq!(required[0].quantity, 2);
    assert_eq!(required[0].excluded, 0);
    assert_eq!(plan.material_requirements(LayoutSettings { kerf_mm: 0., ..settings })[0].quantity, 1);
    assert!(with_kerf.contains("BOARD 1 of 2"));
    assert!(with_kerf.contains("BOARD 2 of 2"));
    assert!(with_kerf.contains("Kerf: 3 mm"));
    assert!(with_kerf.contains("P001 \\3271 - 89 mm \\327 500 mm"));
    assert!(
        with_kerf.contains(" re B Q"),
        "Diagrams and color swatches use vector rectangles"
    );
    let no_kerf = String::from_utf8(plan.pdf_with_layout(
        "Bench",
        false,
        true,
        LayoutSettings {
            kerf_mm: 0.,
            ..settings
        },
        test_units(),
        &StockUnits::new(),
    ))
    .unwrap();
    assert!(no_kerf.contains("Stock required: 1 board"));
    assert!(!no_kerf.contains("BOARD 2"));
    let plain = String::from_utf8(plan.pdf_with_layout("Bench", false, false, settings, test_units(), &StockUnits::new())).unwrap();
    assert!(!plain.contains("BOARD 1"));
    assert!(!plain.contains(" re B Q"));
    for i in 0..100 {
        for j in 0..i {
            assert_ne!(mark_color(i), mark_color(j));
        }
    }
}

#[test]
fn oversized_cuts_are_reported_without_silently_increasing_the_stock_size() {
    let plan = CuttingPlan {
        groups: vec![CutGroup { mirrored: Vec::new(),
            material_id: None,
            material: material(),
            dimensions: [180, 13000, 30000],
            rectangular: true,
            grain: Default::default(),
            joinery: Default::default(),
            objects: Vec::new(),
            parts: vec!["Too large".into()],
        }],
        skipped: 0,
        joinery_omitted: false,
    };
    let pdf = String::from_utf8(plan.pdf("Cabinet", false, true)).unwrap();
    assert!(pdf.contains("DOES NOT FIT SELECTED STOCK"));
    assert!(pdf.contains("P001: 1 piece, 1300 mm \\327 3000 mm"));
    assert!(!pdf.contains("SHEET 1"));
}

#[test]
fn group_column_shows_named_hierarchy_and_omits_generated_group_names() {
    let mut model = Model::default();
    let board = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::ZERO,
        "Leg",
        false,
    );
    let generated = model
        .make_object(&BTreeSet::from([board]), false, "Group#42")
        .unwrap();
    let frame = model
        .make_object(&BTreeSet::from([generated]), false, "Frame")
        .unwrap();
    model
        .make_object(&BTreeSet::from([frame]), false, "Bench")
        .unwrap();
    let other = add_board(
        &mut model,
        DVec3::new(0.038, 0.089, 0.6),
        DVec3::X,
        "Side",
        false,
    );
    model
        .make_object(&BTreeSet::from([other]), false, "Cabinet")
        .unwrap();
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(
        plan.groups.len(),
        1,
        "Keep matching cuts grouped across hierarchies"
    );
    assert_eq!(plan.groups[0].parts.len(), 2);
    assert_eq!(
        group_lines(&plan.groups[0]),
        ["Bench/Frame/Leg", "Cabinet/Side"]
    );
    for grouped in [false, true] {
        let pdf = String::from_utf8(plan.pdf("Workshop", false, grouped)).unwrap();
        assert!(pdf.contains("(GROUP)"));
        assert!(pdf.contains("Bench/Frame/Leg"));
        assert!(pdf.contains("Cabinet/Side"));
        assert!(!pdf.contains("Group#42"));
        assert!(!pdf.contains("part #"));
        assert!(!pdf.contains("[#"));
    }
}

#[test]
fn group_column_deduplicates_paths_wraps_long_names_and_handles_unnamed_parts() {
    for name in ["Group#1", "Group#12345", "Group #42"] {
        assert!(automatic_group_name(name));
    }
    for name in ["Group", "Group#", "Group#Leg", "MyGroup#42"] {
        assert!(!automatic_group_name(name));
    }
    let group = CutGroup { mirrored: Vec::new(),
        material_id: None,
        material: material(),
        dimensions: [180, 3000, 6000],
        rectangular: true,
        grain: Default::default(),
        joinery: Default::default(),
        objects: Vec::new(),
        parts: vec!["Bench/Frame/Leg".into(), "Bench/Frame/Leg".into()],
    };
    assert_eq!(group_lines(&group), ["Bench/Frame/Leg"]);
    let group = CutGroup { mirrored: Vec::new(),
        material_id: None,
        parts: vec!["".into()],
        ..group
    };
    assert_eq!(group_lines(&group), ["-"]);
    let long = "LongParent/".repeat(200);
    let group = CutGroup { mirrored: Vec::new(),
        material_id: None,
        parts: vec![long.clone()],
        ..group
    };
    let lines = group_lines(&group);
    assert!(lines.iter().all(|line| line.chars().count() <= 32));
    assert_eq!(lines.join(""), long);
    let plan = CuttingPlan {
        groups: vec![group],
        skipped: 0,
        joinery_omitted: false,
    };
    let pdf = String::from_utf8(plan.pdf("Long hierarchy", false, false)).unwrap();
    assert!(pdf.matches("/Type /Page /").count() > 1);
    assert!(pdf.contains("continued"));
}

#[test]
fn fractional_door_stock_places_both_rails_and_all_three_stiles_on_one_board() {
    let mut model = Model::default();
    let maple = benchup_core::StockMaterial {
        name: "Hard maple".into(),
        dimensions: [190, 1397, 24384],
        species: None,
    };
    // Equal ¾-inch thicknesses just below and above the 19.05 mm midpoint.
    for i in 0..5 {
        let (name, size, grain) = if i < 3 {
            ("Stile", DVec3::new(0.7366, 0.0514, 0.01905 - 2e-12), DVec3::X)
        } else {
            ("Rail", DVec3::new(0.0514, 0.4175, 0.01905 + 2e-12), DVec3::Y)
        };
        let id = add_board(&mut model, size, DVec3::X * i as f64, name, false);
        model.objects.get_mut(&id).unwrap().stock_material = Some(maple.clone());
        model.set_grain_direction(id, Some(grain)).unwrap();
    }
    let settings = LayoutSettings::default();
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    let view = plan.view(settings);
    let section = &view.sections[0];
    assert_eq!(section.rows.len(), 2);
    assert_eq!(section.sheets(), 1);
    assert_eq!(section.excluded(), 0);
    let placements = &section.layout.stock[0].placements;
    for row in &section.rows {
        assert_eq!(placements.iter().filter(|p| p.mark == row.mark).count(), row.quantity);
    }
    assert_eq!(placements.len(), 5);
    assert_eq!(plan.material_requirements(settings)[0].excluded, 0);
    let pdf = String::from_utf8(plan.pdf("Door", false, true)).unwrap();
    assert!(!pdf.contains("DOES NOT FIT SELECTED STOCK"));
}

#[test]
fn thickness_beyond_the_stock_rounding_boundary_still_requires_thicker_stock() {
    let mut model = Model::default();
    for (i, thickness) in [0.019051, 0.0191].into_iter().enumerate() {
        let size = DVec3::new(0.4175, 0.0514, thickness);
        let id = add_board(&mut model, size, DVec3::X * i as f64, "Rail", false);
        model.objects.get_mut(&id).unwrap().stock_material.as_mut().unwrap().dimensions = [190, 1397, 24384];
    }
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    let view = plan.view(LayoutSettings::default());
    assert_eq!(view.sections[0].excluded(), 2);
    assert_eq!(view.sections[0].sheets(), 0);
}

#[test]
fn assigned_stock_rejects_cuts_that_exceed_thickness_or_width() {
    for (dimensions, rectangular) in [
        ([400, 890, 5000], true),
        ([380, 900, 5000], true),
        ([400, 890, 5000], false),
        ([380, 900, 5000], false),
    ] {
        let plan = CuttingPlan {
            groups: vec![CutGroup { mirrored: Vec::new(),
                material_id: None,
                material: benchup_core::StockMaterial {
                    name: "Narrow stock".into(),
                    dimensions: [380, 890, 10000],
                    species: None,
                },
                dimensions,
                rectangular,
                grain: Default::default(),
                joinery: Default::default(),
                objects: Vec::new(),
                parts: vec!["Too large".into()],
            }],
            skipped: 0,
            joinery_omitted: false,
        };
        let pdf = String::from_utf8(plan.pdf_with_layout(
            "Fit",
            false,
            true,
            LayoutSettings {
                allow_rotation: false,
                ..Default::default()
            },
            test_units(),
            &StockUnits::new(),
        ))
        .unwrap();
        let required = plan.material_requirements(LayoutSettings {
            allow_rotation: false,
            ..Default::default()
        });
        assert_eq!(required[0].quantity, 0);
        assert_eq!(required[0].excluded, 1);
        assert!(pdf.contains("DOES NOT FIT SELECTED STOCK"));
        assert!(!pdf.contains("BOARD 1"));
    }
}

#[test]
fn equal_pieces_stay_in_one_row_across_a_rounding_step() {
    let mut model = Model::default();
    // 3/4 inch is 19.05 mm, halfway between two tenths.
    for (i, side) in [0.0190499, 0.0190501, 0.0192].into_iter().enumerate() {
        add_board(&mut model, DVec3::new(0.3, side, side), DVec3::Y * i as f64, "Pin", false);
    }
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    let rows: Vec<_> = plan.groups.iter().map(|group| (group.dimensions, group.parts.len())).collect();
    assert_eq!(rows, [([190, 190, 3000], 2), ([192, 192, 3000], 1)]);
}

#[test]
fn left_and_right_pieces_are_counted_in_one_row() {
    let mut model = Model::default();
    let ids = [0., 1., 2.].map(|y| add_board(&mut model, DVec3::new(0.9, 0.2, 0.1), DVec3::Y * y, "Girt", false));
    let view = |model: &Model| CuttingPlan::collect(model, &BTreeSet::new()).unwrap().view(LayoutSettings::default());
    assert!(view(&model).sections[0].rows[0].mirrored.is_empty());
    // A slanted corner at one end makes the girts differ once turned.
    let corners: Vec<_> = ids.iter().enumerate().map(|(i, id)| {
        let end = if i == 0 { 0. } else { 0.9 };
        model.selection_vertices(&BTreeSet::from([*id])).into_iter()
            .filter(|v| {
                let p = model.vertices[v].position;
                (p.x - end).abs() < 1e-9 && (p.y - i as f64).abs() < 1e-9
            }).collect::<Vec<_>>()
    }).collect();
    for (i, corners) in corners.iter().enumerate() {
        for v in corners {
            model.vertices.get_mut(v).unwrap().position.x += if i == 0 { 0.05 } else { -0.05 };
        }
    }
    for id in ids {
        model.objects.get_mut(&id).unwrap().reference_faces =
            benchup_core::ReferenceFaces { primary: Some(DVec3::Z), secondary: Some(DVec3::Y), zero_end: None };
    }
    let row = &view(&model).sections[0].rows[0];
    assert_eq!((row.quantity, row.mirrored.len()), (3, 1));
    assert_eq!((&row.mirrored[0].ids, &row.mirrored[0].mirrored), (&vec![ids[0]], &vec![ids[1], ids[2]]));
    assert_eq!(mirrored_text(&row.mirrored).unwrap(), "1 + 2 mirrored");
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert!(String::from_utf8(plan.pdf("Girts", false, true)).unwrap().contains("1 + 2 mirrored"));
}

#[test]
fn material_ids_keep_identical_catalog_entries_in_separate_cut_groups() {
    let mut model = Model::default();
    let a = add_board(
        &mut model,
        DVec3::new(0.019, 0.089, 0.6),
        DVec3::ZERO,
        "A",
        false,
    );
    let b = add_board(
        &mut model,
        DVec3::new(0.019, 0.089, 0.6),
        DVec3::X,
        "B",
        false,
    );
    let first = benchup_core::MaterialId::new_v4();
    let second = benchup_core::MaterialId::new_v4();
    for (object, id) in [(a, first), (b, second)] {
        model.objects.get_mut(&object).unwrap().stock_material = None;
        model.objects.get_mut(&object).unwrap().stock_material_id = Some(id);
        model.stock_materials.insert(id, material());
    }
    let plan = CuttingPlan::collect(&model, &BTreeSet::new()).unwrap();
    assert_eq!(plan.groups.len(), 2);
    assert_ne!(plan.groups[0].material_id, plan.groups[1].material_id);
    let required = plan.material_requirements(LayoutSettings::default());
    assert_eq!(required.len(), 2);
    assert_ne!(required[0].material_id, required[1].material_id);
    assert!(required.iter().all(|item| item.quantity == 1));

    // Same name and dimensions, different purchasing categories.
    let units = StockUnits::from([(first, StockUnit::Board), (second, StockUnit::Sheet)]);
    let bytes = crate::project_files::render_cut_report(
        CutReport::CuttingPlan, "Mixed", &model, &BTreeSet::new(), LayoutSettings::default(), test_units(), &units,
    ).unwrap();
    let pdf = String::from_utf8(bytes).unwrap();
    for label in ["Stock required: 1 board", "Stock required: 1 sheet", "BOARD 1 of 1", "SHEET 1 of 1"] {
        assert_eq!(pdf.matches(label).count(), 1, "{label}");
    }
}

#[test]
fn view_agrees_with_the_estimates_and_pdf_on_sheets_and_oversized_cuts() {
    let group = |dimensions: [u64; 3], parts: usize| CutGroup { mirrored: Vec::new(),
        material_id: None,
        material: material(),
        dimensions,
        rectangular: true,
        grain: Default::default(),
        joinery: Default::default(),
        objects: Vec::new(),
        parts: vec!["Part".into(); parts],
    };
    let plan = CuttingPlan {
        groups: vec![group([180, 6000, 20000], 3), group([180, 13000, 30000], 1)],
        skipped: 0,
        joinery_omitted: false,
    };
    let settings = LayoutSettings::default();
    let view = plan.view(settings);
    let required = plan.material_requirements(settings);
    assert_eq!(view.sections.len(), required.len());
    let section = &view.sections[0];
    assert_eq!(section.sheets(), required[0].quantity);
    assert_eq!(section.excluded(), required[0].excluded);
    assert_eq!(section.excluded(), 1);
    assert_eq!(section.layout.oversized[0].mark, 1);
    let pdf = String::from_utf8(plan.pdf("Cabinet", false, true)).unwrap();
    assert!(pdf.contains("DOES NOT FIT SELECTED STOCK"));
}

#[test]
fn diagonal_hatching_stays_inside_each_remnant() {
    let segments: Vec<_> = hatch_lines(22., 11., 8.).collect();
    assert_eq!(segments.len(), 4);
    for (i, endpoints) in segments.iter().enumerate() {
        for &[x, y] in endpoints {
            assert!((0. ..=22.).contains(&x) && (0. ..=11.).contains(&y));
            assert_eq!(x + y, 8. * (i + 1) as f64);
            assert!(x == 0. || y == 0. || x == 22. || y == 11.);
        }
    }
}

#[test]
fn pdf_offcut_clips_its_strokes_and_reports_when_dimensions_need_a_legend() {
    let mut pdf = Pdf::new("Hall bench", "Cut list", false);
    assert!(pdf.offcut(30., 220., 120., 35., "Keep 475 x 250 mm"));
    assert!(pdf.page.contains("re W n"));
    assert!(pdf.page.contains("[2.5 2] 0 d"));
    assert!(pdf.page.contains("(Keep 475 x 250 mm)"));
    let start = pdf.page.len();
    assert!(!pdf.offcut(30., 100., 50., 3., "Keep 300 x 60 mm"));
    assert!(!pdf.page[start..].contains(" Tj"));
    assert!(pdf.page.ends_with("Q\n"));
}
