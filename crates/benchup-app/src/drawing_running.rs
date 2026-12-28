//! Running dimensions for a timber sheet: every shoulder, joint end and hole
//! measured from the zero end, with a second set across from the reference edge.
use super::*;
use benchup_core::document::{DrawingAnchor, DrawingAnnotation};
use projection::EdgeRuns;
use std::collections::HashMap;

/// Points closer than this count as one, in metres.
const SAME: f64 = 0.0005;
pub(super) const TEXT: f32 = 9.;
/// Between the timber and the row of numbers, in points.
const CLEARANCE: f32 = 18.;
/// The slanted part of a leader, across its number's row.
const BEND: f32 = 7.;
/// Joints this close to an end are measured across beside that end.
const NEAR_END: f32 = 60.;

struct Point {
    /// From the zero end and down the paper, in metres.
    at: [f64; 2],
    anchor: DrawingAnchor,
    hole: bool,
}

/// Replace the running dimensions of `sheet` with those suggested on its page.
/// Dimensions placed by hand are not touched.
pub(super) fn apply(sheet: &mut DrawingSheet, page: &page::Page) {
    sheet.annotations.retain(|annotation| !annotation.running);
    sheet.annotations.extend(page.running.iter().cloned());
}

/// Moves labels as little as needed to keep them in order and apart.
fn spread(wants: &[f32], sizes: &[f32], lo: f32, hi: f32) -> Vec<f32> {
    // Each cluster is a run of touching labels, centred on what they want.
    let mut clusters: Vec<(f32, f32, usize)> = Vec::new(); // start, length, labels
    let mut offsets = Vec::new();
    for (i, (&want, &size)) in wants.iter().zip(sizes).enumerate() {
        let limit = |start: f32, length: f32| start.min(hi - length).max(lo);
        clusters.push((limit(want - size * 0.5, size), size, 1));
        offsets.push(size * 0.5);
        while let [.., a, b] = clusters.as_slice() && a.0 + a.1 > b.0 {
            let (length, count) = (a.1 + b.1, a.2 + b.2);
            let first = i + 1 - count;
            clusters.truncate(clusters.len() - 2);
            let mut before = 0.;
            let mut sum = 0.;
            for k in first..=i {
                offsets[k] = before + sizes[k] * 0.5;
                before += sizes[k];
                sum += wants[k] - offsets[k];
            }
            clusters.push((limit(sum / count as f32, length), length, count));
        }
    }
    let mut i = 0;
    let mut out = Vec::with_capacity(wants.len());
    for (start, _, count) in clusters {
        for _ in 0..count {
            out.push(start + offsets[i]);
            i += 1;
        }
    }
    out
}

/// Corners and hole centres to measure in one view of the timber.
fn points(source: &page::Source, runs: &EdgeRuns, view: &page::PlacedView) -> (Vec<Point>, Vec<(f64, f64)>) {
    let model = &source.doc.model;
    let camera = &view.projection.camera;
    let paper = |p: DVec3| {
        let d = p - camera.target;
        [d.dot(camera.right()), -d.dot(camera.up())]
    };
    let mut directions: HashMap<u64, Vec<DVec2>> = HashMap::new();
    let mut along = Vec::new();
    for ([a, b], [shows_a, shows_b], visible) in view.projection.visible_lines(model, runs) {
        let [p, q] = [a, b].map(|id| DVec2::from_array(paper(model.vertices[&id].position)));
        let Some(direction) = (q - p).try_normalize() else { continue };
        if (p.y - q.y).abs() < SAME {
            along.push(((p.y + q.y) * 0.5, visible));
        }
        for (id, shows, direction) in [(a, shows_a, direction), (b, shows_b, -direction)] {
            if shows {
                directions.entry(id).or_default().push(direction);
            }
        }
    }
    let mut found = Vec::new();
    // A round opening is measured at its centre, not at the points of its rim.
    let facing = camera.right().cross(camera.up());
    for face in model.faces.values().filter(|face| !source.entities.get(face.id).hidden) {
        for ring in face.holes.iter().filter(|ring| ring.len() >= 8 && ring.len() % 2 == 0) {
            let rim: Vec<_> = ring.iter().map(|id| model.vertices[id].position).collect();
            let center = rim.iter().sum::<DVec3>() / rim.len() as f64;
            let radius = rim[0].distance(center);
            let half = ring.len() / 2;
            if rim.iter().any(|p| (p.distance(center) - radius).abs() > radius * 0.02)
                || ((rim[0] + rim[half]) * 0.5).distance(center) > SAME
            {
                continue;
            }
            let normal = (rim[0] - center).cross(rim[half / 2] - center).normalize_or_zero();
            let shown = ring.iter().any(|id| directions.contains_key(id));
            for id in ring {
                directions.remove(id);
            }
            if shown && normal.dot(facing).abs() > 0.9 {
                found.push(Point {
                    at: paper(center),
                    anchor: DrawingAnchor::SpanMidpoint(ring[0], ring[half]),
                    hole: true,
                });
            }
        }
    }
    // Facets of a curve meet at a small angle; a corner turns more.
    let turns = |a: DVec2, b: DVec2| a.dot(-b) < 35_f64.to_radians().cos();
    for (id, ends) in directions {
        if ends.len() == 1 || ends.iter().enumerate().any(|(i, a)| ends[..i].iter().any(|b| turns(*a, *b))) {
            found.push(Point {
                at: paper(model.vertices[&id].position),
                anchor: DrawingAnchor::Vertex(id),
                hole: false,
            });
        }
    }
    (found, along)
}

