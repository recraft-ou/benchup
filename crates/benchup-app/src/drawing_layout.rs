//! Paper-space layout and model references shared by drawing captures and editing.
#[path = "drawing_rims.rs"]
mod rims;
use super::*;
use benchup_core::document::{DrawingAnchor, DrawingAnnotation, DrawingSection, DrawingTool};
pub(super) use rims::finished_rims;
use std::fmt::Write;

pub(in crate::app) const SECTION: usize = 8;
const RIM_WIDTH: f32 = 1.5;

pub(super) struct PartFrame {
    axes: [DVec3; 3],
    origin: DVec3,
    pub(super) size: DVec3,
    /// Whether the primary face is chosen; it then looks to Z+.
    pub(super) primary: bool,
    /// Which way the chosen secondary face looks on the sheet.
    pub(super) secondary: Option<DVec3>,
}

impl PartFrame {
    pub(super) fn new(model: &Model, part: u64) -> Option<Self> {
        let frame = model.joinery_frame(part).ok()?;
        let (lo, hi) = frame.bounds(model, part)?;
        let span = hi - lo;
        let mut order = [0, 1, 2];
        order.sort_by(|&a, &b| span[b].total_cmp(&span[a]));
        let [x, y, z] = order.map(|i| frame.world(DVec3::AXES[i]));
        let sign = x.cross(y).dot(z).signum();
        let mut origin = lo;
        if sign < 0. {
            origin[order[2]] = hi[order[2]];
        }
        let sheet = Self {
            axes: [x, y, z * sign],
            origin: frame.world(origin),
            size: DVec3::from_array(order.map(|i| span[i])),
            primary: false,
            secondary: None,
        };
        Some(sheet.on_reference_faces(&model.objects[&part]).unwrap_or(sheet))
    }

    /// The same sheet turned to the faces chosen on the part: the zero end at
    /// X = 0 and the primary face up. The rest keeps the usual order.
    fn on_reference_faces(&self, object: &benchup_core::Object) -> Option<Self> {
        let faces = object.reference_faces;
        // The nearest of the six sheet directions, as a signed axis.
        let side = |side: Option<DVec3>| {
            let v = self.vector(benchup_tools::finish_sides::to_world(object, side?)?);
            let i = v.abs().max_position();
            Some((i, DVec3::AXES[i] * v[i].signum()))
        };
        let (primary, secondary, zero) = (side(faces.primary), side(faces.secondary), side(faces.zero_end));
        if primary.or(secondary).or(zero).is_none() {
            return None;
        }
        let taken = [primary, secondary].map(|side| side.map(|side| side.0));
        let free = |used: &[Option<usize>]| (0..3).find(|&i| !used.contains(&Some(i)));
        let x = match zero {
            Some((_, end)) => -end,
            None => DVec3::AXES[free(&taken)?],
        };
        let length = x.abs().max_position();
        let secondary = secondary.filter(|side| side.0 != length);
        let z = match (primary.filter(|side| side.0 != length), secondary) {
            (Some((_, up)), _) => up,
            (None, Some((_, front))) => x.cross(-front),
            (None, None) => DVec3::AXES[(0..3).rev().find(|&i| i != length)?],
        };
        let axes = [x, z.cross(x), z];
        let size = DVec3::from_array(axes.map(|axis| axis.abs().dot(self.size)));
        // The corner where all three directions start.
        let corner = axes.iter().fold(DVec3::ZERO, |corner, axis| corner + (-*axis).max(DVec3::ZERO) * self.size);
        let world = |v: DVec3| self.axes[0] * v.x + self.axes[1] * v.y + self.axes[2] * v.z;
        Some(Self {
            axes: axes.map(world),
            origin: self.origin + world(corner),
            size,
            primary: primary.is_some_and(|side| side.0 != length),
            secondary: secondary.map(|(_, side)| DVec3::from_array(axes.map(|axis| axis.dot(side)))),
        })
    }

    pub(super) fn vector(&self, p: DVec3) -> DVec3 {
        DVec3::from_array(self.axes.map(|axis| p.dot(axis)))
    }

    pub(super) fn point(&self, p: DVec3) -> DVec3 {
        self.vector(p - self.origin)
    }

    // A terminal capture is isolated from the editable document and its undo history.
    pub(super) fn apply(&self, model: &mut Model) -> bool {
        let dimensions = model.dimensions.len();
        model.dimensions.retain(|_, dimension| {
            dimension.axis.is_none_or(|axis| self.axis(axis).is_some())
                && dimension.plane.is_none_or(|axis| self.axis(axis).is_some())
        });
        let omitted = dimensions != model.dimensions.len();
        for vertex in model.vertices.values_mut() {
            vertex.position = self.point(vertex.position);
        }
        for dimension in model.dimensions.values_mut() {
            for anchor in dimension.anchors_mut() {
                anchor.point = self.point(anchor.point);
            }
            dimension.offset = self.vector(dimension.offset);
            dimension.axis = dimension.axis.and_then(|axis| self.axis(axis));
            dimension.plane = dimension.plane.and_then(|axis| self.axis(axis));
        }
        for text in model.texts.values_mut() {
            text.anchor.point = self.point(text.anchor.point);
            text.offset = self.vector(text.offset);
        }
        for object in model.objects.values_mut() {
            if let Some(transform) = &mut object.transform {
                transform.translation = self.point(transform.translation);
                transform.basis = glam::DMat3::from_cols(
                    self.vector(transform.basis.x_axis),
                    self.vector(transform.basis.y_axis),
                    self.vector(transform.basis.z_axis),
                );
            }
        }
        let appearance = &mut model.routing_appearance;
        for normal in appearance.normals.values_mut() {
            *normal = self.vector(*normal);
        }
        for control in appearance
            .edge_controls
            .values_mut()
            .chain(appearance.stock_edge_controls.values_mut())
        {
            control.points = control.points.map(|point| self.point(point));
        }
        // Reference images are design aids and have their own world transforms.
        model.reference_images.clear();
        omitted
    }

    fn axis(&self, axis: benchup_core::Axis) -> Option<benchup_core::Axis> {
        let direction = self.vector(axis.vector()).abs();
        let index = direction.max_position();
        (direction[index] > 1. - 1e-8).then(|| {
            [
                benchup_core::Axis::X,
                benchup_core::Axis::Y,
                benchup_core::Axis::Z,
            ][index]
        })
    }
}

pub(in crate::app) fn cut_plane(
    section: DrawingSection,
    (lo, hi): (DVec3, DVec3),
) -> Option<(usize, f64)> {
    let axis = section.axis.vector().max_position();
    (section.position.is_finite() && hi[axis] - lo[axis] > 1e-7).then(|| {
        (
            axis,
            lo[axis] + (hi[axis] - lo[axis]) * section.position.clamp(0.01, 0.99),
        )
    })
}

pub(in crate::app) fn cut_edge(a: DVec3, b: DVec3, (axis, offset): (usize, f64)) -> Option<DVec3> {
    let t = (offset - a[axis]) / (b[axis] - a[axis]);
    (0. ..=1.).contains(&t).then(|| a.lerp(b, t))
}

pub(in crate::app) fn section_outline(model: &Model, plane: (usize, f64)) -> Vec<[DVec3; 2]> {
    let (axis, offset) = plane;
    let mut entities = renderer::EntityCache::default();
    entities.update(model);
    model
        .faces
        .values()
        .filter(|face| !entities.get(face.id).hidden)
        .flat_map(|face| model.face_triangles(face))
        .filter_map(|[a, b, c]| {
            // Use one half-open side so a plane on a shared triangulation edge
            // cannot add the same segment twice from adjacent triangles.
            let mut points = [(a, b), (b, c), (c, a)]
                .into_iter()
                .filter(|(a, b)| (a[axis] > offset) != (b[axis] > offset))
                .filter_map(|(a, b)| cut_edge(a, b, plane));
            let (a, b) = (points.next()?, points.next()?);
            (a.distance_squared(b) > 1e-16).then_some([a, b])
        })
        .collect()
}

pub(in crate::app) fn view_rect(
    sheet: &DrawingSheet,
    view: usize,
    area: [u32; 2],
    fallback: ([u32; 2], [u32; 2]),
) -> ([u32; 2], [u32; 2]) {
    let Some([x, y, w, h]) = sheet
        .view_layout
        .get(&(view as u8))
        .and_then(|v| v.frame)
        .filter(|frame| frame.iter().all(|n| n.is_finite()))
    else {
        return fallback;
    };
    let [width, height] = area;
    let x = x.clamp(0., 0.75);
    let y = y.clamp(0., 0.75);
    let w = w.clamp(0.25, 1. - x);
    let h = h.clamp(0.25, 1. - y);
    (
        [
            (x * width as f32).round() as u32,
            (y * height as f32).round() as u32,
        ],
        [
            (w * width as f32).floor() as u32,
            (h * height as f32).floor() as u32,
        ],
    )
}

pub(in crate::app) fn view_scale(sheet: &DrawingSheet, view: usize) -> Option<u16> {
    if view == 7 {
        // Isometric views are illustrative when printed.
        return None;
    }
    match sheet.view_layout.get(&(view as u8)).and_then(|v| v.scale) {
        Some(0) => None,
        Some(n) => Some(n),
        None => sheet.scale,
    }
}

pub(in crate::app) type Bores = BTreeMap<u64, Bore>;

pub(in crate::app) struct Bore {
    pub(super) center: DVec3,
    pub(super) normal: DVec3,
    pub(super) settings: benchup_core::drill::DrillSettings,
    rim: Vec<(u64, DVec3)>,
}

