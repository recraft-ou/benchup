//! Tests for check_parts and set_hidden (`ops_parts.rs`) and the material fields of import_model.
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
fn err(model: &mut Model, env: &mut ToolEnv, name: &str, args: Value) -> String {
    let before = model.clone();
    let outcome = run(model, env, name, args);
    assert!(!outcome.ok, "{name} unexpectedly succeeded: {}", outcome.result);
    assert_eq!(*model, before, "{name} must leave the model untouched on error");
    outcome.result.to_string()
}
fn board(model: &mut Model, env: &mut ToolEnv, name: &str, origin: [f64; 3], size: [f64; 3]) -> u64 {
    ok(model, env, "create_board", json!({"name": name, "origin_mm": origin, "size_mm": size}))["created"][0].as_u64().unwrap()
}
fn near(value: &Value, expected: f64, tolerance: f64) -> bool {
    (value.as_f64().unwrap() - expected).abs() <= tolerance
}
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

// ---------------------------------------------------------------- check_parts

#[test]
fn check_parts_measures_an_overlap() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let b = board(&mut m, &mut e, "B", [90., 0., 0.], [100., 100., 100.]);
    let before = m.clone();
    let r = ok(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [b]}));
    assert_eq!(m, before, "a check changes nothing");
    assert_eq!(r["passed"], json!(false));
    assert_eq!(r["counts"]["overlaps"], json!(1));
    let o = &r["overlaps"][0];
    assert_eq!((&o["a"], &o["b"]), (&json!(a), &json!(b)));
    assert!(near(&o["volume_mm3"], 100_000., 1.), "{o}");
    // 10 x 100 x 100: twice the volume over the whole surface of 24000 mm2
    assert!(near(&o["thickness_mm"], 200_000. / 24_000., 0.01), "{o}");
    assert_eq!(o["bounds_mm"]["min"], json!([90., 0., 0.]));
    assert_eq!(o["bounds_mm"]["max"], json!([100., 100., 100.]));
}

#[test]
fn check_parts_tells_touching_from_rounding_errors_and_real_overlaps() {
    for (shift, kind) in [(0., "touching"), (-0.02, "touching"), (0.02, "touching"), (-0.1, "overlaps")] {
        let (mut m, mut e) = (Model::default(), ToolEnv::default());
        let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
        let b = board(&mut m, &mut e, "B", [100. + shift, 0., 0.], [100., 100., 100.]);
        let r = ok(&mut m, &mut e, "check_parts", json!({"a": [a, b]}));
        assert_eq!(r["counts"][kind], json!(1), "shift {shift}: {r}");
        assert_eq!(r["passed"], json!(kind == "touching"), "shift {shift}: {r}");
    }
}

#[test]
fn check_parts_reports_gaps_and_parts_that_touch_nothing() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let b = board(&mut m, &mut e, "B", [103., 0., 0.], [100., 100., 100.]);
    // diagonal from an edge of A: 3 mm in x and 4 mm in y
    let c = board(&mut m, &mut e, "C", [-53., -54., 0.], [50., 50., 100.]);
    let quiet = ok(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [b, c]}));
    assert_eq!(quiet["counts"]["gaps"], json!(0));
    assert_eq!(quiet["alone"][0]["id"], json!(a));
    let r = ok(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [b, c], "gap_mm": 6}));
    assert_eq!(r["counts"]["gaps"], json!(2), "{r}");
    assert!(near(&r["gaps"][0]["distance_mm"], 3., 1e-3), "{r}");
    assert!(near(&r["gaps"][1]["distance_mm"], 5., 1e-3), "{r}");
    assert_eq!(r["passed"], json!(true), "a gap is not an error");
}

#[test]
fn check_parts_accepts_a_notched_part_around_another() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let lower = board(&mut m, &mut e, "Lower", [0., 0., 0.], [1000., 100., 100.]);
    let upper = board(&mut m, &mut e, "Upper", [400., -200., 50.], [100., 500., 100.]);
    let lower = ok(&mut m, &mut e, "trim", json!({"a": lower, "b": upper}))["created"][0].as_u64().unwrap();
    let r = ok(&mut m, &mut e, "check_parts", json!({"a": [lower], "b": [upper]}));
    assert_eq!((&r["counts"]["overlaps"], &r["counts"]["touching"]), (&json!(0), &json!(1)), "{r}");
}

