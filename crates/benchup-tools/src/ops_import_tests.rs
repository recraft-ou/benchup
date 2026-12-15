//! Tests for import_model (`ops_import.rs`).
use super::*;
use serde_json::{Value, json};

fn run(model: &mut Model, env: &mut ToolEnv, name: &str, args: Value) -> ToolOutcome {
    execute(model, &Call::new("t", name, args), env)
}
fn ok(model: &mut Model, env: &mut ToolEnv, name: &str, args: Value) -> Value {
    let outcome = run(model, env, name, args);
    assert!(outcome.ok, "{name} failed: {}", outcome.result);
    outcome.result
}
fn err(model: &mut Model, env: &mut ToolEnv, name: &str, args: Value) -> Value {
    let before = model.clone();
    let outcome = run(model, env, name, args);
    assert!(!outcome.ok, "{name} unexpectedly succeeded: {}", outcome.result);
    assert_eq!(*model, before, "{name} must leave the model untouched on error");
    outcome.result
}
fn bounds_mm(model: &Model, id: u64) -> ([f64; 3], [f64; 3]) {
    let (lo, hi) = model.selection_bounds(&BTreeSet::from([id])).unwrap();
    let r = |v: DVec3| [scene::mm(v.x), scene::mm(v.y), scene::mm(v.z)];
    (r(lo), r(hi))
}
fn ids_of(result: &Value, key: &str) -> Vec<u64> {
    result[key].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect()
}

/// The six faces of an axis-aligned block, as quads.
fn block(lo: [f64; 3], hi: [f64; 3]) -> Vec<Value> {
    let p = |x: usize, y: usize, z: usize| [[lo[0], hi[0]][x], [lo[1], hi[1]][y], [lo[2], hi[2]][z]];
    vec![
        json!({"outer": [p(0, 0, 0), p(1, 0, 0), p(1, 1, 0), p(0, 1, 0)]}),
        json!({"outer": [p(0, 0, 1), p(0, 1, 1), p(1, 1, 1), p(1, 0, 1)]}),
        json!({"outer": [p(0, 0, 0), p(0, 0, 1), p(1, 0, 1), p(1, 0, 0)]}),
        json!({"outer": [p(0, 1, 0), p(1, 1, 0), p(1, 1, 1), p(0, 1, 1)]}),
        json!({"outer": [p(0, 0, 0), p(0, 1, 0), p(0, 1, 1), p(0, 0, 1)]}),
        json!({"outer": [p(1, 0, 0), p(1, 0, 1), p(1, 1, 1), p(1, 1, 0)]}),
    ]
}

#[test]
fn a_block_imports_as_one_closed_solid_at_its_own_coordinates() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Block", "faces": block([100., 200., 300.], [140., 260., 380.])}]}));
    let created = ids_of(&result, "created");
    assert_eq!(created.len(), 1);
    assert_eq!(result["groups"][0]["closed_solid"], json!(true));
    assert_eq!(result["tessellated"], json!(0));
    assert_eq!(model.objects[&created[0]].name, "Block");
    assert_eq!(bounds_mm(&model, created[0]), ([100., 200., 300.], [140., 260., 380.]));
    // it is a real board: a second import can be trimmed against it like any solid
    assert!((model.solid_volume(created[0]).unwrap() * 1.0e9 - 40. * 60. * 80.).abs() < 1.0e-3);
}

#[test]
fn offset_and_wrapper_name_apply() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let groups = json!([{"name": "A", "faces": block([0., 0., 0.], [10., 10., 10.])}, {"name": "B", "faces": block([20., 0., 0.], [30., 10., 10.])}]);
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": groups, "offset_mm": [0., 0., 500.], "name": "Pair"}));
    let created = ids_of(&result, "created");
    assert_eq!(created.len(), 1, "the wrapper is the only top-level object");
    assert_eq!(model.objects[&created[0]].name, "Pair");
    assert_eq!(bounds_mm(&model, created[0]), ([0., 0., 500.], [30., 10., 510.]));
    assert_eq!(model.objects.values().filter(|o| o.name == "A" || o.name == "B").count(), 2);
}

