use super::*;
use std::sync::{Arc, Mutex};
use crate::test_ui::ContextExt as _;

#[test]
fn live_catalog_batches_price_scoped_estimates_and_roll_back_on_failure() {
    let mut setup = Setup::paired();
    let calls = json!([
        {"tool": "set_stock_price", "arguments": {
            "name": "Oak", "thickness_mm": 18, "width_mm": 300, "length_mm": 1000,
            "price_per_piece": 5.6, "currency": "eur"
        }},
        {"tool": "set_finish_product", "arguments": {
            "name": "Clear varnish", "finish_type": "Varnish", "container_size": 0.75,
            "price_per_container": 9, "coverage_m2_per_container": 10
        }},
        {"tool": "create_board", "arguments": board("Shelf", 0.)},
        {"tool": "set_material", "arguments": {"ids": ["$3.created[0]"], "material_id": "$1.material_id"}},
        {"tool": "set_finish", "arguments": {"ids": ["$3.created[0]"], "varnish": {"product_id": "$2.product_id", "coats": 2}}},
        {"tool": "create_board", "arguments": board("Unpriced shelf", 1000.)},
        {"tool": "get_estimate", "arguments": {"ids": ["$3.created[0]"]}},
        {"tool": "get_estimate"}
    ]);
    let dry = setup.call("run_batch", json!({"dry_run": true, "calls": calls}));
    assert_eq!(dry["ok"], true, "{dry}");
    assert_eq!(dry["result"]["results"][6]["costs"]["subtotal"], 14.6);
    assert!(setup.app.general_settings.stock.wood.is_empty());
    assert!(setup.app.general_settings.stock.finishes.is_empty());
    assert!(setup.app.doc.model.objects.is_empty());

    let failed = setup.call("run_batch", json!({"calls": [
        calls[0].clone(), calls[1].clone(), calls[2].clone(),
        {"tool": "set_stock_price", "arguments": {"id": "$1.material_id", "price_per_piece": -1}}
    ]}));
    assert_eq!(failed["ok"], false, "{failed}");
    assert!(setup.app.general_settings.stock.wood.is_empty());
    assert!(setup.app.general_settings.stock.finishes.is_empty());
    assert!(setup.app.doc.model.objects.is_empty());

    let applied = setup.call("run_batch", json!({"calls": calls}));
    assert_eq!(applied["ok"], true, "{applied}");
    let results = &applied["result"]["results"];
    let price = &results[6]["costs"];
    assert_eq!(price["currency"], "EUR");
    assert_eq!(price["wood_subtotal"], 5.6);
    assert_eq!(price["finishing_subtotal"], 9.);
    assert_eq!(price["partial"], false);
    assert_eq!(results[7]["costs"]["partial"], true);
    let catalog = setup.call("list_stock_catalog", json!({}));
    assert_eq!(catalog["result"]["wood"][0]["id"], results[0]["material_id"]);
    assert_eq!(catalog["result"]["finishes"][0]["id"], results[1]["product_id"]);
    assert_eq!(catalog["result"]["finishes"][0]["coverage_m2_per_container"], 10.);

    let update = setup.call("set_stock_price", json!({"id": results[0]["material_id"], "price_per_piece": 8}));
    assert_eq!(update["ok"], true);
    assert_eq!(update["result"]["stock"]["width_mm"], 300.);
    let update = setup.call("set_finish_product", json!({
        "id": results[1]["product_id"], "price_per_container": 9, "coverage_m2_per_container": 0
    }));
    assert_eq!(update["ok"], true);
    let estimate = setup.call("get_estimate", json!({"ids": [results[2]["created"][0]]}));
    assert_eq!(estimate["result"]["costs"]["partial"], true);
    assert_eq!(estimate["result"]["costs"]["subtotal"], 8.);
    assert!(estimate["result"]["costs"]["finishing"][0]["amount"].is_null());
    assert_eq!(labels(&setup.app).len(), 1);
}

#[test]
fn a_recipe_material_can_be_priced_in_place() {
    let mut setup = Setup::paired();
    let material = benchup_core::MaterialId::new_v4();
    let product = benchup_core::MaterialId::new_v4();
    setup.app.time_estimates.varnish.enabled = true;
    setup.app.time_estimates.varnish.product_id = Some(product);
    let mut shelf = board("Shelf", 0.);
    shelf["material_id"] = json!(material);
    let reply = setup.call("run_batch", json!({"calls": [
        {"tool": "create_stock_material", "arguments": {
            "id": material, "name": "Oak", "thickness_mm": 18, "width_mm": 300, "length_mm": 1000
        }},
        {"tool": "create_board", "arguments": shelf},
        {"tool": "get_estimate"},
        {"tool": "set_stock_price", "arguments": {"id": material, "price_per_piece": 6}},
        {"tool": "set_finish_product", "arguments": {
            "id": product, "name": "Clear varnish", "finish_type": "Varnish",
            "price_per_container": 9, "coverage_m2_per_container": 10
        }},
        {"tool": "get_estimate"}
    ]}));
    assert_eq!(reply["ok"], true, "{reply}");
    let results = &reply["result"]["results"];
    assert_eq!(results[2]["costs"]["partial"], true);
    assert_eq!(results[3]["material_id"], json!(material));
    assert_eq!(results[5]["costs"]["partial"], false);
    assert_eq!(results[5]["costs"]["subtotal"], 15.);
}

/// Preferences as the app writes them, to restore in another app.
#[derive(Default)]
struct Storage(std::collections::BTreeMap<String, String>);

impl eframe::Storage for Storage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

impl Setup {
    /// Another app started from the preferences this one saves now.
    fn restarted(&mut self) -> BenchUpApp {
        let mut storage = Storage::default();
        self.app.persist_inspector_changes(&self.ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&self.ctx, Some(&storage));
        restored
    }

    /// Three 600 × 300 × 18 mm shelves cut from one priced plywood sheet.
    fn plywood_shelves(&mut self) -> Vec<u64> {
        let reply = self.call("run_batch", json!({"calls": [
            {"tool": "set_stock_price", "arguments": {
                "name": "Birch ply", "thickness_mm": 18, "width_mm": 1220, "length_mm": 2440,
                "price_per_piece": 40, "currency": "EUR"
            }},
            {"tool": "create_board", "arguments": board("Shelf", 0.)},
            {"tool": "create_board", "arguments": board("Shelf", 1000.)},
            {"tool": "create_board", "arguments": board("Shelf", 2000.)},
            {"tool": "set_material", "arguments": {
                "ids": ["$2.created", "$3.created", "$4.created"], "material_id": "$1.material_id"
            }}
        ]}));
        assert_eq!(reply["ok"], true, "{reply}");
        self.app.general_settings.stock.wood[0].wood_type = stock_settings::WoodType::Plywood;
        (1..4).map(|call| reply["result"]["results"][call]["created"][0].as_u64().unwrap()).collect()
    }
}

