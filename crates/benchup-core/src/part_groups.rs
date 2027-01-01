//! Which parts are the same piece to make: the same shape when turned, with the
//! same faces to lay out from. Drawings and the cut list share this.
use crate::{
    DVec3, Model, Object,
    connections::ConnectionOperation,
    faces::canonical_ring,
    joinery::{GeometryEvaluation, JointSettings},
    router,
};
use glam::{DMat3, DQuat};
use std::collections::{BTreeMap, BTreeSet};

const TOLERANCE: f64 = crate::document::EPS;

#[derive(Default)]
pub struct PartGroups {
    representatives: BTreeMap<u64, u64>,
    quantities: BTreeMap<u64, usize>,
    /// The groups that are each other's mirror image.
    mirrors: BTreeMap<u64, u64>,
}

/// Sides are kept in each part's own frame, so a front and a back wall log can
/// name them differently while being the same piece to cut.
fn same_treatment(
    a: Option<&crate::surface_treatment::Settings>,
    b: Option<&crate::surface_treatment::Settings>,
) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return a == b };
    a.sides.len() == b.sides.len()
        && crate::surface_treatment::Settings { sides: b.sides.clone(), ..a.clone() } == *b
}

/// Pieces of one shape, and the pieces that are its mirror image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub ids: Vec<u64>,
    pub mirrored: Vec<u64>,
}

impl PartGroups {
    pub fn new(model: &Model, evaluated: Option<&GeometryEvaluation>) -> Self {
        let parents: BTreeMap<_, _> = model
            .objects
            .values()
            .flat_map(|object| object.entities.iter().map(move |&id| (id, object.id)))
            .collect();
        let mut joints = BTreeMap::<_, Vec<_>>::new();
        for connection in model.connections.values() {
            if let ConnectionOperation::Joinery(settings) = &connection.operation {
                for member in connection.members {
                    joints.entry(member).or_default().push(settings);
                }
            }
        }
        // A failed operation has no reliable finished geometry to compare.
        let failed: BTreeSet<_> = evaluated
            .into_iter()
            .flat_map(|result| &result.errors)
            .flat_map(|(id, _)| {
                model
                    .connections
                    .get(id)
                    .map(|joint| joint.members)
                    .into_iter()
                    .flatten()
                    .chain(parents.get(id).copied())
            })
            .collect();
        // Asking the model entity by entity searches every group each time.
        let hidden = model.hidden_entities();
        let finished_hidden = evaluated.map(|result| result.model.hidden_entities());
        let mut groups = Self::default();
        let mut buckets = BTreeMap::<_, Vec<(u64, Part<'_>)>>::new();
        // Parts with reference faces come first: an unmarked part can be laid
        // out either way, so it joins a marked one and never the reverse.
        let marked = |object: &Object| {
            let faces = object.reference_faces;
            usize::from(faces.primary.is_some()) + usize::from(faces.secondary.is_some())
        };
        let mut objects: Vec<_> = model.objects.iter().collect();
        objects.sort_by_key(|(_, object)| std::cmp::Reverse(marked(object)));
        for (&id, object) in objects {
            if failed.contains(&id)
                || hidden.contains(&id)
                || object.entities.iter().any(|entity| {
                    !model.edges.contains_key(entity) && !model.faces.contains_key(entity)
                })
            {
                continue;
            }
            let stock = Shape::new(model, object, &hidden, false);
            let Some(center) = stock.center() else {
                continue;
            };
            let ancestors = std::iter::successors(Some(id), |id| parents.get(id).copied())
                .map(|id| &model.objects[&id]);
            let material = ancestors.clone().find_map(|object| {
                model
                    .object_stock_material(object)
                    .map(|stock| (object.stock_material_id, stock))
            });
            let grain = ancestors.clone().find_map(Object::world_grain_axis);
            let treatment = ancestors
                .clone()
                .find_map(Object::surface_treatment_override);
            let finished = evaluated.and_then(|result| {
                let object = result.model.objects.get(&id)?;
                Some(Shape::new(&result.model, object, finished_hidden.as_ref()?, true))
            });
            let bucket = buckets
                .entry((stock.size(), finished.as_ref().map(Shape::size), material))
                .or_default();
            let part = Part {
                stock,
                finished,
                center,
                grain,
                joints: joints.remove(&id).unwrap_or_default(),
                references: reference_directions(object),
            };
            let equivalent = bucket.iter().find(|(other, candidate)| {
                let other_treatment =
                    std::iter::successors(Some(*other), |id| parents.get(id).copied())
                        .find_map(|id| model.objects[&id].surface_treatment_override());
                same_treatment(treatment, other_treatment) && part.matches(candidate)
            });
            let representative = if let Some((representative, _)) = equivalent {
                *representative
            } else {
                bucket.push((id, part));
                id
            };
            groups.representatives.insert(id, representative);
            *groups.quantities.entry(representative).or_default() += 1;
        }
        for bucket in buckets.values() {
            for (i, (a, part)) in bucket.iter().enumerate() {
                if groups.mirrors.contains_key(a) || i + 1 == bucket.len() {
                    continue;
                }
                let mirrored = part.mirrored();
                let twin = bucket[i + 1..].iter()
                    .find(|(b, other)| !groups.mirrors.contains_key(b) && mirrored.matches(other));
                if let Some((b, _)) = twin {
                    groups.mirrors.extend([(*a, *b), (*b, *a)]);
                }
            }
        }
        groups
    }

    pub fn representative(&self, id: u64) -> u64 {
        self.representatives.get(&id).copied().unwrap_or(id)
    }

    /// How many pieces are the mirror image of this one.
    pub fn mirrored(&self, id: u64) -> usize {
        self.mirrors.get(&self.representative(id)).map_or(0, |twin| self.quantity(*twin))
    }

    /// The different shapes among `ids`, each with its mirror images among them.
    pub fn kinds(&self, ids: impl IntoIterator<Item = u64>) -> Vec<Kind> {
        let mut kinds: Vec<(u64, Kind)> = Vec::new();
        for id in ids {
            let shape = self.representative(id);
            let twin = self.mirrors.get(&shape);
            if let Some((_, kind)) = kinds.iter_mut().find(|(first, _)| *first == shape) {
                kind.ids.push(id);
            } else if let Some((_, kind)) = kinds.iter_mut().find(|(first, _)| Some(first) == twin) {
                kind.mirrored.push(id);
            } else {
                kinds.push((shape, Kind { ids: vec![id], mirrored: Vec::new() }));
            }
        }
        kinds.into_iter().map(|(_, kind)| kind).collect()
    }

    pub fn quantity(&self, id: u64) -> usize {
        self.quantities
            .get(&self.representative(id))
            .copied()
            .unwrap_or(1)
    }
}

struct Part<'a> {
    stock: Shape,
    finished: Option<Shape>,
    center: DVec3,
    grain: Option<DVec3>,
    joints: Vec<&'a JointSettings>,
    /// World directions of the faces the part is laid out from. Which of the
    /// two is called primary does not change the piece.
    references: Vec<DVec3>,
}

