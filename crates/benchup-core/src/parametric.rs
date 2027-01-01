//! One geometric constraint per model ID. Capture in world coordinates and
//! check the complete candidate, so an incompatible edit never partly applies.
use crate::{DVec3, Model, document::EPS};
use glam::DMat3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Constraint {
    Length(f64),
    /// The keyed edge carries the handle. Two exterior vertices measure
    /// the span. Each group moves by its vector times the dimension delta.
    Overall {
        variable: String,
        axis: usize,
        /// Assembly axes in world coordinates, initially the identity.
        #[serde(default)]
        frame: DMat3,
        limits: [u64; 2],
        minimum: f64,
        moves: Vec<(DVec3, Vec<u64>)>,
    },
    /// Ordered bottom, shelf and top thickness edges.
    EqualSpacing(Vec<u64>),
    Direction(DVec3),
    Plane {
        origin: DVec3,
        normal: DVec3,
    },
    Coordinate {
        axis: usize,
        value: f64,
    },
    Fixed(Vec<(u64, DVec3)>),
    // Earlier project files and history deltas stored a bare variable name.
    #[serde(untagged)]
    Variable(String),
}

fn conflict() -> &'static str {
    tr!("pv.conflict")
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().count() <= 64
        && !name.chars().any(char::is_control)
}

impl Constraint {
    pub fn variable(&self) -> Option<&str> {
        match self {
            Self::Variable(name) | Self::Overall { variable: name, .. } => Some(name),
            _ => None,
        }
    }

    pub(crate) fn remap_assembly(&mut self, ids: &BTreeMap<u64, u64>) {
        let update = |id: &mut u64| {
            if let Some(&new) = ids.get(id) {
                *id = new;
            }
        };
        match self {
            Self::Overall { limits, moves, .. } => {
                limits.iter_mut().for_each(update);
                for (_, vertices) in moves {
                    vertices.iter_mut().for_each(update);
                }
            }
            Self::EqualSpacing(edges) => edges.iter_mut().for_each(update),
            _ => {}
        }
    }
}

impl Model {
    // Only a rigid transform of the assembly should carry its dimensions
    // with it. A partial edit must still satisfy the original span.
    pub(crate) fn transform_assembly_axes(&mut self, vertices: &BTreeSet<u64>, linear: DMat3) {
        if linear == DMat3::IDENTITY
            || !(linear.transpose() * linear).abs_diff_eq(DMat3::IDENTITY, EPS)
        {
            return;
        }
        for rule in self.constraints.values_mut() {
            if let Constraint::Overall {
                frame,
                limits,
                moves,
                ..
            } = rule
                && limits.iter().all(|id| vertices.contains(id))
                && moves
                    .iter()
                    .all(|(_, ids)| ids.iter().all(|id| vertices.contains(id)))
            {
                *frame = linear * *frame;
            }
        }
    }

    /// An overall dimension can drive both a mirrored part and stationary
    /// parts. Keep the measured span and make future resizes move each part
    /// in its own direction. Other constraints still validate the final edit.
    pub(crate) fn reflect_partial_dimensions(
        &mut self,
        selected: &BTreeSet<u64>,
        axis: crate::Axis,
    ) {
        let normal = axis.vector();
        let reflection = DMat3::from_diagonal(DVec3::ONE - 2. * normal);
        for constraint in self.constraints.values_mut() {
            let Constraint::Overall {
                axis: measurement,
                frame,
                limits,
                moves,
                ..
            } = constraint
            else {
                continue;
            };
            if limits.iter().all(|id| selected.contains(id))
                && moves
                    .iter()
                    .all(|(_, ids)| ids.iter().all(|id| selected.contains(id)))
            {
                // transform_assembly_axes already carried the whole assembly.
                continue;
            }
            // A stationary endpoint on the mirror plane is its own reflection.
            let local_normal = frame.transpose() * normal;
            let carry = local_normal[*measurement].abs() > EPS
                && limits.iter().any(|id| selected.contains(id))
                && limits.iter().all(|id| {
                    selected.contains(id) || self.vertices[id].position.dot(normal).abs() <= EPS
                });
            if !carry
                && !moves.iter().any(|(delta, ids)| {
                    delta.dot(local_normal).abs() > EPS
                        && ids.iter().any(|id| selected.contains(id))
                })
            {
                continue;
            }
            if carry {
                *frame = reflection * *frame;
            }
            let mut groups: Vec<(DVec3, Vec<u64>)> = Vec::new();
            for (direction, ids) in std::mem::take(moves) {
                let reflected = direction - 2. * local_normal * local_normal.dot(direction);
                for id in ids {
                    // If the frame was reflected, compensate the stationary
                    // vertices instead of reflecting selected vertices twice.
                    let delta = if selected.contains(&id) != carry {
                        reflected
                    } else {
                        direction
                    };
                    if let Some((_, group)) = groups.iter_mut().find(|(v, _)| *v == delta) {
                        group.push(id);
                    } else {
                        groups.push((delta, vec![id]));
                    }
                }
            }
            *moves = groups;
        }
    }