#[test]
fn corners_that_differ_by_less_than_a_nanometre_still_close_the_solid() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let mut faces = block([0., 0., 0.], [50., 50., 50.]);
    // the top face is written with corners 1e-7 mm off
    faces[1] = json!({"outer": [[1.0e-7, 0., 50.], [0., 50., 50.0000001], [50., 50., 50.], [50., 1.0e-7, 50.]]});
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Cube", "faces": faces}]}));
    assert_eq!(result["groups"][0]["closed_solid"], json!(true));
}

#[test]
fn an_open_shell_imports_but_is_not_reported_as_a_solid() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let mut faces = block([0., 0., 0.], [50., 50., 50.]);
    faces.pop();
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Open", "faces": faces}]}));
    assert_eq!(result["groups"][0]["closed_solid"], json!(false));
}

#[test]
fn a_face_with_a_hole_keeps_its_hole() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let plate = json!({"outer": [[0., 0., 0.], [100., 0., 0.], [100., 100., 0.], [0., 100., 0.]], "holes": [[[30., 30., 0.], [70., 30., 0.], [70., 70., 0.], [30., 70., 0.]]]});
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Plate", "faces": [plate]}]}));
    let created = ids_of(&result, "created");
    let object = &model.objects[&created[0]];
    let with_hole = object.entities.iter().filter_map(|id| model.faces.get(id)).filter(|f| f.holes.len() == 1).count();
    assert_eq!(with_hole, 1);
}

#[test]
fn a_warped_quad_is_split_into_triangles() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let warped = json!({"outer": [[0., 0., 0.], [100., 0., 0.], [100., 100., 10.], [0., 100., 0.]]});
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Warped", "faces": [warped]}]}));
    assert!(result["tessellated"].as_u64().unwrap() >= 1);
}

#[test]
fn degenerate_input_is_refused_and_changes_nothing() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let line = json!({"outer": [[0., 0., 0.], [50., 0., 0.], [100., 0., 0.]]});
    err(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Line", "faces": [line]}]}));
    let two = json!({"outer": [[0., 0., 0.], [50., 0., 0.], [0., 0., 0.]]});
    err(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Two", "faces": [two]}]}));
    err(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Far", "faces": [{"outer": [[0., 0., 0.], [1.0e9, 0., 0.], [0., 1., 0.]]}]}]}));
    err(&mut model, &mut env, "import_model", json!({}));
    err(&mut model, &mut env, "import_model", json!({"groups": [{"name": "x", "faces": block([0., 0., 0.], [1., 1., 1.])}], "model": {}}));
}

#[test]
fn replace_swaps_an_object_for_the_new_one_in_one_call() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let old = ok(&mut model, &mut env, "create_board", json!({"name": "Old", "origin_mm": [0, 0, 0], "size_mm": [10, 10, 10]}))["created"][0].as_u64().unwrap();
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "New", "faces": block([0., 0., 0.], [20., 20., 20.])}], "replace": [old]}));
    assert_eq!(ids_of(&result, "erased"), vec![old]);
    assert!(!model.objects.contains_key(&old));
    assert_eq!(model.objects.values().filter(|o| o.name == "New").count(), 1);
    // an unknown id fails before anything is imported
    err(&mut model, &mut env, "import_model", json!({"groups": [{"name": "New2", "faces": block([0., 0., 0.], [5., 5., 5.])}], "replace": [old]}));
}

#[test]
fn it_imports_into_the_open_group() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let frame = ok(&mut model, &mut env, "create_board", json!({"name": "Frame", "origin_mm": [0, 0, 0], "size_mm": [10, 10, 10]}))["created"][0].as_u64().unwrap();
    ok(&mut model, &mut env, "enter_object", json!({"id": frame}));
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Inside", "faces": block([100., 0., 0.], [110., 10., 10.])}]}));
    let created = ids_of(&result, "created")[0];
    assert_eq!(model.parent(created), Some(frame));
}

