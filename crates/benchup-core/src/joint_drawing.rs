//! The joints of one timber as a drawing: the parts that meet it, moved out
//! the way they go in, with long timbers shortened by zig-zag breaks. The
//! drawing is a model of its own, so the project keeps its whole timbers.
use crate::{
    DVec2, DVec3, Edge, Face, InstanceTransform, Model, Object, Vertex,
    csg,
    part_box::{PartBox, project},
    part_contact::{PartSolid, TOUCHING, box_distance},
    solids,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Two corners closer than this along a timber lie at the same place, in metres.
const SAME: f64 = 0.0002;

/// What the designer changed about the parts of a joint sheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JointSheet {
    /// Parts that do not touch the timber itself, such as a rafter on a plate.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub added: BTreeSet<u64>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub left_out: BTreeSet<u64>,
}

impl JointSheet {
    pub fn show(&mut self, part: &Neighbour, shown: bool) {
        let (set, listed) = if part.direct { (&mut self.left_out, !shown) } else { (&mut self.added, shown) };
        if listed { set.insert(part.id); } else { set.remove(&part.id); }
    }
}

/// A measurement of the finished wood, along any of its parallel edges.
#[derive(Clone, Debug)]
pub struct Measure {
    pub part: u64,
    pub edges: Vec<[DVec3; 2]>,
}
impl Measure {
    pub fn length(&self) -> f64 {
        self.edges[0][0].distance(self.edges[0][1])
    }
}

#[derive(Clone, Debug)]
pub struct JointPart {
    /// Thickness and width of the timber.
    pub section: [f64; 2],
    pub shortened: bool,
    /// Whether the part can leave along a straight line. Otherwise it is
    /// drawn straight out through the wood that holds it.
    pub free: bool,
}

pub struct JointDrawing {
    /// Keeps the ids of the parts, not of their faces.
    pub model: Model,
    pub parts: BTreeMap<u64, JointPart>,
    pub measures: Vec<Measure>,
}

/// A part that could be on the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Neighbour {
    pub id: u64,
    pub shown: bool,
    /// Touches the timber of the sheet itself.
    pub direct: bool,
}

/// A stretch of a timber that is drawn, between two places along it.
#[derive(Clone, Copy, Debug)]
struct Piece {
    lo: f64,
    hi: f64,
    /// Whether each end is a break rather than the timber's own end.
    broken: [bool; 2],
    /// How far it moves along the timber to close the gap of a break.
    shift: f64,
}

struct Timber {
    axes: PartBox,
    /// Which of the box's axes runs along the timber.
    along: usize,
    /// The largest side of the section.
    width: f64,
}
impl Timber {
    fn new(model: &Model, id: u64) -> Option<Self> {
        let axes = PartBox::smallest(model, &model.objects.get(&id)?.entities)?;
        let size = axes.bounds.1 - axes.bounds.0;
        let along = (0..3).max_by(|&a, &b| size[a].total_cmp(&size[b]))?;
        let width = (0..3).filter(|&i| i != along).map(|i| size[i]).fold(0., f64::max);
        Some(Self { axes, along, width })
    }
    fn axis(&self) -> DVec3 {
        self.axes.axes[self.along]
    }
    fn local(&self, p: DVec3) -> DVec3 {
        project(p - self.axes.origin, self.axes.axes)
    }
    fn station(&self, p: DVec3) -> f64 {
        self.local(p)[self.along]
    }
    fn section(&self) -> [f64; 2] {
        let size = self.axes.bounds.1 - self.axes.bounds.0;
        let mut sides: Vec<f64> = (0..3).filter(|&i| i != self.along).map(|i| size[i]).collect();
        sides.sort_by(f64::total_cmp);
        [sides[0], sides[1]]
    }
    /// Places along the timber where something happens, in order.
    fn stations(&self) -> Vec<f64> {
        let mut all: Vec<f64> = self.axes.points.iter().map(|&p| project(p, self.axes.axes)[self.along]).collect();
        all.sort_by(f64::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < SAME);
        all
    }
    /// The place along the timber of the box where it meets another part.
    fn contact(&self, (lo, hi): (DVec3, DVec3)) -> [f64; 2] {
        let mut at = [f64::INFINITY, f64::NEG_INFINITY];
        for i in 0..8 {
            let corner = DVec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2]);
            let s = self.station(corner);
            at = [at[0].min(s), at[1].max(s)];
        }
        let (start, end) = (self.axes.bounds.0[self.along], self.axes.bounds.1[self.along]);
        [at[0].clamp(start, end), at[1].clamp(start, end)]
    }

    /// The stretches to draw. `anchors` are the places that must be seen;
    /// with `whole` every joint of the timber is. `stub` is the plain wood
    /// left beside a joint.
    fn pieces(&self, anchors: &[[f64; 2]], whole: bool, stub: f64) -> Vec<Piece> {
        let (start, end) = (self.axes.bounds.0[self.along], self.axes.bounds.1[self.along]);
        let stations = self.stations();
        // Where no joint may be cut through: corners, and the contacts.
        let mut busy: Vec<[f64; 2]> = stations.iter().map(|&s| [s, s]).chain(anchors.iter().copied()).collect();
        busy.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut joints: Vec<[f64; 2]> = Vec::new();
        for b in busy {
            match joints.last_mut() {
                Some(last) if b[0] - last[1] < stub * 2.5 => last[1] = last[1].max(b[1]),
                _ => joints.push(b),
            }
        }
        if !whole {
            joints.retain(|j| anchors.iter().any(|a| a[0] <= j[1] + SAME && a[1] >= j[0] - SAME));
        }
        let mut pieces: Vec<Piece> = Vec::new();
        for [lo, hi] in joints {
            let broken = [lo > start + SAME, hi < end - SAME];
            let lo = if broken[0] { lo - stub } else { start };
            let hi = if broken[1] { hi + stub } else { end };
            let shift = pieces.last().map_or(0., |before| before.hi + before.shift + stub * 0.5 - lo);
            pieces.push(Piece { lo, hi, broken, shift });
        }
        pieces
    }
}

