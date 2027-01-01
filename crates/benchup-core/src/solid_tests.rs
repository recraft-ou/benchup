use crate::{Axis, DVec3, History, Model, SolidOperation};
use std::collections::BTreeSet;

fn box_model(min: DVec3, max: DVec3) -> Model {
    let mut model = Model::default();
    let corners = [
        min,
        DVec3::new(max.x, min.y, min.z),
        DVec3::new(max.x, max.y, min.z),
        DVec3::new(min.x, max.y, min.z),
    ];
    for i in 0..4 {
        model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
    }
    let face = *model.faces.keys().next().unwrap();
    let normal = crate::faces::plane(&model, &model.faces[&face].vertices)
        .unwrap()
        .normal;
    model.push_pull(face, (max.z - min.z) / normal.z).unwrap();
    model
}
fn add_box(model: &mut Model, min: DVec3, max: DVec3) -> u64 {
    let body = box_model(min, max);
    let ids = model.paste_entities(&body, DVec3::ZERO);
    model.make_object(&ids, false, "Box").unwrap()
}
fn pair() -> (Model, u64, u64) {
    let mut model = Model::default();
    let a = add_box(&mut model, DVec3::ZERO, DVec3::splat(2.));
    let b = add_box(&mut model, DVec3::new(1., 0., 0.), DVec3::new(3., 2., 2.));
    (model, a, b)
}
fn volume(model: &Model, ids: &BTreeSet<u64>) -> f64 {
    ids.iter().map(|id| model.solid_volume(*id).unwrap()).sum()
}
#[test]
fn intersect_keeps_submillimeter_faces_above_document_precision() {
    // Two 10 mm blocks overlap by 0.25 mm along each axis. Each face
    // of the result measures 0.0625 mm² and is well above EPS².
    let mut model = Model::default();
    let a = add_box(&mut model, DVec3::ZERO, DVec3::splat(0.010));
    let b = add_box(&mut model, DVec3::splat(0.00975), DVec3::splat(0.01975));
    let result = model.boolean_solids(a, b, SolidOperation::Intersect).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(model.faces.len(), 6);
    assert!((volume(&model, &result) - 0.00025_f64.powi(3)).abs() < 1e-16);
    for face in model.faces.values() {
        assert!((model.face_area(face) - 0.00025_f64.powi(2)).abs() < 1e-13);
    }
    model.validate().unwrap();
}

#[test]
fn overlapping_boxes_union_intersection_trim_and_split_have_correct_volumes() {
    for (operation, expected, pieces) in [
        (SolidOperation::Union, 12., 1),
        (SolidOperation::OuterShell, 12., 1),
        (SolidOperation::Intersect, 4., 1),
        (SolidOperation::Trim, 4., 1),
        (SolidOperation::Split, 12., 3),
    ] {
        let (mut model, a, b) = pair();
        assert!((model.solid_volume(a).unwrap() - 8.).abs() < 1e-6);
        let result = model.boolean_solids(a, b, operation).unwrap();
        assert_eq!(result.len(), pieces, "{operation:?}");
        assert!(
            (volume(&model, &result) - expected).abs() < 1e-6,
            "{operation:?}"
        );
        assert_eq!(
            model.objects.contains_key(&a),
            operation == SolidOperation::Trim
        );
        model.validate().unwrap();
        if operation == SolidOperation::Union {
            assert_eq!(
                model.faces.len(),
                6,
                "Coplanar fragments should merge into editable faces"
            );
        }
    }
}
#[test]
fn boolean_results_carry_no_vertices_sitting_on_straight_edges() {
    // Fused boxes are one 3 x 2 x 2 block; trimming off a corner leaves a box too.
    for (operation, vertices) in [
        (SolidOperation::Union, 8),
        (SolidOperation::OuterShell, 8),
        (SolidOperation::Intersect, 8),
        (SolidOperation::Trim, 8),
    ] {
        let (mut model, a, b) = pair();
        model.boolean_solids(a, b, operation).unwrap();
        let used: BTreeSet<u64> = model.edges.values().flat_map(|e| [e.a, e.b]).collect();
        let expected = if operation == SolidOperation::Trim { 16 } else { vertices };
        assert_eq!(used.len(), expected, "{operation:?}");
    }
}
#[test]
fn booleans_are_undoable_and_invalid_or_locked_operands_do_not_mutate() {
    let (mut model, a, b) = pair();
    let before = model.clone();
    let result = model.boolean_solids(a, b, SolidOperation::Union).unwrap();
    let mut history = History::default();
    history.record("Union", before.clone(), &model);
    assert!(history.undo(&mut model));
    assert_eq!(model, before);
    assert!(history.redo(&mut model));
    assert!((volume(&model, &result) - 12.).abs() < 1e-6);
    let (mut model, a, b) = pair();
    model.locked.insert(a);
    let before = model.clone();
    assert!(model.boolean_solids(a, b, SolidOperation::Union).is_err());
    assert_eq!(model, before);
    model.locked.clear();
    let face = *model
        .expand_entities(&BTreeSet::from([a]))
        .iter()
        .find(|id| model.faces.contains_key(id))
        .unwrap();
    // Delete inside the group so the object stays available as an open operand.
    assert!(model.enter_object(a));
    model.erase(&BTreeSet::from([face]));
    model.edit_context = None;
    let before = model.clone();
    assert!(model.boolean_solids(a, b, SolidOperation::Union).is_err());
    assert_eq!(model, before);
}
#[test]
fn disjoint_lines_skip_face_search_but_still_close_and_split() {
    let mut m = Model::default();
    crate::faces::FACE_SEARCHES.set(0);
    for i in 0..32 {
        let a = DVec3::Y * i as f64;
        m.add_edge(a, a + DVec3::X).unwrap();
    }
    let searches = crate::faces::FACE_SEARCHES.get();
    assert_eq!(m.vertices.len(), 64);
    assert_eq!(m.edges.len(), 32);
    m.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
    m.add_edge(DVec3::X, DVec3::X + DVec3::Y).unwrap();
    assert_eq!(m.faces.len(), 1);
    m.add_edge(0.5 * DVec3::X, 0.5 * DVec3::X - DVec3::Y).unwrap();
    assert_eq!(m.faces.values().next().unwrap().vertices.len(), 5);
    m.validate().unwrap();
    assert_eq!(searches, 0, "isolated lines cannot close a face");
}

#[test]
#[ignore = "Manual drawing throughput measurement"]
fn disjoint_drawing_timing() {
    for n in [128, 512, 1024] {
        for trial in 0..3 {
            let mut m = Model::default();
            let start = std::time::Instant::now();
            for i in 0..n {
                let a = DVec3::Y * i as f64;
                m.add_edge(a, a + DVec3::X).unwrap();
            }
            let ms = start.elapsed().as_secs_f64() * 1000.;
            m.validate().unwrap();
            assert_eq!(m.edges.len(), n);
            assert_eq!(m.vertices.len(), 2 * n);
            eprintln!("DISJOINT {n} {trial} {ms:.3}");
        }
    }
}

#[test]
fn disjoint_touching_and_nested_solids() {
    for (min, max, union) in [
        (DVec3::new(3., 0., 0.), DVec3::new(4., 1., 1.), 9.),
        (DVec3::new(2., 0., 0.), DVec3::new(3., 2., 2.), 12.),
        (DVec3::splat(0.5), DVec3::splat(1.5), 8.),
    ] {
        let mut model = Model::default();
        let a = add_box(&mut model, DVec3::ZERO, DVec3::splat(2.));
        let b = add_box(&mut model, min, max);
        let result = model.boolean_solids(a, b, SolidOperation::Union).unwrap();
        assert!((volume(&model, &result) - union).abs() < 1e-6);
        model.validate().unwrap();
    }
}
#[test]
fn qa_constrained_move_preview_matches_commit() {
    let mut m = Model::default();
    let edge = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let vertex = m.edges[&edge].a;
    m.constrain(vertex, m.fixed_constraint(vertex).unwrap()).unwrap();
    let selection = BTreeSet::from([edge]);
    let plan = crate::modeling::MovePreview::new(&m, &selection).unwrap();
    let mut preview = m.clone();
    assert!(m.move_selection(&selection, DVec3::Y).is_err());
    assert!(plan.update(&mut preview, DVec3::Y).is_err());
    plan.update(&mut preview, DVec3::ZERO).unwrap();
    assert_eq!(preview, m);
}

