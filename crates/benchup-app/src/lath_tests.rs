use super::*;
use benchup_core::{ConstructionGuide, LathShape};

fn lath_harness(pins: bool) -> Harness {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Lath);
    h.app.doc.snap_to_axes = false;
    h.app.snap_to_grid = false;
    h.app.lath_settings.pins = pins;
    h
}
fn hover(h: &mut Harness, at: DVec3) {
    let at = h.at(at);
    h.frame(vec![egui::Event::PointerMoved(at)], egui::Modifiers::NONE);
}
fn click(h: &mut Harness, at: DVec3) {
    let at = h.at(at);
    h.click(at);
}
fn drag(h: &mut Harness, from: DVec3, to: DVec3) {
    let (from, to) = (h.at(from), h.at(to));
    h.pointer(from, egui::PointerButton::Primary, true, false);
    for i in 1..=4 {
        h.frame(vec![egui::Event::PointerMoved(from + (to - from) * (i as f32 / 4.))], egui::Modifiers::NONE);
    }
    h.pointer(to, egui::PointerButton::Primary, false, false);
}
fn only_lath(h: &Harness) -> (u64, ConstructionGuide) {
    assert_eq!(h.app.doc.model.guides.len(), 1);
    let (id, guide) = h.app.doc.model.guides.iter().next().unwrap();
    assert!(guide.lath.is_some());
    (*id, guide.clone())
}
fn near(a: DVec3, b: DVec3) { assert!(a.distance(b) < 2e-3, "{a} is not {b}"); }
fn undo(h: &mut Harness) { h.app.undo(&h.ctx.clone(), false); }
fn xz(points: &[(f64, f64)]) -> Vec<DVec3> { points.iter().map(|(x, z)| DVec3::new(*x, 0., *z)).collect() }
const BRACE: [(f64, f64); 5] = [(0., 0.), (0.4, 0.18), (0.8, 0.27), (1.2, 0.25), (1.5, 0.15)];
/// A lath in the model, selected, with the tool active.
fn with_lath(guide: ConstructionGuide) -> (Harness, u64) {
    let mut h = lath_harness(false);
    let id = h.app.doc.model.add_lath(guide).unwrap();
    h.app.selected = BTreeSet::from([id]);
    h.frame(vec![], egui::Modifiers::NONE);
    (h, id)
}
fn bow() -> ConstructionGuide {
    ConstructionGuide::bow_between(DVec3::X * -1.5, DVec3::X * 1.5, DVec3::Z * 0.6, DVec3::Y).unwrap()
}
fn brace() -> ConstructionGuide {
    ConstructionGuide::lath_around(&xz(&BRACE), DVec3::Y, [None; 2]).unwrap()
}
/// A rectangle standing at y = 1, or lying on the ground plane.
fn face(h: &mut Harness, corners: [DVec3; 4]) {
    for i in 0..4 { h.app.doc.model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap(); }
    assert_eq!(h.app.doc.model.faces.len(), 1);
}

#[test]
fn two_ends_and_a_height_draw_a_bow() {
    let mut h = lath_harness(false);
    click(&mut h, DVec3::X * -1.5);
    click(&mut h, DVec3::X * 1.5);
    hover(&mut h, DVec3::new(0.4, 0., 0.5));
    near(h.app.measurement_guide().unwrap().lath_pins()[1], DVec3::Z * 0.5);
    click(&mut h, DVec3::new(0.4, 0., 0.5));
    let (id, guide) = only_lath(&h);
    near(guide.lath_pins()[0], DVec3::X * -1.5);
    near(guide.lath_pins()[1], DVec3::Z * 0.5);
    near(guide.lath_pins()[2], DVec3::X * 1.5);
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    let drawn = h.app.doc.model.clone();
    // Typing adjusts the same bow, more than once.
    for height in [600., 700.] {
        h.app.length_input = format!("{height}mm");
        h.key(Key::Enter);
        let (same, guide) = only_lath(&h);
        let pins = guide.lath_pins();
        assert_eq!(same, id);
        assert!((pins[1].distance((pins[0] + pins[2]) * 0.5) - height / 1000.).abs() < 1e-9);
    }
    undo(&mut h);
    undo(&mut h);
    assert_eq!(h.app.doc.model, drawn);
    undo(&mut h);
    assert!(h.app.doc.model.guides.is_empty());
    // Typed before the last click.
    let mut h = lath_harness(false);
    click(&mut h, DVec3::X * -1.5);
    click(&mut h, DVec3::X * 1.5);
    h.app.length_input = "600mm".into();
    h.key(Key::Enter);
    assert!((only_lath(&h).1.lath_pins()[1].z - 0.6).abs() < 2e-3);
    // Too high is no bow, and the click does not count.
    let mut h = lath_harness(false);
    click(&mut h, DVec3::X * -0.5);
    click(&mut h, DVec3::X * 0.5);
    click(&mut h, DVec3::Z * 1.5);
    assert!(h.app.doc.model.guides.is_empty() && h.app.measurement.as_ref().unwrap().points.len() == 2);
}