#[test]
fn live_cutting_plan_reports_the_cut_list_stage_and_its_options_persist() {
    let mut setup = Setup::paired();
    let empty = setup.call("get_cutting_plan", json!({}));
    assert_eq!(empty["ok"], true, "{empty}");
    assert_eq!(empty["result"]["materials"], json!([]));
    assert_eq!(empty["result"]["note"], tr!("cutting_plan.no_visible_three_dimensional_parts_with_assigned_stock"));

    let shelves = setup.plywood_shelves();
    let history = labels(&setup.app);
    let plan = setup.call("get_cutting_plan", json!({"placements": true}));
    assert_eq!(plan["ok"], true, "{plan}");
    let plan = &plan["result"];
    assert_eq!(plan["scope"], "project");
    assert_eq!(plan["currency"], "EUR");
    assert_eq!(plan["options"], json!({
        "kerf_mm": 3.0, "edge_trim_mm": 0.0, "strategy": "fewest", "allow_rotation": true,
        "respect_grain": true, "show_joinery": false, "show_used_area_cost": false
    }));
    // The numbers are the stage's own: one sheet holds the three shelves.
    let view = cutting_view::compute(&setup.app.doc.model, &BTreeSet::new(), setup.app.project.cutting_plan_layout).unwrap();
    let totals = cutting_view::totals(&view, &setup.app.general_settings.stock);
    assert_eq!((totals.pieces, totals.materials), (3, 1));
    assert_eq!(plan["totals"]["pieces"], 3);
    assert_eq!(plan["totals"]["stock_pieces"], 1);
    assert_eq!(plan["totals"]["net_area_m2"], 0.54);
    assert_eq!(plan["totals"]["waste_percent"], (totals.waste.unwrap() * 10.).round() / 10.);
    assert_eq!(plan["totals"]["material_cost"], 40.);
    assert_eq!(plan["totals"]["partial"], false);
    let material = &plan["materials"][0];
    assert_eq!(material["name"], "Birch ply");
    assert_eq!(material["length_mm"], 2440.);
    assert_eq!((material["stock_pieces"].clone(), material["amount"].clone()), (json!(1), json!(40.)));
    let part = &material["parts"][0];
    assert_eq!(part["mark"], "P001");
    assert_eq!(part["quantity"], 3);
    let mut cut: Vec<u64> = part["ids"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect();
    cut.sort_unstable();
    assert_eq!(cut, shelves);
    assert_eq!([&part["length_mm"], &part["width_mm"], &part["thickness_mm"]], [&json!(600.), &json!(300.), &json!(18.)]);
    let placements = material["stock"][0]["placements"].as_array().unwrap();
    assert_eq!(placements.len(), 3);
    let mut placed: Vec<u64> = placements.iter().map(|placed| placed["id"].as_u64().unwrap()).collect();
    placed.sort_unstable();
    assert_eq!(placed, shelves);
    assert!(placements.iter().all(|placed| placed["mark"] == "P001" && placed["length_mm"] == 600.));
    assert!(!material["stock"][0]["offcuts"].as_array().unwrap().is_empty(), "most of the sheet is left");
    assert_eq!(labels(&setup.app), history, "reading the plan is not an edit");

    // Placements are only listed on request, and ids narrow the plan to those parts.
    let scoped = setup.call("get_cutting_plan", json!({"ids": [shelves[0]]}));
    assert_eq!(scoped["result"]["scope"], "ids");
    assert_eq!(scoped["result"]["totals"]["pieces"], 1);
    assert!(scoped["result"]["materials"][0]["stock"][0].get("placements").is_none());
    for bad in [json!({"ids": []}), json!({"ids": [999_999]}), json!({"sheets": 2})] {
        assert_eq!(setup.call("get_cutting_plan", bad.clone())["ok"], false, "{bad}");
    }

    // A dry run and a failed batch leave the options alone.
    let defaults = setup.app.project.cutting_plan_layout;
    let change = json!({"kerf_mm": 4.5, "edge_trim_mm": 2, "strategy": "rip_first", "allow_rotation": false, "show_used_area_cost": true});
    let dry = setup.call("run_batch", json!({"dry_run": true, "calls": [
        {"tool": "set_cutting_options", "arguments": change}, {"tool": "get_cutting_plan"}
    ]}));
    assert_eq!(dry["ok"], true, "{dry}");
    assert_eq!(dry["result"]["results"][1]["options"]["kerf_mm"], 4.5, "later calls see the tentative options");
    assert_eq!(setup.app.project.cutting_plan_layout, defaults);
    let failed = setup.call("run_batch", json!({"calls": [
        {"tool": "set_cutting_options", "arguments": change}, {"tool": "set_cutting_options", "arguments": {"kerf_mm": 500}}
    ]}));
    assert_eq!(failed["ok"], false, "{failed}");
    assert_eq!(setup.app.project.cutting_plan_layout, defaults);
    for bad in [json!({}), json!({"strategy": "nesting"}), json!({"edge_trim_mm": -1}), json!({"sheet_width_mm": 600})] {
        assert_eq!(setup.call("set_cutting_options", bad.clone())["ok"], false, "{bad}");
    }
    assert_eq!(setup.app.project.cutting_plan_layout, defaults);

    let applied = setup.call("set_cutting_options", change);
    assert_eq!(applied["ok"], true, "{applied}");
    assert_eq!(applied["result"]["options"]["strategy"], "rip_first");
    let layout = setup.app.project.cutting_plan_layout;
    assert_eq!((layout.kerf_mm, layout.edge_trim_mm, layout.allow_rotation), (4.5, 2., false));
    assert_eq!(layout.strategy, crate::cutting_layout::Strategy::RipFirst);
    assert!(layout.respect_grain && !layout.show_joinery, "omitted options keep their values");
    assert!(setup.app.project.cutting_plan_used_area_cost);
    assert_eq!(labels(&setup.app), history, "options are not part of project undo");
    let plan = setup.call("get_cutting_plan", json!({}));
    assert_eq!(plan["result"]["options"]["edge_trim_mm"], 2.);
    assert_eq!(plan["result"]["totals"]["used_area_cost"], 7.26);

    // Saved without a model edit, so they survive a restart.
    let restored = setup.restarted();
    assert_eq!(restored.project.cutting_plan_layout, layout);
    assert!(restored.project.cutting_plan_used_area_cost);
}

#[test]
fn live_estimate_settings_drive_the_breakdown_and_persist() {
    let mut setup = Setup::paired();
    let shelves = setup.plywood_shelves();
    let history = labels(&setup.app);
    let defaults = setup.call("get_estimate_settings", json!({}));
    assert_eq!(defaults["ok"], true, "{defaults}");
    let defaults = &defaults["result"];
    assert_eq!(defaults["currency"], "EUR");
    assert_eq!(defaults["pricing"], json!({"hourly_rate": null, "markup_percent": 0.0, "vat_percent": 0.0, "rounding": 0}));
    assert_eq!(defaults["joinery_minutes"]["mortise_tenon"], 15.);
    assert_eq!(defaults["joinery_minutes"].as_object().unwrap().len(), benchup_core::joinery::JointKind::ALL.len());
    assert_eq!(defaults["router"], json!({"setup_minutes": 5.0, "minutes_per_meter": 1.0}));
    assert_eq!(defaults["cutting"]["sheet_goods"], json!({"minutes_per_part": 0.0, "supplies_per_part": 0.0}));
    assert_eq!(defaults["quote"]["line_items"], "itemized");
    assert_eq!(setup.call("get_estimate_settings", json!({"pricing": {}}))["ok"], false);
    // Labour that takes no time costs nothing, so the totals need no rate yet.
    let idle = &setup.call("get_estimate", json!({}))["result"]["breakdown"];
    assert_eq!(idle["labour"], json!({"work_minutes": 0.0, "wait_minutes": 0.0, "hourly_rate": null, "cost": 0.0}));
    assert_eq!(idle["totals"]["cost"], 40.);

    // Without a labour rate, labour that takes time has no cost.
    let change = json!({
        "pricing": {"hourly_rate": 60, "markup_percent": 10, "vat_percent": 20},
        "joinery_minutes": {"mortise_tenon": 30, "dowel": 4},
        "router": {"setup_minutes": 2},
        "cutting": {"sheet_goods": {"minutes_per_part": 2, "supplies_per_part": 0.5}},
        "joint_supplies": {"domino": 0.4},
        "router_supplies": {"roundover": 0.2},
        "quote": {"line_items": "single", "image": false, "client": " Ana Ruiz ", "reference": "Q-17", "validity": "30 days"}
    });
    let dry = setup.call("run_batch", json!({"dry_run": true, "calls": [
        {"tool": "set_estimate_settings", "arguments": change}, {"tool": "get_estimate"}
    ]}));
    assert_eq!(dry["ok"], true, "{dry}");
    assert_eq!(dry["result"]["results"][1]["breakdown"]["totals"]["net"], 52.25, "later calls see the tentative settings");
    assert!(setup.app.estimate_pricing == Default::default() && setup.app.doc.quote.reference.is_empty());
    let failed = setup.call("run_batch", json!({"calls": [
        {"tool": "set_estimate_settings", "arguments": change},
        {"tool": "set_estimate_settings", "arguments": {"pricing": {"rounding": 7}}}
    ]}));
    assert_eq!(failed["ok"], false, "{failed}");
    assert!(setup.app.estimate_pricing == Default::default() && setup.app.doc.quote.reference.is_empty());
    for bad in [
        json!({}), json!({"pricing": {"vat_percent": 101}}), json!({"joinery_minutes": {"glue_up": 5}}),
        json!({"router_supplies": {"none": 1}}), json!({"quote": {"notes": "line\nbreak"}}),
        json!({"quote": {"line_items": "summary"}}), json!({"labour": 40}),
    ] {
        assert_eq!(setup.call("set_estimate_settings", bad.clone())["ok"], false, "{bad}");
    }
    assert!(setup.app.estimate_pricing == Default::default());

    let applied = setup.call("set_estimate_settings", change);
    assert_eq!(applied["ok"], true, "{applied}");
    let settings = &applied["result"];
    assert_eq!(settings["pricing"], json!({"hourly_rate": 60.0, "markup_percent": 10.0, "vat_percent": 20.0, "rounding": 0}));
    assert_eq!(settings["joinery_minutes"]["mortise_tenon"], 30.);
    assert_eq!(settings["joinery_minutes"]["half_lap"], 8., "other kinds keep their allowance");
    assert_eq!(settings["router"], json!({"setup_minutes": 2.0, "minutes_per_meter": 1.0}));
    assert_eq!(settings["joint_supplies"]["domino"], 0.4);
    assert_eq!(settings["router_supplies"]["roundover"], 0.2);
    assert_eq!(settings["quote"]["client"], "Ana Ruiz");
    assert_eq!(settings, &setup.call("get_estimate_settings", json!({}))["result"]);
    assert_eq!(setup.app.joinery_rates.minutes(benchup_core::joinery::JointKind::Dowel), 4.);
    assert_eq!(setup.app.router_rates.setup_minutes, 2.);
    assert_eq!(setup.app.doc.quote.reference, "Q-17");
    assert_eq!(setup.app.doc.quote.validity, "30 days");
    assert_eq!(setup.app.doc.drawings.client, "Ana Ruiz");
    assert!(setup.app.project.modified, "the quote texts are saved with the project");
    assert_eq!(labels(&setup.app), history, "settings are not part of project undo");

    // One 40 EUR sheet, three parts cut at 2 minutes and 0.50 of supplies each,
    // an hour of labour at 60, 10% markup and 20% VAT.
    let estimate = setup.call("get_estimate", json!({}));
    assert_eq!(estimate["ok"], true, "{estimate}");
    let breakdown = &estimate["result"]["breakdown"];
    assert_eq!(breakdown["currency"], "EUR");
    assert_eq!(breakdown["partial"], false);
    assert_eq!(breakdown["materials"]["subtotal"], 40.);
    assert_eq!(breakdown["materials"]["wood"][0]["quantity"], 1);
    assert_eq!(breakdown["supplies"], 1.5);
    assert_eq!(breakdown["labour"], json!({"work_minutes": 6.0, "wait_minutes": 0.0, "hourly_rate": 60.0, "cost": 6.0}));
    assert_eq!(breakdown["operations"], json!([{
        "category": "cutting", "operation": "sheet_goods", "quantity": 3.0, "unit": "parts",
        "minutes_per_unit": 2.0, "supplies_per_unit": 0.5, "work_minutes": 6.0, "wait_minutes": 0.0,
        "supplies": 1.5, "cost": 7.5
    }]));
    assert_eq!(breakdown["totals"], json!({"cost": 47.5, "net": 52.25, "gross": 62.7}));
    assert_eq!(breakdown["waste_percent"]["sheet_goods"], 81.9);
    assert!(breakdown["waste_percent"]["solid_wood"].is_null());
    assert_eq!(breakdown["pricing"], settings["pricing"]);
    assert_eq!(estimate["result"]["costs"]["subtotal"], 40., "the catalog costs are still reported");
    let scoped = setup.call("get_estimate", json!({"ids": [shelves[0]]}));
    assert!(scoped["result"].get("breakdown").is_none(), "the stage's report covers the whole project");

    let cleared = setup.call("set_estimate_settings", json!({"pricing": {"hourly_rate": null, "rounding": 10}}));
    assert_eq!(cleared["result"]["pricing"]["hourly_rate"], Value::Null);
    assert_eq!(cleared["result"]["pricing"]["markup_percent"], 10., "omitted values keep theirs");
    let totals = &setup.call("get_estimate", json!({}))["result"]["breakdown"]["totals"];
    assert!(totals["cost"].is_null() && totals["gross"].is_null(), "{totals}");

    // Preferences are saved without a model edit; the texts stay in the project.
    let restored = setup.restarted();
    assert!(restored.estimate_pricing == setup.app.estimate_pricing);
    assert!(restored.estimate_operation_allowances == setup.app.estimate_operation_allowances);
    assert!(restored.joinery_rates == setup.app.joinery_rates && restored.router_rates == setup.app.router_rates);
    assert!(restored.quote_options == setup.app.quote_options);
    assert!(restored.doc.quote.reference.is_empty(), "another project has its own quote");

    // A view-only project keeps its quote texts; device settings still change.
    setup.share();
    setup.app.simulate_shared_access("view", BTreeSet::new(), BTreeSet::new());
    assert!(setup.app.shared_view_only());
    let refused = setup.call("set_estimate_settings", json!({"pricing": {"vat_percent": 5}, "quote": {"reference": "Q-18"}}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(setup.app.doc.quote.reference, "Q-17");
    let allowed = setup.call("set_estimate_settings", json!({"pricing": {"vat_percent": 5}, "quote": {"reference": "Q-17"}}));
    assert_eq!(allowed["result"]["pricing"]["vat_percent"], 5., "{allowed}");
}

#[test]
fn joint_sheets_show_the_parts_that_meet_a_timber() {
    let mut setup = Setup::paired();
    let made = setup.call("run_batch", json!({"calls": [
        {"tool": "create_board", "arguments": {"name": "Post", "origin_mm": [0, 0, 0], "size_mm": [200, 200, 2400]}},
        {"tool": "create_board", "arguments": {"name": "Plate", "origin_mm": [0, -2000, 2400], "size_mm": [200, 5000, 180]}},
        {"tool": "create_board", "arguments": {"name": "Joist", "origin_mm": [0, 500, 2580], "size_mm": [1500, 100, 200]}},
        {"tool": "create_board", "arguments": {"name": "Loose", "origin_mm": [9000, 0, 0], "size_mm": [200, 200, 2400]}}
    ]}));
    let ids: Vec<u64> = (0..4).map(|i| made["result"]["results"][i]["created"][0].as_u64().unwrap()).collect();
    let [post, plate, joist, loose] = ids[..] else { unreachable!() };
    let model = setup.app.doc.model.clone();

    let added = setup.call("add_drawing_sheet", json!({"kind": "joint", "id": post}));
    assert_eq!(added["ok"], true, "{added}");
    let sheet = &added["result"]["added"][0];
    let number = sheet["sheet"].clone();
    assert_eq!((&sheet["kind"], &sheet["id"], &sheet["views"]), (&json!("joint"), &json!(post), &json!(["isometric"])));
    assert_eq!(sheet["parts"], json!([
        {"id": plate, "name": "Plate", "shown": true}, {"id": joist, "name": "Joist", "shown": false}
    ]), "{sheet}");
    assert_eq!(setup.call("get_drawings", json!({}))["result"]["missing"]["exploded"], true, "it is not the exploded view");

    // The joist only touches the plate, so it needs the plate on the sheet.
    let more = setup.call("set_drawing_sheet", json!({"sheet": number, "joint_parts": [plate, joist]}));
    assert!(more["result"]["parts"].as_array().unwrap().iter().all(|part| part["shown"] == true), "{more}");
    for parts in [json!([joist]), json!([plate, loose])] {
        let refused = setup.call("set_drawing_sheet", json!({"sheet": number, "joint_parts": parts}));
        assert!(refused["result"]["error"].as_str().unwrap().contains("touches neither"), "{refused}");
    }
    let refused = setup.call("add_drawing_sheet", json!({"kind": "joint", "id": loose}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(setup.app.doc.model, model);
}

#[test]
fn live_drawings_tools_edit_the_sheet_set_and_its_options_persist() {
    let mut setup = Setup::paired();
    let empty = setup.call("get_drawings", json!({}));
    assert_eq!(empty["ok"], true, "{empty}");
    let empty = &empty["result"];
    assert_eq!(empty["sheets"], json!([]));
    assert_eq!(empty["pages"], 0);
    assert_eq!(empty["ready_to_export"], false);
    assert_eq!(empty["options"], json!({
        "paper": "a3", "orientation": "landscape", "units": "project", "length_format": "decimal", "part_indicators": true
    }));
    assert_eq!(empty["missing"], json!({"assembly": true, "exploded": false, "parts": []}));
    assert_eq!(empty["current_sheet"], Value::Null);
    assert_eq!(setup.call("get_drawings", json!({"sheet": 1}))["ok"], false);

    let added = setup.call("add_drawing_sheet", json!({"kind": "assembly"}));
    assert_eq!(added["result"]["added"], json!([{
        "sheet": 1, "kind": "assembly", "title": tr!("drawings.assembly"), "included": true, "page": 1,
        "views": ["top", "front", "right", "isometric"], "scale": "fit", "back_edges": false, "dimensions": true
    }]));
    let original = setup.app.doc.drawings.clone();

    // Identical parts share one sheet, titled with the mark the cut list gives them.
    let shelves = setup.plywood_shelves();
    let history = labels(&setup.app);
    let preferences = setup.app.drawings.preferences.clone();
    let missing = &setup.call("get_drawings", json!({}))["result"]["missing"];
    assert_eq!(missing, &json!({"assembly": false, "exploded": true, "parts": [
        {"id": shelves[0], "name": "Shelf", "mark": "P001", "quantity": 3}
    ]}));

    let calls = json!([
        {"tool": "add_drawing_sheet", "arguments": {"kind": "all_missing"}},
        {"tool": "set_drawing_sheet", "arguments": {
            "sheet": 3, "title": " Shelves ", "views": ["front", "top"], "scale": 5, "shaping": false, "back_edges": true
        }},
        {"tool": "set_drawing_sheet", "arguments": {
            "sheet": "$1.sheet", "included": false, "assembly_sequence": "Glue the sides\r\nAdd the shelves"
        }},
        {"tool": "set_drawing_options", "arguments": {
            "paper": "a4", "orientation": "portrait", "units": "inches", "length_format": "fractional",
            "part_indicators": false, "current_sheet": 1, "designer": "Ana", "client": "Luis", "revision": "B"
        }},
        {"tool": "get_estimate_settings"},
        {"tool": "get_drawings"}
    ]);
    let dry = setup.call("run_batch", json!({"dry_run": true, "calls": calls}));
    assert_eq!(dry["ok"], true, "{dry}");
    assert_eq!(dry["result"]["results"][5]["sheets"].as_array().unwrap().len(), 3, "later calls see the tentative set");
    assert_eq!(setup.app.doc.drawings, original);
    assert!(setup.app.drawings.preferences == preferences && setup.app.doc.display.drawing_part_indicators);
    let failed = setup.call("run_batch", json!({"calls": [
        calls[0].clone(), calls[3].clone(),
        {"tool": "set_drawing_sheet", "arguments": {"sheet": 9, "included": false}}
    ]}));
    assert_eq!(failed["ok"], false, "{failed}");
    assert_eq!(setup.app.doc.drawings, original);
    assert!(setup.app.drawings.preferences == preferences && setup.app.doc.display.drawing_part_indicators);

    let applied = setup.call("run_batch", json!({"calls": calls}));
    assert_eq!(applied["ok"], true, "{applied}");
    let results = &applied["result"]["results"];
    assert_eq!(results[0]["sheet"], 2);
    assert_eq!(results[0]["sheets"], 3);
    assert_eq!(results[0]["added"][0]["kind"], "exploded");
    assert_eq!(results[0]["added"][0]["views"], json!(["isometric"]));
    assert_eq!(results[0]["added"][1]["title"], "P001 · Shelf");
    assert_eq!(results[1], json!({
        "ok": true, "sheet": 3, "kind": "part", "title": "Shelves", "included": true, "page": 3,
        "views": ["top", "front"], "scale": 5, "back_edges": true, "dimensions": true,
        "id": shelves[0], "name": "Shelf", "mark": "P001", "quantity": 3, "material": "Birch ply",
        "joinery": true, "shaping": false, "timber": false
    }));
    assert_eq!(results[2]["kind"], "exploded");
    assert_eq!(results[2]["page"], Value::Null);
    assert_eq!(results[3]["options"], json!({
        "paper": "a4", "orientation": "portrait", "units": "inches", "length_format": "fractional", "part_indicators": false
    }));
    // The quote's client and issuer are the title block's client and designer.
    assert_eq!(results[4]["quote"]["client"], "Luis");
    assert_eq!(results[4]["quote"]["issuer"], "Ana");
    let report = &results[5];
    assert_eq!(report["pages"], 2);
    assert_eq!(report["current_sheet"], 1);
    assert_eq!(report["title_block"], json!({"designer": "Ana", "client": "Luis", "revision": "B"}));
    assert_eq!(report["missing"], json!({"assembly": false, "exploded": false, "parts": []}));
    assert_eq!(report["ready_to_export"], true);
    assert_eq!(report["sheets"], setup.call("get_drawings", json!({}))["result"]["sheets"], "the set was saved as previewed");

    let set = &setup.app.doc.drawings;
    assert_eq!(set.sheets.len(), 3);
    assert!(set.sheets[1].exploded && !set.sheets[1].included);
    assert_eq!(set.sheets[1].assembly_sequence, "Glue the sides\nAdd the shelves");
    let part = &set.sheets[2];
    assert_eq!((part.title.as_str(), part.object, part.scale), ("Shelves", Some(shelves[0]), Some(5)));
    assert_eq!((part.views, part.additional_views), ([true, true, false, false], [false; 3]));
    assert!(part.back_edges && part.machining.joinery && !part.machining.shaping);
    assert_eq!((set.designer.as_str(), set.client.as_str(), set.revision.as_str()), ("Ana", "Luis", "B"));
    assert!(!setup.app.doc.display.drawing_part_indicators);
    assert!(setup.app.drawings.preferences != preferences);
    assert!(setup.app.project.modified, "the sheets are saved with the project");
    assert_eq!(labels(&setup.app), history, "the Drawings set is not part of project undo");

    // A stock revised earlier in the batch is the one the sheets name.
    let material = setup.call("list_stock_catalog", json!({}))["result"]["wood"][0]["id"].clone();
    let revised = setup.call("run_batch", json!({"dry_run": true, "calls": [
        {"tool": "set_stock_price", "arguments": {"id": material, "name": "Baltic birch", "price_per_piece": 40}},
        {"tool": "get_drawings"}
    ]}));
    assert_eq!(revised["result"]["results"][1]["sheets"][2]["material"], "Baltic birch", "{revised}");
    assert_eq!(setup.call("get_drawings", json!({}))["result"]["sheets"][2]["material"], "Birch ply");

    // The rules of the stage's Add menu and of each kind of sheet.
    let saved = setup.app.doc.drawings.clone();
    for (tool, bad, reason) in [
        ("add_drawing_sheet", json!({"kind": "part", "id": shelves[1]}), "Sheet 3 already draws this part"),
        ("add_drawing_sheet", json!({"kind": "assembly"}), "Sheet 1 is already the assembly sheet"),
        ("add_drawing_sheet", json!({"kind": "exploded"}), "Sheet 2 is already the exploded view"),
        ("add_drawing_sheet", json!({"kind": "exploded", "id": shelves[0]}), "id applies to kind part and joint only"),
        ("add_drawing_sheet", json!({"kind": "part"}), "needs the id"),
        ("add_drawing_sheet", json!({"kind": "joint"}), "needs the id"),
        ("add_drawing_sheet", json!({"kind": "joint", "id": 999_999}), "not a visible part"),
        ("set_drawing_sheet", json!({"sheet": 2, "joint_parts": [shelves[0]]}), "joint sheet only"),
        ("add_drawing_sheet", json!({"kind": "part", "id": 999_999}), "does not exist"),
        ("add_drawing_sheet", json!({"kind": "detail"}), "unknown variant"),
        ("set_drawing_sheet", json!({"sheet": 1, "joinery": false}), "part sheets only"),
        ("set_drawing_sheet", json!({"sheet": 1, "timber": true}), "part sheets only"),
        ("set_drawing_sheet", json!({"sheet": 3, "dimension_from_zero": true}), "needs a timber sheet"),
        ("set_drawing_sheet", json!({"sheet": 2, "dimensions": true}), "exploded sheet"),
        ("set_drawing_sheet", json!({"sheet": 3, "assembly_sequence": "Glue"}), "exploded sheet only"),
        ("set_drawing_sheet", json!({"sheet": 3, "scale": 3}), "scale must be"),
        ("set_drawing_sheet", json!({"sheet": 3, "views": []}), "at least one view"),
        ("set_drawing_sheet", json!({"sheet": 3, "views": ["side"]}), "unknown view side"),
        ("set_drawing_sheet", json!({"sheet": 3, "title": "two\nlines"}), "single line"),
        ("set_drawing_sheet", json!({"sheet": 3}), "at least one value"),
        ("set_drawing_sheet", json!({"sheet": 4, "included": false}), "sheets 1 to 3"),
        ("remove_drawing_sheet", json!({"sheet": 0}), "sheets 1 to 3"),
        ("set_drawing_options", json!({}), "at least one option"),
        ("set_drawing_options", json!({"paper": "a0"}), "paper must be"),
        ("set_drawing_options", json!({"units": "kilometers"}), "units must be"),
        ("set_drawing_options", json!({"units": "millimeters", "length_format": "fractional"}), "inches or feet"),
        ("set_drawing_options", json!({"current_sheet": 4}), "sheets 1 to 3"),
        ("set_drawing_options", json!({"zoom": 200}), "unknown field"),
    ] {
        let refused = setup.call(tool, bad.clone());
        assert_eq!(refused["ok"], false, "{tool} {bad}");
        assert!(refused["result"]["error"].as_str().unwrap().contains(reason), "{tool} {bad}: {refused}");
    }
    assert_eq!(setup.app.doc.drawings, saved);
    let complete = setup.call("add_drawing_sheet", json!({"kind": "all_missing"}));
    assert_eq!(complete["result"]["added"], json!([]), "{complete}");
    assert_eq!(setup.app.doc.drawings, saved);

    // Removing renumbers the sheets after it, and the part can be drawn again.
    let removed = setup.call("remove_drawing_sheet", json!({"sheet": 2}));
    assert_eq!(removed["result"]["removed"]["kind"], "exploded", "{removed}");
    assert_eq!(removed["result"]["sheets"], 2);
    let renumbered = setup.call("run_batch", json!({"calls": [
        {"tool": "remove_drawing_sheet", "arguments": {"sheet": 2}},
        {"tool": "add_drawing_sheet", "arguments": {"kind": "part", "id": shelves[2]}},
        {"tool": "get_drawings"}
    ]}));
    assert_eq!(renumbered["ok"], true, "{renumbered}");
    let results = &renumbered["result"]["results"];
    assert_eq!(results[0]["removed"]["title"], "Shelves");
    assert_eq!(results[1]["added"][0]["id"], shelves[2]);
    assert_eq!(results[1]["added"][0]["title"], "P001 · Shelf");
    assert_eq!(results[2]["current_sheet"], 2, "the app shows the sheet that was added");
    assert_eq!(results[2]["missing"], json!({"assembly": false, "exploded": true, "parts": []}));
    assert_eq!(setup.app.doc.drawings.sheets[1].object, Some(shelves[2]));

    // Paper options are saved without a model edit; the sheets stay in their project.
    let restored = setup.restarted();
    assert!(restored.drawings.preferences == setup.app.drawings.preferences);
    assert!(!restored.doc.display.drawing_part_indicators);
    assert_eq!(restored.doc.drawings, benchup_core::DrawingSet::default(), "another project has its own sheets");

    // A view-only project keeps its sheets and title block; device options still change.
    setup.share();
    setup.app.simulate_shared_access("view", BTreeSet::new(), BTreeSet::new());
    let saved = setup.app.doc.drawings.clone();
    for (tool, change) in [
        ("set_drawing_sheet", json!({"sheet": 1, "included": false})),
        ("add_drawing_sheet", json!({"kind": "exploded"})),
        ("remove_drawing_sheet", json!({"sheet": 1})),
        ("set_drawing_options", json!({"paper": "letter", "client": "Marta"})),
    ] {
        assert_eq!(setup.call(tool, change.clone())["ok"], false, "{tool} {change}");
    }
    let allowed = setup.call("set_drawing_options", json!({"paper": "letter", "client": "Luis"}));
    assert_eq!(allowed["result"]["options"]["paper"], "letter", "{allowed}");
    assert_eq!(setup.app.doc.drawings, saved);
}

#[test]
fn live_plan_reports_the_plan_stage_and_its_progress_is_an_undo_step() {
    use benchup_core::document::PlanStep;
    let mut setup = Setup::paired();
    let empty = setup.call("get_plan", json!({}));
    assert_eq!(empty["ok"], true, "{empty}");
    assert_eq!(empty["result"]["steps"], json!([]));
    assert_eq!(empty["result"]["progress"], json!({"done": 0, "total": 0}));
    assert_eq!(empty["result"]["current_step"], Value::Null);
    assert_eq!(empty["result"]["note"], tr!("cutting_plan.no_visible_three_dimensional_parts_with_assigned_stock"));
    let early = setup.call("set_plan_progress", json!({"step": "cut", "done": true}));
    assert!(early["result"]["error"].as_str().unwrap().contains("no steps yet"), "{early}");

    setup.plywood_shelves();
    let history = labels(&setup.app);
    let plan = setup.call("get_plan", json!({}));
    assert_eq!(plan["ok"], true, "{plan}");
    let plan = &plan["result"];
    let steps = plan["steps"].as_array().unwrap();
    assert_eq!((&steps[0]["step"], &steps[1]["step"]), (&json!("stock"), &json!("cut")));
    assert!(steps.iter().all(|step| !matches!(step["step"].as_str(), Some("rout" | "join" | "assemble"))));
    assert!(steps[0]["lines"][0].as_str().unwrap().starts_with("Birch ply · "), "{}", steps[0]);
    let cut = &steps[1];
    assert_eq!(cut["title"], tr!("plan.cut"));
    assert_eq!(cut["done"], false);
    assert_eq!(cut["instruction"], tr!("plan.cut_help"));
    assert_eq!(cut["tools"], json!([
        {"tool": "measure", "name": tr!("plan.tape"), "available": false},
        {"tool": "saw", "name": tr!("plan.hand_saw"), "available": false}
    ]));
    assert!(cut["lines"][0].as_str().unwrap().starts_with("P001 · Shelf · Birch ply · "), "{cut}");
    assert_eq!(plan["progress"], json!({"done": 0, "total": steps.len()}));
    assert_eq!(plan["workshop"], json!({
        "plan_with": "shop_tools", "guided_cut": false, "available_tools": [],
        "required_tools": ["measure", "saw"], "missing_tools": ["measure", "saw"], "steps_missing_tools": 2
    }));
    assert_eq!(plan["current_step"], "stock");
    assert!(plan["time"]["work_minutes"].is_number() && plan["time"]["wait_minutes"].is_number());
    assert_eq!(setup.call("get_plan", json!({"step": "cut"}))["ok"], false);

    // A track saw in the workshop turns the cut into a guided cut.
    let dry = setup.call("run_batch", json!({"dry_run": true, "calls": [
        {"tool": "set_plan_options", "arguments": {"tools": {"track_saw": true, "measure": true}}},
        {"tool": "get_plan"}
    ]}));
    assert_eq!(dry["ok"], true, "{dry}");
    let guided = &dry["result"]["results"][1];
    assert_eq!(guided["workshop"]["guided_cut"], true, "later calls see the tentative options");
    assert_eq!(guided["steps"][1]["instruction"], tr!("plan.guided_help"));
    assert_eq!(guided["workshop"]["steps_missing_tools"], 0);
    assert!(setup.app.plan_options == plan_stage::Preferences::default());
    for bad in [
        json!({}), json!({"tools": {}}), json!({"tools": {"lathe": true}}), json!({"plan_with": "any"}),
        json!({"current_step": "rout"}), json!({"guided_cut": true}),
    ] {
        assert_eq!(setup.call("set_plan_options", bad.clone())["ok"], false, "{bad}");
    }
    assert!(setup.app.plan_options == plan_stage::Preferences::default());

    let options = setup.call("set_plan_options", json!({
        "plan_with": "ideal_tools", "tools": {"measure": true, "clamps": true, "saw": false}, "current_step": "cut"
    }));
    assert_eq!(options["ok"], true, "{options}");
    assert_eq!(options["result"]["workshop"], json!({
        "plan_with": "ideal_tools", "guided_cut": true, "available_tools": ["measure", "clamps"],
        "required_tools": ["measure", "track_saw"], "missing_tools": ["track_saw"], "steps_missing_tools": 1
    }));
    assert_eq!(options["result"]["current_step"], "cut");
    assert_eq!(setup.call("get_plan", json!({}))["result"]["workshop"], options["result"]["workshop"]);
    assert_eq!(labels(&setup.app), history, "workshop options are not part of project undo");
    assert!(setup.restarted().plan_options == setup.app.plan_options, "they are saved without a model edit");

    // Progress belongs to the project: one undo step, like the designer's Mark done.
    let preview = setup.call("run_batch", json!({"dry_run": true, "calls": [
        {"tool": "set_plan_progress", "arguments": {"step": "cut", "done": true}}, {"tool": "get_plan"}
    ]}));
    assert_eq!(preview["result"]["results"][1]["steps"][1]["done"], true, "{preview}");
    assert!(setup.app.doc.model.plan_progress.is_empty());
    let failed = setup.call("run_batch", json!({"calls": [
        {"tool": "set_plan_progress", "arguments": {"step": "stock", "done": true}},
        {"tool": "set_plan_progress", "arguments": {"step": "rout", "done": true}}
    ]}));
    assert_eq!(failed["ok"], false, "{failed}");
    assert!(failed["result"]["error"].as_str().unwrap().contains("no rout step"), "{failed}");
    assert!(setup.app.doc.model.plan_progress.is_empty());
    assert_eq!(labels(&setup.app), history);

    let done = setup.call("set_plan_progress", json!({"step": "cut", "done": true}));
    assert_eq!(done["ok"], true, "{done}");
    assert_eq!(done["result"]["step"], "cut");
    assert_eq!(done["result"]["progress"], json!({"done": 1, "total": steps.len()}));
    assert_eq!(setup.app.doc.model.plan_progress.get(&PlanStep::Cut), Some(&true));
    assert_eq!(labels(&setup.app).len(), history.len() + 1);
    assert_eq!(labels(&setup.app).last().unwrap(), "Agent: set_plan_progress");
    let report = &setup.call("get_plan", json!({}))["result"];
    assert_eq!(report["steps"][1]["done"], true);
    assert_eq!(report["workshop"]["steps_missing_tools"], 0, "a finished step waits for no tool");
    assert_eq!(setup.call("set_plan_progress", json!({"step": "cut", "done": true}))["ok"], true);
    assert_eq!(labels(&setup.app).len(), history.len() + 1, "a step that is already done adds no edit");

    let undone = setup.call("undo", json!({}));
    assert_eq!(undone["ok"], true, "{undone}");
    assert!(setup.app.doc.model.plan_progress.is_empty());
    let batch = setup.call("run_batch", json!({"calls": [
        {"tool": "create_board", "arguments": board("Back", 3000.)},
        {"tool": "set_plan_progress", "arguments": {"step": "stock", "done": true}}
    ]}));
    assert_eq!(batch["ok"], true, "{batch}");
    assert_eq!(labels(&setup.app).last().unwrap(), "Agent: create_board, set_plan_progress");
    assert_eq!(setup.app.doc.model.plan_progress.get(&PlanStep::Stock), Some(&true));
    let cleared = setup.call("set_plan_progress", json!({"step": "stock", "done": false}));
    assert_eq!(cleared["result"]["progress"]["done"], 0, "{cleared}");
    assert!(setup.app.doc.model.plan_progress.is_empty());

    // A view-only project keeps its progress; the workshop's tools are the device's.
    setup.share();
    setup.app.simulate_shared_access("view", BTreeSet::new(), BTreeSet::new());
    let refused = setup.call("set_plan_progress", json!({"step": "cut", "done": true}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(refused["result"]["error"], "read-only");
    assert!(setup.app.doc.model.plan_progress.is_empty());
    let allowed = setup.call("set_plan_options", json!({"tools": {"track_saw": true}}));
    assert_eq!(allowed["result"]["workshop"]["missing_tools"], json!([]), "{allowed}");
}

#[test]
fn live_viewport_actions_frame_the_model_and_selection_without_an_edit() {
    let mut setup = Setup::paired();
    let unavailable = setup.call("fit_view", json!({}));
    assert_eq!(unavailable["result"]["error"], tr!("agent_link.error.no_modeling_viewport"));

    setup.app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 700.));
    let first = setup.app.doc.model.add_edge(DVec3::X, 4. * DVec3::X).unwrap();
    setup.app.doc.model.add_edge(DVec3::splat(10.), DVec3::splat(12.)).unwrap();
    setup.app.doc.camera.target = DVec3::splat(50.);
    let original_camera = setup.app.doc.camera.clone();
    let model = setup.app.doc.model.clone();
    let history = setup.app.doc.history.position();

    let empty = setup.call("fit_selection_view", json!({}));
    assert_eq!(empty["ok"], true);
    assert_eq!(empty["result"]["framed"], false);
    assert_eq!(empty["result"]["reason"], "no_selection_bounds");
    assert_eq!(setup.app.doc.camera, original_camera);
    assert!(!setup.app.project.modified);

    assert_eq!(setup.call("select", json!({"ids": [first]}))["ok"], true);
    let selection = setup.app.selected.clone();
    assert_eq!(selection, BTreeSet::from([first]));
    setup.app.agent_link.take_control();
    setup.app.refresh_document_snapshot(None);
    assert_eq!(setup.call("fit_view", json!({}))["result"]["framed"], true);
    let model_camera = setup.app.doc.camera.clone();
    assert_ne!(model_camera, original_camera);
    assert_eq!(setup.call("fit_selection_view", json!({}))["result"]["framed"], true);
    let mut selection_camera = setup.app.doc.camera.clone();
    assert!(selection_camera.distance < model_camera.distance);
    assert_ne!(selection_camera.target, model_camera.target);

    assert_eq!(setup.call("center_view_on_origin", json!({}))["result"]["framed"], true);
    selection_camera.target = DVec3::ZERO;
    assert_eq!(setup.app.doc.camera, selection_camera);
    assert_eq!(setup.app.doc.model, model);
    assert_eq!(setup.app.selected, selection);
    assert_eq!(setup.app.doc.history.position(), history);
    assert!(!setup.app.document_model_dirty);
    assert_eq!(setup.app.agent_link.last_change, None);
}

#[test]
fn live_viewport_actions_reject_arguments_and_batches_without_moving_the_camera() {
    let mut setup = Setup::paired();
    setup.app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 700.));
    setup.app.doc.camera.target = DVec3::splat(50.);
    let camera = setup.app.doc.camera.clone();
    for dry_run in [false, true] {
        let result = setup.call("run_batch", json!({"dry_run": dry_run, "calls": [
            {"tool": "create_board", "arguments": board("Rolled back", 0.)},
            {"tool": "center_view_on_origin"}
        ]}));
        assert_eq!(result["ok"], false);
        assert_eq!(result["result"]["failed_call"], 2);
    }
    assert_eq!(setup.call("center_view_on_origin", json!({"extra": true}))["ok"], false);
    assert_eq!(setup.app.doc.camera, camera);
    assert!(setup.app.doc.model.objects.is_empty());
    assert!(!setup.app.project.modified);
}

#[test]
fn legacy_call_activity_expires_and_never_claims_a_completed_render_is_running() {
    let mut setup = Setup::paired();
    setup.app.agent_link.observe_work("legacy", Activity::Rendering, 100.);
    setup.app.agent_link.last_activity = Some((Activity::Rendering, 100.));
    assert!(setup.app.agent_link.viewport_activity(100.).is_some());
    assert_eq!(setup.app.agent_link.activity_text(100.), Some("AI: Working on the project…".into()));
    assert!(setup.app.agent_link.viewport_activity(100. + ACTIVITY_LINGER).is_none());
    assert!(setup.app.agent_link.activity_text(100. + ACTIVITY_LINGER).is_none());
    setup.app.agent_link.expire(100. + ACTIVITY_LINGER);
    assert!(setup.app.agent_link.work.is_empty());
}

#[test]
fn completion_notification_clears_a_declared_task_after_its_last_render() {
    let mut setup = Setup::paired();
    setup.app.agent_link.report_activity("codex-mcp-client", &json!({"phase": "analyzing"}), 100.);
    setup.app.agent_link.observe_work("codex-mcp-client", Activity::Rendering, 101.);
    setup.app.agent_link.last_activity = Some((Activity::Rendering, 101.));
    setup.app.agent_link.last_change = Some(101.);
    setup.app.agent_link.control = Control::Agent;
    assert!(setup.app.agent_link.viewport_activity(10_000.).is_some());
    assert_ne!(setup.app.agent_link.activity_text(10_000.), Some("AI: Rendering a view…".into()));
    let (ok, _) = setup.app.agent_link.report_activity("codex-mcp-client", &json!({"phase": "finished"}), 10_001.);
    assert!(ok);
    assert!(setup.app.agent_link.viewport_activity(10_001.).is_none());
    assert!(setup.app.agent_link.activity_text(10_001.).is_none());
    assert_eq!(setup.app.agent_link.control, Control::Shared);
    assert!(!setup.app.agent_link.editing(10_001.));
}

#[test]
fn work_reports_keep_the_robot_visible_through_long_pauses_and_finish_without_an_edit() {
    use renderer::agent_effects::Mode;
    let mut setup = Setup::paired();
    let history = setup.app.doc.history.position();
    let selection = setup.app.selected.clone();
    assert_eq!(setup.call("agent_activity", json!({"phase": "analyzing"}))["ok"], true);
    let looking = setup.app.agent_link.viewport_activity(clock()).unwrap();
    assert_eq!(looking.0, Mode::Looking);
    assert_eq!(setup.app.agent_link.viewport_activity(clock() + 7200.), Some(looking));
    assert_eq!(setup.call("agent_activity", json!({"phase": "preparing"}))["ok"], true);
    let preparing = setup.app.agent_link.viewport_activity(clock()).unwrap();
    assert_eq!(preparing.0, Mode::Preparing);
    assert_eq!(setup.app.agent_link.viewport_activity(clock() + 7200.), Some(preparing));
    assert_eq!(setup.call("agent_activity", json!({"phase": "finished"}))["ok"], true);
    assert!(setup.app.agent_link.viewport_activity(clock()).is_none());
    assert!(!setup.app.agent_link.viewport_frame(clock(), None).animated());
    assert_eq!(setup.app.doc.history.position(), history);
    assert_eq!(setup.app.selected, selection);
    assert!(setup.app.doc.model.objects.is_empty());
}

#[test]
fn work_reports_are_validated_and_one_agent_cannot_finish_another_agents_work() {
    let mut setup = Setup::paired();
    assert!(setup.app.agent_link.report_activity("first", &json!({"phase": "analyzing"}), 100.).0);
    assert!(setup.app.agent_link.report_activity("second", &json!({"phase": "preparing"}), 101.).0);
    for arguments in [json!({}), json!({"phase": "idle"}), json!({"phase": 1}), json!({"phase": "finished", "extra": true})] {
        assert!(!setup.app.agent_link.report_activity("first", &arguments, 102.).0);
        assert_eq!(setup.app.agent_link.work.len(), 2);
    }
    assert!(setup.app.agent_link.report_activity("second", &json!({"phase": "finished"}), 103.).0);
    assert_eq!(setup.app.agent_link.work.len(), 1);
    assert!(setup.app.agent_link.viewport_activity(10_000.).is_some());
    setup.app.agent_link.stop();
    assert!(setup.app.agent_link.work.is_empty());
    assert!(setup.app.agent_link.viewport_activity(10_000.).is_none());
}

#[test]
fn viewport_feedback_tracks_observed_work_and_document_lifetime() {
    use renderer::agent_effects::Mode;
    let mut setup = Setup::paired();
    assert!(setup.app.agent_link.viewport_activity(clock()).is_none());
    setup.call("agent_activity", json!({"phase": "analyzing"}));
    setup.call("get_scene", json!({}));
    let (_, at) = setup.app.agent_link.last_activity.unwrap();
    let looking = setup.app.agent_link.viewport_activity(at).unwrap();
    assert_eq!(looking.0, Mode::Looking);
    assert_eq!(setup.app.agent_link.viewport_activity(at + 3600.), Some(looking));

    setup.call("create_board", board("Animated", 0.));
    let (_, at) = setup.app.agent_link.last_activity.unwrap();
    assert_eq!(setup.app.agent_link.viewport_activity(at).unwrap().0, Mode::Preparing);
    let frame = setup.app.agent_link.viewport_frame(at, None);
    assert!(!frame.starts.is_empty());
    setup.app.agent_link.take_control();
    assert!(!setup.app.agent_link.viewport_frame(at, None).animated());

    setup.app.agent_link.release_control();
    setup.call("create_board", board("Another", 700.));
    setup.app.doc_epoch += 1;
    setup.poll();
    assert!(!setup.app.agent_link.viewport_frame(clock(), None).animated());
}

#[test]
fn activity_reports_inside_a_batch_are_skipped_without_breaking_references() {
    let mut setup = Setup::paired();
    let calls = json!([
        {"tool": "agent_activity", "arguments": {"phase": "preparing"}},
        {"tool": "create_board", "arguments": board("After report", 0.)},
        {"tool": "rename", "arguments": {"id": "$2.created[0]", "name": "Renamed"}}
    ]);
    let answer = setup.call("run_batch", json!({"calls": calls}));
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["result"]["results"][0]["ignored"], true, "{answer}");
    assert_eq!(answer["result"]["results"][2]["objects"][0]["name"], "Renamed", "{answer}");
}

#[test]
fn failed_and_previewed_edits_never_start_geometry_transitions() {
    let mut setup = Setup::paired();
    let calls = json!([{"tool": "create_board", "arguments": board("Preview", 0.)}]);
    assert_eq!(setup.call("run_batch", json!({"calls": calls, "dry_run": true}))["ok"], true);
    assert!(setup.app.agent_link.viewport_frame(clock(), None).starts.is_empty());
    let calls = json!([
        {"tool": "create_board", "arguments": board("Rolled back", 0.)},
        {"tool": "move", "arguments": {"ids": [999_999], "delta_mm": [1, 0, 0]}}
    ]);
    assert_eq!(setup.call("run_batch", json!({"calls": calls}))["ok"], false);
    assert!(setup.app.agent_link.viewport_frame(clock(), None).starts.is_empty());
    assert!(setup.app.doc.model.objects.is_empty());

    setup.app.line_start = Some(DVec3::ZERO);
    let id = setup.send("create_board", board("Waiting", 0.));
    setup.poll();
    assert!(setup.app.agent_link.viewport_frame(clock(), None).starts.is_empty());
    setup.wire.push(json!({"type": "cancel", "id": id}));
    setup.poll();
    assert!(setup.app.agent_link.viewport_frame(clock(), None).starts.is_empty());
}

const TOKEN: &str = "6f1b0c8e-0d1a-4a52-9b0e-agent-test";
const BRIDGE_NONCE: &str = "abababababababababababababababababababababababababababababababab";

/// What crossed the fake socket.
#[derive(Default)]
struct Wire {
    incoming: Vec<Result<Value, String>>,
    sent: Vec<Value>,
    connects: usize,
}
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Wire>>);
impl Fake {
    fn push(&self, frame: Value) {
        self.0.lock().unwrap().incoming.push(Ok(frame));
    }
    fn sent(&self) -> Vec<Value> {
        std::mem::take(&mut self.0.lock().unwrap().sent)
    }
}
struct FakeLink(Fake);
impl Link for FakeLink {
    fn events(&mut self) -> Vec<Result<Value, String>> {
        std::mem::take(&mut self.0.0.lock().unwrap().incoming)
    }
    fn send(&mut self, message: Value) -> Result<(), String> {
        self.0.0.lock().unwrap().sent.push(message);
        Ok(())
    }
}
impl Connector for Fake {
    fn connect(&mut self, _: &egui::Context, url: &str, _: &str) -> Box<dyn Link> {
        assert!(url.starts_with("ws://127.0.0.1:"), "only loopback: {url}");
        self.0.lock().unwrap().connects += 1;
        Box::new(FakeLink(self.clone()))
    }
}

struct Setup {
    app: BenchUpApp,
    ctx: egui::Context,
    wire: Fake,
    _dir: tempfile::TempDir,
    next: u64,
}

impl Setup {
    /// An app whose agent connection is on, with a fake bridge, before the handshake.
    fn new() -> Self {
        let wire = Fake::default();
        let dir = tempfile::tempdir().unwrap();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.agent_link = AgentLink::with_connector(Box::new(wire.clone()));
        app.agent_link.token_slot = Some(dir.path().to_owned());
        app.agent_link.token = Some(TOKEN.into());
        app.agent_link.token_checked = true;
        app.general_settings.agent.enabled = true;
        Self { app, ctx: egui::Context::default(), wire, _dir: dir, next: 0 }
    }
    fn poll(&mut self) {
        self.app.poll_agent_link(&self.ctx);
    }
    /// Connected and paired.
    fn paired() -> Self {
        let mut setup = Self::new();
        setup.poll();
        setup.wire.push(json!({"type": "challenge", "nonce": BRIDGE_NONCE, "protocol": 2}));
        setup.poll();
        let prove = setup.wire.sent().pop().unwrap();
        assert_eq!(prove["type"], "prove");
        let app_nonce = prove["nonce"].as_str().unwrap();
        assert_eq!(prove["proof"], pairing::app_proof(TOKEN, BRIDGE_NONCE, app_nonce));
        let proof = pairing::bridge_proof(TOKEN, BRIDGE_NONCE, app_nonce);
        setup.wire.push(json!({"type": "ready", "proof": proof, "protocol": 2}));
        setup.poll();
        assert!(setup.app.agent_link.connected(), "{:?}", setup.app.agent_link.status);
        setup
    }
    /// Sends a call; returns its id.
    fn send(&mut self, name: &str, arguments: Value) -> String {
        self.next += 1;
        let id = format!("c{}", self.next);
        self.wire.push(json!({"type": "call", "id": id, "name": name, "arguments": arguments,
            "client": "claude-code", "deadline_ms": now_ms() + 60_000}));
        id
    }
    /// The result frame for `id`, if one was sent.
    fn answer(&self, id: &str) -> Option<Value> {
        self.wire.sent().into_iter().find(|frame| frame["type"] == "result" && frame["id"] == id)
    }
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let id = self.send(name, arguments);
        self.poll();
        self.answer(&id).unwrap_or_else(|| panic!("{name} was not answered"))
    }
    /// Polls until `id` is answered (renders finish on another thread).
    fn wait_for(&mut self, id: &str) -> Value {
        let started = std::time::Instant::now();
        loop {
            self.poll();
            if let Some(answer) = self.answer(id) {
                return answer;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "{id} was not answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    /// The open project is shared with this user.
    fn share(&mut self) {
        self.app.account.server = "https://sharing.example".into();
        self.app.account.server_reachable = true;
        self.app.doc.shared_project = Some(benchup_core::SharedProject {
            server: self.app.account.server.clone(),
            id: "a".repeat(48),
            revision: 1,
            server_updated_at: 100,
            file_updated_at: 100,
        });
    }
}

fn board(name: &str, x: f64) -> Value {
    json!({"name": name, "origin_mm": [x, 0, 0], "size_mm": [600, 300, 18]})
}

fn labels(app: &BenchUpApp) -> Vec<String> {
    app.doc.history.labels().map(str::to_owned).collect()
}

#[test]
fn calls_wait_for_a_bridge_that_proves_the_token() {
    let mut setup = Setup::new();
    setup.poll();
    assert_eq!(setup.app.agent_link.status, Status::Connecting);
    // A call before pairing is ignored, never run.
    let early = setup.send("create_board", board("Early", 0.));
    setup.wire.push(json!({"type": "challenge", "nonce": BRIDGE_NONCE, "protocol": 2}));
    setup.poll();
    assert!(setup.answer(&early).is_none());
    setup.wire.push(json!({"type": "ready", "proof": "00".repeat(32), "protocol": 2}));
    setup.poll();
    assert!(matches!(setup.app.agent_link.status, Status::Error(_)), "a bridge without the token is refused");
    assert!(setup.app.doc.model.objects.is_empty());
}

#[test]
fn turning_it_off_disconnects_and_nothing_connects_while_off() {
    let mut setup = Setup::new();
    setup.app.general_settings.agent.enabled = false;
    setup.poll();
    assert_eq!(setup.wire.0.lock().unwrap().connects, 0);
    assert_eq!(setup.app.agent_link.status, Status::Off);
}

#[test]
fn each_changing_call_is_one_undo_step_and_reads_add_none() {
    let mut setup = Setup::paired();
    let answer = setup.call("create_board", board("Side", 0.));
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["result"]["document"]["name"], setup.app.doc.name);
    let id = answer["result"]["created"][0].as_u64().unwrap();
    assert_eq!(labels(&setup.app), ["Agent: create_board"]);
    assert_eq!(setup.app.selected, BTreeSet::from([id]), "what the agent made is selected");

    let scene = setup.call("get_scene", json!({}));
    assert_eq!(scene["ok"], true);
    assert_eq!(scene["result"]["project"]["name"], setup.app.doc.name);
    assert_eq!(labels(&setup.app).len(), 1, "reading adds no undo step");
    assert_eq!(setup.app.agent_link.client_name(), Some("claude-code"));

    let undone = setup.call("undo", json!({}));
    assert_eq!(undone["result"]["undone"], "Agent: create_board", "{undone}");
    assert!(setup.app.doc.model.objects.is_empty());
}

#[test]
fn activity_includes_reads_and_returns_to_idle_when_work_finishes() {
    let mut setup = Setup::paired();
    assert!(setup.app.agent_link.activity_text(clock()).is_none());

    assert_eq!(setup.call("agent_activity", json!({"phase": "analyzing"}))["ok"], true);
    assert_eq!(setup.call("get_scene", json!({}))["ok"], true);
    let (_, at) = setup.app.agent_link.last_activity.unwrap();
    assert_eq!(setup.app.agent_link.activity_text(at), Some("AI: Reading the project…".into()));
    assert!(setup.app.agent_link.activity_text(at + 3600.).is_some());
    assert!(!setup.app.agent_link.editing(at), "reading does not take editing control");

    assert_eq!(setup.call("create_board", board("Side", 0.))["ok"], true);
    assert_eq!(setup.app.agent_link.activity_text(clock()), Some("AI: Creating geometry…".into()));
    // A failed call does not finish the task: the AI may recover or explain it.
    assert_eq!(setup.call("get_object", json!({"id": u64::MAX}))["ok"], false);
    assert!(setup.app.agent_link.activity_text(clock()).is_some());
    assert_eq!(setup.call("agent_activity", json!({"phase": "finished"}))["ok"], true);
    assert!(setup.app.agent_link.activity_text(clock()).is_none());
}

#[test]
fn waiting_task_survives_call_cancellation_and_clears_on_denial_or_disconnect() {
    let mut setup = Setup::paired();
    setup.app.line_start = Some(DVec3::ZERO);
    let id = setup.send("create_board", board("Side", 0.));
    setup.poll();
    assert_eq!(setup.app.agent_link.activity_text(clock()), Some("AI: Waiting for access — Creating geometry".into()));
    setup.wire.push(json!({"type": "cancel", "id": id}));
    setup.poll();
    assert!(setup.app.agent_link.activity_text(clock()).is_some());

    setup.send("create_board", board("Side", 0.));
    setup.poll();
    setup.app.agent_link.deny();
    assert!(setup.app.agent_link.activity_text(clock()).is_none());

    assert_eq!(setup.call("get_scene", json!({}))["ok"], true, "reads still work after denying edits");
    assert!(setup.app.agent_link.activity_text(clock()).is_some());
    setup.wire.0.lock().unwrap().incoming.push(Err("disconnected".into()));
    setup.poll();
    assert!(setup.app.agent_link.activity_text(clock()).is_none());
    assert!(setup.app.agent_link.last_activity.is_none());
}

#[test]
fn single_call_batches_describe_the_action_and_previews_are_identified() {
    let mut setup = Setup::paired();
    let calls = json!([{"tool": "create_board", "arguments": board("Side", 0.)}]);
    assert_eq!(setup.call("run_batch", json!({"calls": calls, "dry_run": true}))["ok"], true);
    assert_eq!(setup.app.agent_link.activity_text(clock()), Some("AI: Previewing changes…".into()));
    assert!(setup.app.doc.model.objects.is_empty());

    assert_eq!(setup.call("run_batch", json!({"calls": calls}))["ok"], true);
    assert_eq!(setup.app.agent_link.activity_text(clock()), Some("AI: Creating geometry…".into()));
    setup.app.doc_epoch += 1;
    setup.poll();
    assert!(setup.app.agent_link.activity_text(clock()).is_none(), "activity belongs to its project");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn rendering_activity_stays_visible_until_the_render_finishes() {
    let mut setup = Setup::paired();
    setup.call("agent_activity", json!({"phase": "analyzing"}));
    // Hold a render open deterministically without running a GPU render.
    let (tx, rx) = std::sync::mpsc::channel();
    setup.app.agent_link.rendering = Some(("render".into(), rx, setup.app.doc_epoch));
    let later = clock() + ACTIVITY_LINGER * 10.;
    assert_eq!(setup.app.agent_link.activity_text(later), Some("AI: Rendering a view…".into()));
    // Concurrent read calls must not hide an in-progress render.
    assert_eq!(setup.call("get_scene", json!({}))["ok"], true);
    assert_eq!(setup.app.agent_link.activity_text(later), Some("AI: Rendering a view…".into()));
    tx.send((true, json!({"png_base64": "test"}))).unwrap();
    setup.poll();
    let (_, at) = setup.app.agent_link.last_activity.unwrap();
    assert!(setup.app.agent_link.rendering.is_none());
    assert_eq!(setup.app.agent_link.activity_text(at), Some("AI: Working on the project…".into()));
    assert!(setup.app.agent_link.activity_text(at + 3600.).is_some());
    assert_eq!(setup.call("agent_activity", json!({"phase": "finished"}))["ok"], true);
    assert!(setup.app.agent_link.activity_text(clock()).is_none());

    let (tx, rx) = std::sync::mpsc::channel();
    setup.app.agent_link.rendering = Some(("old-project-render".into(), rx, setup.app.doc_epoch));
    setup.app.doc_epoch += 1;
    setup.poll();
    assert!(setup.app.agent_link.activity_text(clock()).is_none(), "the previous project's render stays hidden");
    tx.send((true, json!({"png_base64": "test"}))).unwrap();
    setup.poll();
    assert!(setup.app.agent_link.activity_text(clock()).is_none(), "finishing an old render does not revive its activity");
}

#[test]
fn a_batch_is_one_step_all_or_nothing_and_a_dry_run_changes_nothing() {
    let mut setup = Setup::paired();
    let calls = json!([
        {"tool": "create_board", "arguments": board("Left", 0.)},
        {"tool": "create_board", "arguments": board("Right", 700.)},
        {"tool": "get_object", "arguments": {"id": "$1.created[0]"}},
    ]);
    let answer = setup.call("run_batch", json!({"calls": calls}));
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["result"]["results"].as_array().unwrap().len(), 3);
    assert_eq!(labels(&setup.app), ["Agent: create_board"]);
    assert_eq!(setup.app.doc.model.root_entities().len(), 2);

    let failing = json!([
        {"tool": "create_board", "arguments": board("Top", 0.)},
        {"tool": "move", "arguments": {"ids": [999_999], "delta_mm": [1, 0, 0]}},
    ]);
    let answer = setup.call("run_batch", json!({"calls": failing}));
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["result"]["failed_call"], 2);
    assert_eq!(setup.app.doc.model.root_entities().len(), 2, "nothing of a failed batch stays");

    let dry = json!([{"tool": "create_board", "arguments": board("Trial", 0.)}]);
    let answer = setup.call("run_batch", json!({"calls": dry, "dry_run": true}));
    assert_eq!(answer["ok"], true);
    assert_eq!(answer["result"]["dry_run"], true);
    assert_eq!(setup.app.doc.model.root_entities().len(), 2);
    assert_eq!(labels(&setup.app).len(), 1);
}

#[test]
fn the_designer_mid_operation_grants_access_and_their_operation_is_cancelled() {
    let mut setup = Setup::paired();
    setup.app.line_start = Some(DVec3::ZERO);
    let id = setup.send("create_board", board("Side", 0.));
    let scene = setup.send("get_scene", json!({}));
    setup.poll();
    assert!(setup.app.agent_link.asking, "the designer is asked first");
    let sent = setup.wire.sent();
    assert!(!sent.iter().any(|f| f["id"] == id));
    assert!(sent.iter().any(|f| f["id"] == scene), "the read queued behind it does not wait");
    assert!(setup.app.doc.model.objects.is_empty());

    setup.app.grant_agent_access(&setup.ctx);
    assert!(setup.app.line_start.is_none(), "granting cancels the designer's line");
    setup.poll();
    let answer = setup.answer(&id).unwrap();
    assert_eq!(answer["ok"], true);
    assert_eq!(setup.app.agent_link.control, Control::Agent);
    assert!(!setup.app.agent_link.asking);

    // With access granted, a new operation of the designer gives way.
    setup.app.line_start = Some(DVec3::ZERO);
    let answer = setup.call("create_board", board("Other", 700.));
    assert_eq!(answer["ok"], true);
    assert!(setup.app.line_start.is_none());
}

#[test]
fn reads_run_while_the_designer_works_and_a_denial_refuses_changes() {
    let mut setup = Setup::paired();
    setup.app.line_start = Some(DVec3::ZERO);
    let scene = setup.call("get_scene", json!({}));
    assert_eq!(scene["ok"], true, "reading never needs a grant");
    assert!(!setup.app.agent_link.asking);

    let id = setup.send("create_board", board("Side", 0.));
    setup.poll();
    assert!(setup.app.agent_link.asking);
    setup.app.agent_link.deny();
    let answer = setup.answer(&id).unwrap();
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["result"]["error"], "The designer denied access to the project");
    assert!(answer["result"]["hint"].is_string());
    assert!(setup.app.line_start.is_some(), "the designer keeps working");

    // While they keep working, further changes are refused without asking.
    let again = setup.call("create_board", board("Again", 0.));
    assert_eq!(again["ok"], false);
    assert!(!setup.app.agent_link.asking);

    // Once they finish, the agent may edit again.
    setup.app.line_start = None;
    let answer = setup.call("create_board", board("Later", 0.));
    assert_eq!(answer["ok"], true, "{answer}");
}

