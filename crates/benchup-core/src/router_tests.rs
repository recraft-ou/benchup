use super::*;
use crate::Document;
use std::collections::BTreeSet;

#[test]
fn roundovers_preserve_fitted_insert_pockets_in_a_long_rail() {
    use crate::{
        connections::{Connection, ConnectionOperation},
        joinery::{EvaluationCache, JointKind, JointSettings},
    };

    let mut model = Model::default();
    let mut make_board = |name, origin: DVec3, size: DVec3, grain| {
        let mut drawing = Model::default();
        drawing
            .draw_polyline(
                &[
                    origin,
                    origin + DVec3::X * size.x,
                    origin + DVec3::new(size.x, size.y, 0.),
                    origin + DVec3::Y * size.y,
                    origin,
                ],
                false,
            )
            .unwrap();
        let face = *drawing.faces.keys().next().unwrap();
        drawing.push_pull_along(face, DVec3::Z * size.z).unwrap();
        let roots = model.paste_entities(&drawing, DVec3::ZERO);
        let board = model.make_object(&roots, false, name).unwrap();
        model.set_grain_direction(board, Some(grain)).unwrap();
        board
    };
    let stile = make_board(
        "Stile",
        DVec3::new(-0.45, -0.0095, 0.),
        DVec3::new(0.043, 0.019, 0.7575),
        DVec3::Z,
    );
    let rail = make_board(
        "Rail",
        DVec3::new(-0.45, -0.0095, 0.757),
        DVec3::new(0.9, 0.019, 0.043),
        DVec3::X,
    );
    let joint_id = model
        .add_connection(Connection {
            members: [stile, rail],
            entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings {
                kind: JointKind::Domino,
                depth_axis: 2,
                width_axis: 0,
                pocket_width: 0.02,
                pocket_thickness: 0.006,
                pocket_depth: 0.02,
                ..Default::default()
            }),
        })
        .unwrap();
    let assembly = model
        .make_object(&BTreeSet::from([stile, rail]), false, "Frame")
        .unwrap();
    let rail = model.connections[&joint_id].members[1];
    let rail_edges: Vec<_> = model.objects[&rail]
        .entities
        .iter()
        .filter_map(|id| model.edges.get(id))
        .filter(|edge| model.edge_length(edge) > 0.8)
        .map(|edge| edge.id)
        .collect();
    assert_eq!(rail_edges.len(), 4);
    let rail_volume = |model: &Model| {
        model
            .copy_entities(&BTreeSet::from([rail]))
            .solid_volume(rail)
            .unwrap()
    };

    for (kind, width, depth, angle) in [
        (JointKind::Domino, 0.020, 0.020, 0.),
        (JointKind::Domino, 0.020, 0.020, -30.),
        (JointKind::Domino, 0.020, 0.020, -31.),
        (JointKind::Biscuit, 0.038, 0.010, 0.),
        (JointKind::Biscuit, 0.038, 0.010, -31.),
    ] {
        let mut model = model.clone();
        let ConnectionOperation::Joinery(settings) =
            &mut model.connections.get_mut(&joint_id).unwrap().operation
        else {
            unreachable!()
        };
        settings.kind = kind;
        settings.pocket_width = width;
        settings.pocket_depth = depth;
        let mut pocket_point = DVec3::new(-0.4285, 0., 0.765);
        if angle != 0. {
            let selection = BTreeSet::from([assembly]);
            let translation = DVec3::new(0., -0.1905, -0.00475);
            model
                .rotate_selection(&selection, DVec3::ZERO, DVec3::X, angle)
                .unwrap();
            model.move_selection(&selection, translation).unwrap();
            pocket_point =
                glam::DMat3::from_rotation_x(angle.to_radians()) * pocket_point + translation;
        }
        let contains_pocket_point = |model: &Model| {
            let contents = model.object_contents(rail).unwrap();
            let frame = Frame::new(&[&contents]).unwrap();
            let surfaces = solids::import(&contents, frame).unwrap();
            solids::inside(frame.local(pocket_point), &surfaces)
        };
        assert!(contains_pocket_point(&model));
        let joint = model.evaluate_joinery();
        assert!(
            joint.errors.is_empty(),
            "{kind:?}, {angle}°: {:?}",
            joint.errors
        );
        assert!(!contains_pocket_point(&joint.model));
        let joint_volume = rail_volume(&joint.model);

        for &edge in &rail_edges {
            model.routes.insert(
                edge,
                Settings {
                    profile: Profile::Roundover,
                    width: 0.003,
                    ..Default::default()
                },
            );
        }
        for result in [
            model.evaluate_joinery(),
            EvaluationCache::default().evaluate(&model),
        ] {
            assert!(
                result.errors.is_empty(),
                "{kind:?}, {angle}°: {:?}",
                result.errors
            );
            result.model.validate().unwrap();
            assert!(rail_volume(&result.model) < joint_volume);
            assert!(!contains_pocket_point(&result.model));
            for &edge in &rail_edges {
                assert!(
                    result
                        .model
                        .routing_appearance
                        .edge_controls
                        .contains_key(&edge)
                );
            }
        }
    }
}