/// The object's own faces and edges as a model with just that object.
fn extract(source: &Model, id: u64) -> Model {
    let mut model = Model { next_id: source.next_id, ..Default::default() };
    let object = &source.objects[&id];
    let mut entities = BTreeSet::new();
    for entity in &object.entities {
        if let Some(face) = source.faces.get(entity) {
            model.faces.insert(*entity, face.clone());
        } else if let Some(edge) = source.edges.get(entity) {
            model.edges.insert(*entity, edge.clone());
        } else {
            continue;
        }
        entities.insert(*entity);
    }
    let used: BTreeSet<u64> = model.faces.values().flat_map(|f| f.vertices.iter().chain(f.holes.iter().flatten()))
        .copied().chain(model.edges.values().flat_map(|e| [e.a, e.b])).collect();
    for vertex in used {
        model.vertices.insert(vertex, source.vertices[&vertex].clone());
    }
    model.objects.insert(id, Object { entities, definition_entities: BTreeMap::new(), ..object.clone() });
    model
}

fn translate(model: &mut Model, by: DVec3) {
    for vertex in model.vertices.values_mut() {
        vertex.position += by;
    }
}

/// A closed prism over an outline, `depth` along its normal.
fn prism(outline: &[DVec3], depth: DVec3) -> Model {
    let mut model = Model::default();
    let n = outline.len() as u64;
    for (i, &position) in outline.iter().chain(outline.iter()).enumerate() {
        let id = i as u64 + 1;
        let position = if id > n { position + depth } else { position };
        model.vertices.insert(id, Vertex { id, position });
    }
    let mut next = 2 * n + 1;
    let mut face = |vertices: Vec<u64>| {
        model.faces.insert(next, Face { id: next, vertices, holes: vec![] });
        next += 1;
    };
    face((1..=n).rev().collect());
    face((n + 1..=2 * n).collect());
    for i in 1..=n {
        let j = i % n + 1;
        face(vec![i, j, n + j, n + i]);
    }
    let mut pairs = BTreeSet::new();
    for face in model.faces.values() {
        for (i, &a) in face.vertices.iter().enumerate() {
            let b = face.vertices[(i + 1) % face.vertices.len()];
            pairs.insert((a.min(b), a.max(b)));
        }
    }
    for (a, b) in pairs {
        model.edges.insert(next, Edge { id: next, a, b });
        next += 1;
    }
    model.next_id = next;
    model
}

/// The drawn stretches of a timber as one object, each moved by its shift.
fn shorten(source: &Model, id: u64, timber: &Timber, pieces: &[Piece]) -> Result<Model, &'static str> {
    let whole = extract(source, id);
    if let [Piece { broken: [false, false], .. }] = pieces {
        return Ok(whole);
    }
    let axes = timber.axes.axes;
    // The zig-zag runs up a lying timber, and across the front of a standing one.
    let (u, v) = {
        let sides: Vec<usize> = (0..3).filter(|&i| i != timber.along).collect();
        let rank = |i: usize| axes[i].z.abs() * 2. + axes[i].x.abs();
        if rank(sides[0]) >= rank(sides[1]) { (sides[0], sides[1]) } else { (sides[1], sides[0]) }
    };
    let (lo, hi) = timber.axes.bounds;
    let margin = timber.width * 0.2;
    let world = |along: f64, across: f64, deep: f64| {
        timber.axes.origin + axes[timber.along] * along + axes[u] * across + axes[v] * deep
    };
    let tooth = timber.width * 0.12;
    // Across the section, the line of a break around its place.
    let zigzag = |at: f64| -> Vec<(f64, f64)> {
        let size = hi[u] - lo[u];
        [(-margin / size, 0.), (0.38, 0.), (0.46, 1.), (0.54, -1.), (0.62, 0.), (1. + margin / size, 0.)]
            .map(|(across, along)| (at + along * tooth, lo[u] + across * size)).to_vec()
    };
    let mut keepers = Vec::new();
    for piece in pieces {
        let edge = |at: f64, broken: bool, out: f64| {
            if broken { zigzag(at) } else { vec![(at + out, lo[u] - margin), (at + out, hi[u] + margin)] }
        };
        let mut outline = edge(piece.lo, piece.broken[0], -margin);
        outline.extend(edge(piece.hi, piece.broken[1], margin).into_iter().rev());
        let points: Vec<DVec3> = outline.iter().map(|&(s, c)| world(s, c, lo[v] - margin)).collect();
        keepers.push(prism(&points, axes[v] * (hi[v] - lo[v] + 2. * margin)));
    }
    let models: Vec<&Model> = std::iter::once(&whole).chain(&keepers).collect();
    let frame = solids::Frame::new(&models)?;
    let body = solids::import(&whole, frame)?;
    let mut surfaces = Vec::new();
    for (piece, keeper) in pieces.iter().zip(&keepers) {
        let cut = csg::apply(body.clone(), solids::import(keeper, frame)?, csg::Boolean::Intersect, frame.epsilon)?;
        let shift = frame.local(timber.axis() * piece.shift) - frame.local(DVec3::ZERO);
        surfaces.extend(cut.into_iter().filter_map(|polygon| {
            csg::Polygon::new(polygon.vertices.iter().map(|&p| p + shift).collect(), polygon.color, frame.epsilon)
        }));
    }
    let object = &whole.objects[&id];
    let mut model = Model { next_id: source.next_id, ..Default::default() };
    let made = solids::output(&mut model, surfaces, frame, &object.name, false, true)?
        .ok_or(tr!("drawings.explode_needs_parts"))?;
    let entities = model.objects.remove(&made).unwrap().entities;
    model.objects.insert(id, Object { entities, ..object.clone() });
    Ok(model)
}

