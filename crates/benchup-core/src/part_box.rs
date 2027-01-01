//! The smallest box around a part, whichever way the part is turned.
use crate::{DVec3, Model};
use std::collections::BTreeSet;

/// Sizes this close are the same blank, on whichever side of a rounding step
/// they fall: 3/4 inch is 19.05 mm. Half of the 0.1 mm that lists show.
const SAME_SIZE: f64 = 0.00005;

pub fn same_size(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < SAME_SIZE)
}

pub struct PartBox {
    /// Vertex positions relative to `origin`, to keep precision far from world zero.
    pub points: Vec<DVec3>,
    pub origin: DVec3,
    pub axes: [DVec3; 3],
    /// Along `axes`, relative to `origin`.
    pub bounds: (DVec3, DVec3),
}

impl PartBox {
    /// Tries the project axes and every pair of edge directions.
    pub fn smallest(model: &Model, entities: &BTreeSet<u64>) -> Option<Self> {
        let vertices: BTreeSet<_> = entities
            .iter()
            .flat_map(|id| entity_vertices(model, *id))
            .collect();
        let origin = model.vertices.get(vertices.first()?)?.position;
        // Work relative to a nearby origin to preserve precision far from world zero.
        let points: Vec<_> = vertices
            .iter()
            .map(|id| model.vertices[id].position - origin)
            .collect();
        let mut directions: Vec<(DVec3, f64)> = Vec::new();
        let mut add_direction = |a: u64, b: u64| {
            let delta = model.vertices[&b].position - model.vertices[&a].position;
            let Some(direction) = delta.try_normalize() else {
                return;
            };
            if let Some((_, weight)) = directions
                .iter_mut()
                .find(|(d, _)| d.dot(direction).abs() > 1. - 1e-8)
            {
                *weight += delta.length();
            } else if directions.len() < 256 {
                directions.push((direction, delta.length()));
            }
        };
        for id in entities {
            if let Some(edge) = model.edges.get(id) {
                add_direction(edge.a, edge.b);
            }
            if let Some(face) = model.faces.get(id) {
                for ring in std::iter::once(&face.vertices).chain(face.holes.iter()) {
                    for i in 0..ring.len() {
                        add_direction(ring[i], ring[(i + 1) % ring.len()]);
                    }
                }
            }
        }
        directions.sort_by(|a, b| b.1.total_cmp(&a.1));
        directions.truncate(32);
        let mut basis = [DVec3::X, DVec3::Y, DVec3::Z];
        let mut bounds = projected_bounds(&points, basis);
        let mut volume = (bounds.1 - bounds.0).element_product();
        for (u, _) in &directions {
            for (v, _) in &directions {
                let cross = u.cross(*v);
                if cross.length_squared() < 1e-12 {
                    continue;
                }
                let normal = cross.normalize();
                let axes = [*u, normal.cross(*u), normal];
                let candidate = projected_bounds(&points, axes);
                let candidate_volume = (candidate.1 - candidate.0).element_product();
                if candidate_volume < volume {
                    basis = axes;
                    bounds = candidate;
                    volume = candidate_volume;
                }
            }
        }
        Some(Self { points, origin, axes: basis, bounds })
    }
}

/// A board's blank in its own axes: thickness, width and length (along the
/// grain when it is set, otherwise the longest side), in metres.
pub fn blank(model: &Model, id: u64) -> Option<[f64; 3]> {
    let frame = model.joinery_frame(id).ok()?;
    let mut axes: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z].map(|a| (frame.world(a) - frame.world(DVec3::ZERO)).normalize_or_zero());
    let smallest = PartBox::smallest(model, &model.objects[&id].entities)?;
    let (lo, hi) = projected_bounds(&smallest.points, axes);
    let mut extent = hi - lo;
    // The frame can follow the sawn end of an angled part, such as a brace,
    // instead of its length. A round part keeps its frame: turning a dowel's
    // facets saves a few percent, but the dowel is not thinner for it.
    let tight = smallest.bounds.1 - smallest.bounds.0;
    if tight.element_product() < 0.9 * extent.element_product() {
        (axes, extent) = (smallest.axes, tight);
    }
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| extent[*a].total_cmp(&extent[*b]));
    let thickness = order[0];
    let (mut width, mut length) = (order[1], order[2]);
    if let Some(grain) = model.objects[&id].world_grain_axis() {
        if axes[width].dot(grain).abs() > axes[length].dot(grain).abs() {
            std::mem::swap(&mut width, &mut length);
        }
    }
    Some([extent[thickness], extent[width], extent[length]])
}

pub fn entity_vertices(model: &Model, id: u64) -> BTreeSet<u64> {
    if let Some(edge) = model.edges.get(&id) {
        BTreeSet::from([edge.a, edge.b])
    } else if let Some(face) = model.faces.get(&id) {
        face.vertices
            .iter()
            .chain(face.holes.iter().flatten())
            .copied()
            .collect()
    } else {
        BTreeSet::new()
    }
}

pub fn project(p: DVec3, axes: [DVec3; 3]) -> DVec3 {
    DVec3::new(p.dot(axes[0]), p.dot(axes[1]), p.dot(axes[2]))
}
pub fn projected_bounds(points: &[DVec3], axes: [DVec3; 3]) -> (DVec3, DVec3) {
    points.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| {
            let p = project(*p, axes);
            (lo.min(p), hi.max(p))
        },
    )
}
