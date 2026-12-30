//! Straight screws through the face of the first board into the second. The
//! first board gets a countersunk hole at the screw's diameter, the second a
//! narrower pilot. Both are measured from the entry face, so they follow the
//! boards. The screws themselves are hardware and only appear in inspection.
use super::*;

/// Flat walls used to draw each round cut.
const SIDES: usize = 20;
/// Pilot diameter as a share of the screw diameter, before clearance.
const PILOT: f64 = 0.65;

#[derive(Clone, Copy)]
pub(super) enum ScrewCut { Countersunk, Pilot, Insert }

pub(super) struct ScrewLayout {
    /// Screw axes where they cross the entry face, in the joint's stock axes.
    entries: Vec<DVec3>,
    /// Distance between neighbouring screws; zero for a single one.
    pitch: f64,
    /// Unit direction from the head to the tip.
    direction: DVec3,
    /// Distance from the entry face to the seam between the boards.
    seam: f64,
    /// Cuts run past the seam by this much, so they always open onto it.
    overrun: f64,
}

pub(super) fn layout(options: JoineryOptions, settings: &JointSettings) -> Result<ScrewLayout, &'static str> {
    let (lo, hi) = options.geometry.bounds;
    let [first, second] = options.bounds;
    let (d, u) = (settings.depth_axis, settings.width_axis);
    let v = 3 - d - u;
    let forward = options.forward(d);
    let center = (lo + hi) * 0.5;
    let (entry, seam, room) = if forward {
        (first.0[d], center[d] - first.0[d], second.1[d] - center[d])
    } else {
        (first.1[d], first.1[d] - center[d], center[d] - second.0[d])
    };
    let radius = settings.pocket_thickness * 0.5;
    let head = settings.screw_head * 0.5;
    // A 90° countersink is as deep as it is wider than the screw.
    if head <= radius + EPS || head - radius >= seam - EPS {
        return Err(tr!("joinery.screw_head_size"));
    }
    let penetration = settings.screw_length - seam;
    if penetration < settings.pocket_thickness - EPS {
        return Err(tr!("joinery.screw_too_short"));
    }
    if penetration >= room - EPS {
        return Err(tr!("joinery.screw_too_long"));
    }
    let count = settings.pocket_count;
    let (start, pitch) = if count == 1 {
        (center[u], 0.)
    } else {
        let start = lo[u] + settings.screw_end_distance;
        (start, (hi[u] - settings.screw_end_distance - start) / f64::from(count - 1))
    };
    let entries: Vec<_> = (0..count).map(|index| {
        let mut point = center;
        point[d] = entry;
        point[u] = start + pitch * f64::from(index);
        point
    }).collect();
    // Heads need wood around them on the first board, shanks on both.
    let inside = |point: DVec3, radius: f64, (lo, hi): (DVec3, DVec3)| [u, v].into_iter()
        .all(|axis| point[axis] - radius > lo[axis] + EPS && point[axis] + radius < hi[axis] - EPS);
    if (count > 1 && pitch <= settings.screw_head + EPS) || !entries.iter().all(|&point|
        inside(point, head, first) && inside(point, radius + settings.clearance, (lo, hi)))
    {
        return Err(tr!("joinery.screws_crowded"));
    }
    let mut direction = DVec3::ZERO;
    direction[d] = if forward { 1. } else { -1. };
    let overlap = hi[d] - lo[d];
    let overrun = if options.has_face_contact() { radius } else { radius.min(overlap * 0.25) };
    Ok(ScrewLayout { entries, pitch, direction, seam, overrun })
}

/// One closed solid per screw: a cut in one of the boards, or the screw itself.
pub(super) fn solids(options: JoineryOptions, frame: Frame, settings: &JointSettings, cut: ScrewCut)
    -> Result<Vec<Vec<Polygon>>, &'static str>
{
    let layout = layout(options, settings)?;
    let radius = settings.pocket_thickness * 0.5;
    let head = settings.screw_head * 0.5;
    let sink = head - radius;
    let length = settings.screw_length;
    // Distance along the screw from the entry face, and the radius there.
    let profile = match cut {
        // Widen past the face so the rim on the face has the head's diameter.
        ScrewCut::Countersunk => vec![(-radius, head + radius), (sink, radius), (layout.seam + layout.overrun, radius)],
        ScrewCut::Pilot => {
            let pilot = radius * PILOT + settings.clearance;
            vec![(layout.seam - layout.overrun, pilot), (length, pilot)]
        }
        ScrewCut::Insert => vec![(0., head), (sink, radius), (length - radius * 2., radius), (length, radius * 0.2)],
    };
    layout.entries.iter().map(|&entry| {
        turned(entry, layout.direction, settings.width_axis, &profile, options.geometry.frame, frame)
    }).collect()
}

