//! Paired pockets for purchased inserts and continuous grooves. Like the
//! traditional profiles, these machine source stock only; inserts are separate
//! workshop parts. All tessellation happens during cached CSG evaluation.
use super::*;

pub(super) fn fits(stock: &JointStock, settings: &JointSettings) -> bool {
    fits_bounds(stock.options(), settings)
}

pub(super) fn fits_bounds(options: JoineryOptions, settings: &JointSettings) -> bool {
    if !settings.valid() {
        return false;
    }
    if settings.kind == JointKind::Screw {
        return screws::layout(options, settings).is_ok();
    }
    let (lo, hi) = options.overlap().bounds;
    let bounds = options.board_bounds();
    let (d, u) = (settings.depth_axis, settings.width_axis);
    let v = 3 - d - u;
    let center = (lo + hi) * 0.5;
    let allowance = settings.clearance;
    if settings.pocket_thickness + 2. * allowance >= hi[v] - lo[v] - EPS {
        return false;
    }
    if matches!(settings.kind, JointKind::Biscuit | JointKind::Domino | JointKind::Dowel) {
        let width = if settings.kind == JointKind::Dowel { settings.pocket_thickness } else { settings.pocket_width };
        if (width + 2. * allowance) * settings.pocket_count as f64
            >= hi[u] - lo[u] - EPS
        {
            return false;
        }
        if settings.kind == JointKind::Domino && settings.pocket_width < settings.pocket_thickness {
            return false;
        }
        // A biscuit's two circular arcs must meet at pointed ends.
        if settings.kind == JointKind::Biscuit
            && settings.pocket_depth >= settings.pocket_width * 0.5
        {
            return false;
        }
    }
    let forward = options.forward(d);
    if settings.kind == JointKind::PocketScrew {
        let angle = 15_f64.to_radians();
        let diameter = settings.pocket_thickness;
        if diameter*2.2*settings.pocket_count as f64 >= hi[u]-lo[u] ||
            center[v] - settings.pocket_depth * angle.sin() - diameter*0.5 - allowance <= bounds[1].0[v] {
            return false;
        }
        let run = (bounds[0].1[v]-center[v])/angle.tan();
        let available = if forward {center[d]-bounds[0].0[d]} else {bounds[0].1[d]-center[d]};
        if run + diameter >= available { return false; }
    }
    bounds.iter().enumerate().all(|(i, bounds)| {
        if settings.kind == JointKind::Groove && i == 0 {
            return true;
        }
        let available = if (i == 0) == forward {
            center[d] - bounds.0[d]
        } else {
            bounds.1[d] - center[d]
        };
        settings.pocket_depth < available - EPS
    })
}

/// Extrude a convex ring along a stock axis, orienting every face outward in
/// world coordinates (also handles axis permutations and rotated boards).
pub(super) fn extrusion(
    ring: &[DVec3],
    axis: usize,
    low: f64,
    high: f64,
    axes: JoineryFrame,
    frame: Frame,
) -> Result<Vec<Polygon>, &'static str> {
    let mut ring = ring.to_vec();
    ring.dedup_by(|a, b| a.distance_squared(*b) < EPS.powi(2));
    if ring.len() > 1 && ring[0].distance_squared(*ring.last().unwrap()) < EPS.powi(2) {
        ring.pop();
    }
    let layer = |height: f64| {
        ring.iter()
            .map(|p| {
                let mut p = *p;
                p[axis] = height;
                frame.local(axes.world(p))
            })
            .collect::<Vec<_>>()
    };
    let bottom = layer(low);
    let top = layer(high);
    capped_layers(bottom,top,frame)
}

fn capped_layers(bottom: Vec<DVec3>, top: Vec<DVec3>, frame: Frame) -> Result<Vec<Polygon>, &'static str> {
    let n = bottom.len();
    let center = bottom.iter().chain(&top).copied().sum::<DVec3>() / (2 * n) as f64;
    let mut faces = vec![bottom.clone(), top.clone()];
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![bottom[i], bottom[j], top[j], top[i]]);
    }
    faces
        .into_iter()
        .map(|vertices| {
            let mut face = Polygon::new(vertices, None, frame.epsilon).ok_or(tr!(
                "core.joinery.joint_details_are_too_small_for_the_model"
            ))?;
            if face.normal.dot(face.vertices[0] - center) < 0. {
                face.flip();
            }
            Ok(face)
        })
        .collect()
}

/// A 15° stepped drill enters the broad face of the first board. Its pilot
/// crosses the seam while the screw-head seat stays in the first board.
enum ScrewGeometry { Entry, Pilot, Insert }

fn screw_tools(options: JoineryOptions, frame: Frame, s: &JointSettings, mode: ScrewGeometry) -> Result<Vec<Vec<Polygon>>, &'static str> {
    let (lo,hi) = options.geometry.bounds;
    let (d,u) = (s.depth_axis,s.width_axis);
    let v = 3-d-u;
    let angle = 15_f64.to_radians();
    let mut axis = DVec3::ZERO;
    axis[d] = if options.forward(d) { angle.cos() } else { -angle.cos() };
    axis[v] = -angle.sin();
    let lateral = DVec3::AXES[u];
    let normal = axis.cross(lateral);
    let radius = s.pocket_thickness * 0.5;
    let counter = radius * 2.2;
    let mut tools = Vec::new();
    for i in 0..s.pocket_count {
        let mut seam = (lo+hi)*0.5;
        seam[u] = lo[u]+(hi[u]-lo[u])*(i as f64+0.5)/s.pocket_count as f64;
        let entry = (options.bounds[0].1[v]-seam[v]+counter) / angle.sin();
        let cylinder = |start: f64,end: f64,r: f64| {
            let ring = |dist: f64| (0..20).map(|n| {
                let theta = std::f64::consts::TAU*n as f64/20.;
                let point = seam + axis*dist + (lateral*theta.cos()+normal*theta.sin())*r;
                frame.local(options.geometry.frame.world(point))
            }).collect();
            capped_layers(ring(start),ring(end),frame)
        };
        // Separate the cutters at the seat so each removes material exactly once.
        let seat = -s.pocket_thickness*1.5;
        match mode {
            ScrewGeometry::Entry => {
                tools.push(cylinder(-entry, seat, counter)?);
                tools.push(cylinder(seat, s.pocket_depth, radius)?);
            }
            ScrewGeometry::Pilot => tools.push(cylinder(-radius, s.pocket_depth, radius + s.clearance)?),
            ScrewGeometry::Insert => {
                let head = cylinder(seat - radius, seat + radius * 0.25, radius * 1.75)?;
                let shaft = cylinder(seat, s.pocket_depth, radius)?;
                tools.push(csg::apply(head, shaft, Boolean::Union, frame.epsilon)?);
            }
        }
    }
    Ok(tools)
}