fn bounds(model: &Model, id: u64) -> Option<(DVec3, DVec3)> {
    let mut points = model.objects[&id].entities.iter().flat_map(|e| {
        model.faces.get(e).into_iter().flat_map(|f| f.vertices.iter().copied())
            .chain(model.edges.get(e).into_iter().flat_map(|e| [e.a, e.b]))
    }).filter_map(|v| model.vertices.get(&v)).map(|v| v.position);
    let first = points.next()?;
    Some(points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

/// The box of the surface of `id` inside another box.
fn surface_in(model: &Model, id: u64, (lo, hi): (DVec3, DVec3)) -> Option<(DVec3, DVec3)> {
    let mut found: Option<(DVec3, DVec3)> = None;
    for face in model.objects[&id].entities.iter().filter_map(|e| model.faces.get(e)) {
        for triangle in model.face_triangles(face) {
            let mut polygon = triangle.to_vec();
            for axis in 0..3 {
                for (sign, limit) in [(1., hi[axis]), (-1., -lo[axis])] {
                    let depth = |p: DVec3| limit - sign * p[axis];
                    let mut kept = Vec::with_capacity(polygon.len() + 1);
                    for (i, &a) in polygon.iter().enumerate() {
                        let b = polygon[(i + 1) % polygon.len()];
                        let (da, db) = (depth(a), depth(b));
                        if da >= 0. {
                            kept.push(a);
                        }
                        if (da < 0.) != (db < 0.) {
                            kept.push(a + (b - a) * (da / (da - db)));
                        }
                    }
                    polygon = kept;
                }
            }
            for p in polygon {
                found = Some(found.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))));
            }
        }
    }
    found
}

/// Where two parts meet. The boxes around a brace and its post share far
/// more than the joint, so each part is measured inside the other's box.
fn meeting(model: &Model, boxes: &BTreeMap<u64, (DVec3, DVec3)>, a: u64, b: u64) -> (DVec3, DVec3) {
    let (lo, hi) = (boxes[&a].0.max(boxes[&b].0), boxes[&a].1.min(boxes[&b].1));
    let mut shared = (lo.min(hi), lo.max(hi));
    for id in [a, b] {
        let around = (shared.0 - DVec3::splat(TOUCHING), shared.1 + DVec3::splat(TOUCHING));
        if let Some((lo, hi)) = surface_in(model, id, around) {
            shared = (lo, hi);
        }
    }
    shared
}

/// Pegs and dowels: round, and thin beside the timber. Their holes stay.
fn is_peg(model: &Model, id: u64, timber: &Timber) -> bool {
    let Some(part) = Timber::new(model, id) else { return false };
    let axis = part.axis();
    let sides = model.objects[&id].entities.iter().filter_map(|e| model.faces.get(e))
        .filter_map(|f| crate::faces::plane(model, &f.vertices))
        .filter(|plane| plane.normal.dot(axis).abs() < 0.3)
        .count();
    sides >= 6 && part.width <= timber.width / 3.
}

/// The visible parts that touch `id`, without pegs.
fn touching(model: &Model, boxes: &BTreeMap<u64, (DVec3, DVec3)>, id: u64, timber: &Timber) -> Vec<u64> {
    let Ok(solid) = PartSolid::new(model, id) else { return Vec::new() };
    let near: Vec<u64> = boxes.iter()
        .filter(|(other, b)| **other != id && box_distance(**b, boxes[&id]) <= TOUCHING)
        .map(|(other, _)| *other).collect();
    crate::parallel::map_parallel(&near, |&other| {
        !is_peg(model, other, timber) && PartSolid::new(model, other).is_ok_and(|part| {
            part.distance_to(&solid, TOUCHING, TOUCHING) <= TOUCHING || matches!(part.shared_with(&solid), Ok(Some(_)))
        })
    }).into_iter().zip(near).filter_map(|(touches, id)| touches.then_some(id)).collect()
}

fn visible_boxes(model: &Model) -> BTreeMap<u64, (DVec3, DVec3)> {
    let hidden = model.hidden_entities();
    model.objects.keys()
        .filter(|id| !hidden.contains(id) && model.is_board_object(**id))
        .filter_map(|&id| Some((id, bounds(model, id)?)))
        .collect()
}

/// A part in its place on the drawing.
struct Placed {
    id: u64,
    parent: Option<u64>,
    model: Model,
    solid: PartSolid,
    timber: Timber,
    pieces: Vec<Piece>,
    /// The places along it where it meets shown parts.
    anchors: Vec<[f64; 2]>,
    /// From the building to the drawing, before the shifts of the pieces.
    offset: DVec3,
    way: DVec3,
    free: bool,
}
impl Placed {
    /// How far the wood at a place in the building has moved.
    fn moved(&self, at: f64) -> DVec3 {
        let piece = self.pieces.iter().min_by(|a, b| {
            let away = |p: &Piece| (p.lo - at).max(at - p.hi).max(0.);
            away(a).total_cmp(&away(b))
        });
        self.offset + self.timber.axis() * piece.map_or(0., |p| p.shift)
    }
}

