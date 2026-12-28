//! Group/component operands, BSP booleans, surface intersections, and planar output.
use crate::{
    DVec2, DVec3, Edge, Face, Model, Object, ObjectKind, Vertex,
    csg::{self, Boolean, Polygon},
    faces,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolidOperation {
    OuterShell,
    Union,
    Intersect,
    Trim,
    Split,
}
impl SolidOperation {
    pub fn label(self) -> &'static str {
        match self {
            Self::OuterShell => tr!("core.solids.combine"),
            Self::Union => tr!("core.solids.union"),
            Self::Intersect => tr!("core.solids.intersect"),
            Self::Trim => tr!("core.solids.trim"),
            Self::Split => tr!("core.solids.split"),
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    center: DVec3,
    scale: f64,
    pub(crate) epsilon: f64,
}
impl Frame {
    pub(crate) fn new(models: &[&Model]) -> Result<Self, &'static str> {
        let mut points = models
            .iter()
            .flat_map(|m| m.vertices.values().map(|v| v.position));
        let first = points
            .next()
            .ok_or(tr!("core.solids.choose_a_closed_solid_with_filled_faces"))?;
        let (lo, hi) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let scale = (hi - lo).max_element();
        if scale < 1e-7 {
            return Err(tr!("core.solids.the_solid_is_too_small"));
        }
        Ok(Self {
            center: (lo + hi) * 0.5,
            scale,
            epsilon: (1e-7 / scale).clamp(1e-12, 1e-8),
        })
    }
    pub(crate) fn local(self, p: DVec3) -> DVec3 {
        (p - self.center) / self.scale
    }
    pub(crate) fn world(self, p: DVec3) -> DVec3 {
        p * self.scale + self.center
    }
}
#[derive(Clone)]
struct Indexed {
    points: Vec<DVec3>,
    polygons: Vec<(Vec<usize>, Option<[u8; 3]>)>,
}
struct Pool {
    points: Vec<DVec3>,
    bins: BTreeMap<[i64; 3], Vec<usize>>,
    epsilon: f64,
}
impl Pool {
    fn key(&self, p: DVec3) -> [i64; 3] {
        p.to_array().map(|v| (v / self.epsilon).round() as i64)
    }
    fn add(&mut self, p: DVec3) -> usize {
        let key = self.key(p);
        // Most points repeat a corner already added. Points kept here are more
        // than the tolerance apart, so an exact repeat has no other match.
        if let Some(&id) = self.bins.get(&key)
            .and_then(|ids| ids.iter().find(|&&id| self.points[id] == p))
        {
            return id;
        }
        for x in -1..=1 {
            for y in -1..=1 {
                let (x, y) = (key[0] + x, key[1] + y);
                for (_, ids) in self.bins.range([x, y, key[2] - 1]..=[x, y, key[2] + 1]) {
                    if let Some(&id) = ids
                        .iter()
                        .find(|&&id| self.points[id].distance(p) <= self.epsilon)
                    {
                        return id;
                    }
                }
            }
        }
        let id = self.points.len();
        self.points.push(p);
        self.bins.entry(key).or_default().push(id);
        id
    }
}
/// Points sorted along each axis, so an edge is only compared with the points
/// beside it instead of every point of the solid.
struct PointIndex<'a> {
    points: &'a [DVec3],
    axes: [Vec<(f64, usize)>; 3],
}
impl<'a> PointIndex<'a> {
    fn new(points: &'a [DVec3]) -> Self {
        let axes = std::array::from_fn(|axis| {
            let mut sorted: Vec<_> = points.iter().enumerate().map(|(id, p)| (p[axis], id)).collect();
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            sorted
        });
        Self { points, axes }
    }
    /// Points lying inside the edge from `a` to `b`, ordered along it.
    fn splits(&self, a: usize, b: usize, epsilon: f64) -> Vec<(f64, usize)> {
        let (start, end) = (self.points[a], self.points[b]);
        let delta = end - start;
        let length = delta.length_squared();
        // Twice the tolerance leaves room for rounding. The exact distance
        // below still decides which points split the edge.
        let lo = start.min(end) - 2. * epsilon;
        let hi = start.max(end) + 2. * epsilon;
        let nearby = (0..3)
            .map(|axis| {
                let sorted = &self.axes[axis];
                let first = sorted.partition_point(|(v, _)| *v < lo[axis]);
                let last = sorted.partition_point(|(v, _)| *v <= hi[axis]);
                &sorted[first..last]
            })
            .min_by_key(|points| points.len())
            .unwrap();
        let mut splits = vec![];
        for &(_, id) in nearby {
            let p = self.points[id];
            if id == a || id == b || p.cmplt(lo).any() || p.cmpgt(hi).any() {
                continue;
            }
            let t = (p - start).dot(delta) / length;
            if t > 0. && t < 1. && (start + delta * t).distance(p) <= epsilon {
                splits.push((t, id));
            }
        }
        splits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        splits
    }
}
fn indexed(
    polygons: &[Polygon],
    extras: impl IntoIterator<Item = DVec3>,
    epsilon: f64,
) -> Result<Indexed, &'static str> {
    indexed_with_bores(polygons, extras, epsilon, 0)
}

fn indexed_with_bores(
    polygons: &[Polygon],
    extras: impl IntoIterator<Item = DVec3>,
    epsilon: f64,
    bores: usize,
) -> Result<Indexed, &'static str> {
    // Each 32-sided through hole adds 64 wall triangles and 34
    // triangles on each pierced face.
    if polygons.len() > 12_000 + 132 * bores {
        return Err(tr!("core.solids.the_result_has_too_many_surface_fragments"));
    }
    let mut pool = Pool {
        points: vec![],
        bins: BTreeMap::new(),
        epsilon,
    };
    let mut rings: Vec<_> = polygons
        .iter()
        .map(|p| {
            (
                p.vertices.iter().map(|p| pool.add(*p)).collect::<Vec<_>>(),
                p.color,
            )
        })
        .collect();
    for point in extras {
        pool.add(point);
    }
    if pool.points.len() > 4096 + 64 * bores {
        return Err(tr!("core.solids.these_solids_have_too_many_vertices_for_this"));
    }
    // Split T-junctions introduced by clipping or by collinear triangulation vertices.
    let index = PointIndex::new(&pool.points);
    for (ring, _) in &mut rings {
        let original = ring.clone();
        ring.clear();
        for i in 0..original.len() {
            let (a, b) = (original[i], original[(i + 1) % original.len()]);
            if a == b {
                continue;
            }
            let splits = index.splits(a, b, epsilon);
            for id in std::iter::once(a).chain(splits.into_iter().map(|(_, id)| id)) {
                push_ring_vertex(ring, id);
            }
        }
        close_ring(ring);
    }
    rings.retain(|(r, _)| r.len() >= 3);
    Ok(Indexed {
        points: pool.points,
        polygons: rings,
    })
}

