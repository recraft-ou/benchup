use super::super::tests::board_at;
use super::*;
use crate::{
    Document,
    connections::{Connection, ConnectionOperation},
};

const SIDE: f64 = 0.018;
const DEPTH: f64 = 0.3;

/// An 18 mm shelf whose end meets the inner face of an 18 mm side.
fn shelf_against_side() -> (Model, [u64; 2]) {
    let mut model = Model::default();
    let side = board_at(&mut model, DVec3::ZERO, DVec3::new(SIDE, DEPTH, 0.8), false);
    let shelf = board_at(
        &mut model,
        DVec3::new(SIDE, 0., 0.4),
        DVec3::new(0.4, DEPTH, 0.418),
        false,
    );
    (model, [side, shelf])
}

fn three_screws() -> JointSettings {
    JointSettings {
        kind: JointKind::Screw,
        pocket_count: 3,
        clearance: 0.,
        ..Default::default()
    }
}

fn joined(settings: JointSettings) -> (Model, [u64; 2], u64) {
    let (mut model, members) = shelf_against_side();
    let id = model
        .add_connection(Connection {
            members,
            entry_face: None,
            operation: ConnectionOperation::Joinery(settings),
        })
        .unwrap();
    (model, members, id)
}

/// Centers and radii of the round openings a board has in the plane `x`.
fn openings(model: &Model, board: u64, x: f64) -> Vec<(DVec3, f64)> {
    let mut found: Vec<_> = model
        .expand_entities(&BTreeSet::from([board]))
        .iter()
        .filter_map(|id| model.faces.get(id))
        .flat_map(|face| &face.holes)
        .filter_map(|ring| {
            let points: Vec<_> = ring.iter().map(|id| model.vertices[id].position).collect();
            if points.iter().any(|p| (p.x - x).abs() > 1e-6) {
                return None;
            }
            assert_eq!(points.len(), SIDES, "a drilled rim must not gain stray corners");
            let center = points.iter().copied().sum::<DVec3>() / points.len() as f64;
            let radius = points.iter().map(|p| p.distance(center)).fold(0., f64::max);
            Some((center, radius))
        })
        .collect();
    found.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    found
}

fn assert_openings(model: &Model, board: u64, x: f64, ys: &[f64], z: f64, diameter: f64) {
    let found = openings(model, board, x);
    assert_eq!(found.len(), ys.len(), "openings at x={x}: {found:?}");
    for ((center, radius), y) in found.into_iter().zip(ys) {
        assert!(center.distance(DVec3::new(x, *y, z)) < 1e-6, "{center:?}, expected y={y}, z={z}");
        assert!((radius * 2. - diameter).abs() < 1e-6, "diameter {}", radius * 2.);
    }
}

#[test]
fn first_board_is_countersunk_and_second_gets_a_narrower_pilot() {
    let (model, [side, shelf], _) = joined(three_screws());
    let result = model.evaluate_joinery();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    result.model.validate().unwrap();

    let ys = [0.04, 0.15, 0.26];
    assert_openings(&result.model, side, 0., &ys, 0.409, 0.008);
    assert_openings(&result.model, side, SIDE, &ys, 0.409, 0.004);
    assert_openings(&result.model, shelf, SIDE, &ys, 0.409, 0.004 * PILOT);

    // Round cuts are drawn with SIDES flat walls, so compare polygon volumes.
    let area = |radius: f64| {
        SIDES as f64 * 0.5 * radius * radius * (std::f64::consts::TAU / SIDES as f64).sin()
    };
    let (head, shank, cone) = (0.004, 0.002, 0.002);
    let countersink = cone / 3. * (area(head) + area(shank) + (area(head) * area(shank)).sqrt());
    let removed = |id| model.solid_volume(id).unwrap() - result.model.solid_volume(id).unwrap();
    assert!((removed(side) - 3. * (countersink + (SIDE - cone) * area(shank))).abs() < 1e-11);
    // A 50 mm screw leaves 32 mm in the shelf behind an 18 mm side.
    assert!((removed(shelf) - 3. * 0.032 * area(shank * PILOT)).abs() < 1e-11);
}

