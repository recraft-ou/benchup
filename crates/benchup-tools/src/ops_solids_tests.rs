//! Tests for union, intersect, trim, split and mirror (`ops_solids.rs`).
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
fn board(model: &mut Model, env: &mut ToolEnv, name: &str, origin: [f64; 3], size: [f64; 3]) -> u64 {
    ok(model, env, "create_board", json!({"name": name, "origin_mm": origin, "size_mm": size}))["created"][0].as_u64().unwrap()
}
fn bounds_mm(model: &Model, id: u64) -> ([f64; 3], [f64; 3]) {
    let (lo, hi) = model.selection_bounds(&BTreeSet::from([id])).unwrap();
    let r = |v: DVec3| [scene::mm(v.x), scene::mm(v.y), scene::mm(v.z)];
    (r(lo), r(hi))
}
/// Volume in cubic millimetres.
fn volume_mm3(model: &Model, id: u64) -> f64 {
    model.solid_volume(id).unwrap() * 1.0e9
}
fn ids_of(result: &Value, key: &str) -> Vec<u64> {
    result[key].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect()
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0e-3 * b.abs().max(1.)
}

/// A 100 x 100 x 100 block and a 100 x 40 x 100 bar crossing its middle, sticking out 30 mm each side.
fn block_and_bar(model: &mut Model, env: &mut ToolEnv) -> (u64, u64) {
    let block = board(model, env, "Block", [0., 0., 0.], [100., 100., 100.]);
    let bar = board(model, env, "Bar", [-30., 30., 20.], [160., 40., 60.]);
    (block, bar)
}

#[test]
fn union_fuses_two_overlapping_solids_into_one() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let (block, bar) = block_and_bar(&mut model, &mut env);
    let result = ok(&mut model, &mut env, "union", json!({"a": block, "b": bar}));
    let created = ids_of(&result, "created");
    assert_eq!(created.len(), 1);
    assert_eq!(BTreeSet::from_iter(ids_of(&result, "erased")), BTreeSet::from([block, bar]));
    // 100^3 + 160*40*60 - the shared 100*40*60
    assert!(close(volume_mm3(&model, created[0]), 1.0e6 + 384_000. - 240_000.), "{}", volume_mm3(&model, created[0]));
    let (lo, hi) = bounds_mm(&model, created[0]);
    assert_eq!((lo, hi), ([-30., 0., 0.], [130., 100., 100.]));
}

#[test]
fn trim_cuts_the_cutter_out_of_a_and_keeps_the_cutter() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let (block, bar) = block_and_bar(&mut model, &mut env);
    let result = ok(&mut model, &mut env, "trim", json!({"a": block, "b": bar}));
    let created = ids_of(&result, "created");
    assert_eq!(created.len(), 1, "{result}");
    assert_eq!(ids_of(&result, "erased"), vec![block], "only a is replaced: {result}");
    assert!(model.objects.contains_key(&bar), "the cutter is kept");
    assert!(close(volume_mm3(&model, bar), 384_000.), "the cutter is unchanged");
    // The block loses the 100 x 40 x 60 it shared with the bar.
    assert!(close(volume_mm3(&model, created[0]), 1.0e6 - 240_000.), "{}", volume_mm3(&model, created[0]));
}

#[test]
fn intersect_keeps_only_the_shared_volume() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let (block, bar) = block_and_bar(&mut model, &mut env);
    let result = ok(&mut model, &mut env, "intersect", json!({"a": block, "b": bar}));
    let created = ids_of(&result, "created");
    assert_eq!(created.len(), 1);
    assert_eq!(BTreeSet::from_iter(ids_of(&result, "erased")), BTreeSet::from([block, bar]));
    assert!(close(volume_mm3(&model, created[0]), 240_000.));
    let (lo, hi) = bounds_mm(&model, created[0]);
    assert_eq!((lo, hi), ([0., 30., 20.], [100., 70., 80.]));
}

#[test]
fn split_returns_a_only_the_overlap_and_b_only() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let (block, bar) = block_and_bar(&mut model, &mut env);
    let result = ok(&mut model, &mut env, "split", json!({"a": block, "b": bar}));
    let created = ids_of(&result, "created");
    assert_eq!(created.len(), 3, "{result}");
    let mut volumes: Vec<f64> = created.iter().map(|id| volume_mm3(&model, *id)).collect();
    volumes.sort_by(f64::total_cmp);
    // a only 760 000, overlap 240 000, b only 144 000 (two 30 mm stubs, which are one object)
    assert!(close(volumes[0], 144_000.) && close(volumes[1], 240_000.) && close(volumes[2], 760_000.), "{volumes:?}");
    assert!(!model.objects.contains_key(&block) && !model.objects.contains_key(&bar));
}

