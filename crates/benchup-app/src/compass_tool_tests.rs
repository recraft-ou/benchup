use super::*;
use benchup_core::ConstructionGuide;

fn compass(arc: bool) -> Harness {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Compass);
    h.app.doc.snap_to_axes = false;
    h.app.snap_to_grid = false;
    h.app.compass_settings.arc = arc;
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
fn enter(h: &mut Harness, text: &str) {
    h.app.length_input = text.into();
    h.key(Key::Enter);
}
fn only(h: &Harness) -> (u64, ConstructionGuide) {
    assert_eq!(h.app.doc.model.guides.len(), 1);
    let (id, guide) = h.app.doc.model.guides.iter().next().unwrap();
    assert!(guide.circle.is_some());
    (*id, guide.clone())
}
fn undo(h: &mut Harness) { h.app.undo(&h.ctx.clone(), false); }
fn close(a: DVec3, b: DVec3, slack: f64) { assert!(a.distance(b) < slack, "{a} is not {b}"); }
/// On the ground, at an angle in degrees.
fn round(radius: f64, degrees: f64) -> DVec3 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    DVec3::new(radius * cos, radius * sin, 0.)
}
/// A centre at zero and a beginning on X, one metre away.
fn begun() -> Harness {
    let mut h = compass(true);
    click(&mut h, DVec3::ZERO);
    hover(&mut h, DVec3::X * 0.5);
    click(&mut h, DVec3::X);
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 2);
    h
}
fn swing(h: &mut Harness, angles: impl IntoIterator<Item = i32>) {
    for angle in angles { hover(h, round(1., f64::from(angle))); }
}
fn sweep(h: &Harness) -> f64 { only(h).1.circle.unwrap().sweep.to_degrees() }

#[test]
fn a_circle_is_struck_by_click_and_by_typing() {
    let mut h = compass(false);
    let empty = h.app.doc.model.clone();
    click(&mut h, DVec3::ZERO);
    hover(&mut h, DVec3::X * 0.5);
    assert!((h.app.measurement_guide().unwrap().radius().unwrap() - 0.5).abs() < 2e-3);
    enter(&mut h, "600mm");
    let (id, guide) = only(&h);
    close(guide.origin, DVec3::ZERO, 1e-9);
    assert!((guide.radius().unwrap() - 0.6).abs() < 1e-12 && guide.is_full_circle());
    assert_eq!(h.app.selected, BTreeSet::from([id]));
    assert!(h.app.doc.model.edges.is_empty());
    let first = h.app.doc.model.clone();
    enter(&mut h, "700mm");
    assert!((only(&h).1.radius().unwrap() - 0.7).abs() < 1e-12);
    undo(&mut h);
    assert_eq!(h.app.doc.model, first);
    undo(&mut h);
    assert_eq!(h.app.doc.model, empty);
    click(&mut h, DVec3::ZERO);
    click(&mut h, DVec3::new(0.3, 0.4, 0.));
    assert!((only(&h).1.radius().unwrap() - 0.5).abs() < 2e-3);
}

#[test]
fn an_arc_is_struck_by_clicks_and_by_angle() {
    let mut h = begun();
    swing(&mut h, [30, 60]);
    click(&mut h, round(1.4, 90.));
    let (_, guide) = only(&h);
    close(guide.circle_ends()[0], DVec3::X, 2e-3);
    close(guide.circle_ends()[1], DVec3::Y, 2e-3);
    assert!((sweep(&h) - 90.).abs() < 0.2);
    for (typed, degrees) in [("90", 90.), ("3:4", 0.75_f64.atan().to_degrees()), ("360", 360.)] {
        enter(&mut h, typed);
        assert!((sweep(&h) - degrees).abs() < 1e-9, "{typed}: {}", sweep(&h));
    }
    assert!(only(&h).1.is_full_circle());
}

