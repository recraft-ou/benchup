//! Recover circular features from the finished board, including the exit of
//! a drill and the oblique openings of pocket screws. Only annotation sources
//! need this index. It is shared by all their views and never used for the BOM.
use super::*;
use std::collections::{HashMap, HashSet};

pub(in crate::app) fn finished_rims(
    model: &Model,
    entities: &renderer::EntityCache,
    bores: &mut Bores,
) {
    // Boolean joinery can split the supporting plane into many triangles.
    // Cancel internal edges separately for each plane direction. Vertex IDs
    // keep parallel planes and adjacent parts independent.
    let mut planes = HashMap::<_, HashSet<(u64, u64)>>::new();
    for face in model.faces.values().filter(|f| !entities.get(f.id).hidden) {
        let Some(plane) = benchup_core::faces::plane(model, &face.vertices) else {
            continue;
        };
        let n = plane.normal;
        let n = n * n[n.abs().max_position()].signum();
        let key = n.to_array().map(|v| (v * 1e6).round() as i32);
        let edges = planes.entry(key).or_default();
        for ring in std::iter::once(&face.vertices).chain(&face.holes) {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let pair = (a.min(b), a.max(b));
                if !edges.insert(pair) {
                    edges.remove(&pair);
                }
            }
        }
    }
    let original: HashSet<_> = bores
        .values()
        .flat_map(|b| b.rim.iter().map(|&(id, _)| id))
        .collect();
    for edges in planes.into_values().filter(|e| e.len() >= 8) {
        let mut links = HashMap::<u64, Vec<u64>>::new();
        for (a, b) in edges {
            links.entry(a).or_default().push(b);
            links.entry(b).or_default().push(a);
        }
        let mut visited = HashSet::new();
        for &start in links.keys() {
            if visited.contains(&start) {
                continue;
            }
            let mut ids = Vec::new();
            let mut v = start;
            while visited.insert(v) {
                let [a, b] = links[&v][..] else { break };
                let next = if ids.last() == Some(&a) { b } else { a };
                ids.push(v);
                v = next;
            }
            if v != start || ids.len() < 8 || ids.iter().all(|id| original.contains(id)) {
                continue;
            }
            // Canonical order makes the inferred anchor stable across reloads.
            let i = ids.iter().enumerate().min_by_key(|(_, id)| **id).unwrap().0;
            ids.rotate_left(i);
            if ids[1] > ids[ids.len() - 1] {
                ids[1..].reverse();
            }
            let id = ids[0];
            if let Some(bore) = fit(ids
                .iter()
                .map(|&v| (v, model.vertices[&v].position))
                .collect())
            {
                bores.entry(id).or_insert(bore);
            }
        }
    }
}

fn fit(points: Vec<(u64, DVec3)>) -> Option<Bore> {
    // Discard extra vertices where a triangulation split a cutter segment.
    let n = points.len();
    let rim: Vec<_> = points
        .iter()
        .enumerate()
        .filter_map(|(i, &(id, p))| {
            let a = p - points[(i + n - 1) % n].1;
            let b = points[(i + 1) % n].1 - p;
            (a.normalize_or_zero().dot(b.normalize_or_zero()) < 1. - 1e-9).then_some((id, p))
        })
        .collect();
    if rim.len() < 8 {
        return None;
    }
    let count = rim.len() as f64;
    let center = rim.iter().map(|v| v.1).sum::<DVec3>() / count;
    // A plane cutting a regular cylinder maps its ring to an ellipse.
    // Recover both axes from the first harmonic and verify every vertex,
    // rejecting slots and rounded rectangles. The minor diameter is the bit size.
    let phase = |i: usize| (std::f64::consts::TAU * i as f64 / count).sin_cos();
    let (mut u, mut v) = (DVec3::ZERO, DVec3::ZERO);
    for (i, &(_, p)) in rim.iter().enumerate() {
        let (s, c) = phase(i);
        u += (p - center) * (2. * c / count);
        v += (p - center) * (2. * s / count);
    }
    let normal = u.cross(v).try_normalize()?;
    let (a, b) = (u.length_squared(), v.length_squared());
    let radius = ((a + b - (a - b).hypot(2. * u.dot(v))) * 0.5).sqrt();
    if !radius.is_finite()
        || radius < 1e-7
        || rim.iter().enumerate().any(|(i, &(_, p))| {
            let (s, c) = phase(i);
            p.distance(center + u * c + v * s) > (radius * 1e-4).max(1e-7)
        })
    {
        return None;
    }
    Some(Bore {
        center,
        normal,
        settings: benchup_core::drill::DrillSettings {
            diameter: 2. * radius,
            depth: None,
        },
        rim,
    })
}