#[test]
fn check_parts_finds_a_part_that_lies_wholly_inside_another() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "Outer", [0., 0., 0.], [100., 100., 100.]);
    let b = board(&mut m, &mut e, "Inner", [40., 40., 40.], [20., 20., 20.]);
    let r = ok(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [b]}));
    assert!(near(&r["overlaps"][0]["volume_mm3"], 8000., 0.1), "{r}");
}

#[test]
fn check_parts_expands_groups_and_checks_every_pair_once() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let ids: Vec<u64> = (0..3).map(|i| board(&mut m, &mut e, &format!("P{i}"), [i as f64 * 50., 0., 0.], [50., 50., 50.])).collect();
    let g = ok(&mut m, &mut e, "group", json!({"ids": ids, "component": false, "name": "Row"}))["created"][0].as_u64().unwrap();
    // the same group on both sides: two contacts, no part against itself
    let r = ok(&mut m, &mut e, "check_parts", json!({"a": [g], "b": [g]}));
    assert_eq!((&r["parts"]["a"], &r["counts"]["touching"], &r["counts"]["overlaps"]), (&json!(3), &json!(2), &json!(0)), "{r}");
    assert_eq!(ok(&mut m, &mut e, "check_parts", json!({"a": [g]}))["counts"]["touching"], json!(2));
}

#[test]
fn check_parts_includes_hidden_parts_and_says_so() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let b = board(&mut m, &mut e, "B", [90., 0., 0.], [100., 100., 100.]);
    m.hidden.insert(b);
    let r = ok(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [b]}));
    assert_eq!(r["overlaps"][0]["hidden"], json!(true), "{r}");
}

#[test]
fn check_parts_lists_pictures_and_open_solids_as_skipped() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let mut open = block([100., 0., 0.], [200., 100., 100.]);
    open.pop();
    let open = ok(&mut m, &mut e, "import_model", json!({"groups": [{"name": "Open", "faces": open}]}))["created"][0].as_u64().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.png");
    image::RgbImage::from_pixel(4, 4, image::Rgb([9, 9, 9])).save(&path).unwrap();
    let picture = ok(&mut m, &mut e, "add_image", json!({"path": path, "view": "front", "origin_mm": [0, 0, 0], "width_mm": 50}))["created"][0].as_u64().unwrap();
    let r = ok(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [open, picture]}));
    let skipped: Vec<u64> = r["skipped"].as_array().unwrap().iter().map(|s| s["id"].as_u64().unwrap()).collect();
    assert_eq!(skipped, vec![open, picture], "{r}");
    assert!(r["skipped"][1]["reason"].as_str().unwrap().contains("picture"), "{r}");
    assert_eq!(r["passed"], json!(false), "something was not checked");
    ok(&mut m, &mut e, "move", json!({"ids": [open, picture], "delta_mm": [500, 0, 0]}));
    let far = ok(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [open, picture]}));
    assert_eq!((&far["passed"], &far["skipped"]), (&json!(true), &json!([])), "too far away to matter: {far}");
}

#[test]
fn check_parts_takes_joints_as_cut() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let side = board(&mut m, &mut e, "Side", [0., 0., 0.], [20., 300., 600.]);
    let shelf = board(&mut m, &mut e, "Shelf", [10., 0., 300.], [400., 300., 20.]);
    let args = json!({"a": [shelf], "b": [side]});
    assert_eq!(ok(&mut m, &mut e, "check_parts", args.clone())["counts"]["overlaps"], json!(1));
    ok(&mut m, &mut e, "add_joint", json!({"a": shelf, "b": side, "kind": "tongue_groove"}));
    let r = ok(&mut m, &mut e, "check_parts", args);
    assert_eq!(r["counts"]["overlaps"], json!(0), "{r}");
}

#[test]
fn check_parts_reports_what_the_time_limit_left_out() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let b = board(&mut m, &mut e, "B", [90., 0., 0.], [100., 100., 100.]);
    let r = parts::check(&m, &serde_json::from_value(json!({"a": [a], "b": [b]})).unwrap(), &|| true).map_err(|f| f.error).unwrap().extra;
    assert_eq!(r["counts"]["unchecked_pairs"], json!(1));
    assert_eq!(r["passed"], json!(false));
    assert!(!r.contains_key("alone"), "nobody can be called alone while pairs are unchecked");
}

