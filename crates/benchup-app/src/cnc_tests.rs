use super::*;
use benchup_core::StockMaterial;
use std::io::{Cursor, Read};

fn job(model: &Model) -> Job {
    Job::collect(model, "Test".into(), None, &Default::default())
}

#[test]
fn birdhouse_dowel_cuts_stay_closed_after_rigid_transforms() {
    let original = crate::project_files::decode(include_bytes!(
        "../../../assets/start/birdhouse.bup"
    )).unwrap().model;
    let roots = original.root_entities();
    let delta = DVec3::new(0.143, 0.342, -0.232);
    let pivot = DVec3::new(1.75, 2., -3.52);
    let scene = |model: &Model| Job::collect_scene(model, "Birdhouse".into(), None, &Default::default());
    let (baseline, mut solid) = scene(&original);
    assert_eq!(baseline.joints.len(), 8);
    assert_eq!(baseline.parts.len(), 6);
    assert!(baseline.errors.is_empty());
    let mut largest_volume_error = 0.0_f64;
    for (p, angle, t) in [
        (pivot, 90., 4.), (pivot, 90., 0.), (DVec3::ZERO, 90., 0.), (DVec3::ZERO, 90., 4.),
        (pivot, 0., 4.), (pivot, 89.99, 4.), (pivot, 90.01, 4.), (pivot, 180., 4.),
        (pivot, 270., 4.), (pivot, 30., 4.), (pivot, 15., 4.), (pivot, 60., 4.),
        (pivot, 90., 3.), (pivot, 90., 2.), (pivot, 90., 1.), (pivot, 90., 5.),
        (pivot, 90., 10.), (pivot, 90., -4.),
    ] {
        let mut model = original.clone();
        if angle != 0. {
            model.rotate_selection(&roots, p, DVec3::X, angle).unwrap();
        }
        if t != 0. {
            model.move_selection(&roots, delta * t).unwrap();
        }
        let (cnc, mut machined) = scene(&model);
        assert!(cnc.errors.is_empty(), "{angle}° at {p:?}, offset {t}: {:?}", cnc.errors);
        assert_eq!(cnc.parts.len(), baseline.parts.len());
        assert_eq!(cnc.joints.len(), baseline.joints.len());
        machined.validate().unwrap();
        for part in &cnc.parts {
            let id = part.object.unwrap();
            let source = baseline.parts.iter().find(|s| s.object == Some(id)).unwrap();
            assert_eq!(part.operations.len(), source.operations.len());
            assert_eq!(part.ready(), source.ready());
            let mut sizes = [part.size.to_array(), source.size.to_array()];
            for dims in &mut sizes {
                dims.sort_by(f64::total_cmp);
            }
            for (a, b) in sizes[0].iter().zip(sizes[1]) {
                assert!((a - b).abs() < 0.001, "{id} at {angle}°: {sizes:?}");
            }
            // solid_volume resolves the selection in the current editing context.
            // Compare individual boards even when several form one assembly.
            solid.edit_context = solid.parent(id);
            machined.edit_context = machined.parent(id);
            let error = (solid.solid_volume(id).unwrap() - machined.solid_volume(id).unwrap()).abs();
            largest_volume_error = largest_volume_error.max(error);
            assert!(error < 1e-9, "{id} at {angle}°: {error}");
        }
    }
    eprintln!("VOLUME_ERROR {largest_volume_error:e}");
}