fn reference_directions(object: &Object) -> Vec<DVec3> {
    let to_world = object.transform.unwrap_or_default().linear().inverse().transpose();
    [object.reference_faces.primary, object.reference_faces.secondary]
        .into_iter()
        .flatten()
        .filter_map(|side| (to_world * side).try_normalize())
        .collect()
}

impl Part<'_> {
    /// Every point through the origin: a mirror image, turned half round.
    fn mirrored(&self) -> Self {
        Self {
            stock: self.stock.mirrored(),
            finished: self.finished.as_ref().map(Shape::mirrored),
            center: -self.center,
            grain: self.grain,
            joints: self.joints.clone(),
            references: self.references.iter().map(|side| -*side).collect(),
        }
    }

    fn matches(&self, other: &Self) -> bool {
        if (self.stock.longest - other.stock.longest).abs() > TOLERANCE
            || self.joints.len() != other.joints.len()
        {
            return false;
        }
        let mut joints = other.joints.clone();
        for settings in &self.joints {
            let Some(i) = joints.iter().position(|other| settings == other) else {
                return false;
            };
            joints.swap_remove(i);
        }
        let matches = |rotation: DMat3| {
            let move_point = |point| other.center + rotation * (point - self.center);
            match (self.grain, other.grain) {
                (Some(a), Some(b)) if (rotation * a).cross(b).length() <= TOLERANCE => {}
                (None, None) => {}
                _ => return false,
            }
            // Turned right, the piece must be laid out from the same faces.
            let (few, many, turn) = if self.references.len() <= other.references.len() {
                (&self.references, &other.references, rotation)
            } else {
                (&other.references, &self.references, rotation.transpose())
            };
            if !few.iter().all(|side| many.iter().any(|other| (turn * *side).distance(*other) < 0.01)) {
                return false;
            }
            self.stock.matches(&other.stock, move_point)
                && self
                    .finished
                    .as_ref()
                    .zip(other.finished.as_ref())
                    .is_none_or(|(a, b)| a.matches(b, move_point))
        };
        if matches(DMat3::IDENTITY) {
            return true;
        }
        // A longest edge gives a stable axis. Try its possible counterparts
        // in the other part, then use a point away from that axis to fix roll.
        let Some([a, b]) = self
            .stock
            .segments()
            .max_by(|[a, b], [c, d]| a.distance_squared(*b).total_cmp(&c.distance_squared(*d)))
        else {
            return false;
        };
        let length = a.distance(b);
        let Some(x) = (b - a).try_normalize() else {
            return false;
        };
        let perpendicular = |point: DVec3, origin: DVec3, axis: DVec3| {
            let offset = point - origin;
            offset - axis * offset.dot(axis)
        };
        let point = self
            .stock
            .vertices
            .iter()
            .map(|&(_, point)| point)
            .max_by(|p, q| {
                perpendicular(*p, a, x)
                    .length_squared()
                    .total_cmp(&perpendicular(*q, a, x).length_squared())
            })
            .unwrap();
        let y = perpendicular(point, a, x);
        let radius = y.length();
        let along = (point - a).dot(x);
        other
            .stock
            .segments()
            .filter(|[c, d]| (c.distance(*d) - length).abs() <= TOLERANCE)
            .flat_map(|[c, d]| [[c, d], [d, c]])
            .any(|[c, d]| {
                let direction = (d - c).normalize();
                if radius <= TOLERANCE {
                    return matches(DMat3::from_quat(DQuat::from_rotation_arc(x, direction)));
                }
                let y = y / radius;
                let from = DMat3::from_cols(x, y, x.cross(y));
                other.stock.vertices.iter().any(|&(_, point)| {
                    if ((point - c).dot(direction) - along).abs() > TOLERANCE {
                        return false;
                    }
                    let offset = perpendicular(point, c, direction);
                    if (offset.length() - radius).abs() > TOLERANCE {
                        return false;
                    }
                    let roll = offset.normalize();
                    let to = DMat3::from_cols(direction, roll, direction.cross(roll));
                    matches(to * from.transpose())
                })
            })
    }
}