/// The straight way out of `part` from `held`, and whether it is free.
fn way_out(part: &PartSolid, held: &PartSolid, axes: impl Iterator<Item = DVec3>, own: DVec3, from: DVec3, reach: f64) -> (DVec3, bool) {
    let outward = ((part.lo + part.hi) * 0.5 - from).normalize_or_zero();
    let mut ways: Vec<(DVec3, f64)> = Vec::new();
    for axis in axes.flat_map(|a| [a, -a]) {
        if ways.iter().all(|(w, _)| w.dot(axis) < 0.999) {
            let along_itself = if own.dot(axis).abs() > 0.999 { 0.1 } else { 0. };
            ways.push((axis, axis.dot(outward) + along_itself));
        }
    }
    ways.sort_by(|a, b| b.1.total_cmp(&a.1));
    let free = ways.iter().find(|(way, _)| {
        [0.004, 0.015, 0.04, 0.08, 0.15, 0.25, 0.4, 0.6, 0.85, 1.1, 1.5, 2., 2.6].iter().all(|step| {
            part.translated(*way * reach * *step).shared_with(held)
                .is_ok_and(|shared| shared.is_none_or(|s| s.thickness <= TOUCHING))
        })
    });
    free.or(ways.first()).map_or((DVec3::Z, false), |(way, _)| (*way, free.is_some()))
}