#[test]
fn cnc_examples() {
    for (bytes, n) in [
        (
            include_bytes!("../../../assets/start/bookshelf.bup").as_slice(),
            9,
        ),
        (
            include_bytes!("../../../assets/start/birdhouse.bup").as_slice(),
            6,
        ),
    ] {
        let doc = crate::project_files::decode(bytes).unwrap();
        let boards = doc
            .model
            .objects
            .keys()
            .filter(|&&id| doc.model.is_board_object(id));
        assert_eq!(boards.count(), n);
        assert_eq!(doc.model.connections.len(), 8);
        let j = job(&doc.model);
        assert_eq!(j.joints.len(), 8);
        assert!(j.errors.is_empty(), "{:?}", j.errors);
        assert_eq!(j.parts.len(), n);
        if n == 9 {
            let back = j.parts.iter().find(|p| p.object == Some(186)).unwrap();
            assert!((back.size.z - 6.).abs() < EPS);
            assert_eq!(back.stock_lwt.unwrap()[2], 18.);
            assert!(!back.ready());
        } else {
            let front = j.parts.iter().find(|p| p.object == Some(1213)).unwrap();
            assert!(j.joints.values().all(|j| j.kind == "Dowel"));
            assert!((front.source_planes[&987][0] - 204.).abs() < EPS);
            assert!((front.source_planes[&1145][0] - 208.5).abs() < EPS);
            assert!(!front.angled_faces.is_empty());
            assert!(front.size.x < 204.);
            assert_eq!(
                front
                    .operations
                    .iter()
                    .filter(|op| op.role == Role::DrillThrough && op.drill.is_some())
                    .count(),
                1
            );
            assert!(
                front
                    .operations
                    .iter()
                    .any(|op| op.circle.is_some_and(|(_, d)| (d - 32.).abs() < EPS))
            );
            assert!(!front.ready());
            let one = Job::collect(
                &doc.model,
                doc.name,
                Some(Ids::from([1213])),
                &Default::default(),
            );
            assert_eq!(one.parts.len(), 1);
            assert_eq!(one.parts[0].size, front.size);
        }
    }
}

fn blank() -> Model {
    let x = DVec3::X * 0.3;
    let y = DVec3::Y * 0.2;
    Model::solid_from_rectangle([DVec3::ZERO, x, x + y, y], DVec3::Z * 0.018).unwrap()
}
fn group(m: &mut Model) -> u64 {
    let id = m.make_object(&m.root_entities(), false, "Panel").unwrap();
    m.objects.get_mut(&id).unwrap().stock_material = Some(StockMaterial {
        name: "Ply".into(),
        dimensions: [180, 12200, 24400],
        species: Default::default(),
    });
    id
}
fn bore(m: &mut Model, x: f64, depth: Option<f64>) {
    let center = DVec3::new(x, 0.04, 0.018);
    let face = m
        .faces
        .values()
        .find(|f| {
            m.face_contains(f, center, false)
                && f.vertices.iter().all(|v| m.vertices[v].position.z > 0.017)
        })
        .unwrap()
        .id;
    m.drill(face, center, 0.005, depth).unwrap();
}
#[test]
fn birdhouse_front_dowels_keep_small_faces_after_width_change() {
    let mut m = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
        .unwrap()
        .model;
    // Preserve the exact result of repeated width and diameter edits.
    // Rounded coordinates change the triangulation of the dowel cuts.
    m.define_length(Some("Width"), "Width", 0.209).unwrap();
    let points: std::collections::BTreeMap<u64, DVec3> = serde_json::from_str(
        include_str!("../tests/data/birdhouse-209mm-27mm.json")
    ).unwrap();
    for (id, position) in points {
        m.vertices.get_mut(&id).unwrap().position = position;
    }
    m.validate().unwrap();
    let j = job(&m);
    assert!(j.errors.is_empty(), "{:?}", j.errors);
    assert_eq!(j.joints.len(), 8);
    assert_eq!(j.parts.len(), 6);
    let front = j.parts.iter().find(|p| p.object == Some(1213)).unwrap();
    assert!(
        front
            .operations
            .iter()
            .any(|op| op.role == Role::DrillThrough
                && op.circle.is_some_and(|(_, d)| (d - 27.).abs() < 1e-6))
    );
}

