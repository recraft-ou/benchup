use super::*;
use benchup_core::ConstructionGuide;

fn square_harness() -> Harness {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Square);
    h.app.doc.snap_to_axes = false;
    h.app.snap_to_grid = false;
    h
}
/// A box of 1 by 0.4 by 0.3 m; the top, the front (-Y) and the right (+X) are seen.
fn with_box() -> Harness {
    let mut h = square_harness();
    ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(1., 0.4, 0.3));
    h.app.doc.camera.target = DVec3::new(0.5, 0.2, 0.15);
    h.app.doc.camera.distance = 2.5;
    h.frame(vec![], egui::Modifiers::NONE);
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
fn only(h: &Harness) -> ConstructionGuide {
    assert_eq!(h.app.doc.model.guides.len(), 1);
    h.app.doc.model.guides.values().next().unwrap().clone()
}
/// The one guide goes through `at` and runs along `way`, either way round.
fn stands(h: &Harness, at: DVec3, way: DVec3) {
    let guide = only(h);
    assert!(guide.origin.distance(at) < 2e-3, "{} is not {at}", guide.origin);
    assert!(guide.direction.unwrap().cross(way.normalize()).length() < 1e-6, "{:?} is not {way}", guide.direction);
}
fn undo(h: &mut Harness) { h.app.undo(&h.ctx.clone(), false); }
/// The corner at the front, right and top of the box, where three edges meet.
const CORNER: DVec3 = DVec3::new(1., 0., 0.3);

#[test]
fn a_square_is_placed_by_click_and_by_typing() {
    let mut h = with_box();
    let empty = h.app.doc.model.clone();
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
    let preview = h.app.measurement_guide().unwrap();
    assert!((preview.origin.z - 0.3).abs() < 1e-9 && preview.origin.y.abs() < 1e-9);
    enter(&mut h, "300mm");
    assert!(only(&h).origin.distance(DVec3::new(0.7, 0., 0.3)) < 1e-9);
    stands(&h, DVec3::new(0.7, 0., 0.3), DVec3::Y);
    assert!(h.app.doc.model.edges == empty.edges && h.app.doc.model.faces == empty.faces);
    let first = h.app.doc.model.clone();
    enter(&mut h, "250mm");
    stands(&h, DVec3::new(0.75, 0., 0.3), DVec3::Y);
    undo(&mut h);
    assert_eq!(h.app.doc.model, first);
    undo(&mut h);
    assert_eq!(h.app.doc.model, empty);
    // By pointer, which need not be on the edge.
    click(&mut h, CORNER);
    click(&mut h, DVec3::new(0.4, 0.15, 0.3));
    let guide = only(&h);
    assert!(guide.origin.x > 0.2 && guide.origin.x < 0.6 && guide.origin.y.abs() < 1e-9);
    // Past the other end.
    undo(&mut h);
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
    enter(&mut h, "1500mm");
    stands(&h, DVec3::new(-0.5, 0., 0.3), DVec3::Y);
}

#[test]
fn the_pointer_chooses_the_edge_at_a_corner() {
    for (toward, at) in [
        (DVec3::new(0.6, 0., 0.3), DVec3::new(0.9, 0., 0.3)),
        (DVec3::new(1., 0.3, 0.3), DVec3::new(1., 0.1, 0.3)),
        (DVec3::new(1., 0., 0.05), DVec3::new(1., 0., 0.2)),
    ] {
        let mut h = with_box();
        click(&mut h, CORNER);
        // Another edge first: the choice is not final.
        hover(&mut h, DVec3::new(0.6, 0., 0.3));
        hover(&mut h, toward);
        enter(&mut h, "100mm");
        assert!(only(&h).origin.distance(at) < 1e-9, "{} is not {at}", only(&h).origin);
    }
}

#[test]
fn the_face_under_the_pointer_is_used() {
    for (toward, way) in [(DVec3::new(0.6, 0.15, 0.3), DVec3::Y), (DVec3::new(0.6, 0., 0.15), DVec3::Z)] {
        let mut h = with_box();
        click(&mut h, DVec3::new(0.5, 0., 0.3));
        hover(&mut h, toward);
        // Back along the edge itself the face stays.
        hover(&mut h, DVec3::new(0.7, 0., 0.3));
        enter(&mut h, "200mm");
        stands(&h, DVec3::new(0.7, 0., 0.3), way);
    }
}

#[test]
fn along_the_edge_itself_the_face_that_looks_at_the_viewer_is_used() {
    for (pitch, way) in [(0.3, DVec3::Z), (1.2, DVec3::Y)] {
        let mut h = with_box();
        h.app.doc.camera.yaw = -1.4;
        h.app.doc.camera.pitch = pitch;
        h.frame(vec![], egui::Modifiers::NONE);
        click(&mut h, CORNER);
        hover(&mut h, DVec3::new(0.6, 0., 0.3));
        enter(&mut h, "300mm");
        stands(&h, DVec3::new(0.7, 0., 0.3), way);
    }
}