#[test]
fn check_parts_refuses_bad_input() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    err(&mut m, &mut e, "check_parts", json!({"a": [999]}));
    err(&mut m, &mut e, "check_parts", json!({"a": [a]}));
    err(&mut m, &mut e, "check_parts", json!({"a": [a], "b": []}));
    err(&mut m, &mut e, "check_parts", json!({"a": [a], "b": [a], "tolerance_mm": -1}));
}

// ---------------------------------------------------------------- set_hidden

#[test]
fn set_hidden_hides_and_shows_parts_at_any_level() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let ids: Vec<u64> = (0..2).map(|i| board(&mut m, &mut e, &format!("P{i}"), [i as f64 * 50., 0., 0.], [50., 50., 50.])).collect();
    let g = ok(&mut m, &mut e, "group", json!({"ids": ids, "component": false, "name": "Row"}));
    let part = g["members"][0]["id"].as_u64().unwrap();
    m.locked.insert(part);
    let outcome = run(&mut m, &mut e, "set_hidden", json!({"ids": [part], "hidden": true}));
    assert!(outcome.ok && outcome.mutated, "{}", outcome.result);
    assert_eq!(outcome.result["modified"], json!([part]));
    assert!(m.is_hidden(part));
    let shown = ok(&mut m, &mut e, "set_hidden", json!({"ids": [part], "hidden": false}));
    assert_eq!(shown["modified"], json!([part]));
    assert!(!m.is_hidden(part));
    assert_eq!(ok(&mut m, &mut e, "set_hidden", json!({"ids": [part], "hidden": false}))["modified"], json!([]), "nothing changed");
}

#[test]
fn set_hidden_all_shows_everything_and_only_that() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let b = board(&mut m, &mut e, "B", [200., 0., 0.], [100., 100., 100.]);
    ok(&mut m, &mut e, "set_hidden", json!({"ids": [a, b], "hidden": true}));
    err(&mut m, &mut e, "set_hidden", json!({"all": true, "hidden": true}));
    err(&mut m, &mut e, "set_hidden", json!({"all": true, "ids": [a], "hidden": false}));
    err(&mut m, &mut e, "set_hidden", json!({"hidden": false}));
    assert_eq!(ok(&mut m, &mut e, "set_hidden", json!({"all": true, "hidden": false}))["modified"], json!([a, b]));
    assert!(m.hidden.is_empty());
}

#[test]
fn set_hidden_names_the_group_that_keeps_a_part_hidden() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let g = ok(&mut m, &mut e, "group", json!({"ids": [a], "component": false, "name": "G"}));
    let (group, part) = (g["created"][0].as_u64().unwrap(), g["members"][0]["id"].as_u64().unwrap());
    ok(&mut m, &mut e, "set_hidden", json!({"ids": [group, part], "hidden": true}));
    let r = ok(&mut m, &mut e, "set_hidden", json!({"ids": [part], "hidden": false}));
    assert_eq!(r["still_hidden"], json!([part]), "{r}");
}

#[test]
fn set_hidden_refuses_the_open_group_and_clears_the_selection() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    ok(&mut m, &mut e, "enter_object", json!({"id": a}));
    err(&mut m, &mut e, "set_hidden", json!({"ids": [a], "hidden": true}));
    ok(&mut m, &mut e, "exit_to_root", json!({}));
    ok(&mut m, &mut e, "select", json!({"ids": [a]}));
    ok(&mut m, &mut e, "set_hidden", json!({"ids": [a], "hidden": true}));
    assert!(e.selection.is_empty());
}

// ---------------------------------------------------------------- import_model fields