fn push_ring_vertex(ring: &mut Vec<usize>, id: usize) {
    // A point within tolerance of two edges can make the stitched
    // ring walk out and back along the same segment.
    if ring.len() >= 2 && ring[ring.len() - 2] == id {
        ring.pop();
    } else if ring.last() != Some(&id) {
        ring.push(id);
    }
}

fn close_ring(ring: &mut Vec<usize>) {
    // Remove the same retracing when it straddles the ring's start.
    let (mut start, mut end) = (0, ring.len());
    while end - start >= 2 {
        if ring[start] == ring[end - 1] {
            end -= 1;
        } else if end - start >= 3 && ring[start] == ring[end - 2] {
            end -= 2;
        } else if end - start >= 3 && ring[start + 1] == ring[end - 1] {
            start += 2;
        } else {
            break;
        }
    }
    ring.truncate(end);
    ring.drain(..start);
}

/// At document precision a narrow clipping fragment can cover two nearby
/// seams. Welding first may split just one side and leave an open triangle.
/// Stitch at clipping precision, then collapse each shared vertex identically
/// on all incident faces. Never fill a gap or relax the closure requirement.
fn stitch_before_welding(
    surfaces: &[Polygon],
    epsilon: f64,
    weld: f64,
) -> Result<Indexed, &'static str> {
    let fine = indexed(surfaces, [], epsilon)?;
    components(&fine, &edges(&fine))?;
    let mut pool = Pool { points: vec![], bins: BTreeMap::new(), epsilon: weld };
    let ids: Vec<_> = fine.points.into_iter().map(|p| pool.add(p)).collect();
    let mut polygons = Vec::with_capacity(fine.polygons.len());
    for (vertices, color) in fine.polygons {
        let mut ring = Vec::with_capacity(vertices.len());
        for index in vertices {
            let id = ids[index];
            push_ring_vertex(&mut ring, id);
        }
        close_ring(&mut ring);
        if ring.len() >= 3 {
            polygons.push((ring, color));
        }
    }
    Ok(Indexed { points: pool.points, polygons })
}

fn polygons(mesh: &Indexed, epsilon: f64) -> Result<Vec<Polygon>, &'static str> {
    mesh.polygons
        .iter()
        .map(|(r, c)| {
            Polygon::new(r.iter().map(|&id| mesh.points[id]).collect(), *c, epsilon)
                .ok_or(tr!("core.solids.the_solid_contains_a_collapsed_face"))
        })
        .collect()
}
type EdgeMap = BTreeMap<(usize, usize), Vec<(usize, bool)>>;
fn edges(mesh: &Indexed) -> EdgeMap {
    let mut edges: EdgeMap = BTreeMap::new();
    for (face, (ring, _)) in mesh.polygons.iter().enumerate() {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((face, a < b));
        }
    }
    edges
}
fn components(mesh: &Indexed, edges: &EdgeMap) -> Result<Vec<Vec<usize>>, &'static str> {
    if edges.values().any(|v| v.len() != 2) {
        return Err(
            tr!("core.solids.each_body_must_be_a_closed_solid_fill"),
        );
    }
    let mut adjacency = vec![vec![]; mesh.polygons.len()];
    for pair in edges.values() {
        adjacency[pair[0].0].push(pair[1].0);
        adjacency[pair[1].0].push(pair[0].0);
    }
    let mut visited = BTreeSet::new();
    let mut result = vec![];
    for seed in 0..mesh.polygons.len() {
        if visited.contains(&seed) {
            continue;
        }
        let (mut component, mut pending) = (vec![], vec![seed]);
        while let Some(id) = pending.pop() {
            if visited.insert(id) {
                component.push(id);
                pending.extend(&adjacency[id]);
            }
        }
        result.push(component);
    }
    Ok(result)
}
/// Connected material shells from an imported solid. Negative shells bound
/// enclosed voids, not loose pieces of wood.
pub(crate) fn material_shells(surfaces: &[Polygon], frame: Frame) -> Result<Vec<Vec<Polygon>>, &'static str> {
    let mesh = indexed(surfaces, [], frame.epsilon)?;
    let surfaces = polygons(&mesh, frame.epsilon)?;
    let mut shells = components(&mesh, &edges(&mesh))?.into_iter().map(|indices| {
        let shell: Vec<_> = indices.into_iter().map(|i| surfaces[i].clone()).collect();
        (csg::volume(&shell), shell)
    }).filter(|(volume, _)| *volume > 1e-15).collect::<Vec<_>>();
    shells.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(shells.into_iter().map(|(_, shell)| shell).collect())
}

pub(crate) fn inside(point: DVec3, surfaces: &[Polygon]) -> bool {
    let mut angle = 0.;
    for p in surfaces {
        for i in 1..p.vertices.len() - 1 {
            let (a, b, c) = (
                p.vertices[0] - point,
                p.vertices[i] - point,
                p.vertices[i + 1] - point,
            );
            let denominator = a.length() * b.length() * c.length()
                + a.dot(b) * c.length()
                + b.dot(c) * a.length()
                + c.dot(a) * b.length();
            angle += 2. * a.dot(b.cross(c)).atan2(denominator);
        }
    }
    angle.abs() > std::f64::consts::TAU
}
fn import_surfaces(model: &Model, frame: Frame) -> Result<Vec<Polygon>, &'static str> {
    import_surfaces_with_bores(model, frame, 0)
}

