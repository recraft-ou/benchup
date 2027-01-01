//! Tests for the chain tools (`ops_chain.rs`).
use super::*;
use serde_json::{Value, json};

fn run(model: &mut Model, name: &str, args: Value) -> ToolOutcome {
    execute(model, &Call::new("t", name, args), &mut ToolEnv::default())
}
fn ok(model: &mut Model, name: &str, args: Value) -> Value {
    let outcome = run(model, name, args);
    assert!(outcome.ok, "{name} failed: {}", outcome.result);
    outcome.result
}
fn err(model: &mut Model, name: &str, args: Value) -> String {
    let before = model.clone();
    let outcome = run(model, name, args);
    assert!(!outcome.ok, "{name} unexpectedly succeeded: {}", outcome.result);
    assert_eq!(*model, before);
    outcome.result.to_string()
}
fn trial(model: &mut Model) -> u64 {
    ok(model, "add_chain", json!({"start_mm": [-2700, 0, 0], "end_mm": [2700, 0, 0], "height_mm": 2225}))["created"][0].as_u64().unwrap()
}

#[test]
fn chains_are_added_listed_and_changed() {
    let mut m = Model::default();
    assert!(ok(&mut m, "get_scene", json!({})).get("guides").is_none());
    let id = trial(&mut m);
    let line = m.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
    let scene = ok(&mut m, "get_scene", json!({"sections": ["guides"]}));
    assert_eq!(scene["guides"][0], json!({"id": id, "kind": "chain", "start_mm": [-2700., 0., 0.], "end_mm": [2700., 0., 0.],
        "top_mm": [0., 0., 2225.], "width_mm": 5400., "height_mm": 2225., "load": "even", "ridge_percent": 0., "one_side_lighter": false, "marks": true,
        "outward_push_percent": 30.3, "foot_angles_degrees": [58.8, 58.8]}));
    assert_eq!(scene["guides"][1], json!({"id": line, "kind": "line", "origin_mm": [0., 0., 0.], "direction": [1., 0., 0.]}));
    let r = ok(&mut m, "set_chain", json!({"id": id, "height_mm": 2000, "load": "own_weight", "ridge_percent": 25}));
    assert_eq!((&r["modified"], &r["height_mm"], &r["load"], &r["ridge_percent"]), (&json!([id]), &json!(2000.), &json!("own_weight"), &json!(25.)));
    assert_eq!(r["start_mm"], json!([-2700., 0., 0.]));
    // What was left out stays.
    let r = ok(&mut m, "set_chain", json!({"id": id, "marks": false}));
    assert_eq!((&r["load"], &r["height_mm"], &r["marks"]), (&json!("own_weight"), &json!(2000.), &json!(false)));
    assert!(err(&mut m, "set_chain", json!({"id": line, "height_mm": 1})).contains("not a chain"));
}

#[test]
fn bad_chains_are_refused() {
    let mut m = Model::default();
    for (end, height, ridge) in [([0, 0, 0], 100, 0), ([0, 0, 500], 100, 0), ([500, 0, 0], 0, 0), ([500, 0, 0], 100, 101), ([500, 0, 0], 100, -1)] {
        err(&mut m, "add_chain", json!({"start_mm": [0, 0, 0], "end_mm": end, "height_mm": height, "ridge_percent": ridge}));
    }
}

#[test]
fn a_chain_is_measured_against_timbers() {
    let mut m = Model::default();
    let id = trial(&mut m);
    // In front of the chain, as when it was drawn on the face of the frame.
    let mut board = |name: &str, origin: [f64; 3], size: [f64; 3]| ok(&mut m, "create_board", json!({"name": name, "origin_mm": origin, "size_mm": size}))["created"][0].as_u64().unwrap();
    let collar = board("Collar", [-1350., 0., 2125.], [2700., 150., 200.]);
    let whole = board("Wall", [-3000., 0., -10.], [6000., 100., 3000.]);
    let r = ok(&mut m, "measure_chain", json!({"id": id, "parts": [whole]}));
    assert_eq!((&r["inside_percent"], &r["furthest_mm"]), (&json!(100.), &json!(0.)));
    let r = ok(&mut m, "measure_chain", json!({"id": id, "parts": [collar]}));
    let inside = r["inside_percent"].as_f64().unwrap();
    assert!(inside > 10. && inside < 25., "{inside}");
    assert!(r["furthest_mm"].as_f64().unwrap() > 2000.);
    assert!(err(&mut m, "measure_chain", json!({"id": id, "parts": [collar, 9999]})).contains("9999"));
    assert!(err(&mut m, "measure_chain", json!({"id": collar, "parts": [collar]})).contains("not a chain"));
}

#[test]
fn a_chain_inside_a_group_is_changed_there() {
    let mut m = Model::default();
    let id = trial(&mut m);
    let board = ok(&mut m, "create_board", json!({"name": "Post", "origin_mm": [0, 0, 0], "size_mm": [100, 100, 900]}))["created"][0].as_u64().unwrap();
    ok(&mut m, "group", json!({"ids": [id, board], "name": "Bent", "component": false}));
    // Grouping renews ids; the scene tells the new one.
    let id = ok(&mut m, "get_scene", json!({}))["guides"][0]["id"].as_u64().unwrap();
    ok(&mut m, "set_chain", json!({"id": id, "height_mm": 1500}));
    assert!((m.guides[&id].chain_height().unwrap() - 1.5).abs() < 1e-9);
    assert!(m.edit_path().is_empty());
    m.validate().unwrap();
}

