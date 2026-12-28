//! One geometric constraint per model ID. Capture in world coordinates and
//! check the complete candidate, so an incompatible edit never partly applies.
use crate::{DVec3, Model, document::EPS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Constraint {
    Length(f64),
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

impl Model {
    pub(crate) fn prune_constraints(&mut self) {
        self.relations.retain(|id, link| {
            self.edges.contains_key(id) && self.edges.contains_key(&link.reference)
        });
        self.constraints.retain(|id, _| {
            self.edges.contains_key(id)
                || self.faces.contains_key(id)
                || self.vertices.contains_key(id)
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
        next.drive_edges(vec![id], length, self)?;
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
        if let Some(old) = previous {
            next.length_variables.remove(old).ok_or(tr!("pv.invalid"))?;
            for link in next.relations.values_mut() {
                if link.variable.as_deref() == Some(old) {
                    link.variable = Some(name.to_owned());
                }
            }
            for c in next.constraints.values_mut() {
                if let Constraint::Variable(key) = c
                    && key == old
                {
                    *key = name.to_owned();
                }
            }
        }
        next.length_variables.insert(name.to_owned(), length);
        let ids = next
            .constraints
            .iter()
            .filter_map(|(&id, c)| matches!(c,Constraint::Variable(key) if key==name).then_some(id))
            .collect();
        next.drive_edges(ids, length, self)?;
        *self = next;
        Ok(())
    }

    fn drive_edges(&mut self, ids: Vec<u64>, length: f64, before: &Self) -> Result<()> {
        // A binding at the existing length changes appearance only.
        if ids
            .iter()
            .all(|id| (self.edge_length(&self.edges[id]) - length).abs() < EPS)
        {
            return self.resolve_relations(before);
        }
        let mut graph: BTreeMap<u64, Vec<(u64, u64)>> = BTreeMap::new();
        for e in self.edges.values() {
            graph.entry(e.a).or_default().push((e.b, e.id));
            graph.entry(e.b).or_default().push((e.a, e.id));
        }
        let mut moved = BTreeSet::new();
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
            if face.vertices.iter().chain(face.holes.iter().flatten()).any(|id| moved.contains(id))
                && face.holes.iter().any(|ring| {
                    !crate::faces::contains_ring(self, &face.vertices, ring)
                })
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