// Joinery retriangulates the board and can destroy the drill wall strip.
// Keep the original drill and rim IDs, transforming them into the same
// coordinate system as the finished sheet, including isolated parts.
pub(super) fn bores(stock: &Model, object: Option<u64>, frame: Option<&PartFrame>) -> Bores {
    let members = object.map(|id| stock.expand_entities(&BTreeSet::from([id])));
    let point = |p| frame.map_or(p, |f| f.point(p));
    stock
        .drills()
        .into_iter()
        .filter_map(|(id, bore)| {
            if stock.is_hidden(bore.entry)
                || members.as_ref().is_some_and(|m| !m.contains(&bore.entry))
            {
                return None;
            }
            let plane = benchup_core::faces::plane(stock, &stock.faces.get(&bore.entry)?.vertices)?;
            Some((
                id,
                Bore {
                    center: point(bore.center),
                    normal: frame.map_or(plane.normal, |f| f.vector(plane.normal)),
                    settings: bore.settings,
                    rim: bore
                        .top
                        .into_iter()
                        .map(|v| (v, point(stock.vertices[&v].position)))
                        .collect(),
                },
            ))
        })
        .collect()
}

pub(super) fn anchor_point(
    model: &Model,
    bores: &Bores,
    cut: Option<(usize, f64)>,
    anchor: DrawingAnchor,
) -> Option<DVec3> {
    let vertex = |id| model.vertices.get(&id).map(|vertex| vertex.position);
    match anchor {
        DrawingAnchor::AngleEdge(..) | DrawingAnchor::DistanceEdge(_) => None,
        DrawingAnchor::Vertex(id) => vertex(id),
        DrawingAnchor::Midpoint(id) => {
            let edge = model.edges.get(&id)?;
            Some((vertex(edge.a)? + vertex(edge.b)?) * 0.5)
        }
        DrawingAnchor::SpanMidpoint(a, b) => Some((vertex(a)? + vertex(b)?) * 0.5),
        DrawingAnchor::SectionEdge(id) => {
            let edge = model.edges.get(&id)?;
            cut_edge(vertex(edge.a)?, vertex(edge.b)?, cut?)
        }
        DrawingAnchor::BoreCenter(id) => Some(bores.get(&id)?.center),
        DrawingAnchor::BoreRim(id, vertex_id) => bores
            .get(&id)?
            .rim
            .iter()
            .find_map(|&(v, point)| (v == vertex_id).then_some(point)),
    }
}

// Keep the ordered, projected drill boundary. A hole is picked as a
// feature, even between tessellation vertices or inside its opening.
struct Rim {
    id: u64,
    bounds: Rect,
    points: Vec<Pos2>,
    vertices: Vec<u64>,
}

fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_sq().max(f32::EPSILON)).clamp(0., 1.);
    p.distance(a + d * t)
}

fn segments(points: &[Pos2]) -> impl Iterator<Item = (Pos2, Pos2)> + '_ {
    points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
}

impl Rim {
    fn highlight(&self, painter: &egui::Painter, screen: impl Fn(Pos2) -> Pos2, zoom: f32) {
        painter.add(egui::Shape::closed_line(
            self.points.iter().copied().map(screen).collect(),
            Stroke::new((RIM_WIDTH * zoom).max(2.), ANNOTATION_INK),
        ));
    }

    fn hit(&self, p: Pos2, tolerance: f32) -> Option<(f32, DrawingAnchor, Pos2)> {
        if !self.bounds.expand(tolerance).contains(p) {
            return None;
        }
        let mut inside = false;
        let mut distance = f32::INFINITY;
        for (a, b) in segments(&self.points) {
            distance = distance.min(segment_distance(p, a, b));
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
                inside = !inside;
            }
        }
        if !inside && distance > tolerance {
            return None;
        }
        let (i, &point) = self
            .points
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.distance_sq(p).total_cmp(&b.distance_sq(p)))?;
        Some((
            distance,
            DrawingAnchor::BoreRim(self.id, self.vertices[i]),
            point,
        ))
    }
}

// Follow the ray toward the label so dragging the leader to the opposite
// side never draws it across the hole. This works for oblique views too.
fn rim_intersection(points: &[Pos2], center: Pos2, label: Pos2) -> Option<Pos2> {
    let ray = label - center;
    segments(points).find_map(|(a, b)| {
        let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
        let edge = b - a;
        let det = cross(ray, edge);
        if det.abs() < 1e-6 {
            return None;
        }
        let t = cross(a - center, edge) / det;
        let u = cross(a - center, ray) / det;
        (t > 0. && (-0.00001..=1.00001).contains(&u)).then(|| center + ray * t)
    })
}

pub(super) struct ViewPick {
    view: u32,
    frame: Rect,
    camera: Camera,
    cut: Option<(usize, f64)>,
    points: Vec<(DrawingAnchor, Pos2)>,
    rims: BTreeMap<u64, Rim>,
}

impl page::Page {
    pub(super) fn supports(&self, tool: DrawingTool) -> bool {
        self.available
            .get_or_init(|| {
                use DrawingTool::*;
                let mut enabled = vec![Select];
                // A pair must belong to a single view. Only combine the results
                // after checking both references inside that view.
                for (block, layer) in self.blocks.iter().zip(&self.layers) {
                    let Some(view) = &layer.view else { continue };
                    let mut allow = |tool| {
                        if !enabled.contains(&tool) {
                            enabled.push(tool)
                        }
                    };
                    if !view.parts.is_empty() {
                        allow(PartIndicator);
                    }
                    let bounds =
                        Rect::from_center_size(Pos2::ZERO, layer.rect.size() / view.factor);
                    let edges = view.projection.selectable_edges(bounds).collect::<Vec<_>>();
                    if !edges.is_empty() {
                        allow(Edge);
                    }
                    if angle::can_measure(view, layer.rect, &edges) {
                        allow(Angle);
                    }
                    let Some(pick) = self.picks.iter().find(|p| p.view == block.id) else {
                        continue;
                    };
                    if !pick.points.is_empty() {
                        allow(Leader);
                        allow(Center);
                        let mut range = Rect::NOTHING;
                        for &(_, point) in &pick.points {
                            range.extend_with(point);
                        }
                        if range.width() > 0.0001 {
                            allow(Horizontal);
                            allow(Baseline);
                        }
                        if range.height() > 0.0001 {
                            allow(Vertical);
                            allow(BaselineVertical);
                        }
                        if range.size().length() > 0.0001 {
                            allow(Aligned);
                        }
                    }
                    if !pick.rims.is_empty() {
                        allow(Radius);
                        allow(Diameter);
                        allow(Edge);
                    }
                    if pick.has_distance(view, &edges) {
                        allow(Distance);
                    }
                }
                enabled
            })
            .contains(&tool)
    }
}

impl ViewPick {
    fn has_distance(&self, view: &page::PlacedView, edges: &[projection::Edge]) -> bool {
        if let Some(first) = self.rims.values().next() {
            let center = first.bounds.center();
            if self
                .rims
                .values()
                .any(|r| r.bounds.center().distance(center) > view.factor * 1e-7)
                || edges.iter().any(|&e| {
                    let [a, b] = view.ends(e);
                    let d = (b - a).normalized();
                    (center - a).dot(egui::vec2(-d.y, d.x)).abs() > view.factor * 1e-7
                })
            {
                return true;
            }
        }
        // Adjacent directions in a half-turn are parallel candidates.
        let mut lines = edges
            .iter()
            .map(|edge| {
                let [a, b] = edge.ends;
                (
                    (b - a).angle().rem_euclid(std::f32::consts::PI),
                    a,
                    (b - a).normalized(),
                )
            })
            .collect::<Vec<_>>();
        lines.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        lines
            .iter()
            .zip(lines.iter().cycle().skip(1))
            .any(|(&(_, a, d), &(_, b, e))| {
                let normal = egui::vec2(-d.y, d.x);
                normal.dot(e).abs() <= 1e-5 && normal.dot(b - a).abs() > 1e-7
            })
    }

    pub(super) fn new(
        source: &page::Source,
        runs: &projection::EdgeRuns,
        placed: &page::PlacedView,
        camera: Camera,
        frame: Rect,
        view: u32,
    ) -> Self {
        let model = &source.doc.model;
        let mut points = Vec::new();
        let mut add = |anchor, point| {
            if frame.contains(point) {
                points.push((anchor, point));
            }
        };
        placed.projection.anchors(model, runs, |anchor, p| {
            add(anchor, placed.origin + p * placed.factor);
        });
        let plane = placed.projection.cut;
        let transform = camera.view(dv(frame.size()));
        let project = |p: DVec3| {
            if plane.is_some_and(|(axis, d)| p[axis] > d + 1e-8) {
                return None;
            }
            let point = frame.min + pv(transform.project(p)?);
            frame.contains(point).then_some(point)
        };
        if let Some(cut) = plane {
            for edge in renderer::stroke_edges(model).filter(|e| !source.entities.get(e.id).hidden)
            {
                let (a, b) = model.points(edge);
                if let Some(point) = cut_edge(a, b, cut).and_then(project) {
                    add(DrawingAnchor::SectionEdge(edge.id), point);
                }
            }
        }
        // Narrow each pointer query to a strip of the retained view. Only
        // offer a drill where its rim actually appears in this projection.
        let sort = |points: &mut Vec<(DrawingAnchor, Pos2)>| {
            points.sort_unstable_by(|a, b| a.1.x.total_cmp(&b.1.x));
            points.dedup();
        };
        sort(&mut points);
        let visible = points.len();
        let mut rims = BTreeMap::new();
        let sight = camera.right().cross(camera.up());
        for (&id, bore) in &source.details.bores {
            // A rim viewed edge-on collapses to a line and must not steal
            // the board edge from the straight-edge dimension tools.
            if bore.normal.dot(sight).abs() < 1e-7 {
                continue;
            }
            let start = points.len();
            for &(v, p) in &bore.rim {
                let Some(point) = project(p) else { continue };
                let tolerance = 0.001;
                let left = points[..visible].partition_point(|(_, q)| q.x < point.x - tolerance);
                if points[left..visible]
                    .iter()
                    .take_while(|(_, q)| q.x <= point.x + tolerance)
                    .any(|(_, q)| q.distance(point) <= tolerance)
                {
                    points.push((DrawingAnchor::BoreRim(id, v), point));
                }
            }
            if points.len() > start
                && let Some(center) = project(bore.center)
            {
                points.push((DrawingAnchor::BoreCenter(id), center));
                if let Some(ring) = bore
                    .rim
                    .iter()
                    .map(|&(_, p)| project(p))
                    .collect::<Option<Vec<_>>>()
                {
                    rims.insert(
                        id,
                        Rim {
                            id,
                            bounds: Rect::from_points(&ring),
                            points: ring,
                            vertices: bore.rim.iter().map(|&(v, _)| v).collect(),
                        },
                    );
                }
            }
        }
        if points.len() > visible {
            sort(&mut points);
        }
        Self {
            view,
            frame,
            camera,
            cut: plane,
            points,
            rims,
        }
    }