#[test]
fn cove_split_box_cleans_generated_vertices_and_retains_editable_stock_endpoints() {
    // Geometry from clean-vertices.bup: a drawn box with a split top face and
    // a Cove route. Its apparent aligned vertices were CSG preview artifacts.
    let mut stock: Model =
        serde_json::from_str(include_str!("../tests/fixtures/cove-split-box.json")).unwrap();
    stock.validate().unwrap();
    let before = stock.clone();
    assert_eq!(
        stock.clean_collinear_vertices(&stock.root_entities()),
        Ok(0)
    );
    assert_eq!(stock, before);

    let evaluated = stock.evaluate_joinery();
    assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
    evaluated.model.validate().unwrap();
    let appearance = &evaluated.model.routing_appearance;
    assert_eq!(appearance.endpoint_controls().count(), stock.edges.len());
    for edge in stock.edges.values() {
        let (a, b) = stock.points(edge);
        let control = appearance.endpoint_control(edge.id).unwrap();
        assert_eq!(control.points, [a, b]);
        assert_eq!(control.parent, None);
    }
    let mut cleaned = evaluated.model.clone();
    assert_eq!(
        cleaned.clean_collinear_vertices(&cleaned.root_entities()),
        Ok(0),
        "straight CSG subdivisions must be removed during evaluation"
    );
    assert_eq!(
        stock, before,
        "preview cleanup must not change saved geometry or routes"
    );
    let source_edge = *stock.routes.keys().next().unwrap();
    let routed_edge = *appearance.edges.first().unwrap();
    assert!(
        evaluated.model.solid_volume(routed_edge).unwrap()
            < stock.solid_volume(source_edge).unwrap()
    );

    let copy = evaluated
        .model
        .copy_entities(&evaluated.model.root_entities());
    for (source, control) in &appearance.stock_edge_controls {
        if appearance.by_source.contains_key(source) {
            assert_eq!(
                copy.routing_appearance.endpoint_control(*source),
                Some(control)
            );
        }
    }
}


fn board() -> (Model, u64, [u64; 2]) {
    let mut model = Model::default();
    let corners = [
        DVec3::ZERO,
        DVec3::new(0.3, 0., 0.),
        DVec3::new(0.3, 0.1, 0.),
        DVec3::new(0., 0.1, 0.),
    ];
    for i in 0..4 {
        model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
    }
    let face = *model.faces.keys().next().unwrap();
    let normal = crate::faces::plane(&model, &model.faces[&face].vertices)
        .unwrap()
        .normal;
    model.push_pull(face, 0.04 / normal.z).unwrap();
    let body = model
        .make_object(&model.root_entities(), false, "Board")
        .unwrap();
    let pick = |p: DVec3, q: DVec3| {
        model
            .edges
            .values()
            .find(|edge| {
                let (a, b) = model.points(edge);
                (a.distance(p) + b.distance(q)).min(a.distance(q) + b.distance(p)) < 1e-8
            })
            .unwrap()
            .id
    };
    let edges = [pick(corners[0], corners[1]), pick(corners[1], corners[2])];
    (model, body, edges)
}

#[test]
fn profiles_produce_valid_solids_and_preserve_stock() {
    for profile in Profile::ALL
        .into_iter()
        .filter(|profile| *profile != Profile::None)
    {
        let (mut model, board, [edge, _]) = board();
        let volume = model.solid_volume(board).unwrap();
        let stock = model.clone();
        model.routes.insert(
            edge,
            Settings {
                profile,
                ..Default::default()
            },
        );
        let evaluated = model.evaluate_joinery();
        assert!(
            evaluated.errors.is_empty(),
            "{profile:?}: {:?}",
            evaluated.errors
        );
        evaluated.model.validate().unwrap();
        let machined = evaluated.model.solid_volume(board).unwrap();
        assert!(
            machined < volume && machined > 0.,
            "{profile:?}: {machined}"
        );
        assert_eq!(stock.vertices, model.vertices);
        assert_eq!(stock.faces, model.faces);
        let removed = volume - machined;
        let expected = match profile {
            Profile::Chamfer => Some(0.3 * 0.005_f64.powi(2) / 2.),
            Profile::Bevel => Some(0.3 * 0.005_f64.powi(2) * 30_f64.to_radians().tan() / 2.),
            Profile::Rabbet | Profile::Groove => Some(0.3 * 0.005 * 0.003),
            _ => None,
        };
        if let Some(expected) = expected {
            assert!(
                (removed - expected).abs() < 1e-10,
                "{profile:?}: {removed} != {expected}"
            );
        }
    }
}