type EdgeKey = [u64; 2];
type FaceKey = (Vec<u64>, Vec<Vec<u64>>);

struct Shape {
    // Sorted by x for a bounded search when matching vertices across instances.
    vertices: Vec<(u64, DVec3)>,
    points: BTreeMap<u64, DVec3>,
    edges: BTreeMap<EdgeKey, (bool, Option<router::Settings>)>,
    faces: BTreeMap<FaceKey, (bool, Option<[u8; 3]>)>,
    longest: f64,
}

impl Shape {
    fn mirrored(&self) -> Self {
        let points: BTreeMap<_, _> = self.points.iter().map(|(&id, &point)| (id, -point)).collect();
        Self {
            vertices: self.vertices.iter().rev().map(|&(id, point)| (id, -point)).collect(),
            points,
            edges: self.edges.clone(),
            faces: self.faces.clone(),
            longest: self.longest,
        }
    }

    fn new(model: &Model, object: &Object, hidden: &BTreeSet<u64>, finished: bool) -> Self {
        let mut shape = Self {
            vertices: Vec::new(),
            points: BTreeMap::new(),
            edges: BTreeMap::new(),
            faces: BTreeMap::new(),
            longest: 0.,
        };
        let mut add_vertex = |id| {
            shape.points.insert(id, model.vertices[&id].position);
            id
        };
        // The solid evaluator can split a straight boundary at different
        // points on equivalent parts. Compare the finished surface outlines
        // while retaining the original edge geometry and routing in stock.
        let mut ring_vertices = |ring: &[u64]| {
            let vertices = if finished {
                surface_outline(model, ring)
            } else {
                ring.to_vec()
            };
            vertices.into_iter().map(&mut add_vertex).collect()
        };
        for &id in &object.entities {
            if let Some(face) = model.faces.get(&id) {
                let outer = ring_vertices(&face.vertices);
                let holes = face.holes.iter().map(|ring| ring_vertices(ring)).collect();
                shape.faces.insert(
                    face_key(outer, holes),
                    (hidden.contains(&id), model.face_colors.get(&id).copied()),
                );
            }
        }
        if !finished {
            for &id in &object.entities {
                let Some(edge) = model.edges.get(&id) else {
                    continue;
                };
                let mut key = [edge.a, edge.b].map(&mut add_vertex);
                key.sort_unstable();
                let route = model
                    .routes
                    .get(&id)
                    .cloned()
                    .filter(|settings| settings.profile != router::Profile::None);
                shape.edges.insert(key, (hidden.contains(&id), route));
            }
        }
        shape
            .vertices
            .extend(shape.points.iter().map(|(&id, &point)| (id, point)));
        shape.vertices.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        let longest = shape
            .segments()
            .map(|[a, b]| a.distance_squared(b))
            .fold(0., f64::max);
        shape.longest = longest.sqrt();
        shape
    }