fn pocket(
    geometry: JoineryOverlap,
    frame: Frame,
    settings: &JointSettings,
    index: u32,
    clearance: f64,
) -> Result<Vec<Polygon>, &'static str> {
    let (lo, hi) = geometry.bounds;
    let (d, u) = (settings.depth_axis, settings.width_axis);
    let v = 3 - d - u;
    let mut center = (lo + hi) * 0.5;
    center[u] = lo[u] + (hi[u] - lo[u]) * (index as f64 + 0.5) / settings.pocket_count as f64;
    let half_width = settings.pocket_width * 0.5 + clearance;
    let half_thickness = settings.pocket_thickness * 0.5 + clearance;
    let depth = settings.pocket_depth;
    let mut ring = Vec::new();
    match settings.kind {
        JointKind::Biscuit => {
            // Lens formed by two circular cutter arcs in the insertion plane.
            let radius = (half_width * half_width + depth * depth) / (2. * depth);
            let angle = (half_width / radius).asin();
            for side in [-1., 1.] {
                for i in 0..=12 {
                    let theta = -angle + 2. * angle * i as f64 / 12.;
                    let mut p = center;
                    p[u] += side * radius * theta.sin();
                    p[d] += side * (radius * theta.cos() - (radius - depth));
                    // The next arc shares this tip; do not duplicate vertices.
                    if i < 12 {
                        ring.push(p);
                    }
                }
            }
            extrusion(
                &ring,
                v,
                center[v] - half_thickness,
                center[v] + half_thickness,
                geometry.frame,
                frame,
            )
        }
        JointKind::Domino | JointKind::Dowel => {
            // Rounded-end mortise: semicircular ends in the width/thickness plane.
            let straight = if settings.kind == JointKind::Dowel { 0. } else { half_width - half_thickness };
            for side in [-1., 1.] {
                for i in 0..=8 {
                    let theta = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / 8.;
                    let mut p = center;
                    p[u] += side * (straight + half_thickness * theta.cos());
                    p[v] += side * half_thickness * theta.sin();
                    ring.push(p);
                }
            }
            extrusion(
                &ring,
                d,
                center[d] - depth,
                center[d] + depth,
                geometry.frame,
                frame,
            )
        }
        JointKind::Groove | JointKind::LooseTongue => {
            let (mut l, mut h) = (lo, hi);
            l[d] = center[d] - depth;
            h[d] = center[d] + depth;
            l[v] = center[v] - half_thickness;
            h[v] = center[v] + half_thickness;
            prism(
                box_points(l, h).map(|p| geometry.frame.world(p)),
                frame,
            )
        }
        _ => unreachable!(),
    }
}

pub(super) fn loose_connectors(options: JoineryOptions, frame: Frame, settings: &JointSettings) -> Result<Vec<Vec<Polygon>>, &'static str> {
    if !fits_bounds(options, settings) {
        return Ok(Vec::new());
    }
    match settings.kind {
        JointKind::PocketScrew => screw_tools(options, frame, settings, ScrewGeometry::Insert),
        JointKind::Screw => screws::solids(options, frame, settings, screws::ScrewCut::Insert),
        JointKind::Biscuit | JointKind::Domino | JointKind::Dowel | JointKind::LooseTongue => {
            let count = if settings.kind == JointKind::LooseTongue { 1 } else { settings.pocket_count };
            (0..count).map(|index| pocket(options.geometry, frame, settings, index, 0.)).collect()
        }
        _ => Ok(Vec::new()),
    }
}