#[test]
fn taking_control_makes_changes_wait_until_access_is_granted_or_released() {
    let mut setup = Setup::paired();
    setup.call("create_board", board("Side", 0.));
    let now = clock();
    assert!(setup.app.agent_link.editing(now), "the toolbar offers Take control");

    setup.app.agent_link.take_control();
    assert_eq!(setup.app.agent_link.control, Control::Designer);
    let id = setup.send("create_board", board("Next", 700.));
    setup.poll();
    assert!(setup.app.agent_link.asking, "changes wait for a grant while the designer has control");
    assert!(setup.answer(&id).is_none());

    setup.app.agent_link.release_control();
    setup.poll();
    assert_eq!(setup.answer(&id).unwrap()["ok"], true);
    assert_eq!(setup.app.agent_link.control, Control::Shared);
}

#[test]
fn shared_projects_without_edit_access_stay_read_only() {
    let mut setup = Setup::paired();
    setup.share();
    let answer = setup.call("create_board", board("Side", 0.));
    assert_eq!(answer["ok"], false, "{answer}");
    assert!(setup.app.doc.model.objects.is_empty());
    assert!(setup.app.doc.history.labels().next().is_none());
    assert_eq!(setup.call("get_scene", json!({}))["ok"], true, "reading is still allowed");
}