#[test]
fn adjacent_edges_evaluate_together_and_routes_round_trip_with_undo() {
    let (model, board, edges) = board();
    let mut doc = Document {
        model,
        ..Default::default()
    };
    let before = doc.model.clone();
    let original = doc.model.solid_volume(board).unwrap();
    doc.model.routes.insert(edges[0], Settings::default());
    let one = doc
        .model
        .evaluate_joinery()
        .model
        .solid_volume(board)
        .unwrap();
    doc.model.routes.insert(
        edges[1],
        Settings {
            profile: Profile::Cove,
            ..Default::default()
        },
    );
    let mut cache = crate::joinery::EvaluationCache::default();
    let evaluated = cache.evaluate(&doc.model);
    assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
    evaluated.model.validate().unwrap();
    let two = evaluated.model.solid_volume(board).unwrap();
    assert!(two < one && one < original);
    doc.history.record("Route edges", before, &doc.model);
    let mut loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(loaded.model.routes, doc.model.routes);
    assert!(loaded.history.undo(&mut loaded.model));
    assert!(loaded.model.routes.is_empty());
    assert!(loaded.history.redo(&mut loaded.model));
    assert_eq!(loaded.model.routes, doc.model.routes);

    let copy = loaded.model.copy_entities(&BTreeSet::from([board]));
    let mut pasted = Model::default();
    pasted.paste_entities(&copy, DVec3::X);
    assert_eq!(pasted.routes.len(), 2);
    assert!(pasted.evaluate_joinery().errors.is_empty());
    loaded.model.erase(&BTreeSet::from([board]));
    assert!(loaded.model.routes.is_empty());
    loaded.model.validate().unwrap();
}

#[test]
fn roundover_strokes_both_tangent_boundaries() {
    let (mut stock, _, [path, _]) = board();
    let width = 0.02;
    stock.routes.insert(
        path,
        Settings { profile: Profile::Roundover, width, ..Default::default() },
    );
    let evaluated = stock.evaluate_joinery();
    assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
    let model = evaluated.model;
    let cuts = &model.routing_appearance;
    let (start, end) = stock.points(&stock.edges[&path]);
    for boundary in [DVec3::Y * width, DVec3::Z * width] {
        let length: f64 = cuts.edges.iter().filter_map(|id| {
            let (a, b) = model.points(&model.edges[id]);
            [a, b].iter().all(|&p| (p - boundary).cross(DVec3::X).length() < 1e-7)
                .then(|| {
                    assert!(cuts.sharp_edges.contains(id), "missing stroke at {boundary}");
                    a.distance(b)
                })
        }).sum();
        assert!((length - start.distance(end)).abs() < 1e-7, "incomplete border at {boundary}");
    }
    assert!(!cuts.smooth_edges.is_empty(), "internal facets must stay smooth");
}

#[test]
fn adjacent_roundovers_keep_the_entire_corner_crease() {
    let (mut stock, _, paths) = board();
    let width = 0.02;
    for edge in paths {
        stock.routes.insert(edge, Settings {
            profile: Profile::Roundover,
            width,
            ..Default::default()
        });
    }
    let evaluated = stock.evaluate_joinery();
    assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
    let model = evaluated.model;
    let cuts = &model.routing_appearance;
    let corner = DVec3::new(0.3, 0., 0.);
    let surface_end = corner + DVec3::new(-width, width, 0.);
    let side_end = corner + DVec3::Z * width;
    let mut endpoints = BTreeMap::<u64, usize>::new();
    let mut shallow = false;
    for id in &cuts.edges {
        let edge = &model.edges[id];
        let (a, b) = model.points(edge);
        // Equal roundovers on the perpendicular edges meet on the bisector.
        if ![a, b].iter().all(|p| (p.x + p.y - corner.x).abs() < 1e-7) {
            continue;
        }
        let neighbors = edge_faces(&model, edge);
        if !neighbors.iter().all(|face| cuts.faces.contains(&face.id)) {
            continue;
        }
        let [first, second] = neighbors.as_slice() else {
            panic!("the corner crease should join two faces");
        };
        let first = crate::faces::plane(&model, &first.vertices).unwrap().normal;
        let second = crate::faces::plane(&model, &second.vertices).unwrap().normal;
        shallow |= first.dot(second).abs() > 20_f64.to_radians().cos();
        assert!(cuts.sharp_edges.contains(id), "gap in the crease between {a} and {b}");
        for vertex in [edge.a, edge.b] {
            *endpoints.entry(vertex).or_default() += 1;
        }
    }
    assert!(shallow, "the corner must include the shallow part of the roundover");
    assert!(endpoints.values().all(|&degree| degree <= 2));
    let ends: Vec<_> = endpoints.into_iter().filter(|&(_, degree)| degree == 1)
        .map(|(vertex, _)| model.vertices[&vertex].position).collect();
    assert_eq!(ends.len(), 2);
    for expected in [surface_end, side_end] {
        assert!(ends.iter().any(|p| p.distance(expected) < 1e-7), "missing end at {expected}");
    }
    assert!(!cuts.smooth_edges.is_empty(), "facets along each run should stay smooth");
}

#[test]
fn edits_recompute_and_invalid_profiles_leave_stock_intact() {
    let (mut model, board, [edge, _]) = board();
    let settings = Settings {
        profile: Profile::Roundover,
        width: 0.05,
        ..Default::default()
    };
    model.routes.insert(edge, settings.clone());
    let invalid = model.evaluate_joinery();
    assert_eq!(invalid.errors.len(), 1);
    assert_eq!(invalid.errors[0].0, edge);
    assert_eq!(invalid.model.vertices, model.vertices);

    for vertex in model.vertices.values_mut() {
        vertex.position.z *= 2.;
    }
    let valid = model.evaluate_joinery();
    assert!(valid.errors.is_empty(), "{:?}", valid.errors);
    assert!(valid.model.solid_volume(board).unwrap() < model.solid_volume(board).unwrap());
    assert_eq!(model.routes[&edge], settings);
}