    /// The thickness edge on the bottom board defines the spacing axis.
    /// Orient it toward the top board regardless of the edge winding.
    pub fn shelf_axis(&self, edges: &[u64]) -> Option<DVec3> {
        let points = |id: &u64| {
            let e = self.edges.get(id)?;
            Some((
                self.vertices.get(&e.a)?.position,
                self.vertices.get(&e.b)?.position,
            ))
        };
        let (a, b) = points(edges.first()?)?;
        let (c, d) = points(edges.last()?)?;
        let axis = (b - a).try_normalize()?;
        Some(if axis.dot(c + d - a - b) < 0. {
            -axis
        } else {
            axis
        })
    }

    // Witness edges measure actual board thickness, so the
    // openings stay equal even when shelf thicknesses differ.
    fn shelf_layout(&self, edges: &[u64]) -> Option<(f64, Vec<(u64, DVec3)>)> {
        if edges.len() < 3 {
            return None;
        }
        let axis = self.shelf_axis(edges)?;
        let spans = edges
            .iter()
            .map(|id| {
                let e = self.edges.get(id)?;
                let a = self.vertices.get(&e.a)?.position.dot(axis);
                let b = self.vertices.get(&e.b)?.position.dot(axis);
                ((a - b).abs() > EPS).then_some((a.min(b), a.max(b)))
            })
            .collect::<Option<Vec<_>>>()?;
        let bottom = spans[0].1;
        let top = spans.last()?.0;
        let inside = &spans[1..spans.len() - 1];
        let thickness = inside.iter().map(|(a, b)| b - a).sum::<f64>();
        let gap = (top - bottom - thickness) / (edges.len() - 1) as f64;
        if gap <= EPS {
            return None;
        }
        let mut cursor = bottom;
        let mut shifts = Vec::new();
        for (&edge, &(a, b)) in edges[1..].iter().zip(inside) {
            cursor += gap;
            shifts.push((edge, axis * (cursor - a)));
            cursor += b - a;
        }
        Some((gap, shifts))
    }

    pub fn shelf_gap(&self, edges: &[u64]) -> Option<f64> {
        self.shelf_layout(edges).map(|(gap, _)| gap)
    }

    pub(crate) fn distribute_shelves(&mut self) -> Result<()> {
        let mut shifts = Vec::new();
        for constraint in self.constraints.values() {
            if let Constraint::EqualSpacing(edges) = constraint {
                let (_, layout) = self.shelf_layout(edges).ok_or(tr!("pv.too_small"))?;
                shifts.extend(layout);
            }
        }
        for (edge, delta) in shifts {
            if delta.length() <= EPS {
                continue;
            }
            let object = self.parent(edge).ok_or_else(conflict)?;
            self.apply_selection_transform(
                &[object].into(),
                |p| p + delta,
                |frame| frame.translated(delta),
            )?;
        }
        Ok(())
    }

    pub(crate) fn prune_constraints(&mut self) {
        let present = |id: &u64| self.edges.contains_key(id) || self.faces.contains_key(id)
            || self.vertices.contains_key(id) || self.objects.contains_key(id);
        self.relations.retain(|id, link| {
            present(id) && present(&link.reference)
                && link.scopes.iter().flatten().all(|s| self.objects.contains_key(s))
                && link.members().all(|member| self.objects.contains_key(&member))
        });
        self.constraints.retain(|id, constraint| {
            match constraint {
                Constraint::Overall { limits, moves, .. } => {
                    for (_, ids) in moves.iter_mut() {
                        ids.retain(|v| self.vertices.contains_key(v));
                    }
                    moves.retain(|(_, ids)| !ids.is_empty());
                    return self.edges.contains_key(id)
                        && !moves.is_empty()
                        && limits.iter().all(|v| self.vertices.contains_key(v));
                }
                Constraint::EqualSpacing(edges) => {
                    return self.edges.contains_key(id)
                        && edges.iter().all(|e| self.edges.contains_key(e));
                }
                _ => {}
            }
            present(id)
        });
    }