    fn size(&self) -> (usize, usize, usize) {
        (self.vertices.len(), self.edges.len(), self.faces.len())
    }

    fn center(&self) -> Option<DVec3> {
        (!self.vertices.is_empty())
            .then(|| self.points.values().copied().sum::<DVec3>() / self.vertices.len() as f64)
    }

    fn segments(&self) -> impl Iterator<Item = [DVec3; 2]> + '_ {
        self.edges
            .keys()
            .map(|edge| edge.map(|id| self.points[&id]))
    }

    fn matches(&self, other: &Self, move_point: impl Fn(DVec3) -> DVec3) -> bool {
        let mut mapped = BTreeMap::new();
        let mut used = BTreeSet::new();
        for &(id, point) in &self.vertices {
            let point = move_point(point);
            let start = other
                .vertices
                .partition_point(|(_, p)| p.x < point.x - TOLERANCE);
            let Some(&(target, _)) = other.vertices[start..]
                .iter()
                .take_while(|(_, p)| p.x <= point.x + TOLERANCE)
                .find(|(target, p)| !used.contains(target) && point.distance(*p) <= TOLERANCE)
            else {
                return false;
            };
            mapped.insert(id, target);
            used.insert(target);
        }
        self.edges.iter().all(|(edge, data)| {
            let mut key = edge.map(|id| mapped[&id]);
            key.sort_unstable();
            other.edges.get(&key) == Some(data)
        }) && self.faces.iter().all(|((outer, holes), data)| {
            let remap = |ring: &[u64]| ring.iter().map(|id| mapped[id]).collect();
            let key = face_key(remap(outer), holes.iter().map(|ring| remap(ring)).collect());
            other.faces.get(&key) == Some(data)
        })
    }
}

fn surface_outline(model: &Model, ring: &[u64]) -> Vec<u64> {
    let mut outline = ring.to_vec();
    let mut index = 0;
    while outline.len() > 3 && index < outline.len() {
        let count = outline.len();
        let [a, b, c] = [
            outline[(index + count - 1) % count],
            outline[index],
            outline[(index + 1) % count],
        ]
        .map(|id| model.vertices[&id].position);
        let span = c - a;
        let offset = b - a;
        let length_squared = span.length_squared();
        let along = offset.dot(span);
        if along > 0.
            && along < length_squared
            && offset.cross(span).length_squared() <= TOLERANCE * TOLERANCE * length_squared
        {
            outline.remove(index);
            index = index.saturating_sub(1);
        } else {
            index += 1;
        }
    }
    outline
}