#[test]
fn clearance_widens_only_the_pilot() {
    let (model, [side, shelf], _) = joined(JointSettings { clearance: 0.0001, ..three_screws() });
    let result = model.evaluate_joinery();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let ys = [0.04, 0.15, 0.26];
    assert_openings(&result.model, side, SIDE, &ys, 0.409, 0.004);
    assert_openings(&result.model, shelf, SIDE, &ys, 0.409, 0.004 * PILOT + 0.0002);
}

#[test]
fn screws_follow_whichever_board_moves() {
    let (mut model, [side, shelf], _) = joined(three_screws());
    model.move_selection(&BTreeSet::from([shelf]), DVec3::Z * -0.02).unwrap();
    let lowered = model.evaluate_joinery();
    assert!(lowered.errors.is_empty(), "{:?}", lowered.errors);
    assert_openings(&lowered.model, side, 0., &[0.04, 0.15, 0.26], 0.389, 0.008);
    assert_openings(&lowered.model, shelf, SIDE, &[0.04, 0.15, 0.26], 0.389, 0.004 * PILOT);

    // Only the shared 260 mm still carries screws when the shelf moves back.
    model.move_selection(&BTreeSet::from([shelf]), DVec3::Y * 0.04).unwrap();
    let shifted = model.evaluate_joinery();
    assert!(shifted.errors.is_empty(), "{:?}", shifted.errors);
    assert_openings(&shifted.model, side, 0., &[0.08, 0.17, 0.26], 0.389, 0.008);
}

#[test]
fn a_single_screw_is_centered_and_ignores_the_end_distance() {
    let (model, [side, _], _) = joined(JointSettings {
        pocket_count: 1,
        screw_end_distance: 10.,
        ..three_screws()
    });
    let result = model.evaluate_joinery();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_openings(&result.model, side, 0., &[0.15], 0.409, 0.008);
}

#[test]
fn a_row_of_screws_runs_along_the_long_side_of_the_contact() {
    let (model, members) = shelf_against_side();
    assert_eq!(model.supported_joinery_axes(members, &three_screws()), vec![(0, 1)]);
}

#[test]
fn unusable_screws_explain_what_to_change_and_leave_the_boards_alone() {
    let (model, [side, shelf]) = shelf_against_side();
    let base = JointSettings { depth_axis: 0, width_axis: 1, ..three_screws() };
    let short = tr!("joinery.screw_too_short");
    let long = tr!("joinery.screw_too_long");
    let head = tr!("joinery.screw_head_size");
    let crowded = tr!("joinery.screws_crowded");
    let thin_receiver = [shelf, side];
    for (members, settings, expected) in [
        ([side, shelf], JointSettings { screw_length: 0.018, ..base.clone() }, short),
        ([side, shelf], JointSettings { screw_length: 0.5, ..base.clone() }, long),
        // The screw enters the far end of the shelf when the boards are reversed.
        (thin_receiver, base.clone(), short),
        (thin_receiver, JointSettings { screw_length: 0.4, ..base.clone() }, long),
        ([side, shelf], JointSettings { screw_head: 0.004, ..base.clone() }, head),
        ([side, shelf], JointSettings { screw_head: 0.1, ..base.clone() }, head),
        ([side, shelf], JointSettings { screw_end_distance: 0.15, ..base.clone() }, crowded),
        ([side, shelf], JointSettings { screw_end_distance: 0.001, ..base.clone() }, crowded),
        ([side, shelf], JointSettings { pocket_count: 16, screw_head: 0.016, ..base.clone() }, crowded),
        ([side, shelf], JointSettings { width_axis: 2, ..base.clone() }, crowded),
        ([side, shelf], JointSettings { pocket_thickness: 0.018, screw_head: 0.02, ..base.clone() }, crowded),
    ] {
        let mut cut = model.clone();
        assert_eq!(cut.test_cut_joint(members, &settings), Err(expected), "{settings:?}");
        assert_eq!(cut, model);
        // The width axis alone is not an error: another orientation still works.
        let explained = model.prepare_joinery(members).unwrap().screw_error(&settings);
        assert_eq!(explained, (settings.width_axis != 2).then_some(expected), "{settings:?}");
    }
    let options = model.prepare_joinery([side, shelf]).unwrap();
    assert_eq!(options.screw_error(&base), None);
    assert_eq!(options.screw_error(&JointSettings { kind: JointKind::Dowel, screw_length: 1., ..base }), None);
}