#[test]
fn a_call_queued_for_a_project_that_was_replaced_is_refused() {
    let mut setup = Setup::paired();
    setup.app.project.external_change = true; // a file operation blocks calls
    let id = setup.send("create_board", board("Side", 0.));
    setup.poll();
    assert!(setup.answer(&id).is_none(), "it waits while the project is blocked");
    setup.app.doc_epoch += 1;
    setup.app.project.external_change = false;
    setup.poll();
    let answer = setup.answer(&id).unwrap();
    assert_eq!(answer["result"]["error"], "The open project changed before this call ran");
    assert!(setup.app.doc.model.objects.is_empty());
}

#[test]
fn malformed_calls_are_answered_with_an_error() {
    let mut setup = Setup::paired();
    setup.wire.push(json!({"type": "call", "id": "x", "name": "move", "arguments": [1, 2]}));
    setup.poll();
    let answer = setup.answer("x").unwrap();
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["result"]["error"], "The arguments must be a JSON object");
    let nested = setup.call("run_batch", json!({"calls": [{"tool": "undo"}]}));
    assert_eq!(nested["ok"], false);
}

#[test]
fn rendered_views_come_back_as_png() {
    let mut setup = Setup::paired();
    setup.call("create_board", board("Side", 0.));
    let first = setup.send("render_view", json!({"view": "front", "width": 200, "height": 150}));
    let second = setup.send("render_view", json!({"view": "top", "width": 200, "height": 150}));
    let scene = setup.send("get_scene", json!({}));
    setup.poll();
    assert!(setup.answer(&scene).is_some(), "reads do not wait for a render");
    for id in [first, second] {
        let answer = setup.wait_for(&id);
        assert_eq!(answer["ok"], true, "{answer}");
        assert!(answer["result"]["png_base64"].as_str().unwrap().starts_with("iVBOR"));
    }
}

