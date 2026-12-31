use super::*;
use benchup_core::{
    connections::{Connection, ConnectionOperation},
    joinery::{JointKind, JointSettings},
};
use std::io::Read;

fn panel() -> Model {
    let x = DVec3::X * 0.3;
    let y = DVec3::Y * 0.1;
    Model::solid_from_rectangle([DVec3::ZERO, x, x + y, y], DVec3::Z * 0.04).unwrap()
}

fn face(model: &Model, point: DVec3) -> u64 {
    model
        .faces
        .values()
        .find(|f| model.face_contains(f, point, false))
        .unwrap()
        .id
}

fn bounds(ring: &Ring) -> (DVec2, DVec2) {
    ring.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), &p| {
        let p = DVec2::from_array(p);
        (lo.min(p), hi.max(p))
    })
}

#[test]
fn tilted_asymmetric_drilling_is_seen_from_outside_and_keeps_physical_scale() {
    let mut model = panel();
    let p = DVec3::new(0.045, 0.027, 0.04);
    let top = face(&model, p);
    let bottom = face(&model, p - DVec3::Z * 0.04);
    model.drill(top, p, 0.01, None).unwrap();
    model
        .drill(top, DVec3::new(0.22, 0.056, 0.04), 0.006, Some(0.015))
        .unwrap();
    model
        .rotate_selection(
            &model.root_entities(),
            DVec3::new(1., 3., 4.),
            DVec3::Y,
            39.,
        )
        .unwrap();
    let items = outlines(&model, &[Target::Stock(top), Target::Stock(bottom)]).unwrap();
    for (i, item) in items.iter().enumerate() {
        assert!(item.size.distance(DVec2::new(300., 100.)) < 1e-6);
        assert_eq!(item.rings.len(), 3 - i);
        let (lo, hi) = bounds(&item.rings[1]);
        assert!((hi - lo).distance(DVec2::splat(10.)) < 1e-6);
        let center = (lo + hi) * 0.5;
        assert!(
            center.distance(DVec2::new(45., [73., 27.][i])) < 1e-6,
            "{center}"
        );
    }
    let combined = svg(&items);
    assert!(combined.contains(
        r#"width="610.000000mm" height="100.000000mm" viewBox="0 0 610.000000 100.000000""#
    ));
    assert!(combined.contains("M310.000000 "));
    assert_eq!(combined.matches("Z\"/>").count(), 5);
    assert_eq!(combined.matches("<g id=").count(), 2);
    let bytes = archive(&items).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 2);
    for item in &items {
        let mut content = String::new();
        zip.by_name(&format!("face-{}.svg", item.id))
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        assert_eq!(content, svg(std::slice::from_ref(item)));
    }
}

fn joined(kind: JointKind) -> (Model, u64) {
    let mut model = panel();
    let a = model
        .make_object(&model.root_entities(), false, "A")
        .unwrap();
    let second = model.paste_entities(&panel(), DVec3::X * 0.3);
    let b = model.make_object(&second, false, "B").unwrap();
    model
        .add_connection(Connection {
            members: [a, b],
            entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings {
                kind,
                clearance: 0.,
                pocket_count: 2,
                pocket_thickness: 0.008,
                ..Default::default()
            }),
        })
        .unwrap();
    model.edit_context = Some(b);
    let id = face_at(&model, b, DVec3::new(0.3, 0.02, 0.02), DVec3::X)
        .unwrap()
        .id;
    (model, id)
}

#[test]
fn edit_context_exports_only_the_machined_member_with_all_assembly_pockets() {
    let (model, id) = joined(JointKind::Domino);
    let before = model.clone();
    assert!(model.faces[&id].holes.is_empty());
    let items = outlines(&model, &[Target::Stock(id)]).unwrap();
    assert_eq!(model, before);
    let item = &items[0];
    assert_eq!(item.rings.len(), 3);
    for ring in &item.rings[1..] {
        let (lo, hi) = bounds(ring);
        assert!(
            (hi - lo).distance(DVec2::new(30., 8.)) < 0.001,
            "{:?}",
            hi - lo
        );
    }
}