#[test]
fn inspection_shows_one_whole_screw_per_hole() {
    let (model, members) = shelf_against_side();
    let settings = JointSettings { depth_axis: 0, width_axis: 1, ..three_screws() };
    let parts = model.prepare_joinery(members).unwrap().connecting_parts(&model, &settings).unwrap();
    parts.validate().unwrap();
    assert_eq!(parts.objects.len(), 3);
    for &id in parts.objects.keys() {
        assert!(parts.solid_volume(id).unwrap() > 0.);
        let (lo, hi) = parts.selection_bounds(&BTreeSet::from([id])).unwrap();
        assert!(lo.x.abs() < 1e-6 && (hi.x - 0.05).abs() < 1e-6, "{lo:?} {hi:?}");
    }
}

#[test]
fn a_cabinet_side_carries_screws_and_pilots_from_every_neighbour() {
    // The left half of a bookcase: every other panel meets the same side.
    let mut model = Model::default();
    let mut board = |lo: [f64; 3], hi: [f64; 3]| {
        board_at(&mut model, DVec3::from(lo) / 1000., DVec3::from(hi) / 1000., false)
    };
    let side = board([12., 12., 0.], [30., 381., 782.]);
    let shelf = board([30., 12., 426.], [410., 381., 444.]);
    let bottom = board([30., 12., 70.], [410., 381., 88.]);
    let plinth = board([30., 42., 0.], [410., 60., 70.]);
    let top = board([0., 0., 782.], [440., 400., 800.]);
    let back = board([12., 381., 0.], [428., 390., 782.]);
    let long = three_screws();
    let small = JointSettings { pocket_thickness: 0.003, screw_head: 0.006, screw_length: 0.025, ..long.clone() };
    for (first, second, settings) in [
        (side, shelf, long.clone()),
        (side, bottom, long.clone()),
        (side, plinth, JointSettings { pocket_count: 2, screw_end_distance: 0.02, ..long.clone() }),
        (top, side, long),
        (back, side, JointSettings { pocket_count: 6, ..small.clone() }),
        (back, shelf, JointSettings { pocket_count: 2, screw_end_distance: 0.13, ..small }),
    ] {
        let axes = model.supported_joinery_axes([first, second], &settings);
        let &(depth_axis, width_axis) = axes.first().expect("a usable orientation");
        model.add_connection(Connection {
            members: [first, second],
            entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings { depth_axis, width_axis, ..settings }),
        }).unwrap();
    }
    let result = model.evaluate_joinery();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    result.model.validate().unwrap();
    assert_eq!(openings(&result.model, side, 0.012).len(), 8);
    for id in [side, shelf, bottom, plinth, top, back] {
        assert!(result.model.solid_volume(id).unwrap() < model.solid_volume(id).unwrap());
    }
}

#[test]
fn drilling_matches_general_solid_clipping_on_rotated_boards() {
    for degrees in [0., 27.] {
        for reverse in [false, true] {
            let (mut model, mut members) = shelf_against_side();
            model.rotate_selection(&BTreeSet::from(members), DVec3::ZERO, DVec3::new(1., 2., 3.), degrees).unwrap();
            if reverse { members.swap(0, 1); }
            let stock = JointStock::new(&model, members).unwrap();
            let settings = JointSettings {
                depth_axis: 0, width_axis: 1, clearance: 0.0001,
                // Reversed, the screws run through the shelf into the side.
                screw_length: if reverse { 0.392 } else { 0.05 },
                ..three_screws()
            };
            for (member, cut) in [(0, ScrewCut::Countersunk), (1, ScrewCut::Pilot)] {
                let direct = drill(&stock, &settings, &stock.solids[member], member).expect("plain boards are drilled directly");
                let mut clipped = stock.solids[member].clone();
                for tool in solids(stock.options(), stock.frame, &settings, cut).unwrap() {
                    clipped = csg::apply(clipped, tool, Boolean::Difference, stock.frame.epsilon).unwrap();
                }
                let (direct, clipped) = (csg::volume(&direct), csg::volume(&clipped));
                assert!((direct - clipped).abs() < 1e-10, "member {member}, {degrees}°: {direct} {clipped}");
                assert!(direct < csg::volume(&stock.solids[member]) - 1e-9);
            }
        }
    }
}