#[test]
fn solids_that_do_not_overlap_fail_and_leave_the_model_alone() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let a = board(&mut model, &mut env, "A", [0., 0., 0.], [10., 10., 10.]);
    let b = board(&mut model, &mut env, "B", [50., 0., 0.], [10., 10., 10.]);
    for tool in ["intersect", "trim", "split"] {
        err(&mut model, &mut env, tool, json!({"a": a, "b": b}));
    }
    err(&mut model, &mut env, "union", json!({"a": a, "b": a}));
    err(&mut model, &mut env, "union", json!({"a": a, "b": 9999}));
}

#[test]
fn a_notch_is_the_upper_log_cut_out_of_the_lower_one() {
    // The use case: a lower log trimmed by an upper log laid through it leaves no gap.
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let lower = board(&mut model, &mut env, "Lower", [0., 0., 0.], [150., 3000., 200.]);
    let upper = board(&mut model, &mut env, "Upper", [-200., 0., 100.], [550., 150., 200.]);
    let result = ok(&mut model, &mut env, "trim", json!({"a": lower, "b": upper}));
    let notched = ids_of(&result, "created")[0];
    // Nothing of the lower log is left inside the upper one: the two only touch.
    err(&mut model, &mut env, "intersect", json!({"a": notched, "b": upper}));
    assert!(close(volume_mm3(&model, notched), 150. * 3000. * 200. - 150. * 150. * 100.));
}

#[test]
fn mirror_about_a_plane_moves_the_objects_across_it() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let a = board(&mut model, &mut env, "A", [10., 0., 0.], [20., 5., 7.]);
    let result = ok(&mut model, &mut env, "mirror", json!({"ids": [a], "axis": "x", "at_mm": 0}));
    assert_eq!(ids_of(&result, "modified"), vec![a]);
    assert_eq!(bounds_mm(&model, a), ([-30., 0., 0.], [-10., 5., 7.]));
}

#[test]
fn mirror_without_a_plane_stays_where_the_objects_are() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let a = board(&mut model, &mut env, "A", [10., 0., 0.], [20., 5., 7.]);
    ok(&mut model, &mut env, "mirror", json!({"ids": [a], "axis": "y"}));
    assert_eq!(bounds_mm(&model, a), ([10., 0., 0.], [30., 5., 7.]));
}

#[test]
fn mirror_copy_keeps_the_original_and_creates_the_mirror_image() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let a = board(&mut model, &mut env, "A", [10., 0., 0.], [20., 5., 7.]);
    let result = ok(&mut model, &mut env, "mirror", json!({"ids": [a], "axis": "x", "at_mm": 0, "copy": true}));
    let created = ids_of(&result, "created");
    assert_eq!(created.len(), 1);
    assert_eq!(bounds_mm(&model, a), ([10., 0., 0.], [30., 5., 7.]));
    assert_eq!(bounds_mm(&model, created[0]), ([-30., 0., 0.], [-10., 5., 7.]));
    assert!(close(volume_mm3(&model, created[0]), volume_mm3(&model, a)));
}

/// Two valid logs, one with a leaning-wall pocket (docs/known-issues/boolean-leaning-pocket.md). Welding used to
/// leave zero-area spike polygons along the cut line, so every boolean on them failed with "cannot form a valid closed solid".
fn leaning_pocket_logs(model: &mut Model, env: &mut ToolEnv) -> (u64, u64) {
    let mut ids = vec![];
    for (name, source) in [
        ("lower_log", include_str!("../../../docs/known-issues/boolean-leaning-pocket/lower_log.jsonl")),
        ("upper_log", include_str!("../../../docs/known-issues/boolean-leaning-pocket/upper_log.jsonl")),
    ] {
        let calls: Vec<Value> = source.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect();
        ok(model, env, "draw_polyline", calls[0]["arguments"].clone());
        let loose = ok(model, env, "get_scene", json!({"sections": ["loose_geometry"]}));
        let loose = &loose["loose_geometry"];
        let members: Vec<u64> = ["edge_ids", "face_ids"].iter().flat_map(|k| ids_of(loose, k)).collect();
        let group = ok(model, env, "group", json!({"ids": members, "name": name, "component": false}))["created"][0].as_u64().unwrap();
        ok(model, env, "enter_object", json!({"id": group}));
        for call in &calls[1..] {
            ok(model, env, "draw_polyline", call["arguments"].clone());
        }
        ok(model, env, "exit_to_root", json!({}));
        ids.push(group);
    }
    (ids[0], ids[1])
}