#[test]
fn a_bow_bends_to_the_side_of_the_pointer() {
    let mut h = lath_harness(false);
    click(&mut h, DVec3::X * -1.5);
    click(&mut h, DVec3::X * 1.5);
    hover(&mut h, DVec3::Z * -0.4);
    h.app.length_input = "600mm".into();
    h.key(Key::Enter);
    assert!((only_lath(&h).1.lath_pins()[1].z + 0.6).abs() < 2e-3);
}

#[test]
fn a_bow_is_drawn_with_all_snapping_on() {
    for grid in [false, true] {
        let mut h = lath_harness(false);
        h.app.doc.snap_to_axes = true;
        h.app.snap_to_grid = grid;
        click(&mut h, DVec3::X * -2.);
        click(&mut h, DVec3::X * 2.);
        click(&mut h, DVec3::Z);
        let pins = only_lath(&h).1.lath_pins();
        assert!(pins[1].distance(DVec3::Z) < 0.02, "{pins:?}");
    }
}

#[test]
fn pins_are_finished_with_enter_or_on_the_last_pin() {
    for enter in [true, false] {
        let mut h = lath_harness(true);
        let pins = xz(&[(-1.5, 0.), (-0.5, 0.), (0.6, 0.6), (1.5, 0.2)]);
        // The first two give the upright plane.
        for p in &pins { click(&mut h, *p); }
        assert!(h.app.doc.model.guides.is_empty());
        assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 4);
        if enter {
            hover(&mut h, DVec3::new(2., 0., 1.));
            h.key(Key::Enter);
        } else {
            click(&mut h, pins[3]);
        }
        let (id, guide) = only_lath(&h);
        assert_eq!(guide.lath_pins().len(), 4);
        for (a, b) in guide.lath_pins().into_iter().zip(&pins).skip(2) { assert!(a.y.abs() < 1e-3 && a.distance(*b) < 2e-3, "{a} {b}"); }
        assert_eq!(h.app.selected, BTreeSet::from([id]));
        undo(&mut h);
        assert!(h.app.doc.model.guides.is_empty());
    }
    // One pin is no lath.
    let mut h = lath_harness(true);
    click(&mut h, DVec3::ZERO);
    h.key(Key::Enter);
    assert!(h.app.doc.model.guides.is_empty());
}

#[test]
fn a_typed_distance_places_the_next_pin() {
    let mut h = lath_harness(true);
    click(&mut h, DVec3::ZERO);
    hover(&mut h, DVec3::X);
    h.app.length_input = "800mm".into();
    h.key(Key::Enter);
    let points = h.app.measurement.as_ref().unwrap().points.clone();
    assert!((points[0].distance(points[1]) - 0.8).abs() < 1e-9 && points.len() == 2);
    h.key(Key::Enter);
    assert_eq!(only_lath(&h).1.lath_pins().len(), 2);
}