#[test]
fn component_stock_updates_preserve_each_instances_routing() {
    let (mut model, original, [edge, _]) = board();
    let definition = uuid::Uuid::new_v4();
    let piece = model.objects.get_mut(&original).unwrap();
    piece.kind = ObjectKind::Component { definition };
    piece.definition_entities = piece.entities.iter().map(|&id| (id, id)).collect();
    let settings = Settings {
        profile: Profile::Bevel,
        reverse: true,
        ..Default::default()
    };
    model.routes.insert(edge, settings.clone());
    let copied = model.copy_entities(&BTreeSet::from([original]));
    let pasted = model.paste_entities(&copied, DVec3::X);
    let peer = *pasted.iter().next().unwrap();
    let peer_edge = model.objects[&peer].definition_entities[&edge];
    assert_eq!(model.routes[&peer_edge], settings);
    model.routes.get_mut(&peer_edge).unwrap().profile = Profile::Rabbet;

    assert!(model.enter_object(original));
    for vertex in model.selection_vertices(&BTreeSet::from([original])) {
        model.vertices.get_mut(&vertex).unwrap().position.z *= 2.;
    }
    model.synchronize_edit_context().unwrap();
    let peer_edge = model.objects[&peer].definition_entities[&edge];
    assert_eq!(model.routes[&edge], settings);
    assert_eq!(model.routes[&peer_edge].profile, Profile::Rabbet);
    model.edit_context = None;
    let result = model.evaluate_joinery();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    result.model.validate().unwrap();

    let copied = model.copy_entities(&BTreeSet::from([peer]));
    let third = *model
        .paste_entities(&copied, DVec3::X)
        .iter()
        .next()
        .unwrap();
    let third_edge = model.objects[&third].definition_entities[&edge];
    assert_eq!(model.routes[&third_edge].profile, Profile::Rabbet);
}

#[test]
fn bevel_and_chamfer_follow_angled_stock_and_round_bits_require_square_edges() {
    let (mut model, board, [edge, _]) = board();
    for vertex in model.vertices.values_mut() {
        vertex.position.y += vertex.position.z * 0.4;
        vertex.position = glam::DQuat::from_rotation_x(0.3) * vertex.position + DVec3::splat(1.);
    }
    let volume = model.solid_volume(board).unwrap();
    for profile in [Profile::Chamfer, Profile::Bevel, Profile::Roundover] {
        model.routes.insert(
            edge,
            Settings {
                profile,
                ..Default::default()
            },
        );
        let result = model.evaluate_joinery();
        if profile == Profile::Roundover {
            assert_eq!(result.errors.len(), 1);
            assert_eq!(result.errors[0].0, edge);
        } else {
            assert!(result.errors.is_empty(), "{:?}", result.errors);
            assert!(result.model.solid_volume(board).unwrap() < volume);
        }
    }
}

#[test]
fn all_profiles_route_ungrouped_solids_without_changing_unrelated_geometry() {
    for profile in Profile::ALL
        .into_iter()
        .filter(|profile| *profile != Profile::None)
    {
        let (mut model, group, [edge, _]) = board();
        model.dissolve_objects(&BTreeSet::from([group]), true);
        let volume = model.solid_volume(edge).unwrap();
        let tag = model.add_tag("Loose stock").unwrap();
        model.assign_tag(&model.root_entities(), Some(tag)).unwrap();
        model.tags.get_mut(&tag).unwrap().visible = false;
        let line = model.add_edge(DVec3::splat(3.), DVec3::splat(4.)).unwrap();
        let corners = [
            DVec3::new(5., 0., 0.),
            DVec3::new(6., 0., 0.),
            DVec3::new(6., 1., 0.),
            DVec3::new(5., 1., 0.),
        ];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let open_face = model
            .faces
            .values()
            .find(|face| model.vertices[&face.vertices[0]].position.x >= 5.)
            .unwrap()
            .clone();
        model.routes.insert(
            edge,
            Settings {
                profile,
                ..Default::default()
            },
        );
        let stock = model.clone();
        let result = crate::joinery::EvaluationCache::default().evaluate(&model);
        assert!(result.errors.is_empty(), "{profile:?}: {:?}", result.errors);
        result.model.validate().unwrap();
        assert!(
            result.model.objects.is_empty(),
            "routing must leave loose geometry ungrouped"
        );
        assert_eq!(result.model.edges[&line], model.edges[&line]);
        assert_eq!(result.model.faces[&open_face.id], open_face);
        let machined_edge = *result
            .model
            .edges
            .keys()
            .find(|id| !stock.edges.contains_key(id))
            .unwrap();
        assert!(result.model.is_hidden(machined_edge));
        assert_eq!(result.model.entity_tags[&machined_edge], tag);
        let machined = result.model.solid_volume(machined_edge).unwrap();
        assert!(machined > 0. && machined < volume, "{profile:?}");
        assert_eq!(model, stock);
    }
}

