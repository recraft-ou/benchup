//! Merge vertices that sit on top of (or can be told to collapse onto) each other.
use crate::Model;
use std::collections::{BTreeMap, BTreeSet};

/// What `Model::weld_vertices` changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Welded {
    pub vertices: usize,
    pub edges_removed: usize,
    pub faces_removed: usize,
    /// Faces left on the same ring of vertices, e.g. the two sides of a sheet.
    pub double_faces: Vec<(u64, u64)>,
}

impl Model {
    /// Merge the vertices of `selected` that lie within `tolerance` (metres) of
    /// each other, and each `(from, to)` pair of `pairs` whatever the distance.
    /// The vertex with the lower id (or `to`) survives. Edges that collapse to
    /// a point or repeat another edge, and faces left with fewer than three
    /// corners or no area, are removed; faces that now share the same ring are
    /// reported, not removed.
    ///
    /// A `from` vertex may only belong to faces that also contain `to`, so a
    /// forced merge never drags a face out of shape.
    pub fn weld_vertices(
        &mut self,
        selected: &BTreeSet<u64>,
        tolerance: f64,
        pairs: &[(u64, u64)],
    ) -> Result<Welded, &'static str> {
        if selected.is_empty() {
            return Ok(Welded::default());
        }
        if self.selection_protected(selected) {
            return Err("Unlock the selection before welding it");
        }
        // Vertex ids are the document's own, so weld in place; a component's
        // other instances would not follow, so those are left to be exploded first.
        let inside_component = self
            .edit_path()
            .iter()
            .chain(&self.expand_entities(selected))
            .any(|id| self.objects.get(id).is_some_and(|o| matches!(o.kind, crate::ObjectKind::Component { .. })));
        if inside_component {
            return Err("Welding does not reach into components; explode the component first");
        }
        let mut next = self.clone();
        let total = next.weld_entities(selected, tolerance, pairs)?;
        if total.vertices > 0 {
            next.validate()?;
            *self = next;
        }
        Ok(total)
    }

    fn weld_entities(
        &mut self,
        selected: &BTreeSet<u64>,
        tolerance: f64,
        pairs: &[(u64, u64)],
    ) -> Result<Welded, &'static str> {
        let all = self.expand_entities(selected);
        let edge_ids: Vec<u64> = all.iter().copied().filter(|id| self.edges.contains_key(id)).collect();
        let face_ids: Vec<u64> = all.iter().copied().filter(|id| self.faces.contains_key(id)).collect();
        let vertices: BTreeSet<u64> = edge_ids
            .iter()
            .flat_map(|id| [self.edges[id].a, self.edges[id].b])
            .chain(face_ids.iter().flat_map(|id| {
                let face = &self.faces[id];
                std::iter::once(&face.vertices).chain(&face.holes).flatten().copied().collect::<Vec<_>>()
            }))
            .collect();
        let protected: BTreeSet<u64> = self
            .dimensions
            .values()
            .flat_map(|d| d.anchors().flat_map(|anchor| &anchor.weights))
            .chain(self.texts.values().flat_map(|text| text.anchor.weights.iter()))
            .map(|(id, _)| *id)
            .collect();
        let mut into: BTreeMap<u64, u64> = BTreeMap::new();
        for &(from, to) in pairs {
            if from == to || !vertices.contains(&from) || !vertices.contains(&to) {
                return Err("Both vertices of a pair must belong to the selected objects");
            }
            if protected.contains(&from) {
                return Err("A dimension or text is anchored to that vertex");
            }
            if self.faces.values().any(|face| {
                let has = |v: u64| std::iter::once(&face.vertices).chain(&face.holes).flatten().any(|id| *id == v);
                has(from) && !has(to)
            }) {
                return Err("That vertex also belongs to faces that do not contain the target; welding would distort them");
            }
            into.insert(from, to);
        }
        if tolerance > 0. {
            let list: Vec<u64> = vertices.iter().copied().filter(|v| !protected.contains(v)).collect();
            for (i, &keep) in list.iter().enumerate() {
                if into.contains_key(&keep) {
                    continue;
                }
                for &other in &list[i + 1..] {
                    if !into.contains_key(&other)
                        && self.vertices[&keep].position.distance(self.vertices[&other].position) <= tolerance
                    {
                        into.insert(other, keep);
                    }
                }
            }
        }
        let resolve = |mut v: u64| {
            while let Some(next) = into.get(&v) {
                v = *next;
            }
            v
        };
        let mut done = Welded { vertices: into.len(), ..Default::default() };
        if into.is_empty() {
            return Ok(done);
        }
        // Edges: rewire, then drop the ones that collapsed or repeat another.
        let mut seen: BTreeSet<(u64, u64)> = BTreeSet::new();
        let mut dropped = vec![];
        for edge in self.edges.values_mut() {
            edge.a = resolve(edge.a);
            edge.b = resolve(edge.b);
            if edge.a == edge.b || !seen.insert((edge.a.min(edge.b), edge.a.max(edge.b))) {
                dropped.push(edge.id);
            }
        }
        for id in &dropped {
            self.edges.remove(id);
            self.routes.remove(id);
            self.entity_tags.remove(id);
            self.hidden.remove(id);
            self.locked.remove(id);
            for object in self.objects.values_mut() {
                object.entities.remove(id);
                object.definition_entities.retain(|_, entity| entity != id);
            }
        }
        done.edges_removed = dropped.len();
        // Faces: rewire rings, drop repeated neighbours, then the faces with no area left.
        let mut gone = BTreeSet::new();
        for id in self.faces.keys().copied().collect::<Vec<_>>() {
            let face = self.faces.get_mut(&id).unwrap();
            let mut changed = false;
            for ring in std::iter::once(&mut face.vertices).chain(face.holes.iter_mut()) {
                if !ring.iter().any(|v| into.contains_key(v)) {
                    continue;
                }
                changed = true;
                let mut next: Vec<u64> = vec![];
                for v in ring.iter().map(|v| resolve(*v)) {
                    if next.last() != Some(&v) {
                        next.push(v);
                    }
                }
                while next.len() > 1 && next.first() == next.last() {
                    next.pop();
                }
                *ring = next;
            }
            face.holes.retain(|ring| ring.len() >= 3);
            if changed && face.vertices.len() < 3 {
                gone.insert(id);
            }
        }
        // A face the merge left flat as a line, or bent out of its plane, cannot stay.
        // Slivers go; a real face that would bend means the tolerance is too large.
        for id in self.faces.keys().copied().collect::<Vec<_>>() {
            if gone.contains(&id) {
                continue;
            }
            let face = &self.faces[&id];
            let rings: Vec<&Vec<u64>> = std::iter::once(&face.vertices).chain(&face.holes).collect();
            if !rings.iter().any(|ring| ring.iter().any(|v| into.values().any(|to| to == v))) {
                continue;
            }
            if rings.iter().all(|ring| crate::faces::plane(self, ring).is_some()) {
                continue;
            }
            let ring = &face.vertices;
            let origin = self.vertices[&ring[0]].position;
            let area = (1..ring.len() - 1)
                .map(|i| (self.vertices[&ring[i]].position - origin).cross(self.vertices[&ring[i + 1]].position - origin))
                .sum::<crate::DVec3>()
                .length()
                / 2.;
            if area > 1.0e-6 {
                return Err("Welding would bend a face out of its plane; use a smaller tolerance or explicit pairs");
            }
            gone.insert(id);
        }
        done.faces_removed = gone.len();
        // `erase` would climb from a face to its enclosing group, so drop the faces directly.
        for id in &gone {
            self.faces.remove(id);
            self.face_colors.remove(id);
            self.wood_glue.remove(id);
            self.reference_images.remove(id);
            self.entity_tags.remove(id);
            self.hidden.remove(id);
            self.locked.remove(id);
        }
        for object in self.objects.values_mut() {
            object.entities.retain(|id| !gone.contains(id));
        }
        for from in into.keys() {
            self.vertices.remove(from);
        }
        let mut rings: BTreeMap<Vec<u64>, u64> = BTreeMap::new();
        for id in face_ids.iter().filter(|id| self.faces.contains_key(id)) {
            let mut key = self.faces[id].vertices.clone();
            key.sort_unstable();
            if let Some(first) = rings.insert(key, *id) {
                done.double_faces.push((first, *id));
            }
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DVec3;

    fn cube() -> Model {
        let mut model = Model::default();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.), DVec3::Y];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        let normal = crate::faces::plane(&model, &model.faces[&face].vertices).unwrap().normal;
        model.push_pull(face, 1. / normal.z).unwrap();
        model
    }
    fn vertex_at(model: &Model, p: DVec3) -> u64 {
        *model.vertices.iter().find(|(_, v)| v.position.distance(p) < 1e-9).unwrap().0
    }

    #[test]
    fn collapsing_the_apex_of_a_protruding_triangle_leaves_the_solid_alone() {
        let mut model = cube();
        let faces = model.faces.len();
        let (a, b, apex) = (DVec3::new(0.2, 0.5, 1.), DVec3::new(0.6, 0.5, 1.), DVec3::new(0.4, 0.5, 1.4));
        model.draw_polyline(&[a, b, apex, a], true).unwrap();
        assert_eq!(model.faces.len(), faces + 1);
        let (va, vc) = (vertex_at(&model, a), vertex_at(&model, apex));
        let roots = model.root_entities();
        let done = model.weld_vertices(&roots, 0., &[(vc, va)]).unwrap();
        assert_eq!((done.vertices, done.faces_removed, done.edges_removed), (1, 1, 2));
        assert_eq!(model.faces.len(), faces);
        assert!(!model.vertices.contains_key(&vc));
        model.validate().unwrap();
    }

    #[test]
    fn a_forced_weld_that_would_distort_another_face_is_refused() {
        let mut model = cube();
        let before = model.clone();
        let (far, near) = (vertex_at(&model, DVec3::ZERO), vertex_at(&model, DVec3::new(1., 1., 1.)));
        let roots = model.root_entities();
        assert!(model.weld_vertices(&roots, 0., &[(far, near)]).is_err());
        assert_eq!(model, before);
    }

    #[test]
    fn vertices_within_the_tolerance_merge_and_farther_ones_do_not() {
        let mut model = Model::default();
        model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        model.add_edge(DVec3::X + DVec3::new(2.0e-6, 0., 0.), DVec3::X * 2.).unwrap();
        model.add_edge(DVec3::X * 2. + DVec3::Y, DVec3::X * 2. + DVec3::Y * 2.).unwrap();
        let roots = model.root_entities();
        assert_eq!(model.weld_vertices(&roots, 1.0e-9, &[]).unwrap().vertices, 0);
        assert_eq!(model.weld_vertices(&roots, 1.0e-5, &[]).unwrap().vertices, 1);
        assert_eq!(model.vertices.len(), 5);
        model.validate().unwrap();
    }

    #[test]
    fn a_weld_that_would_bend_a_real_face_is_refused() {
        let mut model = Model::default();
        // The stray vertex has the lower id, so it would win the merge and lift the corner.
        model.add_edge(DVec3::new(1., 1., 5.0e-5), DVec3::new(5., 5., 5.)).unwrap();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.), DVec3::Y];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        assert_eq!(model.faces.len(), 1);
        let before = model.clone();
        let roots = model.root_entities();
        assert!(model.weld_vertices(&roots, 1.0e-4, &[]).is_err());
        assert_eq!(model, before);
    }
}