fn bent(m: &mut Model) -> u64 {
    for (name, points) in [("Left", [[-2620, -60], [80, 3540], [-80, 3660], [-2780, 60]]), ("Right", [[2620, -60], [-80, 3540], [80, 3660], [2780, 60]]), ("Collar", [[-1000, 2135], [1000, 2135], [1000, 2315], [-1000, 2315]])] {
        ok(m, "create_profile_board", json!({"name": name, "plane": "xz", "origin_mm": [0, 0, 0], "points": points, "thickness_mm": 150}));
    }
    trial(m)
}

#[test]
fn the_agent_places_the_same_timbers_as_the_app() {
    let mut m = Model::default();
    let id = bent(&mut m);
    let clean = m.clone();
    let r = ok(&mut m, "add_chain_brace", json!({"id": id, "at_mm": [900, 0, 1978], "slope": "3:4:5", "width_mm": 100, "depth_mm": 150}));
    assert_eq!((&r["slope"], &r["degrees"], r["between"].as_array().unwrap().len()), (&json!("3:4:5"), &json!(36.9), 2));
    assert!(r["others"].as_array().unwrap().iter().any(|o| o["slope"] == "best"), "{r}");
    let mut direct = clean.clone();
    let found = direct.chain_braces(id, DVec3::new(0.9, 0., 1.978), None, 0.15).unwrap();
    let brace = found.iter().find(|p| p.slope.name() == Some("3:4:5")).unwrap();
    direct.add_chain_brace(id, brace, None, 0.1, 0.15, true).unwrap();
    assert_eq!(m, direct);
    let mut m = clean.clone();
    assert!(err(&mut m, "add_chain_brace", json!({"id": id, "at_mm": [0, 0, 2225], "width_mm": 100, "depth_mm": 150})).contains("free"));
    assert!(err(&mut m, "add_chain_brace", json!({"id": id, "at_mm": [900, 0, 1978], "slope": "2:1", "width_mm": 100, "depth_mm": 150})).contains("3:4:5"));
    let r = ok(&mut m, "add_chain_timber", json!({"id": id, "from_mm": [-2700, 0, 0], "to_mm": [0, 0, 2225], "depth_mm": 200, "width_mm": 150}));
    assert_eq!(r["created"].as_array().unwrap().len(), 2);
    let r = ok(&mut m, "add_chain_timber", json!({"id": id, "from_mm": [-2700, 0, 0], "to_mm": [0, 0, 2225], "depth_mm": 200, "width_mm": 150, "mirror": false}));
    assert_eq!(r["created"].as_array().unwrap().len(), 1);
}

#[test]
fn the_agent_adds_a_row_of_knekts() {
    let mut m = Model::default();
    let mut parts = vec![];
    for y in [0, 2000] {
        // 175 deep around the line from (5000, 0) to the ridge at 4000, with a tail.
        parts.push(ok(&mut m, "create_profile_board", json!({"name": "Rafter", "plane": "xz", "origin_mm": [0, y - 75, 0],
            "points": [[0, 3888], [5400, -432], [5400, -208], [0, 4112]], "thickness_mm": 150}))["created"][0].clone());
        parts.push(ok(&mut m, "create_profile_board", json!({"name": "Tie beam", "plane": "xz", "origin_mm": [0, y - 100, 0],
            "points": [[0, -975], [4900, -975], [4900, -725], [0, -725]], "thickness_mm": 200}))["created"][0].clone());
    }
    parts.push(ok(&mut m, "create_profile_board", json!({"name": "Wall plate", "plane": "xz", "origin_mm": [0, -600, 0],
        "points": [[4900, -325], [5100, -325], [5100, -125], [4900, -125]], "thickness_mm": 3200}))["created"][0].clone());
    assert!(err(&mut m, "add_knekts", json!({"parts": parts, "inside_mm": 200})).contains("no room"));
    assert!(err(&mut m, "add_knekts", json!({"parts": parts[..2]})).contains("wall plate"));
    let r = ok(&mut m, "add_knekts", json!({"parts": parts, "tass_mm": [150, 140]}));
    let count = |key: &str| r[key].as_array().unwrap().len();
    assert_eq!(["knekts", "tassar", "rails", "pegs", "rafters", "tie_beams"].map(count), [2, 2, 1, 4, 2, 2]);
    assert_eq!(count("erased"), 4, "{r}");
    let all: Vec<u64> = m.objects.keys().copied().collect();
    let checked = ok(&mut m, "check_parts", json!({"a": all}));
    assert_eq!(checked["passed"], json!(true), "{checked}");
}

#[test]
fn a_measured_line_tells_its_ends_and_whether_it_is_marked() {
    let mut m = Model::default();
    let plain = m.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
    let line = benchup_core::ConstructionGuide {
        origin: DVec3::X * 3., direction: Some(DVec3::X), chain: None, lath: None, circle: None, start: Some(DVec3::ZERO), show_marks: true,
    };
    let id = m.insert_guide(line).unwrap();
    let entry = crate::scene::guide_json(&m, id).unwrap();
    assert_eq!((&entry["start_mm"], &entry["end_mm"], &entry["marks"]), (&json!([0., 0., 0.]), &json!([3000., 0., 0.]), &json!(true)));
    assert!(crate::scene::guide_json(&m, plain).unwrap().get("marks").is_none());
}