/// The outline of a part on paper, as corners in order around it.
fn outline(model: &Model, view: [DVec3; 2]) -> Vec<DVec2> {
    let mut points: Vec<DVec2> = model.vertices.values()
        .map(|v| DVec2::new(v.position.dot(view[0]), v.position.dot(view[1]))).collect();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut hull: Vec<DVec2> = Vec::new();
        for p in points {
            while let [.., a, b] = hull[..] && (b - a).perp_dot(p - b) <= 0. {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        hull
    };
    let mut hull = half(&mut points.iter().copied());
    hull.extend(half(&mut points.iter().rev().copied()));
    hull
}

fn outlines_cross(a: &[DVec2], b: &[DVec2], moved: DVec2) -> bool {
    let apart = |a: &[DVec2], b: &[DVec2], moved: DVec2| (0..a.len()).any(|i| {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        b.iter().all(|&c| (q - p).perp_dot(c + moved - p) <= 1e-9)
    });
    !apart(a, b, -moved) && !apart(b, a, moved)
}

/// How far to move along `way` to stand clear of everything placed, in space
/// and, as far as a few widths allow, on paper.
fn clearance(
    part: &PartSolid, way: DVec3, placed: &[(&PartSolid, f64)], step: f64,
    paper: (&[DVec2], DVec2, &[Vec<DVec2>]),
) -> f64 {
    let (shape, paper_way, others) = paper;
    let mut moved = 0.;
    for _ in 0..400 {
        let here = part.translated(way * moved);
        let mut need: f64 = 0.;
        if moved < step * 40. && others.iter().any(|other| outlines_cross(shape, other, paper_way * moved)) {
            need = step;
        }
        for (other, gap) in placed {
            if box_distance((here.lo, here.hi), (other.lo, other.hi)) >= *gap {
                continue;
            }
            let inside = here.shared_with(other).is_ok_and(|s| s.is_some_and(|s| s.thickness > TOUCHING));
            need = need.max(if inside { step } else {
                let distance = here.distance_to(other, 0., *gap);
                if distance < *gap - 1e-6 { (*gap - distance).max(step * 0.1) } else { 0. }
            });
        }
        if need == 0. {
            break;
        }
        moved += need;
    }
    moved
}

impl Model {
    /// The parts a joint sheet of `id` can show: those that touch the timber,
    /// and those that touch a part already shown. `self` has its joints cut.
    pub fn joint_neighbours(&self, id: u64, sheet: &JointSheet) -> Vec<Neighbour> {
        let boxes = visible_boxes(self);
        if !boxes.contains_key(&id) {
            return Vec::new();
        }
        let Some(timber) = Timber::new(self, id) else { return Vec::new() };
        let direct = touching(self, &boxes, id, &timber);
        let mut found: BTreeMap<u64, bool> = direct.iter().map(|&d| (d, true)).collect();
        let mut queue: Vec<u64> = direct.into_iter().filter(|d| !sheet.left_out.contains(d)).collect();
        while let Some(shown) = queue.pop() {
            for next in touching(self, &boxes, shown, &timber) {
                if next != id && !found.contains_key(&next) {
                    found.insert(next, false);
                    if sheet.added.contains(&next) {
                        queue.push(next);
                    }
                }
            }
        }
        found.into_iter().map(|(id, direct)| Neighbour {
            id,
            direct,
            shown: if direct { !sheet.left_out.contains(&id) } else { sheet.added.contains(&id) },
        }).collect()
    }

    /// Draws the joints of `id`. `self` has its joints cut and is not changed.
    pub fn joint_drawing(&self, id: u64, sheet: &JointSheet) -> Result<JointDrawing, &'static str> {
        let boxes = visible_boxes(self);
        if !boxes.contains_key(&id) {
            return Err(tr!("drawings.missing"));
        }
        let timber = Timber::new(self, id).ok_or(tr!("drawings.missing"))?;
        let neighbours = self.joint_neighbours(id, sheet);
        let mut waiting: Vec<u64> = neighbours.iter().filter(|n| n.shown).map(|n| n.id).collect();
        if waiting.is_empty() {
            return Err(tr!("drawings.joint_needs_parts"));
        }
        // Who holds whom: the timber itself where it can, else the first shown part.
        let mut tree: Vec<(u64, Option<u64>)> = vec![(id, None)];
        let mut next = 0;
        while next < tree.len() {
            let holder = tree[next].0;
            let touches: BTreeSet<u64> = touching(self, &boxes, holder, &timber).into_iter().collect();
            waiting.retain(|part| {
                let held = touches.contains(part);
                if held { tree.push((*part, Some(holder))); }
                !held
            });
            next += 1;
        }
        let turn = quarter_turn(&self.objects[&id]);
        let view = turn.transpose() * VIEWER;
        let right = DVec3::Z.cross(view).normalize();
        let view = [right, view.cross(right).normalize()];
        let gap = timber.width * 0.9;
        let mut placed: Vec<Placed> = Vec::new();
        for &(part, parent) in &tree {
            let shape = Timber::new(self, part).ok_or(tr!("drawings.missing"))?;
            let anchors: Vec<[f64; 2]> = tree.iter()
                .filter(|(other, holder)| Some(*other) == parent || *holder == Some(part))
                .map(|(other, _)| shape.contact(meeting(self, &boxes, part, *other)))
                .collect();
            let stub = shape.width.max(timber.width * 0.6) * 0.75;
            let mut pieces = shape.pieces(&anchors, part == id, stub);
            // The stretch at the holder stays in place; others close up to it.
            if let Some(parent) = parent {
                let at = shape.contact(meeting(self, &boxes, part, parent));
                let middle = (at[0] + at[1]) * 0.5;
                let base = pieces.iter().find(|p| p.lo <= middle && middle <= p.hi).map_or(0., |p| p.shift);
                pieces.iter_mut().for_each(|p| p.shift -= base);
            }
            // A part that is no clean solid is drawn whole.
            let (mut model, pieces) = match shorten(self, part, &shape, &pieces) {
                Ok(model) => (model, pieces),
                Err(_) => (extract(self, part), Vec::new()),
            };
            let mut solid = PartSolid::new(&model, part)?;
            let (mut offset, mut way, mut free, mut holder) = (DVec3::ZERO, DVec3::ZERO, true, parent);
            if let Some(parent) = parent {
                let out = |holder: &Placed, solid: &PartSolid| {
                    let met = meeting(self, &boxes, part, holder.id);
                    let middle = (met.0 + met.1) * 0.5;
                    let base = holder.moved(holder.timber.station(middle));
                    let part = solid.translated(base);
                    let axes = shape.axes.axes.into_iter().chain(holder.timber.axes.axes).chain([DVec3::X, DVec3::Y, DVec3::Z]);
                    let (way, free) = way_out(&part, &holder.solid, axes, shape.axis(), middle + base, timber.width.max(shape.width));
                    (base, way, free)
                };
                let held = placed.iter().find(|p| p.id == parent).unwrap();
                let mut base;
                (base, way, free) = out(held, &solid);
                // Parts that leave together, such as two sills under a post,
                // would push each other away; the later one leaves the earlier.
                let sibling = placed.iter().find(|p| {
                    p.parent == Some(parent) && p.way.dot(way) > 0.999
                        && box_distance(boxes[&p.id], boxes[&part]) <= TOUCHING
                        && matches!((PartSolid::new(self, p.id), PartSolid::new(self, part)),
                            (Ok(a), Ok(b)) if a.distance_to(&b, TOUCHING, TOUCHING) <= TOUCHING)
                });
                if let Some(sibling) = sibling {
                    let other = out(sibling, &solid);
                    // Never back through the timber that holds both.
                    if other.2 && other.1.dot(way) > -0.01 {
                        (base, way, free) = other;
                        holder = Some(sibling.id);
                    }
                }
                let here = solid.translated(base);
                let others: Vec<(&PartSolid, f64)> = placed.iter()
                    .map(|p| (&p.solid, if Some(p.id) == holder { gap } else { gap * 0.4 })).collect();
                let mut shape = model.clone();
                translate(&mut shape, base);
                let outlines: Vec<Vec<DVec2>> = placed.iter().map(|p| outline(&p.model, view)).collect();
                let paper_way = DVec2::new(way.dot(view[0]), way.dot(view[1]));
                offset = base + way * clearance(&here, way, &others, timber.width * 0.1,
                    (&outline(&shape, view), paper_way, &outlines));
                solid = solid.translated(offset);
                translate(&mut model, offset);
            }
            placed.push(Placed { id: part, parent: holder, model, solid, timber: shape, pieces, anchors, offset, way, free });
        }

        let mut out = JointDrawing {
            model: Model {
                stock_materials: self.stock_materials.clone(),
                next_id: self.next_id,
                ..Default::default()
            },
            parts: BTreeMap::new(),
            measures: Vec::new(),
        };
        for part in placed {
            for measure in measures(&self.objects[&part.id], &part) {
                out.measures.push(Measure {
                    edges: measure.edges.iter().map(|edge| edge.map(|p| turn * p)).collect(),
                    ..measure
                });
            }
            out.parts.insert(part.id, JointPart {
                section: part.timber.section(),
                shortened: part.pieces.iter().any(|p| p.broken != [false, false]),
                free: part.free,
            });
            out.add(part.model, turn);
        }
        Ok(out)
    }
}