#[test]
fn a_square_starts_at_any_point_of_an_edge_and_goes_both_ways() {
    for (toward, x) in [(0.8, 0.6), (0.1, 0.2)] {
        let mut h = with_box();
        click(&mut h, DVec3::new(0.4, 0., 0.3));
        let start = h.app.measurement.as_ref().unwrap().points[0];
        hover(&mut h, DVec3::new(toward, 0., 0.3));
        enter(&mut h, "200mm");
        let guide = only(&h);
        assert!((guide.origin.distance(start) - 0.2).abs() < 1e-9);
        assert!((guide.origin.x - x).abs() < 0.01, "{}", guide.origin);
    }
}

#[test]
fn zero_stands_at_the_start() {
    let mut h = with_box();
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
    enter(&mut h, "0");
    stands(&h, CORNER, DVec3::Y);
    // So does a second click at the start.
    let mut h = with_box();
    click(&mut h, CORNER);
    click(&mut h, CORNER);
    assert!(only(&h).origin.distance(CORNER) < 1e-9);
}

#[test]
fn bad_input_is_refused_and_the_start_kept() {
    let mut h = with_box();
    click(&mut h, DVec3::new(-0.6, -0.4, 0.));
    assert!(h.app.measurement.is_none() && h.app.notice.is_some());
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0., 0.3));
    for text in ["-100mm", "3:4", "abc"] {
        h.app.notice = None;
        enter(&mut h, text);
        assert!(h.app.notice.is_some(), "{text}");
        assert!(h.app.doc.model.guides.is_empty());
        assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 1);
    }
    // A colon is typed, not dropped: 3:4 must not turn into 34.
    h.app.length_input.clear();
    for c in ["3", ":", "4"] { h.frame(vec![egui::Event::Text(c.into())], egui::Modifiers::NONE); }
    assert_eq!(h.app.length_input, "3:4");
}

#[test]
fn a_loose_edge_gets_a_level_square() {
    // A rafter, and a post.
    for (end, way) in [(DVec3::new(0.8, 0., 0.6), DVec3::Y), (DVec3::Z, DVec3::ZERO)] {
        let mut h = square_harness();
        h.app.doc.model.add_edge(DVec3::ZERO, end).unwrap();
        h.frame(vec![], egui::Modifiers::NONE);
        click(&mut h, DVec3::ZERO);
        hover(&mut h, end * 0.6);
        enter(&mut h, "300mm");
        let guide = only(&h);
        assert!(guide.origin.distance(end.normalize() * 0.3) < 1e-9);
        let direction = guide.direction.unwrap();
        assert!(direction.z.abs() < 1e-9 && direction.dot(end).abs() < 1e-9);
        assert!(way == DVec3::ZERO || direction.cross(way).length() < 1e-9);
    }
}

#[test]
fn an_arrow_key_chooses_the_plane_of_a_loose_edge() {
    let mut h = square_harness();
    h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    click(&mut h, DVec3::ZERO);
    hover(&mut h, DVec3::X * 0.6);
    // Square to Y stands upright.
    h.key(Key::ArrowLeft);
    hover(&mut h, DVec3::X * 0.5);
    enter(&mut h, "300mm");
    stands(&h, DVec3::X * 0.3, DVec3::Z);
    // The edge runs straight through the plane square to X.
    let mut h = square_harness();
    h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    click(&mut h, DVec3::ZERO);
    h.key(Key::ArrowRight);
    hover(&mut h, DVec3::X * 0.5);
    h.app.notice = None;
    enter(&mut h, "300mm");
    assert!(h.app.doc.model.guides.is_empty() && h.app.notice.is_some());
    assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 1);
}

#[test]
fn a_square_snaps_to_things_beside_the_edge() {
    let mut h = with_box();
    h.app.doc.model.add_edge(DVec3::new(0.35, -0.3, 0.), DVec3::new(0.35, -0.6, 0.)).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    click(&mut h, DVec3::new(1., 0., 0.));
    hover(&mut h, DVec3::new(0.6, 0., 0.));
    click(&mut h, DVec3::new(0.35, -0.3, 0.));
    assert!(only(&h).origin.distance(DVec3::X * 0.35) < 1e-9, "{}", only(&h).origin);
}