    pub(super) fn has_rim(&self, view: u32, p: Pos2, radius: f32) -> bool {
        self.view == view && self.rim_at(p, radius).is_some()
    }

    fn rim_at(&self, p: Pos2, radius: f32) -> Option<(u64, DrawingAnchor, Pos2)> {
        self.rims
            .values()
            .filter_map(|r| r.hit(p, radius).map(|(d, a, q)| (d, r.id, a, q)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id, a, q)| (id, a, q))
    }

    fn nearest(
        &self,
        pointer: Pos2,
        radius: f32,
        tool: DrawingTool,
        picked: &[DrawingAnchor],
        previous: &[Pos2],
    ) -> Option<(DrawingAnchor, Pos2)> {
        if matches!(
            tool,
            DrawingTool::Diameter | DrawingTool::Radius | DrawingTool::Center
        ) && let Some((id, anchor, p)) = self.rim_at(pointer, radius)
        {
            if tool == DrawingTool::Center {
                return Some((
                    DrawingAnchor::BoreCenter(id),
                    self.rims[&id].bounds.center(),
                ));
            }
            return Some((anchor, p));
        }
        if matches!(tool, DrawingTool::Diameter | DrawingTool::Radius) {
            return None;
        }
        let start = self
            .points
            .partition_point(|(_, p)| p.x < pointer.x - radius);
        let end = self
            .points
            .partition_point(|(_, p)| p.x <= pointer.x + radius);
        let (anchor, point) = self.points[start..end]
            .iter()
            .copied()
            .filter(|(anchor, p)| {
                if p.distance_sq(pointer) > radius * radius || picked.contains(anchor) {
                    return false;
                }
                if let Some(first) = previous.first() {
                    match tool {
                        DrawingTool::Horizontal | DrawingTool::Baseline => {
                            return (p.x - first.x).abs() > 0.0001;
                        }
                        DrawingTool::Vertical | DrawingTool::BaselineVertical => {
                            return (p.y - first.y).abs() > 0.0001;
                        }
                        _ => {}
                    }
                }
                !previous.iter().any(|a| p.distance_sq(*a) < 1e-8)
            })
            .min_by(|(a, p), (b, q)| {
                let priority = |anchor: &DrawingAnchor| {
                    tool == DrawingTool::Center
                        && matches!(
                            anchor,
                            DrawingAnchor::BoreCenter(_) | DrawingAnchor::BoreRim(..)
                        )
                };
                priority(b)
                    .cmp(&priority(a))
                    .then_with(|| p.distance_sq(pointer).total_cmp(&q.distance_sq(pointer)))
            })?;
        // A center mark on the rim belongs at the center of the hole.
        if tool == DrawingTool::Center
            && let DrawingAnchor::BoreRim(id, _) = anchor
        {
            return self
                .points
                .iter()
                .copied()
                .find(|(a, _)| *a == DrawingAnchor::BoreCenter(id));
        }
        Some((anchor, point))
    }
}

#[derive(Clone)]
enum Mark {
    Color(Color32),
    Clip(Rect),
    EndClip,
    Dashed([Pos2; 2], f32, bool),
    HiddenLeader([Pos2; 2], f32),
    Line([Pos2; 2], f32),
    Rim(Vec<Pos2>),
    Label(Pos2, String, f32, bool),
}

#[derive(Default)]
pub(crate) struct Ink {
    marks: Vec<Mark>,
    hidden_leaders: OnceLock<Arc<renderer::drawing_lines::Paths>>,
    table_rules: OnceLock<Arc<renderer::drawing_lines::Paths>>,
    targets: Vec<(std::ops::Range<usize>, page::LabelId)>,
}

impl Ink {
    /// Picking uses the same measured label as the printed annotation.
    fn last_label(&self) -> Option<Rect> {
        let Some(Mark::Label(p, text, size, centered)) = self.marks.last() else { return None };
        let width = crate::pdf_header::paper_width(text, f64::from(*size)) as f32;
        let center = if *centered { *p } else { *p + Vec2::X * (width * 0.5) };
        Some(Rect::from_center_size(center, egui::vec2(width, *size)))
    }

    pub(super) fn start_target(&self) -> usize {
        self.marks.len()
    }
    pub(super) fn end_target(&mut self, start: usize, target: page::LabelId) {
        self.targets.push((start..self.marks.len(), target));
    }

    /// When reconnecting a number, keep a single preview balloon without
    /// changing the printable page or creating an undo step on the first click.
    pub(super) fn without_target(&self, id: page::LabelId) -> Option<Self> {
        let (range, _) = self.targets.iter().find(|(_, target)| *target == id)?;
        let mut base = Ink::default();
        base.marks.extend_from_slice(&self.marks[..range.start]);
        base.marks.extend_from_slice(&self.marks[range.end..]);
        Some(base)
    }

    pub(super) fn annotations(
        &self,
    ) -> impl ExactSizeIterator<Item = (page::LabelId, Option<&str>)> {
        self.targets.iter().map(|(range, id)| {
            let value = self.marks[range.clone()]
                .iter()
                .rev()
                .find_map(|mark| match mark {
                    Mark::Label(_, text, ..) => Some(text.as_str()),
                    _ => None,
                });
            (*id, value)
        })
    }

    // Fixed center marks have strokes but no draggable label.
    pub(super) fn target_bounds(&self, id: page::LabelId) -> Option<Rect> {
        let (range, _) = self.targets.iter().find(|(_, target)| *target == id)?;
        let mut bounds = Rect::NOTHING;
        for mark in &self.marks[range.clone()] {
            if let Mark::Line([a, b], _) = mark {
                bounds.extend_with(*a);
                bounds.extend_with(*b);
            }
        }
        bounds.is_positive().then_some(bounds)
    }

    // Only queried on click. Reuse the printed geometry, including
    // non-draggable marks, without building another per-frame pick mesh.
    pub(super) fn target_at(&self, p: Pos2, tolerance: f32) -> Option<page::LabelId> {
        let mut nearest = None;
        let mut best = tolerance;
        for (range, target) in &self.targets {
            for mark in &self.marks[range.clone()] {
                let distance = match mark {
                    Mark::Line([a, b], _) | Mark::HiddenLeader([a, b], _) => {
                        segment_distance(p, *a, *b)
                    }
                    Mark::Rim(ring) => segments(ring)
                        .map(|(a, b)| segment_distance(p, a, b))
                        .fold(f32::INFINITY, f32::min),
                    _ => continue,
                };
                if distance <= best {
                    best = distance;
                    nearest = Some(*target);
                }
            }
        }
        nearest
    }

    pub(super) fn color(&mut self, color: Color32) {
        self.marks.push(Mark::Color(color));
    }

    pub(super) fn leader(&mut self, anchor: Pos2, end: Pos2, hidden: &[(f64, f64)]) {
        let mut cursor = anchor;
        for &(lo, hi) in hidden {
            let a = anchor.lerp(end, lo as f32);
            let b = anchor.lerp(end, hi as f32);
            if a == b {
                continue;
            }
            if cursor != a {
                self.line(cursor, a, 0.75);
            }
            // Fit whole gaps between two solid ends at the visibility breaks.
            let length = a.distance(b);
            let gaps = (length / 7. - 0.6).round().max(1.);
            let period = length / (gaps + 0.6);
            self.marks.push(Mark::HiddenLeader([a, b], period));
            cursor = b;
        }
        if cursor != end {
            self.line(cursor, end, 0.75);
        }
    }

    pub(in crate::app) fn line(&mut self, a: Pos2, b: Pos2, width: f32) {
        self.marks.push(Mark::Line([a, b], width));
    }

    pub(in crate::app) fn label(
        &mut self,
        p: Pos2,
        text: impl Into<String>,
        size: f32,
        centered: bool,
    ) {
        self.marks.push(Mark::Label(p, text.into(), size, centered));
    }

    pub(super) fn clip(&mut self, rect: Rect) {
        self.marks.push(Mark::Clip(rect));
    }
    pub(super) fn end_clip(&mut self) {
        self.marks.push(Mark::EndClip);
    }
    pub(super) fn dashed(&mut self, a: Pos2, b: Pos2, width: f32, numbered: bool) {
        self.marks.push(Mark::Dashed([a, b], width, numbered));
    }
    pub(super) fn extend(&mut self, other: Self) {
        self.marks.extend(other.marks);
    }