#[test]
fn a_typed_angle_runs_to_the_side_of_the_pointer() {
    for side in [1, -1] {
        let mut h = begun();
        swing(&mut h, [20 * side]);
        enter(&mut h, "90");
        close(only(&h).1.circle_ends()[1], DVec3::Y * f64::from(side), 2e-3);
        // And stays there.
        enter(&mut h, "180");
        enter(&mut h, "90");
        close(only(&h).1.circle_ends()[1], DVec3::Y * f64::from(side), 2e-3);
    }
}

#[test]
fn an_arc_goes_round_the_way_the_pointer_went() {
    for side in [1, -1] {
        let mut h = begun();
        swing(&mut h, (1..=9).map(|i| i * 30 * side));
        let far = h.app.measurement.as_ref().unwrap().sweep.to_degrees();
        assert!((far - 270. * f64::from(side)).abs() < 0.3, "{far}");
        // Back again, and then past the beginning to the other side.
        swing(&mut h, (1..=8).rev().map(|i| i * 30 * side));
        assert!((h.app.measurement.as_ref().unwrap().sweep.to_degrees().abs() - 30.).abs() < 0.3);
        swing(&mut h, [-20 * side]);
        assert!((h.app.measurement.as_ref().unwrap().sweep.to_degrees() + 20. * f64::from(side)).abs() < 0.3);
        // Once round and on: it starts over.
        swing(&mut h, (0..=13).map(|i| i * 30 * side));
        assert!((h.app.measurement.as_ref().unwrap().sweep.to_degrees() - 30. * f64::from(side)).abs() < 0.3);
    }
}

#[test]
fn the_circle_lies_in_the_clicked_face_or_level() {
    for (at, normal) in [(DVec3::new(0.5, 0.2, 0.3), DVec3::Z), (DVec3::new(0.5, 0., 0.15), DVec3::Y), (DVec3::new(1., 0.2, 0.15), DVec3::X), (DVec3::new(-0.4, -0.4, 0.), DVec3::Z)] {
        let mut h = compass(false);
        ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(1., 0.4, 0.3));
        h.app.doc.camera.target = DVec3::new(0.5, 0.2, 0.15);
        h.app.doc.camera.distance = 2.5;
        h.frame(vec![], egui::Modifiers::NONE);
        click(&mut h, at);
        enter(&mut h, "100mm");
        let (_, guide) = only(&h);
        assert!(guide.circle.as_ref().unwrap().normal.cross(normal).length() < 1e-9, "{at}: {guide:?}");
        close(guide.origin, at, 5e-3);
        for p in guide.points() { assert!((p - guide.origin).dot(normal).abs() < 1e-9); }
    }
}

#[test]
fn an_arrow_key_chooses_the_plane() {
    let mut h = compass(true);
    click(&mut h, DVec3::ZERO);
    h.key(Key::ArrowLeft);
    hover(&mut h, DVec3::new(0.5, 0., 0.5));
    click(&mut h, DVec3::Z * 0.5);
    hover(&mut h, DVec3::new(0.3, 0., 0.4));
    enter(&mut h, "90");
    let (_, guide) = only(&h);
    assert!(guide.circle.as_ref().unwrap().normal.cross(DVec3::Y).length() < 1e-9);
    close(guide.circle_ends()[1], DVec3::X * 0.5, 3e-3);
    // Also when it is adjusted after the key was let go.
    enter(&mut h, "180");
    close(only(&h).1.circle_ends()[1], DVec3::Z * -0.5, 3e-3);
}

#[test]
fn a_kept_radius_needs_only_the_centre() {
    let mut h = compass(false);
    h.app.compass_settings.keep = true;
    // Nothing is set yet: the first one is struck as ever.
    click(&mut h, DVec3::ZERO);
    enter(&mut h, "400mm");
    click(&mut h, DVec3::X);
    click(&mut h, DVec3::new(0.2, 0.9, 0.));
    let radii: Vec<_> = h.app.doc.model.guides.values().map(|g| g.radius().unwrap()).collect();
    assert_eq!(radii.len(), 3);
    assert!(radii.iter().all(|r| (r - 0.4).abs() < 1e-9), "{radii:?}");
    // The last one can still be adjusted, and that is the radius from then on.
    enter(&mut h, "300mm");
    assert_eq!(h.app.doc.model.guides.len(), 3);
    assert!((h.app.compass_radius.unwrap() - 0.3).abs() < 1e-12);
    // An arc: centre, beginning, end.
    h.app.compass_settings.arc = true;
    h.app.measurement = None;
    click(&mut h, DVec3::X * -1.);
    click(&mut h, DVec3::new(-0.2, 0., 0.));
    hover(&mut h, DVec3::new(-0.8, 0.5, 0.));
    enter(&mut h, "60");
    let arc = h.app.doc.model.guides.values().find(|g| !g.is_full_circle()).unwrap();
    assert!((arc.radius().unwrap() - 0.3).abs() < 1e-9);
    close(arc.circle_ends()[0], DVec3::X * -0.7, 3e-3);
}