#[test]
fn holes_that_meet_an_earlier_cut_are_clipped_instead_of_drilled() {
    let (model, members) = shelf_against_side();
    let stock = JointStock::new(&model, members).unwrap();
    let frame = stock.frame;
    let settings = JointSettings { depth_axis: 0, width_axis: 1, ..three_screws() };
    // Earlier cuts reach the drill as saved boards, with their facets merged.
    let slotted = |lo: [f64; 3], hi: [f64; 3]| {
        let tool = prism(box_points(DVec3::from(lo) / 1000., DVec3::from(hi) / 1000.), frame).unwrap();
        let solid = csg::apply(stock.solids[0].clone(), tool, Boolean::Difference, frame.epsilon).unwrap();
        let mut model = model.clone();
        let temp = crate::solids::output(&mut model, solid, frame, "Slotted", false, true).unwrap().unwrap();
        let contents = model.object_contents(temp).unwrap();
        model.objects.remove(&temp);
        model.replace_contents(members[0], &contents).unwrap();
        model
    };
    for (name, lo, hi, direct) in [
        ("a cut clear of the screws", [-5., 60., 100.], [5., 130., 700.], true),
        ("a slot inside the board, across the holes", [8., -10., 405.], [12., 310., 413.], false),
        ("a groove on the outer face, under one rim", [-5., 30., 411.5], [3., 60., 430.], false),
        ("a notch that removes the middle hole", [-5., 130., 390.], [25., 170., 430.], false),
    ] {
        let mut machined = slotted(lo, hi);
        let copy = machined.copy_entities(&BTreeSet::from([members[0]]));
        let incoming = crate::solids::import(&copy, frame).unwrap();
        assert_eq!(drill(&stock, &settings, &incoming, 0).is_some(), direct, "{name}");
        // Either way the screws are cut out of what the earlier cut left.
        let mut expected = incoming;
        for tool in solids(stock.options(), frame, &settings, ScrewCut::Countersunk).unwrap() {
            expected = csg::apply(expected, tool, Boolean::Difference, frame.epsilon).unwrap();
        }
        let expected = csg::volume(&expected).abs() * frame.world(DVec3::X).distance(frame.world(DVec3::ZERO)).powi(3);
        machined.cut_joint(members, &settings, &model).unwrap();
        machined.validate().unwrap();
        let volume = machined.solid_volume(members[0]).unwrap();
        assert!((volume - expected).abs() < 1e-10, "{name}: {volume} {expected}");
    }
}

#[test]
fn painted_boards_keep_their_colors_around_the_holes() {
    let (mut model, members, _) = joined(three_screws());
    let face = |model: &Model| model.expand_entities(&BTreeSet::from([members[0]])).into_iter()
        .find(|id| model.faces.get(id).is_some_and(|f| f.vertices.iter().all(|v| model.vertices[v].position.x.abs() < 1e-9)))
        .unwrap();
    let outer = face(&model);
    model.face_colors.insert(outer, [200, 30, 40]);
    let result = model.evaluate_joinery();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_openings(&result.model, members[0], 0., &[0.04, 0.15, 0.26], 0.409, 0.008);
    assert_eq!(result.model.face_colors.get(&face(&result.model)), Some(&[200, 30, 40]));
}

#[test]
fn projects_saved_before_screw_joints_keep_loading() {
    let old = r#"{"kind":"Dowel","depth_axis":0,"width_axis":1,"pocket_count":2}"#;
    let settings: JointSettings = serde_json::from_str(old).unwrap();
    assert!(settings.valid());
    assert_eq!((settings.kind, settings.pocket_count), (JointKind::Dowel, 2));

    let (model, members, id) = joined(JointSettings { screw_length: 0.035, ..three_screws() });
    let saved = serde_json::to_string(&Document { model: model.clone(), ..Default::default() }).unwrap();
    let restored = Document::from_json(&saved).unwrap().model;
    assert_eq!(restored.connections[&id], model.connections[&id]);
    let volume = |model: &Model| model.evaluate_joinery().model.solid_volume(members[0]).unwrap();
    assert!((volume(&restored) - volume(&model)).abs() < 1e-12);
}