    pub(in crate::app) fn paint(&self, painter: &egui::Painter) {
        self.paint_at(painter, Pos2::ZERO, 1.);
    }

    pub(super) fn paint_at(&self, painter: &egui::Painter, origin: Pos2, scale: f32) {
        self.paint_marks(painter, origin, scale, false);
    }

    pub(super) fn paint_table_at(
        &self,
        paper: &egui::Painter,
        frame: Rect,
        origin: Pos2,
        scale: f32,
    ) {
        // A block scissor rounds to physical pixels. Give the antialiasing
        // fringe of its outer rules one pixel on either side, still clipped
        // to the paper. The retained path shader keeps hairlines visible.
        let rules = self.table_rules.get_or_init(|| {
            let mut paths = renderer::drawing_lines::Paths::default();
            for mark in &self.marks {
                if let Mark::Line([a, b], width) = mark {
                    paths.segments.push([a.x, a.y, b.x, b.y, *width, 0.]);
                }
            }
            Arc::new(paths)
        });
        let fringe = 1. / paper.ctx().pixels_per_point();
        let border = paper.with_clip_rect(frame.expand(fringe));
        rules.paint(&border, paper.clip_rect(), origin, scale, scale, 0.);
        self.paint_marks(&paper.with_clip_rect(frame), origin, scale, true);
    }

    fn paint_marks(&self, painter: &egui::Painter, origin: Pos2, scale: f32, table: bool) {
        let point_at = |p: Pos2| origin + p.to_vec2() * scale;
        let mut ink = DRAWING_INK;
        let mut leaders_painted = false;
        for mark in &self.marks {
            match mark {
                Mark::Color(color) => ink = *color,
                Mark::HiddenLeader(..) => {
                    if !leaders_painted {
                        // One instanced draw for the layer, independent of
                        // the number of dashes and the current paper zoom.
                        let paths = self.hidden_leaders.get_or_init(|| {
                            let mut paths = renderer::drawing_lines::Paths::default();
                            for mark in &self.marks {
                                if let Mark::HiddenLeader([a, b], period) = mark {
                                    paths.segments.push([a.x, a.y, b.x, b.y, 0.75, -*period]);
                                }
                            }
                            Arc::new(paths)
                        });
                        paths.paint(painter, painter.clip_rect(), origin, scale, scale, 0.);
                        leaders_painted = true;
                    }
                }
                // Clip and model back-edge operators are added only during PDF composition.
                Mark::Clip(_) | Mark::EndClip | Mark::Dashed(..) => {}
                Mark::Rim(points) => {
                    painter.add(egui::Shape::closed_line(
                        points.iter().copied().map(point_at).collect(),
                        Stroke::new((RIM_WIDTH * scale).max(0.8), ink),
                    ));
                }
                Mark::Line(..) if table => {}
                Mark::Line(points, weight) => {
                    painter.line_segment(
                        points.map(point_at),
                        Stroke::new((*weight * scale).max(0.5), ink),
                    );
                }
                Mark::Label(point, text, size, centered) => {
                    painter.text(
                        point_at(*point),
                        if *centered {
                            Align2::CENTER_CENTER
                        } else {
                            Align2::LEFT_CENTER
                        },
                        text,
                        crate::theme::print_font((*size * scale).max(1.)),
                        ink,
                    );
                }
            }
        }
    }

    #[cfg(test)]
    pub(in crate::app) fn append(&mut self, ink: Self, offset: Vec2, scale: f32) {
        let point = |p: Pos2| (p.to_vec2() * scale + offset).to_pos2();
        self.marks
            .extend(ink.marks.into_iter().map(|mark| match mark {
                Mark::Color(color) => Mark::Color(color),
                Mark::Clip(r) => Mark::Clip(Rect::from_min_max(point(r.min), point(r.max))),
                Mark::EndClip => Mark::EndClip,
                Mark::HiddenLeader([a, b], period) => {
                    Mark::HiddenLeader([point(a), point(b)], period * scale)
                }
                Mark::Dashed([a, b], weight, red) => {
                    Mark::Dashed([point(a), point(b)], weight * scale, red)
                }
                Mark::Rim(points) => Mark::Rim(points.into_iter().map(point).collect()),
                Mark::Line([a, b], weight) => Mark::Line([point(a), point(b)], weight * scale),
                Mark::Label(p, text, size, centered) => {
                    Mark::Label(point(p), text, size * scale, centered)
                }
            }));
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        self.marks.iter().filter_map(|mark| match mark {
            Mark::Label(_, text, _, _) => Some(text.as_str()),
            Mark::Color(_)
            | Mark::Rim(_)
            | Mark::Line(..)
            | Mark::Clip(_)
            | Mark::EndClip
            | Mark::HiddenLeader(..)
            | Mark::Dashed(..) => None,
        })
    }

    pub(crate) fn write_pdf(&self, commands: &mut String, x: f64, top: f64, scale: f64) {
        let point = |p: Pos2| (x + f64::from(p.x) * scale, top - f64::from(p.y) * scale);
        // Use the same RGB values for the preview, PDF strokes and PDF text.
        let pdf_rgb = |color: Color32| {
            let [r, g, b, _] = color.to_array().map(|v| f32::from(v) / 255.);
            format!("{r:.3} {g:.3} {b:.3}")
        };
        let indicator = pdf_rgb(INDICATOR_INK);
        let mut rgb = pdf_rgb(DRAWING_INK);
        let _ = writeln!(commands, "{rgb} RG");
        for mark in &self.marks {
            match mark {
                Mark::Color(color) => {
                    rgb = pdf_rgb(*color);
                    let _ = writeln!(commands, "{rgb} RG");
                }
                Mark::Clip(r) => {
                    let (left, bottom) = point(r.left_bottom());
                    let w = f64::from(r.width()) * scale;
                    let h = f64::from(r.height()) * scale;
                    let _ = writeln!(commands, "q {left:.4} {bottom:.4} {w:.4} {h:.4} re W n");
                }
                Mark::EndClip => commands.push_str("Q\n"),
                Mark::HiddenLeader([a, b], period) => {
                    let (ax, ay) = point(*a);
                    let (bx, by) = point(*b);
                    let period = f64::from(*period) * scale;
                    let _ = writeln!(
                        commands,
                        "q [{:.5} {:.5}] 0 d {:.4} w {ax:.4} {ay:.4} m {bx:.4} {by:.4} l S Q",
                        0.6 * period,
                        0.4 * period,
                        0.75 * scale
                    );
                }
                Mark::Dashed([a, b], width, numbered) => {
                    let color = if *numbered {
                        indicator.as_str()
                    } else {
                        "0.57 0.6 0.58"
                    };
                    let (ax, ay) = point(*a);
                    let (bx, by) = point(*b);
                    let w = f64::from(*width) * scale;
                    let _ = writeln!(
                        commands,
                        "q {color} RG [3 2] 0 d {w:.4} w {ax:.4} {ay:.4} m {bx:.4} {by:.4} l S Q"
                    );
                }
                Mark::Rim(points) => {
                    if let Some((&first, rest)) = points.split_first() {
                        let (a, b) = point(first);
                        let _ = write!(
                            commands,
                            "{:.4} w {a:.4} {b:.4} m",
                            f64::from(RIM_WIDTH) * scale
                        );
                        for &p in rest {
                            let (a, b) = point(p);
                            let _ = write!(commands, " {a:.4} {b:.4} l");
                        }
                        commands.push_str(" h S\n");
                    }
                }
                Mark::Line([a, b], width) => {
                    let (ax, ay) = point(*a);
                    let (bx, by) = point(*b);
                    let w = f64::from(*width) * scale;
                    let _ = writeln!(commands, "{w:.4} w {ax:.4} {ay:.4} m {bx:.4} {by:.4} l S");
                }
                Mark::Label(p, text, size, centered) => {
                    let (mut x, y) = point(*p);
                    let size = f64::from(*size) * scale;
                    if *centered {
                        x -= crate::pdf_header::paper_width(text, size) * 0.5;
                    }
                    crate::pdf_header::paper_text_in_color(
                        commands,
                        x,
                        y - size * 0.33,
                        size,
                        text,
                        &rgb,
                    );
                }
            }
        }
    }
}

pub(in crate::app) fn paint_part_origin(camera: &Camera, scene: Rect, ink: &mut Ink) {
    let Some(pixel) = camera.project(DVec3::ZERO, dv(scene.size())) else {
        return;
    };
    let origin = scene.min + pv(pixel);
    if !scene.contains(origin) {
        return;
    }
    let project_axis = |axis| egui::vec2(camera.right()[axis] as f32, -(camera.up()[axis] as f32));
    let outside = -(project_axis(0) + project_axis(1) + project_axis(2)).normalized();
    let origin = origin + outside * 10.;
    ink.label(origin + outside * 5., "0", 10., true);
    for (index, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
        let direction = project_axis(index);
        if direction.length_sq() > 0.25 {
            let tip = origin + direction * 17.;
            ink.line(origin, tip, 0.8);
            ink.label(tip + direction * 5., axis, 9., true);
        }
    }
}