/// The running dimensions of one side. `from_top` tells which edge of the
/// view is the reference for the distances across.
pub(super) fn suggest(
    source: &page::Source,
    runs: &EdgeRuns,
    view: &page::PlacedView,
    rect: Rect,
    block: u32,
    from_top: bool,
) -> Vec<DrawingAnnotation> {
    let (mut found, along) = points(source, runs, view);
    let model = &source.doc.model;
    let camera = &view.projection.camera;
    let mut extremes: [Option<(f64, u64)>; 4] = [None; 4];
    for (&id, vertex) in model.vertices.iter().filter(|(id, _)| !model.is_hidden(**id)) {
        let d = vertex.position - camera.target;
        let (x, y) = (d.dot(camera.right()), -d.dot(camera.up()));
        for (slot, value) in extremes.iter_mut().zip([x, -x, y, -y]) {
            if slot.is_none_or(|(best, _)| value < best) {
                *slot = Some((value, id));
            }
        }
    }
    let [Some((left, zero)), Some((right, end)), Some((top, upper)), Some((bottom, lower))] = extremes else {
        return Vec::new();
    };
    let (right, bottom) = (-right, -bottom);
    let length = right - left;
    // The ends are always measured, also when a rounding hides their corners.
    for (at, id) in [(left, zero), (right, end)] {
        if !found.iter().any(|p| (p.at[0] - at).abs() < SAME) {
            let y = (model.vertices[&id].position - camera.target).dot(camera.up());
            found.push(Point { at: [at, -y], anchor: DrawingAnchor::Vertex(id), hole: false });
        }
    }
    let on_paper = |x: f64, y: f64| view.origin + egui::vec2(x as f32, y as f32) * view.factor;
    let relative = |p: Pos2| [(p.x - rect.left()) / rect.width(), (p.y - rect.top()) / rect.height()];
    let text = |value: f64| label(value);
    let mut out = Vec::new();
    let mut add = |kind, from, anchor, at: Pos2| {
        out.push(DrawingAnnotation {
            view: block,
            kind,
            tolerance: None,
            anchors: vec![DrawingAnchor::Vertex(from), anchor],
            label: relative(at),
            text: String::new(),
            running: true,
        });
    };

    // Along the timber: one row above it, each number from the topmost point at that place.
    found.sort_by(|a, b| a.at[0].total_cmp(&b.at[0]).then(a.at[1].total_cmp(&b.at[1])));
    let mut row: Vec<&Point> = Vec::new();
    for point in &found {
        match row.last_mut() {
            Some(last) if point.at[0] - last.at[0] < SAME => {
                if point.at[1] < last.at[1] {
                    *last = point;
                }
            }
            _ => row.push(point),
        }
    }
    let width = |value: f64| crate::pdf_header::paper_width(&text(value), f64::from(TEXT)) as f32 + 5.;
    let y = (on_paper(0., top).y - CLEARANCE).max(rect.top() + TEXT);
    let wants: Vec<_> = row.iter().map(|p| on_paper(p.at[0], 0.).x).collect();
    let sizes: Vec<_> = row.iter().map(|p| width(p.at[0] - left)).collect();
    // The heading of the view keeps its place on low blocks.
    let heading = if y < rect.top() + 22. { 70. } else { 0. };
    for (point, x) in row.iter().zip(spread(&wants, &sizes, rect.left() + heading, rect.right())) {
        add(DrawingTool::Baseline, zero, point.anchor, egui::pos2(x, y));
    }

    // Across it: joints only. The long edges are the timber's own profile.
    let profile = |y: f64| {
        along.iter().filter(|line| (line.0 - y).abs() < SAME).map(|line| line.1).sum::<f64>() > length * 0.4
    };
    let (edge, from) = if from_top { (top, upper) } else { (bottom, lower) };
    let across = |point: &Point| (point.at[1] - edge).abs();
    let mut groups: [Vec<&Point>; 3] = Default::default();
    for point in &found {
        let y = point.at[1];
        let on_outline = (y - top).abs() < SAME || (y - bottom).abs() < SAME;
        if !point.hole && (on_outline || profile(y)) {
            continue;
        }
        let near = |x: f64| ((point.at[0] - x) as f32 * view.factor).abs() < NEAR_END;
        let group = match (near(left), near(right)) {
            (true, false) => 0,
            (false, true) => 1,
            // On a short piece the nearest end takes it.
            (true, true) => usize::from(point.at[0] - left > right - point.at[0]),
            (false, false) => 2,
        };
        if !groups[group].iter().any(|other| (other.at[1] - y).abs() < SAME) {
            groups[group].push(point);
        }
    }
    for (group, points) in groups.iter_mut().enumerate() {
        points.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]));
        let places: Vec<_> = points.iter().map(|p| on_paper(p.at[0], p.at[1])).collect();
        let wants: Vec<_> = places.iter().map(|p| p.y).collect();
        // Below the row of lengths and its bent leaders, which reach out past the ends.
        let rows = spread(&wants, &vec![TEXT + 1.; wants.len()], y + TEXT * 0.5 + BEND + 1., rect.bottom());
        for ((point, place), row) in points.iter().zip(places).zip(rows) {
            let half = width(across(point)) * 0.5;
            let at = match group {
                0 => egui::pos2(on_paper(left, 0.).x - 14. - half, row),
                1 => egui::pos2(on_paper(right, 0.).x + 14. + half, row),
                _ if point.hole => egui::pos2(place.x + 14. + half, place.y),
                // Off the line it measures, on the side that is cut away.
                _ => {
                    let up = point.at[1] - top < bottom - point.at[1];
                    egui::pos2(place.x + 14. + half, place.y + if up { -TEXT } else { TEXT })
                }
            };
            add(DrawingTool::BaselineVertical, from, point.anchor, at);
        }
    }
    out
}