#[test]
fn qa_constrained_move_checks_shared_vertices_and_valid_translation() {
    let mut m = Model::default();
    let a = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let b = m.add_edge(DVec3::X, DVec3::X + DVec3::Y).unwrap();
    m.constrain(b, crate::Constraint::Length(1.)).unwrap();
    let mut preview = m.clone();
    let one = BTreeSet::from([a]);
    let plan = crate::modeling::MovePreview::new(&m, &one).unwrap();
    assert!(plan.update(&mut preview, DVec3::X).is_err());
    assert!(m.move_selection(&one, DVec3::X).is_err());
    let both = BTreeSet::from([a, b]);
    let plan = crate::modeling::MovePreview::new(&m, &both).unwrap();
    plan.update(&mut preview, DVec3::Z).unwrap();
    m.move_selection(&both, DVec3::Z).unwrap();
    assert_eq!(preview, m);
}

#[test]
fn flip_preserves_component_links_and_reflected_frames_when_editing_and_copying() {
    let mut model = box_model(DVec3::ZERO, DVec3::new(4., 2., 1.));
    let ids = model.root_entities();
    let original = model.make_object(&ids, true, "Component").unwrap();
    let copy = model.copy_entities(&BTreeSet::from([original]));
    let peer = *model.paste_entities(&copy, DVec3::X * 8.).first().unwrap();
    model
        .flip_selection(&BTreeSet::from([peer]), Axis::X)
        .unwrap();
    assert_eq!(
        model.objects[&peer].transform.unwrap().axes,
        DVec3::new(-1., 1., 1.)
    );
    assert!(model.enter_object(original));
    let face = *model
        .expand_entities(&model.objects[&original].entities)
        .iter()
        .find(|id| {
            model.faces.contains_key(id)
                && model.faces[id]
                    .vertices
                    .iter()
                    .all(|id| model.vertices[id].position.x.abs() < 1e-7)
        })
        .unwrap();
    model.push_pull(face, 0.5).unwrap();
    model.edit_context = None;
    model.validate().unwrap();
    assert!(
        (model.solid_volume(original).unwrap() - model.solid_volume(peer).unwrap()).abs() < 1e-6
    );
    let source_frame = model.objects[&original].transform.unwrap();
    let peer_frame = model.objects[&peer].transform.unwrap();
    for (key, source) in &model.objects[&original].definition_entities {
        if let Some(edge) = model.edges.get(source) {
            let other = &model.edges[&model.objects[&peer].definition_entities[key]];
            for (a, b) in [(edge.a, other.a), (edge.b, other.b)] {
                let a = (model.vertices[&a].position - source_frame.translation)
                    * source_frame.axes
                    / source_frame.scale;
                let b = (model.vertices[&b].position - peer_frame.translation) * peer_frame.axes
                    / peer_frame.scale;
                assert!(a.distance(b) < 1e-7);
            }
        }
    }
    let copy = model.copy_entities(&BTreeSet::from([peer]));
    let pasted = model.paste_entities(&copy, DVec3::Y * 5.);
    assert_eq!(pasted.len(), 1);
    model.validate().unwrap();
}

#[test]
fn qa_constrained_scale_preview_matches_commit() {
    let mut m = Model::default();
    let edge = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    m.define_length(None, "Rail", 1.).unwrap();
    m.constrain(edge, crate::Constraint::Variable("Rail".into())).unwrap();
    let selection = BTreeSet::from([edge]);
    let plan = crate::modeling::ScalePreview::new(&m, &selection).unwrap();
    let mut preview = m.clone();
    assert!(m.scale_selection(&selection, DVec3::ZERO, 2.).is_err());
    assert!(plan.update(&mut preview, DVec3::ZERO, 2., None).is_err());
    assert!(plan.gpu_factors(DVec3::ZERO, 2., None).is_none());
}

#[test]
fn qa_constrained_scale_unrelated_edge_can_still_use_gpu() {
    let mut m = Model::default();
    let edge = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let other = m.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
    m.constrain(edge, crate::Constraint::Length(1.)).unwrap();
    let selection = BTreeSet::from([other]);
    let plan = crate::modeling::ScalePreview::new(&m, &selection).unwrap();
    let mut preview = m.clone();
    assert!(plan.gpu_factors(DVec3::ZERO, 2., None).is_some());
    plan.update(&mut preview, DVec3::ZERO, 2., None).unwrap();
    m.scale_selection(&selection, DVec3::ZERO, 2.).unwrap();
    assert_eq!(preview, m);
}

#[test]
fn rotated_solids_obey_volume_conservation_and_identical_solids_are_idempotent() {
    let (mut model, a, b) = pair();
    let rotation = glam::DQuat::from_rotation_z(0.43) * glam::DQuat::from_rotation_x(0.31);
    for vertex in model.vertices.values_mut() {
        vertex.position = rotation * vertex.position + DVec3::new(12., -7., 5.);
    }
    let result = model
        .boolean_solids(a, b, SolidOperation::Intersect)
        .unwrap();
    assert!((volume(&model, &result) - 4.).abs() < 1e-5);
    model.validate().unwrap();
    for operation in [
        SolidOperation::Union,
        SolidOperation::Intersect,
        SolidOperation::Split,
    ] {
        let mut model = Model::default();
        let a = add_box(&mut model, DVec3::ZERO, DVec3::splat(2.));
        let b = add_box(&mut model, DVec3::ZERO, DVec3::splat(2.));
        let result = model.boolean_solids(a, b, operation).unwrap();
        assert!((volume(&model, &result) - 8.).abs() < 1e-6);
        assert_eq!(result.len(), 1);
    }
    let (mut original, a, b) = pair();
    let vertices = original.selection_vertices(&BTreeSet::from([b]));
    let center = DVec3::new(2., 1., 1.);
    let rotation = glam::DQuat::from_rotation_z(0.41);
    for id in vertices {
        let v = original.vertices.get_mut(&id).unwrap();
        v.position = center + rotation * (v.position - center);
    }
    let mut union = original.clone();
    let u = union.boolean_solids(a, b, SolidOperation::Union).unwrap();
    let mut intersection = original.clone();
    let i = intersection
        .boolean_solids(a, b, SolidOperation::Intersect)
        .unwrap();
    assert!((volume(&union, &u) + volume(&intersection, &i) - 16.).abs() < 1e-5);
}

#[test]
fn outer_shell_fills_an_enclosed_void_while_union_preserves_it() {
    let mut cavity = Model::default();
    let outer = add_box(&mut cavity, DVec3::ZERO, DVec3::splat(4.));
    let cutter = add_box(&mut cavity, DVec3::ONE, DVec3::splat(3.));
    let shell = *cavity
        .boolean_solids(cutter, outer, SolidOperation::Trim)
        .unwrap()
        .first()
        .unwrap();
    cavity.erase(&BTreeSet::from([cutter]));
    assert!((cavity.solid_volume(shell).unwrap() - 56.).abs() < 1e-6);
    let extra = add_box(&mut cavity, DVec3::new(5., 0., 0.), DVec3::new(6., 1., 1.));
    let mut union = cavity.clone();
    let result = union
        .boolean_solids(shell, extra, SolidOperation::Union)
        .unwrap();
    assert!((volume(&union, &result) - 57.).abs() < 1e-6);
    let result = cavity
        .boolean_solids(shell, extra, SolidOperation::OuterShell)
        .unwrap();
    assert!((volume(&cavity, &result) - 65.).abs() < 1e-6);
}

#[test]
fn non_overlapping_intersection_trim_and_split_are_atomic_and_complete_trim_keeps_cutter() {
    for operation in [
        SolidOperation::Intersect,
        SolidOperation::Trim,
        SolidOperation::Split,
    ] {
        let mut model = Model::default();
        let a = add_box(&mut model, DVec3::ZERO, DVec3::ONE);
        let b = add_box(&mut model, DVec3::splat(3.), DVec3::splat(4.));
        let before = model.clone();
        assert!(model.boolean_solids(a, b, operation).is_err());
        assert_eq!(model, before);
    }
    let mut model = Model::default();
    let cutter = add_box(&mut model, DVec3::ZERO, DVec3::splat(4.));
    let target = add_box(&mut model, DVec3::ONE, DVec3::splat(2.));
    let result = model
        .boolean_solids(cutter, target, SolidOperation::Trim)
        .unwrap();
    assert!(result.is_empty());
    assert!(model.objects.contains_key(&cutter));
    assert!(!model.objects.contains_key(&target));
    model.validate().unwrap();
}