fn import_surfaces_with_bores(model: &Model, frame: Frame, bores: usize) -> Result<Vec<Polygon>, &'static str> {
    if model.faces.is_empty() {
        return Err(tr!("core.solids.the_body_needs_filled_faces_to_form_a"));
    }
    if model.faces.len() > 4096 + 33 * bores {
        return Err(tr!("core.solids.this_solid_has_too_many_faces_for_this"));
    }
    let boundary: BTreeSet<_> = model
        .faces
        .values()
        .flat_map(|f| std::iter::once(&f.vertices).chain(f.holes.iter()))
        .flat_map(|r| {
            (0..r.len()).map(|i| {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                (a.min(b), a.max(b))
            })
        })
        .collect();
    if model
        .edges
        .values()
        .any(|e| !boundary.contains(&(e.a.min(e.b), e.a.max(e.b))))
    {
        return Err(tr!("core.solids.remove_stray_edges_before_using_a_solid_tool"));
    }
    let surfaces: Vec<_> = model
        .faces
        .values()
        .flat_map(|f| {
            model.face_triangles(f).into_iter().filter_map(move |t| {
                let vertices = t.map(|p| frame.local(p));
                // Triangulating a clipped face can leave a sliver whose tip
                // falls on its opposite edge at the stitching tolerance.
                // Keep its boundary points for stitching, without importing
                // a triangle that would traverse the same edge twice.
                if faces::min_altitude(vertices[0], vertices[1], vertices[2]) <= frame.epsilon {
                    return None;
                }
                Polygon::new(
                    vertices.to_vec(),
                    model.face_colors.get(&f.id).copied(),
                    frame.epsilon,
                )
            })
        })
        .collect();
    if surfaces.is_empty() {
        return Err(tr!("core.solids.choose_geometry_with_filled_faces"));
    }
    Ok(surfaces)
}
pub(crate) fn import(model: &Model, frame: Frame) -> Result<Vec<Polygon>, &'static str> {
    // Object boundaries isolate their geometry. Combine child volumes rather
    // than welding overlapping or touching children into a non-manifold mesh.
    let roots = model.root_entities();
    let mut surfaces = vec![];
    let loose: BTreeSet<_> = roots
        .iter()
        .copied()
        .filter(|id| !model.objects.contains_key(id))
        .collect();
    if !loose.is_empty() {
        surfaces = match import_mesh(&model.copy_entities(&loose), frame) {
            Ok(surfaces) => surfaces,
            Err(_) => return import_mesh(model, frame),
        };
    }
    for id in roots.iter().filter(|id| model.objects.contains_key(id)) {
        let contents = model
            .object_contents(*id)
            .ok_or(tr!("core.solids.missing_object_contents"))?;
        let child = match import(&contents, frame) {
            Ok(child) => child,
            // Some models organize one shell's faces into separate objects.
            // Preserve support for a shell that closes only as a whole.
            Err(_) => return import_mesh(model, frame),
        };
        surfaces = csg::apply(surfaces, child, Boolean::Union, frame.epsilon)?;
    }
    if surfaces.is_empty() {
        return Err(tr!("core.solids.the_body_needs_filled_faces_to_form_a"));
    }
    Ok(surfaces)
}
fn import_mesh(model: &Model, frame: Frame) -> Result<Vec<Polygon>, &'static str> {
    // Credit only recognized bores, bounded by one full drill grid.
    // Preserve the existing limits on ordinary meshes and boolean output.
    let bores = if model.vertices.len() > 4096 || model.faces.len() > 4096 {
        model.drills().len().min(crate::drill_grid::MAX_COUNT.pow(2))
    } else {
        0
    };
    let surfaces = import_surfaces_with_bores(model, frame, bores)?;
    let mut mesh = indexed_with_bores(
        &surfaces,
        model.vertices.values().map(|v| frame.local(v.position)),
        frame.epsilon,
        bores,
    )?;
    let mut edge_map = edges(&mesh);
    if edge_map.values().any(|uses| uses.len() == 4) {
        // Two adjacent clipped faces may triangulate the same sub-tolerance
        // sliver in opposite directions. Cancel only exact reversed triangles
        // on a four-use edge. Still require a closed, consistently oriented
        // shell below. Do not weld unrelated vertices or fill open edges.
        let mut remove = BTreeSet::new();
        for uses in edge_map.values().filter(|uses| uses.len() == 4) {
            for &(i, forward) in uses {
                let [a, b, c] = mesh.polygons[i].0.as_slice() else { continue };
                if remove.contains(&i) || faces::min_altitude(
                    mesh.points[*a], mesh.points[*b], mesh.points[*c],
                ) * frame.scale > crate::document::EPS {
                    continue;
                }
                if let Some(&(j, _)) = uses.iter().find(|&&(j, direction)| {
                    let other = &mesh.polygons[j].0;
                    i < j && direction != forward && !remove.contains(&j)
                        && other.len() == 3 && other.contains(a)
                        && other.contains(b) && other.contains(c)
                }) {
                    remove.extend([i, j]);
                }
            }
        }
        if !remove.is_empty() {
            mesh.polygons = mesh.polygons.into_iter().enumerate()
                .filter_map(|(i, face)| (!remove.contains(&i)).then_some(face))
                .collect();
            edge_map = edges(&mesh);
        }
    }
    let groups = components(&mesh, &edge_map)?;
    let mut adjacency = vec![vec![]; mesh.polygons.len()];
    for pair in edge_map.values() {
        let ((a, da), (b, db)) = (pair[0], pair[1]);
        adjacency[a].push((b, da == db));
        adjacency[b].push((a, da == db));
    }
    let mut flips = vec![None; mesh.polygons.len()];
    for group in &groups {
        flips[group[0]] = Some(false);
        let mut pending = vec![group[0]];
        while let Some(a) = pending.pop() {
            for &(b, opposite) in &adjacency[a] {
                let flip = flips[a].unwrap() ^ opposite;
                match flips[b] {
                    Some(previous) if previous != flip => {
                        return Err(tr!("core.solids.the_solid_has_inconsistent_surface_topology"));
                    }
                    Some(_) => {}
                    None => {
                        flips[b] = Some(flip);
                        pending.push(b);
                    }
                }
            }
        }
    }
    for (i, (ring, _)) in mesh.polygons.iter_mut().enumerate() {
        if flips[i] == Some(true) {
            ring.reverse();
        }
    }
    let mut surfaces = polygons(&mesh, frame.epsilon)?;
    // Orient each shell first, then reverse nested shells to represent enclosed voids.
    for group in &groups {
        let volume = csg::volume(
            &group
                .iter()
                .map(|&i| surfaces[i].clone())
                .collect::<Vec<_>>(),
        );
        if volume.abs() < 1e-15 {
            return Err(tr!("core.solids.the_body_has_no_enclosed_volume"));
        }
        if volume < 0. {
            for &i in group {
                surfaces[i].flip();
            }
        }
    }
    let mut nested = vec![false; groups.len()];
    for (i, group) in groups.iter().enumerate() {
        let point = surfaces[group[0]].vertices[0];
        let mut depth = 0;
        for (j, other) in groups.iter().enumerate() {
            if i != j
                && inside(
                    point,
                    &other
                        .iter()
                        .map(|&i| surfaces[i].clone())
                        .collect::<Vec<_>>(),
                )
            {
                depth += 1;
            }
        }
        nested[i] = depth % 2 == 1;
    }
    for (group, nested) in groups.iter().zip(nested) {
        if nested {
            for &i in group {
                surfaces[i].flip();
            }
        }
    }
    Ok(surfaces)
}