#[test]
fn import_sets_material_grain_and_tag_inside_a_chosen_group() {
    for wrapper in [None, Some("Trim")] {
        let (mut m, mut e) = (Model::default(), ToolEnv::default());
        let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
        let house = ok(&mut m, &mut e, "group", json!({"ids": [a], "component": false, "name": "House"}))["created"][0].as_u64().unwrap();
        let stock = ok(&mut m, &mut e, "create_stock_material", json!({"name": "Pine 1x4", "thickness_mm": 25.4, "width_mm": 101.6, "length_mm": 4000, "species": "pine"}))["material_id"].clone();
        let mut args = json!({"into": house, "materials": {"trim": stock}, "groups": [
            {"name": "One", "material": "trim", "tag": "Foder", "faces": block([0., -30., 0.], [500., -10., 100.])},
            {"name": "Two", "material": "trim", "grain": "z", "faces": block([600., -30., 0.], [900., -10., 100.])},
            {"name": "Bare", "faces": block([1000., -30., 0.], [1100., -10., 100.])}]});
        if let Some(name) = wrapper {
            args["name"] = json!(name);
        }
        ok(&mut m, &mut e, "import_model", args);
        assert_eq!(m.edit_context, None, "the designer's open group stays as it was");
        let part = |name: &str| m.objects.values().find(|o| o.name == name).unwrap();
        for name in ["One", "Two", "Bare"] {
            let mut top = part(name).id;
            while let Some(parent) = m.parent(top) {
                top = parent;
            }
            assert_eq!(top, house, "{name} lands inside the chosen group");
        }
        let id: MaterialId = serde_json::from_value(stock).unwrap();
        assert_eq!(part("One").stock_material_id, Some(id));
        assert!(m.stock_materials.contains_key(&id));
        assert!(part("One").world_grain_axis().unwrap().x.abs() > 0.99, "longest side by default");
        assert!(part("Two").world_grain_axis().unwrap().z.abs() > 0.99);
        assert_eq!(part("Bare").stock_material_id, None);
        assert_eq!(m.inherited_tag(part("One").id).unwrap().name, "Foder");
        assert!(m.inherited_tag(part("Two").id).is_none());
    }
}

#[test]
fn import_replaces_parts_inside_the_chosen_group_and_reuses_a_tag() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "Old", [0., 0., 0.], [100., 100., 100.]);
    ok(&mut m, &mut e, "tag", json!({"ids": [a], "tag": "Trim"}));
    let g = ok(&mut m, &mut e, "group", json!({"ids": [a], "component": false, "name": "House"}));
    let (house, old) = (g["created"][0].as_u64().unwrap(), g["members"][0]["id"].as_u64().unwrap());
    ok(&mut m, &mut e, "import_model", json!({"into": house, "replace": [old], "groups": [{"name": "New", "tag": "trim", "faces": block([0., 0., 0.], [50., 50., 50.])}]}));
    let names: Vec<_> = m.objects.values().map(|o| o.name.as_str()).collect();
    assert!(names.contains(&"New") && !names.contains(&"Old"), "{names:?}");
    assert_eq!(m.tags.len(), 1);
}

#[test]
fn import_reads_the_part_fields_from_a_file() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.json");
    std::fs::write(&path, json!({"groups": [{"name": "P", "material": "x", "faces": block([0., 0., 0.], [50., 20., 20.])}]}).to_string()).unwrap();
    let stock = ok(&mut m, &mut e, "create_stock_material", json!({"name": "S", "thickness_mm": 20, "width_mm": 20, "length_mm": 1000}))["material_id"].clone();
    let r = ok(&mut m, &mut e, "import_model", json!({"path": path, "materials": {"x": stock}}));
    assert_eq!(r["groups"][0]["material"]["name"], json!("S"), "{r}");
}

#[test]
fn import_refuses_unknown_materials_and_unusable_targets() {
    let (mut m, mut e) = (Model::default(), ToolEnv::default());
    let a = board(&mut m, &mut e, "A", [0., 0., 0.], [100., 100., 100.]);
    let house = ok(&mut m, &mut e, "group", json!({"ids": [a], "component": false, "name": "House"}))["created"][0].as_u64().unwrap();
    let groups = |material: Option<&str>| {
        let mut g = json!({"name": "P", "faces": block([200., 0., 0.], [250., 20., 20.])});
        if let Some(material) = material {
            g["material"] = json!(material);
        }
        json!([g])
    };
    let text = err(&mut m, &mut e, "import_model", json!({"groups": groups(Some("trm")), "materials": {}}));
    assert!(text.contains("trm"), "{text}");
    err(&mut m, &mut e, "import_model", json!({"groups": groups(Some("x")), "materials": {"x": "00000000-0000-0000-0000-000000000001"}}));
    err(&mut m, &mut e, "import_model", json!({"groups": groups(None), "into": 999}));
    m.hidden.insert(house);
    assert!(err(&mut m, &mut e, "import_model", json!({"groups": groups(None), "into": house})).contains("hidden"));
    m.hidden.clear();
    m.locked.insert(house);
    assert!(err(&mut m, &mut e, "import_model", json!({"groups": groups(None), "into": house})).contains("locked"));
}