#[test]
fn boolean_results_preserve_materials_dimensions_elsewhere_and_scoped_component_edits() {
    let (mut model, a, b) = pair();
    let face_ids: Vec<_> = model
        .expand_entities(&BTreeSet::from([a]))
        .into_iter()
        .filter(|id| model.faces.contains_key(id))
        .collect();
    for id in face_ids {
        model.paint_face(id, [180, 60, 40]).unwrap();
    }
    let dimension = model
        .add_dimension(DVec3::ZERO, DVec3::new(2., 0., 0.), DVec3::NEG_Y)
        .unwrap();
    let result = model.boolean_solids(a, b, SolidOperation::Union).unwrap();
    assert!(model.face_colors.values().any(|c| *c == [180, 60, 40]));
    assert!(model.dimensions.contains_key(&dimension));
    assert!((model.dimensions[&dimension].length(&model) - 2.).abs() < 1e-7);
    let container = model
        .make_object(&result, true, "Boolean container")
        .unwrap();
    let copy = model.copy_entities(&BTreeSet::from([container]));
    let peer = *model.paste_entities(&copy, DVec3::Y * 6.).first().unwrap();
    assert!(model.enter_object(container));
    let first = *model.objects[&container].entities.first().unwrap();
    let second = add_box(&mut model, DVec3::new(2., 0., 0.), DVec3::new(4., 2., 2.));
    let results = model
        .boolean_solids(first, second, SolidOperation::Union)
        .unwrap();
    assert_eq!(results.len(), 1);
    model.edit_context = None;
    assert!((model.solid_volume(container).unwrap() - 16.).abs() < 1e-6);
    assert!((model.solid_volume(peer).unwrap() - 16.).abs() < 1e-6);
    model.validate().unwrap();
}

#[test]
fn faceted_curves_and_through_holes_remain_closed_after_clipping() {
    let mut cylinder = Model::default();
    let ring: Vec<_> = (0..12)
        .map(|i| {
            let angle = i as f64 * std::f64::consts::TAU / 12.;
            DVec3::new(angle.cos() * 2., angle.sin() * 2., 0.)
        })
        .collect();
    for i in 0..ring.len() {
        cylinder
            .add_edge(ring[i], ring[(i + 1) % ring.len()])
            .unwrap();
    }
    let face = *cylinder.faces.keys().next().unwrap();
    let normal = crate::faces::plane(&cylinder, &cylinder.faces[&face].vertices)
        .unwrap()
        .normal;
    cylinder.push_pull(face, 2. / normal.z).unwrap();
    let roots = cylinder.root_entities();
    let a = cylinder.make_object(&roots, false, "Cylinder").unwrap();
    assert!((cylinder.solid_volume(a).unwrap() - 24.).abs() < 1e-6);
    let b = add_box(
        &mut cylinder,
        DVec3::new(-1., -3., -1.),
        DVec3::new(1., 3., 3.),
    );
    let mut intersection = cylinder.clone();
    let overlap = intersection
        .boolean_solids(a, b, SolidOperation::Intersect)
        .unwrap();
    let joined = cylinder
        .boolean_solids(a, b, SolidOperation::Union)
        .unwrap();
    assert!((volume(&cylinder, &joined) + volume(&intersection, &overlap) - 72.).abs() < 1e-5);

    let mut ring = Model::default();
    for points in [
        [
            DVec3::new(-3., -3., 0.),
            DVec3::new(3., -3., 0.),
            DVec3::new(3., 3., 0.),
            DVec3::new(-3., 3., 0.),
        ],
        [
            DVec3::new(-1., -1., 0.),
            DVec3::new(1., -1., 0.),
            DVec3::new(1., 1., 0.),
            DVec3::new(-1., 1., 0.),
        ],
    ] {
        for i in 0..4 {
            ring.add_edge(points[i], points[(i + 1) % 4]).unwrap();
        }
    }
    let base = *ring.faces.keys().next().unwrap();
    let inner = *ring.faces.keys().next_back().unwrap();
    ring.erase(&BTreeSet::from([inner]));
    let normal = crate::faces::plane(&ring, &ring.faces[&base].vertices)
        .unwrap()
        .normal;
    ring.push_pull(base, 2. / normal.z).unwrap();
    let a = ring
        .make_object(&ring.root_entities(), false, "Through hole")
        .unwrap();
    assert!((ring.solid_volume(a).unwrap() - 64.).abs() < 1e-6);
    let b = add_box(&mut ring, DVec3::new(2., -1., 0.), DVec3::new(4., 1., 2.));
    let result = ring
        .boolean_solids(a, b, SolidOperation::OuterShell)
        .unwrap();
    assert!((volume(&ring, &result) - 68.).abs() < 1e-6);
    assert!(ring.faces.values().any(|f| !f.holes.is_empty()));
}

#[test]
fn outer_shell_removes_solid_islands_inside_an_enclosed_void() {
    let mut model = Model::default();
    let outer = add_box(&mut model, DVec3::ZERO, DVec3::splat(4.));
    let cutter = add_box(&mut model, DVec3::ONE, DVec3::splat(3.));
    let shell = *model
        .boolean_solids(cutter, outer, SolidOperation::Trim)
        .unwrap()
        .first()
        .unwrap();
    model.erase(&BTreeSet::from([cutter]));
    let island = add_box(&mut model, DVec3::splat(1.5), DVec3::splat(2.5));
    let mut union = model.clone();
    let result = union
        .boolean_solids(shell, island, SolidOperation::Union)
        .unwrap();
    assert!((volume(&union, &result) - 57.).abs() < 1e-6);
    let result = model
        .boolean_solids(shell, island, SolidOperation::OuterShell)
        .unwrap();
    assert!((volume(&model, &result) - 64.).abs() < 1e-6);
    assert_eq!(model.faces.len(), 6);
}

fn add_sheet(model: &mut Model, z: f64) -> u64 {
    let mut sheet = Model::default();
    let points = [
        DVec3::new(-1., -1., z),
        DVec3::new(3., -1., z),
        DVec3::new(3., 3., z),
        DVec3::new(-1., 3., z),
    ];
    for i in 0..4 {
        sheet.add_edge(points[i], points[(i + 1) % 4]).unwrap();
    }
    model
        .paste_entities(&sheet, DVec3::ZERO)
        .into_iter()
        .find(|id| model.faces.contains_key(id))
        .unwrap()
}

#[test]
fn all_booleans_accept_groups_with_overlapping_nested_components() {
    for (operation, expected) in [
        (SolidOperation::Union, 16.),
        (SolidOperation::OuterShell, 16.),
        (SolidOperation::Intersect, 4.),
        (SolidOperation::Trim, 4.),
        (SolidOperation::Split, 16.),
    ] {
        let (mut model, a, b) = pair();
        let container = model
            .make_object(&BTreeSet::from([a, b]), true, "Nested solids")
            .unwrap();
        let target = add_box(&mut model, DVec3::new(2., 0., 0.), DVec3::new(4., 2., 2.));
        assert!((model.solid_volume(container).unwrap() - 12.).abs() < 1e-6);
        let result = model.boolean_solids(container, target, operation).unwrap();
        assert!(
            (volume(&model, &result) - expected).abs() < 1e-6,
            "{operation:?}"
        );
        model.validate().unwrap();
    }
}