impl JointDrawing {
    /// Adds a part under new ids, keeping the id of its object.
    fn add(&mut self, part: Model, turn: glam::DMat3) {
        // A part with shortened stretches has new ids that start where the
        // project ends, and so does every other one.
        let model = &mut self.model;
        let mut ids: BTreeMap<u64, u64> = BTreeMap::new();
        for id in part.vertices.keys().chain(part.edges.keys()).chain(part.faces.keys()) {
            let new = model.id();
            ids.insert(*id, new);
        }
        for (id, vertex) in part.vertices {
            model.vertices.insert(ids[&id], Vertex { id: ids[&id], position: turn * vertex.position });
        }
        for (id, edge) in part.edges {
            model.edges.insert(ids[&id], Edge { id: ids[&id], a: ids[&edge.a], b: ids[&edge.b] });
        }
        for (id, face) in part.faces {
            let ring = |ring: Vec<u64>| ring.into_iter().map(|v| ids[&v]).collect::<Vec<_>>();
            model.faces.insert(ids[&id], Face {
                id: ids[&id],
                vertices: ring(face.vertices),
                holes: face.holes.into_iter().map(ring).collect(),
            });
        }
        for (id, object) in part.objects {
            let entities = object.entities.iter().map(|e| ids[e]).collect();
            model.objects.insert(id, Object { entities, transform: Some(InstanceTransform::default()), ..object });
        }
    }
}

fn reference_directions(object: &Object) -> Vec<DVec3> {
    let linear = object.transform.unwrap_or_default().linear();
    [object.reference_faces.primary, object.reference_faces.secondary].into_iter().flatten()
        .filter_map(|d| (linear * d).try_normalize()).collect()
}

/// Turns the drawing so that the faces the timber is laid out from look at
/// the viewer of the isometric view, who stands at -x, -y.
fn quarter_turn(object: &Object) -> glam::DMat3 {
    let faces = reference_directions(object);
    let turns = [0., 1., 2., 3.].map(|n: f64| glam::DMat3::from_rotation_z(n * std::f64::consts::FRAC_PI_2));
    let seen = |turn: &glam::DMat3| faces.iter().map(|&f| (*turn * f).dot(VIEWER).min(0.5)).sum::<f64>();
    let mut best = turns[0];
    for turn in turns {
        if seen(&turn) > seen(&best) + 1e-6 {
            best = turn;
        }
    }
    best
}
/// Where the isometric view looks from.
const VIEWER: DVec3 = DVec3::new(-1., -1., 1.);

/// Joint measurements at the timber's own ends that are drawn: from the tip
/// inwards, each step where the section grows.
fn measures(object: &Object, part: &Placed) -> Vec<Measure> {
    let (timber, along) = (&part.timber, part.timber.along);
    let (full_lo, full_hi) = timber.axes.bounds;
    let sides: [usize; 2] = [(along + 1) % 3, (along + 2) % 3];
    let references: Vec<DVec3> = reference_directions(object).into_iter().map(|d| project(d, timber.axes.axes)).collect();
    let points: Vec<DVec3> = timber.axes.points.iter().map(|&p| project(p, timber.axes.axes)).collect();
    let mut out = Vec::new();
    let mut add = |a: DVec3, axis: usize, to: f64, box_lo: DVec3, box_hi: DVec3, moved: DVec3| {
        if (a[axis] - to).abs() < 0.0005 {
            return;
        }
        // The same length shows along up to four parallel edges of the joint.
        let others: Vec<usize> = (0..3).filter(|&i| i != axis && i != along).collect();
        let mut edges = Vec::new();
        for corner in 0..1usize << others.len() {
            let mut p = a;
            for (bit, &i) in others.iter().enumerate() {
                p[i] = if corner >> bit & 1 == 1 { box_hi[i] } else { box_lo[i] };
            }
            let mut q = p;
            q[axis] = to;
            let world = |p: DVec3| timber.axes.origin + moved
                + timber.axes.axes[0] * p.x + timber.axes.axes[1] * p.y + timber.axes.axes[2] * p.z;
            edges.push([world(p), world(q)]);
        }
        out.push(Measure { part: part.id, edges });
    };
    for end in [0, 1] {
        let piece = if end == 0 { part.pieces.first() } else { part.pieces.last() };
        let Some(piece) = piece.filter(|p| !p.broken[end]) else { continue };
        let moved = part.offset + timber.axis() * piece.shift;
        let sign = if end == 0 { 1. } else { -1. };
        let tip = if end == 0 { full_lo[along] } else { full_hi[along] };
        // Distance from the tip, for the corners of this stretch.
        let depth = |p: &DVec3| (p[along] - tip) * sign;
        let limit = piece.hi - piece.lo;
        let corners: Vec<DVec3> = points.iter().copied().filter(|p| depth(p) <= limit + SAME).collect();
        let bounds_at = |from: f64, to: f64| corners.iter().filter(|p| depth(p) >= from - SAME && depth(p) <= to + SAME)
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), &p| (lo.min(p), hi.max(p)));
        let (mut lo, mut hi) = bounds_at(0., 0.);
        // A tip that runs out in an edge, as on a brace, has no section.
        if sides.iter().any(|&i| hi[i] - lo[i] < 0.001) {
            continue;
        }
        let mut from = 0.;
        let mut first = true;
        for _ in 0..4 {
            let outside = |p: &DVec3| sides.iter().any(|&i| p[i] < lo[i] - 0.0005 || p[i] > hi[i] + 0.0005);
            let Some(next) = corners.iter().filter(|p| outside(p)).map(depth).min_by(f64::total_cmp) else { break };
            // A sloped shoulder starts where the smaller section ends.
            let start = corners.iter().filter(|p| !outside(p) && depth(p) > from + SAME && depth(p) <= next + SAME)
                .filter(|p| sides.iter().any(|&i| {
                    let grows = |low: bool| corners.iter().any(|q| (depth(q) - next).abs() < SAME
                        && if low { q[i] < lo[i] - 0.0005 } else { q[i] > hi[i] + 0.0005 });
                    (p[i] - lo[i]).abs() < 0.0005 && grows(true) || (p[i] - hi[i]).abs() < 0.0005 && grows(false)
                }))
                .map(depth).max_by(f64::total_cmp).unwrap_or(next);
            let at = |d: f64| tip + d * sign;
            let place = |d: f64| { let mut p = lo; p[along] = at(d); p };
            // A chamfered tip or a rafter's tail is no joint.
            let (near, far) = (at(from).min(at(start)), at(from).max(at(start)));
            if first && !part.anchors.iter().any(|a| a[0] < far - SAME && a[1] > near + SAME) {
                from = next;
                (lo, hi) = bounds_at(0., next);
                continue;
            }
            add(place(from), along, at(start), lo, hi, moved);
            for &i in &sides {
                let whole = lo[i] <= full_lo[i] + 0.0005 && hi[i] >= full_hi[i] - 0.0005;
                if !whole || first {
                    add(place(from), i, hi[i], lo, hi, moved);
                }
                // From the best face to the near side of a tenon.
                if first && let Some(face) = references.iter().find(|d| d[i].abs() > 0.99) {
                    let mut p = place(start);
                    let to = if face[i] < 0. { p[i] = full_lo[i]; lo[i] } else { p[i] = full_hi[i]; hi[i] };
                    add(p, i, to, lo, hi, moved);
                }
            }
            if first {
                for hole in peg_holes(part, along, sides) {
                    let d = depth(&hole);
                    if d > SAME && d < start - SAME {
                        let mut p = hole;
                        p[along] = at(start);
                        add(p, along, hole[along], hole, hole, moved);
                    }
                }
            }
            first = false;
            from = next;
            (lo, hi) = bounds_at(0., next);
            if sides.iter().all(|&i| lo[i] <= full_lo[i] + 0.0005 && hi[i] >= full_hi[i] - 0.0005) {
                break;
            }
        }
    }
    out
}