    pub fn fixed_constraint(&self, id: u64) -> Option<Constraint> {
        let vertices = if let Some(e) = self.edges.get(&id) {
            vec![e.a, e.b]
        } else if let Some(f) = self.faces.get(&id) {
            f.vertices
                .iter()
                .chain(f.holes.iter().flatten())
                .copied()
                .collect()
        } else if self.vertices.contains_key(&id) {
            vec![id]
        } else if self.objects.contains_key(&id) {
            let vertices = self.selection_vertices(&[id].into());
            if vertices.is_empty() {
                return None;
            }
            vertices.into_iter().collect()
        } else {
            return None;
        };
        Some(Constraint::Fixed(
            vertices
                .into_iter()
                .map(|v| Some((v, self.vertices.get(&v)?.position)))
                .collect::<Option<_>>()?,
        ))
    }

    fn satisfies(&self, id: u64, c: &Constraint) -> bool {
        use Constraint::*;
        let same_length = |length: f64| {
            (EPS..=1e10).contains(&length)
                && self
                    .edges
                    .get(&id)
                    .is_some_and(|edge| (self.edge_length(edge) - length).abs() <= EPS)
        };
        match c {
            Overall {
                axis,
                frame,
                limits: [lo, hi],
                variable,
                minimum,
                moves,
            } => {
                let (Some(a), Some(b), Some(length)) = (
                    self.vertices.get(lo),
                    self.vertices.get(hi),
                    self.length_variables.get(variable),
                ) else {
                    return false;
                };
                *axis < 3
                    && self.edges.contains_key(&id)
                    && *minimum > 0.
                    && length >= minimum
                    && (frame.transpose() * *frame).abs_diff_eq(DMat3::IDENTITY, EPS)
                    && ((b.position - a.position).dot(frame.col(*axis)) - length).abs() <= EPS
                    && !moves.is_empty()
                    && moves.iter().all(|(d, ids)| {
                        d.is_finite() && ids.iter().all(|v| self.vertices.contains_key(v))
                    })
            }
            EqualSpacing(edges) => {
                self.edges.contains_key(&id)
                    && self.shelf_layout(edges).is_some_and(|(_, shifts)| {
                        shifts.iter().all(|(_, shift)| shift.length() <= EPS)
                    })
            }
            Length(length) => same_length(*length),
            Variable(name) => self
                .length_variables
                .get(name)
                .is_some_and(|&length| same_length(length)),
            Direction(dir) => {
                dir.is_normalized()
                    && self.edges.get(&id).is_some_and(|edge| {
                        let (a, b) = self.points(edge);
                        (b - a).normalize().cross(*dir).length() <= EPS
                    })
            }
            Plane { origin, normal } => {
                normal.is_normalized()
                    && self.faces.get(&id).is_some_and(|face| {
                        face.vertices
                            .iter()
                            .chain(face.holes.iter().flatten())
                            .all(|v| {
                                self.vertices.get(v).is_some_and(|v| {
                                    (v.position - *origin).dot(*normal).abs() <= EPS
                                })
                            })
                    })
            }
            Coordinate { axis, value } => {
                *axis < 3
                    && self
                        .vertices
                        .get(&id)
                        .is_some_and(|v| (v.position[*axis] - value).abs() <= EPS)
            }
            Fixed(points) => {
                matches!(self.fixed_constraint(id),Some(Fixed(actual)) if actual.len()==points.len() &&
                actual.iter().zip(points).all(|((v,a),(w,b))|v==w&&a.distance(*b)<=EPS))
            }
        }
    }

    pub(crate) fn validate_affected_constraints(&self, affected: &[u64]) -> Result<()> {
        for &id in affected {
            if !self.satisfies(id, &self.constraints[&id]) {
                return Err(conflict());
            }
        }
        Ok(())
    }