#[test]
fn reads_behind_a_change_waiting_for_a_grant_still_run() {
    let mut setup = Setup::paired();
    setup.app.line_start = Some(DVec3::ZERO);
    let change = setup.send("create_board", board("Side", 0.));
    let later = setup.send("create_board", board("Other", 700.));
    let scene = setup.send("get_scene", json!({}));
    setup.poll();
    let sent = setup.wire.sent();
    assert!(sent.iter().any(|f| f["id"] == scene && f["ok"] == true), "the read is not stuck behind the change");
    assert!(!sent.iter().any(|f| f["id"] == change || f["id"] == later));
    assert!(setup.app.agent_link.asking);

    setup.app.line_start = None;
    setup.poll();
    let sent = setup.wire.sent();
    assert!(sent.iter().any(|f| f["id"] == change && f["ok"] == true));
    assert!(sent.iter().any(|f| f["id"] == later && f["ok"] == true));
    assert_eq!(setup.app.doc.model.root_entities().len(), 2);
}

#[test]
fn an_edit_waits_for_a_shared_lease_on_its_way_instead_of_failing_as_read_only() {
    let mut setup = Setup::paired();
    let made = setup.call("create_board", board("Side", 0.));
    let board_id = made["result"]["created"][0].as_u64().unwrap();
    setup.share();
    let lease = BTreeSet::from([board_id]);
    setup.app.selected = BTreeSet::new();
    setup.app.simulate_shared_access("edit", lease.clone(), BTreeSet::new());
    let id = setup.send("move", json!({"ids": [board_id], "delta_mm": [10, 0, 0]}));
    setup.poll();
    assert!(setup.answer(&id).is_none(), "the edit waits for the server to confirm the lease");

    setup.app.selected = lease.clone();
    setup.app.simulate_shared_access("edit", lease.clone(), lease);
    let answer = setup.wait_for(&id);
    assert_eq!(answer["ok"], true, "{answer}");

    // A view-only share is read-only at once.
    setup.app.simulate_shared_access("view", BTreeSet::new(), BTreeSet::new());
    let answer = setup.call("create_board", board("Other", 700.));
    assert_eq!(answer["ok"], false);
    assert!(answer["result"]["error"].as_str().unwrap().contains("read-only"), "{answer}");
}