// Work in the same orthographic metre coordinates as hidden-line removal.
// An edge denotes its supporting line, so its clicked position never changes the offset.
fn distance_span(
    anchors: [DrawingAnchor; 2],
    view: &page::PlacedView,
    bores: &Bores,
) -> Option<[glam::DVec2; 2]> {
    use DrawingAnchor::*;
    let camera = &view.projection.camera;
    let center = |id| {
        let p = bores.get(&id)?.center - camera.target;
        Some(glam::dvec2(p.dot(camera.right()), -p.dot(camera.up())))
    };
    let edge = |id| {
        let [a, b] = view
            .projection
            .edges
            .get(&id)?
            .ends
            .map(|v| glam::dvec2(v.x.into(), v.y.into()));
        Some((a, (b - a).try_normalize()?))
    };
    let [a, b] = match anchors {
        [BoreCenter(a), BoreCenter(b)] => [center(a)?, center(b)?],
        [DistanceEdge(id), BoreCenter(hole)] | [BoreCenter(hole), DistanceEdge(id)] => {
            let (a, dir) = edge(id)?;
            let p = center(hole)?;
            [a + dir * (p - a).dot(dir), p]
        }
        [DistanceEdge(a), DistanceEdge(b)] => {
            let (p, dir) = edge(a)?;
            let (q, other) = edge(b)?;
            if dir.perp_dot(other).abs() > 1e-5 {
                return None;
            }
            [p, q + dir * (p - q).dot(dir)]
        }
        _ => return None,
    };
    (a.distance(b) > 1e-7).then_some([a, b])
}

pub(super) fn distance_ink(
    note: &DrawingAnnotation,
    view: &page::PlacedView,
    bores: &Bores,
    frame: Rect,
    units: benchup_core::UnitSettings,
    effective: Option<DrawingTolerance>,
    ink: &mut Ink,
) -> Option<(Rect, Option<[Pos2; 2]>)> {
    let span = distance_span(note.anchors.as_slice().try_into().ok()?, view, bores)?;
    let [a, b] = span.map(|p| view.origin + pv(p) * view.factor);
    let label = frame.min + Vec2::from(note.label) * frame.size();
    if !label.is_finite() {
        return None;
    }
    let d = b - a;
    let normal = egui::vec2(-d.y, d.x).normalized();
    let offset = normal * (label - a).dot(normal);
    let line = [a + offset, b + offset];
    let bounds = linear_ink(
        ink,
        [a, b],
        line,
        normal,
        span[0].distance(span[1]),
        frame,
        units,
        effective,
    )?;
    Some((bounds, Some(line)))
}

fn linear_ink(
    ink: &mut Ink,
    [a, b]: [Pos2; 2],
    [aa, bb]: [Pos2; 2],
    mut normal: Vec2,
    value: f64,
    frame: Rect,
    units: benchup_core::UnitSettings,
    effective: Option<DrawingTolerance>,
) -> Option<Rect> {
    let text_size = 13.;
    let tick = egui::vec2(3., -3.);
    if value < 1e-7 {
        return None;
    }
    ink.line(a, aa, 0.65);
    ink.line(b, bb, 0.65);

    ink.line(aa, bb, 1.);
    ink.line(aa - tick, aa + tick, 1.);
    ink.line(bb - tick, bb + tick, 1.);
    // Offset by the label's extent along the normal so vertical and
    // oblique dimension lines never run through long unit strings.
    let text = tolerance::length(units, value, effective);
    let size = egui::vec2(
        crate::pdf_header::paper_width(&text, text_size as f64) as f32,
        text_size,
    );
    let mid = aa.lerp(bb, 0.5);
    if normal.dot(mid - a.lerp(b, 0.5)) < 0. {
        normal = -normal;
    }
    let shift = normal * (normal.abs().dot(size) * 0.5 + 2.);
    let safe = frame.shrink2((size * 0.5).min(frame.size() * 0.49));
    let center = if safe.contains(mid + shift) {
        mid + shift
    } else {
        safe.clamp(mid - shift)
    };
    ink.label(center, text, text_size, true);
    Some(Rect::from_center_size(center, size))
}

pub(in crate::app) fn annotation_ink(
    annotation: &DrawingAnnotation,
    model: &Model,
    bores: &Bores,
    cut: Option<(usize, f64)>,
    camera: &Camera,
    scene: Rect,
    frame: Rect,
    units: benchup_core::UnitSettings,
    effective: Option<DrawingTolerance>,
    ink: &mut Ink,
) -> Option<(Rect, Option<[Pos2; 2]>)> {
    let mut line = None;
    let mut world = Vec::new();
    let mut screen = Vec::new();
    for &anchor in &annotation.anchors {
        // Ordinary references use the rendered model, while drill references
        // are resolved against the visible stock features collected above.
        let hidden = match anchor {
            DrawingAnchor::Vertex(id)
            | DrawingAnchor::Midpoint(id)
            | DrawingAnchor::SectionEdge(id) => model.is_hidden(id),
            DrawingAnchor::SpanMidpoint(a, b) => model.is_hidden(a) || model.is_hidden(b),
            DrawingAnchor::AngleEdge(..) | DrawingAnchor::DistanceEdge(_) => return None,
            DrawingAnchor::BoreCenter(_) | DrawingAnchor::BoreRim(..) => false,
        };
        if hidden {
            return None;
        }
        let value = anchor_point(model, bores, cut, anchor)?;
        let p = scene.min + pv(camera.project(value, dv(scene.size()))?);
        if !scene.expand(1.).contains(p) {
            return None;
        }
        world.push(value);
        screen.push(p);
    }
    let [x, y] = annotation.label;
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let label = frame.min + frame.size() * egui::vec2(x.clamp(0.04, 0.96), y.clamp(0.06, 0.94));
    let text_size = 13.;

    let leader = |ink: &mut Ink, p: Pos2, text: &str| {
        let width = crate::pdf_header::paper_width(text, text_size as f64) as f32;
        let right = label.x + width + 4. <= frame.right();
        let left = label.x - width - 4. >= frame.left();
        let dx = if left && (label.x < p.x || !right) {
            -width - 4.
        } else {
            4.
        };
        ink.line(p, label, 0.85);
        let mut at = label + egui::vec2(dx, -6.);
        if effective.is_some() {
            at.x =
                at.x.clamp(frame.left(), (frame.right() - width).max(frame.left()));
        }
        ink.label(at, text, text_size, false);
    };
    match (annotation.kind, screen.as_slice(), world.as_slice()) {
        (DrawingTool::Leader, [p], [_]) => {
            leader(ink, *p, &annotation.text);
        }
        (DrawingTool::Center, [p], [_]) => {
            for direction in [Vec2::X, Vec2::Y] {
                ink.line(*p - direction * 6., *p + direction * 6., 0.8);
            }
        }
        (kind @ (DrawingTool::Diameter | DrawingTool::Radius), [p], [_]) => {
            let DrawingAnchor::BoreRim(id, _) = annotation.anchors[0] else {
                return None;
            };
            let bore = bores.get(&id)?;
            let transform = camera.view(dv(scene.size()));
            let project = |q| transform.project(q).map(|v| scene.min + pv(v));
            let center = project(bore.center)?;
            let rim = bore
                .rim
                .iter()
                .map(|&(_, q)| project(q))
                .collect::<Option<Vec<_>>>()?;
            let tip = rim_intersection(&rim, center, label).unwrap_or(*p);
            let diameter = bore.settings.diameter;
            let (symbol, value) = if kind == DrawingTool::Radius {
                ink.marks.push(Mark::Rim(rim));
                ("R", diameter * 0.5)
            } else {
                ink.line(center, tip, 1.15);
                ("Ø", diameter)
            };
            leader(
                ink,
                tip,
                &format!("{symbol}{}", tolerance::length(units, value, effective)),
            );
        }
        (DrawingTool::Angle, [origin, a, b], [o, wa, wb]) => {
            let pa = *wa - *o;
            let pb = *wb - *o;
            let degrees = angle::degrees(pa.try_normalize()?, pb.try_normalize()?);
            let a = (*a - *origin).normalized();
            let b = (*b - *origin).normalized();
            let sweep = (a.x * b.y - a.y * b.x).atan2(a.dot(b));
            // Keep the arc inside the text, including when the label is
            // dragged around the vertex or the angular precision changes.
            let text = tolerance::angle(units, degrees, effective);
            let size = egui::vec2(
                crate::pdf_header::paper_width(&text, text_size as f64) as f32,
                text_size,
            );
            let label = frame
                .shrink2((size * 0.5).min(frame.size() * 0.49))
                .clamp(label);
            let radial = label - *origin;
            let inset = radial.normalized().abs().dot(size) * 0.5 + 2.;
            let radius = (radial.length() - inset).max(8.);
            let arc =
                |i| *origin + egui::emath::Rot2::from_angle(sweep * (i as f32 / 16.)) * a * radius;
            for i in 0..16 {
                ink.line(arc(i), arc(i + 1), 0.85);
            }
            ink.label(label, text, text_size, true);
        }
        (
            kind @ (DrawingTool::Horizontal
            | DrawingTool::Vertical
            | DrawingTool::Aligned
            | DrawingTool::Baseline
            | DrawingTool::BaselineVertical),
            [a, b],
            [wa, wb],
        ) => {
            let d = *wb - *wa;
            let dx = d.dot(camera.right());
            let dy = d.dot(camera.up());
            if annotation.running {
                let at = frame.min + frame.size() * egui::vec2(x, y);
                let vertical = kind == DrawingTool::BaselineVertical;
                running::ink(ink, vertical, *b, at, if vertical { dy } else { dx });
                return Some((ink.last_label().unwrap_or(Rect::NOTHING), None));
            }
            let (aa, bb, value, normal) = match kind {
                DrawingTool::Horizontal | DrawingTool::Baseline => (
                    egui::pos2(a.x, label.y),
                    egui::pos2(b.x, label.y),
                    dx.abs(),
                    -Vec2::Y,
                ),
                DrawingTool::Vertical | DrawingTool::BaselineVertical => (
                    egui::pos2(label.x, a.y),
                    egui::pos2(label.x, b.y),
                    dy.abs(),
                    Vec2::X,
                ),
                _ => {
                    let delta = *b - *a;
                    let normal = egui::vec2(-delta.y, delta.x).normalized();
                    let offset = normal * (label - *a).dot(normal);
                    (*a + offset, *b + offset, dx.hypot(dy), normal)
                }
            };
            linear_ink(
                ink,
                [*a, *b],
                [aa, bb],
                normal,
                value,
                frame,
                units,
                effective,
            )?;
            line = Some([aa, bb]);
        }
        _ => return None,
    }
    // Center marks have no movable label.
    Some((ink.last_label().unwrap_or(Rect::NOTHING), line))
}

