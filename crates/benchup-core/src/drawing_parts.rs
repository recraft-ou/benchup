//! Geometry for an exploded shop drawing, produced from the evaluated model.
use crate::{DVec3, Model, Vertex};
use std::collections::{BTreeMap, BTreeSet};

impl Model {
    /// Spread the geometry owned directly by each part, including nested parts.
    /// Detached copies of shared vertices keep touching boards rigid. This is
    /// a terminal rendering model, built only for an exploded sheet.
    pub fn exploded_drawing(&self) -> Option<Self> {
        self.exploded_layout().map(|(model, _)| model)
    }

    /// Rigid displacements indexed by the immediate owning part. The viewport
    /// interpolates them while retaining the same geometry as the shop drawing.
    pub fn exploded_layout(&self) -> Option<(Self, BTreeMap<u64, DVec3>)> {
        let mut centers = BTreeMap::new();
        let mut owners = BTreeMap::new();
        let mut hidden = self.hidden.clone();
        hidden.extend(self.entity_tags.iter().filter_map(|(id, tag)| {
            self.tags
                .get(tag)
                .is_some_and(|t| !t.visible)
                .then_some(*id)
        }));
        let hidden = self.expand_entities(&hidden);
        let mut extent: f64 = 0.;
        for (&id, obj) in &self.objects {
            if hidden.contains(&id) {
                continue;
            }
            let mut vertices = BTreeSet::new();
            for entity in obj.entities.iter().filter(|e| !hidden.contains(e)) {
                if let Some(edge) = self.edges.get(entity) {
                    vertices.extend([edge.a, edge.b]);
                } else if let Some(face) = self.faces.get(entity) {
                    vertices.extend(face.vertices.iter().copied());
                } else {
                    continue;
                }
                owners.insert(*entity, id);
            }
            let mut points = vertices.into_iter().map(|v| self.vertices[&v].position);
            if let Some(p) = points.next() {
                let (lo, hi) = points.fold((p, p), |(lo, hi), p| (lo.min(p), hi.max(p)));
                centers.insert(id, (lo + hi) * 0.5);
                extent = extent.max((hi - lo).max_element());
            }
        }
        if centers.len() < 2 {
            return None;
        }
        let center = centers.values().sum::<DVec3>() / centers.len() as f64;
        let step = extent.max(0.001) * 0.6;
        let count = centers.len();
        for (index, pos) in centers.values_mut().enumerate() {
            let delta = *pos - center;
            *pos = if delta.length_squared() > 1e-14 {
                delta + delta.normalize() * step * 0.25
            } else {
                DVec3::X * (index as f64 - (count - 1) as f64 * 0.5) * step
            };
        }

        let mut model = self.clone();
        let mut remap = BTreeMap::new();
        let mut next = model.next_id;
        let mut shifted = |vertex, owner| {
            *remap.entry((vertex, owner)).or_insert_with(|| {
                let id = next;
                next += 1;
                let position = self.vertices[&vertex].position + centers[&owner];
                model.vertices.insert(id, Vertex { id, position });
                id
            })
        };
        for edge in model.edges.values_mut() {
            if let Some(&owner) = owners.get(&edge.id) {
                edge.a = shifted(edge.a, owner);
                edge.b = shifted(edge.b, owner);
            }
        }
        for face in model.faces.values_mut() {
            if let Some(&owner) = owners.get(&face.id) {
                for v in face
                    .vertices
                    .iter_mut()
                    .chain(face.holes.iter_mut().flatten())
                {
                    *v = shifted(*v, owner);
                }
            }
        }
        model.next_id = next;
        // Anchors and hardware positions describe the assembled project.
        model.dimensions.clear();
        model.texts.clear();
        model.guides.clear();
        model.connections.clear();
        model.reference_images.clear();
        model.edit_context = None;
        Some((model, centers))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawings_explode_touching_parts_without_stretching_or_moving_the_original() {
        let mut model = Model::default();
        let a = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let rail = model
            .make_object(&BTreeSet::from([a]), false, "Rail")
            .unwrap();
        let b = model.add_edge(DVec3::X, DVec3::X + DVec3::Y).unwrap();
        let leg = model
            .make_object(&BTreeSet::from([b]), false, "Leg")
            .unwrap();
        let a = *model.objects[&rail].entities.first().unwrap();
        let b = *model.objects[&leg].entities.first().unwrap();
        let original = model.clone();
        let exploded = model.exploded_drawing().unwrap();
        assert_eq!(original, model);
        assert!((exploded.edge_length(&exploded.edges[&a]) - 1.).abs() < 1e-9);
        assert!((exploded.edge_length(&exploded.edges[&b]) - 1.).abs() < 1e-9);
        let (_, end) = exploded.points(&exploded.edges[&a]);
        let (start, _) = exploded.points(&exploded.edges[&b]);
        assert!(end.distance(start) > 0.1);
    }
}