#[test]
fn an_agent_selection_in_a_shared_project_asks_the_server_for_its_lease() {
    let mut setup = Setup::paired();
    let a = setup.call("create_board", board("Left", 0.))["result"]["created"][0].as_u64().unwrap();
    let b = setup.call("create_board", board("Right", 700.))["result"]["created"][0].as_u64().unwrap();
    setup.share();
    let lease = BTreeSet::from([a, b]);
    setup.app.selected = lease.clone();
    setup.app.simulate_shared_access("edit", lease.clone(), lease);
    // Agent calls run in `App::logic`, before the frame snapshots the
    // selection, so the change must be reported to sharing explicitly;
    // otherwise later edits wait for a lease that is never requested.
    let answer = setup.call("select", json!({"ids": [a]}));
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(setup.app.selected, BTreeSet::from([a]));
    let (desired, dirty) = setup.app.requested_shared_selection();
    assert_eq!(desired, &BTreeSet::from([a]));
    assert!(dirty, "the lease request is sent to the server");
}

#[test]
fn a_result_too_large_for_the_bridge_becomes_an_error() {
    let mut setup = Setup::paired();
    setup.app.agent_link.max_result_bytes = 256;
    let answer = setup.call("create_board", board("Side", 0.));
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["result"]["applied"], true, "the agent learns the change stayed: {answer}");
    assert!(answer["result"]["hint"].is_string());
    assert_eq!(setup.app.agent_link.queue.len(), 0);
    assert!(setup.app.agent_link.connected(), "the connection stays up");
}