#[test]
fn booleans_work_on_leaning_walls_with_a_pocket() {
    let (mut base, mut env) = (Model::default(), ToolEnv::default());
    let (lower, upper) = leaning_pocket_logs(&mut base, &mut env);
    let (v_lower, v_upper) = (volume_mm3(&base, lower), volume_mm3(&base, upper));
    let overlap = {
        let mut model = base.clone();
        let created = ids_of(&ok(&mut model, &mut env, "intersect", json!({"a": lower, "b": upper})), "created");
        volume_mm3(&model, created[0])
    };
    assert!(overlap > 0.);
    let mut model = base.clone();
    let trimmed = ids_of(&ok(&mut model, &mut env, "trim", json!({"a": lower, "b": upper})), "created");
    assert!(close(volume_mm3(&model, trimmed[0]), v_lower - overlap), "trim volume");
    let mut model = base.clone();
    let united = ids_of(&ok(&mut model, &mut env, "union", json!({"a": lower, "b": upper})), "created");
    assert!(close(volume_mm3(&model, united[0]), v_lower + v_upper - overlap), "union volume");
    let mut model = base.clone();
    let parts = ids_of(&ok(&mut model, &mut env, "split", json!({"a": lower, "b": upper})), "created");
    let total: f64 = parts.iter().map(|id| volume_mm3(&model, *id)).sum();
    assert!(close(total, v_lower + v_upper - overlap), "split pieces add up to the union");
}

#[test]
fn split_by_plane_cuts_crossing_solids_and_skips_the_rest() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let beam = board(&mut model, &mut env, "Beam", [0., 0., 0.], [1000., 100., 50.]);
    let post = board(&mut model, &mut env, "Post", [0., 200., 0.], [100., 100., 800.]);
    let result = ok(&mut model, &mut env, "split_by_plane", json!({"ids": [beam, post], "axis": "x", "at_mm": 400}));
    let pieces = result["pieces"].as_array().unwrap();
    assert_eq!(pieces.len(), 1, "only the beam crosses x = 400");
    assert_eq!(result["skipped"].as_array().unwrap().len(), 1);
    let (below, above) = (pieces[0]["below"].as_u64().unwrap(), pieces[0]["above"].as_u64().unwrap());
    assert_eq!(bounds_mm(&model, below), ([0., 0., 0.], [400., 100., 50.]));
    assert_eq!(bounds_mm(&model, above), ([400., 0., 0.], [1000., 100., 50.]));
    assert!(close(volume_mm3(&model, below) + volume_mm3(&model, above), 1000. * 100. * 50.));
    assert!(!model.objects.contains_key(&beam) && model.objects.contains_key(&post));
    assert_eq!(model.objects[&below].name, "Beam");
    assert_eq!(model.objects[&above].name, "Beam");
    assert_eq!(model.objects.len(), 3, "no cutter boxes left behind");
}

#[test]
fn split_by_plane_fails_when_nothing_is_crossed_and_leaves_the_model_alone() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let beam = board(&mut model, &mut env, "Beam", [0., 0., 0.], [1000., 100., 50.]);
    err(&mut model, &mut env, "split_by_plane", json!({"ids": [beam], "axis": "x", "at_mm": 1500}));
}

#[test]
fn split_by_plane_cuts_on_a_tilted_plane_given_by_three_points() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let beam = board(&mut model, &mut env, "Beam", [0., 0., 0.], [1000., 100., 50.]);
    // The plane x - 2z = 400 (parallel to y); its right-hand normal is (-1, 0, 2) / sqrt 5.
    let points = json!([[400., 0., 0.], [500., 0., 50.], [400., 100., 0.]]);
    let result = ok(&mut model, &mut env, "split_by_plane", json!({"ids": [beam], "points_mm": points}));
    let n = result["plane"]["normal"].as_array().unwrap();
    assert!(close(n[0].as_f64().unwrap(), -0.447214) && close(n[2].as_f64().unwrap(), 0.894427));
    let piece = &result["pieces"][0];
    let (below, above) = (piece["below"].as_u64().unwrap(), piece["above"].as_u64().unwrap());
    assert!(close(volume_mm3(&model, below), 2_750_000.), "x > 400 + 2z side");
    assert!(close(volume_mm3(&model, above), 2_250_000.));
    assert_eq!(model.objects.len(), 2, "no cutter boxes left behind");
}