#[test]
fn a_notched_half_log_from_a_cad_kernel_imports_as_one_closed_solid() {
    // 42 planar faces of the double-ended half log, built with build123d (nurb-test/half_log_compare).
    let faces: Value = serde_json::from_str(include_str!("testdata/half_log_faces.json")).unwrap();
    assert_eq!(faces.as_array().unwrap().len(), 42);
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let result = ok(&mut model, &mut env, "import_model", json!({"groups": [{"name": "Half log", "faces": faces}]}));
    let created = ids_of(&result, "created");
    assert_eq!(result["groups"][0]["closed_solid"], json!(true));
    assert_eq!(result["tessellated"], json!(0));
    let (lo, hi) = bounds_mm(&model, created[0]);
    for (a, b) in lo.iter().chain(hi.iter()).zip([8363.4, -29864.9, 0., 8515.8, -26509.3, 110.]) {
        assert!((a - b).abs() < 1.0e-3, "{lo:?} {hi:?}");
    }
    assert!((model.solid_volume(created[0]).unwrap() * 1.0e9 - 50_087_306.).abs() < 100.);
}

fn write_json(dir: &std::path::Path, name: &str, content: &Value) -> String {
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_vec(content).unwrap()).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn path_reads_groups_from_a_file_and_still_honours_offset_and_replace() {
    let dir = tempfile::tempdir().unwrap();
    let file = write_json(dir.path(), "block.json", &json!({"groups": [{"name": "From file", "faces": block([0., 0., 0.], [40., 40., 40.])}]}));
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let result = ok(&mut model, &mut env, "import_model", json!({"path": file, "offset_mm": [1000., 0., 0.]}));
    let first = ids_of(&result, "created")[0];
    assert_eq!(model.objects[&first].name, "From file");
    assert_eq!(bounds_mm(&model, first), ([1000., 0., 0.], [1040., 40., 40.]));
    let again = ok(&mut model, &mut env, "import_model", json!({"path": file, "offset_mm": [1000., 0., 0.], "replace": [first]}));
    assert_eq!(ids_of(&again, "erased"), vec![first]);
    assert_eq!(model.objects.values().filter(|o| o.name == "From file").count(), 1);
}

#[test]
fn path_accepts_the_half_log_fixture_with_many_groups_in_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let faces: Value = serde_json::from_str(include_str!("testdata/half_log_faces.json")).unwrap();
    let file = write_json(dir.path(), "two.json", &json!({"groups": [
        {"name": "Half log A", "faces": faces.clone()},
        {"name": "Block", "faces": block([0., 0., 500.], [10., 10., 510.])}]}));
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let result = ok(&mut model, &mut env, "import_model", json!({"path": file}));
    assert_eq!(ids_of(&result, "created").len(), 2);
    assert!(result["groups"].as_array().unwrap().iter().all(|g| g["closed_solid"] == json!(true)));
}

#[test]
fn path_failures_leave_the_model_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    err(&mut model, &mut env, "import_model", json!({"path": "relative/file.json"}));
    err(&mut model, &mut env, "import_model", json!({"path": dir.path().join("missing.json").to_str().unwrap()}));
    err(&mut model, &mut env, "import_model", json!({"path": dir.path().to_str().unwrap()}));
    let bad = dir.path().join("bad.json");
    std::fs::write(&bad, b"{ not json").unwrap();
    err(&mut model, &mut env, "import_model", json!({"path": bad.to_str().unwrap()}));
    let unknown = write_json(dir.path(), "unknown.json", &json!({"groups": [], "oops": 1}));
    err(&mut model, &mut env, "import_model", json!({"path": unknown}));
    let ok_file = write_json(dir.path(), "ok.json", &json!({"groups": [{"name": "x", "faces": block([0., 0., 0.], [1., 1., 1.])}]}));
    err(&mut model, &mut env, "import_model", json!({"path": ok_file, "groups": [{"name": "y", "faces": block([0., 0., 0.], [1., 1., 1.])}]}));
}