#[test]
fn bridge_refusals_are_shown_in_the_designers_language() {
    let mut setup = Setup::new();
    setup.poll();
    setup.wire.push(json!({"type": "error", "code": pairing::refusal::APP_BUSY, "message": "another window"}));
    setup.poll();
    assert_eq!(setup.app.agent_link.status, Status::Error(tr!("agent_link.error.app_busy").to_owned()));
}

#[test]
fn changing_calls_are_recognized() {
    assert!(changes_model("create_board", &json!({})));
    assert!(!changes_model("get_scene", &json!({})));
    assert!(changes_model("undo", &json!({})));
    assert!(!changes_model("render_view", &json!({})));
    let batch = json!({"calls": [{"tool": "get_scene"}, {"tool": "move"}]});
    assert!(changes_model("run_batch", &batch));
    assert!(!changes_model("run_batch", &json!({"calls": [{"tool": "get_scene"}]})));
    let mut dry = batch.clone();
    dry["dry_run"] = json!(true);
    assert!(!changes_model("run_batch", &dry));

    // Selecting changes no model but still needs a grant.
    assert!(!changes_model("select", &json!({"ids": [1]})));
    assert!(needs_grant("select", &json!({"ids": [1]})));
    let selecting = json!({"calls": [{"tool": "get_scene"}, {"tool": "select", "arguments": {"ids": [1]}}]});
    assert!(needs_grant("run_batch", &selecting));
    let mut dry = selecting.clone();
    dry["dry_run"] = json!(true);
    assert!(!needs_grant("run_batch", &dry), "a dry run leaves the selection alone");
    assert!(!needs_grant("get_selection", &json!({})));
    assert!(needs_grant("set_stock_price", &json!({})));
    assert!(!changes_model("set_stock_price", &json!({})));
    let pricing = json!({"calls": [{"tool": "set_finish_product"}]});
    assert!(needs_grant("run_batch", &pricing));
    let dry_pricing = json!({"dry_run": true, "calls": pricing["calls"]});
    assert!(!needs_grant("run_batch", &dry_pricing));
}

#[test]
fn a_selection_waits_while_the_designer_is_mid_operation() {
    let mut setup = Setup::paired();
    let made = setup.call("create_board", board("Side", 0.));
    let id = made["result"]["created"][0].as_u64().unwrap();
    setup.app.selected.clear();
    setup.app.line_start = Some(DVec3::ZERO);
    let select = setup.send("select", json!({"ids": [id]}));
    let batch = setup.send("run_batch", json!({"calls": [{"tool": "select", "arguments": {"ids": [id]}}]}));
    setup.poll();
    assert!(setup.app.agent_link.asking, "the designer is asked first");
    assert!(setup.answer(&select).is_none());
    assert!(setup.app.selected.is_empty(), "the selection under their operation is untouched");

    setup.app.line_start = None;
    setup.poll();
    let sent = setup.wire.sent();
    assert!(sent.iter().any(|f| f["id"] == select && f["ok"] == true));
    assert!(sent.iter().any(|f| f["id"] == batch && f["ok"] == true));
    assert_eq!(setup.app.selected, BTreeSet::from([id]));
}

#[test]
fn a_finished_move_copy_does_not_keep_the_designer_busy() {
    let mut setup = Setup::paired();
    let model = setup.app.doc.model.clone();
    setup.app.last_move_copy = Some(MoveCopy { base: model.clone(), source: model, delta: DVec3::X });
    assert!(!setup.app.user_operation_active(), "an idle designer after a Move-copy is not busy");
    let answer = setup.call("create_board", board("Side", 0.));
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(setup.app.last_move_copy.is_none(), "the agent's edit ends the array offer, like any edit");

    // Typing an array count is an operation.
    let model = setup.app.doc.model.clone();
    setup.app.last_move_copy = Some(MoveCopy { base: model.clone(), source: model, delta: DVec3::X });
    setup.app.length_input = "x3".into();
    assert!(setup.app.user_operation_active());
}

#[test]
fn the_dialog_closes_when_queued_changes_no_longer_need_a_grant() {
    let mut setup = Setup::paired();
    setup.app.line_start = Some(DVec3::ZERO);
    let ids: Vec<String> =
        (0..CALLS_PER_FRAME + 4).map(|i| setup.send("create_board", board(&format!("B{i}"), i as f64 * 700.))).collect();
    setup.poll();
    assert!(setup.app.agent_link.asking);

    // The designer presses Escape: the changes run without a grant, over
    // several frames, and the dialog goes away at once.
    setup.app.line_start = None;
    setup.poll();
    assert!(setup.app.agent_link.waiting_changes() > 0, "some calls wait for the next frame");
    assert!(!setup.app.agent_link.asking, "no grant is needed any more");
    setup.poll();
    let sent = setup.wire.sent();
    for id in &ids {
        assert!(sent.iter().any(|f| f["id"] == *id && f["ok"] == true), "{id} ran");
    }
}

#[test]
fn setup_snippets_keep_the_token_out_of_program_arguments() {
    let tool = TOOL_ON_PATH;
    assert_eq!(claude_command(tool, "T", DEFAULT_PORT), "claude mcp add benchup -e BENCHUP_AGENT_TOKEN=T -- benchup bridge");
    assert!(claude_command(tool, "T", 5000).ends_with("benchup bridge --port 5000"));
    assert_eq!(codex_command(tool, "T", DEFAULT_PORT), "codex mcp add benchup --env BENCHUP_AGENT_TOKEN=T -- benchup bridge");
    let config: Value = serde_json::from_str(&mcp_json(tool, "T", DEFAULT_PORT)).unwrap();
    assert_eq!(config["mcpServers"]["benchup"]["command"], "benchup");
    assert_eq!(config["mcpServers"]["benchup"]["args"], json!(["bridge"]));
    assert_eq!(config["mcpServers"]["benchup"]["env"]["BENCHUP_AGENT_TOKEN"], "T");
    assert!(shell_setup(tool, "T", 5000).contains("BENCHUP_BRIDGE_PORT=5000"));
    assert!(shell_setup(tool, "T", 5000).ends_with("\nbenchup scene --live"));
    assert_eq!(ui::masked("abcd-1234").chars().rev().take(4).collect::<String>(), "4321");
}