pub(super) const TOOLS: [DrawingTool; 14] = [
    DrawingTool::Select,
    DrawingTool::PartIndicator,
    DrawingTool::Edge,
    DrawingTool::Distance,
    DrawingTool::Horizontal,
    DrawingTool::Vertical,
    DrawingTool::Aligned,
    DrawingTool::Baseline,
    DrawingTool::BaselineVertical,
    DrawingTool::Angle,
    DrawingTool::Diameter,
    DrawingTool::Radius,
    DrawingTool::Center,
    DrawingTool::Leader,
];

pub(super) fn tool_label(tool: DrawingTool) -> &'static str {
    match tool {
        DrawingTool::Pan => tr!("drawings.navigate"),
        DrawingTool::Select => tr!("tools.select"),
        DrawingTool::Edge => tr!("drawings.edge_length"),
        DrawingTool::Distance => tr!("app.distance"),
        DrawingTool::Horizontal => tr!("drawings.horizontal"),
        DrawingTool::Vertical => tr!("drawings.vertical"),
        DrawingTool::Aligned => tr!("drawings.aligned"),
        DrawingTool::Baseline => tr!("drawings.baseline"),
        DrawingTool::BaselineVertical => tr!("drawings.baseline_vertical"),
        DrawingTool::Angle => tr!("app.angle"),
        DrawingTool::Diameter => tr!("joinery.diameter"),
        DrawingTool::Radius => tr!("drawings.radius"),
        DrawingTool::Center => tr!("drawings.center_mark"),
        DrawingTool::Leader => tr!("drawings.leader"),
        DrawingTool::PartIndicator => tr!("drawings.part_indicator"),
    }
}

pub(super) struct PartPlacement {
    pub view: u32,
    pub target: DrawingTarget,
    pub face: u64,
    pub base: Option<Ink>,
}

#[derive(Default)]
pub(super) struct Editor {
    sheet: Option<usize>,
    tool: DrawingTool,
    view: u32,
    picked: Vec<DrawingAnchor>,
    angle: angle::Picker,
    pub(super) placing_part: Option<PartPlacement>,
    pub(super) placing_edge: Option<(u32, DrawingEdge)>,
    pub(super) repair: Option<(usize, Option<DrawingTolerance>)>,
}

impl Editor {
    pub(super) fn activate(&mut self, sheet: usize, tool: DrawingTool) {
        if self.sheet != Some(sheet) || self.tool != tool {
            self.cancel();
            self.sheet = Some(sheet);
            self.tool = tool;
        }
    }

    pub(super) fn cancel(&mut self) {
        self.angle = Default::default();
        self.placing_part = None;
        self.placing_edge = None;
        self.picked.clear();
        self.repair = None;
    }

    fn count(&self) -> usize {
        match self.tool {
            DrawingTool::Pan
            | DrawingTool::Select
            | DrawingTool::Angle
            | DrawingTool::PartIndicator => 0,
            DrawingTool::Edge
            | DrawingTool::Diameter
            | DrawingTool::Radius
            | DrawingTool::Center
            | DrawingTool::Leader => 1,
            _ => 2,
        }
    }

    pub(super) fn placing(&self) -> bool {
        self.placing_part.is_some()
            || self.placing_edge.is_some()
            || self.angle.placing()
            || (self.count() > 0 && self.picked.len() == self.count())
    }