fn face_key(outer: Vec<u64>, holes: Vec<Vec<u64>>) -> FaceKey {
    let mut holes: Vec<_> = holes.iter().map(|ring| canonical_ring(ring)).collect();
    holes.sort_unstable();
    (canonical_ring(&outer), holes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_parts_and_faces_keep_parts_apart() {
        let mut model = Model::default();
        let mut boards = Vec::new();
        for i in 0..4 {
            let at = DVec3::X * f64::from(i) * 2.;
            let ring = [at, at + DVec3::X, at + DVec3::new(1., 0.2, 0.), at + DVec3::Y * 0.2];
            let mut entities: BTreeSet<_> = (0..4).map(|k| model.add_edge(ring[k], ring[(k + 1) % 4]).unwrap()).collect();
            let face = *model.faces.keys().next_back().unwrap();
            entities.insert(face);
            boards.push(model.make_object(&entities, false, "Board").unwrap());
        }
        let face = *model.objects[&boards[1]].entities.iter().find(|id| model.faces.contains_key(id)).unwrap();
        model.hidden.insert(face);
        let room = model.make_object(&BTreeSet::from([boards[2]]), false, "Room").unwrap();
        boards[2] = *model.objects[&room].entities.first().unwrap();
        model.hidden.insert(room);
        let groups = PartGroups::new(&model, None);
        assert_eq!(groups.quantity(boards[0]), 2);
        assert_eq!(groups.representative(boards[3]), boards[0]);
        assert_eq!(groups.quantity(boards[1]), 1);
        assert!(!groups.representatives.contains_key(&boards[2]));
    }

    #[test]
    fn mirror_images_are_told_apart_and_counted() {
        let mut model = Model::default();
        // Slanted at one end only on one side: turning cannot make a left one right.
        let mut board = |x: f64, y: f64, side: f64| {
            let at = DVec3::new(x, y, 0.);
            let outline = [DVec3::ZERO, DVec3::X * 2., DVec3::new(1.8, 0.2 * side, 0.), DVec3::Y * 0.2 * side];
            let before: BTreeSet<_> = model.root_entities();
            let faces: BTreeSet<_> = model.faces.keys().copied().collect();
            for i in 0..4 {
                model.add_edge(at + outline[i], at + outline[(i + 1) % 4]).unwrap();
            }
            let face = *model.faces.keys().find(|id| !faces.contains(id)).unwrap();
            let normal = crate::faces::plane(&model, &model.faces[&face].vertices).unwrap().normal;
            model.push_pull(face, 0.05 / normal.z).unwrap();
            // A painted top tells top from bottom.
            let ids: BTreeSet<_> = model.root_entities().difference(&before).copied().collect();
            let top: Vec<_> = ids.iter().filter(|id| model.faces.get(id).is_some_and(|f| {
                f.vertices.iter().all(|v| model.vertices[v].position.z > 0.04)
            })).copied().collect();
            model.face_colors.insert(top[0], [9, 9, 9]);
            model.make_object(&ids, false, "Brace").unwrap()
        };
        let (a, b, c) = (board(0., 0., 1.), board(3., 0., 1.), board(6., 0., -1.));
        let groups = PartGroups::new(&model, None);
        assert_eq!(groups.quantity(a), 2);
        assert_eq!(groups.representative(b), groups.representative(a));
        assert_eq!((groups.mirrored(a), groups.mirrored(c)), (1, 2));
    }

    /// Pointed at one end and even about both middle planes, so it looks the same
    /// turned upside down.
    fn pointed(model: &mut Model, x: f64) -> u64 {
        let at = DVec3::X * x;
        let outline = [[0., 0.], [1.9, 0.], [2., 0.1], [1.9, 0.2], [0., 0.2]].map(|[x, y]| at + DVec3::new(x, y, 0.));
        let (roots, faces) = (model.root_entities(), model.faces.keys().copied().collect::<BTreeSet<_>>());
        for i in 0..5 {
            model.add_edge(outline[i], outline[(i + 1) % 5]).unwrap();
        }
        let face = *model.faces.keys().find(|id| !faces.contains(id)).unwrap();
        model.push_pull(face, 0.05).unwrap();
        let ids = model.root_entities().difference(&roots).copied().collect();
        model.make_object(&ids, false, "Girt").unwrap()
    }

    #[test]
    fn reference_faces_tell_left_from_right() {
        let mut model = Model::default();
        let parts = [0., 3., 6., 9.].map(|x| pointed(&mut model, x));
        assert_eq!(PartGroups::new(&model, None).quantity(parts[0]), 4);
        let mut mark = |id, primary, secondary| {
            model.objects.get_mut(&id).unwrap().reference_faces =
                crate::ReferenceFaces { primary: Some(primary), secondary: Some(secondary), zero_end: None };
        };
        mark(parts[1], DVec3::Z, DVec3::Y);
        mark(parts[2], DVec3::Z, DVec3::NEG_Y);
        // Turned half round about its length and with the two faces named the other way.
        mark(parts[3], DVec3::NEG_Y, DVec3::NEG_Z);
        let groups = PartGroups::new(&model, None);
        // An unmarked part can still be laid out either way.
        assert_eq!(groups.quantity(parts[0]), 3);
        assert_eq!(groups.representative(parts[3]), groups.representative(parts[1]));
        assert_eq!((groups.quantity(parts[2]), groups.mirrored(parts[2])), (1, 3));
    }

    #[test]
    fn kinds_lists_each_shape_with_its_mirror_image() {
        let mut model = Model::default();
        let parts = [0., 3., 6.].map(|x| pointed(&mut model, x));
        for (id, side) in [(parts[0], DVec3::Y), (parts[1], DVec3::NEG_Y), (parts[2], DVec3::NEG_Y)] {
            model.objects.get_mut(&id).unwrap().reference_faces =
                crate::ReferenceFaces { primary: Some(DVec3::Z), secondary: Some(side), zero_end: None };
        }
        let groups = PartGroups::new(&model, None);
        assert_eq!(groups.kinds(parts), [Kind { ids: vec![parts[0]], mirrored: vec![parts[1], parts[2]] }]);
        assert_eq!(groups.kinds([parts[0]]), [Kind { ids: vec![parts[0]], mirrored: vec![] }]);
    }
}