#[test]
fn setup_snippets_name_the_shipped_tool_by_its_path() {
    // Plain names and paths stay readable; anything a shell would split or
    // expand is quoted for the shell of that platform.
    assert_eq!(posix_word("benchup"), "benchup");
    assert_eq!(posix_word("/Applications/BenchUp.app/Contents/MacOS/benchup"), "/Applications/BenchUp.app/Contents/MacOS/benchup");
    assert_eq!(posix_word("/Users/ana/My Apps/BenchUp.app/Contents/MacOS/benchup"), "'/Users/ana/My Apps/BenchUp.app/Contents/MacOS/benchup'");
    assert_eq!(posix_word("/Users/o'neil/$HOME/benchup"), r"'/Users/o'\''neil/$HOME/benchup'");
    assert_eq!(windows_word("benchup"), "benchup");
    let installed = r"C:\Users\Ana Ruiz\AppData\Local\io.github.BenchUp3D.BenchUp\current\benchup.exe";
    assert_eq!(windows_word(installed), format!("\"{installed}\""));
    // Git Bash would drop unquoted backslashes, so a path is always quoted.
    assert_eq!(windows_word(r"C:\BenchUp\benchup.exe"), r#""C:\BenchUp\benchup.exe""#);

    let tool = if cfg!(windows) { installed } else { "/Users/ana/My Apps/BenchUp.app/Contents/MacOS/benchup" };
    let word = if cfg!(windows) { windows_word(tool) } else { posix_word(tool) };
    assert_ne!(word, tool, "this path needs quoting");
    assert_eq!(claude_command(tool, "T", 5000), format!("claude mcp add benchup -e BENCHUP_AGENT_TOKEN=T -- {word} bridge --port 5000"));
    assert_eq!(codex_command(tool, "T", DEFAULT_PORT), format!("codex mcp add benchup --env BENCHUP_AGENT_TOKEN=T -- {word} bridge"));
    assert_eq!(shell_setup(tool, "T", DEFAULT_PORT), format!("export BENCHUP_AGENT_TOKEN=T\n{word} scene --live"));
    // JSON does its own escaping: the client must read back the exact path.
    let config: Value = serde_json::from_str(&mcp_json(tool, "T", DEFAULT_PORT)).unwrap();
    assert_eq!(config["mcpServers"]["benchup"]["command"], tool);
    assert!(!mcp_json(tool, "T", DEFAULT_PORT).contains('\''));
}

/// A desktop package ships the tool in the app's own directory. This runs a
/// copy of the test executable from such a directory and checks which command
/// the snippets name there.
#[test]
fn setup_snippets_name_the_tool_shipped_beside_the_app() {
    const CHILD: &str = "BENCHUP_SETUP_TOOL_CHILD";
    if let Some(expected) = std::env::var_os(CHILD) {
        let tool = setup_tool();
        if expected == TOOL_ON_PATH {
            assert_eq!(tool, TOOL_ON_PATH);
        } else {
            // The system may spell the same directory in more than one way.
            assert_eq!(std::fs::canonicalize(tool).unwrap(), std::fs::canonicalize(&expected).unwrap());
            let config: Value = serde_json::from_str(&SetupTab::Mcp.command(tool, TOKEN, DEFAULT_PORT)).unwrap();
            assert_eq!(config["mcpServers"]["benchup"]["command"], tool);
            let command = SetupTab::ClaudeCode.command(tool, TOKEN, DEFAULT_PORT);
            assert!(command.ends_with(&format!("-- {} bridge", shell_word(tool))), "{command}");
            assert_ne!(shell_word(tool), tool, "the folder name has a space");
        }
        return;
    }
    let this = std::env::current_exe().unwrap();
    let directory = tempfile::tempdir().unwrap();
    for (folder, stable) in [
        ("My Apps/BenchUp.app/Contents/MacOS", true),
        // Neither location exists any more once the app has closed.
        ("AppTranslocation/0A1B/d/BenchUp.app/Contents/MacOS", false),
        (".mount_BenchUa1B2c3/usr/bin", false),
    ] {
        let folder = directory.path().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let app = folder.join(format!("benchup-app{}", std::env::consts::EXE_SUFFIX));
        std::fs::hard_link(&this, &app).or_else(|_| std::fs::copy(&this, &app).map(drop)).unwrap();
        let tool = folder.join(crate::bundled_cli::FILE_NAME);
        std::fs::write(&tool, b"").unwrap();
        let expected = if stable { tool.into_os_string() } else { TOOL_ON_PATH.into() };
        let result = std::process::Command::new(&app)
            .args(["--exact", "app::agent_link::tests::setup_snippets_name_the_tool_shipped_beside_the_app", "--nocapture"])
            .env(CHILD, &expected)
            .env_remove("APPDIR")
            .output()
            .unwrap();
        let output = String::from_utf8_lossy(&result.stdout);
        // "1 passed" shows that the copy ran this test and did not skip it.
        assert!(
            result.status.success() && output.contains("1 passed"),
            "{folder:?}\n{output}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

fn setup_ui_frame(setup: &mut Setup, events: Vec<egui::Event>, settings: bool) -> egui::FullOutput {
    let ctx = setup.ctx.clone();
    ctx.run_test_ui(egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 1100.))),
        events,
        ..Default::default()
    }, |ui| {
        if settings {
            setup.app.agent_link_settings(ui);
        }
        setup.app.agent_refresh_window(&ctx);
    })
}

fn setup_text_rect(output: &egui::FullOutput, label: &str) -> Rect {
    fn find(shape: &egui::Shape, label: &str) -> Option<Rect> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(Rect::from_min_size(text.pos, text.galley.size())),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
            _ => None,
        }
    }
    output.shapes.iter().find_map(|shape| find(&shape.shape, label)).unwrap_or_else(|| panic!("missing text: {label}"))
}

fn setup_ui_click(setup: &mut Setup, pos: Pos2, settings: bool) -> egui::FullOutput {
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    setup_ui_frame(setup, vec![egui::Event::PointerMoved(pos), button(true)], settings);
    setup_ui_frame(setup, vec![egui::Event::PointerMoved(pos), button(false)], settings)
}

#[test]
fn setup_tabs_display_and_copy_the_selected_command() {
    let mut setup = Setup::new();
    setup.app.general_settings.agent.port = 5000;
    for tab in SetupTab::ALL {
        setup.app.agent_link.setup_tab = tab;
        setup_ui_frame(&mut setup, vec![], true);
        let output = setup_ui_frame(&mut setup, vec![], true);
        let expected = tab.command(setup_tool(), TOKEN, 5000);
        let displayed = tab.command(setup_tool(), &"•".repeat(TOKEN.chars().count()), 5000);
        let code = setup_text_rect(&output, &displayed);
        assert!(code.width() > 100. && code.height() > 10., "the command stays visible");
        assert!(code.left() >= 0. && code.right() <= 1000., "the command stays inside the settings panel");
        assert!(!displayed.contains(TOKEN));
        assert_eq!(displayed.chars().count(), expected.chars().count(), "masking preserves selection offsets");
        let copy = setup_text_rect(&output, "Copy");
        assert!(copy.left() > code.right(), "Copy stays to the right of the selectable command");
        assert!((copy.top() - code.top()).abs() < 4., "Copy shares the command's first line instead of stacking above it");
        let output = setup_ui_click(&mut setup, copy.center(), true);
        assert!(output.platform_output.commands.iter().any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == &expected)));

        // Keyboard copying must work too, despite the token's painted mask.
        setup_ui_click(&mut setup, code.center(), true);
        setup_ui_frame(&mut setup, vec![egui::Event::Key {
            key: Key::A, physical_key: None, pressed: true, repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }], true);
        let output = setup_ui_frame(&mut setup, vec![egui::Event::Copy], true);
        assert!(output.platform_output.commands.iter().any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == &expected)), "keyboard copy includes the actual token");
    }
}

#[test]
fn refreshing_a_token_requires_confirmation_and_cancel_keeps_the_token() {
    let mut setup = Setup::new();
    setup_ui_frame(&mut setup, vec![], true);
    let output = setup_ui_frame(&mut setup, vec![], true);
    setup_ui_click(&mut setup, setup_text_rect(&output, "Refresh token").center(), true);
    assert!(setup.app.agent_link.refresh_confirmation);
    assert_eq!(setup.app.agent_link.token.as_deref(), Some(TOKEN), "requesting refresh does not replace the token");

    setup_ui_frame(&mut setup, vec![], false);
    let output = setup_ui_frame(&mut setup, vec![], false);
    let cancel = setup_text_rect(&output, "Cancel");
    let refresh = setup_text_rect(&output, "Refresh token");
    assert!(cancel.center().x > refresh.center().x, "Cancel is the rightmost action");
    setup_ui_click(&mut setup, cancel.center(), false);
    assert!(!setup.app.agent_link.refresh_confirmation);
    assert_eq!(setup.app.agent_link.token.as_deref(), Some(TOKEN));

    setup.app.agent_link.request_token_refresh();
    setup_ui_frame(&mut setup, vec![], false);
    setup_ui_frame(&mut setup, vec![egui::Event::Key {
        key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
    }], false);
    assert!(!setup.app.agent_link.refresh_confirmation);
    assert_eq!(setup.app.agent_link.token.as_deref(), Some(TOKEN));

    setup.app.agent_link.request_token_refresh();
    setup_ui_frame(&mut setup, vec![], false);
    let output = setup_ui_frame(&mut setup, vec![], false);
    setup_ui_click(&mut setup, setup_text_rect(&output, "Refresh token").center(), false);
    assert!(!setup.app.agent_link.refresh_confirmation);
    assert_ne!(setup.app.agent_link.token.as_deref(), Some(TOKEN));
    let mut restored = AgentLink::with_connector(Box::new(Fake::default()));
    restored.token_slot = Some(setup._dir.path().to_owned());
    restored.load_token();
    assert_eq!(restored.token, setup.app.agent_link.token, "the confirmed token is saved immediately");
}

#[test]
fn preferences_default_off_and_older_settings_load() {
    let settings: settings::GeneralSettings = serde_json::from_str(r#"{"show_fps": true}"#).unwrap();
    assert_eq!(settings.agent, Preferences { enabled: false, port: DEFAULT_PORT });
    let mut saved = settings::GeneralSettings::default();
    saved.agent = Preferences { enabled: true, port: 5000 };
    let restored: settings::GeneralSettings = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
    assert_eq!(restored.agent, saved.agent);
    let mut low = Preferences { enabled: true, port: 80 };
    low.normalize();
    assert_eq!(low.port, DEFAULT_PORT);
}

#[test]
fn the_token_is_made_once_and_kept_on_this_device() {
    let dir = tempfile::tempdir().unwrap();
    let mut link = AgentLink::with_connector(Box::new(Fake::default()));
    link.token_slot = Some(dir.path().to_owned());
    let token = link.ensure_token(0.).unwrap();
    assert_eq!(token.len(), 36);
    let mut again = AgentLink::with_connector(Box::new(Fake::default()));
    again.token_slot = Some(dir.path().to_owned());
    again.load_token();
    assert_eq!(again.token.as_deref(), Some(token.as_str()));
    again.regenerate();
    assert_ne!(again.token.as_deref(), Some(token.as_str()));

    let mut broken = AgentLink::with_connector(Box::new(Fake::default()));
    broken.token_slot = Some(dir.path().join("empty"));
    broken.generator = || Err("no randomness".into());
    assert!(broken.ensure_token(0.).is_none(), "no weak token is ever made");
}

#[test]
fn a_token_that_cannot_be_made_is_not_retried_every_frame() {
    static TRIES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = tempfile::tempdir().unwrap();
    let mut link = AgentLink::with_connector(Box::new(Fake::default()));
    link.token_slot = Some(dir.path().to_owned());
    link.generator = || {
        TRIES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err("no randomness".into())
    };
    for frame in 0..100 {
        assert!(link.ensure_token(f64::from(frame) / 60.).is_none());
    }
    assert_eq!(TRIES.load(std::sync::atomic::Ordering::SeqCst), 1);
    link.ensure_token(TOKEN_RETRY + 1.);
    assert_eq!(TRIES.load(std::sync::atomic::Ordering::SeqCst), 2, "it tries again later");
}

#[test]
fn a_token_that_cannot_be_saved_is_not_used() {
    let dir = tempfile::tempdir().unwrap();
    let mut link = AgentLink::with_connector(Box::new(Fake::default()));
    link.token_slot = Some(dir.path().to_owned());
    let saved = link.ensure_token(0.).unwrap();

    // Storage becomes unwritable (a file where the directory should be).
    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, "").unwrap();
    link.token_slot = Some(blocked.join("slot"));
    link.regenerate();
    assert!(link.token_error.is_some());
    assert_eq!(link.token.as_deref(), Some(saved.as_str()), "the saved token stays in use");

    // With nothing saved yet, no unsaved token is handed out.
    let mut fresh = AgentLink::with_connector(Box::new(Fake::default()));
    fresh.token_slot = Some(blocked.join("slot"));
    assert!(fresh.ensure_token(0.).is_none());
    assert!(fresh.token_error.is_some());
}
