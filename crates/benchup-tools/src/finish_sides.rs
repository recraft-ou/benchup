//! Which faces of a part its finish covers, when only some sides are finished.
use crate::scene;
use benchup_core::{DVec3, Model, Object};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A face counts as part of a side when its outward normal is within about 72
/// degrees of it. Bevels next to the side are included, square faces are not.
const COVERED: f64 = 0.3;

/// A world direction in the part's own frame, as kept in `Settings::sides`.
pub fn to_part(object: &Object, side: DVec3) -> Option<DVec3> {
    (object.transform.unwrap_or_default().linear().transpose() * side).try_normalize()
}

/// A direction in the part's own frame as a world direction.
pub fn to_world(object: &Object, side: DVec3) -> Option<DVec3> {
    (object.transform.unwrap_or_default().linear().inverse().transpose() * side).try_normalize()
}

/// The finished sides of a part as world directions.
pub fn world_sides(object: &Object) -> Vec<DVec3> {
    object
        .surface_treatment_override()
        .into_iter()
        .flat_map(|settings| &settings.sides)
        .filter_map(|side| to_world(object, *side))
        .collect()
}

/// The faces the finish of `object` covers, or None when it covers them all.
pub fn covered_faces(model: &Model, object: &Object) -> Option<BTreeSet<u64>> {
    let sides = world_sides(object);
    if sides.is_empty() {
        return None;
    }
    let normals = outward_normals(model, object, |n| sides.iter().any(|side| side.dot(n).abs() > COVERED));
    Some(
        normals
            .into_iter()
            .filter(|(_, n)| sides.iter().any(|side| side.dot(*n) > COVERED))
            .map(|(id, _)| id)
            .collect(),
    )
}

/// The finished area of each object that finishes only some of its sides,
/// as the set of faces to count for it.
pub fn covered_by_object(model: &Model) -> BTreeMap<u64, BTreeSet<u64>> {
    model
        .objects
        .values()
        .filter_map(|object| Some((object.id, covered_faces(model, object)?)))
        .collect()
}

/// Outward normals of the part's own faces whose plane passes `wanted`. A closed
/// part with consistent winding needs one volume sum; others test each face.
fn outward_normals(model: &Model, object: &Object, wanted: impl Fn(DVec3) -> bool) -> Vec<(u64, DVec3)> {
    let mut found = Vec::new();
    let mut volume = 0.;
    let mut balance: HashMap<(u64, u64), i32> = HashMap::new();
    let mut origin = None;
    for face in object.entities.iter().filter_map(|id| model.faces.get(id)) {
        let point = |id: &u64| model.vertices[id].position;
        let area = |ring: &[u64]| -> DVec3 {
            let base = point(&ring[0]);
            ring.windows(2).map(|w| (point(&w[0]) - base).cross(point(&w[1]) - base)).sum()
        };
        let outer = area(&face.vertices);
        let Some(normal) = outer.try_normalize() else { continue };
        found.push((face.id, normal));
        let base = point(&face.vertices[0]);
        let mut size = outer.length();
        for (index, ring) in std::iter::once(&face.vertices).chain(&face.holes).enumerate() {
            // Holes run against the outline.
            let hole = area(ring);
            let forward = index == 0 || hole.dot(outer) < 0.;
            if index > 0 {
                size -= hole.length();
            }
            for (i, &a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                let step = if (a < b) == forward { 1 } else { -1 };
                *balance.entry((a.min(b), a.max(b))).or_default() += step;
            }
        }
        volume += (base - *origin.get_or_insert(base)).dot(normal) * size;
    }
    let closed = balance.values().all(|count| *count == 0) && volume.abs() > 1e-12;
    found.retain(|(_, normal)| wanted(*normal));
    found
        .into_iter()
        .filter_map(|(id, normal)| {
            Some((id, if closed { normal * volume.signum() } else { scene::outward_normal(model, id)? }))
        })
        .collect()
}
