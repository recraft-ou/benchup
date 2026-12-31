//! Assembly relationships form a forest of parts. Each edit propagates outwards from
//! the edited part, so a mate works in either direction without iteration.
use crate::{DVec3, Model, document::EPS};
use glam::{DMat3, DQuat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Result<T> = std::result::Result<T, &'static str>;
fn conflict() -> &'static str {
    tr!("pv.conflict")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    Coincident,
    Parallel,
    Perpendicular,
    Distance,
    Rigid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeRelation {
    pub reference: u64,
    pub kind: RelationKind,
    pub variable: Option<String>,
    /// None follows the immediate owner, as in older edge-only projects.
    #[serde(default, skip_serializing_if = "default_scopes")]
    pub scopes: [Option<u64>; 2],
    /// A multi-selection is one editable relationship. Additional members
    /// share the same reference, each retaining its own local transform.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    members: Vec<Member>,
    gap: f64,
    reversed: bool,
    // Offset and rotation in the reference frame, independent of world axes.
    offset: DVec3,
    rotation: DQuat,
}

fn default_scopes(scopes: &[Option<u64>; 2]) -> bool {
    *scopes == [None; 2]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Member {
    id: u64,
    offset: DVec3,
    rotation: DQuat,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Feature {
    Point,
    Line,
    Plane,
    Object,
}

#[derive(Clone, Copy)]
struct Pose {
    feature: Feature,
    center: DVec3,
    axis: DVec3,
    frame: DQuat,
    free_roll: bool,
}

fn line_frame(axis: DVec3) -> DQuat {
    let y = normal(DVec3::Z, axis);
    DQuat::from_mat3(&DMat3::from_cols(axis, y, axis.cross(y))).normalize()
}

fn normal(v: DVec3, axis: DVec3) -> DVec3 {
    let p = v - axis * v.dot(axis);
    if p.length() > EPS {
        p.normalize()
    } else {
        axis.any_orthonormal_vector()
    }
}

fn align(from: DVec3, to: DVec3) -> DQuat {
    let cross = from.cross(to);
    if cross.length() < 1e-12 {
        if from.dot(to) < 0. {
            DQuat::from_axis_angle(from.any_orthonormal_vector(), std::f64::consts::PI)
        } else {
            DQuat::IDENTITY
        }
    } else {
        DQuat::from_axis_angle(cross.normalize(), cross.length().atan2(from.dot(to)))
    }
}

impl EdgeRelation {
    pub fn members(&self) -> impl Iterator<Item = u64> + '_ {
        self.members.iter().map(|m| m.id)
    }
    pub fn contains(&self, id: u64) -> bool {
        self.reference == id || self.members().any(|other| other == id)
    }
    pub(crate) fn remap_targets(&mut self, map: &BTreeMap<u64, u64>) {
        for id in std::iter::once(&mut self.reference)
            .chain(self.scopes.iter_mut().flatten())
            .chain(self.members.iter_mut().map(|m| &mut m.id))
        {
            if let Some(&new) = map.get(id) {
                *id = new;
            }
        }
    }

    pub fn gap(&self, model: &Model) -> f64 {
        self.variable
            .as_ref()
            .and_then(|name| model.length_variables.get(name))
            .copied()
            .unwrap_or(self.gap)
    }

    // Desired reference position and rotation delta of the follower.
    // Angular mates leave translation free. Coincidence never stretches edges.
    fn target(&self, m: &Model, source: u64, inverse: bool) -> Result<(DVec3, DQuat)> {
        use RelationKind::*;
        let a = m.relation_pose(source)?;
        let b = m.relation_pose(self.reference)?;
        let (moving, anchor) = if inverse { (b, a) } else { (a, b) };
        if self.kind == Rigid {
            let frame = anchor.frame
                * if inverse {
                    self.rotation.inverse()
                } else {
                    self.rotation
                };
            let shift = if inverse {
                -(frame * self.offset)
            } else {
                anchor.frame * self.offset
            };
            return Ok((
                anchor.center + shift,
                (frame * moving.frame.inverse()).normalize(),
            ));
        }
        // The existing two-edge constraint aligns midpoints. Points and
        // planes instead constrain only the component normal to the support.
        if a.feature != Feature::Line || b.feature != Feature::Line {
            let has_point = a.feature == Feature::Point || b.feature == Feature::Point;
            let mixed = a.feature != b.feature;
            let turn = if has_point {
                DQuat::IDENTITY
            } else {
                // An edge parallel to a face is perpendicular to its normal.
                let dir = if (self.kind == Perpendicular) != mixed {
                    normal(moving.axis, anchor.axis)
                } else if self.reversed {
                    -anchor.axis
                } else {
                    anchor.axis
                };
                align(moving.axis, dir)
            };
            if matches!(self.kind, Parallel | Perpendicular) {
                return Ok((moving.center, turn));
            }
            let delta = a.center - b.center;
            let distance = if self.kind == Distance {
                self.gap(m)
            } else {
                0.
            };
            let correction = if a.feature == Feature::Plane || b.feature == Feature::Plane {
                let use_b = b.feature == Feature::Plane;
                let face = if use_b { b } else { a };
                let axis = if inverse == use_b {
                    turn * face.axis
                } else {
                    face.axis
                };
                axis * (self.offset.x * distance - delta.dot(axis))
            } else if a.feature == Feature::Line || b.feature == Feature::Line {
                let line = if a.feature == Feature::Line { a } else { b };
                normal(line.frame * self.offset, line.axis) * distance
                    - (delta - line.axis * delta.dot(line.axis))
            } else {
                b.frame * self.offset * distance - delta
            };
            return Ok((
                moving.center + if inverse { -correction } else { correction },
                turn,
            ));
        }
        let direction = if self.kind == Perpendicular {
            normal(moving.axis, anchor.axis)
        } else if self.reversed {
            -anchor.axis
        } else {
            anchor.axis
        };
        let turn = align(moving.axis, direction);
        let center = match self.kind {
            Coincident => anchor.center,
            Distance => {
                let (frame, axis) = if inverse {
                    (
                        if b.free_roll {
                            line_frame(direction)
                        } else {
                            turn * b.frame
                        },
                        direction,
                    )
                } else {
                    (b.frame, b.axis)
                };
                let side = normal(frame * self.offset, axis);
                anchor.center + side * self.gap(m) * if inverse { -1. } else { 1. }
            }
            _ => moving.center,
        };
        Ok((center, turn))
    }
}

struct Pair {
    source: u64,
    rule: EdgeRelation,
    bodies: [u64; 2],
}

#[derive(Default)]
struct Assembly {
    selections: BTreeMap<u64, BTreeSet<u64>>,
    loose: BTreeMap<u64, u64>,
    pairs: Vec<Pair>,
    links: BTreeMap<u64, Vec<(u64, usize, bool)>>,
}

impl Assembly {
    fn new(m: &Model) -> Result<Self> {
        let mut graph = Self::default();
        let mut incident = BTreeMap::<u64, Vec<u64>>::new();
        for (&id, link) in &m.relations {
            if !link.members.is_empty()
                && (link.kind != RelationKind::Rigid
                    || !default_scopes(&link.scopes)
                    || !m.objects.contains_key(&id)
                    || !m.objects.contains_key(&link.reference))
            {
                return Err(conflict());
            }
            if !link.members.is_empty() {
                let selected: BTreeSet<_> = [id, link.reference]
                    .into_iter()
                    .chain(link.members())
                    .collect();
                if selected.len() != link.members.len() + 2
                    || selected.iter().any(|&id| {
                        m.relation_scopes(id)
                            .iter()
                            .skip(1)
                            .any(|parent| selected.contains(parent))
                    })
                {
                    return Err(tr!("rel.separate"));
                }
            }
            let mut rule = link.clone();
            rule.members.clear();
            graph.connect(m, id, rule.clone(), &mut incident)?;
            for member in &link.members {
                if !m.objects.contains_key(&member.id) {
                    return Err(conflict());
                }
                rule.offset = member.offset;
                rule.rotation = member.rotation;
                graph.connect(m, member.id, rule.clone(), &mut incident)?;
            }
        }
        Ok(graph)
    }

    fn connect(
        &mut self,
        m: &Model,
        source: u64,
        rule: EdgeRelation,
        incident: &mut BTreeMap<u64, Vec<u64>>,
    ) -> Result<()> {
        if !m.can_relate(source, rule.reference, rule.kind) {
            return Err(tr!("rel.separate"));
        }
        let a = self.body(m, source, rule.scopes[0], incident)?;
        let b = self.body(m, rule.reference, rule.scopes[1], incident)?;
        if a == b || m.relation_scopes(a).contains(&b) || m.relation_scopes(b).contains(&a) {
            return Err(tr!("rel.separate"));
        }
        let index = self.pairs.len();
        self.links.entry(a).or_default().push((b, index, true));
        self.links.entry(b).or_default().push((a, index, false));
        self.pairs.push(Pair {
            source,
            rule,
            bodies: [a, b],
        });
        Ok(())
    }

    fn body(
        &mut self,
        m: &Model,
        id: u64,
        scope: Option<u64>,
        incident: &mut BTreeMap<u64, Vec<u64>>,
    ) -> Result<u64> {
        let owner = if let Some(scope) = scope {
            if !m.relation_scopes(id).contains(&scope) {
                return Err(conflict());
            }
            Some(scope)
        } else {
            m.relation_owner(id)
        };
        if let Some(owner) = owner {
            self.selections.entry(owner).or_default().insert(owner);
            return Ok(owner);
        }
        // Loose geometry moves as a connected component, including shared corners.
        let seed = m.relation_entity(id).ok_or_else(conflict)?;
        if let Some(&body) = self.loose.get(&seed) {
            return Ok(body);
        }
        if incident.is_empty() {
            for e in m.edges.values() {
                incident.entry(e.a).or_default().push(e.id);
                incident.entry(e.b).or_default().push(e.id);
            }
        }
        let mut stack = if let Some(face) = m.faces.get(&seed) {
            face.vertices
                .iter()
                .chain(face.holes.iter().flatten())
                .flat_map(|v| incident.get(v).into_iter().flatten())
                .copied()
                .collect()
        } else {
            vec![seed]
        };
        if let Some(body) = stack.iter().find_map(|e| self.loose.get(e)) {
            return Ok(*body);
        }
        let body = self.selections.entry(seed).or_default();
        while let Some(edge) = stack.pop() {
            if body.insert(edge) {
                self.loose.insert(edge, seed);
                let e = m.edges.get(&edge).ok_or_else(conflict)?;
                for v in [e.a, e.b] {
                    if let Some(edges) = incident.get(&v) {
                        stack.extend(edges);
                    }
                }
            }
        }
        if body.is_empty() {
            return Err(conflict());
        }
        Ok(seed)
    }

    fn walk(
        &self,
        roots: impl IntoIterator<Item = u64>,
        mut visit: impl FnMut(&Pair, bool, &BTreeSet<u64>) -> Result<()>,
    ) -> Result<()> {
        let mut seen = BTreeSet::new();
        for root in roots.into_iter().chain(self.links.keys().copied()) {
            if !seen.insert(root) {
                continue;
            }
            let mut queue = VecDeque::from([(root, None)]);
            while let Some((body, via)) = queue.pop_front() {
                for &(next, id, inverse) in &self.links[&body] {
                    if Some(id) == via {
                        continue;
                    }
                    if !seen.insert(next) {
                        return Err(tr!("rel.cycle"));
                    }
                    visit(&self.pairs[id], inverse, &self.selections[&next])?;
                    queue.push_back((next, Some(id)));
                }
            }
        }
        Ok(())
    }
}

impl Model {
    // Compute once per drag. Whole-part translations can use the incremental
    // preview with a wider selection. Partial moves and scales need different
    // transforms for the followers, so use the exact modeling preview instead.
    pub(crate) fn relation_preview_selection(
        &self,
        selected: &BTreeSet<u64>,
        scaling: bool,
    ) -> Result<BTreeSet<u64>> {
        let graph = Assembly::new(self)?;
        // Plane and point mates permit tangential movement. Use the exact
        // solver for these previews instead of translating whole neighbours.
        if graph.pairs.iter().any(|p| {
            p.rule.kind != RelationKind::Rigid
                && (!self.edges.contains_key(&p.source)
                    || !self.edges.contains_key(&p.rule.reference))
        }) {
            return Err(conflict());
        }
        let vertices = self.selection_vertices(selected);
        let mut affected = selected.clone();
        let mut queue = VecDeque::new();
        let mut seen = BTreeSet::new();
        for (&body, items) in &graph.selections {
            let v = self.selection_vertices(items);
            if vertices.is_disjoint(&v) {
                continue;
            }
            if scaling || !v.is_subset(&vertices) {
                return Err(conflict());
            }
            queue.push_back(body);
            seen.insert(body);
        }
        while let Some(body) = queue.pop_front() {
            for &(next, id, _) in &graph.links[&body] {
                if matches!(
                    graph.pairs[id].rule.kind,
                    RelationKind::Parallel | RelationKind::Perpendicular
                ) {
                    continue;
                }
                if seen.insert(next) {
                    affected.extend(&graph.selections[&next]);
                    queue.push_back(next);
                }
            }
        }
        Ok(affected)
    }

    pub fn related_edges(&self) -> BTreeSet<u64> {
        self.relations
            .iter()
            .flat_map(|(&id, r)| [id, r.reference])
            .filter(|id| self.edges.contains_key(id))
            .collect()
    }
    /// A vertex belongs to its incident geometry, not directly to an object.
    pub fn relation_entity(&self, id: u64) -> Option<u64> {
        if self.vertices.contains_key(&id) {
            self.edges
                .values()
                .find(|e| e.a == id || e.b == id)
                .map(|e| e.id)
                .or_else(|| {
                    self.faces
                        .values()
                        .find(|f| f.vertices.contains(&id))
                        .map(|f| f.id)
                })
        } else {
            (self.objects.contains_key(&id)
                || self.edges.contains_key(&id)
                || self.faces.contains_key(&id))
            .then_some(id)
        }
    }

    pub fn relation_owner(&self, id: u64) -> Option<u64> {
        if self.objects.contains_key(&id) {
            Some(id)
        } else {
            self.parent(self.relation_entity(id)?)
        }
    }

    pub fn relation_scopes(&self, id: u64) -> Vec<u64> {
        let mut scopes = Vec::new();
        let mut current = self.relation_owner(id);
        while let Some(owner) = current {
            if scopes.contains(&owner) {
                break;
            }
            scopes.push(owner);
            current = self.parent(owner);
        }
        scopes
    }

    pub fn supports_relation(&self, id: u64, kind: RelationKind) -> bool {
        use RelationKind::*;
        self.edges.contains_key(&id)
            || self.faces.contains_key(&id)
            || self.vertices.contains_key(&id) && !matches!(kind, Parallel | Perpendicular)
            || self.objects.contains_key(&id) && kind == Rigid
    }

    pub fn can_relate(&self, a: u64, b: u64, kind: RelationKind) -> bool {
        a != b && self.supports_relation(a, kind) && self.supports_relation(b, kind)
    }

    pub fn relation_position(&self, id: u64) -> Option<DVec3> {
        if self.objects.contains_key(&id) {
            self.selection_center(&[id].into())
        } else {
            self.relation_pose(id).ok().map(|pose| pose.center)
        }
    }

    fn relation_pose(&self, id: u64) -> Result<Pose> {
        let (feature, center, axis) = if let Some(edge) = self.edges.get(&id) {
            let (a, b) = self.points(edge);
            (
                Feature::Line,
                (a + b) * 0.5,
                (b - a).try_normalize().ok_or_else(conflict)?,
            )
        } else if let Some(face) = self.faces.get(&id) {
            let plane = crate::faces::plane(self, &face.vertices).ok_or_else(conflict)?;
            let center = face
                .vertices
                .iter()
                .map(|id| self.vertices[id].position)
                .sum::<DVec3>()
                / face.vertices.len() as f64;
            (Feature::Plane, center, plane.normal)
        } else if let Some(vertex) = self.vertices.get(&id) {
            (Feature::Point, vertex.position, DVec3::X)
        } else if let Some(object) = self.objects.get(&id) {
            // The instance origin remains stable when dimensions change.
            (
                Feature::Object,
                object.transform.unwrap_or_default().translation,
                DVec3::X,
            )
        } else {
            return Err(conflict());
        };
        let mut free_roll = false;
        let frame = if let Some(parent) = self.relation_owner(id) {
            let basis = self
                .objects
                .get(&parent)
                .ok_or_else(conflict)?
                .transform
                .unwrap_or_default()
                .basis;
            let x = basis.x_axis.try_normalize().ok_or_else(conflict)?;
            let y = normal(basis.y_axis, x);
            DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize()
        } else if let Some(edge) = self.edges.get(&id) {
            // A corner supplies roll for loose geometry. A single line has
            // no observable roll, so choose a deterministic perpendicular.
            let corner = self.edges.values().find_map(|e| {
                if e.id == id || !(e.a == edge.a || e.a == edge.b || e.b == edge.a || e.b == edge.b)
                {
                    return None;
                }
                let (p, q) = self.points(e);
                (axis.cross(q - p).length() > EPS).then(|| normal(q - p, axis))
            });
            if let Some(y) = corner {
                DQuat::from_mat3(&DMat3::from_cols(axis, y, axis.cross(y))).normalize()
            } else {
                free_roll = true;
                line_frame(axis)
            }
        } else if let Some(face) = self.faces.get(&id) {
            let x = normal(
                self.vertices[&face.vertices[1]].position
                    - self.vertices[&face.vertices[0]].position,
                axis,
            );
            DQuat::from_mat3(&DMat3::from_cols(x, axis.cross(x), axis)).normalize()
        } else {
            let seed = self.relation_entity(id).ok_or_else(conflict)?;
            let pose = self.relation_pose(seed)?;
            free_roll = pose.free_roll;
            pose.frame
        };
        Ok(Pose {
            feature,
            center,
            axis,
            frame,
            free_roll,
        })
    }

    pub(crate) fn validate_relations(&self) -> Result<()> {
        if self.relations.is_empty() {
            return Ok(());
        }
        let graph = Assembly::new(self)?;
        graph.walk([], |pair, _, _| {
            let id = pair.source;
            let r = &pair.rule;
            if !r.rotation.is_normalized()
                || !r.offset.is_finite()
                || !(EPS..=1e10).contains(&r.gap)
                || r.variable.as_ref().is_some_and(|name| {
                    r.kind != RelationKind::Distance || !self.length_variables.contains_key(name)
                })
            {
                return Err(conflict());
            }
            let (center, turn) = r.target(self, id, false)?;
            if center.distance(self.relation_pose(id)?.center) > EPS || turn.xyz().length() > EPS {
                return Err(conflict());
            }
            Ok(())
        })
    }

    pub fn relate_edges(&mut self, source: u64, reference: u64, kind: RelationKind) -> Result<()> {
        if !self.edges.contains_key(&source) || !self.edges.contains_key(&reference) {
            return Err(conflict());
        }
        self.relate(source, reference, kind, [None; 2])
    }

    pub fn relation_gap(&self, source: u64, reference: u64) -> Option<f64> {
        Some(
            self.capture_relation(source, reference, RelationKind::Distance, [None; 2])
                .ok()?
                .gap,
        )
    }

    fn capture_relation(
        &self,
        source: u64,
        reference: u64,
        kind: RelationKind,
        scopes: [Option<u64>; 2],
    ) -> Result<EdgeRelation> {
        if !self.can_relate(source, reference, kind) {
            return Err(tr!("rel.separate"));
        }
        let a = self.relation_pose(source)?;
        let b = self.relation_pose(reference)?;
        let delta = a.center - b.center;
        let mut gap = 0.;
        let mut offset = b.frame.inverse() * delta;
        if kind == RelationKind::Distance {
            if a.feature == Feature::Plane || b.feature == Feature::Plane {
                let n = if b.feature == Feature::Plane {
                    b.axis
                } else {
                    a.axis
                };
                let signed = delta.dot(n);
                gap = signed.abs();
                offset = DVec3::X * if signed < 0. { -1. } else { 1. };
            } else if a.feature == Feature::Line || b.feature == Feature::Line {
                let line = if b.feature == Feature::Line { b } else { a };
                gap = delta.cross(line.axis).length();
                offset = line.frame.inverse() * normal(delta, line.axis);
            } else {
                gap = delta.length();
                offset = b.frame.inverse() * delta.try_normalize().unwrap_or(DVec3::X);
            }
        }
        Ok(EdgeRelation {
            reference,
            kind,
            variable: None,
            scopes,
            members: Vec::new(),
            gap: if gap > EPS { gap } else { 0.01 },
            // Preserve the nearer orientation for opposite edges or faces.
            reversed: a.axis.dot(b.axis) < 0.,
            offset,
            rotation: b.frame.inverse() * a.frame,
        })
    }

    pub fn relate(
        &mut self,
        source: u64,
        reference: u64,
        kind: RelationKind,
        scopes: [Option<u64>; 2],
    ) -> Result<()> {
        let rule = self.capture_relation(source, reference, kind, scopes)?;
        self.set_relation(source, rule)
    }

    pub fn set_relation_scopes(&mut self, source: u64, scopes: [Option<u64>; 2]) -> Result<()> {
        let mut rule = self.relations.get(&source).ok_or_else(conflict)?.clone();
        rule.scopes = scopes;
        self.set_relation(source, rule)
    }

    pub fn move_as_one(&mut self, objects: &[u64]) -> Result<()> {
        let [source, reference, rest @ ..] = objects else {
            return Err(tr!("rel.separate"));
        };
        if objects.iter().any(|id| !self.objects.contains_key(id))
            || self.relations.contains_key(source)
        {
            return Err(conflict());
        }
        let mut rule =
            self.capture_relation(*source, *reference, RelationKind::Rigid, [None; 2])?;
        for &id in rest {
            let member = self.capture_relation(id, *reference, RelationKind::Rigid, [None; 2])?;
            rule.members.push(Member {
                id,
                offset: member.offset,
                rotation: member.rotation,
            });
        }
        self.set_relation(*source, rule)
    }

    pub(crate) fn remap_relations(
        &mut self,
        links: BTreeMap<u64, EdgeRelation>,
        remap: &BTreeMap<u64, u64>,
    ) {
        for (old, mut link) in links {
            let source = remap.get(&old).copied().unwrap_or(old);
            let original = link.clone();
            link.remap_targets(remap);
            if old == source && link == original {
                continue;
            }
            self.relations.remove(&old);
            if self
                .relation_owner(source)
                .is_some_and(|p| self.relation_owner(link.reference) == Some(p))
            {
                continue;
            }
            let Ok(captured) =
                self.capture_relation(source, link.reference, link.kind, link.scopes)
            else {
                continue;
            };
            link.rotation = captured.rotation;
            link.offset = captured.offset;
            for member in &mut link.members {
                if let Ok(pose) =
                    self.capture_relation(member.id, link.reference, RelationKind::Rigid, [None; 2])
                {
                    member.rotation = pose.rotation;
                    member.offset = pose.offset;
                }
            }
            self.relations.insert(source, link);
        }
    }

    pub fn reverse_relation(&mut self, source: u64) -> Result<()> {
        let mut r = self.relations.get(&source).ok_or_else(conflict)?.clone();
        match r.kind {
            RelationKind::Distance => r.offset = -r.offset,
            RelationKind::Coincident | RelationKind::Parallel => r.reversed = !r.reversed,
            _ => return Err(conflict()),
        }
        self.set_relation(source, r)
    }

    pub fn set_gap(&mut self, source: u64, gap: f64, variable: Option<String>) -> Result<()> {
        let mut r = self.relations.get(&source).ok_or_else(conflict)?.clone();
        if r.kind != RelationKind::Distance || !(EPS..=1e10).contains(&gap) {
            return Err(conflict());
        }
        r.variable = variable;
        r.gap = gap;
        self.set_relation(source, r)
    }

    fn set_relation(&mut self, source: u64, relation: EdgeRelation) -> Result<()> {
        let mut next = self.clone();
        next.relations.insert(source, relation);
        next.resolve_relations(self)?;
        *self = next;
        Ok(())
    }

    /// Solve a candidate edit before committing it. Discard the candidate
    /// on error, including any followers that had already moved.
    pub fn resolve_relations(&mut self, before: &Self) -> Result<()> {
        self.distribute_shelves()?;
        if self.relations.is_empty() {
            return Ok(());
        }
        let graph = Assembly::new(self)?;
        let mut roots = Vec::new();
        for pair in &graph.pairs {
            let id = pair.source;
            let r = &pair.rule;
            if before.relations.get(&id) != self.relations.get(&id) || r.gap(before) != r.gap(self)
            {
                roots.push(pair.bodies[1]);
            }
        }
        for pair in &graph.pairs {
            for (id, body) in [pair.source, pair.rule.reference]
                .into_iter()
                .zip(pair.bodies)
            {
                let now = self.relation_pose(id)?;
                if before.relation_pose(id).is_ok_and(|old| {
                    old.center != now.center || old.axis != now.axis || old.frame != now.frame
                }) {
                    roots.push(body);
                }
            }
        }
        let mut moved = false;
        graph.walk(roots, |pair, inverse, selection| {
            let id = pair.source;
            let r = &pair.rule;
            let (center, turn) = r.target(self, id, inverse)?;
            let reference = r.reference;
            let rigid = r.kind == RelationKind::Rigid;
            let follower = self.relation_pose(if inverse { reference } else { id })?;
            let origin = follower.center;
            if center.distance(origin) <= EPS && turn.xyz().length() <= EPS {
                return Ok(());
            }
            let transform = |p| center + turn * (p - origin);
            moved = true;
            self.apply_selection_transform(selection, transform, |mut frame| {
                frame.translation = transform(frame.translation);
                frame.basis = DMat3::from_quat(turn) * frame.basis;
                frame
            })?;
            if rigid && follower.free_roll {
                // The follower has no stored roll. Express the same physical
                // attachment in the line's new canonical coordinate frame.
                let a = self.relation_pose(id)?;
                let b = self.relation_pose(reference)?;
                let link = self.relations.get_mut(&id).ok_or_else(conflict)?;
                link.rotation = b.frame.inverse() * a.frame;
                link.offset = b.frame.inverse() * (a.center - b.center);
            }
            Ok(())
        })?;
        if moved {
            self.validate()
        } else {
            self.validate_constraints()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Constraint, Document};
    use RelationKind::*;

    fn part(m: &mut Model, origin: DVec3, dir: DVec3) -> (u64, u64) {
        let a = m.add_edge(origin, origin + dir).unwrap();
        let b = m.add_edge(origin, origin + DVec3::Z * 0.5).unwrap();
        let group = m
            .make_object(&BTreeSet::from([a, b]), false, "Part")
            .unwrap();
        let edge = *m.objects[&group]
            .entities
            .iter()
            .find(|id| m.edge_length(&m.edges[id]) > 0.6)
            .unwrap();
        (group, edge)
    }
    fn close(a: DVec3, b: DVec3) {
        assert!(a.distance(b) < EPS, "{a:?} ≠ {b:?}");
    }

    #[test]
    fn coincident_parts_follow_either_end_and_resize_independently() {
        let mut m = Model::default();
        let (a, source) = part(&mut m, DVec3::ZERO, DVec3::X);
        let (b, reference) = part(&mut m, DVec3::Z * 4., DVec3::Y * 3.);
        let anchor = m.relation_pose(reference).unwrap();
        m.relate_edges(source, reference, Coincident).unwrap();
        close(m.relation_pose(source).unwrap().center, anchor.center);
        close(m.relation_pose(reference).unwrap().center, anchor.center);
        m.reverse_relation(source).unwrap();
        close(m.relation_pose(source).unwrap().axis, -anchor.axis);
        let mut preview = m.clone();
        let movement = crate::modeling::MovePreview::new(&m, &[a].into()).unwrap();
        movement.update(&mut preview, DVec3::X).unwrap();
        m.move_selection(&[a].into(), DVec3::X).unwrap();
        assert_eq!(m.vertices, preview.vertices);
        assert!(crate::modeling::ScalePreview::new(&m, &[a].into()).is_err());
        close(
            m.relation_pose(reference).unwrap().center,
            anchor.center + DVec3::X,
        );
        m.rotate_selection(&[b].into(), DVec3::ZERO, DVec3::X, 35.)
            .unwrap();
        m.constrain(source, Constraint::Length(2.)).unwrap();
        assert!((m.edge_length(&m.edges[&reference]) - 3.).abs() < EPS);
        close(
            m.relation_pose(source).unwrap().center,
            m.relation_pose(reference).unwrap().center,
        );
        m.validate().unwrap();
    }

    #[test]
    fn rigid_chain_preserves_roll_and_rejects_locked_edits_and_cycles() {
        let mut m = Model::default();
        let (a, source) = part(&mut m, DVec3::Y, DVec3::X);
        let (b, reference) = part(&mut m, DVec3::ZERO, DVec3::X);
        let (c, third) = part(&mut m, DVec3::Y * 4., DVec3::Y);
        let original = m.vertices.clone();
        m.relate_edges(source, reference, Rigid).unwrap();
        m.relate_edges(third, source, Rigid).unwrap();
        assert_eq!(m.vertices, original);
        assert!(m.relate_edges(reference, third, Coincident).is_err());
        m.rotate_selection(&[b].into(), DVec3::ZERO, DVec3::X, 90.)
            .unwrap();
        for (id, v) in original {
            close(
                m.vertices[&id].position,
                DMat3::from_rotation_x(std::f64::consts::FRAC_PI_2) * v.position,
            );
        }
        m.move_selection(&[c].into(), DVec3::Y).unwrap();
        close(
            m.relation_pose(reference).unwrap().center,
            DVec3::Y + DVec3::X * 0.5,
        );
        m.locked.insert(a);
        let before = m.clone();
        assert!(m.move_selection(&[b].into(), DVec3::Z).is_err());
        assert_eq!(m, before);
    }

    #[test]
    fn distance_variable_reverse_reload_undo_and_delete() {
        let mut doc = Document::default();
        let m = &mut doc.model;
        let (a, source) = part(m, DVec3::Y, DVec3::X);
        let (b, reference) = part(m, DVec3::ZERO, DVec3::X);
        m.define_length(None, "Gap", 2.).unwrap();
        m.relate_edges(source, reference, Distance).unwrap();
        m.set_gap(source, 1., Some("Gap".into())).unwrap();
        m.reverse_relation(source).unwrap();
        let before = m.clone();
        m.define_length(Some("Gap"), "Air", 3.).unwrap();
        close(
            m.relation_pose(source).unwrap().center,
            DVec3::X * 0.5 - DVec3::Y * 3.,
        );
        doc.history
            .record_attributed("Gap", before.clone(), m, None, None);
        let mut saved = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        let m = &mut saved.model;
        assert!(saved.history.undo(m));
        assert_eq!(*m, before);
        assert!(saved.history.redo(m));
        m.rotate_selection(&[a].into(), DVec3::ZERO, DVec3::Z, 40.)
            .unwrap();
        m.validate().unwrap();
        m.erase(&[b].into());
        assert!(m.relations.is_empty());
        m.validate().unwrap();
    }

    #[test]
    fn angular_links_allow_translation_and_reject_connected_edges() {
        let mut m = Model::default();
        let a = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let b = m.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
        let c = m.add_edge(DVec3::Z, DVec3::Y + DVec3::Z).unwrap();
        assert!(m.relate_edges(a, b, Parallel).is_err());
        for kind in [Parallel, Perpendicular] {
            m.relate_edges(a, c, kind).unwrap();
            let anchor = m.relation_pose(c).unwrap();
            m.move_selection(&[a, b].into(), DVec3::Y).unwrap();
            close(m.relation_pose(c).unwrap().center, anchor.center);
            m.rotate_selection(&[c].into(), DVec3::ZERO, DVec3::Z, 32.)
                .unwrap();
            m.validate().unwrap();
            let dot = m
                .relation_pose(a)
                .unwrap()
                .axis
                .dot(m.relation_pose(c).unwrap().axis);
            assert!((dot.abs() - if kind == Parallel { 1. } else { 0. }).abs() < EPS);
        }
    }

    #[test]
    fn loose_line_follows_a_rotating_part_in_three_dimensions() {
        for kind in [Rigid, Distance] {
            let mut model = Model::default();
            let (group, edge) = part(&mut model, DVec3::ZERO, DVec3::X);
            let line = model.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
            model.relate_edges(edge, line, kind).unwrap();
            model
                .rotate_selection(&[group].into(), DVec3::ZERO, DVec3::ONE, 48.)
                .unwrap();
            model.validate().unwrap();
        }
    }

    #[test]
    fn regrouping_remaps_part_edges_without_losing_links_or_drivers() {
        let mut m = Model::default();
        let (a, source) = part(&mut m, DVec3::Y, DVec3::X);
        let (b, reference) = part(&mut m, DVec3::ZERO, DVec3::X);
        m.define_length(None, "Rail", 1.).unwrap();
        m.constrain(source, Constraint::Variable("Rail".into()))
            .unwrap();
        m.relate_edges(source, reference, Distance).unwrap();
        let group = m.make_object(&[a, b].into(), false, "Assembly").unwrap();
        assert!(!m.relations.contains_key(&source));
        let (&edge, link) = m.relations.first_key_value().unwrap();
        assert_eq!(m.root_entity(edge), group);
        assert_eq!(m.root_entity(link.reference), group);
        assert_eq!(m.constraints[&edge], Constraint::Variable("Rail".into()));
        m.define_length(Some("Rail"), "Rail", 1.5).unwrap();
        m.validate().unwrap();
    }

    fn panel(m: &mut Model, at: DVec3) -> (u64, u64) {
        let a = m.add_edge(at, at + DVec3::X).unwrap();
        let b = m.add_edge(at + DVec3::X, at + DVec3::Y).unwrap();
        let c = m.add_edge(at + DVec3::Y, at).unwrap();
        let f = *m.faces.keys().next_back().unwrap();
        let obj = m.make_object(&[a, b, c, f].into(), false, "Panel").unwrap();
        let face = *m.objects[&obj]
            .entities
            .iter()
            .find(|id| m.faces.contains_key(id))
            .unwrap();
        (obj, face)
    }

    #[test]
    fn face_mates_keep_tangential_freedom_and_support_points_and_edges() {
        let mut m = Model::default();
        let (a, face) = panel(&mut m, DVec3::X * 2. + DVec3::Z * 4.);
        let (b, plane) = panel(&mut m, DVec3::ZERO);
        let point = m.faces[&face].vertices[0];
        let edge = *m.objects[&a]
            .entities
            .iter()
            .find(|id| m.edges.contains_key(id))
            .unwrap();
        let other = m.faces[&plane].vertices[1];
        m.relate(face, plane, Coincident, [None; 2]).unwrap();
        let center = |m: &Model, id| m.relation_position(id).unwrap();
        close(center(&m, face), center(&m, plane) + DVec3::X * 2.);
        let base = center(&m, plane);
        m.move_selection(&[a].into(), DVec3::Y).unwrap();
        close(center(&m, plane), base);
        m.move_selection(&[b].into(), DVec3::Z).unwrap();
        close(center(&m, face), base + DVec3::new(2., 1., 1.));
        m.relate(face, plane, Distance, [None; 2]).unwrap();
        m.define_length(None, "Clearance", 0.35).unwrap();
        m.set_gap(face, 0.35, Some("Clearance".into())).unwrap();
        m.define_length(Some("Clearance"), "Gap", 0.2).unwrap();
        assert!(((center(&m, face).z - 1.).abs() - 0.2).abs() < EPS);
        m.relations.clear();
        assert!(m.relate(point, plane, Parallel, [None; 2]).is_err());
        m.relate(point, plane, Coincident, [None; 2]).unwrap();
        assert!((center(&m, point).z - 1.).abs() < EPS);
        m.relate(point, other, Coincident, [None; 2]).unwrap();
        close(center(&m, point), center(&m, other));
        m.relations.clear();
        m.relate(edge, plane, Perpendicular, [None; 2]).unwrap();
        assert!(m.relation_pose(edge).unwrap().axis.z.abs() > 0.999);
        m.relate(edge, plane, Parallel, [None; 2]).unwrap();
        assert!(m.relation_pose(edge).unwrap().axis.z.abs() < EPS);
        m.relate(edge, other, Distance, [None; 2]).unwrap();
        m.set_gap(edge, 0.4, None).unwrap();
        assert!((m.relation_gap(edge, other).unwrap() - 0.4).abs() < EPS);
        m.validate().unwrap();
    }

    #[test]
    fn nested_scope_moves_siblings_only_when_explicit_and_rejects_overlap() {
        let mut m = Model::default();
        let (a, _) = part(&mut m, DVec3::ZERO, DVec3::X);
        let (b, _) = part(&mut m, DVec3::Y * 3., DVec3::X);
        let parent = m.make_object(&[a, b].into(), false, "Frame").unwrap();
        let mut ids = m.objects[&parent].entities.iter().copied();
        let (a, b) = (ids.next().unwrap(), ids.next().unwrap());
        let edge = *m.objects[&a].entities.first().unwrap();
        let (c, reference) = part(&mut m, DVec3::Z * 3., DVec3::X);
        assert_eq!(m.relation_scopes(edge), [a, parent]);
        assert!(m.move_as_one(&[parent, c, b]).is_err());
        assert!(m.relate(edge, b, Rigid, [Some(parent), None]).is_err());
        m.relate(edge, reference, Rigid, [Some(parent), None])
            .unwrap();
        let pos = m.relation_position(b).unwrap();
        m.move_selection(&[c].into(), DVec3::X).unwrap();
        close(m.relation_position(b).unwrap(), pos + DVec3::X);
        m.set_relation_scopes(edge, [None; 2]).unwrap();
        m.move_selection(&[c].into(), DVec3::Y).unwrap();
        close(m.relation_position(b).unwrap(), pos + DVec3::X);
        m.validate().unwrap();
    }

    #[test]
    fn collective_is_one_record_with_bidirectional_motion_undo_and_fixed_members() {
        let mut doc = Document::default();
        let m = &mut doc.model;
        let (a, _) = part(m, DVec3::ZERO, DVec3::X);
        let (b, _) = part(m, DVec3::Z * 2., DVec3::Y);
        let (c, _) = part(m, DVec3::Y * 4., DVec3::X);
        let original = m.clone();
        assert!(m.move_as_one(&[a, b, a]).is_err());
        m.move_as_one(&[a, b, c]).unwrap();
        assert_eq!(m.relations.len(), 1);
        assert!(m.relations[&a].contains(c));
        assert!(m.move_as_one(&[b, c]).is_err());
        doc.history
            .record_attributed("Rigid", original.clone(), m, None, None);
        let mut doc = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        let m = &mut doc.model;
        assert!(doc.history.undo(m));
        assert_eq!(*m, original);
        assert!(doc.history.redo(m));
        m.move_selection(&[c].into(), DVec3::X).unwrap();
        m.rotate_selection(&[b].into(), DVec3::ZERO, DVec3::Z, 90.)
            .unwrap();
        for (id, v) in original.vertices {
            close(
                m.vertices[&id].position,
                DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2) * (v.position + DVec3::X),
            );
        }
        m.constrain(a, m.fixed_constraint(a).unwrap()).unwrap();
        let frozen = m.clone();
        assert!(m.move_selection(&[c].into(), DVec3::Z).is_err());
        assert_eq!(*m, frozen);
        m.erase(&[c].into());
        assert!(m.relations.is_empty());
        m.validate().unwrap();
    }

    #[test]
    fn opposite_edges_and_legacy_relationships_keep_their_orientation() {
        let mut doc = Document::default();
        let m = &mut doc.model;
        let (_, a) = part(m, DVec3::ZERO, DVec3::X);
        let (_, b) = part(m, DVec3::Y, -DVec3::X);
        let before = m.vertices.clone();
        m.relate_edges(a, b, Parallel).unwrap();
        assert_eq!(before, m.vertices);
        let value = serde_json::to_value(&doc).unwrap();
        let link = &value["model"]["relations"][a.to_string()];
        assert!(link.get("members").is_none() && link.get("scopes").is_none());
        assert_eq!(
            Document::from_json(&value.to_string()).unwrap().model,
            doc.model
        );
    }

    #[test]
    fn plane_and_point_references_follow_their_chosen_assemblies_in_both_directions() {
        let mut doc = Document::default();
        let m = &mut doc.model;
        let [a, b] = [0., 6.].map(|z| {
            let (board, _) = panel(m, DVec3::Z * z);
            let (rail, _) = part(m, DVec3::Y * 4. + DVec3::Z * z, DVec3::X);
            m.make_object(&[board, rail].into(), false, "Frame")
                .unwrap()
        });
        let [face, plane] = [a, b].map(|id| {
            *m.expand_entities(&[id].into())
                .iter()
                .find(|id| m.faces.contains_key(id))
                .unwrap()
        });
        let point = m.faces[&face].vertices[0];
        let [p, q] = [a, b].map(|id| m.relation_position(id).unwrap());
        m.relate(point, plane, Distance, [Some(a), Some(b)])
            .unwrap();
        m.set_gap(point, 2., None).unwrap();
        close(m.relation_position(a).unwrap(), p + 4. * DVec3::Z);
        m.move_selection(&[a].into(), DVec3::Z).unwrap();
        close(m.relation_position(b).unwrap(), q + DVec3::Z);
        let saved = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(saved.model.relations[&point].scopes, [Some(a), Some(b)]);
        let m = &mut doc.model;
        m.relations.clear();
        m.relate(face, plane, Perpendicular, [Some(a), Some(b)])
            .unwrap();
        assert!(
            m.relation_pose(face)
                .unwrap()
                .axis
                .dot(m.relation_pose(plane).unwrap().axis)
                .abs()
                < EPS
        );
        m.rotate_selection(&[a].into(), DVec3::ZERO, DVec3::Y, 25.)
            .unwrap();
        m.validate().unwrap();
    }
}