#[test]
fn intersect_clips_faces_against_groups_and_components_in_either_order() {
    for component in [false, true] {
        for face_first in [false, true] {
            for z in [0., 1., 2.] {
                let mut model = Model::default();
                let mut body = box_model(DVec3::ZERO, DVec3::splat(2.));
                let object = body
                    .make_object(&body.root_entities(), component, "Body")
                    .unwrap();
                let source = body.copy_entities(&BTreeSet::from([object]));
                let object = *model.paste_entities(&source, DVec3::ZERO).first().unwrap();
                let peer = *model
                    .paste_entities(&source, DVec3::X * 8.)
                    .first()
                    .unwrap();
                let peer_before = model.copy_entities(&BTreeSet::from([peer]));
                let face = add_sheet(&mut model, z);
                model.paint_face(face, [40, 120, 180]).unwrap();
                model
                    .validate_solid_operand(face, SolidOperation::Intersect)
                    .unwrap();
                let before = model.clone();
                let (a, b) = if face_first {
                    (face, object)
                } else {
                    (object, face)
                };
                let result = model
                    .boolean_solids(a, b, SolidOperation::Intersect)
                    .unwrap();
                assert_eq!(result.len(), 1);
                let peer_after = model.copy_entities(&BTreeSet::from([peer]));
                assert_eq!(peer_after.objects, peer_before.objects);
                assert_eq!(peer_after.vertices, peer_before.vertices);
                assert_eq!(peer_after.edges, peer_before.edges);
                assert_eq!(peer_after.faces, peer_before.faces);
                let contents = model.copy_entities(&result);
                assert_eq!(contents.faces.len(), 1);
                assert!(
                    (contents
                        .faces
                        .values()
                        .map(|f| contents.face_area(f))
                        .sum::<f64>()
                        - 4.)
                        .abs()
                        < 1e-6
                );
                assert!(contents.vertices.values().all(|v| v.position.z == z));
                assert!(contents.face_colors.values().all(|c| *c == [40, 120, 180]));
                model.validate().unwrap();
                let mut history = History::default();
                history.record("Intersect", before.clone(), &model);
                assert!(history.undo(&mut model));
                assert_eq!(model, before);
                assert!(history.redo(&mut model));
                model.validate().unwrap();
            }
        }
    }
}

#[test]
fn intersect_accepts_planar_groups_and_rejects_disjoint_or_protected_faces_atomically() {
    let mut model = Model::default();
    let face = add_sheet(&mut model, 1.);
    let sheet = model
        .make_object(&BTreeSet::from([face]), true, "Sheet")
        .unwrap();
    let copy = model.copy_entities(&BTreeSet::from([sheet]));
    let other = *model.paste_entities(&copy, DVec3::X * 2.).first().unwrap();
    let result = model
        .boolean_solids(sheet, other, SolidOperation::Intersect)
        .unwrap();
    let contents = model.copy_entities(&result);
    assert!(
        (contents
            .faces
            .values()
            .map(|f| contents.face_area(f))
            .sum::<f64>()
            - 8.)
            .abs()
            < 1e-6
    );
    model.validate().unwrap();
    for state in ["disjoint", "locked", "hidden"] {
        let mut model = Model::default();
        let object = add_box(&mut model, DVec3::ZERO, DVec3::splat(2.));
        let face = add_sheet(&mut model, if state == "disjoint" { 3. } else { 1. });
        match state {
            "locked" => {
                model.locked.insert(face);
            }
            "hidden" => {
                model.hidden.insert(face);
            }
            _ => {}
        }
        let before = model.clone();
        assert!(
            model
                .boolean_solids(object, face, SolidOperation::Intersect)
                .is_err()
        );
        assert_eq!(model, before);
    }
}

#[test]
fn surface_intersections_preserve_holes_and_follow_component_edit_contexts() {
    let mut model = Model::default();
    let face = add_sheet(&mut model, 1.);
    let points = [
        DVec3::new(0.5, 0.5, 1.),
        DVec3::new(1.5, 0.5, 1.),
        DVec3::new(1.5, 1.5, 1.),
        DVec3::new(0.5, 1.5, 1.),
    ];
    for i in 0..4 {
        model.add_edge(points[i], points[(i + 1) % 4]).unwrap();
    }
    let inner = *model.faces.keys().find(|id| **id != face).unwrap();
    model.erase(&BTreeSet::from([inner]));
    assert_eq!(model.faces[&face].holes.len(), 1);
    add_box(&mut model, DVec3::ZERO, DVec3::splat(2.));
    let container = model
        .make_object(&model.root_entities(), true, "Assembly")
        .unwrap();
    let copy = model.copy_entities(&BTreeSet::from([container]));
    let peer = *model.paste_entities(&copy, DVec3::X * 8.).first().unwrap();
    assert!(model.enter_object(container));
    let children = &model.objects[&container].entities;
    let face = *children
        .iter()
        .find(|id| model.faces.contains_key(id))
        .unwrap();
    let object = *children
        .iter()
        .find(|id| model.objects.contains_key(id))
        .unwrap();
    let result = model
        .boolean_solids(face, object, SolidOperation::Intersect)
        .unwrap();
    assert!(result.iter().all(|id| model.parent(*id) == Some(container)));
    model.edit_context = None;
    for instance in [container, peer] {
        let contents = model.copy_entities(&BTreeSet::from([instance]));
        assert_eq!(contents.faces.len(), 1);
        let face = contents.faces.values().next().unwrap();
        assert_eq!(face.holes.len(), 1);
        assert!((contents.face_area(face) - 3.).abs() < 1e-6);
    }
    assert!(!model.objects.contains_key(&object));
    model.validate().unwrap();
}

#[test]
fn qa_shrink_past_bore_is_atomic() {
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    m.drill(face, point, 0.01, None).unwrap();
    let edge = *m.objects[&board].entities.iter().find(|id| {
        m.edges.get(id).is_some_and(|e| (m.edge_length(e) - 0.3).abs() < 1e-7)
    }).unwrap();
    m.define_length(None, "Width", 0.3).unwrap();
    m.constrain(edge, crate::Constraint::Variable("Width".into())).unwrap();
    let before = m.clone();
    let result = m.define_length(Some("Width"), "Width", 0.09);
    eprintln!("SHRINK {result:?} validation={:?} volume={:?}", m.validate(), m.solid_volume(board));
    if result.is_ok() {
        let entry = &m.faces[&face];
        let plane = crate::faces::plane(&m, &entry.vertices).unwrap();
        let ring: Vec<_> = entry.vertices.iter().map(|v| plane.project(m.vertices[v].position)).collect();
        for id in entry.holes.iter().flatten() {
            assert!(crate::faces::in_polygon(plane.project(m.vertices[id].position), &ring, false));
        }
        assert!(m.solid_volume(board).is_ok());
    } else {
        assert_eq!(m, before);
    }
}

#[test]
fn resizing_stock_checks_the_bore_plane_and_keeps_safe_width_edits() {
    for depth in [None, Some(0.008)] {
        for (start, end) in [(0.3, 0.28), (0.3, 0.1), (0.02, 0.012)] {
            let mut m = Model::default();
            let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
            let point = DVec3::new(0.15, 0.1, 0.02);
            let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
            m.drill(face, point, 0.01, depth).unwrap();
            let edge = *m.objects[&board].entities.iter().find(|id| {
                m.edges.get(id).is_some_and(|e| (m.edge_length(e) - start).abs() < 1e-7)
            }).unwrap();
            m.define_length(None, "Panel", start).unwrap();
            m.constrain(edge, crate::Constraint::Variable("Panel".into())).unwrap();
            let original = m.clone();
            let result = m.define_length(Some("Panel"), "Panel", end);
            eprintln!("STOCK {depth:?} {start} -> {end} {result:?}");
            if result.is_ok() {
                assert_ne!(end, 0.1);
                assert_eq!(m.drills().len(), 1);
                assert!((m.edge_length(&m.edges[&edge]) - end).abs() < 1e-7);
            } else {
                assert_ne!(end, 0.28);
                assert!(m == original);
            }
            m.validate().unwrap();
            assert!(m.solid_volume(board).unwrap() > 0.);
        }
    }
}