    pub(super) fn hint(&self) -> &'static str {
        if self.placing_part.is_some() {
            tr!("drawings.place_indicator")
        } else if self.placing_edge.is_some()
            || self.angle.placing()
            || (self.tool == DrawingTool::Edge && !self.picked.is_empty())
        {
            tr!("drawings.place_dimension")
        } else if matches!(self.tool, DrawingTool::Select | DrawingTool::Edge) {
            tr!("drawings.edge_action")
        } else if self.tool == DrawingTool::PartIndicator {
            tr!("drawings.pick_part_face")
        } else if self.picked.len() == self.count() && self.count() > 0 {
            tr!("drawings.place_label")
        } else if matches!(self.tool, DrawingTool::Diameter | DrawingTool::Radius) {
            tr!("drawings.pick_bore_rim")
        } else if self.tool == DrawingTool::Angle {
            self.angle.hint()
        } else if self.tool == DrawingTool::Distance {
            if self.picked.is_empty() {
                tr!("drawings.distance_first")
            } else {
                tr!("drawings.distance_second")
            }
        } else if !self.picked.is_empty() {
            tr!("drawings.pick_next_point")
        } else {
            tr!("drawings.pick_reference")
        }
    }

    pub(super) fn interact(
        &mut self,
        ui: &egui::Ui,
        page: &page::Page,
        source: &page::Source,
        image: Rect,
        response: &egui::Response,
        units: benchup_core::UnitSettings,
    ) -> Option<DrawingAnnotation> {
        if self.placing_edge.is_some()
            || self.placing_part.is_some()
            || response.dragged()
            || response.secondary_clicked()
        {
            return None;
        }
        let effective = page
            .tolerances
            .resolve(self.tool, self.repair.and_then(|(_, local)| local));
        if self.tool == DrawingTool::Angle {
            return self
                .angle
                .interact(ui, page, image, response, units, effective);
        }
        let zoom = image.width() / page.size.x;
        let pointer = (response.hover_pos()? - image.min) / zoom;
        let screen = |p: Pos2| image.min + p.to_vec2() * zoom;
        let Some(view) = page
            .picks
            .iter()
            .rev()
            .find(|v| v.frame.contains(pointer.to_pos2()))
        else {
            if response.clicked() {
                self.cancel();
            }
            return None;
        };
        if !self.picked.is_empty() && self.view != view.view {
            if !response.clicked() {
                return None;
            }
            self.picked.clear();
        }
        let clip = Rect::from_min_max(screen(view.frame.min), screen(view.frame.max));
        let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
        let accent = ANNOTATION_INK;
        if self.tool == DrawingTool::Distance {
            let placed = page.layers[page.blocks.iter().position(|b| b.id == view.view)?]
                .view
                .as_ref()?;
            let pos = pointer.to_pos2();
            if self.picked.len() == 2 {
                let note = self.annotation(view.view, (pos - view.frame.min) / view.frame.size());
                let mut ink = Ink::default();
                ink.color(accent);
                distance_ink(
                    &note,
                    placed,
                    &source.details.bores,
                    view.frame,
                    units,
                    effective,
                    &mut ink,
                )?;
                ink.paint_at(&painter, image.min, zoom);
                if response.clicked() {
                    self.picked.clear();
                    return Some(note);
                }
                return None;
            }
            let highlight = |anchor| match anchor {
                DrawingAnchor::BoreCenter(id) => {
                    if let Some(rim) = view.rims.get(&id) {
                        rim.highlight(&painter, screen, zoom);
                        painter.circle_filled(screen(rim.bounds.center()), 3., accent);
                    }
                }
                DrawingAnchor::DistanceEdge(id) => {
                    if let Some(edge) = placed.projection.edges.get(&id) {
                        placed.highlight(
                            &painter,
                            image.min,
                            zoom,
                            *edge,
                            Stroke::new(2.5, accent),
                        );
                    }
                }
                _ => (),
            };
            if let Some(&first) = self.picked.first() {
                highlight(first);
            }
            let anchor = view
                .rim_at(pos, 6. / zoom)
                .map(|(id, _, _)| DrawingAnchor::BoreCenter(id))
                .or_else(|| {
                    placed
                        .nearest(pos, 6. / zoom)
                        .map(|e| DrawingAnchor::DistanceEdge(e.id))
                })?;
            if let Some(&first) = self.picked.first() {
                distance_span([first, anchor], placed, &source.details.bores)?;
            }
            highlight(anchor);
            if response.clicked() {
                self.view = view.view;
                self.picked.push(anchor);
            }
            return None;
        }
        let cut = view.cut;
        let transform = view.camera.view(dv(view.frame.size()));
        let model = &source.doc.model;
        let bores = &source.details.bores;
        let previous: Vec<_> = self
            .picked
            .iter()
            .filter_map(|&a| {
                let p = anchor_point(model, bores, cut, a)?;
                Some(view.frame.min + pv(transform.project(p)?))
            })
            .collect();
        if previous.len() != self.picked.len() {
            self.cancel();
            return None;
        }
        // The edge tool treats an entire circular opening as a diameter,
        // never as the length of one chord of its polygonal approximation.
        let method = if self.tool == DrawingTool::Edge {
            DrawingTool::Diameter
        } else {
            self.tool
        };
        let circular = matches!(method, DrawingTool::Diameter | DrawingTool::Radius);
        if !circular {
            for &point in &previous {
                painter.circle_filled(screen(point), 3.5, accent);
            }
        }
        let label = (pointer.to_pos2() - view.frame.min) / view.frame.size();
        if self.picked.len() == self.count() && self.count() > 0 {
            let annotation = self.annotation(view.view, label);
            // Preview the actual paper marks, including the formatted value.
            let mut ink = Ink::default();
            ink.color(ANNOTATION_INK);
            annotation_ink(
                &annotation,
                model,
                bores,
                cut,
                &view.camera,
                view.frame,
                view.frame,
                units,
                effective,
                &mut ink,
            )?;
            ink.paint_at(&painter, image.min, zoom);
            if response.clicked() {
                if matches!(
                    self.tool,
                    DrawingTool::Baseline | DrawingTool::BaselineVertical
                ) {
                    self.picked.truncate(1);
                } else {
                    self.picked.clear();
                }
                return Some(annotation);
            }
            return None;
        }
        let (anchor, point) = view.nearest(
            pointer.to_pos2(),
            if self.tool == DrawingTool::Edge {
                5. / zoom
            } else {
                14. / zoom
            },
            method,
            &self.picked,
            &previous,
        )?;
        if let Some(&start) = previous.first() {
            painter.line_segment([screen(start), screen(point)], Stroke::new(1., accent));
        }
        if circular && let DrawingAnchor::BoreRim(id, _) = anchor {
            let ring = view.rims.get(&id)?;
            ring.highlight(&painter, screen, zoom);
        } else {
            painter.circle_stroke(screen(point), 5., Stroke::new(1.5, accent));
        }
        if response.clicked() {
            self.view = view.view;
            self.picked.push(anchor);
            if self.tool == DrawingTool::Center {
                let annotation = self.annotation(view.view, label);
                self.picked.clear();
                return Some(annotation);
            }
        }
        None
    }

    fn annotation(&self, view: u32, label: Vec2) -> DrawingAnnotation {
        DrawingAnnotation {
            view,
            tolerance: None,
            kind: if self.tool == DrawingTool::Edge {
                DrawingTool::Diameter
            } else {
                self.tool
            },
            anchors: self.picked.clone(),
            label: [label.x, label.y],
            text: if self.tool == DrawingTool::Leader {
                tr!("drawings.note").into()
            } else {
                String::new()
            },
            running: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn drawings_turn_a_part_to_its_reference_faces() {
        let (mut model, part) = super::super::tests::drawing_board(DVec3::new(2., 0.2, 0.15));
        let corner = |model: &Model, lo: DVec3| {
            let frame = PartFrame::new(model, part).unwrap();
            let points: Vec<_> = model.vertices.values().map(|v| frame.point(v.position)).collect();
            let min = points.iter().copied().fold(DVec3::INFINITY, DVec3::min);
            let max = points.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
            assert!(min.length() < 1e-9 && (max - frame.size).length() < 1e-9, "{min} {max}");
            assert!(frame.axes[0].cross(frame.axes[1]).dot(frame.axes[2]) > 0.999, "never mirrored");
            frame.point(lo)
        };
        corner(&model, DVec3::ZERO);
        for primary in [DVec3::Y, DVec3::NEG_Y, DVec3::Z, DVec3::NEG_Z] {
            for zero in [None, Some(DVec3::X), Some(DVec3::NEG_X)] {
                for secondary in [None, Some(primary.cross(DVec3::X)), Some(-primary.cross(DVec3::X))] {
                    model.objects.get_mut(&part).unwrap().reference_faces =
                        benchup_core::ReferenceFaces { primary: Some(primary), secondary, zero_end: zero };
                    corner(&model, DVec3::ZERO);
                    let frame = PartFrame::new(&model, part).unwrap();
                    assert!(frame.primary && frame.vector(primary).distance(DVec3::Z) < 1e-9);
                    if let Some(zero) = zero {
                        assert!(frame.vector(zero).distance(DVec3::NEG_X) < 1e-9);
                    }
                    assert_eq!(frame.secondary, secondary.map(|side| frame.vector(side)));
                }
            }
        }
    }

    #[test]
    fn drawings_table_rules_keep_pixel_fringe_at_fractional_zoom() {
        let ctx = egui::Context::default();
        let mut ink = Ink::default();
        let block = Rect::from_min_size(Pos2::ZERO, egui::vec2(200., 44.));
        let corners = [
            block.left_top(),
            block.right_top(),
            block.right_bottom(),
            block.left_bottom(),
        ];
        for i in 0..4 {
            ink.line(corners[i], corners[(i + 1) % 4], 0.55);
        }
        ink.label(egui::pos2(10., 10.), "Panel", 9., false);
        let origin = egui::pos2(30.23, 40.48);
        let mut original = String::new();
        ink.write_pdf(&mut original, 0., 400., 1.);
        for zoom in [0.27, 0.5, 0.815, 1.25] {
            let frame = Rect::from_min_size(origin, block.size() * zoom);
            let output = ctx.run_test_ui(Default::default(), |ui| {
                ink.paint_table_at(ui.painter(), frame, origin, zoom);
            });
            let rules = output
                .shapes
                .iter()
                .find(|s| matches!(s.shape, egui::Shape::Callback(_)))
                .unwrap();
            assert!(
                rules
                    .clip_rect
                    .contains_rect(frame.expand(1. / ctx.pixels_per_point()))
            );
            let text = output
                .shapes
                .iter()
                .find(|s| matches!(s.shape, egui::Shape::Text(_)))
                .unwrap();
            assert_eq!(text.clip_rect, frame);
            assert_eq!(ink.table_rules.get().unwrap().segments.len(), 4);
        }
        let mut printed = String::new();
        ink.write_pdf(&mut printed, 0., 400., 1.);
        assert_eq!(printed, original);
    }

    #[test]
    fn drawings_all_point_methods_pick_finished_birdhouse_and_reopen() {
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let units = benchup_core::UnitSettings {
            length: benchup_core::LengthUnit::Millimeters,
            ..Default::default()
        };
        doc.drawings = DrawingSet::default();
        doc.drawings.sheets[0].blocks = Some(vec![DrawingBlock {
            id: 13,
            frame: [0., 0., 1., 1.],
            content: DrawingContent::View {
                orientation: 2,
                scale: None,
                back_edges: None,
                dimensions: Default::default(),
            },
        }]);
        let mut source = None;
        let settings = settings(&doc.drawings.sheets[0], &Preferences::default());
        page::Source::update(&mut source, &scene, &doc.drawings, 0, units, 1, true).unwrap();
        let source = source.as_mut().unwrap();
        let page = page::Page::build(source, &scene, &doc.drawings, 0, &settings, true);
        let view = &page.picks[0];
        let placed = page.layers[0].view.as_ref().unwrap();
        let roof = placed
            .projection
            .edges
            .values()
            .filter(|e| (e.length - 0.204).abs() < 1e-6)
            .map(|&edge| placed.ends(edge))
            .min_by(|a, b| a[0].y.total_cmp(&b[0].y))
            .unwrap();
        let [a, b] = roof;
        let bottom = view
            .points
            .iter()
            .filter(|(key, _)| matches!(key, DrawingAnchor::Vertex(_)))
            .max_by(|a, b| a.1.y.total_cmp(&b.1.y))
            .unwrap()
            .1;
        let rim = view
            .points
            .iter()
            .find_map(|(key, p)| matches!(key, DrawingAnchor::BoreRim(..)).then_some(*p))
            .unwrap();
        let hole = view.rims.values().next().unwrap();
        let center = hole.bounds.center();
        let sides: Vec<_> = placed
            .projection
            .edges
            .values()
            .filter(|e| {
                let [p, q] = placed.ends(**e);
                (p.x - q.x).abs() < 0.001
                    && (p.x - center.x).abs() > 10.
                    && (p.y - center.y) * (q.y - center.y) < 0.
            })
            .map(|e| DrawingAnchor::DistanceEdge(e.id))
            .collect();
        let bore = DrawingAnchor::BoreCenter(hole.id);
        let side = *sides
            .iter()
            .find(|&&side| {
                let Some([p, q]) = distance_span([side, bore], placed, &source.details.bores)
                else {
                    return false;
                };
                p.x < q.x && (p.distance(q) - 0.080).abs() < 1e-6
            })
            .expect("left edge is 80 mm from the entrance center");
        let forward = distance_span([side, bore], placed, &source.details.bores);
        assert_eq!(
            forward,
            distance_span([bore, side], placed, &source.details.bores)
        );
        assert!(sides.iter().any(|&other| {
            distance_span([side, other], placed, &source.details.bores)
                .is_some_and(|[p, q]| (p.distance(q) - 0.160).abs() < 1e-6)
        }));
        assert!(distance_span([side, side], placed, &source.details.bores).is_none());
        let between = hole.points[0].lerp(hole.points[1], 0.5);
        for point in [between, center] {
            assert!(matches!(
                view.nearest(point, 0.001, DrawingTool::Radius, &[], &[]),
                Some((DrawingAnchor::BoreRim(id, _), _)) if id == hole.id
            ));
        }
        let label = view.frame.center() + egui::vec2(290., -110.);
        let ctx = egui::Context::default();
        let image = Rect::from_min_size(egui::pos2(15., 24.), page.size * 1.5);
        let mut editor = Editor::default();
        for tool in TOOLS.into_iter().filter(|t| {
            !matches!(
                t,
                DrawingTool::Select | DrawingTool::Edge | DrawingTool::PartIndicator
            )
        }) {
            editor.activate(0, tool);
            let clicks = match tool {
                DrawingTool::Horizontal | DrawingTool::Baseline => vec![a, b, label],
                DrawingTool::Vertical | DrawingTool::BaselineVertical => vec![a, bottom, label],
                DrawingTool::Aligned => vec![b, bottom, label],
                DrawingTool::Distance => vec![between, a.lerp(b, 0.5), label],
                DrawingTool::Angle => vec![
                    a.lerp(b, 0.5),
                    a + Vec2::Y * 15.,
                    a.lerp(b, 0.5) + Vec2::Y * 42.,
                ],
                DrawingTool::Diameter => vec![between, label],
                DrawingTool::Radius => vec![center, label],
                DrawingTool::Center => vec![rim],
                DrawingTool::Leader => vec![a.lerp(b, 0.5), label],
                _ => unreachable!(),
            };
            let mut added = None;
            for (step, point) in clicks.into_iter().enumerate() {
                let pos = image.min + point.to_vec2() * 1.5;
                for pressed in [None, Some(true), Some(false)] {
                    let mut events = vec![egui::Event::PointerMoved(pos)];
                    if let Some(pressed) = pressed {
                        events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    let _ = ctx.run_test_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_max(Pos2::ZERO, image.max)),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            let response = ui.allocate_rect(image, Sense::click_and_drag());
                            if let Some(annotation) =
                                editor.interact(ui, &page, source, image, &response, units)
                            {
                                assert!(added.replace(annotation).is_none());
                            }
                        },
                    );
                }
                if tool == DrawingTool::Angle && step == 1 {
                    assert!(added.is_none());
                    assert!(editor.placing());
                    assert_eq!(editor.hint(), tr!("drawings.place_dimension"));
                }
            }
            let annotation =
                added.unwrap_or_else(|| panic!("{tool:?} failed with {:?}", editor.picked));
            assert_eq!(annotation.kind, tool);
            assert_eq!(annotation.view, 13);
            if tool == DrawingTool::Angle {
                assert!(!editor.placing());
                let point = view.frame.min + Vec2::from(annotation.label) * view.frame.size();
                assert!(point.distance(a.lerp(b, 0.5) + Vec2::Y * 42.) < 0.01);
                assert!(matches!(
                    annotation.anchors.as_slice(),
                    [DrawingAnchor::AngleEdge(..), DrawingAnchor::AngleEdge(..)]
                ));
            }
            if tool == DrawingTool::Center {
                assert!(matches!(
                    annotation.anchors[0],
                    DrawingAnchor::BoreCenter(_)
                ));
            }
            if tool == DrawingTool::Leader {
                assert!(matches!(
                    annotation.anchors[0],
                    DrawingAnchor::SpanMidpoint(..)
                ));
            }
            assert_eq!(
                editor.picked.len(),
                usize::from(matches!(
                    tool,
                    DrawingTool::Baseline | DrawingTool::BaselineVertical
                ))
            );
            doc.drawings.sheets[0].annotations.push(annotation);
        }
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let restored = project_files::decode(&bytes).unwrap();
        let mut cache = None;
        page::Source::update(&mut cache, &scene, &restored.drawings, 0, units, 1, false).unwrap();
        let restored = page::Page::build(
            cache.as_mut().unwrap(),
            &scene,
            &restored.drawings,
            0,
            &settings,
            false,
        );
        assert!(restored.issue.is_none(), "{:?}", restored.review);
        assert_eq!(
            restored.layers[0]
                .view
                .as_ref()
                .unwrap()
                .labels
                .iter()
                .filter(|l| matches!(l.id, page::LabelId::Annotation(_)))
                .count(),
            10
        );
        for label in &restored.layers[0].view.as_ref().unwrap().labels {
            if let page::LabelId::Annotation(_) = label.id
                && let Some([a, b]) = label.line
            {
                let normal = label.normal().unwrap();
                let distance = (label.bounds.center() - a.lerp(b, 0.5)).dot(normal).abs();
                assert!(distance > normal.abs().dot(label.bounds.size()) * 0.5);
            }
        }
        let ink = &restored.layers[0].ink;
        let index_of = |kind| {
            doc.drawings.sheets[0]
                .annotations
                .iter()
                .position(|a| a.kind == kind)
                .unwrap()
        };
        let radial = page::LabelId::Annotation(index_of(DrawingTool::Radius));
        let diameter = page::LabelId::Annotation(index_of(DrawingTool::Diameter));
        assert_eq!(ink.target_at(rim, 0.01), Some(radial));
        assert_eq!(
            ink.target_at(center, 0.01),
            Some(page::LabelId::Annotation(index_of(DrawingTool::Center)))
        );
        // Context-click the actual rim, not its label. Commands for the
        // annotation and for its parent view must appear together.
        let mut canvas = canvas::Canvas::default();
        let mut prefs = Preferences::default();
        let mut menu = None;
        let pos = image.min + rim.to_vec2() * 1.5;
        for pressed in [None, Some(true), Some(false), None] {
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            menu = Some(ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_max(Pos2::ZERO, image.max)),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(image, Sense::click_and_drag());
                    canvas.show(
                        ui,
                        &response,
                        true,
                        image,
                        &restored,
                        &mut doc.drawings.sheets[0],
                        &mut prefs,
                        units,
                        &mut editor,
                    );
                },
            ));
        }
        let menu = menu.unwrap();
        // Right-clicking the rim outlines both the view and the radius label.
        assert!(menu.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.stroke.width == 1.2 && r.rect.center().distance(image.center()) < 0.01)));
        assert!(menu.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.stroke == Stroke::new(2., ANNOTATION_INK))));
        for action in [
            tr!("drawings.tolerance"),
            tr!("drawings.as_diameter"),
            tr!("drawings.reconnect"),
            tr!("common.delete"),
            tr!("drawings.auto_edges"),
            tr!("drawings.delete_view"),
        ] {
            assert!(
                menu.shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Text(t)
                if t.galley.text() == action)),
                "missing {action}"
            );
        }

        for title in [tool_label(DrawingTool::Radius), page::view_label(2)] {
            assert!(
                menu.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == title.to_uppercase())),
                "missing group {title}"
            );
        }

        let tip = rim_intersection(&hole.points, center, label).unwrap();
        assert_eq!(ink.target_at(center.lerp(tip, 0.6), 0.01), Some(diameter));
        assert!(ink.marks.iter().any(|m| matches!(m, Mark::Line([a,b], _)
            if a.distance(center) < 0.001 && b.distance(tip) < 0.001)));
        assert!(ink.marks.iter().any(|m| matches!(m, Mark::Rim(points)
            if points.len() == hole.points.len() && points.len() > 8)));
        let mut commands = String::new();
        restored.into_ink().write_pdf(&mut commands, 0., 800., 1.);
        assert!(commands.contains(" h S\n"));
        assert!(commands.contains("0.098 0.357 0.784 RG"));
        assert!(commands.contains("0.098 0.357 0.784 rg BT"));
        assert!(commands.contains(units.format_angle(90.).trim_end_matches('°')));
        for value in [0.204, 0.032, 0.016] {
            assert!(
                commands.contains(&units.format_length(value)),
                "missing {value}"
            );
        }
        use benchup_core::document::DrawingTolerance::Symmetric;
        for note in &mut doc.drawings.sheets[0].annotations {
            note.tolerance = match note.kind {
                DrawingTool::Center | DrawingTool::Leader => None,
                DrawingTool::Angle => Some(Symmetric(0.2)),
                _ => Some(Symmetric(0.0005)),
            };
        }
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let reopened = project_files::decode(&bytes).unwrap();
        assert_eq!(reopened.drawings, doc.drawings);
        let page = page::Page::build(source, &scene, &reopened.drawings, 0, &settings, false);
        let labels: Vec<_> = page.layers[0]
            .ink
            .annotations()
            .filter_map(|(_, v)| v)
            .collect();
        assert!(labels.contains(&"R16.000 ±0.5 mm"));
        assert!(labels.contains(&"Ø32.000 ±0.5 mm"));
        assert!(labels.contains(&"90.00° ±0.2°"));
        assert_eq!(labels.iter().filter(|text| text.contains('±')).count(), 9);
        let mut pdf = String::new();
        page.into_ink().write_pdf(&mut pdf, 0., 800., 1.);
        assert!(pdf.contains(r"90.00\260 \2610.2\260"));
        assert!(pdf.contains(r"R16.000 \2610.5 mm"));

        // Defaults apply to existing measurements without converting them to overrides.
        doc.drawings.tolerances = DrawingTolerances {
            length: Some(Symmetric(0.00075)),
            angle: Some(Symmetric(0.3)),
        };
        for note in &mut doc.drawings.sheets[0].annotations {
            note.tolerance = match note.kind {
                DrawingTool::Diameter => Some(Symmetric(0.00025)),
                DrawingTool::Radius => Some(DrawingTolerance::Off),
                _ => None,
            };
        }
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let reopened = project_files::decode(&bytes).unwrap();
        assert_eq!(reopened.drawings, doc.drawings);
        for scope in [ExportScope::Current, ExportScope::All] {
            let set = scope.snapshot(&reopened.drawings, 0);
            let printed = page::Page::build(source, &scene, &set, 0, &settings, false);
            let labels: Vec<_> = printed.layers[0]
                .ink
                .annotations()
                .filter_map(|(_, v)| v)
                .collect();
            assert!(labels.contains(&"R16.000 mm"));
            assert!(labels.contains(&"Ø32.000 ±0.25 mm"));
            assert!(labels.contains(&"90.00° ±0.3°"));
            assert_eq!(
                labels
                    .iter()
                    .filter(|text| text.contains("±0.75 mm"))
                    .count(),
                6
            );
            let mut pdf = String::new();
            printed.into_ink().write_pdf(&mut pdf, 0., 800., 1.);
            assert!(pdf.contains(r"90.00\260 \2610.3\260"));
            assert!(pdf.contains(r"32.000 \2610.25 mm"));
            assert!(pdf.contains(r"R16.000 mm"));
        }
    }
}
