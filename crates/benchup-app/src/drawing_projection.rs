//! Analytic hidden-line removal. A PDF needs actual subsegments, including
//! where an edge passes behind another board. Compute these once per model
//! and direction (not per frame, zoom or sheet size), then share with GPU
//! instancing, hit testing and the PDF writer. Coordinates are in metres.
use super::*;
use benchup_core::document::EPS;
use renderer::drawing_lines::{Paths, faces::FaceMesh};
use std::collections::HashMap;

/// Machining can subdivide an otherwise uninterrupted edge. Build the
/// measurable runs once in world space, before clipping or projection.
/// The back of a timber turned over the top, so it reads like the other sides.
pub(super) const BACK_TURNED: u8 = 9;

pub(super) struct EdgeRuns {
    lines: Vec<benchup_core::Edge>,
    aliases: HashMap<u64, u64>,
    /// Finds the lines between facets of a curve, when those are left out.
    curves: Option<renderer::FaceCache>,
}

impl EdgeRuns {
    pub fn new(model: &Model, entities: &renderer::EntityCache, smooth_curves: bool) -> Self {
        let curves = smooth_curves.then(|| {
            let mut faces = renderer::FaceCache::default();
            faces.update(model);
            faces
        });
        let is_smooth = |e: &benchup_core::Edge| curves.as_ref().is_some_and(|faces| faces.is_smooth(e.a, e.b));
        use benchup_core::Edge as Segment;
        enum Incident<'a> {
            End(&'a Segment),
            Pair(&'a Segment, &'a Segment),
            Junction,
        }
        let visible = || renderer::stroke_edges(model).filter(|e| !entities.get(e.id).hidden);
        let mut incident = HashMap::with_capacity(model.vertices.len());
        for edge in visible() {
            for vertex in [edge.a, edge.b] {
                incident
                    .entry(vertex)
                    .and_modify(|entry| {
                        *entry = match *entry {
                            Incident::End(first) => Incident::Pair(first, edge),
                            _ => Incident::Junction,
                        };
                    })
                    .or_insert(Incident::End(edge));
            }
        }
        let mut aliases = HashMap::new();
        let mut lines = Vec::new();
        // Model edges are in ID order. The first segment is a stable key
        // even if it lies in the middle or is oriented backwards.
        for edge in visible() {
            if aliases.contains_key(&edge.id) {
                continue;
            }
            let mut line = edge.clone();
            let (a, b) = model.points(edge);
            for (end, direction) in [(&mut line.a, a - b), (&mut line.b, b - a)] {
                let mut previous = edge.id;
                let direction = direction.normalize_or_zero();
                while let Some(&Incident::Pair(first, second)) = incident.get(end) {
                    let next = if first.id == previous { second } else { first };
                    if entities.parent(next.id) != entities.parent(edge.id) || is_smooth(next) != is_smooth(edge) {
                        break;
                    }
                    let other = if next.a == *end { next.b } else { next.a };
                    let step = model.vertices[&other].position - model.vertices[&*end].position;
                    // Compare to the initial direction, never to screen pixels
                    // or a sequence of gradually turning curve segments.
                    if step.normalize_or_zero().distance_squared(direction) > 1e-14
                        || next.id == edge.id
                        || aliases.contains_key(&next.id)
                    {
                        break;
                    }
                    aliases.insert(next.id, edge.id);
                    previous = next.id;
                    *end = other;
                }
            }
            lines.push(line);
        }
        Self { lines, aliases, curves }
    }

    /// A line between facets of a curve, where the curve does not end in a
    /// parallel view from this side. The 3D view leaves out the same lines.
    fn within_curve(&self, model: &Model, entities: &renderer::EntityCache, id: u64, toward_eye: DVec3) -> bool {
        let Some(faces) = &self.curves else { return false };
        let edge = &model.edges[&id];
        faces.is_smooth(edge.a, edge.b)
            && !display_scene::edge_is_profile(model, edge, toward_eye, faces, entities, &Default::default())
    }