#[test]
fn esc_leaves_no_half_lath() {
    for pins in [false, true] {
        let mut h = lath_harness(pins);
        click(&mut h, DVec3::X * -1.5);
        click(&mut h, DVec3::X * 1.5);
        h.key(Key::Escape);
        assert!(h.app.measurement.is_none() && h.app.doc.model.guides.is_empty());
        assert!(!h.app.project.modified);
    }
    // With a lath selected Esc first lets go of it, without leaving the edit context.
    let (mut h, _) = with_lath(bow());
    h.key(Key::Escape);
    assert!(h.app.selected.is_empty() && h.app.tool == Tool::Lath);
    only_lath(&h);
}

#[test]
fn a_lath_lies_in_the_clicked_face_or_upright() {
    let mut h = lath_harness(true);
    face(&mut h, [DVec3::new(-2., -2., 0.), DVec3::new(2., -2., 0.), DVec3::new(2., 2., 0.), DVec3::new(-2., 2., 0.)]);
    for p in [DVec3::new(-1., -1., 0.), DVec3::new(0.2, 0.7, 0.), DVec3::new(1., -0.6, 0.)] { click(&mut h, p); }
    h.key(Key::Enter);
    let guide = only_lath(&h).1;
    assert!(guide.lath.as_ref().unwrap().normal.z.abs() > 1. - 1e-9);
    near(guide.lath_pins()[2], DVec3::new(1., -0.6, 0.));
    // Without a face it stands upright.
    let mut h = lath_harness(true);
    click(&mut h, DVec3::new(-1., -1., 0.));
    click(&mut h, DVec3::new(1., 1., 0.));
    h.key(Key::Enter);
    assert!(only_lath(&h).1.lath.unwrap().normal.z.abs() < 1e-9);
}

#[test]
fn an_arrow_key_chooses_the_plane() {
    let mut h = lath_harness(false);
    click(&mut h, DVec3::X * -1.);
    click(&mut h, DVec3::X);
    h.key(Key::ArrowUp);
    click(&mut h, DVec3::Y * 0.5);
    let guide = only_lath(&h).1;
    assert!(guide.lath.as_ref().unwrap().normal.z.abs() > 1. - 1e-9);
    near(guide.lath_pins()[1], DVec3::Y * 0.5);
    // The plane stays when the typed height changes the finished bow.
    h.app.length_input = "300mm".into();
    h.key(Key::Enter);
    near(only_lath(&h).1.lath_pins()[1], DVec3::Y * 0.3);
}

#[test]
fn a_plumb_lath_can_be_drawn() {
    let mut h = lath_harness(false);
    h.app.doc.model.add_edge(DVec3::ZERO, DVec3::Z * 2.).unwrap();
    click(&mut h, DVec3::ZERO);
    click(&mut h, DVec3::Z * 2.);
    h.app.length_input = "300mm".into();
    h.key(Key::Enter);
    let pins = only_lath(&h).1.lath_pins();
    assert!((pins[1].z - 1.).abs() < 1e-9 && (pins[1].with_z(0.).length() - 0.3).abs() < 1e-9, "{pins:?}");
}

#[test]
fn pins_land_in_the_plane() {
    let mut h = lath_harness(true);
    let behind = DVec3::new(0.3, 2., 0.8);
    h.app.doc.model.add_edge(behind, behind + DVec3::new(0.1, 1., 0.3)).unwrap();
    click(&mut h, DVec3::X * -1.);
    click(&mut h, DVec3::X);
    click(&mut h, behind);
    h.key(Key::Enter);
    near(only_lath(&h).1.lath_pins()[2], behind.with_y(0.));
}

#[test]
fn a_lath_is_caught_by_other_tools() {
    let (mut h, id) = with_lath(bow());
    let guide = bow();
    for p in guide.lath_pins() {
        let snap = h.app.construction_snap(h.at(p), None, None).unwrap();
        assert!(snap.kind == Inference::GuidePoint && snap.point.distance(p) < 1e-9, "{p}");
    }
    let along = guide.points()[100];
    assert_eq!(h.app.construction_snap(h.at(along), None, None).unwrap().kind, Inference::OnGuide);
    h.app.doc.model.hidden.insert(id);
    assert!(h.app.construction_snap(h.at(along), None, None).is_none());
}