/// Drill touching boards without general solid clipping, which slices every
/// face it meets and runs out of room once a cabinet side carries the screws
/// of all its neighbours. Screws are square to the faces, so open those faces
/// and add the walls of the holes. Anything else in the way needs clipping.
pub(super) fn drill(stock: &JointStock, settings: &JointSettings, incoming: &[Polygon], member: usize)
    -> Option<Vec<Polygon>>
{
    stock.contact_axis?;
    let layout = layout(stock.options(), settings).ok()?;
    let (d, u) = (settings.depth_axis, settings.width_axis);
    let v = 3 - d - u;
    let radius = settings.pocket_thickness * 0.5;
    let head = settings.screw_head * 0.5;
    let pilot = radius * PILOT + settings.clearance;
    let profile = if member == 0 {
        vec![(0., head), (head - radius, radius), (layout.seam, radius)]
    } else {
        vec![(layout.seam, pilot), (settings.screw_length, pilot)]
    };
    let local = |point: DVec3| stock.geometry.frame.local(stock.frame.world(point));
    let widest = profile.iter().map(|&(_, radius)| radius).fold(0., f64::max);
    let ends = [profile[0], *profile.last()?];
    // The first board is drilled through. The pilot stays closed at its tip.
    let opened = if member == 0 { &ends[..] } else { &ends[..1] };
    let mut openings = vec![Vec::new(); opened.len()];
    let mut result = Vec::new();
    for &entry in &layout.entries {
        let mut hole = turned(entry, layout.direction, u, &profile, stock.geometry.frame, stock.frame).ok()?;
        for (opening, cap) in openings.iter_mut().zip(hole.drain(..opened.len())) {
            opening.push(cap.vertices);
        }
        for wall in &mut hole { wall.flip(); }
        result.extend(hole);
    }
    let surface = |polygon: &Polygon| opened.iter().position(|&(distance, _)| {
        let plane = (layout.entries[0] + layout.direction * distance)[d];
        polygon.vertices.iter().all(|&p| (local(p)[d] - plane).abs() <= EPS)
    });
    let mut faces: Vec<Vec<Polygon>> = vec![Vec::new(); opened.len()];
    for polygon in incoming {
        if let Some(index) = surface(polygon) {
            faces[index].push(polygon.clone());
            continue;
        }
        let points = || polygon.vertices.iter().map(|&p| local(p));
        let lo = points().fold(DVec3::MAX, DVec3::min);
        let hi = points().fold(DVec3::MIN, DVec3::max);
        let blocked = layout.entries.iter().any(|&entry| {
            let (a, b) = (entry + layout.direction * ends[0].0, entry + layout.direction * ends[1].0);
            let mut reach = DVec3::splat(EPS);
            reach[u] += widest;
            reach[v] += widest;
            (a.min(b) - reach).cmplt(hi).all() && (a.max(b) + reach).cmpgt(lo).all()
        });
        if blocked { return None; }
        result.push(polygon.clone());
    }
    for (facets, openings) in faces.into_iter().zip(openings) {
        result.extend(open_face(facets, openings, stock.frame)?);
    }
    Some(result)
}

/// Replace the facets of one plane with the same surface around new openings.
pub(super) fn open_face(facets: Vec<Polygon>, openings: Vec<Vec<DVec3>>, frame: Frame) -> Option<Vec<Polygon>> {
    let normal = facets.first()?.normal;
    let color = facets[0].color;
    // Overlapping, opposed or differently painted patches need clipping.
    if facets.iter().any(|facet| facet.normal.dot(normal) < 1. - EPS || facet.color != color) {
        return None;
    }
    // Imported facets share exact corner coordinates. Edges that no neighbour
    // walks backwards form the outline and the holes that are already there.
    let key = |p: DVec3| p.to_array().map(|value| (value + 0.).to_bits());
    let edges: BTreeSet<_> = facets.iter().flat_map(|facet| {
        let ring = &facet.vertices;
        (0..ring.len()).map(|i| (key(ring[i]), key(ring[(i + 1) % ring.len()])))
    }).collect();
    let mut next = BTreeMap::new();
    for &(a, b) in edges.iter().filter(|&&(a, b)| !edges.contains(&(b, a))) {
        if next.insert(a, b).is_some() { return None; }
    }
    let mut outlines = Vec::new();
    let mut holes = Vec::new();
    while let Some((&start, _)) = next.first_key_value() {
        let mut ring = Vec::new();
        let mut current = start;
        loop {
            ring.push(DVec3::from_array(current.map(f64::from_bits)));
            current = next.remove(&current)?;
            if current == start { break; }
        }
        let area = (0..ring.len()).map(|i| ring[i].cross(ring[(i + 1) % ring.len()])).sum::<DVec3>().dot(normal);
        if area > 0. { outlines.push((ring, Vec::new())); } else { holes.push(ring); }
    }
    let across = normal.any_orthonormal_vector();
    let along = normal.cross(across);
    let flat = |p: DVec3| crate::DVec2::new(p.dot(across), p.dot(along));
    let contains = |ring: &[DVec3], point: DVec3| {
        let ring: Vec<_> = ring.iter().map(|&p| flat(p)).collect();
        crate::faces::in_polygon(flat(point), &ring, false)
    };
    for hole in holes {
        outlines.iter_mut().find(|(ring, _)| contains(ring, hole[0]))?.1.push(hole);
    }
    for opening in openings {
        let center = opening.iter().copied().sum::<DVec3>() / opening.len() as f64;
        let clear = |ring: &[DVec3]| (0..ring.len()).all(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let along = ((center - a).dot(b - a) / a.distance_squared(b)).clamp(0., 1.);
            // A separating line through the nearest point on this edge
            // works for elongated mortises as well as circular screw holes.
            let nearest = a.lerp(b, along);
            let axis = (nearest - center).normalize_or_zero();
            opening.iter().all(|&p| (nearest - p).dot(axis) > frame.epsilon)
        });
        let (outline, holes) = outlines.iter_mut().find(|(ring, _)| contains(ring, center))?;
        if !clear(outline) || holes.iter().any(|hole| !clear(hole) || contains(hole, center)) {
            return None;
        }
        holes.push(opening);
    }
    let world = |ring: Vec<DVec3>| ring.into_iter().map(|p| frame.world(p)).collect::<Vec<_>>();
    let mut result = Vec::new();
    for (outline, holes) in outlines {
        result.extend(slots::holed_face(world(outline), holes.into_iter().map(world).collect(), normal, color, frame)?);
    }
    Some(result)
}

