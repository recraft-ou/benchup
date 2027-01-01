//! Tests for the lath tools (`ops_lath.rs`).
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
fn made(result: &Value) -> u64 {
    result["created"][0].as_u64().unwrap()
}
fn near(value: &Value, expected: f64, within: f64) -> bool {
    (value.as_f64().unwrap() - expected).abs() < within
}
fn brace() -> Value {
    json!([[0, 0, 0], [400, 0, 180], [800, 0, 270], [1200, 0, 250], [1500, 0, 150]])
}

#[test]
fn laths_are_added_listed_and_changed() {
    let mut m = Model::default();
    let bow = ok(&mut m, "add_lath", json!({"start_mm": [0, 0, 0], "end_mm": [3000, 0, 0], "height_mm": 600}));
    assert!(near(&bow["tightest_radius_mm"], 1743.5, 1.), "{bow}");
    assert_eq!((&bow["shape"], &bow["top_mm"], &bow["width_mm"], &bow["height_mm"]), (&json!("bow"), &json!([1500., 0., 600.]), &json!(3000.), &json!(600.)));
    let pins = ok(&mut m, "add_lath", json!({"points_mm": brace(), "show_bend": true}));
    assert!(near(&pins["tightest_radius_mm"], 1030., 5.), "{pins}");
    let scene = ok(&mut m, "get_scene", json!({"sections": ["guides"]}));
    assert_eq!((&scene["guides"][0]["kind"], &scene["guides"][1]["shape"]), (&json!("lath"), &json!("pins")));
    assert_eq!(scene["guides"][1]["points_mm"][3], json!([1200., 0., 250.]));
    // Negative goes down, and moving one end keeps the height.
    let r = ok(&mut m, "set_lath", json!({"id": made(&bow), "height_mm": -300}));
    assert_eq!((&r["modified"], &r["top_mm"]), (&json!([made(&bow)]), &json!([1500., 0., -300.])));
    let r = ok(&mut m, "set_lath", json!({"id": made(&bow), "end_mm": [2000, 0, 0]}));
    assert_eq!(r["top_mm"], json!([1000., 0., -300.]));
    // Held, kept when something else changes, and freed.
    let r = ok(&mut m, "set_lath", json!({"id": made(&pins), "end_direction": [2, 0, 0]}));
    assert_eq!((&r["end_direction"], &r["show_bend"]), (&json!([1., 0., 0.]), &json!(true)));
    let r = ok(&mut m, "set_lath", json!({"id": made(&pins), "show_bend": false}));
    assert_eq!((&r["end_direction"], &r["show_bend"]), (&json!([1., 0., 0.]), &json!(false)));
    let r = ok(&mut m, "set_lath", json!({"id": made(&pins), "end_direction": "free"}));
    assert!(r.get("end_direction").is_none(), "{r}");
}

#[test]
fn a_bow_becomes_a_lath_around_pins_and_back() {
    let mut m = Model::default();
    let id = made(&ok(&mut m, "add_lath", json!({"start_mm": [0, 0, 0], "end_mm": [3000, 0, 0], "height_mm": 600})));
    assert_eq!(ok(&mut m, "set_lath", json!({"id": id, "points_mm": brace()}))["shape"], "pins");
    let r = ok(&mut m, "set_lath", json!({"id": id, "height_mm": 200}));
    assert_eq!((&r["shape"], &r["end_mm"]), (&json!("bow"), &json!([1500., 0., 150.])));
}

#[test]
fn pulling_pins_and_wood_around_it_are_measured() {
    let mut m = Model::default();
    let id = made(&ok(&mut m, "add_lath", json!({"points_mm": brace()})));
    let r = ok(&mut m, "measure_lath", json!({"id": id}));
    assert_eq!(r["pins"][0]["moves_without_mm"], Value::Null);
    for (i, moves) in [(1, 8.57), (2, 1.38), (3, 19.78)] { assert!(near(&r["pins"][i]["moves_without_mm"], moves, 0.1), "{r}"); }
    assert_eq!(r["tightest_at_mm"], json!([1200., 0., 250.]));
    let board = made(&ok(&mut m, "create_board", json!({"name": "Wall", "origin_mm": [-10, 50, -10], "size_mm": [2000, 20, 500]})));
    let r = ok(&mut m, "measure_lath", json!({"id": id, "parts": [board]}));
    assert_eq!((&r["inside_percent"], &r["furthest_mm"]), (&json!(100.), &json!(0.)));
    assert!(err(&mut m, "measure_lath", json!({"id": board})).contains("not a lath"));
    let straight = made(&ok(&mut m, "add_lath", json!({"points_mm": [[0, 0, 0], [0, 0, 500], [0, 0, 900]]})));
    assert_eq!(ok(&mut m, "measure_lath", json!({"id": straight}))["tightest_radius_mm"], Value::Null);
}

#[test]
fn bad_laths_are_refused_with_a_reason() {
    let mut m = Model::default();
    assert!(err(&mut m, "add_lath", json!({})).contains("either a bow or pins"));
    assert!(err(&mut m, "add_lath", json!({"points_mm": brace(), "height_mm": 100})).contains("either a bow or pins"));
    assert!(err(&mut m, "add_lath", json!({"start_mm": [0, 0, 0], "end_mm": [100, 0, 0], "height_mm": 60})).contains("half"));
    assert!(err(&mut m, "add_lath", json!({"points_mm": [[0, 0, 0], [500, 0, 300], [1000, 0, 0], [700, 40, 0]]})).contains("40 mm off"));
    assert!(err(&mut m, "add_lath", json!({"points_mm": [[0, 0, 0], [500, 0, 0], [500, 0, 0]]})).contains("apart"));
    // With a plane given, the points are put onto it.
    let r = ok(&mut m, "add_lath", json!({"points_mm": [[0, 0, 0], [500, 30, 300], [1000, 0, 0]], "plane_normal": [0, 1, 0]}));
    assert_eq!(r["points_mm"][1], json!([500., 0., 300.]));
    // Level ones and plumb ones have a side to bow to as well.
    let r = ok(&mut m, "add_lath", json!({"start_mm": [0, 0, 0], "end_mm": [1000, 0, 0], "height_mm": 100, "plane_normal": [0, 0, -1]}));
    assert_eq!(r["top_mm"], json!([500., 100., 0.]));
    ok(&mut m, "add_lath", json!({"start_mm": [0, 0, 0], "end_mm": [0, 0, 1000], "height_mm": 100}));
    err(&mut m, "set_lath", json!({"id": made(&r), "nonsense": 1}));
}

#[test]
fn a_lath_inside_a_group_is_changed_there() {
    let mut m = Model::default();
    let id = made(&ok(&mut m, "add_lath", json!({"points_mm": brace()})));
    let board = made(&ok(&mut m, "create_board", json!({"name": "Post", "origin_mm": [0, 0, 0], "size_mm": [100, 100, 900]})));
    ok(&mut m, "group", json!({"ids": [id, board], "name": "Bent", "component": false}));
    // Grouping renews ids; the scene tells the new one.
    let id = ok(&mut m, "get_scene", json!({}))["guides"][0]["id"].as_u64().unwrap();
    let r = ok(&mut m, "set_lath", json!({"id": id, "height_mm": 300}));
    assert_eq!(r["shape"], "bow");
    assert!(m.edit_context.is_none());
}