#[test]
fn loose_routes_round_trip_copy_paste_and_undo_and_isolate_invalid_bodies() {
    let (mut model, group, [first, second]) = board();
    model.dissolve_objects(&BTreeSet::from([group]), true);
    let mut doc = Document {
        model,
        ..Default::default()
    };
    let before = doc.model.clone();
    doc.model.routes.insert(first, Settings::default());
    doc.model.routes.insert(
        second,
        Settings {
            profile: Profile::Cove,
            ..Default::default()
        },
    );
    doc.history.record("Route loose edges", before, &doc.model);
    let mut loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(loaded.model.routes, doc.model.routes);
    assert!(loaded.history.undo(&mut loaded.model));
    assert!(loaded.model.routes.is_empty());
    assert!(loaded.history.redo(&mut loaded.model));
    let copy = loaded.model.copy_entities(&loaded.model.root_entities());
    assert_eq!(copy.routes, loaded.model.routes);
    let pasted = loaded.model.paste_entities(&copy, DVec3::X);
    assert_eq!(loaded.model.routes.len(), 4);
    assert!(loaded.model.evaluate_joinery().errors.is_empty());
    // An invalid cut on the original body cannot suspend the independent copy.
    loaded.model.routes.get_mut(&first).unwrap().width = 10.;
    let result = loaded.model.evaluate_joinery();
    assert!(result.errors.iter().any(|(id, _)| *id == first));
    assert!(result.errors.iter().all(|(id, _)| !pasted.contains(id)));
    assert!(result.model.objects.is_empty());
    result.model.validate().unwrap();
    loaded.model.erase(&pasted);
    assert_eq!(loaded.model.routes.len(), 2);
}

#[test]
fn applied_routes_have_an_orange_smooth_finish_without_changing_saved_stock() {
    for grouped in [false, true] {
        for profile in [
            Profile::Roundover,
            Profile::Cove,
            Profile::Ogee,
            Profile::Rabbet,
        ] {
            let (mut model, group, [edge, _]) = board();
            if !grouped {
                model.dissolve_objects(&BTreeSet::from([group]), true);
            }
            model.routes.insert(
                edge,
                Settings {
                    profile,
                    ..Default::default()
                },
            );
            let original_colors = model.face_colors.clone();
            let result = model.evaluate_joinery();
            assert!(result.errors.is_empty(), "{profile:?}: {:?}", result.errors);
            let appearance = &result.model.routing_appearance;
            assert!(!appearance.faces.is_empty());
            assert!(!appearance.edges.is_empty());
            for face in &appearance.faces {
                assert_eq!(result.model.face_colors[face], CUT_COLOR);
            }
            if profile == Profile::Rabbet {
                assert!(
                    appearance.smooth_edges.is_empty(),
                    "keep rebate shoulders sharp"
                );
            } else {
                assert!(!appearance.smooth_edges.is_empty(), "{profile:?}");
                assert!(
                    appearance
                        .normals
                        .values()
                        .all(|normal| (normal.length() - 1.).abs() < 1e-9)
                );
            }
            assert!(model.routing_appearance.faces.is_empty());
            assert_eq!(model.face_colors, original_colors);
            let json = serde_json::to_value(&model).unwrap();
            assert!(json.get("routing_appearance").is_none());
            let loaded: Model = serde_json::from_value(json).unwrap();
            assert_eq!(
                loaded.evaluate_joinery().model.routing_appearance,
                result.model.routing_appearance
            );
            result.model.validate().unwrap();
        }
    }
}

#[test]
fn routed_primitives_resolve_to_stock_and_selection_resolves_back_to_visible_geometry() {
    for grouped in [false, true] {
        let (mut model, group, [edge, _]) = board();
        if !grouped {
            model.dissolve_objects(&BTreeSet::from([group]), true);
        }
        model.routes.insert(
            edge,
            Settings {
                profile: Profile::Roundover,
                ..Default::default()
            },
        );
        let result = model.evaluate_joinery();
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let appearance = &result.model.routing_appearance;
        for &derived in result.model.edges.keys().chain(result.model.faces.keys()) {
            assert!(model.contains_entity(&appearance.sources[&derived]));
        }
        for (&derived, &source) in &appearance.sources {
            let rendered = appearance.render_entities(&BTreeSet::from([source]));
            assert!(rendered.contains(&derived));
            assert!(appearance.by_source[&source].contains(&derived));
        }
        for id in &appearance.faces {
            assert_eq!(
                appearance.sources[id], edge,
                "cut surfaces edit the original routed edge"
            );
        }
        for &source in model.faces.keys() {
            assert!(
                appearance.by_source.contains_key(&source),
                "retained stock faces remain selectable"
            );
        }
    }
}

#[test]
fn none_profile_leaves_stock_unchanged() {
    let (mut model, _, [edge, _]) = board();
    let stock = model.clone();
    model.routes.insert(
        edge,
        Settings {
            profile: Profile::None,
            ..Default::default()
        },
    );
    let result = model.evaluate_joinery();
    assert!(result.errors.is_empty());
    assert_eq!(result.model.vertices, stock.vertices);
    assert_eq!(result.model.edges, stock.edges);
    assert_eq!(result.model.faces, stock.faces);
    assert!(result.model.routing_appearance.faces.is_empty());
}