/// An end-to-end rectangular board needs one face with pocket openings and
/// the clipped cutter walls. Construct that boundary directly: repeated BSP
/// subtraction otherwise splits every previous rounded wall for every insert.
/// Angled intersections, previously machined stock and multi-colored planes
/// retain the general solid-boolean path below.
fn cut_box(stock: &JointStock, settings: &JointSettings, incoming: &[Polygon], member: usize,
    tools: &[Vec<Polygon>], lower: bool) -> Option<Vec<Polygon>> {
    let (lo, hi) = stock.geometry.bounds;
    let (d, u) = (settings.depth_axis, settings.width_axis);
    let v = 3 - d - u;
    let (mut a, mut b) = stock.bounds[member];
    if [u, v].into_iter().any(|axis| a[axis] < lo[axis] - EPS || b[axis] > hi[axis] + EPS)
        || (lower && b[d] > hi[d] + EPS) || (!lower && a[d] < lo[d] - EPS) { return None; }
    let local = |p| stock.geometry.frame.local(stock.frame.world(p));
    let mut colors = [None; 6];
    let mut seen = [false; 6];
    for polygon in incoming {
        let points: Vec<_> = polygon.vertices.iter().copied().map(local).collect();
        let plane = (0..6).find(|&plane| points.iter().all(|p|
            (p[plane / 2] - if plane % 2 == 0 { a[plane / 2] } else { b[plane / 2] }).abs() <= EPS))?;
        if seen[plane] && colors[plane] != polygon.color { return None; }
        seen[plane] = true;
        colors[plane] = polygon.color;
    }
    if !seen.into_iter().all(|seen| seen) { return None; }
    let expected = (b - a).element_product();
    // Confirm the incoming shell is still the complete rectangular stock.
    let frame_scale = stock.frame.world(DVec3::X).distance(stock.frame.world(DVec3::ZERO));
    if (csg::volume(incoming).abs() * frame_scale.powi(3) - expected).abs() > expected * 1e-8 { return None; }
    let seam = if stock.contact_axis.is_some() {
        if lower { b[d] } else { a[d] }
    } else {
        (lo[d] + hi[d]) * 0.5
    };
    if lower { b[d] = seam; } else { a[d] = seam; }
    let mut shell = prism(box_points(a, b).map(|p| stock.geometry.frame.world(p)), stock.frame).ok()?;
    let face_index = shell.iter().position(|face| face.vertices.iter().all(|p| (local(*p)[d] - seam).abs() <= EPS))?;
    let mut opening_face = shell.remove(face_index);
    if stock.contact_axis.is_some() {
        opening_face.color = colors[2 * d + usize::from(lower)];
    }
    for face in &mut shell {
        let points: Vec<_> = face.vertices.iter().copied().map(local).collect();
        let (original_a, original_b) = stock.bounds[member];
        if let Some(plane) = (0..6).find(|&plane| points.iter().all(|p|
            (p[plane / 2] - if plane % 2 == 0 { original_a[plane / 2] } else { original_b[plane / 2] }).abs() <= EPS)) {
            face.color = colors[plane];
        }
    }
    let place = |p| stock.frame.local(stock.geometry.frame.world(p));
    let holes = clip_pockets(stock, settings, tools, lower, seam, place, &mut shell)?;
    let world = |ring: Vec<DVec3>| ring.into_iter().map(|p| stock.frame.world(p)).collect();
    shell.extend(holed_face(world(opening_face.vertices), holes.into_iter().map(world).collect(),
        opening_face.normal, opening_face.color, stock.frame)?);
    Some(shell)
}

/// Clip each cutter at the seam. The caller places the resulting pocket on
/// either a new partition face or the actual surface of touching stock.
fn clip_pockets(
    stock: &JointStock, settings: &JointSettings, tools: &[Vec<Polygon>],
    lower: bool, seam: f64, place: impl Fn(DVec3) -> DVec3 + Copy, shell: &mut Vec<Polygon>,
) -> Option<Vec<Vec<DVec3>>> {
    let (d, u) = (settings.depth_axis, settings.width_axis);
    let v = 3 - d - u;
    let local = |p| stock.geometry.frame.local(stock.frame.world(p));
    let mut holes = Vec::new();
    for tool in tools {
        let mut opening: Vec<DVec3> = Vec::new();
        for face in tool {
            let points: Vec<_> = face.vertices.iter().copied().map(local).collect();
            let mut clipped = Vec::new();
            for (&p, &q) in points.iter().zip(points.iter().cycle().skip(1)) {
                let side = |p: DVec3| if lower { seam - p[d] } else { p[d] - seam };
                if side(p) >= -EPS { clipped.push(p); }
                if (side(p) > 0. && side(q) < 0.) || (side(p) < 0. && side(q) > 0.) {
                    clipped.push(p.lerp(q, side(p) / (side(p) - side(q))));
                }
            }
            for p in &mut clipped {
                if (p[d] - seam).abs() <= EPS {
                    p[d] = seam;
                    if !opening.iter().any(|q| q.distance(*p) <= EPS) { opening.push(*p); }
                }
            }
            if clipped.len() < 3 || clipped.iter().all(|p| (p[d] - seam).abs() <= EPS) { continue; }
            let mut wall = Polygon::new(clipped.into_iter().map(place).collect(), face.color, stock.frame.epsilon)?;
            wall.flip();
            shell.push(wall);
        }
        if opening.len() < 3 { return None; }
        let center = opening.iter().copied().sum::<DVec3>() / opening.len() as f64;
        opening.sort_by(|a, b| (a[v] - center[v]).atan2(a[u] - center[u])
            .total_cmp(&(b[v] - center[v]).atan2(b[u] - center[u])));
        holes.push(opening.into_iter().map(place).collect::<Vec<_>>());
    }
    Some(holes)
}

/// A flush joint can open into a long face already carrying other pockets.
/// Rebuild just that plane and keep the existing walls and all other faces.
fn cut_flush(
    stock: &JointStock, settings: &JointSettings, incoming: &[Polygon],
    member: usize, tools: &[Vec<Polygon>], lower: bool,
) -> Option<Vec<Polygon>> {
    let d = stock.contact_axis?;
    let axes = stock.geometry.frame;
    let seam = stock.geometry.bounds.0[d];
    let outward = axes.world(DVec3::AXES[d]) * if lower { 1. } else { -1. };
    let surface = stock.solids[member].iter().max_by(|a, b|
        a.normal.dot(outward).total_cmp(&b.normal.dot(outward)))?;
    let normal = surface.normal;
    let distance = |p: DVec3| normal.dot(p) - surface.w;
    // Measure depth from the real plane, including any slight tilt. Shift
    // the whole profile together so a biscuit's tips land exactly on it.
    let place = |mut p: DVec3| {
        let point = stock.frame.local(axes.world(p));
        p[d] = seam;
        let offset = distance(stock.frame.local(axes.world(p)));
        point - outward * (offset / normal.dot(outward))
    };
    let mut shell = Vec::new();
    let holes = clip_pockets(stock, settings, tools, lower, seam, place, &mut shell)?;
    let bounds = |faces: &[Polygon]| faces.iter().flat_map(|face| &face.vertices)
        .map(|&p| axes.local(stock.frame.world(p)))
        .fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let reaches: Vec<_> = tools.iter().map(|tool| {
        let (lo, hi) = bounds(tool);
        (lo - crate::faces::TOL, hi + crate::faces::TOL)
    }).collect();
    let mut facets = Vec::new();
    for face in incoming {
        if face.vertices.iter().all(|&p| distance(p).abs() <= stock.frame.epsilon) {
            facets.push(face.clone());
        } else {
            // A previous cut in the way needs full solid clipping.
            let (lo, hi) = bounds(std::slice::from_ref(face));
            if reaches.iter().any(|&(a, b)| a.cmplt(hi).all() && b.cmpgt(lo).all()) {
                return None;
            }
            shell.push(face.clone());
        }
    }
    shell.extend(screws::open_face(facets, holes, stock.frame)?);
    Some(shell)
}