/// Give a planar surface a temporary thickness for bounded BSP clipping. Only
/// its original plane is emitted, so this never adds thickness to the model.
fn planar_prism(mut surfaces: Vec<Polygon>, epsilon: f64) -> Result<Vec<Polygon>, &'static str> {
    let first = surfaces
        .first()
        .ok_or(tr!("core.solids.choose_geometry_with_filled_faces"))?;
    let (normal, w) = (first.normal, first.w);
    if surfaces.iter().any(|p| {
        p.vertices
            .iter()
            .any(|v| (normal.dot(*v) - w).abs() > epsilon)
    }) {
        return Err(tr!("core.solids.open_bodies_must_lie_in_the_same_plane"));
    }
    for p in &mut surfaces {
        if p.normal.dot(normal) < 0. {
            p.flip();
        }
    }
    let mesh = indexed(&surfaces, [], epsilon)?;
    let mut result = vec![];
    for p in surfaces {
        let mut bottom = p.clone();
        bottom.vertices.iter_mut().for_each(|v| *v -= normal);
        bottom.w -= 1.;
        bottom.flip();
        let mut top = p;
        top.vertices.iter_mut().for_each(|v| *v += normal);
        top.w += 1.;
        result.extend([bottom, top]);
    }
    for ((a, b), adjacent) in edges(&mesh) {
        if adjacent.len() == 1 {
            let (face, forward) = adjacent[0];
            let (a, b) = if forward { (a, b) } else { (b, a) };
            let (a, b) = (mesh.points[a], mesh.points[b]);
            if let Some(side) = Polygon::new(
                vec![a - normal, b - normal, b + normal, a + normal],
                mesh.polygons[face].1,
                epsilon,
            ) {
                result.push(side);
            }
        } else if adjacent.len() != 2 {
            return Err(tr!("core.solids.remove_overlapping_faces_inside_the_planar_body"));
        }
    }
    Ok(result)
}

