//! Read-only measurements between two parts: the volume they share and the
//! smallest distance between them. Each part is a copy of one object's own
//! faces and edges, so measuring never touches the document.
use crate::{DVec3, Model, csg, parallel::map_parallel, solids};
use std::collections::{BTreeMap, BTreeSet};

/// Shared wood thinner than this, in metres, is rounding: the parts touch.
pub const TOUCHING: f64 = 0.00005;

struct Triangle {
    points: [DVec3; 3],
    lo: DVec3,
    hi: DVec3,
}

/// One closed part, ready to be measured against others.
pub struct PartSolid {
    model: Model,
    triangles: Vec<Triangle>,
    pub lo: DVec3,
    pub hi: DVec3,
}

/// The region two parts share, in metres.
pub struct SharedRegion {
    pub volume: f64,
    /// Twice the volume over the surface: the thickness of a thin sliver.
    pub thickness: f64,
    pub lo: DVec3,
    pub hi: DVec3,
}

/// How far apart two boxes are (0 when they meet).
pub fn box_distance(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> f64 {
    (a.0 - b.1).max(b.0 - a.1).max(DVec3::ZERO).length()
}

impl PartSolid {
    /// Uses the faces and edges that belong directly to the object; fails when they do not form a closed solid.
    pub fn new(source: &Model, object: u64) -> Result<Self, &'static str> {
        let mut model = Model::default();
        for id in source.objects.get(&object).into_iter().flat_map(|o| &o.entities) {
            if let Some(face) = source.faces.get(id) {
                model.faces.insert(*id, face.clone());
            } else if let Some(edge) = source.edges.get(id) {
                model.edges.insert(*id, edge.clone());
            }
        }
        let used: Vec<u64> = model.faces.values().flat_map(|f| f.vertices.iter().chain(f.holes.iter().flatten()))
            .copied().chain(model.edges.values().flat_map(|e| [e.a, e.b])).collect();
        for id in used {
            if let Some(vertex) = source.vertices.get(&id) {
                model.vertices.insert(id, vertex.clone());
            }
        }
        solids::import(&model, solids::Frame::new(&[&model])?)?;
        let triangles: Vec<_> = model.faces.values().flat_map(|f| model.face_triangles(f)).map(|points| Triangle {
            points,
            lo: points[0].min(points[1]).min(points[2]),
            hi: points[0].max(points[1]).max(points[2]),
        }).collect();
        let (lo, hi) = triangles.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), t| (lo.min(t.lo), hi.max(t.hi)));
        Ok(Self { model, triangles, lo, hi })
    }

    /// The same part somewhere else.
    pub fn translated(&self, by: DVec3) -> Self {
        let mut model = self.model.clone();
        for vertex in model.vertices.values_mut() {
            vertex.position += by;
        }
        let triangles = self.triangles.iter()
            .map(|t| Triangle { points: t.points.map(|p| p + by), lo: t.lo + by, hi: t.hi + by }).collect();
        Self { model, triangles, lo: self.lo + by, hi: self.hi + by }
    }

    /// The volume both parts fill, or `None` when they share none.
    pub fn shared_with(&self, other: &Self) -> Result<Option<SharedRegion>, &'static str> {
        if (self.hi.min(other.hi) - self.lo.max(other.lo)).min_element() <= 0. {
            return Ok(None);
        }
        let frame = solids::Frame::new(&[&self.model, &other.model])?;
        let shared = csg::apply(
            solids::import(&self.model, frame)?,
            solids::import(&other.model, frame)?,
            csg::Boolean::Intersect,
            frame.epsilon,
        )?;
        let (mut volume, mut surface) = (0., 0.);
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        // Measured from the shared region itself, so far-away origins cost no precision.
        let Some(origin) = shared.first().map(|p| frame.world(p.vertices[0])) else {
            return Ok(None);
        };
        for polygon in &shared {
            let points: Vec<_> = polygon.vertices.iter().map(|p| frame.world(*p) - origin).collect();
            for i in 1..points.len() - 1 {
                let cross = (points[i] - points[0]).cross(points[i + 1] - points[0]);
                volume += points[0].dot(cross) / 6.;
                surface += cross.length() / 2.;
            }
            for p in points {
                lo = lo.min(p + origin);
                hi = hi.max(p + origin);
            }
        }
        let volume = volume.abs();
        // Coplanar faces that only touch can leave flat remains without volume.
        if surface <= 0. || volume / surface < 1e-9 {
            return Ok(None);
        }
        Ok(Some(SharedRegion { volume, thickness: 2. * volume / surface, lo, hi }))
    }

    /// Smallest distance between the surfaces. Stops as soon as it is at most
    /// `enough`; anything beyond `limit` is returned as infinity.
    pub fn distance_to(&self, other: &Self, enough: f64, limit: f64) -> f64 {
        let mut best = f64::INFINITY;
        for a in &self.triangles {
            if box_distance((a.lo, a.hi), (other.lo, other.hi)) > best.min(limit) {
                continue;
            }
            for b in &other.triangles {
                if box_distance((a.lo, a.hi), (b.lo, b.hi)) > best.min(limit) {
                    continue;
                }
                best = best.min(triangle_distance(&a.points, &b.points));
                if best <= enough {
                    return best;
                }
            }
        }
        if best <= limit { best } else { f64::INFINITY }
    }
}