#[test]
fn groove_keeps_both_fragments_and_the_gap_with_no_internal_seams() {
    let (model, id) = joined(JointKind::Groove);
    let items = outlines(&model, &[Target::Stock(id)]).unwrap();
    let item = &items[0];
    assert_eq!(item.rings.len(), 2);
    assert!(item.size.distance(DVec2::new(100., 40.)) < 0.001);
    let mut starts = vec![];
    for ring in &item.rings {
        let (lo, hi) = bounds(ring);
        assert!((hi - lo).distance(DVec2::new(100., 16.)) < 0.001);
        starts.push(lo.y);
    }
    assert!((starts[0] - starts[1]).abs() > 23.999);
}

#[test]
fn routing_changes_the_outline_and_failed_machining_never_exports_blank_stock() {
    let mut model = panel();
    let id = face(&model, DVec3::new(0.1, 0.02, 0.04));
    let edge = model
        .edges
        .values()
        .find(|e| {
            let (a, b) = model.points(e);
            a.z > 0.039 && b.z > 0.039 && a.y == 0. && b.y == 0.
        })
        .unwrap()
        .id;
    model.routes.insert(edge, Default::default());
    let items = outlines(&model, &[Target::Stock(id)]).unwrap();
    assert!(items[0].size.y < 99.);
    model.routes.get_mut(&edge).unwrap().width = 2.;
    assert!(outlines(&model, &[Target::Stock(id)]).is_err());
}

#[test]
fn birdhouse_front_keeps_the_entry_hole_and_the_four_side_dowels() {
    let mut model =
        crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
            .unwrap()
            .model;
    model.edit_context = Some(1213);
    let items = outlines(&model, &[Target::Stock(987), Target::Stock(1145)]).unwrap();
    assert_eq!(items[0].rings.len(), 2);
    assert_eq!(items[1].rings.len(), 6);
    // The roof trims the upper edge. Both 2 mm rebates are machined
    // into the inside face and each receives two dowels.
    assert!((items[1].size.x - 160.).abs() < 0.001);
    assert!(
        (items[1].size.y - 203.673).abs() < 0.001,
        "{:?}",
        items[1].size
    );
    let bores = items[1]
        .rings
        .iter()
        .filter(|ring| {
            let (lo, hi) = bounds(ring);
            (hi - lo).distance(DVec2::splat(6.2)) < 0.001
        })
        .count();
    assert_eq!(bores, 4);
}

#[test]
fn closed_board_pick_resolves_the_split_stock_face_and_a_new_groove_floor() {
    let (mut model, id) = joined(JointKind::Groove);
    let [other, board] = model.connections.values().next().unwrap().members;
    model.edit_context = None;
    model.hidden.insert(other);
    let mut app = BenchUpApp::with_document(Document::default(), None, true);
    app.doc.model = model;
    app.doc
        .camera
        .set_standard_view(benchup_core::StandardView::Left);
    app.doc.camera.distance = 0.2;
    app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
    for (z, count) in [(0.01, 2), (0.02, 1)] {
        app.doc.camera.target = DVec3::new(0.3, 0.05, z);
        let size = dv(app.viewport.size());
        let hit = app.pick_viewport_hit(size / 2., size, true).unwrap();
        assert_eq!(hit.target, board);
        assert!(!app.doc.model.faces.contains_key(&hit.primitive));
        let (_, target) = app.svg_context_face(app.viewport.center(), hit).unwrap();
        if count == 2 {
            assert!(matches!(target,Target::Stock(picked) if picked == id));
        } else {
            assert!(matches!(target, Target::Cut { .. }));
        }
        let items = outlines(&app.doc.model, &[target]).unwrap();
        assert_eq!(items[0].rings.len(), count);
    }
}