#[test]
fn split_by_plane_keep_leaves_one_side_only() {
    for (keep, volume) in [("above", 2_250_000.), ("below", 2_750_000.)] {
        let (mut model, mut env) = (Model::default(), ToolEnv::default());
        let beam = board(&mut model, &mut env, "Beam", [0., 0., 0.], [1000., 100., 50.]);
        let points = json!([[400., 0., 0.], [500., 0., 50.], [400., 100., 0.]]);
        let result = ok(&mut model, &mut env, "split_by_plane", json!({"ids": [beam], "points_mm": points, "keep": keep}));
        let piece = &result["pieces"][0];
        let other = if keep == "above" { "below" } else { "above" };
        assert!(piece[other].is_null());
        let kept = piece[keep].as_u64().unwrap();
        assert!(close(volume_mm3(&model, kept), volume));
        assert_eq!(model.objects.len(), 1, "only the kept piece remains");
        assert_eq!(model.objects[&kept].name, "Beam");
    }
}

#[test]
fn split_by_plane_rejects_ambiguous_or_degenerate_planes() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let beam = board(&mut model, &mut env, "Beam", [0., 0., 0.], [1000., 100., 50.]);
    err(&mut model, &mut env, "split_by_plane", json!({"ids": [beam], "points_mm": [[0., 0., 0.], [1., 0., 0.], [2., 0., 0.]]}));
    err(&mut model, &mut env, "split_by_plane", json!({"ids": [beam]}));
    err(&mut model, &mut env, "split_by_plane", json!({"ids": [beam], "axis": "x", "at_mm": 400, "points_mm": [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]}));
}

#[test]
fn booleans_leave_no_straight_run_vertices_and_the_cleaner_removes_them_from_a_drawn_path() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let (block, bar) = block_and_bar(&mut model, &mut env);
    let fused = ok(&mut model, &mut env, "union", json!({"a": block, "b": bar}))["created"][0].as_u64().unwrap();
    let vertices = ok(&mut model, &mut env, "get_vertices", json!({"id": fused}));
    assert_eq!(vertices["straight_run_count"], 0, "{vertices}");
    assert_eq!(vertices["vertex_count"], 24, "a cross-shaped union has 24 corners");
    assert!(err(&mut model, &mut env, "get_vertices", json!({"id": 424242})).to_string().contains("424242"));

    let path = ok(&mut model, &mut env, "draw_polyline", json!({"points_mm": [[0, 500, 0], [100, 500, 0], [200, 500, 0]], "close": false}));
    let edges = ids_of(&path, "created");
    let cleaned = ok(&mut model, &mut env, "clean_aligned_vertices", json!({"ids": edges}));
    assert_eq!(cleaned["removed"], 1, "{cleaned}");
    let again = ok(&mut model, &mut env, "clean_aligned_vertices", json!({"ids": [fused]}));
    assert_eq!(again["removed"], 0, "{again}");
}

#[test]
fn weld_vertices_collapses_a_protruding_triangle_and_refuses_to_distort_a_solid() {
    let (mut model, mut env) = (Model::default(), ToolEnv::default());
    let cube = board(&mut model, &mut env, "Cube", [0., 0., 0.], [100., 100., 100.]);
    ok(&mut model, &mut env, "enter_object", json!({"id": cube}));
    let drawn = ok(&mut model, &mut env, "draw_polyline", json!({"points_mm": [[20, 50, 100], [60, 50, 100], [40, 50, 140]], "close": true}));
    ok(&mut model, &mut env, "exit_to_root", json!({}));
    assert_eq!(drawn["face_ids"].as_array().unwrap().len(), 1);
    let listed = ok(&mut model, &mut env, "get_vertices", json!({"id": cube}));
    let id_at = |at: [f64; 3]| listed["vertices"].as_array().unwrap().iter().find(|v| v["position_mm"] == json!(at)).unwrap()["id"].as_u64().unwrap();
    let (base, apex, corner) = (id_at([20., 50., 100.]), id_at([40., 50., 140.]), id_at([0., 0., 0.]));

    err(&mut model, &mut env, "weld_vertices", json!({"ids": [cube], "pairs": [[corner, base]]}));
    let welded = ok(&mut model, &mut env, "weld_vertices", json!({"ids": [cube], "pairs": [[apex, base]]}));
    assert_eq!((welded["welded"].as_u64(), welded["faces_removed"].as_u64(), welded["edges_removed"].as_u64()), (Some(1), Some(1), Some(2)), "{welded}");
    // The triangle's base stays behind as an edge on the top face; the cube keeps its six faces.
    assert_eq!(ok(&mut model, &mut env, "get_object", json!({"id": cube}))["faces"].as_array().unwrap().len(), 6);
    err(&mut model, &mut env, "weld_vertices", json!({"ids": [cube], "tolerance_mm": 50}));
}