fn surface_path(grouped: bool, split_face: bool) -> (Model, Option<u64>, u64) {
    let (mut model, group, _) = board();
    if grouped {
        assert!(model.enter_object(group));
    } else {
        model.dissolve_objects(&BTreeSet::from([group]), true);
    }
    let (a, b) = if split_face {
        (DVec3::new(0., 0.05, 0.04), DVec3::new(0.3, 0.05, 0.04))
    } else {
        (DVec3::new(0.05, 0.05, 0.04), DVec3::new(0.25, 0.05, 0.04))
    };
    model.draw_polyline(&[a, b], false).unwrap();
    let edge = model
        .edges
        .values()
        .find(|edge| {
            let (p, q) = model.points(edge);
            p.distance(a) + q.distance(b) < 1e-8 || p.distance(b) + q.distance(a) < 1e-8
        })
        .unwrap()
        .id;
    assert!(model.route_on_surface(edge));
    model.edit_context = None;
    (model, grouped.then_some(group), edge)
}

#[test]
fn drawn_open_paths_and_coplanar_face_seams_accept_every_router_profile() {
    for grouped in [false, true] {
        for split_face in [false, true] {
            for profile in Profile::ALL.into_iter().filter(|p| *p != Profile::None) {
                let (mut model, group, edge) = surface_path(grouped, split_face);
                let stock = model.clone();
                let length = model.edge_length(&model.edges[&edge]);
                model.routes.insert(
                    edge,
                    Settings {
                        profile,
                        ..Default::default()
                    },
                );
                let result = model.evaluate_joinery();
                assert!(
                    result.errors.is_empty(),
                    "{grouped}/{split_face}/{profile:?}: {:?}",
                    result.errors
                );
                result.model.validate().unwrap();
                let body = group.unwrap_or_else(|| {
                    *result.model.routing_appearance.edges.iter().next().unwrap()
                });
                let removed = 0.3 * 0.1 * 0.04 - result.model.solid_volume(body).unwrap();
                assert!(removed > 0., "{profile:?}");
                if matches!(profile, Profile::Groove | Profile::Rabbet) {
                    assert!((removed - length * 0.005 * 0.003).abs() < 1e-9, "{removed}");
                }
                assert_eq!(model.vertices, stock.vertices);
                assert_eq!(model.faces, stock.faces);
                assert!(
                    result.model.routing_appearance.faces.iter().all(|id| result
                        .model
                        .routing_appearance
                        .sources[id]
                        == edge)
                );
            }
        }
    }
}

#[test]
fn detached_surface_paths_share_stock_keep_other_paths_and_round_trip_with_undo() {
    let (mut model, _, first) = surface_path(false, false);
    let second = model
        .add_edge(DVec3::new(0.05, 0.075, 0.04), DVec3::new(0.25, 0.075, 0.04))
        .unwrap();
    let stock = model.clone();
    let mut doc = Document {
        model,
        ..Default::default()
    };
    doc.model.routes.insert(
        first,
        Settings {
            profile: Profile::Groove,
            ..Default::default()
        },
    );
    let one = doc.model.evaluate_joinery();
    assert!(one.errors.is_empty(), "{:?}", one.errors);
    assert!(one.model.edges.contains_key(&second));
    doc.model.routes.insert(
        second,
        Settings {
            profile: Profile::Cove,
            ..Default::default()
        },
    );
    let two = doc.model.evaluate_joinery();
    assert!(two.errors.is_empty(), "{:?}", two.errors);
    two.model.validate().unwrap();
    assert!(two.model.objects.is_empty());
    doc.history.record("Route surface paths", stock, &doc.model);
    let mut loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert!(loaded.model.evaluate_joinery().errors.is_empty());
    assert!(loaded.history.undo(&mut loaded.model));
    assert!(loaded.model.routes.is_empty());
    assert!(loaded.history.redo(&mut loaded.model));
    assert_eq!(loaded.model.routes.len(), 2);
}

#[test]
fn floating_or_overwide_surface_paths_do_not_cut_unrelated_stock() {
    for (height, width) in [(0.05, 0.005), (0.04, 0.2)] {
        let (mut model, group, _) = board();
        model.dissolve_objects(&BTreeSet::from([group]), true);
        let edge = model
            .add_edge(
                DVec3::new(0.05, 0.05, height),
                DVec3::new(0.25, 0.05, height),
            )
            .unwrap();
        model.routes.insert(
            edge,
            Settings {
                profile: Profile::Groove,
                width,
                ..Default::default()
            },
        );
        let result = model.evaluate_joinery();
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].0, edge);
        assert_eq!(result.model.vertices, model.vertices);
        assert_eq!(result.model.faces, model.faces);
    }
}