/// Whole millimetres without a unit, as they are read off a tape.
pub(super) fn label(metres: f64) -> String {
    format!("{:.0}", (metres * 1000.).abs().round())
}

/// A thin line from the point to its number, with a bend where the number had to move aside.
pub(super) fn ink(ink: &mut layout::Ink, vertical: bool, p: Pos2, label: Pos2, value: f64) {
    let text = self::label(value);
    let half = if vertical {
        egui::vec2(crate::pdf_header::paper_width(&text, f64::from(TEXT)) as f32 * 0.5 + 2., 0.)
    } else {
        egui::vec2(0., TEXT * 0.5 + 1.)
    };
    let toward = if vertical { label.x - p.x } else { label.y - p.y }.signum();
    let stop = label - half * toward;
    let bend = if vertical { egui::pos2(stop.x - BEND * toward, p.y) } else { egui::pos2(p.x, stop.y - BEND * toward) };
    ink.line(p, bend, 0.45);
    ink.line(bend, stop, 0.45);
    ink.label(label, text, TEXT, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_their_order_and_never_overlap() {
        let wants = [10., 12., 13., 60., 61., 200., 298., 299.];
        let sizes = [10., 20., 20., 20., 20., 20., 20., 20.];
        let at = spread(&wants, &sizes, 0., 300.);
        for i in 1..at.len() {
            assert!(at[i] - at[i - 1] >= (sizes[i] + sizes[i - 1]) * 0.5 - 1e-3, "{at:?}");
        }
        assert!(at[0] >= 5. && at[7] <= 290. && at[5] == 200., "{at:?}");
    }

    /// 3 m long, 150 wide and 200 high: a tenon at the far end, a notch in the
    /// top that splits its long edges, and a round hole in the top.
    fn timber() -> (Model, u64) {
        let mut model = Model::default();
        let outline = [
            (0., 0.), (2.9, 0.), (2.9, 0.05), (3., 0.05), (3., 0.15), (2.9, 0.15), (2.9, 0.2),
            (1.6, 0.2), (1.6, 0.17), (1.5, 0.17), (1.5, 0.2), (0., 0.2), (0., 0.),
        ]
        .map(|(x, z)| DVec3::new(x, 0., z));
        model.draw_polyline(&outline, false).unwrap();
        let face = *model.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices).unwrap().normal;
        model.push_pull(face, 0.15 / normal.y).unwrap();
        let mut rim: Vec<_> = (0..16)
            .map(|i| {
                let angle = f64::from(i) / 16. * std::f64::consts::TAU;
                DVec3::new(0.5 + angle.cos() * 0.015, 0.06 + angle.sin() * 0.015, 0.2)
            })
            .collect();
        rim.push(rim[0]);
        let before: BTreeSet<_> = model.faces.keys().copied().collect();
        model.draw_polyline(&rim, false).unwrap();
        let hole = *model.faces.iter()
            .find(|(id, face)| !before.contains(id) && face.vertices.len() == 16 && face.holes.is_empty()).unwrap().0;
        let normal = benchup_core::faces::plane(&model, &model.faces[&hole].vertices).unwrap().normal;
        model.push_pull(hole, -0.1 / normal.z).unwrap();
        let part = model.make_object(&model.root_entities(), false, "Post").unwrap();
        (model, part)
    }

    fn page(model: &Model, sheet: &DrawingSheet) -> (page::Source, page::Page) {
        let units = benchup_core::UnitSettings { length: benchup_core::LengthUnit::Inches, ..Default::default() };
        let scene = Scene::new("Frame".into(), Default::default(), model.clone());
        let set = DrawingSet { sheets: vec![sheet.clone()], ..Default::default() };
        let settings = settings(sheet, &Preferences::default());
        let mut source = None;
        page::Source::update(&mut source, &scene, &set, 0, units, 1, false).unwrap();
        let mut source = source.unwrap();
        let page = page::Page::build(&mut source, &scene, &set, 0, &settings, false);
        (source, page)
    }

    /// The numbers of one side as printed, lengthwise and across.
    fn numbers(source: &page::Source, sheet: &DrawingSheet, view: u32) -> [Vec<i32>; 2] {
        [DrawingTool::Baseline, DrawingTool::BaselineVertical].map(|kind| {
            sheet.annotations.iter().filter(|a| a.running && a.view == view && a.kind == kind).map(|a| {
                let at = |i: usize| layout::anchor_point(&source.doc.model, &Default::default(), None, a.anchors[i]).unwrap();
                let d = at(1) - at(0);
                let value = if kind == DrawingTool::Baseline { d.x } else if view == 1 || view == 6 { d.y } else { d.z };
                label(value).parse().unwrap()
            }).collect()
        })
    }

    #[test]
    fn a_timber_is_measured_from_zero_and_from_its_reference_edge() {
        let (mut model, part) = timber();
        model.objects.get_mut(&part).unwrap().reference_faces = benchup_core::ReferenceFaces {
            primary: Some(DVec3::Z), secondary: Some(DVec3::NEG_Y), zero_end: Some(DVec3::NEG_X),
        };
        let mut sheet = part_sheet(&model, part, None);
        assert!(sheet.timber, "ten times longer than wide");
        let (shelf, id) = super::super::tests::drawing_board(DVec3::new(0.8, 0.3, 0.02));
        assert!(!part_sheet(&shelf, id, None).timber);
        let (source, first) = page(&model, &sheet);
        apply(&mut sheet, &first);
        assert_eq!(numbers(&source, &sheet, 1), [vec![0, 500, 1500, 1600, 2900, 3000], vec![60]]);
        let side = [vec![0, 1500, 1600, 2900, 3000], vec![50, 150, 30]];
        assert_eq!(numbers(&source, &sheet, 2), side);
        assert_eq!(numbers(&source, &sheet, 6), [vec![0, 2900, 3000], vec![]]);
        let [along, mut across] = numbers(&source, &sheet, 13);
        across.sort_unstable();
        assert_eq!((along, across), (side[0].clone(), vec![30, 50, 150]));

        // They print without a complaint, bare and in whole millimetres.
        let (_, printed) = page(&model, &sheet);
        assert_eq!(printed.issue, None);
        let stamps: Vec<_> = printed.layers.iter().filter_map(|l| l.view.as_ref()).flat_map(|v| &v.labels).collect();
        assert_eq!(stamps.len(), sheet.annotations.len());
        for layer in &printed.layers {
            let Some(view) = &layer.view else { continue };
            // No number is struck through by the notch it belongs to.
            let notch = view.projection.edges.values().filter(|e| (e.length - 0.1).abs() < 1e-9).map(|e| view.ends(*e));
            for [a, b] in notch.filter(|[a, b]| (a.y - b.y).abs() < 0.1) {
                assert!(view.labels.iter().all(|l| !l.bounds.shrink(1.).intersects(Rect::from_two_pos(a, b))));
            }
        }
        for (i, a) in stamps.iter().enumerate() {
            for b in &stamps[..i] {
                assert!(!a.bounds.shrink(0.5).intersects(b.bounds.shrink(0.5)), "{:?} {:?}", a.bounds, b.bounds);
            }
        }

        // Again: no doubles. One deleted by hand comes back, one placed by hand stays.
        let count = sheet.annotations.len();
        sheet.annotations.remove(2);
        let mut own = sheet.annotations[0].clone();
        own.running = false;
        sheet.annotations.push(own.clone());
        let again = page(&model, &sheet).1;
        apply(&mut sheet, &again);
        assert_eq!(sheet.annotations.len(), count + 1);
        assert!(sheet.annotations.contains(&own));

        // Measured from the other end and the other edge.
        let faces = &mut model.objects.get_mut(&part).unwrap().reference_faces;
        (faces.zero_end, faces.secondary) = (Some(DVec3::X), Some(DVec3::Y));
        let (source, page) = page(&model, &sheet);
        apply(&mut sheet, &page);
        assert_eq!(numbers(&source, &sheet, 1), [vec![0, 100, 1400, 1500, 2500, 3000], vec![90]]);
    }

    #[test]
    fn the_sides_of_a_timber_unfold_with_zero_at_the_left() {
        let (model, part) = timber();
        let sheet = part_sheet(&model, part, None);
        let (source, page) = page(&model, &sheet);
        let views: Vec<_> = page.layers.iter().filter(|l| l.view.is_some() && l.rect.width() > page.size.x * 0.9).collect();
        assert_eq!(views.len(), 4);
        let mut lower_edge = None;
        for layer in views {
            let camera = &layer.view.as_ref().unwrap().projection.camera;
            assert!(camera.right().distance(DVec3::X) < 1e-9);
            let facing = camera.right().cross(camera.up());
            // The next side is the one below this view's lower edge.
            if let Some(expected) = lower_edge.replace(-camera.up()) {
                assert!(facing.distance(expected) < 1e-9);
            }
        }
        assert!(!page.blocks.iter().any(|b| matches!(b.content, DrawingContent::Parts)));
        assert_eq!(source.details.timber_header().unwrap().split("   ").next(), Some("3000 × 200 × 150 mm"));
    }
}