struct Surface {
    vertices: Vec<usize>,
    holes: Vec<Vec<usize>>,
    color: Option<[u8; 3]>,
}
fn merged_surfaces(mesh: &Indexed, epsilon: f64) -> Result<Vec<Surface>, &'static str> {
    let mut planes: Vec<(DVec3, f64, Option<[u8; 3]>, Vec<usize>)> = vec![];
    for (id, (ring, color)) in mesh.polygons.iter().enumerate() {
        let p = Polygon::new(
            ring.iter().map(|&i| mesh.points[i]).collect(),
            *color,
            epsilon,
        )
        .ok_or(tr!("core.solids.the_result_contains_a_collapsed_face"))?;
        if let Some(group) = planes.iter_mut().find(|(n, w, c, _)| {
            *c == *color
                && n.dot(p.normal) > 1. - 1e-12
                && (w - p.w).abs() < epsilon * 2.
                && ring
                    .iter()
                    .all(|&i| (n.dot(mesh.points[i]) - *w).abs() < epsilon * 2.)
        }) {
            group.3.push(id);
        } else {
            planes.push((p.normal, p.w, *color, vec![id]));
        }
    }
    let mut result = vec![];
    for (normal, _, color, ids) in planes {
        let mut map: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for &id in &ids {
            let ring = &mesh.polygons[id].0;
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                map.entry((a.min(b), a.max(b))).or_default().push(id);
            }
        }
        let mut adjacency: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for shared in map.values() {
            if shared.len() == 2 {
                adjacency.entry(shared[0]).or_default().push(shared[1]);
                adjacency.entry(shared[1]).or_default().push(shared[0]);
            }
        }
        let mut visited = BTreeSet::new();
        for seed in ids {
            if visited.contains(&seed) {
                continue;
            }
            let (mut group, mut queue) = (BTreeSet::new(), vec![seed]);
            while let Some(id) = queue.pop() {
                if visited.insert(id) {
                    group.insert(id);
                    queue.extend(adjacency.get(&id).into_iter().flatten());
                }
            }
            let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for &id in &group {
                let ring = &mesh.polygons[id].0;
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    if map[&(a.min(b), a.max(b))]
                        .iter()
                        .filter(|id| group.contains(id))
                        .count()
                        == 1
                    {
                        next.entry(a).or_default().push(b);
                    }
                }
            }
            if next.values().any(|v| v.len() != 1) {
                result.extend(group.iter().map(|&id| Surface {
                    vertices: mesh.polygons[id].0.clone(),
                    holes: vec![],
                    color,
                }));
                continue;
            }
            let mut loops = vec![];
            while let Some((&start, _)) = next.first_key_value() {
                let (mut ring, mut current) = (vec![], start);
                loop {
                    ring.push(current);
                    let Some(neighbor) = next.remove(&current).and_then(|v| v.first().copied())
                    else {
                        return Err(tr!("core.solids.cannot_join_the_clipped_face_boundaries"));
                    };
                    current = neighbor;
                    if current == start {
                        break;
                    }
                    if ring.len() > mesh.points.len() {
                        return Err(tr!("core.solids.the_clipped_boundary_crosses_itself"));
                    }
                }
                if ring.len() >= 3 {
                    loops.push(ring);
                }
            }
            let signed_area = |r: &Vec<usize>| {
                (0..r.len())
                    .map(|i| mesh.points[r[i]].cross(mesh.points[r[(i + 1) % r.len()]]))
                    .sum::<DVec3>()
                    .dot(normal)
                    * 0.5
            };
            let (outers, holes): (Vec<_>, Vec<_>) =
                loops.into_iter().partition(|r| signed_area(r) > 0.);
            let u = normal
                .cross(if normal.z.abs() < 0.9 {
                    DVec3::Z
                } else {
                    DVec3::X
                })
                .normalize();
            let v = normal.cross(u);
            let project = |id: usize| DVec2::new(mesh.points[id].dot(u), mesh.points[id].dot(v));
            for outer in &outers {
                let polygon: Vec<_> = outer.iter().map(|&i| project(i)).collect();
                let holes = holes
                    .iter()
                    .filter(|hole| faces::in_polygon(project(hole[0]), &polygon, false))
                    .cloned()
                    .collect();
                result.push(Surface {
                    vertices: outer.clone(),
                    holes,
                    color,
                });
            }
            if outers.is_empty() {
                return Err(tr!("core.solids.cannot_orient_the_clipped_face_boundaries"));
            }
        }
    }
    Ok(result)
}
pub(crate) fn output(
    model: &mut Model,
    surfaces: Vec<Polygon>,
    frame: Frame,
    name: &str,
    outer_only: bool,
    closed: bool,
) -> Result<Option<u64>, &'static str> {
    if surfaces.is_empty() || (closed && csg::volume(&surfaces).abs() < 1e-15) {
        return Ok(None);
    }
    // Clipping works at a finer tolerance than the document on smaller stock.
    // Weld its output at model precision so split vertices cannot create
    // edges that the document considers too short.
    let weld = frame.epsilon.max(crate::document::EPS / frame.scale);
    let mut mesh = indexed(&surfaces, [], weld)?;
    let groups = if closed {
        let groups = components(&mesh, &edges(&mesh)).or_else(|error| {
            if weld <= frame.epsilon {
                return Err(error);
            }
            mesh = stitch_before_welding(&surfaces, frame.epsilon, weld)?;
            components(&mesh, &edges(&mesh))
        });
        groups.map_err(|_| tr!("core.solids.the_result_cannot_form_a_closed_solid_at"))?
    } else {
        vec![]
    };
    if outer_only {
        let polys = polygons(&mesh, frame.epsilon)?;
        let shells: Vec<Vec<Polygon>> = groups
            .iter()
            .map(|group| group.iter().map(|&i| polys[i].clone()).collect())
            .collect();
        let retained: BTreeSet<_> = groups
            .iter()
            .enumerate()
            .filter(|(i, group)| {
                csg::volume(&shells[*i]) > 0.
                    && !shells
                        .iter()
                        .enumerate()
                        .any(|(j, other)| j != *i && inside(polys[group[0]].vertices[0], other))
            })
            .map(|(_, group)| group)
            .flatten()
            .copied()
            .collect();
        mesh.polygons = mesh
            .polygons
            .into_iter()
            .enumerate()
            .filter(|(i, _)| retained.contains(i))
            .map(|(_, p)| p)
            .collect();
    }
    let surfaces = merged_surfaces(&mesh, frame.epsilon)?;
    let (mut vertices, mut entities) = (BTreeMap::new(), BTreeSet::new());
    // Every vertex below is new, so an edge can only repeat one added here.
    let mut edges = BTreeMap::new();
    for surface in surfaces {
        let mut rings = vec![];
        for ring in std::iter::once(surface.vertices).chain(surface.holes) {
            let mut ids = vec![];
            for index in ring {
                let id = *vertices.entry(index).or_insert_with(|| {
                    let id = model.id();
                    model.vertices.insert(
                        id,
                        Vertex {
                            id,
                            position: frame.world(mesh.points[index]),
                        },
                    );
                    id
                });
                ids.push(id);
            }
            for i in 0..ids.len() {
                let (a, b) = (ids[i], ids[(i + 1) % ids.len()]);
                let edge = *edges.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let id = model.id();
                    model.edges.insert(id, Edge { id, a, b });
                    id
                });
                entities.insert(edge);
            }
            rings.push(ids);
        }
        let id = model.id();
        let face = Face {
            id,
            vertices: rings.remove(0),
            holes: rings,
        };
        // Match document validation. EPS is in metres and face area in m².
        if model.face_area(&face) <= crate::document::EPS * crate::document::EPS {
            return Err(tr!("core.solids.the_result_contains_details_smaller_than_the_model"));
        }
        model.faces.insert(id, face);
        entities.insert(id);
        if let Some(color) = surface.color {
            model.face_colors.insert(id, color);
        }
    }
    let id = model.id();
    model.objects.insert(
        id,
        Object {
            id,
            surface_treatment: Default::default(),
            surface_treatment_customized: false,
            stock_material: None,
            stock_material_id: None,
            cut_allowance_tenths_mm: 0,
            outliner_order: None,
            name: name.into(),
            kind: ObjectKind::Group,
            transform: Some(Default::default()),
            grain_axis: None,
            joinery_axes: None,
            reference_faces: Default::default(),
            definition_entities: BTreeMap::new(),
            entities,
        },
    );
    Ok(Some(id))
}