/// Triangulate one planar face with all its openings together. The ordinary
/// solid output still merges coplanar triangles and validates the result.
pub(super) fn holed_face(boundary: Vec<DVec3>, holes: Vec<Vec<DVec3>>, normal: DVec3, color: Option<[u8; 3]>,
    frame: Frame) -> Option<Vec<Polygon>>
{
    let mut mesh = Model::default();
    let mut rings = Vec::new();
    for points in std::iter::once(boundary).chain(holes) {
        let mut ring = Vec::new();
        for point in points {
            let id = mesh.id();
            mesh.vertices.insert(id, crate::Vertex { id, position: point });
            ring.push(id);
        }
        rings.push(ring);
    }
    let face = crate::Face { id: 0, vertices: rings.remove(0), holes: rings };
    let triangles = mesh.face_triangles(&face);
    if triangles.is_empty() { return None; }
    Some(triangles.into_iter().filter_map(|triangle| {
        // Aligned openings can produce collapsed triangulation fragments from
        // floating-point roundoff. Discard them as the solid importer does.
        let mut polygon = Polygon::new(triangle.map(|p| frame.local(p)).to_vec(), color, frame.epsilon)?;
        if polygon.normal.dot(normal) < 0. { polygon.flip(); }
        Some(polygon)
    }).collect())
}