#[test]
fn a_pin_is_dragged_as_one_undo_step() {
    let (mut h, id) = with_lath(brace());
    let before = h.app.doc.model.clone();
    let (from, to) = (DVec3::new(0.8, 0., 0.27), DVec3::new(0.8, 0., 0.5));
    assert_eq!(h.app.measurement_status(), tr!("lath.change_its_pins"));
    drag(&mut h, from, to);
    let pins = h.app.doc.model.guides[&id].lath_pins();
    assert_eq!(pins.len(), 5);
    near(pins[2], to);
    assert_eq!(h.app.chosen_lath_pin(), Some(2));
    undo(&mut h);
    assert_eq!(h.app.doc.model, before);
    assert_eq!(h.app.selected, BTreeSet::from([id]), "ready for the next pin");
    // A click only chooses; Esc or undo during a drag changes nothing.
    click(&mut h, from);
    assert_eq!((h.app.chosen_lath_pin(), &h.app.doc.model), (Some(2), &before));
    let (a, b) = (h.at(from), h.at(to));
    h.pointer(a, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(b)], egui::Modifiers::NONE);
    assert!(h.app.lath_drag.is_some() && h.app.doc.model == before);
    h.key(Key::Escape);
    h.pointer(b, egui::PointerButton::Primary, false, false);
    assert_eq!(h.app.doc.model, before);
    h.pointer(a, egui::PointerButton::Primary, true, false);
    h.frame(vec![egui::Event::PointerMoved(b)], egui::Modifiers::NONE);
    h.app.undo(&h.ctx.clone(), true);
    assert!(h.app.lath_drag.is_none());
    h.pointer(b, egui::PointerButton::Primary, false, false);
    assert!(h.app.lath_drag.is_none());
}

#[test]
fn dragging_the_crown_changes_the_height() {
    let (mut h, id) = with_lath(bow());
    drag(&mut h, DVec3::Z * 0.6, DVec3::new(0.2, 0., 0.9));
    let guide = &h.app.doc.model.guides[&id];
    assert!(matches!(guide.lath.as_ref().unwrap().shape, LathShape::Bow { .. }));
    near(guide.lath_pins()[1], DVec3::Z * 0.9);
}

#[test]
fn a_click_on_the_lath_adds_a_pin() {
    let (mut h, id) = with_lath(bow());
    let on = bow().points()[100];
    click(&mut h, on);
    let guide = h.app.doc.model.guides[&id].clone();
    assert_eq!(guide.lath_pins().len(), 4);
    near(guide.lath_pins()[1], on);
    assert_eq!(h.app.chosen_lath_pin(), Some(1));
    let moved = guide.points().iter().map(|p| bow().points().iter().map(|q| q.distance(*p)).fold(f64::MAX, f64::min)).fold(0., f64::max);
    assert!(moved < 0.0256, "{moved}");
    undo(&mut h);
    assert_eq!(h.app.doc.model.guides[&id], bow());
}

#[test]
fn delete_removes_the_chosen_pin_and_not_the_lath() {
    let (mut h, id) = with_lath(brace());
    click(&mut h, DVec3::new(0.8, 0., 0.27));
    h.key(Key::Delete);
    assert_eq!(h.app.doc.model.guides[&id].lath_pins().len(), 4);
    h.key(Key::Delete);
    assert!(h.app.doc.model.guides.is_empty(), "without a chosen pin the lath is meant");
    let two = ConstructionGuide::lath_around(&xz(&[(0., 0.), (1., 0.)]), DVec3::Y, [None; 2]).unwrap();
    let (mut h, _) = with_lath(two);
    click(&mut h, DVec3::X);
    h.key(Key::Delete);
    assert!(h.app.doc.model.guides.is_empty());
}