/// Centres of round holes through the sides, once per hole, in the timber's axes.
fn peg_holes(part: &Placed, along: usize, sides: [usize; 2]) -> Vec<DVec3> {
    let mut found: Vec<DVec3> = Vec::new();
    for face in part.model.faces.values() {
        for ring in face.holes.iter().filter(|ring| ring.len() >= 6) {
            let points: Vec<DVec3> = ring.iter().map(|v| part.timber.local(part.model.vertices[v].position - part.offset)).collect();
            // Cutting can add points along the sides of the ring, so their average is not its centre.
            let (lo, hi) = points.iter().fold((points[0], points[0]), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            let centre = (lo + hi) * 0.5;
            let radius = points.iter().map(|p| p.distance(centre)).fold(0., f64::max);
            if radius > 0.03 || points.iter().any(|p| p.distance(centre) < radius * 0.9) {
                continue;
            }
            // Undo the shift of the stretch the hole is in.
            let mut centre = centre;
            if let Some(piece) = part.pieces.iter().find(|p| centre[along] >= p.lo + p.shift && centre[along] <= p.hi + p.shift) {
                centre[along] -= piece.shift;
            }
            let same = |p: &DVec3| (p[along] - centre[along]).abs() < 0.0005
                && sides.iter().any(|&i| (p[i] - centre[i]).abs() < 0.0005);
            if !found.iter().any(same) {
                found.push(centre);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const INCH: f64 = 0.0254;

    /// A part from boxes of wood less boxes taken out, in inches.
    fn part(model: &mut Model, name: &str, wood: &[[[f64; 3]; 2]], out: &[[[f64; 3]; 2]]) -> u64 {
        let block = |[lo, hi]: [[f64; 3]; 2]| {
            let (lo, hi) = (DVec3::from(lo) * INCH, DVec3::from(hi) * INCH);
            prism(&[lo, DVec3::new(hi.x, lo.y, lo.z), DVec3::new(hi.x, hi.y, lo.z), DVec3::new(lo.x, hi.y, lo.z)], DVec3::Z * (hi.z - lo.z))
        };
        let models: Vec<Model> = wood.iter().chain(out).map(|b| block(*b)).collect();
        let frame = solids::Frame::new(&models.iter().collect::<Vec<_>>()).unwrap();
        let mut body = solids::import(&models[0], frame).unwrap();
        for (i, other) in models.iter().enumerate().skip(1) {
            let how = if i < wood.len() { csg::Boolean::Union } else { csg::Boolean::Difference };
            body = csg::apply(body, solids::import(other, frame).unwrap(), how, frame.epsilon).unwrap();
        }
        solids::output(model, body, frame, name, false, true).unwrap().unwrap()
    }

    struct Corner { model: Model, post: u64, plate: u64, girt: u64, peg: u64 }

    /// An 8x8 post: tenon into a plate at the top, a girt into its side.
    fn corner() -> Corner {
        let mut model = Model::default();
        let post = part(&mut model, "Post", &[[[0., 0., 0.], [8., 8., 109.]], [[2., 0., 109.], [4., 8., 113.]]], &[[[7., 2., 40.], [9., 4., 44.]]]);
        let plate = part(&mut model, "Plate", &[[[0., -100., 109.], [8., 200., 116.]]], &[[[2., 0., 108.], [4., 8., 113.]]]);
        let girt = part(&mut model, "Girt", &[[[8., 0., 40.], [90., 6., 44.]], [[7., 2., 40.], [8., 4., 44.]]], &[]);
        let ring: Vec<DVec3> = (0..8).map(|i| {
            let a = f64::from(i) * std::f64::consts::FRAC_PI_4;
            DVec3::new(8., 3. + 0.5 * a.cos(), 60. + 0.5 * a.sin()) * INCH
        }).collect();
        let peg_model = prism(&ring, DVec3::X * 3. * INCH);
        let frame = solids::Frame::new(&[&peg_model]).unwrap();
        let peg = solids::output(&mut model, solids::import(&peg_model, frame).unwrap(), frame, "Peg", false, true).unwrap().unwrap();
        Corner { model, post, plate, girt, peg }
    }

    fn size(model: &Model, id: u64) -> DVec3 {
        let (lo, hi) = bounds(model, id).unwrap();
        (hi - lo) / INCH
    }

    #[test]
    fn a_post_is_drawn_with_what_meets_it_and_nothing_else() {
        let c = corner();
        let before = c.model.clone();
        let drawing = c.model.joint_drawing(c.post, &JointSheet::default()).unwrap();
        assert_eq!(c.model, before, "the project keeps its timbers");
        assert_eq!(drawing.parts.keys().copied().collect::<Vec<_>>(), [c.post, c.plate, c.girt], "the peg {} is left out", c.peg);
        drawing.model.validate().unwrap();
        assert!(drawing.parts.values().all(|p| p.free && p.shortened));
        // The plate has been lifted off and the girt pulled out, each along its tenon.
        let at = |id| bounds(&drawing.model, id).unwrap();
        assert!(at(c.plate).0.z > at(c.post).1.z && at(c.girt).0.x > at(c.post).1.x);
        assert!((at(c.plate).0.x - at(c.post).0.x).abs() < 1e-9);
        // Sections are true; lengths are not, so they must be much shorter.
        let (plate, post) = (size(&drawing.model, c.plate), size(&drawing.model, c.post));
        assert!((plate.x - 8.).abs() < 1e-4 && (plate.z - 7.).abs() < 1e-4 && plate.y < 40., "{plate}");
        assert!((post.x - 8.).abs() < 1e-4 && post.z < 75., "{post}");
    }

    #[test]
    fn measures_come_from_the_tenon_and_the_best_faces() {
        let mut c = corner();
        let faces = &mut c.model.objects.get_mut(&c.post).unwrap().reference_faces;
        (faces.primary, faces.secondary) = (Some(DVec3::NEG_X), Some(DVec3::NEG_Y));
        let drawing = c.model.joint_drawing(c.post, &JointSheet::default()).unwrap();
        let mut found: Vec<f64> = drawing.measures.iter().filter(|m| m.part == c.post)
            .map(|m| (m.length() / INCH * 1000.).round() / 1000.).collect();
        found.sort_by(f64::total_cmp);
        // Distance from the best face, thickness, length and width of the tenon.
        assert_eq!(found, [2., 2., 4., 8.]);
        for measure in &drawing.measures {
            assert!(measure.edges.iter().all(|[a, b]| (a.distance(*b) - measure.length()).abs() < 1e-9));
            assert!(measure.length() < 9. * INCH, "nothing is measured across a break");
        }
    }

    #[test]
    fn parts_can_be_left_out_and_added() {
        let mut c = corner();
        let rafter = part(&mut c.model, "Rafter", &[[[0., 20., 116.], [8., 24., 200.]]], &[]);
        let mut sheet = JointSheet::default();
        let find = |sheet: &JointSheet, id| c.model.joint_neighbours(c.post, sheet).into_iter().find(|n| n.id == id).unwrap();
        assert_eq!(find(&sheet, rafter), Neighbour { id: rafter, shown: false, direct: false });
        sheet.show(&find(&sheet, rafter), true);
        sheet.show(&find(&sheet, c.girt), false);
        let drawing = c.model.joint_drawing(c.post, &sheet).unwrap();
        assert_eq!(drawing.parts.keys().copied().collect::<Vec<_>>(), [c.post, c.plate, rafter]);
        sheet.show(&find(&sheet, c.plate), false);
        assert!(c.model.joint_drawing(c.post, &sheet).is_err(), "nothing touches the post any more");
        c.model.hidden.insert(c.girt);
        assert!(c.model.joint_neighbours(c.post, &JointSheet::default()).iter().all(|n| n.id != c.girt));
        assert!(c.model.joint_drawing(u64::MAX, &sheet).is_err());
    }

    #[test]
    fn a_part_that_is_locked_in_says_so_and_a_short_one_stays_whole() {
        let mut model = Model::default();
        // A key inside a closed pocket.
        let block = part(&mut model, "Block", &[[[0., 0., 0.], [8., 8., 8.]]], &[[[2., 2., 2.], [6., 6., 6.]]]);
        let key = part(&mut model, "Key", &[[[2., 2., 2.], [6., 6., 6.]]], &[]);
        let drawing = model.joint_drawing(block, &JointSheet::default()).unwrap();
        assert!(!drawing.parts[&key].free);
        assert!(drawing.parts.values().all(|p| !p.shortened));
        assert!((size(&drawing.model, block) - DVec3::splat(8.)).abs().max_element() < 1e-6);
    }
}