    /// Older sheets may reference one or more segments of the same run.
    /// Resolve for display without rewriting the saved document on open.
    pub fn resolve(&self, saved: &[DrawingEdge]) -> Vec<DrawingEdge> {
        let mut seen = BTreeSet::new();
        saved
            .iter()
            .map(|&key| match key {
                DrawingEdge::Model(id) => {
                    DrawingEdge::Model(self.aliases.get(&id).copied().unwrap_or(id))
                }
                cut => cut,
            })
            .filter(|key| seen.insert(*key))
            .collect()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub id: DrawingEdge,
    pub ends: [Vec2; 2],
    pub length: f64,
    /// Model-space vector in the same order as the projected endpoints.
    pub vector: DVec3,
    /// Instance range for the complete highlight of an occluded edge.
    pub highlight: [u32; 2],
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PartAnchor {
    pub point: DVec3,
    pub projected: DVec3,
    pub owner: u64,
    pub behind: bool,
}

struct PartOutline {
    owner: u64,
    normal: Arc<Paths>,
    numbered: Arc<Paths>,
}

pub(super) struct Projection {
    outlines: Vec<PartOutline>,
    /// One face target per bill-of-materials row, in model coordinates.
    pub part_anchors: Vec<Option<PartAnchor>>,
    // Map physical faces to BOM rows even when a row groups multiple instances.
    faces: HashMap<u64, (usize, PartAnchor)>,
    face_mesh: OnceLock<Arc<FaceMesh>>,
    // Keep the existing visibility index only for views with movable part leaders.
    leader_index: Option<Box<LeaderIndex>>,
    pub camera: Camera,
    pub span: Vec2,
    paths: Arc<Paths>,
    pub highlights: Arc<Paths>,
    pub edges: BTreeMap<DrawingEdge, Edge>,
    /// One original edge can have several visible portions.
    hits: Vec<(DrawingEdge, [Vec2; 2], bool)>,
    pub automatic: Vec<DrawingEdge>,
    pub cut: Option<(usize, f64)>,
    pub empty_cut: bool,
}

#[derive(Clone, Copy)]
struct Triangle {
    face: u64,
    owner: Option<u64>,
    points: [DVec3; 3],
    lo: DVec3,
    hi: DVec3,
    normal: DVec3,
}

impl Triangle {
    fn new([a, b, c]: [DVec3; 3], owner: Option<u64>, face: u64) -> Option<Self> {
        let normal = (b - a).cross(c - a);
        if normal.z.abs() < 1e-16 {
            return None;
        }
        Some(Self {
            face,
            owner,
            points: [a, b, c],
            lo: a.min(b).min(c),
            hi: a.max(b).max(c),
            normal,
        })
    }

    // Clip the unit interval of a segment to four linear inequalities:
    // three sides of the projected triangle, then strictly behind its plane.
    fn occluded(&self, a: DVec3, b: DVec3) -> Option<(f64, f64)> {
        let mut lo = 0_f64;
        let mut hi = 1_f64;
        let mut clip = |x: f64, y: f64| {
            if x < 0. && y < 0. {
                return false;
            }
            if x < 0. {
                lo = lo.max(x / (x - y));
            }
            if y < 0. {
                hi = hi.min(x / (x - y));
            }
            lo < hi
        };
        let [p, q, r] = self.points;
        let side = self.normal.z.signum();
        let depth = |v| (self.normal.dot(p - v) * side) - self.normal.z.abs() * 1e-8;
        if !clip(depth(a), depth(b)) {
            return None;
        }
        for (u, v) in [(p, q), (q, r), (r, p)] {
            let test = |w: DVec3| (v - u).truncate().perp_dot((w - u).truncate()) * side + 1e-14;
            if !clip(test(a), test(b)) {
                return None;
            }
        }
        Some((lo, hi))
    }
}

// Median split keeps work local even with a dense field of drilled holes.
struct Node {
    lo: DVec3,
    hi: DVec3,
    children: Option<Box<[Node; 2]>>,
    range: std::ops::Range<usize>,
}
impl Node {
    fn new(triangles: &mut [Triangle], offset: usize) -> Self {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for t in triangles.iter() {
            lo = lo.min(t.lo);
            hi = hi.max(t.hi);
        }
        let range = offset..offset + triangles.len();
        let children = (triangles.len() > 12).then(|| {
            let axis = (hi - lo).truncate().max_position();
            let mid = triangles.len() / 2;
            triangles.select_nth_unstable_by(mid, |a, b| {
                (a.lo[axis] + a.hi[axis]).total_cmp(&(b.lo[axis] + b.hi[axis]))
            });
            let (a, b) = triangles.split_at_mut(mid);
            Box::new([Self::new(a, offset), Self::new(b, offset + mid)])
        });
        Self {
            lo,
            hi,
            children,
            range,
        }
    }

    /// Visits what hides the line, nearest groups first, until `visit` returns false.
    fn query(
        &self,
        triangles: &[Triangle],
        a: DVec3,
        b: DVec3,
        visit: &mut impl FnMut(&Triangle, (f64, f64)) -> bool,
    ) -> bool {
        let min = a.min(b);
        let max = a.max(b);
        if min.z >= self.hi.z - 1e-8
            || min.x > self.hi.x + 1e-10
            || min.y > self.hi.y + 1e-10
            || max.x < self.lo.x - 1e-10
            || max.y < self.lo.y - 1e-10
        {
            return true;
        }
        if let Some(nodes) = &self.children {
            let [first, second] = &**nodes;
            let (near, far) = if first.hi.z >= second.hi.z { (first, second) } else { (second, first) };
            near.query(triangles, a, b, visit) && far.query(triangles, a, b, visit)
        } else {
            triangles[self.range.clone()].iter()
                .all(|triangle| triangle.occluded(a, b).is_none_or(|interval| visit(triangle, interval)))
        }
    }
}

struct LeaderIndex {
    index: Node,
    triangles: Vec<Triangle>,
}

impl LeaderIndex {
    fn hidden(&self, start: DVec3, delta: DVec2, owner: u64) -> Vec<(f64, f64)> {
        // A paper leader lies in the plane parallel to the sheet through
        // its target. Only nearer geometry from another part can hide it.
        let end = start + delta.extend(0.);
        let mut hidden = Vec::new();
        self.index
            .query(&self.triangles, start, end, &mut |triangle, range| {
                if triangle.owner != Some(owner) {
                    hidden.push(range);
                }
                true
            });
        merge_occlusions(&mut hidden, delta.length());
        hidden
    }
}

fn clipped(triangle: [DVec3; 3], plane: (usize, f64), spans: &mut Vec<[DVec3; 2]>) -> Vec<DVec3> {
    let (axis, d) = plane;
    let mut polygon = Vec::with_capacity(4);
    let mut crossings = Vec::new();
    for i in 0..3 {
        let a = triangle[i];
        let b = triangle[(i + 1) % 3];
        if a[axis] <= d {
            polygon.push(a);
        }
        if (a[axis] > d) != (b[axis] > d)
            && let Some(p) = layout::cut_edge(a, b, plane)
        {
            crossings.push(p);
            polygon.push(p);
        }
    }
    if let [a, b] = crossings[..]
        && a.distance_squared(b) > 1e-16
    {
        spans.push([a, b]);
    }
    polygon
}

// Join adjacent triangle cuts on a face, keeping disjoint spans around holes.
fn merge_spans(spans: &mut Vec<[DVec3; 2]>) {
    let Some([a, b]) = spans.first().copied() else {
        return;
    };
    let axis = (a - b).abs().max_position();
    for span in spans.iter_mut() {
        if span[0][axis] > span[1][axis] {
            span.swap(0, 1);
        }
    }
    spans.sort_by(|a, b| a[0][axis].total_cmp(&b[0][axis]));
    spans.dedup_by(|next, prev| {
        if next[0].distance_squared(prev[1]) > 1e-16 {
            return false;
        }
        prev[1] = next[1];
        true
    });
}

// The triangle queries describe coverage, not physical breaks in the edge.
// Union the intervals before emitting strokes so hidden dashes stay continuous
// and the picker never sees a seam between two triangles. Work in metres.
fn merge_occlusions(hidden: &mut Vec<(f64, f64)>, length: f64) {
    hidden.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    hidden.dedup_by(|next, current| {
        if (next.0 - current.1) * length > EPS {
            return false;
        }
        current.1 = current.1.max(next.1);
        true
    });
    hidden.retain(|(lo, hi)| (hi - lo) * length > EPS);
}

// Both interval lists are sorted unions from the same visibility query.
// Only reveal spans that would be visible with the other pieces removed.
// Back edges of the target itself retain the regular view setting.
fn outline_edge(
    paths: &mut Paths,
    a: DVec3,
    b: DVec3,
    hidden: &[(f64, f64)],
    own: &[(f64, f64)],
    back_edges: bool,
) {
    let length = (b - a).truncate().length();
    let mut add = |lo: f64, hi: f64, red: bool| {
        if (hi - lo) * length <= EPS || (!red && !back_edges) {
            return;
        }
        let [p, q] = [lo, hi].map(|t| pv(a.lerp(b, t).truncate()));
        // A negative style is a red dash period in paper points.
        let (width, style) = if red { (0.65, -5.) } else { (0.55, 1.) };
        paths.segments.push([p.x, p.y, q.x, q.y, width, style]);
    };
    let mut own = own.iter().copied().peekable();
    for &(lo, hi) in hidden {
        let mut cursor = lo;
        while let Some((start, end)) = own.next_if(|&(start, _)| start < hi) {
            add(cursor, start, true);
            add(start, end, false);
            cursor = end;
        }
        add(cursor, hi, true);
    }
}

impl Projection {
    pub fn new(
        model: &Model,
        entities: &renderer::EntityCache,
        runs: &EdgeRuns,
        points: &[DVec3],
        orientation: u8,
        cut: Option<(usize, f64)>,
        back_edges: bool,
        parts: &[SheetPart],
    ) -> Self {
        let direction = if orientation == 8 {
            match cut {
                Some((0, _)) => 5,
                Some((2, _)) => 1,
                _ => 3,
            }
        } else {
            if orientation == BACK_TURNED { 3 } else { usize::from(orientation.clamp(1, 7)) }
        };
        let mut camera =
            screenshots::fitted_camera(points, &Camera::default(), direction, [1000, 1000]);
        if orientation == BACK_TURNED {
            // Over the top instead of around the end: the zero end stays on the left.
            (camera.yaw, camera.pitch) = (-std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        }
        let right = camera.right();
        let up = camera.up();
        let normal = right.cross(up);
        let project = |p: DVec3| {
            let v = p - camera.target;
            DVec3::new(v.dot(right), -v.dot(up), v.dot(normal))
        };
        let span = points
            .iter()
            .map(|&p| project(p).truncate().abs())
            .fold(DVec2::ZERO, DVec2::max)
            * 2.;
        let mut triangles = Vec::new();
        let mut sections = Vec::new();
        let mut centers = HashMap::new();
        for face in model.faces.values().filter(|f| !entities.get(f.id).hidden) {
            let mut spans = Vec::new();
            let owner = entities.parent(face.id);
            let start = triangles.len();
            for tri in model.face_triangles(face) {
                if let Some(plane) = cut {
                    let polygon = clipped(tri, plane, &mut spans);
                    for i in 2..polygon.len() {
                        triangles.extend(Triangle::new(
                            [polygon[0], polygon[i - 1], polygon[i]].map(project),
                            owner,
                            face.id,
                        ));
                    }
                } else {
                    triangles.extend(Triangle::new(tri.map(project), owner, face.id));
                }
            }
            if owner.is_some() && !parts.is_empty() && triangles.len() > start {
                // The sum of projected triangle areas discounts holes and
                // edge-on faces. Reuse the tessellation already made above.
                let area = triangles[start..]
                    .iter()
                    .map(|t| t.normal.z.abs())
                    .sum::<f64>();
                let center = model
                    .face_center(face)
                    .filter(|p| cut.is_none_or(|(axis, limit)| p[axis] <= limit))
                    .unwrap_or_else(|| {
                        // A centroid can fall inside a bore or outside the cut.
                        // Keep the anchor on solid material in that case.
                        let t = triangles[start..]
                            .iter()
                            .max_by(|a, b| a.normal.z.abs().total_cmp(&b.normal.z.abs()))
                            .unwrap();
                        let [a, b, c] = t.points;
                        let p = (a + b + c) / 3.;
                        camera.target + right * p.x - up * p.y + normal * p.z
                    });
                centers.insert(face.id, (area, center));
            }
            merge_spans(&mut spans);
            sections.extend(
                spans
                    .into_iter()
                    .enumerate()
                    .map(|(i, [a, b])| (DrawingEdge::Cut(face.id, i as u32), a, b)),
            );
        }
        let index = Node::new(&mut triangles, 0);
        // Resolve targets once, while the hidden-line index is available.
        // A point query is a zero-length segment against the same triangles.
        let mut part_anchors = Vec::new();
        let mut faces = HashMap::new();
        if !centers.is_empty() {
            let targets: Vec<_> = parts.iter().flat_map(|part| part.faces.iter().copied())
                .filter_map(|face| Some((face, entities.parent(face)?, project(centers.get(&face)?.1))))
                .collect();
            let covered = benchup_tools::parallel::map_parallel(&targets, |&(_, owner, point)| {
                let (mut behind, mut back_face) = (false, false);
                index.query(&triangles, point, point, &mut |triangle, _| {
                    if triangle.owner == Some(owner) {
                        back_face = true;
                    } else {
                        behind = true;
                    }
                    !(behind && back_face)
                });
                (behind, back_face)
            });
            let covered: HashMap<u64, _> = targets.iter().map(|target| target.0).zip(covered).collect();
            for (row, part) in parts.iter().enumerate() {
                let mut candidates = part
                    .faces
                    .iter()
                    .filter_map(|&face| {
                        let &(area, point) = centers.get(&face)?;
                        let owner = entities.parent(face)?;
                        let projected = project(point);
                        let &(behind, back_face) = covered.get(&face)?;
                        let anchor = PartAnchor {
                            point,
                            projected,
                            owner,
                            behind,
                        };
                        faces.insert(face, (row, anchor));
                        (!back_face).then_some((area, anchor))
                    })
                    .collect::<Vec<_>>();
                candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
                // Prefer an exposed copy among equivalent broad faces,
                // never the thin rim of an otherwise concealed board.
                let chosen = candidates.first().map(|&(largest, first)| {
                    candidates
                        .iter()
                        .take_while(|(area, _)| *area >= largest * 0.99999)
                        .find_map(|(_, anchor)| (!anchor.behind).then_some(*anchor))
                        .unwrap_or(first)
                });
                // A concave part can cover every face center while a
                // portion of the face is still visible and pickable.
                part_anchors.push(chosen.or_else(|| {
                    part.faces
                        .iter()
                        .find_map(|id| faces.get(id).map(|&(_, anchor)| anchor))
                }));
            }
        }
        // Keep a pair of retained alternatives per concealed instance. A
        // crowded view may have no room to print every number, and the
        // same projection may be shared by views with different layouts.
        let mut outlines: BTreeMap<u64, (Paths, Paths)> = faces
            .values()
            .filter(|(_, anchor)| anchor.behind)
            .map(|(_, anchor)| (anchor.owner, Default::default()))
            .collect();
        let empty_cut = orientation == 8 && sections.is_empty();
        let mut paths = Paths::default();
        let mut highlights = Paths::default();
        let mut edges = BTreeMap::new();
        let mut hits = Vec::new();
        let mut choices = [None, None];
        let mut best = [f32::NEG_INFINITY; 2];
        let lines = runs.lines.iter().filter_map(|e| {
            let (mut a, mut b) = model.points(e);
            if let Some((axis, d)) = cut {
                if a[axis] > d && b[axis] > d {
                    return None;
                }
                if a[axis] > d {
                    a = layout::cut_edge(a, b, (axis, d))?;
                }
                if b[axis] > d {
                    b = layout::cut_edge(a, b, (axis, d))?;
                }
            }
            Some((DrawingEdge::Model(e.id), a, b))
        });
        // What hides a line does not depend on the other lines: work that out on several cores.
        let lines: Vec<_> = lines.chain(sections).collect();
        let occlusions = benchup_tools::parallel::map_parallel(&lines, |&(id, a, b)| {
            let (a, b) = (project(a), project(b));
            let length = f64::from((pv(b.truncate()) - pv(a.truncate())).length());
            let (mut hidden, mut own) = (Vec::new(), Vec::new());
            let DrawingEdge::Model(edge) = id else { return (hidden, own, false) };
            if length <= EPS {
                return (hidden, own, false);
            }
            if runs.within_curve(model, entities, edge, normal) {
                return (hidden, own, true);
            }
            let owner = entities.parent(edge).filter(|id| outlines.contains_key(id));
            index.query(&triangles, a, b, &mut |triangle, range| {
                hidden.push(range);
                if owner.is_some() && triangle.owner == owner {
                    own.push(range);
                }
                // One triangle over the whole line settles it.
                owner.is_some() || range != (0., 1.)
            });
            merge_occlusions(&mut hidden, length);
            merge_occlusions(&mut own, length);
            (hidden, own, false)
        });
        for ((id, world_a, world_b), (hidden, own, within_curve)) in lines.into_iter().zip(occlusions) {
            let a = project(world_a);
            let b = project(world_b);
            let ends = [pv(a.truncate()), pv(b.truncate())];
            let delta = ends[1] - ends[0];
            let length = f64::from(delta.length());
            if length <= EPS {
                continue;
            }
            let section = matches!(id, DrawingEdge::Cut(..));
            if within_curve {
                // Not drawn, but dimensions saved on it still measure it.
                let at = highlights.segments.len() as u32;
                edges.insert(id, Edge {
                    id, ends, length: world_a.distance(world_b), vector: world_b - world_a, highlight: [at, at],
                });
                continue;
            }
            let owner = match id {
                DrawingEdge::Model(edge) if !outlines.is_empty() => entities.parent(edge),
                _ => None,
            };
            let mut outline = owner.and_then(|id| outlines.get_mut(&id));
            if !section && let Some((_, marked)) = &mut outline {
                outline_edge(marked, a, b, &hidden, &own, back_edges);
            }
            let first_hit = hits.len();
            let first_span = highlights.segments.len();
            let mut visible = 0.;
            let mut emit = |start: f64, end: f64, behind: bool| {
                if (end - start) * length <= EPS {
                    return;
                }
                let [p, q] = [start, end].map(|t| pv(a.lerp(b, t).truncate()));
                let span = (q - p).length();
                if f64::from(span) <= EPS {
                    return;
                }
                // Keep the full run for highlighting even when hidden spans
                // are excluded from the paper, the PDF and pointer picking.
                if !hidden.is_empty() {
                    highlights.segments.push([
                        p.x,
                        p.y,
                        q.x,
                        q.y,
                        0.,
                        if behind { 1. } else { 0. },
                    ]);
                }
                if behind && !back_edges {
                    return;
                }
                if !behind {
                    visible += span;
                }
                let output = match &mut outline {
                    Some((normal, _)) if behind => normal,
                    _ => &mut paths,
                };
                output.segments.push([
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    if section {
                        1.45
                    } else if behind {
                        0.55
                    } else {
                        0.92
                    },
                    if behind { 1. } else { 0. },
                ]);
                hits.push((id, [p, q], behind));
            };
            let mut pos = 0_f64;
            for &(lo, hi) in &hidden {
                emit(pos, lo, false);
                emit(lo, hi, true);
                pos = hi;
            }
            emit(pos, 1., false);
            if hits.len() == first_hit {
                highlights.segments.truncate(first_span);
                continue;
            }
            edges.insert(
                id,
                Edge {
                    id,
                    ends,
                    length: world_a.distance(world_b),
                    vector: world_b - world_a,
                    highlight: [first_span as u32, highlights.segments.len() as u32],
                },
            );
            if visible < delta.length() * 0.95 || orientation == 7 {
                continue;
            }
            let axis = usize::from(delta.y.abs() > delta.x.abs());
            let other = 1 - axis;
            if delta[other].abs() > delta[axis].abs() * 0.02 {
                continue;
            }
            // Prefer the bottom and right edges when lengths are equal.
            let score = visible + (ends[0][other] + ends[1][other]) * 0.0001;
            if score > best[axis] {
                best[axis] = score;
                choices[axis] = Some(id);
            }
        }
        let leader_index = part_anchors
            .iter()
            .any(Option::is_some)
            .then(|| Box::new(LeaderIndex { index, triangles }));
        let outlines = outlines
            .into_iter()
            .filter(|(_, (normal, numbered))| {
                !normal.segments.is_empty() || !numbered.segments.is_empty()
            })
            .map(|(owner, (normal, numbered))| PartOutline {
                owner,
                normal: Arc::new(normal),
                numbered: Arc::new(numbered),
            })
            .collect();
        Self {
            outlines,
            faces,
            face_mesh: OnceLock::new(),
            leader_index,
            part_anchors,
            camera,
            span: pv(span),
            paths: Arc::new(paths),
            highlights: Arc::new(highlights),
            edges,
            hits,
            automatic: choices.into_iter().flatten().collect(),
            cut,
            empty_cut,
        }
    }

    pub fn strokes<'a>(
        &'a self,
        concealed: &'a BTreeSet<u64>,
    ) -> impl Iterator<Item = &'a Arc<Paths>> {
        std::iter::once(&self.paths).chain(self.outlines.iter().map(|part| {
            if concealed.contains(&part.owner) {
                &part.numbered
            } else {
                &part.normal
            }
        }))
    }

    /// Find the nearest surface before resolving a row. Unnumbered geometry
    /// still occludes the parts behind it, even in a back-edges view.
    pub fn pick_face(&self, local: Vec2) -> Option<(u64, usize)> {
        let scene = self.leader_index.as_ref()?;
        let ray = dv(local).extend(scene.index.lo.z - 1.);
        let mut hit = None;
        let mut nearest = f64::NEG_INFINITY;
        scene
            .index
            .query(&scene.triangles, ray, ray, &mut |tri, _| {
                let distance = tri.normal.dot(tri.points[0] - ray) / tri.normal.z;
                if distance > nearest {
                    nearest = distance;
                    hit = Some(tri.face);
                }
                true
            });
        let face = hit?;
        Some((face, self.faces.get(&face)?.0))
    }

    pub fn face_anchor(&self, face: u64, row: usize) -> Option<PartAnchor> {
        let &(actual, anchor) = self.faces.get(&face)?;
        (actual == row).then_some(anchor)
    }

    pub fn highlight_part(&self, painter: &egui::Painter, origin: Pos2, scale: f32, face: u64) {
        let Some(scene) = &self.leader_index else {
            return;
        };
        let Some((_, anchor)) = self.faces.get(&face) else { return };
        // Keep face IDs for precise leader attachment. The depth mask groups
        // visible triangles by physical instance, even for a shared BOM row.
        let mesh = self.face_mesh.get_or_init(|| {
            Arc::new(FaceMesh::new(
                scene.triangles.iter().map(|t| (t.owner, t.points)),
                scene.index.lo.z,
                scene.index.hi.z,
            ))
        });
        mesh.highlight(painter, origin, scale, anchor.owner);
    }

    /// Normalized intervals from the center of the face to the rim of the circle.
    pub fn hidden_leader_ranges(&self, anchor: &PartAnchor, delta: DVec2) -> Vec<(f64, f64)> {
        self.leader_index.as_ref().map_or_else(Vec::new, |scene| {
            scene.hidden(anchor.projected, delta, anchor.owner)
        })
    }

    /// The model edges with a visible stretch: their ends, whether each end
    /// shows, and how much of the length does.
    pub fn visible_lines<'a>(
        &'a self,
        model: &'a Model,
        runs: &'a EdgeRuns,
    ) -> impl Iterator<Item = ([u64; 2], [bool; 2], f64)> + 'a {
        let mut lines = runs.lines.iter().peekable();
        self.hits.chunk_by(|a, b| a.0 == b.0).filter_map(move |spans| {
            let DrawingEdge::Model(id) = spans[0].0 else { return None };
            // Both sequences are in model edge order.
            while lines.peek().is_some_and(|line| line.id < id) {
                lines.next();
            }
            let line = lines.next_if(|line| line.id == id)?;
            let [a, b] = self.edges[&spans[0].0].ends;
            let shown = || spans.iter().filter(|span| !span.2);
            let length = shown().map(|(_, [p, q], _)| f64::from((*p - *q).length())).sum::<f64>();
            let ends = [shown().any(|span| span.1[0] == a), shown().any(|span| span.1[1] == b)];
            (length > 0. && model.vertices.contains_key(&line.a)).then_some(([line.a, line.b], ends, length))
        })
    }

    /// Only expose real endpoints and midpoints that survived clipping and
    /// hidden-line removal. A visibility break is never a new snap point.
    pub fn anchors(
        &self,
        model: &Model,
        runs: &EdgeRuns,
        mut add: impl FnMut(benchup_core::document::DrawingAnchor, Vec2),
    ) {
        use benchup_core::document::DrawingAnchor;
        let mut lines = runs.lines.iter().peekable();
        for spans in self.hits.chunk_by(|a, b| a.0 == b.0) {
            let DrawingEdge::Model(id) = spans[0].0 else {
                continue;
            };
            // Both sequences are in model edge order.
            while lines.peek().is_some_and(|line| line.id < id) {
                lines.next();
            }
            let Some(line) = lines.next_if(|line| line.id == id) else {
                continue;
            };
            let [a, b] = self.edges[&spans[0].0].ends;
            let (wa, wb) = model.points(line);
            let clipped = |p: DVec3| self.cut.is_some_and(|(axis, d)| p[axis] > d);
            if !clipped(wa) && spans[0].1[0] == a {
                add(DrawingAnchor::Vertex(line.a), a);
            }
            if !clipped(wb) && spans.last().unwrap().1[1] == b {
                add(DrawingAnchor::Vertex(line.b), b);
            }
            if clipped(wa) || clipped(wb) {
                continue;
            }
            let mid = (a + b) * 0.5;
            if spans
                .iter()
                .any(|(_, [p, q], _)| (mid - *p).dot(mid - *q) <= 0.)
            {
                let original = &model.edges[&id];
                let anchor = if line.a == original.a && line.b == original.b {
                    DrawingAnchor::Midpoint(id)
                } else {
                    DrawingAnchor::SpanMidpoint(line.a, line.b)
                };
                add(anchor, mid);
            }
        }
    }

    /// Use the same visible spans as pointer picking, including clipped views.
    pub fn selectable_edges(&self, bounds: Rect) -> impl Iterator<Item = Edge> + '_ {
        self.hits.chunk_by(|a,b| a.0 == b.0).filter_map(move |spans| {
            spans.iter().any(|(_, [a,b], _)| {
                let d = *b - *a;
                let n = egui::vec2(-d.y,d.x);
                bounds.intersects(Rect::from_two_pos(a.to_pos2(),b.to_pos2()))
                    && (bounds.center().to_vec2()-*a).dot(n).abs() <= bounds.size().dot(n.abs())*0.5
            }).then(||self.edges[&spans[0].0])
        })
    }

    pub fn nearest(&self, pointer: Vec2, tolerance: f32) -> Option<Edge> {
        self.hits
            .iter()
            .filter_map(|&(id, [a, b], hidden)| {
                let d = b - a;
                let t = ((pointer - a).dot(d) / d.length_sq()).clamp(0., 1.);
                let distance = (pointer - (a + t * d)).length();
                (distance <= tolerance)
                    .then_some((id, distance + if hidden { tolerance * 0.15 } else { 0. }))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .and_then(|(id, _)| self.edges.get(&id).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_leaders_cross_occluders_gaps_and_depth_boundaries() {
        let mut triangles = Vec::new();
        let mut board = |owner, left, right, z0, z1| {
            let a = DVec3::new(left, -1., z0);
            let b = DVec3::new(right, -1., z1);
            let c = DVec3::new(right, 1., z1);
            let d = DVec3::new(left, 1., z0);
            triangles.extend(
                [[a, b, c], [a, c, d]].map(|t| Triangle::new(t, Some(owner), owner).unwrap()),
            );
        };
        board(1, 0., 10., 1., 1.); // Target part never masks its own leader.
        board(2, 0., 10., -1., -1.); // Farther away.
        board(3, 1., 3., 1., 1.);
        board(4, 2., 4., 1., 1.);
        board(5, 5., 9., -1., 1.); // Crosses the leader plane at x = 7.
        let index = Node::new(&mut triangles, 0);
        let scene = LeaderIndex { index, triangles };
        let spans = scene.hidden(DVec3::ZERO, DVec2::X * 10., 1);
        assert_eq!(spans.len(), 2);
        for ((lo, hi), (a, b)) in spans.into_iter().zip([(0.1, 0.4), (0.7, 0.9)]) {
            assert!((lo - a).abs() < 1e-7 && (hi - b).abs() < 1e-7);
        }
        let from_behind = scene.hidden(DVec3::X * 2., DVec2::X * 4., 1);
        assert_eq!(from_behind.len(), 1);
        assert_eq!(from_behind[0].0, 0.);
        assert!((from_behind[0].1 - 0.5).abs() < 1e-7);
        assert!(scene.hidden(DVec3::ZERO, -DVec2::X, 1).is_empty());
    }

    #[test]
    fn drawings_occlusions_merge_triangle_seams_but_preserve_real_gaps() {
        let mut hidden = vec![
            (0.6, 0.8),
            (0.1, 0.3),
            (0.2, 0.25),
            (0.3, 0.4),
            (0.4 + EPS / 2., 0.5),
            (0.65, 0.85),
            (0.9, 0.9 + EPS / 2.),
        ];
        merge_occlusions(&mut hidden, 1.);
        assert_eq!(hidden, [(0.1, 0.5), (0.6, 0.85)]);
        // Tolerance is a physical distance, independent of the length of the edge.
        let mut long = vec![(0., 0.5), (0.5 + EPS / 2., 1.)];
        merge_occlusions(&mut long, 10.);
        assert_eq!(long.len(), 2);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn drawings_bundled_projects_have_continuous_projection_strokes() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for folder in ["start", "examples"] {
            let mut checked = 0;
            for entry in std::fs::read_dir(assets.join(folder)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().and_then(|e| e.to_str()) != Some("bup") {
                    continue;
                }
                let doc = project_files::decode(&std::fs::read(&path).unwrap()).unwrap();
                let evaluated = doc.model.evaluate_joinery();
                assert!(
                    evaluated.errors.is_empty(),
                    "{path:?} {:?}",
                    evaluated.errors
                );
                let model = &evaluated.model;
                let mut entities = renderer::EntityCache::default();
                entities.update(model);
                let runs = EdgeRuns::new(model, &entities, true);
                let (points, bounds) = screenshots::capture_points(model, &entities);
                let (lo, hi) = bounds.unwrap();
                let center = (lo + hi) * 0.5;
                // All seven view directions and a section through each axis.
                for view in 1..=10_u8 {
                    let cut = (view > 7).then(|| {
                        let axis = usize::from(view - 8);
                        (axis, center[axis])
                    });
                    let projection = Projection::new(
                        model,
                        &entities,
                        &runs,
                        &points,
                        view.min(8),
                        cut,
                        true,
                        &[],
                    );
                    assert!(!projection.hits.is_empty(), "{path:?} view {view}");
                    assert_eq!(projection.hits.len(), projection.paths.segments.len());
                    let mut anchors = 0;
                    let bores = layout::Bores::default();
                    projection.anchors(model, &runs, |anchor, point| {
                        let world = layout::anchor_point(model, &bores, cut, anchor).unwrap();
                        let relative = world - projection.camera.target;
                        let expected = egui::vec2(
                            relative.dot(projection.camera.right()) as f32,
                            -relative.dot(projection.camera.up()) as f32,
                        );
                        assert!(
                            (point - expected).length() < 1e-5,
                            "{path:?} view {view} {anchor:?}"
                        );
                        anchors += 1;
                    });
                    assert!(anchors > 0, "{path:?} view {view} has no snap points");
                    for &(id, [a, b], _) in &projection.hits {
                        assert!(
                            f64::from((a - b).length()) > EPS,
                            "{path:?} view {view} collapsed {id:?}"
                        );
                        assert!(projection.edges.contains_key(&id));
                    }
                    for pair in projection.hits.windows(2) {
                        let (id, [_, b], hidden) = pair[0];
                        let (next, [c, _], behind) = pair[1];
                        assert!(
                            id != next || hidden != behind || f64::from((b - c).length()) > EPS,
                            "{path:?} view {view} split {id:?}"
                        );
                    }
                }
                checked += 1;
            }
            assert!(checked > 0, "no projects in {folder}");
        }
    }

    #[test]
    fn drawings_runs_stop_at_corners_gaps_branches_and_part_boundaries() {
        let mut model = Model::default();
        let x = DVec3::X;
        let middle = model.add_edge(x * 2., x).unwrap();
        let first = model.add_edge(DVec3::ZERO, x).unwrap();
        let last = model.add_edge(x * 2., x * 3.).unwrap();
        // This next segment also looks horizontal from the top, but bends in 3D.
        let bend = model.add_edge(x * 3., x * 4. + DVec3::Z).unwrap();
        let gap = model.add_edge(x * 5., x * 6.).unwrap();
        let runs = |model: &Model| {
            let mut entities = renderer::EntityCache::default();
            entities.update(model);
            EdgeRuns::new(model, &entities, true)
        };
        let joined = runs(&model);
        assert_eq!(joined.lines.len(), 3);
        assert_eq!(joined.aliases[&first], middle);
        assert_eq!(joined.aliases[&last], middle);
        assert_eq!(model.points(&joined.lines[0]), (x * 3., DVec3::ZERO));
        assert!(!joined.aliases.contains_key(&bend));
        assert!(!joined.aliases.contains_key(&gap));

        let mut hidden = model.clone();
        hidden.hidden.insert(middle);
        assert_eq!(runs(&hidden).lines.len(), 4);
        let mut branched = model.clone();
        branched.add_edge(x, x + DVec3::Y).unwrap();
        assert!(!runs(&branched).aliases.contains_key(&first));
        model
            .make_object(&BTreeSet::from([middle]), false, "Board")
            .unwrap();
        assert!(runs(&model).aliases.is_empty());
    }

    /// A cylinder along X, 1 m long.
    fn round_bar(sides: usize) -> Model {
        let mut model = Model::default();
        let ring: Vec<_> = (0..sides)
            .map(|i| {
                let angle = (i as f64 + 0.5) / sides as f64 * std::f64::consts::TAU;
                DVec3::new(0., angle.cos() * 0.1, angle.sin() * 0.1)
            })
            .collect();
        for i in 0..sides {
            model.add_edge(ring[i], ring[(i + 1) % sides]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        model.push_pull(face, 1.).unwrap();
        model
    }

    fn long_lines(model: &Model, orientation: u8, smooth_curves: bool) -> (Projection, usize) {
        let mut entities = renderer::EntityCache::default();
        entities.update(model);
        let runs = EdgeRuns::new(model, &entities, smooth_curves);
        let (points, _) = screenshots::capture_points(model, &entities);
        let projection = Projection::new(model, &entities, &runs, &points, orientation, None, false, &[]);
        let long = projection.hits.iter().filter(|(_, [a, b], _)| (a.x - b.x).abs() > 0.9).count();
        (projection, long)
    }

    #[test]
    fn drawings_leave_out_facet_lines_but_keep_outlines() {
        let (bar, other) = (round_bar(24), round_bar(26));
        // Top and front look across the bar: only its two outlines run along it.
        // At 24 sides a facet stands exactly edge-on there, at 26 an edge does.
        for (bar, view) in [1, 2, 3, 6].into_iter().flat_map(|view| [(&bar, view), (&other, view)]) {
            let (projection, _) = long_lines(bar, view, true);
            let mut heights: Vec<_> = projection.hits.iter()
                .filter(|(_, [a, b], _)| (a.x - b.x).abs() > 0.9)
                .map(|(_, [a, _], _)| (a.y * 1e4).round() as i32)
                .collect();
            heights.sort_unstable();
            heights.dedup();
            assert_eq!(heights.len(), 2, "view {view}");
            assert_eq!(heights[0], -heights[1], "view {view}");
            assert!(heights[1] > 980, "view {view}");
            assert!(long_lines(bar, view, false).1 > 8, "view {view}");
        }
        // Six sides turn 60 degrees: real edges, all drawn as before.
        let hexagon = round_bar(6);
        assert_eq!(long_lines(&hexagon, 2, true).1, long_lines(&hexagon, 2, false).1);
    }

    #[test]
    fn drawings_keep_facet_lines_for_saved_dimensions() {
        let bar = round_bar(24);
        let (projection, _) = long_lines(&bar, 2, true);
        let (all, _) = long_lines(&bar, 2, false);
        assert!(projection.hits.len() < all.hits.len());
        assert!(all.edges.keys().all(|id| projection.edges.contains_key(id)));
    }
}