#[test]
fn surface_grooves_follow_rotated_stock_and_reversed_path_direction() {
    for reverse in [false, true] {
        let (mut model, _, edge) = surface_path(false, false);
        let rotation = glam::DQuat::from_rotation_y(0.63) * glam::DQuat::from_rotation_x(0.31);
        for vertex in model.vertices.values_mut() {
            vertex.position = rotation * vertex.position + DVec3::new(3., -2., 1.);
        }
        if reverse {
            let edge = model.edges.get_mut(&edge).unwrap();
            std::mem::swap(&mut edge.a, &mut edge.b);
        }
        model.routes.insert(
            edge,
            Settings {
                profile: Profile::Groove,
                ..Default::default()
            },
        );
        let result = model.evaluate_joinery();
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let body = *result.model.routing_appearance.edges.iter().next().unwrap();
        let volume = result.model.solid_volume(body).unwrap();
        assert!((volume - (0.3 * 0.1 * 0.04 - 0.2 * 0.005 * 0.003)).abs() < 1e-9);
        result.model.validate().unwrap();
    }
}

#[test]
fn drawing_an_unrouted_surface_line_does_not_suspend_existing_routing() {
    fn shell_volume(model: &Model) -> f64 {
        let faces = model.faces.keys().copied().collect();
        let shell = model.copy_entities(&faces);
        shell
            .solid_volume(*shell.edges.keys().next().unwrap())
            .unwrap()
    }
    for grouped in [false, true] {
        let (mut model, group, [edge, _]) = board();
        if !grouped {
            model.dissolve_objects(&BTreeSet::from([group]), true);
        }
        model.routes.insert(edge, Settings::default());
        let before = model.evaluate_joinery();
        assert!(before.errors.is_empty(), "{:?}", before.errors);
        let volume = shell_volume(&before.model);
        model.edit_context = grouped.then_some(group);
        let face_count = model.faces.len();
        let path = model
            .add_edge(DVec3::new(0.05, 0.06, 0.04), DVec3::new(0.25, 0.06, 0.04))
            .unwrap();
        assert_eq!(model.faces.len(), face_count);
        model.edit_context = None;
        let stock = model.clone();
        if grouped {
            assert!(
                model
                    .validate_solid_operand(group, crate::solids::SolidOperation::Union)
                    .is_err(),
                "the ordinary solid tools must retain their stricter stray-edge validation"
            );
        }
        let after = model.evaluate_joinery();
        assert!(after.errors.is_empty(), "{grouped}: {:?}", after.errors);
        after.model.validate().unwrap();
        assert!((shell_volume(&after.model) - volume).abs() < 1e-12);
        assert!(
            after.model.edges.contains_key(&path),
            "the new path must remain selectable"
        );
        assert_eq!(after.model.routing_appearance.sources[&path], path);
        assert_eq!(
            model, stock,
            "evaluation must not erase or edit the source drawing"
        );
        model.routes.insert(
            path,
            Settings {
                profile: Profile::Groove,
                ..Default::default()
            },
        );
        let routed_path = model.evaluate_joinery();
        assert!(routed_path.errors.is_empty(), "{:?}", routed_path.errors);
        routed_path.model.validate().unwrap();
        assert!(shell_volume(&routed_path.model) < volume);
    }
}

#[test]
fn allowing_router_paths_does_not_allow_an_open_stock_shell() {
    let (mut model, group, [edge, _]) = board();
    model.dissolve_objects(&BTreeSet::from([group]), true);
    let missing = model
        .faces
        .values()
        .find(|face| {
            face.vertices
                .iter()
                .all(|id| (model.vertices[id].position.z - 0.04).abs() < 1e-8)
        })
        .unwrap()
        .id;
    model.erase(&BTreeSet::from([missing]));
    model.routes.insert(edge, Settings::default());
    let result = model.evaluate_joinery();
    assert!(!result.errors.is_empty());
    assert_eq!(result.model.vertices, model.vertices);
    assert_eq!(result.model.faces, model.faces);
}

#[test]
fn selecting_a_routed_path_uses_original_controls_and_keeps_the_machined_solid() {
    for grouped in [false, true] {
        for surface in [false, true] {
            let (mut model, group, edge) = if surface {
                surface_path(grouped, false)
            } else {
                let (mut model, group, [edge, _]) = board();
                if !grouped {
                    model.dissolve_objects(&BTreeSet::from([group]), true);
                }
                (model, grouped.then_some(group), edge)
            };
            let (a, b) = model.points(&model.edges[&edge]);
            model.routes.insert(
                edge,
                Settings {
                    profile: Profile::Roundover,
                    ..Default::default()
                },
            );
            let result = model.evaluate_joinery();
            assert!(result.errors.is_empty(), "{:?}", result.errors);
            let appearance = &result.model.routing_appearance;
            assert_eq!(
                appearance.selection_entities(&BTreeSet::from([edge])),
                BTreeSet::from([edge])
            );
            let control = &appearance.edge_controls[&edge];
            assert_eq!(control.points, [a, b]);
            assert_eq!(control.parent, group);
            assert!(!appearance.faces.is_empty());
            assert!(
                appearance
                    .faces
                    .iter()
                    .all(|id| result.model.faces.contains_key(id))
            );
            // The original line is interaction metadata, not a stray solid edge.
            assert!(!result.model.edges.contains_key(&edge));
            result.model.validate().unwrap();
            let copy = result.model.copy_entities(&result.model.root_entities());
            assert_eq!(
                copy.routing_appearance.edge_controls,
                appearance.edge_controls
            );
        }
    }
}

