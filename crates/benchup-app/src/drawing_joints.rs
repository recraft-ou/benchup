//! Joint sheets: what the pieces of a joint measure, placed beside them.
use super::*;
use page::PT_MM;
use benchup_core::joint_drawing::{JointDrawing, Measure, Neighbour};

/// Scales for a joint, as the N of 1:N. Inch rules read 1 1/2, 1 or 3/4 inch to the foot.
const METRIC: [u16; 11] = [1, 2, 5, 10, 15, 20, 25, 30, 40, 50, 100];
const IMPERIAL: [u16; 10] = [1, 2, 4, 8, 12, 16, 24, 32, 48, 96];

#[derive(Default)]
pub(in crate::app) struct Joints {
    pub(super) measures: Vec<Measure>,
    /// The parts that can be on the sheet, with their names.
    pub(super) neighbours: Vec<(Neighbour, String)>,
    /// Thickness and width of the drawn timbers; their lengths are shortened.
    pub(super) sections: BTreeMap<u64, [f64; 2]>,
    /// Names of parts without a straight way out.
    pub(super) locked: Vec<String>,
}

impl Joints {
    /// The joint drawing of a sheet and what belongs beside it.
    pub(super) fn new(model: &Model, sheet: &DrawingSheet) -> Result<Option<(Model, Self)>, String> {
        let (Some(joint), Some(id)) = (&sheet.joint, sheet.object) else { return Ok(None) };
        let JointDrawing { model: drawn, parts, measures } = model.joint_drawing(id, joint)?;
        let name = |id: &u64| model.objects[id].name.clone();
        let joints = Self {
            measures,
            neighbours: model.joint_neighbours(id, joint).into_iter().map(|n| { let name = name(&n.id); (n, name) }).collect(),
            sections: parts.iter().map(|(id, part)| (*id, part.section)).collect(),
            locked: parts.iter().filter(|(_, part)| !part.free).map(|(id, _)| name(id)).collect(),
        };
        Ok(Some((drawn, joints)))
    }
}

/// A new sheet of the joints of one timber.
pub(super) fn sheet(id: u64, name: &str) -> DrawingSheet {
    DrawingSheet {
        joint: Some(Default::default()),
        object: Some(id),
        title: [name.trim(), tr!("drawings.joints")].join(" · "),
        ..exploded_sheet()
    }
}

/// How much shorter an edge along X, Y or Z is drawn in this view. An
/// isometric drawing is to scale along those edges.
fn foreshortening(camera: &Camera) -> f64 {
    let (right, up) = (camera.right(), camera.up());
    [DVec3::X, DVec3::Y, DVec3::Z].map(|axis| axis.dot(right).hypot(axis.dot(up))).into_iter().fold(0., f64::max)
}

/// The scale of a joint view and its points per metre: the chosen scale, or
/// the largest usual one that fits.
pub(super) fn view_scale(chosen: Option<u16>, units: benchup_core::UnitSettings, camera: &Camera, fit: f32) -> (Option<u16>, f32) {
    let shown = foreshortening(camera) as f32;
    let factor = |n: u16| PT_MM * 1000. / f32::from(n) / shown;
    let usual = if matches!(units.length, benchup_core::LengthUnit::Inches | benchup_core::LengthUnit::Feet) {
        &IMPERIAL[..]
    } else {
        &METRIC[..]
    };
    let scale = chosen.filter(|&n| n > 0).or_else(|| usual.iter().copied().find(|&n| factor(n) <= fit));
    (scale, scale.map_or(fit, factor))
}