/// The wood each pair of parts shares; `None` when they only touch. Boxes
/// around parts overlap at every notch, scarf and slanted brace, so this
/// measures the solids. A pair fails when one of its parts is not closed.
pub fn shared_wood<'a>(
    geometry: impl Fn(u64) -> &'a Model + Sync,
    pairs: &[[u64; 2]],
) -> Vec<Result<Option<SharedRegion>, &'static str>> {
    let ids: Vec<u64> = pairs.iter().flatten().copied().collect::<BTreeSet<_>>().into_iter().collect();
    let solids: BTreeMap<u64, _> = ids.iter().copied().zip(map_parallel(&ids, |&id| PartSolid::new(geometry(id), id))).collect();
    map_parallel(pairs, |[a, b]| {
        let solid = |id| solids[id].as_ref().map_err(|reason| *reason);
        Ok(solid(a)?.shared_with(solid(b)?)?.filter(|shared| shared.thickness > TOUCHING))
    })
}

/// Distance between triangles that do not pass through each other: it lies at
/// two edges, or at a corner of one and the inside of the other.
fn triangle_distance(a: &[DVec3; 3], b: &[DVec3; 3]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..3 {
        best = best.min(point_triangle(a[i], b)).min(point_triangle(b[i], a));
        for j in 0..3 {
            best = best.min(segment_distance(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]));
        }
    }
    best
}

/// Distance from a point to a triangle's inside; infinity when the nearest
/// point lies on an edge, which the edge tests cover.
fn point_triangle(p: DVec3, t: &[DVec3; 3]) -> f64 {
    let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let inside = normal != DVec3::ZERO
        && (0..3).all(|i| (t[(i + 1) % 3] - t[i]).cross(p - t[i]).dot(normal) >= 0.);
    if inside { (p - t[0]).dot(normal).abs() } else { f64::INFINITY }
}

fn segment_distance(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> f64 {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    if a <= f64::MIN_POSITIVE || e <= f64::MIN_POSITIVE {
        // A degenerate edge is a corner of the neighbouring edges.
        return f64::INFINITY;
    }
    let (b, c) = (d1.dot(d2), d1.dot(r));
    let denominator = a * e - b * b;
    let mut s = if denominator > 1e-12 * a * e { ((b * f - c * e) / denominator).clamp(0., 1.) } else { 0. };
    let mut t = (b * s + f) / e;
    if !(0. ..=1.).contains(&t) {
        t = t.clamp(0., 1.);
        s = ((b * t - c) / a).clamp(0., 1.);
    }
    (p1 + d1 * s).distance(p2 + d2 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_between_corners_edges_and_faces() {
        let floor = [DVec3::ZERO, DVec3::X * 4., DVec3::Y * 4.];
        let lift = |t: [DVec3; 3], by: DVec3| t.map(|p| p + by);
        // corner over the inside of a face
        let spike = [DVec3::new(1., 1., 2.), DVec3::new(1., 1., 5.), DVec3::new(2., 1., 5.)];
        assert!((triangle_distance(&floor, &spike) - 2.).abs() < 1e-12);
        // parallel faces, one above the other
        assert!((triangle_distance(&floor, &lift(floor, DVec3::Z * 3.)) - 3.).abs() < 1e-12);
        // crossing edges, 1 apart
        let bar = [DVec3::new(2., -3., -1.), DVec3::new(2., 3., -1.), DVec3::new(2., 0., -6.)];
        assert!((triangle_distance(&floor, &bar) - 1.).abs() < 1e-12);
        // side by side: 3-4-5 from corner to edge
        assert!((triangle_distance(&floor, &lift(floor, DVec3::new(0., -7., 4.))) - 5.).abs() < 1e-12);
    }
}
