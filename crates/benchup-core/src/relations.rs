//! Edge mates form a forest of parts. Each edit propagates outwards from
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
    gap: f64,
    reversed: bool,
    // Offset and rotation in the reference frame, independent of world axes.
    offset: DVec3,
    rotation: DQuat,
}

#[derive(Clone, Copy)]
struct Pose {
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
    pub fn gap(&self, model: &Model) -> f64 {
        self.variable
            .as_ref()
            .and_then(|name| model.length_variables.get(name))
            .copied()
            .unwrap_or(self.gap)
    }

    // Desired midpoint and rotation delta of the follower. Angular mates
    // leave translation free. Coincidence never stretches unequal edges.
    fn target(&self, m: &Model, source: u64, inverse: bool) -> Result<(DVec3, DQuat)> {
        use RelationKind::*;
        let a = m.edge_pose(source)?;
        let b = m.edge_pose(self.reference)?;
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

#[derive(Default)]
struct Assembly {
    // For grouped geometry the selection is the part itself. For loose
    // geometry move the entire connected component, including shared corners.
    selections: BTreeMap<u64, BTreeSet<u64>>,
    owner: BTreeMap<u64, u64>,
    links: BTreeMap<u64, Vec<(u64, u64, bool)>>,
}

impl Assembly {
    fn new(m: &Model) -> Result<Self> {
        let mut graph = Self::default();
        let mut incident = BTreeMap::<u64, Vec<u64>>::new();
        for id in m.related_edges() {
            if !m.edges.contains_key(&id) {
                return Err(conflict());
            }
            if graph.owner.contains_key(&id) {
                continue;
            }
            if let Some(part) = m.parent(id) {
                graph.owner.insert(id, part);
                graph.selections.entry(part).or_default().insert(part);
                continue;
            }
            if incident.is_empty() {
                for e in m.edges.values() {
                    incident.entry(e.a).or_default().push(e.id);
                    incident.entry(e.b).or_default().push(e.id);
                }
            }
            let mut stack = vec![id];
            let body = graph.selections.entry(id).or_default();
            while let Some(edge) = stack.pop() {
                if body.insert(edge) {
                    graph.owner.insert(edge, id);
                    let e = &m.edges[&edge];
                    for v in [e.a, e.b] {
                        if let Some(edges) = incident.remove(&v) {
                            stack.extend(edges);
                        }
                    }
                }
            }
        }
        for (&id, link) in &m.relations {
            let a = graph.owner[&id];
            let b = graph.owner[&link.reference];
            if a == b {
                return Err(tr!("rel.separate"));
            }
            graph.links.entry(a).or_default().push((b, id, true));
            graph.links.entry(b).or_default().push((a, id, false));
        }
        Ok(graph)
    }

    fn walk(
        &self,
        roots: impl IntoIterator<Item = u64>,
        mut visit: impl FnMut(u64, bool, &BTreeSet<u64>) -> Result<()>,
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
                    visit(id, inverse, &self.selections[&next])?;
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
                    self.relations[&id].kind,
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
            .collect()
    }
    fn edge_pose(&self, id: u64) -> Result<Pose> {
        let edge = self.edges.get(&id).ok_or_else(conflict)?;
        let (a, b) = self.points(edge);
        let axis = (b - a).try_normalize().ok_or_else(conflict)?;
        let mut free_roll = false;
        let frame = if let Some(parent) = self.parent(id) {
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
        } else {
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
        };
        Ok(Pose {
            center: (a + b) * 0.5,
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
        graph.walk([], |id, _, _| {
            let r = &self.relations[&id];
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
            if center.distance(self.edge_pose(id)?.center) > EPS || turn.xyz().length() > EPS {
                return Err(conflict());
            }
            Ok(())
        })
    }

    pub fn relate_edges(&mut self, source: u64, reference: u64, kind: RelationKind) -> Result<()> {
        let a = self.edge_pose(source)?;
        let b = self.edge_pose(reference)?;
        let delta = a.center - b.center;
        let gap = delta.cross(b.axis).length();
        let offset = if kind == RelationKind::Distance {
            normal(delta, b.axis)
        } else {
            delta
        };
        self.set_relation(
            source,
            EdgeRelation {
                reference,
                kind,
                variable: None,
                // Start coincident lines with a visible 10 mm clearance.
                gap: if gap > EPS && kind == RelationKind::Distance {
                    gap
                } else {
                    0.01
                },
                reversed: a.axis.dot(b.axis) < 0.,
                offset: b.frame.inverse() * offset,
                rotation: b.frame.inverse() * a.frame,
            },
        )
    }

    pub(crate) fn remap_relations(
        &mut self,
        links: BTreeMap<u64, EdgeRelation>,
        remap: &BTreeMap<u64, u64>,
    ) {
        for (old, mut link) in links {
            let source = remap.get(&old).copied().unwrap_or(old);
            let reference = remap
                .get(&link.reference)
                .copied()
                .unwrap_or(link.reference);
            if old == source && reference == link.reference {
                continue;
            }
            self.relations.remove(&old);
            // Loose edges absorbed into one part no longer have independent poses.
            if self
                .parent(source)
                .is_some_and(|p| self.parent(reference) == Some(p))
            {
                continue;
            }
            let (Ok(a), Ok(b)) = (self.edge_pose(source), self.edge_pose(reference)) else {
                continue;
            };
            link.reference = reference;
            link.rotation = b.frame.inverse() * a.frame;
            let delta = a.center - b.center;
            link.offset = b.frame.inverse()
                * if link.kind == RelationKind::Distance {
                    normal(delta, b.axis)
                } else {
                    delta
                };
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
        for (&id, r) in &self.relations {
            if before.relations.get(&id) != Some(r) || r.gap(before) != r.gap(self) {
                roots.push(graph.owner[&r.reference]);
            }
        }
        for id in self.related_edges() {
            let now = self.edge_pose(id)?;
            if before.edge_pose(id).is_ok_and(|old| {
                old.center != now.center || old.axis != now.axis || old.frame != now.frame
            }) {
                roots.push(graph.owner[&id]);
            }
        }
        let mut moved = false;
        graph.walk(roots, |id, inverse, selection| {
            let r = &self.relations[&id];
            let (center, turn) = r.target(self, id, inverse)?;
            let reference = r.reference;
            let rigid = r.kind == RelationKind::Rigid;
            let follower = self.edge_pose(if inverse { reference } else { id })?;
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
                let a = self.edge_pose(id)?;
                let b = self.edge_pose(reference)?;
                let link = self.relations.get_mut(&id).unwrap();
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
        let anchor = m.edge_pose(reference).unwrap();
        m.relate_edges(source, reference, Coincident).unwrap();
        close(m.edge_pose(source).unwrap().center, anchor.center);
        close(m.edge_pose(reference).unwrap().center, anchor.center);
        m.reverse_relation(source).unwrap();
        close(m.edge_pose(source).unwrap().axis, -anchor.axis);
        let mut preview = m.clone();
        let movement = crate::modeling::MovePreview::new(&m, &[a].into()).unwrap();
        movement.update(&mut preview, DVec3::X).unwrap();
        m.move_selection(&[a].into(), DVec3::X).unwrap();
        assert_eq!(m.vertices, preview.vertices);
        assert!(crate::modeling::ScalePreview::new(&m, &[a].into()).is_err());
        close(
            m.edge_pose(reference).unwrap().center,
            anchor.center + DVec3::X,
        );
        m.rotate_selection(&[b].into(), DVec3::ZERO, DVec3::X, 35.)
            .unwrap();
        m.constrain(source, Constraint::Length(2.)).unwrap();
        assert!((m.edge_length(&m.edges[&reference]) - 3.).abs() < EPS);
        close(
            m.edge_pose(source).unwrap().center,
            m.edge_pose(reference).unwrap().center,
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
            m.edge_pose(reference).unwrap().center,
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
            m.edge_pose(source).unwrap().center,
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
            let anchor = m.edge_pose(c).unwrap();
            m.move_selection(&[a, b].into(), DVec3::Y).unwrap();
            close(m.edge_pose(c).unwrap().center, anchor.center);
            m.rotate_selection(&[c].into(), DVec3::ZERO, DVec3::Z, 32.)
                .unwrap();
            m.validate().unwrap();
            let dot = m
                .edge_pose(a)
                .unwrap()
                .axis
                .dot(m.edge_pose(c).unwrap().axis);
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
}