#[test]
fn cnc_rotated_panel_and_roundtrip() {
    let mut m = blank();
    bore(&mut m, 0.035, None);
    bore(&mut m, 0.07, Some(0.006));
    let id = group(&mut m);
    for angle in [0., 37.] {
        if angle != 0. {
            m.rotate_selection(&Ids::from([id]), DVec3::ZERO, DVec3::new(1., 2., 3.), angle)
                .unwrap();
        }
        let j = job(&m);
        let p = &j.parts[0];
        assert!(p.ready(), "{:?}", p.warnings);
        assert_eq!(p.operations.len(), 3);
        let mut archive = zip::ZipArchive::new(Cursor::new(j.zip().unwrap())).unwrap();
        assert_eq!(archive.len(), 5);
        let mut read = |name: &str| {
            let mut content = String::new();
            archive
                .by_name(name)
                .unwrap()
                .read_to_string(&mut content)
                .unwrap();
            content
        };
        let svg = read(&format!("parts/{}.svg", p.id));
        assert!(svg.contains(r#"width="300mm" height="200mm" viewBox="0 0 300 200""#));
        assert!(svg.contains(r#"cx="35" cy="160" r="2.5""#));
        assert_eq!(svg.matches("<circle").count(), 2);
        assert!(svg.contains("Z\"/>"));
        let dxf = read(&format!("parts/{}.dxf", p.id));
        assert!(dxf.contains("$INSUNITS\n70\n4\n"));
        assert!(dxf.contains("10\n35\n20\n40\n30\n0\n40\n2.5\n"));
        assert_eq!(dxf.matches("CIRCLE\n").count(), 2);
        assert!(dxf.contains("90\n4\n70\n1\n"));
        assert_eq!(read("operations.csv").lines().count(), 4);
        let data: serde_json::Value = serde_json::from_str(&read("job.json")).unwrap();
        assert_eq!(data["version"], 1);
        assert_eq!(data["parts"][0]["exported"], true);
        assert!(archive.by_name("setup.pdf").unwrap().size() > 500);
    }
}
#[test]
fn cnc_open_and_unassigned_are_visible() {
    let mut m = blank();
    assert!(!job(&m).parts[0].ready());
    m.faces.pop_first();
    group(&mut m);
    assert!(job(&m).parts[0].vectors().is_none());
}

#[test]
fn cnc_pocket_window_and_open_groove() {
    let mut m = blank();
    bore(&mut m, 0.035, None);
    let mut part = group(&mut m);
    let stock = m.objects[&part].stock_material.clone();
    for (x, y, w, h, z) in [
        (100., 60., 80., 40., 12.),
        (200., 120., 40., 25., -1.),
        (-1., 165., 302., 8., 14.),
    ] {
        let a = DVec3::new(x, y, z) / 1000.;
        let u = DVec3::X * w / 1000.;
        let v = DVec3::Y * h / 1000.;
        let tool =
            Model::solid_from_rectangle([a, a + u, a + u + v, a + v], DVec3::Z * 0.025).unwrap();
        let ids = m.paste_entities(&tool, DVec3::ZERO);
        let cutter = m.make_object(&ids, false, "Tool").unwrap();
        part = *m
            .boolean_solids(cutter, part, benchup_core::SolidOperation::Trim)
            .unwrap()
            .first()
            .unwrap();
        m.erase(&Ids::from([cutter]));
    }
    m.objects.get_mut(&part).unwrap().stock_material = stock;
    let j = job(&m);
    let p = &j.parts[0];
    let ops: Vec<_> = p.operations.iter().map(|op| (op.role, op.depth)).collect();
    for (role, depth) in [
        (Role::Outer, 18.),
        (Role::Inner, 18.),
        (Role::Pocket, 6.),
        (Role::Groove, 4.),
        (Role::DrillThrough, 18.),
    ] {
        assert!(
            ops.iter()
                .any(|&(r, d)| r == role && (d - depth).abs() < EPS),
            "{ops:?} {:?}",
            p.warnings
        );
    }
    let pocket = p
        .operations
        .iter()
        .find(|op| op.role == Role::Pocket)
        .unwrap();
    let bounds = pocket
        .ring
        .iter()
        .fold((DVec2::splat(f64::INFINITY), DVec2::ZERO), |(a, b), &v| {
            (a.min(v), b.max(v))
        });
    assert!((bounds.1 - bounds.0).distance(DVec2::new(80., 40.)) < EPS);
    assert!(!p.ready());
    let keys: BTreeSet<_> = p.operations.iter().filter_map(|op| op.key(p)).collect();
    assert_eq!(keys.len(), 1);
    let polygons = keys.iter().map(|k| format!("polygon/{k}")).collect();
    let preserved = Job::collect(&m, "Panel".into(), None, &polygons);
    assert!(!preserved.parts[0].vectors().unwrap().0.contains("<circle"));
    let document = benchup_core::Document {
        model: m.clone(),
        cnc_confirmations: keys.clone(),
        cnc_focus: Some(p.id.clone()),
        ..Default::default()
    };
    let restored =
        crate::project_files::decode(&benchup_tools::files::encode_document(&document).unwrap())
            .unwrap();
    assert_eq!(restored.cnc_focus, document.cnc_focus);
    assert_eq!(restored.cnc_confirmations, keys);
    let approved = Job::collect(
        &restored.model,
        "Panel".into(),
        None,
        &restored.cnc_confirmations,
    );
    assert!(approved.parts[0].ready(), "{:?}", p.warnings);
    if let Ok(path) = std::env::var("BENCHUP_CNC_TEST_ZIP") {
        std::fs::write(path, approved.zip().unwrap()).unwrap();
    }
}

#[test]
fn cnc_scope_and_distinct_bodies() {
    let mut m = blank();
    m.paste_entities(&blank(), DVec3::X);
    let id = group(&mut m);
    let all = job(&m);
    assert_eq!(all.parts.len(), 2);
    assert_ne!(all.parts[0].id, all.parts[1].id);
    assert!(
        Job::collect(&m, "".into(), Some(Ids::new()), &Default::default())
            .parts
            .is_empty()
    );
    assert_eq!(
        Job::collect(&m, "".into(), Some(Ids::from([id])), &Default::default())
            .parts
            .len(),
        2
    );
}

#[test]
fn cnc_pick_respects_holes_depth_and_connected_bodies() {
    use crate::renderer::cnc_view;
    let mut model = blank();
    bore(&mut model, 0.035, None);
    bore(&mut model, 0.070, Some(0.006));
    model.paste_entities(&blank(), -DVec3::Z * 0.1);
    group(&mut model);
    let (job, evaluated) = Job::collect_scene(&model, "Panels".into(), None, &Default::default());
    assert_eq!(job.parts.len(), 2);
    let mesh = cnc_view::Assembly::new(&evaluated, &job.parts);
    let size = DVec2::new(260., 190.);
    let center = DVec3::new(0.15, 0.1, -0.041);
    let radius = center.distance(DVec3::new(0., 0., -0.1));
    let pick = |x, pitch| {
        let camera = cnc_view::camera(Some([0., pitch]), size);
        let view = camera.view_with_clip_planes(size, 0.01, camera.distance + 2.);
        let point = (DVec3::new(x, 0.04, 0.) - center) / radius;
        mesh.pick(view.ray(view.project(point).unwrap()))
    };
    let top = std::f64::consts::FRAC_PI_2;
    let front = pick(0.15, top).unwrap();
    let back = pick(0.15, -top).unwrap();
    assert_ne!(front, back);
    assert_eq!(pick(0.035, top), Some(back));
    assert_eq!(pick(0.070, top), Some(front));
    assert_eq!(pick(-0.01, top), None);
}

#[test]
fn quarter_turn_keeps_assembly_cuts_in_the_board_frame() {
    for file in [
        include_bytes!("../../../assets/start/bookshelf.bup").as_slice(),
        include_bytes!("../../../assets/start/workbench.bup").as_slice(),
        include_bytes!("../../../assets/start/side-table.bup").as_slice(),
    ] {
        let mut doc = crate::project_files::decode(file).unwrap();
        let roots = doc.model.root_entities();
        let original = doc.model.clone();
        let signature = |model: &Model| {
            let cnc = job(model);
            let mut pieces = vec![];
            for part in &cnc.parts {
                let mut size = part.size.to_array().map(|d| (d * 1000.).round() as i64);
                size.sort();
                pieces.push((part.object, size, part.operations.len(), part.ready()));
            }
            pieces.sort();
            (pieces, cnc.errors)
        };
        let baseline = signature(&original);
        assert!(baseline.1.is_empty());
        for axis in [DVec3::Z, DVec3::Y, DVec3::X] {
            doc.model = original.clone();
            doc.model.rotate_selection(&roots, DVec3::ZERO, axis, 90.).unwrap();
            doc.model.validate().unwrap();
            let after = signature(&doc.model);
            eprintln!("TURN {:?} {axis:?} {} -> {} errors={:?}", doc.name, baseline.0.len(), after.0.len(), after.1);
            assert!(after.1.is_empty(), "quarter turn broke a joint");
            assert_eq!(after.0, baseline.0, "quarter turn changed the cuts");
            doc.history = Default::default();
            doc.history.record("Rotate", original.clone(), &doc.model);
            let bytes = crate::project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
            let mut saved = crate::project_files::decode(&bytes).unwrap();
            assert_eq!(signature(&saved.model), baseline);
            assert!(saved.history.undo(&mut saved.model));
            assert!(saved.model == original);
            assert!(saved.history.redo(&mut saved.model));
            assert!(saved.model == doc.model);
        }
    }
}

#[test]
fn cnc_drill_pattern_exports_every_bore_after_rotation() {
    use benchup_core::{drill::DrillSettings, drill_grid::Grid};
    let mut m = blank();
    let board = group(&mut m);
    let point = DVec3::new(0.15, 0.1, 0.018);
    let face = m.faces.values().find(|f| {
        m.face_contains(f, point, false)
            && f.vertices.iter().all(|v| m.vertices[v].position.z > 0.017)
    }).unwrap().id;
    let grid = Grid { dynamic: true, ..Default::default() };
    let settings = DrillSettings { diameter: 0.005, depth: None };
    let key = m.drill_grid(face, point, grid, settings).unwrap();
    m.rotate_selection(&Ids::from([board]), DVec3::ZERO, DVec3::new(1., 2., 3.), 37.).unwrap();
    let j = job(&m);
    let p = &j.parts[0];
    assert!(p.ready(), "{:?}", p.warnings);
    let ids: Ids = p.operations.iter().filter_map(|op| op.drill).collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(ids, m.drill_patterns[&key].members.iter().copied().collect());
}

#[test]
fn birdhouse_front_stays_closed_after_resize() {
    let mut m = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
        .unwrap()
        .model;
    // Reproduce the 209 mm wide birdhouse with a 27 mm opening.
    // The right edges move 5 mm. The opening stays on the midline.
    m.define_length(Some("Width"), "Width", 0.209).unwrap();
    let hole = m.drills().into_values().next().unwrap();
    for (id, vertex) in &mut m.vertices {
        let p = &mut vertex.position;
        if hole.top.contains(id) || hole.bottom.contains(id) {
            p.x = 0.0825 + (p.x - 0.0825) * (27. / 32.);
            p.z = 0.157 + (p.z - 0.157) * (27. / 32.);
        }
    }
    // Isolate the side-to-front cut from the later roof dowels.
    m.connections.retain(|&id, _| id < 1220);
    m.validate().unwrap();
    let j = job(&m);
    assert!(j.errors.is_empty(), "{:?}", j.errors);
    assert_eq!(j.joints.len(), 6);
    assert_eq!(j.parts.len(), 6);
    let front = j.parts.iter().find(|p| p.object == Some(1213)).unwrap();
    assert!(
        front
            .operations
            .iter()
            .any(|op| op.role == Role::DrillThrough
                && op.circle.is_some_and(|(_, d)| (d - 27.).abs() < 1e-6))
    );
}

#[test]
fn birdhouse_diameter_edit_preserves_parametric_rim_references() {
    use benchup_core::{Constraint, drill::DrillSettings};
    let mut doc =
        crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
            .unwrap();
    let m = &mut doc.model;
    let (key, before) = m.drills().into_iter().next().unwrap();
    assert!((before.settings.diameter - 0.032).abs() < 1e-7);
    // The facade lies in XZ. A diameter change must preserve the normal
    // coordinate constraint and all 64 references on the two rims.
    let vertex = before.top[0];
    m.constrain(
        vertex,
        Constraint::Coordinate {
            axis: 1,
            value: m.vertices[&vertex].position.y,
        },
    )
    .unwrap();
    let original = m.clone();
    let settings = DrillSettings {
        diameter: 0.036,
        depth: None,
    };
    let replacement = m.change_drill(key, Some(settings)).unwrap().unwrap();
    let after = m.drills()[&replacement].clone();
    assert_eq!(
        m.constraints, original.constraints,
        "resize lost a rim constraint"
    );
    assert_eq!(before.top, after.top);
    assert_eq!(before.bottom, after.bottom);
    assert!((after.settings.diameter - 0.036).abs() < 1e-7);
    assert!(after.center.distance(before.center) < 1e-7);
    assert_eq!(m.connections.len(), 8);
    assert!(m.evaluate_joinery().errors.is_empty());
    doc.history.record("Bore", original.clone(), m);
    let bytes = crate::project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
    let mut saved = crate::project_files::decode(&bytes).unwrap();
    assert!(saved.model == doc.model);
    assert!(saved.history.undo(&mut saved.model));
    assert!(saved.model == original);
    assert!(saved.history.redo(&mut saved.model));
    assert!(saved.model == doc.model);
    let m = &mut saved.model;
    m.constrain(vertex, m.fixed_constraint(vertex).unwrap())
        .unwrap();
    let fixed = m.clone();
    assert!(
        m.change_drill(
            replacement,
            Some(DrillSettings {
                diameter: 0.04,
                depth: None,
            })
        )
        .is_err()
    );
    assert!(m == &fixed);
}

#[test]
fn cnc_plan_keeps_locks_and_checks_every_sheet_and_scope() {
    let mut m = blank();
    m.paste_entities(&blank(), DVec3::Z * 0.3);
    group(&mut m);
    let mut j = job(&m);
    assert_eq!(j.parts.len(), 2);
    let machine = [1300., 2500.];
    let mut plan = layout::prepare(&j, None, machine);
    let [first, second] = [j.parts[0].id.clone(), j.parts[1].id.clone()];
    assert!(layout::inspect(&j, &plan, machine).is_empty());
    plan.sheets[0].width = 240.;
    plan.sheets[0].height = 340.;
    layout::arrange(&j, &mut plan, machine, false, false, 0);
    assert_eq!(
        plan.placements
            .values()
            .filter(|a| a.sheet.is_none())
            .count(),
        1
    );
    layout::arrange(&j, &mut plan, machine, true, false, 0);
    assert_eq!(plan.sheets.len(), 2);
    assert!(layout::inspect(&j, &plan, machine).is_empty());
    plan.placements.get_mut(&first).unwrap().locked = true;
    let locked = plan.placements[&first];
    let before = plan.clone();
    assert!(!layout::transfer(
        &mut plan,
        &j,
        &BTreeSet::from([second.clone()]),
        locked.sheet
    ));
    assert_eq!(plan, before);
    plan.placements.get_mut(&second).unwrap().sheet = locked.sheet;
    assert_eq!(layout::inspect(&j, &plan, machine).len(), 2);
    assert!(j.export(&plan, machine, Output::default()).is_err());
    layout::arrange(&j, &mut plan, machine, true, false, 0);
    assert_eq!(plan.placements[&first], locked);
    assert!(layout::inspect(&j, &plan, machine).is_empty());
    assert_eq!(layout::inspect(&j, &plan, [200., 400.]).len(), 2);
    plan.excluded.insert(second.clone());
    assert_eq!(layout::inspect(&j, &plan, [200., 400.]).len(), 1);
    let bytes = j.export(&plan, machine, Output::default()).unwrap();
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(
        zip.file_names()
            .map(Result::unwrap)
            .filter(|f| f.ends_with(".dxf"))
            .count(),
        1
    );
    plan.excluded.clear();
    j.parts[1].material = Some("Oak".into());
    assert!(layout::inspect(&j, &plan, machine).contains_key(&second));
    layout::remove_sheet(&mut plan, locked.sheet.unwrap());
    assert_eq!(plan.placements[&first].sheet, None);
    assert!(!plan.placements[&first].locked);
    assert_eq!(plan.placements[&second].sheet, Some(0));
    let doc = benchup_core::Document {
        model: m,
        cnc_plan: Some(plan),
        ..Default::default()
    };
    let bytes = benchup_tools::files::encode_document(&doc).unwrap();
    assert_eq!(
        crate::project_files::decode(&bytes).unwrap().cnc_plan,
        doc.cnc_plan
    );
}

#[test]
fn cnc_sheet_export_transforms_paths_and_circles_in_all_four_orientations() {
    let mut m = blank();
    bore(&mut m, 0.035, None);
    group(&mut m);
    let j = job(&m);
    let p = &j.parts[0];
    let machine = [1300., 2500.];
    let mut plan = layout::prepare(&j, None, machine);
    for (turns, (x, y)) in [(65, 90), (190, 85), (295, 210), (70, 315)]
        .into_iter()
        .enumerate()
    {
        let at = plan.placements.get_mut(&p.id).unwrap();
        at.x = 30.;
        at.y = 50.;
        at.turns = turns as u8;
        at.grain = false;
        let bytes = j.export(&plan, machine, Output::default()).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut read = |name: &str| {
            let mut text = String::new();
            zip.by_name(name)
                .unwrap()
                .read_to_string(&mut text)
                .unwrap();
            text
        };
        let svg = read("sheets/S01.svg");
        assert!(svg.contains("1220mm") && svg.contains("2440mm"));
        assert!(
            svg.contains(&format!("cx=\"{x}\" cy=\"{}\"", 2440 - y)),
            "{svg}"
        );
        assert!(svg.contains("Z\"/>"));
        assert!(read("sheets/S01.dxf").contains(&format!("10\n{x}\n20\n{y}\n")));
        assert!(read("operations.csv").contains(&format!(",{x},{y},5,")));
        let manifest: serde_json::Value = serde_json::from_str(&read("job.json")).unwrap();
        assert_eq!(manifest["parts"][0]["rotation_deg"], turns * 90);
        assert_eq!(manifest["version"], 2);
    }
    let output = Output {
        format: Format::Svg,
        reports: false,
        by_sheet: true,
    };
    let bytes = j.export(&plan, machine, output).unwrap();
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(
        zip.file_names().map(Result::unwrap).collect::<Vec<_>>(),
        ["sheets/S01.svg"]
    );
}

#[test]
fn cnc_lidded_box_uses_actual_stock_and_removing_the_last_sheet_is_persistent() {
    let doc = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup")).unwrap();
    let j = job(&doc.model);
    let machine = [1300., 2500.];
    let mut plan = layout::prepare(&j, None, machine);
    assert_eq!(j.parts.len(), 6);
    assert_eq!(plan.sheets.len(), 3, "{plan:?}");
    let mut formats = Vec::new();
    for (index, f) in plan.sheets.iter().enumerate() {
        let parts: Vec<_> = j.parts.iter().filter(|p| plan.placements[&p.id].sheet == Some(index)).collect();
        assert!(parts.iter().all(|p| p.material_id == f.material_id && (p.size.z - f.thickness).abs() < EPS));
        formats.push((f.width as u32, f.thickness.round() as u32, parts.len()));
    }
    formats.sort();
    assert_eq!(formats, [(300, 12, 4), (300, 17, 1), (1220, 6, 1)], "{plan:?}");
    let placements = plan.placements.clone();
    for i in 0..plan.sheets.len() {
        let size = layout::trimmed_size(&j, &plan, i).unwrap();
        assert!(size.y < 2440.);
        plan.sheets[i].width = size.x;
        plan.sheets[i].height = size.y;
        assert!(layout::trimmed_size(&j, &plan, i).is_none());
    }
    assert_eq!(plan.placements, placements);
    assert!(layout::empty_sheets(&plan).is_empty());
    plan.sheets.push(plan.sheets[0].clone());
    assert_eq!(layout::empty_sheets(&plan), vec![3]);
    while !plan.sheets.is_empty() { layout::remove_sheet(&mut plan, 0); }
    let mut reopened = layout::prepare(&j, Some(&plan), machine);
    assert!(reopened.sheets.is_empty());
    assert!(reopened.placements.values().all(|at| at.sheet.is_none() && !at.locked));
    layout::arrange(&j, &mut reopened, machine, true, true, 0);
    assert_eq!(reopened.sheets.len(), 3);
    assert!(reopened.placements.values().all(|at| at.sheet.is_some()));
}