    pub fn validate_constraints(&self) -> Result<()> {
        self.validate_relations()?;
        let mut names = BTreeSet::new();
        for (name, length) in &self.length_variables {
            if !valid_name(name) || !names.insert(name.to_lowercase()) {
                return Err(tr!("pv.invalid"));
            }
            if !(EPS..=1e10).contains(length) {
                return Err(tr!("core.document.invalid_edge"));
            }
        }
        if self
            .constraints
            .iter()
            .all(|(&id, c)| self.satisfies(id, c))
        {
            Ok(())
        } else {
            Err(conflict())
        }
    }

    pub fn constrain(&mut self, id: u64, constraint: Constraint) -> Result<()> {
        let length = match &constraint {
            Constraint::Length(l) => Some(*l),
            Constraint::Variable(name) => {
                Some(*self.length_variables.get(name).ok_or_else(conflict)?)
            }
            _ => None,
        };
        if self.satisfies(id, &constraint) {
            self.constraints.insert(id, constraint);
            return Ok(());
        }
        let length = length
            .filter(|l| (EPS..=1e10).contains(l) && self.edges.contains_key(&id))
            .ok_or_else(conflict)?;
        let mut next = self.clone();
        next.constraints.insert(id, constraint);
        next.drive_edges(vec![id], length, self, BTreeSet::new())?;
        *self = next;
        Ok(())
    }
    pub fn define_length(&mut self, previous: Option<&str>, name: &str, length: f64) -> Result<()> {
        let name = name.trim();
        if !valid_name(name)
            || self.length_variables.keys().any(|key| {
                Some(key.as_str()) != previous && key.to_lowercase() == name.to_lowercase()
            })
        {
            return Err(tr!("pv.invalid"));
        }
        if !(EPS..=1e10).contains(&length) {
            return Err(tr!("core.document.invalid_edge"));
        }
        let mut next = self.clone();
        let mut moved = BTreeSet::new();
        if let Some(old) = previous {
            let original = next.length_variables.remove(old).ok_or(tr!("pv.invalid"))?;
            for link in next.relations.values_mut() {
                if link.variable.as_deref() == Some(old) {
                    link.variable = Some(name.to_owned());
                }
            }
            for c in next.constraints.values_mut() {
                match c {
                    Constraint::Variable(key) if key == old => *key = name.to_owned(),
                    Constraint::Overall {
                        variable,
                        minimum,
                        frame,
                        moves,
                        ..
                    } if variable == old => {
                        if length < *minimum {
                            return Err(tr!("pv.too_small"));
                        }
                        *variable = name.to_owned();
                        if length == original {
                            continue;
                        }
                        for (direction, ids) in moves {
                            let shift = *frame * *direction * (length - original);
                            for &id in ids.iter() {
                                next.vertices.get_mut(&id).ok_or_else(conflict)?.position += shift;
                                moved.insert(id);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        next.length_variables.insert(name.to_owned(), length);
        let ids = next
            .constraints
            .iter()
            .filter_map(|(&id, c)| matches!(c,Constraint::Variable(key) if key==name).then_some(id))
            .collect();
        next.drive_edges(ids, length, self, moved)?;
        *self = next;
        Ok(())
    }

    fn drive_edges(
        &mut self,
        ids: Vec<u64>,
        length: f64,
        before: &Self,
        mut moved: BTreeSet<u64>,
    ) -> Result<()> {
        // A binding at the existing length changes appearance only.
        if moved.is_empty()
            && ids
                .iter()
                .all(|id| (self.edge_length(&self.edges[id]) - length).abs() < EPS)
        {
            return self.resolve_relations(before);
        }
        let mut graph: BTreeMap<u64, Vec<(u64, u64)>> = BTreeMap::new();
        if !ids.is_empty() {
            for e in self.edges.values() {
                graph.entry(e.a).or_default().push((e.b, e.id));
                graph.entry(e.b).or_default().push((e.a, e.id));
            }
        }
        for id in ids {
            let edge = &self.edges[&id];
            // Grow away from a pinned endpoint, including when the edge was
            // originally drawn towards that endpoint.
            let pinned = |id| matches!(self.constraints.get(&id), Some(Constraint::Fixed(_)));
            let (start, end) = if pinned(edge.b) {
                (edge.b, edge.a)
            } else {
                (edge.a, edge.b)
            };
            let (a, b) = (self.vertices[&start].position, self.vertices[&end].position);
            let current = a.distance(b);
            if (current - length).abs() < EPS {
                continue;
            }
            let axis = (b - a) / current;
            // Cutting a bridge leaves two components. Translate the far one
            // rigidly. On a closed loop scale along the edge axis, preserving
            // planar faces, parallel sides and perpendicular dimensions.
            let mut stack = vec![end];
            let mut side = BTreeSet::new();
            while let Some(v) = stack.pop() {
                if side.insert(v) {
                    stack.extend(
                        graph[&v]
                            .iter()
                            .filter_map(|&(other, e)| (e != id).then_some(other)),
                    );
                }
            }
            let closed = side.contains(&start);
            for v in side {
                let p = &mut self.vertices.get_mut(&v).unwrap().position;
                let factor = if closed {
                    (*p - a).dot(axis) / current
                } else {
                    1.
                };
                if factor != 0. {
                    *p += axis * ((length - current) * factor);
                    moved.insert(v);
                }
            }
        }
        if !self.locked.is_empty() && !moved.is_disjoint(&self.selection_vertices(&self.locked)) {
            return Err(tr!(
                "core.modeling.unlock_the_connected_geometry_before_editing_it"
            ));
        }
        // A bore is a separate loop in the edge graph. Triangulation alone
        // can silently ignore a hole left outside the resized stock.
        for face in self.faces.values().filter(|face| !face.holes.is_empty()) {
            if face
                .vertices
                .iter()
                .chain(face.holes.iter().flatten())
                .any(|id| moved.contains(id))
                && face
                    .holes
                    .iter()
                    .any(|ring| !crate::faces::contains_ring(self, &face.vertices, ring))
            {
                return Err(conflict());
            }
        }
        let contexts: BTreeSet<_> = self
            .edges
            .values()
            .filter(|edge| moved.contains(&edge.a) || moved.contains(&edge.b))
            .filter_map(|edge| self.parent(edge.id))
            .collect();
        self.synchronize_after_edit(contexts, Some(before))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DVec3, Document};
    #[test]
    fn shared_resize_rename_undo_redo_and_erase_round_trip() {
        let mut doc = Document::default();
        let m = &mut doc.model;
        let first = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let second = m.add_edge(DVec3::Z, DVec3::Z + DVec3::Y).unwrap();
        m.define_length(None, " Rail ", 2.).unwrap();
        m.constrain(first, Constraint::Variable("Rail".into()))
            .unwrap();
        m.constrain(second, Constraint::Variable("Rail".into()))
            .unwrap();
        let before = m.clone();
        m.define_length(Some("Rail"), "Width", 3.).unwrap();
        doc.history
            .record_attributed("Resize", before.clone(), m, None, None);
        let mut saved = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert!(saved.history.undo(&mut saved.model));
        assert_eq!(saved.model, before);
        assert!(saved.history.redo(&mut saved.model));
        for id in [first, second] {
            assert_eq!(
                saved.model.constraints[&id],
                Constraint::Variable("Width".into())
            );
            assert_eq!(saved.model.edge_length(&saved.model.edges[&id]), 3.);
        }
        saved.model.erase(&BTreeSet::from([second]));
        assert!(!saved.model.constraints.contains_key(&second));
        saved.model.validate().unwrap();
    }

    #[test]
    fn closed_loop_preserves_rectangle_and_conflicts_are_atomic() {
        let mut m = Model::default();
        let first = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let side = m.add_edge(DVec3::X, DVec3::X + DVec3::Y).unwrap();
        let opposite = m.add_edge(DVec3::X + DVec3::Y, DVec3::Y).unwrap();
        m.add_edge(DVec3::Y, DVec3::ZERO).unwrap();
        m.define_length(None, "Width", 2.).unwrap();
        m.constrain(first, Constraint::Variable("Width".into()))
            .unwrap();
        assert_eq!(m.edge_length(&m.edges[&side]), 1.);
        assert_eq!(m.edge_length(&m.edges[&opposite]), 2.);
        m.define_length(None, "Other", 4.).unwrap();
        let before = m.clone();
        assert!(
            m.constrain(opposite, Constraint::Variable("Other".into()))
                .is_err()
        );
        assert!(m.define_length(None, "width", 3.).is_err());
        assert!(m.define_length(None, "", 1.).is_err());
        assert!(m.define_length(None, "Invalid", f64::NAN).is_err());
        assert_eq!(m, before);
        m.constrain(opposite, Constraint::Variable("Width".into()))
            .unwrap();
        m.define_length(Some("Width"), "Width", 5.).unwrap();
        assert_eq!(m.edge_length(&m.edges[&opposite]), 5.);
    }

    #[test]
    fn chain_preserves_downstream_lengths_and_respects_locks() {
        let mut m = Model::default();
        let a = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let b = m.add_edge(DVec3::X, 2. * DVec3::X).unwrap();
        m.define_length(None, "Segment", 3.).unwrap();
        m.locked.insert(b);
        let before = m.clone();
        assert!(
            m.constrain(a, Constraint::Variable("Segment".into()))
                .is_err()
        );
        assert_eq!(m, before);
        m.locked.clear();
        m.constrain(a, Constraint::Variable("Segment".into()))
            .unwrap();
        assert_eq!(m.edge_length(&m.edges[&b]), 1.);
        m.constrain(b, Constraint::Variable("Segment".into()))
            .unwrap();
        m.define_length(Some("Segment"), "Segment", 2.).unwrap();
        assert_eq!(m.points(&m.edges[&b]).1, 4. * DVec3::X);
    }

    #[test]
    fn plane_and_axis_allow_only_in_plane_moves() {
        let mut m = Model::default();
        let edge = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        m.add_edge(DVec3::X, DVec3::Y).unwrap();
        m.add_edge(DVec3::Y, DVec3::ZERO).unwrap();
        let face = *m.faces.keys().next().unwrap();
        let v = m.edges[&edge].a;
        let selection = BTreeSet::from([face]);
        m.constrain(
            face,
            Constraint::Plane {
                origin: DVec3::ZERO,
                normal: DVec3::Z,
            },
        )
        .unwrap();
        m.constrain(v, Constraint::Coordinate { axis: 0, value: 0. })
            .unwrap();
        let before = m.clone();
        assert!(m.move_selection(&selection, DVec3::Z).is_err());
        assert!(m.move_selection(&selection, DVec3::X).is_err());
        assert_eq!(m, before);
        m.move_selection(&selection, DVec3::Y).unwrap();
        m.constrain(face, m.fixed_constraint(face).unwrap())
            .unwrap();
        assert!(m.move_selection(&selection, DVec3::Y).is_err());
        let doc = Document {
            model: m,
            ..Default::default()
        };
        let mut saved = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(saved.model.constraints, doc.model.constraints);
        saved.model.erase(&BTreeSet::from([face, edge]));
        assert!(!saved.model.constraints.contains_key(&face));
        saved.model.validate().unwrap();
    }

    #[test]
    fn pin_at_far_end_reverses_resize_and_rotation_obeys_direction() {
        let mut m = Model::default();
        let id = m.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let (a, b) = (m.edges[&id].a, m.edges[&id].b);
        m.constrain(b, m.fixed_constraint(b).unwrap()).unwrap();
        m.constrain(id, Constraint::Length(2.)).unwrap();
        assert_eq!(m.points(&m.edges[&id]), (-DVec3::X, DVec3::X));
        m.constrain(a, m.fixed_constraint(a).unwrap()).unwrap();
        let before = m.clone();
        assert!(m.constrain(id, Constraint::Length(3.)).is_err());
        assert_eq!(m, before);
        m.constraints.clear();
        m.constrain(id, Constraint::Direction(DVec3::X)).unwrap();
        assert!(
            m.rotate_selection(&BTreeSet::from([id]), DVec3::ZERO, DVec3::Z, 45.)
                .is_err()
        );
        m.erase(&BTreeSet::from([id]));
        assert!(m.constraints.is_empty());
    }

    #[test]
    fn legacy_variable_links_and_history_load_as_constraints() {
        let mut d = Document::default();
        let edge = d.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        d.model.define_length(None, "span", 2.).unwrap();
        let before = d.model.clone();
        d.model
            .constrain(edge, Constraint::Variable("span".into()))
            .unwrap();
        d.history.record("link", before.clone(), &d.model);
        let json = serde_json::to_string(&d)
            .unwrap()
            .replace("constraints", "edge_variables");
        let mut restored = Document::from_json(&json).unwrap();
        assert_eq!(restored.model, d.model);
        assert!(restored.history.undo(&mut restored.model));
        assert_eq!(restored.model, before);
    }
}