/// A solid turned around a stock axis, with every face pointing outwards. The
/// caps at the start and the end of the profile come first.
fn turned(origin: DVec3, direction: DVec3, across: usize, profile: &[(f64, f64)], axes: JoineryFrame, frame: Frame)
    -> Result<Vec<Polygon>, &'static str>
{
    let side = DVec3::AXES[across];
    let up = direction.cross(side);
    let place = |point: DVec3| frame.local(axes.world(point));
    let rings: Vec<Vec<DVec3>> = profile.iter().map(|&(distance, radius)| (0..SIDES).map(|step| {
        let angle = std::f64::consts::TAU * step as f64 / SIDES as f64;
        place(origin + direction * distance + (side * angle.cos() + up * angle.sin()) * radius)
    }).collect()).collect();
    let middle = |index: usize| place(origin + direction * profile[index].0);
    let last = rings.len() - 1;
    // Walls face away from the axis and caps away from the opposite end.
    let mut faces = vec![(rings[0].clone(), middle(last)), (rings[last].clone(), middle(0))];
    for (index, pair) in rings.windows(2).enumerate() {
        let axis = middle(index);
        let step = middle(index + 1) - axis;
        for n in 0..SIDES {
            let next = (n + 1) % SIDES;
            let wall = vec![pair[0][n], pair[0][next], pair[1][next], pair[1][n]];
            let center = wall.iter().copied().sum::<DVec3>() * 0.25;
            let along = (center - axis).dot(step) / step.length_squared();
            faces.push((wall, axis + step * along));
        }
    }
    faces.into_iter().map(|(vertices, inner)| {
        let mut face = Polygon::new(vertices, None, frame.epsilon)
            .ok_or(tr!("core.joinery.joint_details_are_too_small_for_the_model"))?;
        if face.normal.dot(face.vertices[0] - inner) < 0. {
            face.flip();
        }
        Ok(face)
    }).collect()
}

impl JoineryOptions {
    /// Distance between neighbouring straight screws, for marking them out.
    pub fn screw_spacing(&self, settings: &JointSettings) -> Option<f64> {
        (settings.kind == JointKind::Screw && settings.valid() && settings.pocket_count > 1)
            .then(|| layout(*self, settings).ok().map(|layout| layout.pitch))?
    }

    /// Why straight screws cannot join these boards in any orientation.
    pub fn screw_error(&self, settings: &JointSettings) -> Option<&'static str> {
        if settings.kind != JointKind::Screw || !settings.valid() {
            return None;
        }
        let (lo, hi) = self.geometry.bounds;
        let depth_axis = self.contact_axis.unwrap_or(settings.depth_axis);
        let mut widths: Vec<_> = (0..3).filter(|&axis| axis != depth_axis).collect();
        widths.sort_by(|&a, &b| (hi - lo)[b].total_cmp(&(hi - lo)[a]));
        let mut errors = Vec::new();
        for width_axis in widths {
            errors.push(layout(*self, &JointSettings { depth_axis, width_axis, ..settings.clone() }).err()?);
        }
        // The long side of the contact is the one a row of screws would use.
        errors.first().copied()
    }
}

#[cfg(test)]
#[path = "joinery_screw_tests.rs"]
mod tests;