#[test]
fn a_pin_cannot_be_dragged_onto_its_neighbour() {
    let (mut h, id) = with_lath(brace());
    drag(&mut h, DVec3::new(0.8, 0., 0.27), DVec3::new(1.2, 0., 0.25));
    let pins = h.app.doc.model.guides[&id].lath_pins();
    assert!(pins[2].distance(pins[3]) > 1e-6);
    h.app.doc.model.validate().unwrap();
}

#[test]
fn a_locked_lath_is_not_changed() {
    let (mut h, id) = with_lath(brace());
    h.app.doc.model.locked.insert(id);
    drag(&mut h, DVec3::new(0.8, 0., 0.27), DVec3::new(0.8, 0., 0.5));
    assert_eq!(h.app.doc.model.guides[&id], brace());
    h.app.selected = BTreeSet::from([id]);
    h.app.hold_lath_end(id, true, Some(DVec3::X), &h.ctx.clone());
    assert_eq!(h.app.doc.model.guides[&id], brace());
}

#[test]
fn a_click_elsewhere_starts_a_new_lath() {
    let (mut h, _) = with_lath(bow());
    click(&mut h, DVec3::new(-1., -1.5, 0.));
    assert!(h.app.selected.is_empty());
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 1);
    click(&mut h, DVec3::new(1., -1.5, 0.));
    click(&mut h, DVec3::new(0., -1.5, 0.4));
    assert_eq!(h.app.doc.model.guides.len(), 2);
}

#[test]
fn width_and_height_of_a_bow_are_changed() {
    let (mut h, id) = with_lath(bow());
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let _ = (text_position(&output, tr!("lath.width")), text_position(&output, tr!("lath.height")));
    h.app.resize_bow(id, 2., 0.4, &h.ctx.clone());
    let pins = h.app.doc.model.guides[&id].lath_pins();
    assert!(pins[0].distance(-DVec3::X) < 1e-9 && pins[1].distance(DVec3::Z * 0.4) < 1e-9 && pins[2].distance(DVec3::X) < 1e-9);
    h.app.resize_bow(id, 2., 1.4, &h.ctx.clone());
    assert_eq!(h.app.doc.model.guides[&id].lath_pins(), pins, "higher than half the width is refused");
}

#[test]
fn held_ends_are_set_and_freed() {
    let (mut h, id) = with_lath(brace());
    h.app.doc.model.add_edge(DVec3::new(0., 0., 1.), DVec3::new(1., 0., 1.5)).unwrap();
    let ctx = h.ctx.clone();
    let end = |h: &Harness| match &h.app.doc.model.guides[&id].lath.as_ref().unwrap().shape {
        LathShape::Pins { ends, .. } => *ends,
        _ => panic!(),
    };
    // Whichever way the line runs, the lath goes on along it.
    h.app.hold_lath_end(id, true, Some(-DVec3::X), &ctx);
    assert_eq!(end(&h), [None, Some(DVec3::X)]);
    h.app.hold_lath_end(id, true, None, &ctx);
    assert_eq!(end(&h), [None; 2]);
    h.app.start_lath_end_pick(id, false);
    // A click on nothing keeps asking.
    click(&mut h, DVec3::new(-1., -1., 0.));
    assert!(h.app.lath_end_pick.is_some());
    click(&mut h, DVec3::new(0.3, 0., 1.15));
    assert!(h.app.lath_end_pick.is_none());
    assert!(end(&h)[0].unwrap().distance(DVec3::new(1., 0., 0.5).normalize()) < 1e-9);
}

#[test]
fn the_inspector_tells_what_a_pin_does() {
    let (mut h, _) = with_lath(brace());
    click(&mut h, DVec3::new(0.8, 0., 0.27));
    assert!((h.app.lath_pin_effect().unwrap() - 0.00138).abs() < 5e-5);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let _ = text_position(&output, tr!("lath.show_bend"));
    let straight = ConstructionGuide::lath_around(&xz(&[(0., 0.), (1., 0.)]), DVec3::Y, [None; 2]).unwrap();
    let (mut h, _) = with_lath(straight);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let _ = text_position(&output, tr!("lath.straight"));
}