#[test]
fn two_equal_arcs_are_struck_from_two_points_and_their_crossings_caught() {
    let mut h = compass(false);
    h.app.compass_settings.keep = true;
    h.app.compass_radius = Some(0.5);
    let ends = [DVec3::ZERO, DVec3::X * 0.8];
    h.app.doc.model.add_edge(ends[0], ends[1]).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    for end in ends { click(&mut h, end); }
    assert_eq!(h.app.doc.model.guides.len(), 2);
    h.app.set_tool(Tool::Line);
    for y in [0.3, -0.3] { click(&mut h, DVec3::new(0.402, y + 0.002, 0.)); }
    let drawn: Vec<_> = h.app.doc.model.vertices.values().map(|v| v.position).collect();
    // The square line through the middle, without measuring.
    for p in [DVec3::new(0.4, 0.3, 0.), DVec3::new(0.4, -0.3, 0.)] {
        assert!(drawn.iter().any(|q| q.distance(p) < 1e-9), "{drawn:?}");
    }
}

#[test]
fn a_crossing_of_a_line_and_an_edge_is_caught_but_not_when_hidden() {
    let mut h = compass(false);
    h.app.doc.model.add_edge(DVec3::NEG_X, DVec3::X).unwrap();
    let line = h.app.doc.model.add_guide(DVec3::new(0.3, 0.5, 0.), Some(DVec3::Y)).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    hover(&mut h, DVec3::new(0.305, 0.003, 0.));
    let snap = h.app.snap.unwrap();
    assert_eq!(snap.kind, Inference::Crossing);
    close(snap.point, DVec3::X * 0.3, 1e-9);
    h.app.doc.model.hidden.insert(line);
    h.app.changed(&h.ctx.clone());
    h.frame(vec![], egui::Modifiers::NONE);
    hover(&mut h, DVec3::new(0.306, 0.002, 0.));
    assert_ne!(h.app.snap.unwrap().kind, Inference::Crossing);
}

#[test]
fn bad_input_is_refused_and_the_points_kept() {
    let mut h = compass(true);
    click(&mut h, DVec3::ZERO);
    hover(&mut h, DVec3::X * 0.5);
    for (points, texts) in [(1, ["0", "3:4", "abc"]), (2, ["0", "400", "abc"])] {
        for text in texts {
            h.app.notice = None;
            enter(&mut h, text);
            assert!(h.app.notice.is_some(), "{text}");
            assert!(h.app.doc.model.guides.is_empty());
            assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), points);
        }
        h.app.length_input.clear();
        if points == 1 {
            click(&mut h, DVec3::ZERO);
            assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 1);
            click(&mut h, DVec3::X);
        }
    }
    for c in ["3", ":", "4"] { h.frame(vec![egui::Event::Text(c.into())], egui::Modifiers::NONE); }
    assert_eq!(h.app.length_input, "3:4");
}

#[test]
fn another_choice_drops_what_is_half_drawn() {
    let mut h = compass(false);
    h.frame(vec![], egui::Modifiers::NONE);
    click(&mut h, DVec3::ZERO);
    let at = accessible_control_position(&mut h, tr!("compass.keep_radius"));
    h.click(at);
    assert!(h.app.compass_settings.keep && h.app.measurement.is_none() && h.app.doc.model.guides.is_empty());
}