pub(super) fn cut(
    stock: &JointStock,
    settings: &JointSettings,
    mut solids: [Vec<Polygon>; 2],
) -> Result<[Vec<Polygon>; 2], &'static str> {
    if settings.kind == JointKind::Screw {
        screws::layout(stock.options(), settings)?;
    }
    if !fits(stock, settings) {
        return Err(tr!("core.joinery.pockets_do_not_fit"));
    }
    let (lo, hi) = stock.geometry.bounds;
    let d = settings.depth_axis;
    let seam = (lo[d] + hi[d]) * 0.5;
    let forward = stock.options().forward(d);
    for (i, solid) in solids.iter_mut().enumerate() {
        if settings.kind == JointKind::Screw && let Some(result) = screws::drill(stock, settings, solid, i) {
            *solid = result;
            continue;
        }
        // Straight screws only pass through the first board; their pilots in
        // the second open onto the seam like any other rounded pocket.
        let insert = matches!(settings.kind, JointKind::Biscuit | JointKind::Domino | JointKind::Dowel);
        let rounded = insert || (settings.kind == JointKind::Screw && i == 1);
        let count = if rounded { settings.pocket_count } else { 1 };
        let tools = if settings.kind == JointKind::PocketScrew {
            let mode = if i == 0 { ScrewGeometry::Entry } else { ScrewGeometry::Pilot };
            screw_tools(stock.options(), stock.frame, settings, mode)?
        } else if settings.kind == JointKind::Screw {
            let cut = if i == 0 { screws::ScrewCut::Countersunk } else { screws::ScrewCut::Pilot };
            screws::solids(stock.options(), stock.frame, settings, cut)?
        } else { (0..count).map(|index| pocket(stock.geometry, stock.frame, settings, index,
            if i == 1 { settings.clearance } else { 0. })).collect::<Result<Vec<_>, _>>()? };
        let lower = (i == 0) == forward;
        if rounded && let Some(result) = cut_box(stock, settings, solid, i, &tools, lower) {
            *solid = result;
            continue;
        }
        // The angled pilot also opens only on the receiver's seam. Rebuild
        // that face once so later screws don't split earlier pilot walls.
        if (insert || (settings.kind == JointKind::PocketScrew && i == 1))
            && let Some(result) = cut_flush(stock, settings, solid, i, &tools, lower)
        {
            *solid = result;
            continue;
        }
        // A face-contact seam has no shared material to partition.
        if stock.contact_axis.is_none() {
            let (mut l, mut h) = (lo, hi);
            if (i == 0) == forward {
                l[d] = seam;
            } else {
                h[d] = seam;
            }
            let half = prism(
                box_points(l, h).map(|p| stock.geometry.frame.world(p)),
                stock.frame,
            )?;
            let waste = csg::apply(
                stock.overlap.clone(),
                half,
                Boolean::Intersect,
                stock.frame.epsilon,
            )?;
            *solid = csg::apply(
                solid.clone(),
                waste,
                Boolean::Difference,
                stock.frame.epsilon,
            )?;
        }
        if settings.kind == JointKind::Groove && i == 0 {
            continue;
        }
        for tool in tools {
            let before = csg::volume(solid).abs();
            *solid = csg::apply(
                solid.clone(),
                tool,
                Boolean::Difference,
                stock.frame.epsilon,
            )?;
            if before - csg::volume(solid).abs() <= stock.frame.epsilon.powi(3) * 8. {
                return Err(tr!("core.joinery.pockets_do_not_fit"));
            }
        }
    }
    Ok(solids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::{Connection, ConnectionOperation};
    use crate::{Document, SolidOperation};

    const KINDS: [JointKind; 4] = [
        JointKind::Biscuit,
        JointKind::Domino,
        JointKind::Groove,
        JointKind::LooseTongue,
    ];

    #[test]
    fn pocket_screws_drill_a_flush_shelf_and_side_without_changing_stock_bounds() {
        use super::super::tests::board_at;

        let settings = JointSettings { kind: JointKind::PocketScrew, pocket_count: 2, ..Default::default() };
        for x in [-0.018, 0.38] {
            let mut stock = Model::default();
            let shelf = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.38, 0.3, 0.018), false);
            let side = board_at(&mut stock, DVec3::new(x, 0., 0.), DVec3::new(x + 0.018, 0.3, 0.6), false);
            let members = [shelf, side];
            let options = stock.prepare_joinery(members).unwrap();
            assert!(options.has_face_contact());
            let mut cut = stock.clone();
            cut.test_cut_joint(members, &settings).unwrap();
            cut.validate().unwrap();
            assert_eq!(options.supported_axes(&settings), vec![(0, 1)]);
            for id in members {
                let selection = BTreeSet::from([id]);
                let (lo, hi) = stock.selection_bounds(&selection).unwrap();
                let (a, b) = cut.selection_bounds(&selection).unwrap();
                assert!(lo.distance(a) < EPS && hi.distance(b) < EPS);
                assert!(cut.solid_volume(id).unwrap() < stock.solid_volume(id).unwrap());
            }
            let screws = options.connecting_parts(&cut, &settings).unwrap();
            assert_eq!(screws.objects.len(), 2);
            screws.validate().unwrap();
        }
    }

    #[test]
    fn pocket_screws_use_the_contact_patch_when_a_long_side_is_slightly_tilted() {
        use super::super::tests::board_at;

        // The support touches the side along its top edge. Over the height of
        // the support the two planes differ by less than a micron, but the
        // side's far corners drift several microns past the support's end.
        for tilt in [-0.00015, 0.00015] {
            let mut stock = Model::default();
            let end = DVec3::new(0.018, 0., 0.12);
            let side = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.018, 0.6, 0.75), false);
            let support = board_at(&mut stock, DVec3::new(0.018, 0., 0.), DVec3::new(1., 0.018, 0.12), false);
            let selection = BTreeSet::from([side]);
            stock.rotate_selection(&selection, end, DVec3::X, 0.003).unwrap();
            stock.rotate_selection(&selection, end, DVec3::Y, tilt).unwrap();
            let members = [support, side];
            let settings = JointSettings {
                kind: JointKind::PocketScrew, width_axis: 2, pocket_count: 2, trim: TrimBoard::First,
                ..Default::default()
            };
            let options = stock.prepare_joinery(members).unwrap();
            assert!(options.has_face_contact());
            assert_eq!(options.supported_axes(&settings), vec![(0, 2)]);
            assert!(stock.prepare_joinery([side, support]).unwrap().requires_swapped_boards(settings.kind));
            assert!(stock.touching_joinery_extension(members).is_none());
            let mut cut = stock.clone();
            cut.test_cut_joint(members, &settings).unwrap();
            assert!(cut.joint_defects(&stock, members, options.overlap(), &settings).unwrap().is_empty());

            // Material beyond the seam tolerance must still block Apply.
            cut.move_selection(&selection, DVec3::X * 0.001).unwrap();
            let defects = cut.joint_defects(&stock, members, options.overlap(), &settings).unwrap();
            assert!(defects.iter().any(|issue| issue.fault == JointFault::Interference));

            // A gap smaller than a micron still fails the plane contact test.
            stock.move_selection(&selection, -DVec3::X * 0.0000007).unwrap();
            assert!(stock.prepare_joinery(members).is_err());
        }
    }

    #[test]
    fn pocket_screws_follow_a_rail_copied_straight_down_a_slightly_tilted_cabinet() {
        use super::super::tests::board_at;

        let mut stock = Model::default();
        let left = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.018, 0.6, 0.75), false);
        let right = board_at(&mut stock, DVec3::new(1., 0., 0.), DVec3::new(1.018, 0.6, 0.75), false);
        let top = board_at(&mut stock, DVec3::new(0.018, 0., 0.63), DVec3::new(1., 0.018, 0.75), false);
        // Copying along project Z leaves the parallel faces about 1.4 microns
        // apart at one end and overlapping by the same amount at the other.
        stock.rotate_selection(&BTreeSet::from([left, right, top]), DVec3::ZERO, DVec3::Y, 0.00013).unwrap();
        let rail = stock.copy_entities(&BTreeSet::from([top]));
        let bottom = *stock.paste_entities(&rail, -DVec3::Z * 0.62).first().unwrap();
        let settings = JointSettings {
            kind: JointKind::PocketScrew, width_axis: 2, pocket_count: 2, ..Default::default()
        };
        for rail in [top, bottom] {
            for side in [left, right] {
                let members = [rail, side];
                let options = stock.prepare_joinery(members).unwrap();
                assert!(options.has_face_contact());
                assert_eq!(options.supported_axes(&settings), vec![(0, 2)]);
                assert!(stock.prepare_joinery([side, rail]).unwrap().requires_swapped_boards(settings.kind));
                stock.add_connection(Connection {
                    members, entry_face: None, operation: ConnectionOperation::Joinery(settings.clone()),
                }).unwrap();
            }
        }
        let cut = stock.evaluate_joinery();
        assert!(cut.errors.is_empty(), "{:?}", cut.errors);
        for side in [left, right] {
            let openings: usize = cut.model.objects[&side].entities.iter()
                .filter_map(|id| cut.model.faces.get(id)).map(|face| face.holes.len()).sum();
            assert_eq!(openings, 4);
            let members = [bottom, side];
            let overlap = stock.prepare_joinery(members).unwrap().overlap();
            assert!(cut.model.joint_defects(&stock, members, overlap, &settings).unwrap().is_empty());
        }
    }

    #[test]
    fn flush_pocket_screws_reject_gaps_edge_contact_and_invalid_drilling() {
        let (mut stock, members) = super::super::tests::pair();
        let second = BTreeSet::from([members[1]]);
        stock.move_selection(&second, DVec3::X * 0.05).unwrap();
        let settings = JointSettings { kind: JointKind::PocketScrew, ..Default::default() };
        for offset in [DVec3::X * 0.0000007, DVec3::X * 0.001, DVec3::Y * 0.1] {
            let mut moved = stock.clone();
            moved.move_selection(&second, offset).unwrap();
            assert!(moved.joinery_options(members, &settings).0.is_none());
            let before = moved.clone();
            assert!(moved.test_cut_joint(members, &settings).is_err());
            assert_eq!(moved, before);
        }
        for invalid in [
            JointSettings { depth_axis: 1, width_axis: 0, ..settings.clone() },
            JointSettings { width_axis: 2, ..settings.clone() },
            JointSettings { pocket_depth: 0.31, ..settings.clone() },
            JointSettings { pocket_count: 16, ..settings },
        ] {
            let mut cut = stock.clone();
            assert!(cut.test_cut_joint(members, &invalid).is_err());
            assert_eq!(cut, stock);
        }
    }

    #[test]
    fn pocket_screw_cannot_enter_the_narrow_edge_of_the_extended_stem() {
        let mut stock = Model::default();
        let stem = super::super::tests::board_at(
            &mut stock, DVec3::new(0.089, 0.2, 0.), DVec3::new(0.5, 0.289, 0.019), false,
        );
        let bar = super::super::tests::board_at(
            &mut stock, DVec3::ZERO, DVec3::new(0.089, 0.8, 0.019), false,
        );
        let members = [stem, bar];
        let extension = stock.touching_joinery_extension(members).unwrap();
        let edge_entry = JointSettings {
            kind: JointKind::PocketScrew,
            depth_axis: 0,
            width_axis: 2,
            pocket_count: 2,
            ..Default::default()
        };
        let broad_face = JointSettings { width_axis: 1, ..edge_entry.clone() };
        for options in [extension.options(), {
            stock.extend_joinery_stock(extension).unwrap();
            stock.prepare_joinery(members).unwrap()
        }] {
            assert_eq!(options.validate_contact(&edge_entry), Err(tr!("joinery.pocket_screw_broad_face")));
            assert_eq!(options.supported_axes(&edge_entry), vec![(0, 1)]);
        }

        let mut cut = stock.clone();
        assert_eq!(
            cut.test_cut_joint(members, &edge_entry),
            Err(tr!("joinery.pocket_screw_broad_face"))
        );
        assert_eq!(cut, stock);
        cut.test_cut_joint(members, &broad_face).unwrap();
        cut.validate().unwrap();
    }

    #[test]
    fn inspection_connectors_match_the_cut_layout_without_editing_stock() {
        let (stock, members) = super::super::tests::pair();
        let prior = stock.clone();
        let options = stock.prepare_joinery(members).unwrap();
        for (kind, pegged, count) in [
            (JointKind::Biscuit, false, 2),
            (JointKind::Domino, false, 2),
            (JointKind::Dowel, false, 2),
            (JointKind::PocketScrew, false, 2),
            (JointKind::LooseTongue, false, 1),
            (JointKind::MortiseTenon, true, 1),
            (JointKind::Groove, false, 0),
            (JointKind::MortiseTenon, false, 0),
        ] {
            let settings = JointSettings { kind, pegged, pocket_count: 2, ..Default::default() };
            let parts = options.connecting_parts(&stock, &settings).unwrap();
            assert_eq!(parts.objects.len(), count, "{kind:?}, pegged={pegged}");
            parts.validate().unwrap();
            for &id in parts.objects.keys() {
                assert!(parts.solid_volume(id).unwrap() > 0., "{kind:?}");
            }
            if matches!(kind, JointKind::Biscuit | JointKind::Domino | JointKind::Dowel | JointKind::LooseTongue) {
                let (lo, hi) = parts.bounds().unwrap();
                let seam = (options.overlap().bounds.0.x + options.overlap().bounds.1.x) * 0.5;
                assert!((lo.x - (seam - settings.pocket_depth)).abs() < EPS, "{kind:?}");
                assert!((hi.x - (seam + settings.pocket_depth)).abs() < EPS, "{kind:?}");
            }
        }
        assert_eq!(stock, prior);
    }

    #[test]
    fn flush_inserts_preserve_all_pockets_on_a_slightly_tilted_cabinet_side() {
        use super::super::tests::board_at;

        // Two upright rails and one flat rail meet different parts of a
        // single side. Their pocket openings run in two directions.
        let mut stock = Model::default();
        let side = board_at(&mut stock, DVec3::new(0.5, 0., 0.), DVec3::new(0.518, 0.6, 0.75), false);
        let pivot = DVec3::new(0.5, 0., 0.12);
        let tilt = 0.00015_f64;
        let selection = BTreeSet::from([side]);
        stock.rotate_selection(&selection, pivot, DVec3::X, 0.003).unwrap();
        stock.rotate_selection(&selection, pivot, DVec3::Y, tilt).unwrap();
        let rails = [(0.02, 0.12, 2), (0.02, 0.70, 2), (0.20, 0.70, 1)].map(|(y, z, width)| {
            let end = pivot.x + (z - pivot.z) * tilt.to_radians().tan();
            let (dy, dz) = if width == 2 { (0.018, 0.12) } else { (0.12, 0.018) };
            let rail = board_at(&mut stock, DVec3::new(0., y, z - dz), DVec3::new(end, y + dy, z), false);
            (rail, width)
        });
        for kind in [JointKind::Biscuit, JointKind::Domino, JointKind::Dowel] {
            for reverse in [false, true] {
                let mut source = stock.clone();
                for (rail, width_axis) in rails {
                    let members = if reverse { [side, rail] } else { [rail, side] };
                    let settings = JointSettings { kind, width_axis, pocket_count: 2, ..Default::default() };
                    source.add_connection(Connection {
                        members, entry_face: None, operation: ConnectionOperation::Joinery(settings),
                    }).unwrap();
                }
                let result = source.evaluate_joinery();
                assert!(result.errors.is_empty(), "{kind:?}, reversed={reverse}: {:?}", result.errors);
                result.model.validate().unwrap();
                let openings = |id| result.model.objects[&id].entities.iter()
                    .filter_map(|id| result.model.faces.get(id)).map(|f| f.holes.len()).sum::<usize>();
                assert_eq!(openings(side), 6, "{kind:?}");
                for (rail, _) in rails {
                    assert_eq!(openings(rail), 2);
                    assert!(result.model.solid_volume(rail).unwrap() < stock.solid_volume(rail).unwrap());
                }
                assert!(result.model.solid_volume(side).unwrap() < stock.solid_volume(side).unwrap());
                assert_eq!(source.vertices, stock.vertices);
            }
        }
    }

    #[test]
    fn flush_inserts_fall_back_to_clipping_when_an_earlier_cut_crosses_the_pocket() {
        use super::super::tests::board_at;

        let mut model = Model::default();
        let rail = board_at(&mut model, DVec3::ZERO, DVec3::new(0.4, 0.12, 0.018), false);
        let side = board_at(&mut model, DVec3::new(0.4, 0., 0.), DVec3::new(0.418, 0.5, 0.7), false);
        let stock = JointStock::new(&model, [rail, side]).unwrap();
        let settings = JointSettings { kind: JointKind::Domino, ..Default::default() };
        let tools = [pocket(stock.geometry, stock.frame, &settings, 0, 0.).unwrap()];
        let original = &stock.solids[1];
        assert!(cut_flush(&stock, &settings, original, 1, &tools, false).is_some());
        // Cut from below, leaving the opening plane itself intact.
        let notch = prism(box_points(DVec3::new(0.405, 0.04, -0.01), DVec3::new(0.41, 0.08, 0.02)),
            stock.frame).unwrap();
        let notched = csg::apply(original.clone(), notch, Boolean::Difference, stock.frame.epsilon).unwrap();
        assert!(cut_flush(&stock, &settings, &notched, 1, &tools, false).is_none());
    }

    #[test]
    fn direct_rounded_pockets_match_boolean_machining_and_form_closed_solids() {
        for kind in [JointKind::Biscuit, JointKind::Domino] {
            for count in [1, 4, 16] {
                let mut model = Model::default();
                let members = [
                    super::super::tests::board_at(&mut model, DVec3::ZERO, DVec3::new(0.3, 0.8, 0.04), false),
                    super::super::tests::board_at(&mut model, DVec3::new(0.25, 0., 0.), DVec3::new(0.55, 0.8, 0.04), false),
                ];
                let stock = JointStock::new(&model, members).unwrap();
                let settings = JointSettings { kind, pocket_count: count, ..Default::default() };
                let (lo, hi) = stock.geometry.bounds;
                let seam = (lo.x + hi.x) * 0.5;
                for member in 0..2 {
                    let tools = (0..count).map(|index| pocket(stock.geometry, stock.frame, &settings, index,
                        if member == 1 { settings.clearance } else { 0. }).unwrap()).collect::<Vec<_>>();
                    let fast = cut_box(&stock, &settings, &stock.solids[member], member, &tools, member == 0)
                        .unwrap_or_else(|| panic!("direct pocket cut failed: {kind:?}, count={count}, member={member}"));
                    let (mut l, mut h) = (lo, hi);
                    if member == 0 { l.x = seam; } else { h.x = seam; }
                    let half = prism(box_points(l, h).map(|p| stock.geometry.frame.world(p)), stock.frame).unwrap();
                    let waste = csg::apply(stock.overlap.clone(), half, Boolean::Intersect, stock.frame.epsilon).unwrap();
                    let mut reference = csg::apply(stock.solids[member].clone(), waste, Boolean::Difference, stock.frame.epsilon).unwrap();
                    for tool in tools {
                        reference = csg::apply(reference, tool, Boolean::Difference, stock.frame.epsilon).unwrap();
                    }
                    assert!((csg::volume(&fast) - csg::volume(&reference)).abs() < 1e-9,
                        "{kind:?}, count={count}, member={member}");
                    let mut result = Model::default();
                    let id = solids::output(&mut result, fast.clone(), stock.frame, "Pocket result", false, true).unwrap().unwrap();
                    result.validate().unwrap();
                    assert!(result.solid_volume(id).unwrap() > 0.);
                    assert!(cut_box(&stock, &settings, &fast, member, &[], member == 0).is_none(),
                        "previously machined boards must keep their existing cuts");
                }
            }
        }
    }

    #[test]
    fn pockets_remove_their_measured_volume_and_preserve_source_relations() {
        for kind in KINDS {
            for reverse in [false, true] {
                let (mut source, mut members) = super::super::tests::pair();
                if reverse {
                    members.swap(0, 1);
                }
                let settings = JointSettings {
                    kind,
                    clearance: 0.,
                    pocket_count: 2,
                    ..Default::default()
                };
                let stock = JointStock::new(&source, members).unwrap();
                let scale =
                    source.solid_volume(members[0]).unwrap() / csg::volume(&stock.solids[0]).abs();
                let count = if matches!(kind, JointKind::Biscuit | JointKind::Domino) {
                    2
                } else {
                    1
                };
                let pocket_volume = (0..count)
                    .map(|index| {
                        csg::volume(&pocket(stock.geometry, stock.frame, &settings, index, 0.).unwrap()).abs() * scale
                    })
                    .sum::<f64>();
                let expected_removed =
                    pocket_volume * if kind == JointKind::Groove { 0.5 } else { 1. };
                let union_volume = members
                    .iter()
                    .map(|id| source.solid_volume(*id).unwrap())
                    .sum::<f64>()
                    - csg::volume(&stock.overlap).abs() * scale;
                let id = source
                    .add_connection(Connection {
                        members,
                        entry_face: None,
                        operation: ConnectionOperation::Joinery(settings),
                    })
                    .unwrap();
                let saved = source.clone();
                let result = source.evaluate_joinery();
                assert!(
                    result.errors.is_empty(),
                    "{kind:?}, reverse={reverse}: {:?}",
                    result.errors
                );
                result.model.validate().unwrap();
                let total = members
                    .iter()
                    .map(|id| result.model.solid_volume(*id).unwrap())
                    .sum::<f64>();
                assert!(
                    (union_volume - total - expected_removed).abs() < 1e-9,
                    "{kind:?}"
                );
                let mut model = result.model;
                assert!(
                    model
                        .boolean_solids(members[0], members[1], SolidOperation::Intersect)
                        .is_err()
                );
                assert_eq!(source, saved);
                let restored = Document::from_json(
                    &serde_json::to_string(&Document {
                        model: source.clone(),
                        ..Default::default()
                    })
                    .unwrap(),
                )
                .unwrap();
                assert_eq!(restored.model.connections[&id], source.connections[&id]);
                assert!(restored.model.evaluate_joinery().errors.is_empty());
            }
        }
    }

    #[test]
    fn groove_cuts_one_member_and_loose_tongue_cuts_both() {
        let (source, members) = super::super::tests::pair();
        let mut groove = source.clone();
        let mut tongue = source.clone();
        groove
            .test_cut_joint(
                members,
                &JointSettings {
                    kind: JointKind::Groove,
                    clearance: 0.,
                    ..Default::default()
                },
            )
            .unwrap();
        tongue
            .test_cut_joint(
                members,
                &JointSettings {
                    kind: JointKind::LooseTongue,
                    clearance: 0.,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(
            (groove.solid_volume(members[1]).unwrap() - tongue.solid_volume(members[1]).unwrap())
                .abs()
                < 1e-10
        );
        let slot = 0.1 * 0.004 * 0.01;
        assert!(
            (groove.solid_volume(members[0]).unwrap()
                - tongue.solid_volume(members[0]).unwrap()
                - slot)
                .abs()
                < 1e-10
        );
    }

    #[test]
    fn domino_capsule_and_biscuit_lens_have_distinct_rounded_profiles() {
        let (model, members) = super::super::tests::pair();
        let stock = JointStock::new(&model, members).unwrap();
        let scale = model.solid_volume(members[0]).unwrap() / csg::volume(&stock.solids[0]).abs();
        let settings = JointSettings {
            kind: JointKind::Domino,
            clearance: 0.,
            ..Default::default()
        };
        let domino = pocket(stock.geometry, stock.frame, &settings, 0, 0.).unwrap();
        let radius = settings.pocket_thickness * 0.5;
        // Rounded ends are polygonized with eight segments per semicircle.
        let circle_area = 8. * radius.powi(2) * (std::f64::consts::PI / 8.).sin();
        let expected = ((settings.pocket_width - settings.pocket_thickness)
            * settings.pocket_thickness
            + circle_area)
            * 2.
            * settings.pocket_depth;
        assert!((csg::volume(&domino).abs() * scale - expected).abs() < 1e-12);
        let biscuit = pocket(
            stock.geometry,
            stock.frame,
            &JointSettings {
                kind: JointKind::Biscuit,
                ..settings.clone()
            },
            0,
            0.,
        )
        .unwrap();
        assert!(biscuit.len() > 8 && domino.len() > 8);
        assert!((csg::volume(&biscuit).abs() - csg::volume(&domino).abs()).abs() > 1e-8);
        // Equal width/thickness is a circular mortise, with no degenerate sides.
        assert!(
            pocket(
                stock.geometry,
                stock.frame,
                &JointSettings {
                    pocket_width: settings.pocket_thickness,
                    ..settings
                },
                0,
                0.
            )
            .is_ok()
        );
    }

    #[test]
    fn invalid_dimensions_and_overcrowded_pockets_are_rejected_atomically() {
        let (source, members) = super::super::tests::pair();
        for kind in KINDS {
            let base = JointSettings {
                kind,
                ..Default::default()
            };
            for settings in [
                JointSettings {
                    pocket_thickness: 0.04,
                    ..base.clone()
                },
                JointSettings {
                    pocket_depth: 1.,
                    ..base.clone()
                },
                JointSettings {
                    pocket_width: f64::NAN,
                    ..base.clone()
                },
                JointSettings {
                    pocket_depth: 0.,
                    ..base.clone()
                },
                JointSettings {
                    pocket_count: 0,
                    ..base.clone()
                },
                JointSettings {
                    pocket_count: 17,
                    ..base.clone()
                },
            ] {
                let mut model = source.clone();
                assert!(
                    model.test_cut_joint(members, &settings).is_err(),
                    "{settings:?}"
                );
                assert_eq!(model, source);
            }
            if matches!(kind, JointKind::Biscuit | JointKind::Domino) {
                let mut model = source.clone();
                assert!(
                    model
                        .test_cut_joint(
                            members,
                            &JointSettings {
                                pocket_count: 4,
                                ..base
                            }
                        )
                        .is_err()
                );
                assert_eq!(model, source);
            }
        }
    }

    #[test]
    fn settings_edits_invalidate_cached_pockets_and_repeated_evaluation_reuses_them() {
        for kind in KINDS {
            let (mut source, members) = super::super::tests::pair();
            let settings = JointSettings {
                kind,
                ..Default::default()
            };
            let id = source
                .add_connection(Connection {
                    members,
                    entry_face: None,
                    operation: ConnectionOperation::Joinery(settings.clone()),
                })
                .unwrap();
            let mut cache = EvaluationCache::default();
            assert!(cache.evaluate(&source).errors.is_empty());
            assert!(cache.evaluate(&source).errors.is_empty());
            assert_eq!(cache.evaluations, 1);
            for edited in [
                JointSettings {
                    pocket_width: 0.035,
                    ..settings.clone()
                },
                JointSettings {
                    pocket_thickness: 0.006,
                    ..settings.clone()
                },
                JointSettings {
                    pocket_depth: 0.012,
                    ..settings.clone()
                },
                JointSettings {
                    pocket_count: 2,
                    ..settings.clone()
                },
            ] {
                source.connections.get_mut(&id).unwrap().operation =
                    ConnectionOperation::Joinery(edited);
                let before = cache.evaluations;
                let cached = cache.evaluate(&source);
                let fresh = source.evaluate_joinery();
                assert!(cached.errors.is_empty(), "{kind:?}: {:?}", cached.errors);
                assert_eq!(cached.errors, fresh.errors);
                assert_eq!(cache.evaluations, before + 1);
                for member in members {
                    assert!(
                        (cached.model.solid_volume(member).unwrap()
                            - fresh.model.solid_volume(member).unwrap())
                        .abs()
                            < 1e-10
                    );
                }
            }
        }
    }
}
