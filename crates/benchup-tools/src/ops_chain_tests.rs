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
        "top_mm": [0., 0., 2225.], "width_mm": 5400., "height_mm": 2225., "load": "even", "ridge_percent": 0., "one_side_lighter": false, "marks": true}));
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