impl Model {
    pub fn validate_solid_operand(
        &self,
        entity: u64,
        operation: SolidOperation,
    ) -> Result<(), &'static str> {
        let ids = self.solid_entities(entity)?;
        let copy = self.copy_entities(&ids);
        let frame = Frame::new(&[&copy])?;
        if operation == SolidOperation::Intersect {
            import_surfaces(&copy, frame).map(|_| ())
        } else {
            import(&copy, frame).map(|_| ())
        }
    }
    /// Resolve an object, or all connected loose geometry, as one operand.
    pub fn solid_entities(&self, entity: u64) -> Result<BTreeSet<u64>, &'static str> {
        let entity = self
            .entity_in_context(entity)
            .ok_or(tr!("core.solids.choose_a_body_in_the_current_editing_context"))?;
        if self.objects.contains_key(&entity) {
            return Ok(BTreeSet::from([entity]));
        }
        let mut vertices = BTreeSet::new();
        if let Some(edge) = self.edges.get(&entity) {
            vertices.extend([edge.a, edge.b]);
        }
        if let Some(face) = self.faces.get(&entity) {
            vertices.extend(
                face.vertices
                    .iter()
                    .chain(face.holes.iter().flatten())
                    .copied(),
            );
        }
        if vertices.is_empty() {
            return Err(tr!("core.solids.choose_a_closed_solid_group_component_or_connected"));
        }
        let mut adjacency: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for e in self
            .edges
            .values()
            .filter(|e| self.parent(e.id) == self.edit_context)
        {
            adjacency.entry(e.a).or_default().push(e.b);
            adjacency.entry(e.b).or_default().push(e.a);
        }
        // A face joins its outer boundary to every hole boundary even though
        // no modeled edge crosses the surface between those rings.
        for face in self
            .faces
            .values()
            .filter(|face| self.parent(face.id) == self.edit_context)
        {
            if let Some(&outer) = face.vertices.first() {
                for &inner in face.holes.iter().filter_map(|ring| ring.first()) {
                    adjacency.entry(outer).or_default().push(inner);
                    adjacency.entry(inner).or_default().push(outer);
                }
            }
        }
        let mut pending: VecDeque<_> = vertices.iter().copied().collect();
        while let Some(vertex) = pending.pop_front() {
            for &other in adjacency.get(&vertex).into_iter().flatten() {
                if vertices.insert(other) {
                    pending.push_back(other);
                }
            }
        }
        let mut ids: BTreeSet<_> = self
            .edges
            .values()
            .filter(|e| self.parent(e.id) == self.edit_context && vertices.contains(&e.a))
            .map(|e| e.id)
            .collect();
        ids.extend(
            self.faces
                .values()
                .filter(|f| {
                    self.parent(f.id) == self.edit_context
                        && f.vertices.iter().any(|id| vertices.contains(id))
                })
                .map(|f| f.id),
        );
        Ok(ids)
    }
    /// Debug aid (BENCHUP_DEBUG_CSG): prints why re-importing a boolean result failed and
    /// which edges of its welded mesh do not have exactly two faces.
    fn debug_unmatched_edges(&self, entity: u64, error: &str) {
        eprintln!("[csg] re-import of result {entity} failed: {error}");
        let Ok(ids) = self.solid_entities(entity) else { return };
        let copy = self.copy_entities(&ids);
        let Ok(frame) = Frame::new(&[&copy]) else { return };
        let Ok(surfaces) = import_surfaces(&copy, frame) else { return };
        let Ok(mesh) = indexed(&surfaces, copy.vertices.values().map(|v| frame.local(v.position)), frame.epsilon) else { return };
        let edge_map = edges(&mesh);
        let world = |i: usize| frame.world(mesh.points[i]) * 1000.0; // model units are metres; print mm
        let bad: Vec<_> = edge_map.iter().filter(|(_, f)| f.len() != 2).collect();
        eprintln!(
            "[csg] {} faces, {} welded vertices, {} edges, {} without exactly two faces (epsilon {:e}, scale {:.1} m)",
            mesh.polygons.len(), mesh.points.len(), edge_map.len(), bad.len(), frame.epsilon, frame.scale
        );
        let describe = |face: usize| {
            let ring = &mesh.polygons[face].0;
            let pts: Vec<_> = ring.iter().map(|&i| mesh.points[i]).collect();
            let mut n = DVec3::ZERO;
            for i in 0..pts.len() {
                n += pts[i].cross(pts[(i + 1) % pts.len()]);
            }
            let area = n.length() * 0.5 * frame.scale * frame.scale * 1e6; // mm2
            let n = n.normalize_or_zero();
            let coords: Vec<_> = ring.iter().map(|&i| format!("v{i}")).collect();
            format!(
                "face {face}: {} verts [{}], area {area:.3} mm2, normal ({:.3},{:.3},{:.3}), d {:.6}",
                ring.len(), coords.join(","), n.x, n.y, n.z, n.dot(pts[0]) * frame.scale * 1000.0
            )
        };
        for ((a, b), faces) in bad.iter().take(40) {
            for (face, forward) in faces.iter() {
                eprintln!("[csg]    {} dir {}", describe(*face), if *forward { "a->b" } else { "b->a" });
            }
            let (pa, pb) = (world(*a), world(*b));
            let len = (pa - pb).length();
            eprintln!(
                "[csg]  edge v{a}-v{b} used by {} face(s), length {len:.4} mm: ({:.3},{:.3},{:.3}) -> ({:.3},{:.3},{:.3})",
                faces.len(), pa.x, pa.y, pa.z, pb.x, pb.y, pb.z
            );
        }
    }
    pub fn solid_volume(&self, entity: u64) -> Result<f64, &'static str> {
        let ids = self.solid_entities(entity)?;
        let copy = self.copy_entities(&ids);
        let frame = Frame::new(&[&copy])?;
        Ok(csg::volume(&import(&copy, frame)?).abs() * frame.scale.powi(3))
    }
    /// Combines two solids. Connections of a replaced board move to the body
    /// that takes its place (the trimmed board, the union, or its split piece);
    /// connections of boards without a single replacement are removed.
    pub fn boolean_solids(
        &mut self,
        first: u64,
        second: u64,
        operation: SolidOperation,
    ) -> Result<BTreeSet<u64>, &'static str> {
        let (connections, boards) = (self.connections.clone(), self.connected_boards());
        if self.edit_context.is_some() {
            return self.edit_in_context_before_sync(
                |model| model.boolean_solids_in_scope(first, second, operation),
                |model, (_, replacements)| {
                    // Scoped copies do not replace the document's connections.
                    // Restore them before peers copy the edited definition.
                    model.drop_connections_of_removed_boards(&boards);
                    model.transfer_connections(&connections, replacements);
                },
            ).map(|(result, _)| result);
        }
        let (result, replacements) = self.boolean_solids_in_scope(first, second, operation)?;
        if !connections.is_empty() {
            self.drop_connections_of_removed_boards(&boards);
            self.transfer_connections(&connections, &replacements);
        }
        Ok(result)
    }
    /// Restores `before` connections that this edit removed onto the boards in
    /// `replacements` (old board -> new board).
    fn transfer_connections(
        &mut self,
        before: &BTreeMap<u64, crate::connections::Connection>,
        replacements: &BTreeMap<u64, u64>,
    ) {
        for (&id, connection) in before {
            if self.connections.contains_key(&id)
                || !connection.members.iter().any(|m| replacements.contains_key(m))
            {
                continue;
            }
            let members = connection.members.map(|m| replacements.get(&m).copied().unwrap_or(m));
            if members[0] == members[1]
                || !members.iter().all(|m| self.objects.contains_key(m))
                || (matches!(connection.operation, crate::connections::ConnectionOperation::Joinery(_))
                    && self.has_joinery_between(members))
            {
                continue;
            }
            let mut connection = connection.clone();
            // The entry face belongs to the first board; a replaced board has
            // new faces. An untouched first board keeps it, even when it is a
            // face of the joint-cut geometry that the source model lacks.
            if members[0] != connection.members[0] {
                connection.entry_face = None;
            }
            connection.members = members;
            self.connections.insert(id, connection);
        }
    }
    /// The clipping that builds a boolean result leaves vertices on straight
    /// edges (where the other solid's faces cut across). Drop them so adjacent
    /// faces share one edge. The geometry does not change, so a failure here
    /// leaves the result as it was.
    fn clean_new_solids(&mut self, solids: &BTreeSet<u64>) {
        let _ = self.clean_collinear_vertices(solids);
    }
    fn boolean_solids_in_scope(
        &mut self,
        first: u64,
        second: u64,
        operation: SolidOperation,
    ) -> Result<(BTreeSet<u64>, BTreeMap<u64, u64>), &'static str> {
        let (a_ids, b_ids) = (self.solid_entities(first)?, self.solid_entities(second)?);
        if !a_ids.is_disjoint(&b_ids) {
            return Err(tr!("core.solids.choose_two_different_solids"));
        }
        if self.selection_locked(&a_ids) || self.selection_locked(&b_ids) {
            return Err(tr!("core.solids.unlock_both_solids_before_editing_them"));
        }
        if a_ids.iter().chain(&b_ids).any(|id| self.is_hidden(*id)) {
            return Err(tr!("core.solids.show_both_solids_before_editing_them"));
        }
        let (a, b) = (self.copy_entities(&a_ids), self.copy_entities(&b_ids));
        let frame = Frame::new(&[&a, &b])?;
        let (a_solid, b_solid) = (import(&a, frame), import(&b, frame));
        let closed = a_solid.is_ok() && b_solid.is_ok();
        if operation == SolidOperation::Intersect && !closed {
            let overlap = match (a_solid, b_solid) {
                (Ok(solid), Err(_)) => {
                    csg::intersect_surface(import_surfaces(&b, frame)?, solid, frame.epsilon)?
                }
                (Err(_), Ok(solid)) => {
                    csg::intersect_surface(import_surfaces(&a, frame)?, solid, frame.epsilon)?
                }
                (Err(_), Err(_)) => {
                    let surfaces = import_surfaces(&a, frame)?;
                    let other = import_surfaces(&b, frame)?;
                    let plane = surfaces.first().unwrap();
                    if other.iter().any(|p| {
                        p.vertices
                            .iter()
                            .any(|v| (plane.normal.dot(*v) - plane.w).abs() > frame.epsilon)
                    }) {
                        return Err(
                            tr!("core.solids.open_bodies_must_lie_in_the_same_plane"),
                        );
                    }
                    let prism = planar_prism(other, frame.epsilon)?;
                    csg::intersect_surface(surfaces, prism, frame.epsilon)?
                }
                _ => unreachable!(),
            };
            if overlap.is_empty() {
                return Err(tr!("core.solids.the_bodies_have_no_shared_surface"));
            }
            let mut next = self.clone();
            let removed = a_ids.union(&b_ids).copied().collect();
            next.erase(&removed);
            let result = output(&mut next, overlap, frame, tr!("core.solids.intersection"), false, false)?
                .into_iter()
                .collect();
            if !self.wood_glue.is_empty() {
                next.transfer_glue_from(self, &self.expand_entities(&removed), next.expand_entities(&result));
            }
            next.clean_new_solids(&result);
            next.validate()
                .map_err(|_| tr!("core.solids.the_result_cannot_be_represented_as_valid_planar"))?;
            *self = next;
            return Ok((result, BTreeMap::new()));
        }
        let (a, b) = (a_solid?, b_solid?);
        let mut pieces = vec![];
        match operation {
            SolidOperation::OuterShell | SolidOperation::Union => pieces.push((
                csg::apply(a, b, Boolean::Union, frame.epsilon)?,
                operation.label(),
                [true, true],
            )),
            SolidOperation::Intersect => {
                let overlap = csg::apply(a, b, Boolean::Intersect, frame.epsilon)?;
                if overlap.is_empty() || csg::volume(&overlap).abs() < 1e-15 {
                    return Err(tr!("core.solids.the_solids_have_no_shared_volume"));
                }
                pieces.push((overlap, tr!("core.solids.intersection"), [false, false]));
            }
            SolidOperation::Trim | SolidOperation::Split => {
                let overlap = csg::apply(a.clone(), b.clone(), Boolean::Intersect, frame.epsilon)?;
                if overlap.is_empty() || csg::volume(&overlap).abs() < 1e-15 {
                    return Err(tr!("core.solids.choose_overlapping_solids_for_this_operation"));
                }
                let remainder_b =
                    csg::apply(b.clone(), a.clone(), Boolean::Difference, frame.epsilon)?;
                if operation == SolidOperation::Split {
                    pieces.push((
                        csg::apply(a, b, Boolean::Difference, frame.epsilon)?,
                        tr!("core.solids.split_a"),
                        [true, false],
                    ));
                    pieces.push((overlap, tr!("core.solids.split_overlap"), [false, false]));
                }
                pieces.push((
                    remainder_b,
                    if operation == SolidOperation::Trim {
                        tr!("core.solids.trimmed")
                    } else {
                        tr!("core.solids.split_b")
                    },
                    [false, true],
                ));
            }
        }
        let boards = |ids: &BTreeSet<u64>| -> Vec<u64> {
            ids.iter().copied().filter(|id| self.objects.contains_key(id)).collect()
        };
        let sources = [boards(&a_ids), boards(&b_ids)];
        let mut next = self.clone();
        let mut removed = b_ids;
        if operation != SolidOperation::Trim {
            removed.extend(a_ids);
        }
        next.erase(&removed);
        let mut result = BTreeSet::new();
        let mut replacements = BTreeMap::new();
        for (polygons, name, inherits) in pieces {
            if let Some(id) = output(
                &mut next,
                polygons,
                frame,
                name,
                operation == SolidOperation::OuterShell,
                true,
            )? {
                result.insert(id);
                for (source, _) in sources.iter().zip(inherits).filter(|(_, inherits)| *inherits) {
                    replacements.extend(source.iter().map(|board| (*board, id)));
                }
            }
        }
        if !self.wood_glue.is_empty() {
            next.transfer_glue_from(self, &self.expand_entities(&removed), next.expand_entities(&result));
        }
        next.clean_new_solids(&result);
        next.validate()
            .map_err(|_| tr!("core.solids.the_result_cannot_be_represented_as_valid_planar"))?;
        for &id in &result {
            next.solid_volume(id).map_err(|e| {
                if std::env::var_os("BENCHUP_DEBUG_CSG").is_some() {
                    next.debug_unmatched_edges(id, e);
                }
                tr!("core.solids.the_result_cannot_form_a_valid_closed_solid")
            })?;
        }
        *self = next;
        Ok((result, replacements))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compare every point with the edge, as a plain search would.
    fn every_split(points: &[DVec3], a: usize, b: usize, epsilon: f64) -> Vec<(f64, usize)> {
        let delta = points[b] - points[a];
        let mut splits: Vec<_> = points.iter().enumerate().filter_map(|(id, p)| {
            let t = (*p - points[a]).dot(delta) / delta.length_squared();
            (id != a && id != b && t > 0. && t < 1.
                && (points[a] + delta * t).distance(*p) <= epsilon).then_some((t, id))
        }).collect();
        splits.sort_by(|a, b| a.0.total_cmp(&b.0));
        splits
    }

    #[test]
    fn edges_find_the_same_split_points_as_a_search_of_every_point() {
        let epsilon = 1e-6;
        // Aligned rows as on a drilled board, points just inside and just
        // outside the tolerance, and two points at the same place on an edge.
        let mut points = vec![];
        for x in 0..5 {
            for y in 0..5 {
                for z in 0..3 {
                    let p = DVec3::new(x as f64 * 0.1, y as f64 * 0.07, z as f64 * 0.018);
                    points.push(p);
                    if (x + y + z) % 3 == 0 {
                        points.push(p + DVec3::new(0.05, 0., 0.9 * epsilon));
                        points.push(p + DVec3::new(0.05, 0., -0.9 * epsilon));
                        points.push(p + DVec3::new(0.05, 1.1 * epsilon, 0.));
                    }
                }
            }
        }
        let turned: Vec<_> = points.iter()
            .map(|p| glam::DQuat::from_euler(glam::EulerRot::XYZ, 0.4, 0.3, 0.7) * *p).collect();
        for points in [points, turned] {
            let index = PointIndex::new(&points);
            let mut found = 0;
            for a in 0..points.len() {
                for b in 0..points.len() {
                    if a == b { continue; }
                    let splits = index.splits(a, b, epsilon);
                    assert_eq!(splits, every_split(&points, a, b, epsilon), "edge {a} to {b}");
                    found += splits.len();
                }
            }
            assert!(found > 1000, "the edges must contain points to split at");
        }
    }
}

/// Oriented boundary of a closed body, in world metres. Finish colours do not
/// split machining surfaces. The winding of the outer loop faces outwards.
pub struct SolidSurface {
    pub outer: Vec<DVec3>,
    pub holes: Vec<Vec<DVec3>>,
}

impl Model {
    pub fn solid_surfaces(&self) -> Result<Vec<SolidSurface>, &'static str> {
        let frame = Frame::new(&[self])?;
        let mut polygons = import_mesh(self, frame)?;
        for polygon in &mut polygons {
            polygon.color = None;
        }
        let mesh = indexed(&polygons, [], frame.epsilon)?;
        let world = |ring: Vec<usize>| {
            ring.into_iter().map(|i| frame.world(mesh.points[i])).collect()
        };
        Ok(merged_surfaces(&mesh, frame.epsilon)?
            .into_iter()
            .map(|surface| SolidSurface {
                outer: world(surface.vertices),
                holes: surface.holes.into_iter().map(world).collect(),
            })
            .collect())
    }
}