#[test]
fn drill_is_local_to_group_and_rejects_invalid_cuts_atomically() {
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let back = add_box(&mut m, DVec3::new(0., 0., -0.02), DVec3::new(0.3, 0.2, 0.));
    let behind = m.object_contents(back).unwrap();
    let center = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, center, false)).unwrap().id;
    let before = m.clone();
    for (d, depth) in [(0.2, None), (0.008, Some(0.03)), (0., None)] {
        assert!(m.drill(face, center, d, depth).is_err());
        assert_eq!(m, before);
    }
    m.drill(face, center, 0.008, None).unwrap();
    assert!(!m.face_contains(&m.faces[&face], center, false));
    assert_eq!(m.edit_context, None);
    assert!(m.drill(face, center + DVec3::X * 0.006, 0.008, None).is_err());
    m.drill(face, center + DVec3::X * 0.05, 0.008, Some(0.01)).unwrap();
    let removed = 0.03 * std::f64::consts::PI * 0.004_f64.powi(2);
    assert!((0.0012 - m.solid_volume(board).unwrap() - removed).abs() < removed * 0.01);
    assert_eq!(m.object_contents(back).unwrap().faces, behind.faces);
}

#[test]
fn drill_follows_rotated_face_normal_and_stops_on_sloping_exit() {
    let mut model = box_model(DVec3::ZERO, DVec3::new(0.2, 0.1, 0.03));
    let center = DVec3::new(0.1, 0.05, 0.03);
    let top = model.faces.values().find(|f| model.face_contains(f, center, false)).unwrap().id;
    let bottom = model.faces.values().find(|f| model.face_contains(f, center - DVec3::Z * 0.03, false)).unwrap().id;
    for vertex in model.vertices.values_mut().filter(|v| v.position.z < 0.001) {
        vertex.position.z += vertex.position.x * 0.05;
    }
    model.rotate_selection(&model.root_entities(), center, DVec3::Y, 37.).unwrap();
    let normal = crate::faces::plane(&model, &model.faces[&top].vertices).unwrap().normal;
    model.drill(top, center, 0.003, None).unwrap();
    let entry = &model.faces[&top].holes[0];
    let exit = &model.faces[&bottom].holes[0];
    for (a, b) in entry.iter().zip(exit) {
        let delta = model.vertices[a].position - model.vertices[b].position;
        assert!(delta.cross(normal).length() < 1e-8);
        assert!((delta.length() - 0.025).abs() < 0.0001);
    }
}

#[test]
fn drill_edit_and_clean_heal_only_the_selected_hole() {
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let a = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, a, false)).unwrap().id;
    m.drill(face, a, 0.008, None).unwrap();
    let before = m.clone();
    m.drill(face, a + DVec3::X * 0.04, 0.01, None).unwrap();
    let mut m: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    let id = *m.drills().keys().last().unwrap();
    let old = m.clone();
    let mut settings = crate::drill::DrillSettings { diameter: 0.012, depth: Some(0.03) };
    assert!(m.change_drill(id, Some(settings)).is_err());
    assert_eq!(m, old);
    settings.depth = Some(0.006);
    let new = m.change_drill(id, Some(settings)).unwrap().unwrap();
    assert_eq!(m.drills().len(), 2);
    assert!((m.drills()[&new].settings.depth.unwrap() - 0.006).abs() < 1e-9);
    m.locked.insert(board);
    assert!(m.change_drill(new, None).is_err());
    m.locked.remove(&board);
    m.change_drill(new, None).unwrap();
    assert_eq!(m.faces, before.faces);
    assert_eq!(m.edges, before.edges);
    assert_eq!(m.vertices, before.vertices);
    assert_eq!(m.hidden, before.hidden);
}

#[test]
fn qa_scaled_grid_noop_layout_preserves_centers() {
    use crate::drill::{DrillEdit, DrillSettings};
    use crate::drill_grid::{Align, Grid};
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    let mut grid = Grid { dynamic: true, ..Default::default() };
    grid.columns.align = Align::Pointer;
    grid.rows.align = Align::Pointer;
    let settings = DrillSettings { diameter: 0.006, depth: None };
    let key = m.drill_grid(face, point, grid, settings).unwrap();
    let selected = BTreeSet::from([board]);
    let plan = crate::modeling::ScalePreview::new(&m, &selected).unwrap();
    let mut preview = m.clone();
    plan.update(&mut preview, DVec3::ZERO, 1.5, None).unwrap();
    plan.update(&mut preview, DVec3::ZERO, 2., None).unwrap();
    let original = m.clone();
    assert!(m.scale_selection(&selected, DVec3::ZERO, 0.001).is_err());
    assert_eq!(m, original);
    assert!(plan.gpu_factors(DVec3::ZERO, 0.001, None).is_none());
    m.scale_selection(&selected, DVec3::ZERO, 2.).unwrap();
    assert_eq!(preview.drill_patterns, m.drill_patterns);
    let mut history = History::default();
    history.record("Scale", original.clone(), &m);
    assert!(history.undo(&mut m));
    assert_eq!(m, original);
    assert!(history.redo(&mut m));
    let before = m.drills();
    assert_eq!(before.len(), 4);
    let current = m.drill_patterns[&key].grid;
    m.edit_drill(key, DrillEdit::Layout(current, before[&key].settings)).unwrap();
    let after = m.drills();
    for hole in before.values() {
        assert!(after.values().any(|h| h.center.distance(hole.center) < 1e-7), "missing {:?}", hole.center);
    }
}