#[test]
fn esc_leaves_no_half_circle() {
    let mut h = begun();
    swing(&mut h, [40]);
    h.key(Key::Escape);
    assert!(h.app.measurement.is_none() && h.app.doc.model.guides.is_empty());
    assert_eq!(h.app.tool, Tool::Compass);
}

#[test]
fn a_circle_is_made_while_measure_only_is_on() {
    let mut h = compass(false);
    h.app.create_guides = false;
    click(&mut h, DVec3::ZERO);
    enter(&mut h, "300mm");
    enter(&mut h, "200mm");
    assert!((only(&h).1.radius().unwrap() - 0.2).abs() < 1e-12);
    assert!(!h.app.create_guides);
}

fn with(guide: ConstructionGuide) -> (Harness, u64) {
    let mut h = Harness::new();
    let id = h.app.doc.model.add_circle(guide).unwrap();
    h.app.selected = BTreeSet::from([id]);
    h.app.inspector = true;
    h.frame(vec![], egui::Modifiers::NONE);
    (h, id)
}
fn type_in(h: &mut Harness, label: &str, text: &str) {
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let at = egui::pos2(h.app.viewport.right() + 200., text_position(&output, label).y);
    h.click(at);
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![egui::Event::Text(text.into())], egui::Modifiers::NONE);
    h.key(Key::Enter);
}

#[test]
fn radius_and_angle_are_typed() {
    let arc = ConstructionGuide::arc_around(DVec3::X, DVec3::new(1., 0.5, 0.), DVec3::Z, 1.).unwrap();
    let (mut h, id) = with(arc);
    let first = h.app.doc.model.clone();
    type_in(&mut h, tr!("app.radius"), "800mm");
    let guide = h.app.doc.model.guides[&id].clone();
    assert!((guide.radius().unwrap() - 0.8).abs() < 1e-12);
    close(guide.origin, DVec3::X, 1e-12);
    close(guide.circle_ends()[0], DVec3::new(1., 0.8, 0.), 1e-9);
    let second = h.app.doc.model.clone();
    type_in(&mut h, tr!("app.angle"), "90");
    close(h.app.doc.model.guides[&id].circle_ends()[1], DVec3::X * 0.2, 1e-9);
    undo(&mut h);
    assert_eq!(h.app.doc.model, second);
    undo(&mut h);
    assert_eq!(h.app.doc.model, first);
}

#[test]
fn a_bad_value_is_refused_and_told() {
    let (mut h, _) = with(ConstructionGuide::circle_around(DVec3::ZERO, DVec3::X, DVec3::Z).unwrap());
    let before = h.app.doc.model.clone();
    h.app.notice = None;
    type_in(&mut h, tr!("app.radius"), "0");
    assert!(h.app.notice.is_some());
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn a_locked_circle_is_not_changed() {
    let (mut h, id) = with(ConstructionGuide::circle_around(DVec3::ZERO, DVec3::X, DVec3::Z).unwrap());
    h.app.doc.model.locked.insert(id);
    h.frame(vec![], egui::Modifiers::NONE);
    let before = h.app.doc.model.clone();
    type_in(&mut h, tr!("app.radius"), "800mm");
    assert_eq!(h.app.doc.model, before);
    let bigger = before.guides[&id].with_radius(2.);
    h.app.change_circle(id, bigger, &h.ctx.clone());
    assert_eq!(h.app.doc.model, before);
}

#[test]
fn a_line_is_caught_at_the_edge_it_starts_on() {
    let mut h = Harness::new();
    h.app.doc.model.add_edge(DVec3::NEG_X, DVec3::X).unwrap();
    // As the square leaves it: the line's own origin lies on the edge.
    h.app.doc.model.add_guide(DVec3::X * 0.3, Some(DVec3::Y)).unwrap();
    h.app.set_tool(Tool::Line);
    h.frame(vec![], egui::Modifiers::NONE);
    hover(&mut h, DVec3::new(0.305, 0.003, 0.));
    assert_eq!(h.app.snap.unwrap().point, DVec3::X * 0.3);
}