/// The outline around points on paper.
fn hull(mut points: Vec<Pos2>) -> Vec<Pos2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let mut out: Vec<Pos2> = Vec::new();
    for pass in 0..2 {
        let start = out.len();
        for &p in &points {
            while out.len() >= start + 2 {
                let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
                if (b.x - a.x) * (p.y - b.y) - (b.y - a.y) * (p.x - b.x) > 0. {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        if pass == 0 {
            points.reverse();
        }
    }
    out
}

fn inside(hull: &[Pos2], p: Pos2) -> bool {
    hull.len() > 2 && (0..hull.len()).all(|i| {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) >= 0.
    })
}

/// Draws the measurements beside the joints, clear of each other and of the
/// wood where there is room.
pub(super) fn paint(source: &page::Source, joints: &Joints, project: impl Fn(DVec3) -> Option<Pos2>, rect: Rect, units: benchup_core::UnitSettings, ink: &mut layout::Ink) {
    let model = &source.doc.model;
    let shapes: BTreeMap<u64, Vec<Pos2>> = model.objects.iter().map(|(&id, object)| {
        let vertices: BTreeSet<u64> = object.entities.iter().filter_map(|e| model.edges.get(e)).flat_map(|e| [e.a, e.b]).collect();
        (id, hull(vertices.iter().filter_map(|v| project(model.vertices[v].position)).collect()))
    }).collect();
    let mut taken: Vec<Rect> = Vec::new();
    let mut lines: Vec<[Pos2; 2]> = Vec::new();
    for measure in &joints.measures {
        let text = units.format_length(measure.length());
        let size = egui::vec2(crate::pdf_header::paper_width(&text, 9.) as f32 + 5., 12.);
        let edges: Vec<[Pos2; 2]> = measure.edges.iter()
            .filter_map(|[a, b]| Some([project(*a)?, project(*b)?])).collect();
        // Seen from its end, a length is a dot.
        if edges.is_empty() || edges[0][0].distance(edges[0][1]) < 2.5 {
            continue;
        }
        let middle = (edges.iter().map(|[a, b]| (a.to_vec2() + b.to_vec2()) * 0.5).fold(Vec2::ZERO, |sum, v| sum + v) / edges.len() as f32).to_pos2();
        // Extension lines follow the timbers' own directions, as in any isometric drawing.
        let [from, to] = measure.edges[0];
        let along = (to - from).normalize_or_zero();
        let axes: Vec<Vec2> = [DVec3::X, DVec3::Y, DVec3::Z].into_iter()
            .filter(|axis| axis.dot(along).abs() < 0.5)
            .filter_map(|axis| Some(project(from + axis)? - project(from)?))
            .filter(|v| v.length() > 1.)
            .map(Vec2::normalized)
            .collect();
        let mut best: Option<(f32, [Pos2; 2], Vec2, Rect)> = None;
        for &[a, b] in &edges {
            let dir = (b - a).normalized();
            let mid = a.lerp(b, 0.5);
            let outward = mid - middle;
            for n in axes.iter().flat_map(|axis| [*axis, -*axis]) {
                // Along the edge on paper there is no room between the lines.
                if outward.dot(n) < -0.5 || (dir.x * n.y - dir.y * n.x).abs() < 0.3 {
                    continue;
                }
                for distance in [11_f32, 20., 30., 42., 56., 72.] {
                    let [p, q] = [a + n * distance, b + n * distance];
                    let drawn = [[a + n * 2., p + n * 3.], [b + n * 2., q + n * 3.], [p, q]];
                    let on_wood = drawn.iter()
                        .flat_map(|[a, b]| (1..=6).map(move |i| a.lerp(*b, i as f32 / 6.)))
                        .filter(|&p| shapes.values().any(|shape| inside(shape, p)))
                        .count();
                    let struck = taken.iter().filter(|r| drawn.iter().any(|l| crosses(*l, **r))).count();
                    // The number stands beyond the line, or past one of its ends.
                    let past = |end: Pos2, dir: Vec2| end + dir * (5. + size.x * 0.5 * dir.x.abs() + size.y * 0.5 * dir.y.abs());
                    let beyond = p.lerp(q, 0.5) + n * (4. + size.x * 0.5 * n.x.abs() + size.y * 0.5 * n.y.abs());
                    for (extra, center) in [(0., beyond), (3., past(q, dir)), (3., past(p, -dir))] {
                        let bounds = Rect::from_center_size(center, size);
                        if !rect.contains_rect(bounds) {
                            continue;
                        }
                        let corners = [bounds.left_top(), bounds.right_top(), bounds.left_bottom(), bounds.right_bottom(), center];
                        let covers = corners.iter().filter(|&&p| shapes.values().any(|shape| inside(shape, p))).count();
                        let covered = taken.iter().filter(|r| r.intersects(bounds)).count();
                        let crossed = lines.iter().chain(&drawn).filter(|l| crosses(**l, bounds)).count();
                        let cost = distance + extra + (on_wood * 16 + covers * 30 + covered * 400 + struck * 150 + crossed * 60) as f32;
                        if best.as_ref().is_none_or(|b| cost < b.0) {
                            best = Some((cost, [a, b], n * distance, bounds));
                        }
                    }
                }
            }
        }
        let Some((_, [a, b], offset, bounds)) = best else { continue };
        let along = (b - a).normalized();
        let tick = (along + offset.normalized()) * 2.;
        for p in [a, b] {
            ink.line(p + offset.normalized() * 2., p + offset + offset.normalized() * 3., 0.5);
            ink.line(p + offset - tick, p + offset + tick, 0.8);
        }
        ink.line(a + offset, b + offset, 0.65);
        ink.label(bounds.center(), text, 9., true);
        taken.push(bounds);
        lines.extend([[a, a + offset], [b, b + offset], [a + offset, b + offset]]);
    }
}

fn crosses([a, b]: [Pos2; 2], rect: Rect) -> bool {
    let steps = (a.distance(b) / 4.).ceil().max(1.);
    (0..=steps as u32).any(|i| rect.contains(a.lerp(b, i as f32 / steps)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// A post standing with its tenon in a beam, both too long to draw whole.
    fn post_and_beam() -> (Model, u64, u64) {
        let mut model = Model::default();
        let mut env = benchup_tools::ToolEnv::default();
        let mut call = |tool: &str, arguments: Value| {
            let out = benchup_tools::execute(&mut model, &benchup_tools::Call::new("", tool, arguments), &mut env);
            assert!(out.ok, "{tool}: {}", out.result);
            out.created.first().copied()
        };
        let post = call("create_board", json!({"name": "Post", "origin_mm": [1000, 0, 200], "size_mm": [200, 200, 2460]})).unwrap();
        let beam = call("create_board", json!({"name": "Beam", "origin_mm": [0, 0, 2600], "size_mm": [5000, 200, 250]})).unwrap();
        let _ = call("add_joint", json!({"a": post, "b": beam, "kind": "mortise_tenon"}));
        (model, post, beam)
    }

    fn page_of(model: &Model, sheet: DrawingSheet) -> (page::Source, page::Page) {
        let set = DrawingSet { sheets: vec![sheet], ..Default::default() };
        let scene = Scene::new("Test".into(), Default::default(), model.clone());
        let settings = settings(&set.sheets[0], &Preferences::default());
        let mut source = None;
        page::Source::update(&mut source, &scene, &set, 0, Default::default(), 0, false).unwrap();
        let page = page::Page::build(source.as_mut().unwrap(), &scene, &set, 0, &settings, false);
        (source.unwrap(), page)
    }

    #[test]
    fn a_joint_sheet_gives_sections_and_joints_but_no_shortened_length() {
        let (model, post, beam) = post_and_beam();
        let before = model.clone();
        let (source, page) = page_of(&model, sheet(post, "Post"));
        assert_eq!(model, before);
        let joints = source.details.joints.as_ref().unwrap();
        assert_eq!(joints.sections.keys().copied().collect::<Vec<_>>(), [post, beam]);
        assert!(!joints.measures.is_empty(), "the tenon is measured");
        assert!(joints.measures.iter().all(|m| m.length() < 0.26), "no length of a whole timber");
        for part in &source.parts {
            assert_eq!(part.dimensions.matches('×').count(), 1, "{}", part.dimensions);
        }
        assert!(page.issue.is_none(), "{:?}", page.issue);
    }

    #[test]
    fn a_joint_view_has_a_usual_scale_along_its_edges() {
        let mut camera = Camera::default();
        camera.set_standard_view(benchup_core::StandardView::Iso);
        let units = benchup_core::UnitSettings::default();
        let (scale, factor) = view_scale(None, units, &camera, 400.);
        assert_eq!(scale, Some(10));
        // One metre along an edge is 100 mm on paper.
        let drawn = factor * foreshortening(&camera) as f32;
        assert!((drawn - 100. * PT_MM).abs() < 0.1, "{drawn}");
        assert_eq!(view_scale(Some(5), units, &camera, 400.).0, Some(5));
    }
}