#[test]
fn plane_scaled_grid_keeps_in_plane_offsets_on_relayout() {
    use crate::drill::{DrillEdit, DrillSettings};
    use crate::drill_grid::{Align, Grid};
    use crate::inference::{Axis, AxisConstraint};
    let mut model = Model::default();
    let board = add_box(&mut model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = model.faces.values().find(|f| model.face_contains(f, point, false)).unwrap().id;
    let mut grid = Grid { dynamic: true, ..Default::default() };
    grid.columns.align = Align::Pointer;
    grid.rows.align = Align::Pointer;
    let settings = DrillSettings { diameter: 0.006, depth: None };
    let key = model.drill_grid(face, point, grid, settings).unwrap();
    let selected = BTreeSet::from([board]);
    let plan = crate::modeling::ScalePreview::new(&model, &selected).unwrap();
    let mut preview = model.clone();
    for (lock, pitch) in [
        (AxisConstraint::Plane(Axis::Z), 0.064),
        (AxisConstraint::Axis(Axis::Z), 0.032),
    ] {
        let mut m = model.clone();
        plan.update(&mut preview, DVec3::ZERO, 2., Some(lock)).unwrap();
        m.scale_selection_constrained(&selected, DVec3::ZERO, 2., Some(lock)).unwrap();
        assert_eq!(preview.drill_patterns, m.drill_patterns);
        let before = m.drills();
        let current = m.drill_patterns[&key].grid;
        assert!((current.columns.pitch - pitch).abs() < 1e-9, "grid pitch after {lock:?}");
        m.edit_drill(key, DrillEdit::Layout(current, before[&key].settings)).unwrap();
        let after = m.drills();
        assert_eq!(after.len(), 4);
        for hole in before.values() {
            assert!(after.values().any(|h| h.center.distance(hole.center) < 1e-7));
        }
    }
    model.rotate_selection(&selected, DVec3::ZERO, DVec3::X, 37.).unwrap();
    let basis = glam::DMat3::from_rotation_x(37_f64.to_radians());
    model.scale_selection_in_basis(&selected, DVec3::ZERO, basis, DVec3::new(2., 2., 0.75)).unwrap();
    assert!((model.drill_patterns[&key].grid.columns.pitch - 0.064).abs() < 1e-9);
}

#[test]
fn drill_pattern_history_geometry_and_conversion() {
    use crate::drill::{DrillEdit, DrillSettings};
    use crate::drill_grid::{Align, Axis, Grid};
    let mut doc = crate::Document::default();
    let m = &mut doc.model;
    let board = add_box(m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.13, 0.09, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    m.drill(face, DVec3::new(0.025, 0.025, 0.02), 0.008, None).unwrap();
    let stock = m.clone();
    m.drill(face, point, 0.008, None).unwrap();
    let single = m.clone();
    let id = *m.drills().keys().last().unwrap();
    let mut grid = Grid { dynamic: true, axis: Axis::X, ..Default::default() };
    grid.rows.align = Align::Pointer;
    grid.columns.align = Align::Pointer;
    let mut settings = DrillSettings { diameter: 0.008, depth: None };
    let leader = m.edit_drill(id, DrillEdit::Layout(grid, settings)).unwrap().unwrap();
    doc.history.record("Pattern", single.clone(), m);
    let mut loaded = crate::Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    let m = &mut loaded.model;
    assert_eq!(m, &doc.model);
    assert!(loaded.history.undo(m));
    assert_eq!(m, &single);
    assert!(loaded.history.redo(m));
    let member = m.drill_patterns[&leader].members[3];
    assert_eq!(m.drill_leader(member), leader);
    grid.columns.count = 3;
    grid.columns.pitch = 0.04;
    grid.angle = 30.;
    settings.depth = Some(0.007);
    settings.diameter = 0.01;
    let new = m.edit_drill(member, DrillEdit::Layout(grid, settings)).unwrap().unwrap();
    assert_eq!(m.drills().len(), 7);
    assert_eq!(m.drill_patterns[&new].grid, grid);
    assert!(m.solid_volume(board).unwrap() < stock.solid_volume(board).unwrap());
    let edited = m.clone();
    let mut bad = grid;
    bad.columns.pitch = 0.001;
    assert!(m.edit_drill(new, DrillEdit::Layout(bad, settings)).is_err());
    assert_eq!(m, &edited);
    m.edit_drill(new, DrillEdit::Unlink).unwrap();
    assert!(m.drill_patterns.is_empty());
    assert_eq!(m.faces, edited.faces);
    m.change_drill(new, None).unwrap();
    assert_eq!(m.drills().len(), 6);
    let mut restored = edited;
    restored.change_drill(new, None).unwrap();
    assert_eq!(restored.faces, stock.faces);
    assert_eq!(restored.edges, stock.edges);
    assert!(restored.drill_patterns.is_empty());
}

#[test]
fn full_size_drill_grids_are_editable_solids() {
    use crate::drill::DrillSettings;
    use crate::drill_grid::{Grid, MAX_COUNT};
    let mut stock = Model::default();
    let board = add_box(&mut stock, DVec3::ZERO, DVec3::new(0.5, 0.5, 0.02));
    let point = DVec3::new(0.25, 0.25, 0.02);
    let face = stock.faces.values().find(|f| stock.face_contains(f, point, false)).unwrap().id;
    let mut grid = Grid { dynamic: true, ..Default::default() };
    for (n, depth) in [(8, None), (MAX_COUNT, Some(0.01)), (MAX_COUNT, None)] {
        let mut m = stock.clone();
        grid.rows.count = n;
        grid.columns.count = n;
        let begin = std::time::Instant::now();
        let key = m.drill_grid(face, point, grid, DrillSettings { diameter: 0.006, depth }).unwrap();
        eprintln!("LARGE {n} {depth:?} {:?}", begin.elapsed());
        assert_eq!(m.drills().len(), n*n);
        let bore_area = 16. * 0.003_f64.powi(2) * (std::f64::consts::TAU / 32.).sin();
        let expected = 0.005 - bore_area * depth.unwrap_or(0.02) * (n*n) as f64;
        assert!((m.solid_volume(board).unwrap() - expected).abs() < 1e-9);
        let mut doc = crate::Document { model: m, ..Default::default() };
        doc = crate::Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        let member = doc.model.drill_patterns[&key].members[n*n-1];
        doc.model.change_drill(member, None).unwrap();
        assert_eq!(doc.model.faces, stock.faces);
        assert_eq!(doc.model.edges, stock.edges);
    }
}

#[test]
fn drill_legacy_grid_requires_explicit_complete_match() {
    use crate::drill::DrillEdit;
    use crate::drill_grid::Grid;
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    let mut grid = Grid { dynamic: true, ..Default::default() };
    let plane = crate::faces::plane(&m, &m.faces[&face].vertices).unwrap();
    let centers: Vec<_> = grid.layout(&m, face, plane, point).centers().collect();
    m.drill_pattern(face, &centers, 0.008, None).unwrap();
    let id = *m.drills().keys().last().unwrap();
    let old = m.clone();
    grid.rows.count = 3;
    assert!(m.edit_drill(id, DrillEdit::Link(grid)).is_err());
    assert_eq!(m, old);
    grid.rows.count = 2;
    let key = m.edit_drill(id, DrillEdit::Link(grid)).unwrap().unwrap();
    assert_eq!(m.faces, old.faces);
    assert_eq!(m.drill_leader(id), key);
    let copy = m.copy_entities(&std::collections::BTreeSet::from([board]));
    m.paste_entities(&copy, DVec3::X);
    assert_eq!(m.drill_patterns.len(), 2);
    m.change_drill(id, None).unwrap();
    assert_eq!(m.drills().len(), 4);
    assert_eq!(m.drill_patterns.len(), 1);
}

#[test]
fn qa_grid_axis_scale_keeps_pattern_operations_reachable() {
    use crate::drill::{DrillEdit, DrillSettings};
    use crate::drill_grid::Grid;
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    let grid = Grid { dynamic: true, ..Default::default() };
    let settings = DrillSettings { diameter: 0.006, depth: None };
    let key = m.drill_grid(face, point, grid, settings).unwrap();
    let original = m.clone();
    for factors in [DVec3::new(1.,1.,2.), DVec3::new(1.5,1.,1.)] {
        let mut scaled = original.clone();
        let result = scaled.scale_selection_in_basis(&[board].into(), DVec3::ZERO, glam::DMat3::IDENTITY, factors);
        if result.is_err() {
            assert!(scaled == original);
            assert_ne!(factors, DVec3::new(1.,1.,2.));
            continue;
        }
        scaled.validate().unwrap();
        let persisted = serde_json::from_str::<Model>(&serde_json::to_string(&scaled).unwrap()).unwrap();
        assert!(persisted == scaled);
        let count = scaled.drills().len();
        let edit = scaled.edit_drill(key, DrillEdit::Remove);
        eprintln!("AXES {factors:?} recognized={count} patterns={} removal={edit:?}",persisted.drill_patterns.len());
        assert!(count == 4 && edit.is_ok(), "grid survives as unusable metadata");
    }
}

#[test]
fn constrained_grid_scale_matches_preview_and_accepts_the_local_bore_axis() {
    use crate::drill::DrillSettings;
    use crate::drill_grid::Grid;
    use crate::inference::{Axis, AxisConstraint};
    use crate::modeling::ScalePreview;
    let mut model = Model::default();
    let board = add_box(&mut model, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = model.faces.values().find(|f| model.face_contains(f, point, false)).unwrap().id;
    let grid = Grid { dynamic: true, ..Default::default() };
    let settings = DrillSettings { diameter: 0.006, depth: Some(0.008) };
    model.drill_grid(face, point, grid, settings).unwrap();
    let selected = [board].into();
    let plan = ScalePreview::new(&model, &selected).unwrap();
    for (lock, allowed) in [
        (AxisConstraint::Axis(Axis::X), false),
        (AxisConstraint::Axis(Axis::Z), true),
        (AxisConstraint::Plane(Axis::Z), true),
        (AxisConstraint::Plane(Axis::Y), false),
    ] {
        let mut preview = model.clone();
        let mut committed = model.clone();
        assert_eq!(plan.update(&mut preview, DVec3::ZERO, 1.5, Some(lock)).is_ok(), allowed);
        if !allowed {
            assert!(plan.gpu_factors(DVec3::ZERO, 1.5, Some(lock)).is_none());
        }
        let result = committed.scale_selection_constrained(&selected, DVec3::ZERO, 1.5, Some(lock));
        assert_eq!(result.is_ok(), allowed);
        if allowed {
            assert_eq!(committed.drills().len(), 4);
            assert_eq!(preview.vertices, committed.vertices);
        } else {
            assert!(committed == model);
        }
    }
    model.rotate_selection(&selected, DVec3::ZERO, DVec3::X, 37.).unwrap();
    let basis = glam::DMat3::from_rotation_x(37_f64.to_radians());
    model.scale_selection_in_basis(&selected, DVec3::ZERO, basis, DVec3::new(1., 1., 1.5)).unwrap();
    assert_eq!(model.drills().len(), 4);
    let saved = model.clone();
    assert!(model.scale_selection_in_basis(&selected, DVec3::ZERO, basis, DVec3::new(1., 1.5, 1.)).is_err());
    assert!(model == saved);
}

#[test]
fn qa_peer_driver_survives_drill() {
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    let piece = m.objects.get_mut(&board).unwrap();
    piece.kind = crate::ObjectKind::Component { definition: uuid::Uuid::new_v4() };
    piece.definition_entities = piece.entities.iter().map(|&id| (id,id)).collect();
    let copy = m.copy_entities(&BTreeSet::from([board]));
    let peer = *m.paste_entities(&copy,DVec3::X).first().unwrap();
    let edge = *m.objects[&peer].entities.iter().find(|id| {
        m.edges.get(id).is_some_and(|e| (m.edge_length(e) - 0.3).abs() < 1e-7)
    }).unwrap();
    m.define_length(None,"Span",0.3).unwrap();
    m.constrain(edge,crate::Constraint::Variable("Span".into())).unwrap();
    m.drill(face,point,0.008,None).unwrap();
    m.validate().unwrap();
    assert_eq!(m.drills().len(),2);
    assert_eq!(m.constraints.len(),1,"peer lost length constraint");
    m.define_length(Some("Span"),"Span",0.35).unwrap();
    let edge = *m.constraints.keys().next().unwrap();
    assert_eq!(m.parent(edge),Some(peer));
    assert!((m.edge_length(&m.edges[&edge])-0.35).abs()<1e-7);
}

#[test]
fn drilling_an_instance_preserves_both_ends_of_a_rigid_peer_chain() {
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    let piece = m.objects.get_mut(&board).unwrap();
    piece.kind = crate::ObjectKind::Component { definition: uuid::Uuid::new_v4() };
    piece.definition_entities = piece.entities.iter().map(|&id| (id, id)).collect();
    let copy = m.copy_entities(&[board].into());
    let left = *m.paste_entities(&copy, DVec3::Y).first().unwrap();
    let right = *m.paste_entities(&copy, DVec3::Y * 2.).first().unwrap();
    let edge = |m: &Model, id| {
        *m.objects[&id].entities.iter().find(|e| {
            m.edges.get(e).is_some_and(|e| (m.edge_length(e) - 0.3).abs() < 1e-7)
        }).unwrap()
    };
    m.relate_edges(edge(&m, left), edge(&m, board), crate::RelationKind::Rigid).unwrap();
    m.relate_edges(edge(&m, right), edge(&m, left), crate::RelationKind::Rigid).unwrap();
    let check = |m: &Model| {
        m.validate().unwrap();
        assert_eq!(m.relations.len(), 2);
        for (source, reference) in [(left, board), (right, left)] {
            assert!(m.relations.iter().any(|(&key, link)| {
                m.parent(key) == Some(source) && m.parent(link.reference) == Some(reference)
            }));
        }
    };
    m.drill(face, point, 0.008, None).unwrap();
    check(&m);
    assert_eq!(m.drills().len(), 3);
    let mut m: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    m.move_selection(&[board].into(), DVec3::Z).unwrap();
    check(&m);
    assert!(m.drills().values().all(|hole| (hole.center.z - 1.02).abs() < 1e-7));
    let id = *m.drills().keys().find(|&&id| m.parent(id) == Some(right)).unwrap();
    m.change_drill(id, None).unwrap();
    assert!(m.drills().is_empty());
    check(&m);
}

#[test]
fn drill_grid_component_peers_keep_separate_member_ids() {
    use crate::drill::DrillSettings;
    use crate::drill_grid::Grid;
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
    let point = DVec3::new(0.15, 0.1, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    let piece = m.objects.get_mut(&board).unwrap();
    piece.kind = crate::ObjectKind::Component { definition: uuid::Uuid::new_v4() };
    piece.definition_entities = piece.entities.iter().map(|&id| (id, id)).collect();
    let copy = m.copy_entities(&BTreeSet::from([board]));
    m.paste_entities(&copy, DVec3::X);
    let grid = Grid { dynamic: true, ..Default::default() };
    let mut settings = DrillSettings { diameter: 0.006, depth: None };
    let leader = m.drill_grid(face, point, grid, settings).unwrap();
    assert_eq!(m.drill_patterns.len(), 2);
    let peer = *m.drill_patterns.keys().find(|&&key| key != leader).unwrap();
    assert_ne!(m.parent(peer), m.parent(leader));
    settings.depth = Some(0.005);
    let resized = m.change_drill(peer, Some(settings)).unwrap().unwrap();
    assert_eq!(m.drill_patterns.len(), 2);
    assert_eq!(m.drills().len(), 8);
    assert!(m.drills().values().all(|h| h.settings.depth.is_some()));
    m.change_drill(resized, None).unwrap();
    assert!(m.drill_patterns.is_empty());
    assert!(m.drills().is_empty());
}

#[test]
fn drill_grid_new_walls_avoid_global_face_scans() {
    use crate::drill::DrillSettings;
    use crate::drill_grid::Grid;
    let mut m = Model::default();
    let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.5, 0.5, 0.02));
    let point = DVec3::new(0.25, 0.25, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    let mut grid = Grid { dynamic: true, ..Default::default() };
    grid.rows.count = 3;
    grid.columns.count = 3;
    for depth in [Some(0.008), None] {
        let mut copy = m.clone();
        crate::faces::RING_CALLS.set(0);
        let key = copy.drill_grid(face, point, grid, DrillSettings { diameter: 0.006, depth }).unwrap();
        let calls = crate::faces::RING_CALLS.get();
        assert_eq!(copy.drill_patterns[&key].members.len(), 9);
        assert_eq!(copy.drills().len(), 9);
        assert_eq!(copy.edges.len(), m.edges.len() + 9 * 96);
        assert_eq!(copy.hidden.len(), m.hidden.len() + 9 * 32);
        assert!(copy.solid_volume(board).unwrap() < m.solid_volume(board).unwrap());
        assert!(calls < 16 * copy.faces.len(), "{calls} ring canonicalizations for {} faces", copy.faces.len());
        copy.change_drill(key, None).unwrap();
        assert_eq!(copy.faces, m.faces);
        assert_eq!(copy.edges, m.edges);
    }
}

#[test]
#[ignore = "Manual grid construction timing"]
fn drill_grid_construction_timing() {
    use crate::drill::DrillSettings;
    use crate::drill_grid::Grid;
    let mut m = Model::default();
    add_box(&mut m, DVec3::ZERO, DVec3::new(0.5, 0.5, 0.02));
    let point = DVec3::new(0.25, 0.25, 0.02);
    let face = m.faces.values().find(|f| m.face_contains(f, point, false)).unwrap().id;
    for n in [1, 2, 4, 6] {
        let mut grid = Grid { dynamic: true, ..Default::default() };
        grid.rows.count = n;
        grid.columns.count = n;
        for rep in 0..3 {
            let mut copy = m.clone();
            crate::faces::RING_CALLS.set(0);
            let start = std::time::Instant::now();
            copy.drill_grid(face, point, grid, DrillSettings { diameter: 0.006, depth: None }).unwrap();
            let ms = start.elapsed().as_secs_f64() * 1000.;
            let calls = crate::faces::RING_CALLS.get();
            assert_eq!(copy.drills().len(), n * n);
            let json = serde_json::to_vec(&copy).unwrap();
            let mut digest = 0u64;
            for b in json { digest = digest.wrapping_mul(31).wrapping_add(b as u64); }
            eprintln!("GRID {n} {rep} {ms:.3} {calls} {digest}");
        }
    }
}

#[test]
fn resize_grid_preserves_rim_ids_for_through_and_blind_drills() {
    use crate::drill::DrillSettings;
    use crate::drill_grid::Grid;
    for depth in [Some(0.008), None] {
        let mut m = Model::default();
        let board = add_box(&mut m, DVec3::ZERO, DVec3::new(0.3, 0.2, 0.02));
        let point = DVec3::new(0.15, 0.1, 0.02);
        let face = m
            .faces
            .values()
            .find(|f| m.face_contains(f, point, false))
            .unwrap()
            .id;
        let grid = Grid {
            dynamic: true,
            ..Default::default()
        };
        let settings = DrillSettings {
            diameter: 0.006,
            depth,
        };
        let key = m.drill_grid(face, point, grid, settings).unwrap();
        m.rotate_selection(&[board].into(), DVec3::ZERO, DVec3::new(3., 1., 2.), 37.)
            .unwrap();
        let before = m.drills();
        let last = m.drill_patterns[&key].members[3];
        let edited = DrillSettings {
            diameter: 0.009,
            depth: depth.map(|_| 0.01),
        };
        let new = m.change_drill(last, Some(edited)).unwrap().unwrap();
        let after = m.drills();
        assert_eq!(after.len(), 4);
        for (a, b) in before.values().zip(after.values()) {
            assert_eq!(a.top, b.top);
            assert_eq!(a.bottom, b.bottom);
            assert!(a.center.distance(b.center) < 1e-7);
            assert!((b.settings.diameter - edited.diameter).abs() < 1e-7);
        }
        m.change_drill(new, None).unwrap();
        assert!(m.drills().is_empty());
        m.validate().unwrap();
    }
}

#[test]
fn resize_grid_preserves_an_oblique_exit_after_rotation() {
    let mut m = box_model(DVec3::ZERO, DVec3::new(0.2, 0.1, 0.03));
    let center = DVec3::new(0.1, 0.05, 0.03);
    let face = m
        .faces
        .values()
        .find(|f| m.face_contains(f, center, false))
        .unwrap()
        .id;
    for v in m.vertices.values_mut().filter(|v| v.position.z < 0.001) {
        v.position.z += v.position.x * 0.05;
    }
    let stock = m.solid_volume(face).unwrap();
    m.drill(face, center, 0.006, None).unwrap();
    let (id, hole) = m.drills().into_iter().next().unwrap();
    let exit = hole.exit.unwrap();
    m.rotate_selection(&m.root_entities(), center, DVec3::new(2., -4., 3.), 39.)
        .unwrap();
    let p = crate::faces::plane(&m, &m.faces[&exit].vertices).unwrap();
    for diameter in [0.01, 0.004, 0.006] {
        let edit = crate::drill::DrillSettings {
            diameter,
            depth: None,
        };
        assert_eq!(m.change_drill(id, Some(edit)).unwrap(), Some(id));
        let actual = m.drills()[&id].clone();
        assert_eq!(actual.bottom, hole.bottom);
        assert_eq!(actual.edges, hole.edges);
        for vertex in &actual.bottom {
            let v = m.vertices[vertex].position;
            assert!((v - p.origin).dot(p.normal).abs() < 1e-8);
        }
        // Area of a regular 32-gon times the thickness at its center.
        let area = 16. * (std::f64::consts::TAU / 32.).sin() * (diameter / 2.).powi(2);
        let removed = stock - m.solid_volume(face).unwrap();
        assert!((removed - area * 0.025).abs() < 1e-10);
    }
}

#[test]
fn flip_object_axes_preserves_rotated_component_frames_and_mirrors_each_center_atomically() {
    use crate::modeling::FlipDirection;
    let mut model = box_model(DVec3::ZERO, DVec3::new(4., 2., 1.));
    let original = model
        .make_object(&model.root_entities(), true, "Panel")
        .unwrap();
    let copy = model.copy_entities(&BTreeSet::from([original]));
    let peer = *model.paste_entities(&copy, DVec3::X * 8.).first().unwrap();
    model
        .rotate_selection(&BTreeSet::from([peer]), DVec3::X * 8., DVec3::Z, 37.)
        .unwrap();
    let selected = BTreeSet::from([original, peer]);
    let direction = FlipDirection::Object(Axis::X);
    let before = model.clone();
    let targets = model.flip_targets(&selected, direction).unwrap();
    assert_eq!(targets.len(), 2);
    model.flip_in_direction(&selected, direction).unwrap();
    for target in targets {
        let id = *target.entities.first().unwrap();
        let frame = before.objects[&id].transform.unwrap_or_default();
        let normal = frame.basis.x_axis;
        let center = before.selection_center(&target.entities).unwrap();
        for corner in target.corners(0.) {
            assert!((corner - center).dot(normal).abs() < 1e-9);
        }
        for vertex in before.selection_vertices(&target.entities) {
            let p = before.vertices[&vertex].position;
            let expected = p - 2. * normal * normal.dot(p - center);
            assert!(model.vertices[&vertex].position.abs_diff_eq(expected, 1e-9));
            assert!(target.mirror(p).abs_diff_eq(expected, 1e-9));
        }
        let result = model.objects[&id].transform.unwrap();
        assert!(result.basis.abs_diff_eq(frame.basis, 1e-9));
        assert_eq!(result.axes, DVec3::new(-1., 1., 1.));
        assert_eq!(model.objects[&id].kind, before.objects[&id].kind);
    }
    model.validate().unwrap();
    model.flip_in_direction(&selected, direction).unwrap();
    for vertex in before.selection_vertices(&selected) {
        assert!(
            model.vertices[&vertex]
                .position
                .abs_diff_eq(before.vertices[&vertex].position, 1e-9)
        );
    }
    model.locked.insert(peer);
    let locked = model.clone();
    assert!(model.flip_in_direction(&selected, direction).is_err());
    assert_eq!(model, locked);
}

#[test]
fn flip_object_axes_uses_local_bounds_for_an_asymmetric_nested_selection() {
    let mut model = Model::default();
    let edge = model.add_edge(DVec3::ZERO, DVec3::X * 4.).unwrap();
    let leg = model.add_edge(DVec3::ZERO, DVec3::Y * 2.).unwrap();
    let part = model
        .make_object(&BTreeSet::from([edge, leg]), false, "Bracket")
        .unwrap();
    let group = model
        .make_object(&BTreeSet::from([part]), false, "Frame")
        .unwrap();
    let child = *model.objects[&group].entities.first().unwrap();
    let selected = BTreeSet::from([child]);
    model
        .rotate_selection(&BTreeSet::from([group]), DVec3::ZERO, DVec3::Z, 45.)
        .unwrap();
    assert!(model.enter_object(group));
    let before = model.clone();
    let rotation = glam::DMat3::from_rotation_z(45_f64.to_radians());
    let center = rotation * DVec3::new(2., 1., 0.);
    assert!(center.distance(before.selection_center(&selected).unwrap()) > 0.1);
    let direction = crate::modeling::FlipDirection::Object(Axis::X);
    let preview = model.flip_targets(&selected, direction).unwrap();
    assert!(preview[0].center.abs_diff_eq(center, 1e-9));
    model.flip_in_direction(&selected, direction).unwrap();
    for id in before.selection_vertices(&selected) {
        let point = before.vertices[&id].position;
        let mut local = rotation.transpose() * point;
        local.x = 4. - local.x;
        assert!(
            model.vertices[&id]
                .position
                .abs_diff_eq(rotation * local, 1e-9)
        );
        assert!(preview[0].mirror(point).abs_diff_eq(rotation * local, 1e-9));
    }
    assert_eq!(model.edit_context, Some(group));
}

#[test]
fn flip_world_axes_rejects_a_changed_span_and_keeps_fixed_geometry() {
    use crate::{Constraint, modeling::FlipDirection};
    let mut model = Model::default();
    let stationary = model.add_edge(DVec3::X, DVec3::X + DVec3::Y).unwrap();
    let moving = model
        .add_edge(DVec3::X * 3., DVec3::X * 3. + DVec3::Y)
        .unwrap();
    let limits = [model.edges[&stationary].a, model.edges[&moving].a];
    let selected = BTreeSet::from([moving]);
    model.define_length(None, "Span", 2.).unwrap();
    model
        .constrain(
            stationary,
            Constraint::Overall {
                axis: 0,
                variable: "Span".into(),
                frame: glam::DMat3::IDENTITY,
                limits,
                minimum: 0.1,
                moves: vec![(DVec3::X, vec![limits[1]])],
            },
        )
        .unwrap();
    let direction = FlipDirection::Model(Axis::X);
    let before = model.clone();
    assert!(model.flip_in_direction(&selected, direction).is_err());
    assert_eq!(model, before);

    let both = BTreeSet::from([stationary, moving]);
    model.flip_in_direction(&both, direction).unwrap();
    assert_eq!(model.vertices[&limits[0]].position, -DVec3::X);
    assert_eq!(model.vertices[&limits[1]].position, -3. * DVec3::X);
    model
        .constrain(moving, model.fixed_constraint(moving).unwrap())
        .unwrap();
    let fixed = model.clone();
    assert!(model.flip_in_direction(&both, direction).is_err());
    assert_eq!(model, fixed);
}