#[test]
fn a_square_on_a_guide() {
    let mut h = square_harness();
    let line = h.app.doc.model.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
    h.frame(vec![], egui::Modifiers::NONE);
    click(&mut h, DVec3::X * 0.2);
    let start = h.app.measurement.as_ref().unwrap().points[0];
    hover(&mut h, DVec3::X * 0.7);
    enter(&mut h, "300mm");
    h.app.doc.model.guides.remove(&line);
    stands(&h, start + DVec3::X * 0.3, DVec3::Y);
}

#[test]
fn a_square_is_made_while_measure_only_is_on() {
    let mut h = with_box();
    h.app.create_guides = false;
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
    enter(&mut h, "300mm");
    enter(&mut h, "200mm");
    stands(&h, DVec3::new(0.8, 0., 0.3), DVec3::Y);
    assert!(!h.app.create_guides);
}

#[test]
fn esc_leaves_no_half_square() {
    let mut h = with_box();
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0., 0.3));
    h.key(Key::Escape);
    assert!(h.app.measurement.is_none() && h.app.doc.model.guides.is_empty());
    assert_eq!(h.app.tool, Tool::Square);
}

#[test]
fn an_edge_in_an_open_group_is_used() {
    let mut h = square_harness();
    let group = ui_solid_box(&mut h.app.doc.model, DVec3::ZERO, DVec3::new(1., 0.4, 0.3));
    h.app.doc.camera.target = DVec3::new(0.5, 0.2, 0.15);
    h.app.doc.camera.distance = 2.5;
    h.app.doc.model.edit_context = Some(group);
    h.frame(vec![], egui::Modifiers::NONE);
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
    enter(&mut h, "300mm");
    stands(&h, DVec3::new(0.7, 0., 0.3), DVec3::Y);
    let id = *h.app.doc.model.guides.keys().next().unwrap();
    assert_eq!(h.app.doc.model.parent(id), Some(group));
}

fn bevel(h: &mut Harness, angle: &str) {
    h.app.square_settings = square_tool::SquareSettings { bevel: true, angle: angle.into() };
}

#[test]
fn a_bevel_takes_degrees_and_proportions() {
    for (angle, across) in [("60", 3_f64.sqrt()), ("3:4", 0.75), ("3:4:5", 0.75), ("90", 1e12)] {
        let mut h = with_box();
        bevel(&mut h, angle);
        click(&mut h, CORNER);
        hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
        enter(&mut h, "300mm");
        // Away from the start, into the top.
        stands(&h, DVec3::new(0.7, 0., 0.3), DVec3::new(-1., across, 0.));
    }
}

#[test]
fn a_bad_bevel_is_refused_and_the_start_kept() {
    for angle in ["0", "180", "3:4:6", ""] {
        let mut h = with_box();
        bevel(&mut h, angle);
        click(&mut h, CORNER);
        hover(&mut h, DVec3::new(0.6, 0., 0.3));
        h.app.notice = None;
        enter(&mut h, "300mm");
        assert!(h.app.doc.model.guides.is_empty() && h.app.notice.is_some(), "{angle}");
        click(&mut h, DVec3::new(0.6, 0., 0.3));
        assert!(h.app.doc.model.guides.is_empty(), "{angle}");
        assert_eq!(h.app.measurement.as_ref().unwrap().points.len(), 1);
    }
}

#[test]
fn tab_leans_the_bevel_the_other_way() {
    let mut h = with_box();
    bevel(&mut h, "3:4");
    let sidebar = h.app.inspector;
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
    h.key(Key::Tab);
    assert_eq!(h.app.inspector, sidebar);
    enter(&mut h, "300mm");
    stands(&h, DVec3::new(0.7, 0., 0.3), DVec3::new(1., 0.75, 0.));
    // With nothing being drawn Tab is the sidebar's again; the next bevel leans away.
    h.key(Key::Tab);
    assert_ne!(h.app.inspector, sidebar);
    h.key(Key::Tab);
    undo(&mut h);
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0.1, 0.3));
    enter(&mut h, "300mm");
    stands(&h, DVec3::new(0.7, 0., 0.3), DVec3::new(-1., 0.75, 0.));
    // A square has nothing to lean.
    h.app.square_settings.bevel = false;
    click(&mut h, CORNER);
    h.key(Key::Tab);
    assert_ne!(h.app.inspector, sidebar);
}

#[test]
fn changing_the_choice_ends_adjusting_the_last_line() {
    let mut h = with_box();
    click(&mut h, CORNER);
    hover(&mut h, DVec3::new(0.6, 0., 0.3));
    enter(&mut h, "300mm");
    let button = accessible_control_position(&mut h, "Bevel");
    h.click(button);
    assert!(h.app.square_settings.bevel && h.app.measurement.is_none());
    assert_eq!(h.app.doc.model.guides.len(), 1);
    let button = accessible_control_position(&mut h, "Square");
    h.click(button);
    assert!(h.app.tool == Tool::Square);
}