#[test]
fn library_bits_cut_complementary_volumes_on_adjacent_rims() {
    for pattern in [Pattern::Shaker, Pattern::Ogee] {
        let mut stick = Settings::matched_bit(pattern);
        let mut cope = stick.clone();
        std::sync::Arc::make_mut(cope.bit.as_mut().unwrap()).cope = true;
        for reverse in [false, true] {
            stick.reverse = reverse;
            cope.reverse = reverse;
            let (mut model, piece, [edge, end]) = board();
            let stock = model.solid_volume(piece).unwrap();
            let mut removed = 0.;
            for pass in [&cope, &stick] {
                model.routes.insert(edge, pass.clone());
                let result = model.evaluate_joinery();
                assert!(result.errors.is_empty(), "{pass:?} {:?}", result.errors);
                removed += stock - result.model.solid_volume(piece).unwrap();
            }
            assert!((removed - 0.3 * 0.04 * stick.depth).abs() < 1e-10);
            model.routes.insert(end, cope.clone());
            let result = model.evaluate_joinery();
            assert!(result.errors.is_empty(), "{:?}", result.errors);
            result.model.validate().unwrap();
            assert!(result.model.solid_volume(piece).unwrap() < stock);
        }
    }
}

#[test]
fn drawn_bits_are_portable_and_keep_the_exact_curve_and_reference_face() {
    let (model, piece, [edge, _]) = board();
    let mut doc = Document {
        model,
        ..Default::default()
    };
    let before = doc.model.clone();
    let mut bit = Settings::matched_bit(Pattern::Drawn(vec![
        Node::new(0.008, 0.),
        Node {
            depth: 0.003,
            height: 0.005,
            bend: -0.0012,
        },
        Node::new(0.003, 0.008),
        Node::new(0., 0.008),
        Node::new(0., 0.01905),
    ]));
    bit.reverse = true;
    std::sync::Arc::make_mut(bit.bit.as_mut().unwrap()).name = "My trim".into();
    doc.model.routes.insert(edge, bit.clone());
    doc.history
        .record("Route edges", before.clone(), &doc.model);
    let mut loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(loaded.model.routes[&edge], bit);
    let cut = loaded.model.evaluate_joinery();
    assert!(cut.errors.is_empty(), "{:?}", cut.errors);
    assert!(cut.model.solid_volume(piece).unwrap() < before.solid_volume(piece).unwrap());
    assert!(loaded.history.undo(&mut loaded.model));
    assert_eq!(loaded.model, before);
    assert!(loaded.history.redo(&mut loaded.model));
    let mut copy = Model::default();
    copy.paste_entities(
        &loaded.model.copy_entities(&BTreeSet::from([piece])),
        DVec3::X,
    );
    assert_eq!(copy.routes.values().next(), Some(&bit));
    assert!(copy.evaluate_joinery().errors.is_empty());
}

#[test]
fn invalid_library_profiles_fail_without_changing_the_stock() {
    let (mut model, _, [edge, _]) = board();
    let before = model.clone();
    let mut bad = Settings::matched_bit(Pattern::Ogee);
    std::sync::Arc::make_mut(bad.bit.as_mut().unwrap()).clearance = bad.width;
    for settings in [
        bad,
        Settings::matched_bit(Pattern::Drawn(vec![])),
        Settings::matched_bit(Pattern::Drawn(vec![
            Node::new(0.01, 0.),
            Node::new(0.003, 0.05),
            Node::new(0., 0.01905),
        ])),
        Settings::matched_bit(Pattern::Drawn(vec![
            Node::new(0.01, 0.),
            Node {
                depth: 0.003,
                height: 0.005,
                bend: -0.01,
            },
            Node::new(0., 0.01905),
        ])),
    ] {
        assert!(!settings.valid());
        model.routes.insert(edge, settings);
        assert!(model.validate_routes().is_err());
        let result = model.evaluate_joinery();
        assert!(!result.errors.is_empty());
        assert_eq!(result.model.vertices, before.vertices);
        assert_eq!(result.model.faces, before.faces);
    }
}

#[test]
fn matched_bits_split_clearance_evenly_and_require_room_in_the_actual_stock() {
    let mut s = Settings::matched_bit(Pattern::Shaker);
    let bit = std::sync::Arc::make_mut(s.bit.as_mut().unwrap());
    bit.cope = true;
    bit.clearance = 0.0002;
    let path = s.bit_contour(0.01905).unwrap();
    assert!((path[3].y - s.offset - 0.0001).abs() < 1e-10);
    assert!((path[4].y - path[3].y - s.width + 0.0002).abs() < 1e-10);
    assert!(s.bit_contour(0.012).is_err());
    let legacy: Settings = serde_json::from_str(r#"{"profile":"Ogee"}"#).unwrap();
    assert!(legacy.valid());
    assert!(legacy.bit.is_none());
    assert!(serde_json::to_value(legacy).unwrap().get("bit").is_none());
}
