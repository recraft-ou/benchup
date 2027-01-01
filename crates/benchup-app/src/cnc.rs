//! One-sided 2.5D jobs. All lengths below the model boundary are millimetres.
use super::{entity_vertices, measure, project, projected_bounds};
use benchup_core::{DVec2, DVec3, Model, drill::Drill, solids::SolidSurface, tr};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[path = "cnc_export.rs"]
mod export;
pub(crate) use export::{Output, Format};
#[path = "cnc_layout.rs"]
pub(crate) mod layout;
#[cfg(test)]
#[path = "cnc_tests.rs"]
mod tests;

const EPS: f64 = 0.001;
type Ids = BTreeSet<u64>;

#[derive(Serialize)]
pub(crate) struct Job {
    version: u32,
    units: &'static str,
    pub project: String,
    selection: Option<Ids>,
    pub parts: Vec<Part>,
    pub errors: Vec<(u64, String)>,
    joints: BTreeMap<u64, Relation>,
}

#[derive(Serialize)]
struct Relation {
    members: [u64; 2],
    kind: String,
}

#[derive(Serialize, Default)]
pub(crate) struct Part {
    pub id: String,
    pub name: String,
    pub object: Option<u64>,
    path: Vec<u64>,
    source_faces: Ids,
    source_planes: BTreeMap<u64, [f64; 2]>,
    pub evaluated_faces: Ids,
    pub face_a: Vec<Vec<DVec2>>,
    pub face_b: Vec<Vec<DVec2>>,
    pub side_openings: Vec<Vec<DVec3>>,
    pub angled_faces: Vec<Vec<DVec3>>,
    connections: Ids,
    routes: Ids,
    pub material: Option<String>,
    material_id: Option<benchup_core::MaterialId>,
    pub stock_lwt: Option<[f64; 3]>,
    pub allowance: f64,
    pub size: DVec3,
    pub origin: DVec3,
    pub axes: [DVec3; 3],
    pub grain_local: Option<DVec3>,
    pub warnings: Vec<String>,
    pub operations: Vec<Operation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) enum Role {
    Outer,
    Inner,
    Pocket,
    Groove,
    DrillThrough,
    DrillBlind,
}
impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Self::Outer => tr!("cnc.outer"),
            Self::Inner => tr!("cnc.inner"),
            Self::Pocket => tr!("cnc.pocket"),
            Self::Groove => tr!("cnc.groove"),
            Self::DrillThrough => tr!("cnc.through"),
            Self::DrillBlind => tr!("cnc.blind"),
        }
    }
}
#[derive(Clone, Serialize)]
pub(crate) struct Operation {
    pub role: Role,
    pub depth: f64,
    pub ring: Vec<DVec2>,
    pub circle: Option<(DVec2, f64)>, // centre and diameter
    pub drill: Option<u64>,
    pub confirmed: bool,
    #[serde(skip)]
    pub candidate: Option<String>,
}

impl Operation {
    pub fn key(&self, part: &Part) -> Option<String> {
        let (c, d) = self.circle?;
        self.drill.is_none().then(|| {
            format!(
                "{}:{:?}:{:.6}:{:.6}:{:.6}:{:.6}:{:?}",
                part.id,
                self.role,
                c.x,
                c.y,
                d,
                self.depth,
                (part.axes, part.size, self.ring.len(), &part.source_faces)
            )
        })
    }
}

fn components(m: &Model, mut ids: Ids) -> Vec<Ids> {
    let mut adjacent: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for &id in &ids {
        for v in entity_vertices(m, id) {
            adjacent.entry(v).or_default().push(id);
        }
    }
    let mut result = vec![];
    while let Some(first) = ids.pop_first() {
        let mut body = Ids::new();
        let mut queue = vec![first];
        while let Some(id) = queue.pop() {
            body.insert(id);
            for v in entity_vertices(m, id) {
                if let Some(others) = adjacent.remove(&v) {
                    queue.extend(others.into_iter().filter(|other| ids.remove(other)));
                }
            }
        }
        result.push(body);
    }
    result
}

impl Job {
    #[cfg(test)]
    pub fn collect(
        source: &Model,
        project: String,
        selection: Option<Ids>,
        confirmations: &BTreeSet<String>,
    ) -> Self {
        Self::collect_scene(source, project, selection, confirmations).0
    }

    // Let the preview use the same evaluated faces and body indices as the job.
    pub fn collect_scene(
        source: &Model,
        project: String,
        selection: Option<Ids>,
        confirmations: &BTreeSet<String>,
    ) -> (Self, Model) {
        // Contacts and profiles depend on neighbours outside the requested scope.
        let evaluated = source.evaluate_joinery();
        let m = &evaluated.model;
        // Match native bores only within their own occurrence. Identical
        // coordinates on overlapping copies must never confirm another hole.
        let mut by_owner: BTreeMap<Option<u64>, BTreeMap<u64, Drill>> = BTreeMap::new();
        for model in [source, m] {
            for (id, drill) in model.drills() {
                by_owner
                    .entry(model.parent(drill.entry))
                    .or_default()
                    .insert(id, drill);
            }
        }
        let requested = selection.as_ref().map(|s| source.expand_entities(s));
        let mut scopes: BTreeMap<Option<u64>, Ids> = BTreeMap::new();
        let parents: BTreeMap<_, _> = m
            .objects
            .values()
            .flat_map(|o| o.entities.iter().map(move |id| (*id, o.id)))
            .collect();
        for &id in m.faces.keys().chain(m.edges.keys()) {
            scopes
                .entry(parents.get(&id).copied())
                .or_default()
                .insert(id);
        }
        for o in source.objects.values() {
            if !o.entities.iter().any(|id| source.objects.contains_key(id)) {
                scopes.entry(Some(o.id)).or_default();
            }
        }
        let mut parts = vec![];
        let mut unmatched = selection.clone().unwrap_or_default();
        for (object, ids) in scopes {
            let drills = by_owner.remove(&object).unwrap_or_default();
            let path: Vec<_> = std::iter::successors(object, |id| source.parent(*id)).collect();
            let owners: Vec<_> = path
                .iter()
                .filter_map(|id| source.objects.get(id))
                .collect();
            let stock = owners.iter().find_map(|o| {
                source
                    .object_stock_material(o)
                    .map(|s| (o.stock_material_id, s))
            });
            let original: Ids = match owners.first() {
                Some(o) => o
                    .entities
                    .iter()
                    .copied()
                    .filter(|id| source.faces.contains_key(id))
                    .collect(),
                None => ids
                    .iter()
                    .copied()
                    .filter(|id| source.faces.contains_key(id))
                    .collect(),
            };
            let mut bodies = components(m, ids);
            if bodies.is_empty() {
                bodies.push(Ids::new());
            }
            let single = bodies.len() == 1;
            for (index, body) in bodies.into_iter().enumerate() {
                let source_faces = if single {
                    original.clone()
                } else {
                    original.intersection(&body).copied().collect()
                };
                if let Some(scope) = &requested
                    && source_faces.is_disjoint(scope)
                    && !(single
                        && owners.first().is_some_and(|o| {
                            o.entities
                                .iter()
                                .any(|id| scope.contains(id) && source.edges.contains_key(id))
                        }))
                    && body.is_disjoint(scope)
                    && object.is_none_or(|id| !scope.contains(&id))
                {
                    continue;
                }
                unmatched.retain(|id| {
                    !path.contains(id)
                        && !source_faces.contains(id)
                        && !body.contains(id)
                        && !(single
                            && owners.first().is_some_and(|o| {
                                o.entities.contains(id) && source.edges.contains_key(id)
                            }))
                });
                let mut part = Part {
                    id: format!("P{}-{}", object.unwrap_or(0), index + 1),
                    object,
                    path: path.clone(),
                    name: owners
                        .iter()
                        .rev()
                        .map(|o| o.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" / "),
                    source_faces,
                    evaluated_faces: body
                        .iter()
                        .filter(|id| m.faces.contains_key(id))
                        .copied()
                        .collect(),
                    connections: source
                        .connections
                        .iter()
                        .filter(|(_, c)| c.members.iter().any(|id| path.contains(id)))
                        .map(|(&id, _)| id)
                        .collect(),
                    routes: source
                        .routes
                        .keys()
                        .filter(|id| {
                            source.route_board(**id).is_some_and(|b| path.contains(&b))
                                || body.contains(id)
                        })
                        .copied()
                        .collect(),
                    material: stock.map(|(_, s)| s.name.clone()),
                    material_id: stock.and_then(|(id, _)| id),
                    stock_lwt: stock.map(|(_, s)| {
                        let [t, w, l] = s.dimensions.map(|d| d as f64 / 10.);
                        [l, w, t]
                    }),
                    allowance: owners.first().map_or(0., |o| o.cut_allowance_mm()),
                    ..Default::default()
                };
                if stock.is_none() {
                    part.warn(tr!("cnc.material"));
                }
                if object.is_some_and(|id| source.is_hidden(id))
                    || part.evaluated_faces.iter().any(|id| m.is_hidden(*id))
                {
                    part.warn(tr!("cnc.hidden"));
                }
                if evaluated
                    .errors
                    .iter()
                    .any(|(id, _)| part.connections.contains(id) || part.routes.contains(id))
                {
                    part.warn(tr!("cnc.error"));
                }
                let grain = owners.iter().find_map(|o| o.world_grain_axis());
                let basis = owners
                    .first()
                    .and_then(|o| o.transform)
                    .unwrap_or_default()
                    .linear();
                part.analyze(m, &body, grain, basis, &drills);
                part.identify_source_planes(source);
                for i in 0..part.operations.len() {
                    if let Some(key) = part.operations[i].key(&part) {
                        let op = &mut part.operations[i];
                        op.confirmed = confirmations.contains(&key);
                        if confirmations.contains(&format!("polygon/{key}")) {
                            op.role = if op.role == Role::DrillThrough {
                                Role::Inner
                            } else {
                                Role::Pocket
                            };
                            op.circle = None;
                            op.confirmed = true;
                        }
                        op.candidate = Some(key);
                    }
                }
                parts.push(part);
            }
        }
        let mut errors = evaluated.errors;
        errors.extend(
            unmatched
                .into_iter()
                .map(|id| (id, tr!("cnc.ambiguous").to_string())),
        );
        let related: Ids = parts
            .iter()
            .flat_map(|p| p.connections.iter().copied())
            .collect();
        let joints = related
            .into_iter()
            .map(|id| {
                use benchup_core::connections::ConnectionOperation;
                let c = &source.connections[&id];
                let kind = match &c.operation {
                    ConnectionOperation::Joinery(j) => format!("{:?}", j.kind),
                    ConnectionOperation::Fasteners(f) => format!("{:?}", f.kind),
                };
                (
                    id,
                    Relation {
                        members: c.members,
                        kind,
                    },
                )
            })
            .collect();
        (Self {
            joints,
            version: 1,
            units: "mm",
            project,
            selection,
            parts,
            errors,
        }, evaluated.model)
    }
}

fn normal(surface: &SolidSurface) -> DVec3 {
    let a = surface.outer[0];
    surface.outer[1..]
        .windows(2)
        .map(|p| (p[0] - a).cross(p[1] - a))
        .sum::<DVec3>()
        .normalize_or_zero()
}

impl Part {
    // A joint can trim a bevel or replace the original face IDs. Keep the
    // as-drawn dimensions separate from the evaluated cutting envelope.
    fn identify_source_planes(&mut self, source: &Model) {
        for &id in &self.source_faces {
            let points: Vec<_> = source.faces[&id]
                .vertices
                .iter()
                .map(|v| source.vertices[v].position * 1000. - self.origin)
                .collect();
            let (lo, hi) = projected_bounds(&points, self.axes);
            let size = hi - lo;
            if size.z.abs() < EPS && size.x > EPS && size.y > EPS {
                self.source_planes.insert(id, [size.x, size.y]);
            }
        }
    }
    pub fn source_dimensions(&self, units: benchup_core::UnitSettings) -> String {
        self.source_planes
            .iter()
            .map(|(id, [x, y])| format!("#{id}  {} × {}", units.format_workshop_length(x / 1000.), units.format_workshop_length(y / 1000.)))
            .collect::<Vec<_>>()
            .join("  ·  ")
    }

    pub fn footprints(&self, units: benchup_core::UnitSettings) -> String {
        let extent = |loops: &[Vec<DVec2>]| {
            let (lo, hi) = loops.iter().flatten().fold(
                (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
                |(lo, hi), &p| (lo.min(p), hi.max(p)),
            );
            if lo.is_finite() {
                format!("{} × {}", units.format_workshop_length((hi.x - lo.x) / 1000.), units.format_workshop_length((hi.y - lo.y) / 1000.))
            } else {
                "—".to_string()
            }
        };
        format!(
            "A   {}    ·    B   {}",
            extent(&self.face_a),
            extent(&self.face_b)
        )
    }

    pub fn ready(&self) -> bool {
        self.warnings.is_empty()
            && !self.operations.is_empty()
            && self.operations.iter().all(|op| op.confirmed)
    }
    fn warn(&mut self, s: &str) {
        if !self.warnings.iter().any(|w| w == s) {
            self.warnings.push(s.into())
        }
    }
    fn local(&self, p: DVec3) -> DVec3 {
        project(p * 1000. - self.origin, self.axes)
    }
    fn analyze(
        &mut self,
        m: &Model,
        ids: &Ids,
        grain: Option<DVec3>,
        basis: glam::DMat3,
        drills: &BTreeMap<u64, Drill>,
    ) {
        let Some(measured) = measure(m, ids, None) else {
            self.warn(tr!("cnc.open"));
            return;
        };
        let [mut z, y, mut x] = measured.axes;
        let extents = measured.bounds.1 - measured.bounds.0;
        if (extents.x - extents.y).abs() < 1e-6 {
            self.warn(tr!("cnc.ambiguous"));
        }
        if (extents.y - extents.z).abs() < 1e-6 {
            let local = |v: DVec3| (basis.transpose() * v).abs().max_position();
            if local(y) < local(x) {
                x = y;
            }
        }
        // Resolve signs against the occurrence's frame, including rotated copies.
        let orient = |v: DVec3| {
            let d = basis.transpose() * v;
            let i = d.abs().max_position();
            if d[i] < 0. { -v } else { v }
        };
        z = orient(z);
        x = orient(x);
        let body = m.copy_entities(ids);
        // Solid import uses filled faces. Check wires separately so an open
        // sketch attached to a closed board cannot disappear from the report.
        let mut boundary = BTreeSet::new();
        for face in body.faces.values() {
            for ring in std::iter::once(&face.vertices).chain(&face.holes) {
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    boundary.insert((a.min(b), a.max(b)));
                }
            }
        }
        if body
            .edges
            .values()
            .any(|e| !boundary.contains(&(e.a.min(e.b), e.a.max(e.b))))
        {
            self.warn(tr!("cnc.open"));
        }
        let surfaces = body.solid_surfaces();
        if let Ok(faces) = &surfaces {
            // A flat recess has an outward-facing floor inside the thickness.
            let mut sides = [false; 2];
            for face in faces {
                let n = normal(face).dot(z);
                let depth = (face.outer[0] - measured.origin).dot(measured.axes[0]);
                if n.abs() > 1. - 1e-7
                    && depth > measured.bounds.0.x + 1e-6
                    && depth < measured.bounds.1.x - 1e-6
                {
                    sides[usize::from(n > 0.)] = true;
                }
            }
            if sides == [true, false] {
                z = -z;
            }
            if sides == [true, true] {
                self.warn(tr!("cnc.access"));
            }
        }
        self.axes = [x, z.cross(x), z];
        let points: Vec<_> = body
            .vertices
            .values()
            .map(|v| (v.position - measured.origin) * 1000.)
            .collect();
        let (lo, hi) = projected_bounds(&points, self.axes);
        self.origin = measured.origin * 1000. + x * lo.x + self.axes[1] * lo.y + z * lo.z;
        self.size = hi - lo;
        self.grain_local = grain.map(|g| project(g, self.axes));
        if let Some([l, w, t]) = self.stock_lwt {
            if (self.size.z - t).abs() > 0.05 {
                self.warn(tr!("cnc.thickness"));
            }
            let a = self.size.x + self.allowance;
            let b = self.size.y;
            if (a > l + EPS || b > w + EPS) && (a > w + EPS || b > l + EPS) {
                self.warn(tr!("cnc.oversize"));
            }
        }
        let faces = match surfaces {
            Ok(f) => f,
            Err(e) => {
                self.warn(tr!("cnc.open"));
                self.warn(e);
                return;
            }
        };
        // Retain both footprints for review, even when a bevel makes a
        // one-sided contour impossible. Never silently flatten the bevel.
        let mut balance = 0.;
        let mut perimeter = 0.;
        for face in &faces {
            let n = normal(face).dot(z);
            let h = self.local(face.outer[0]).z;
            let outline: Vec<_> = face.outer.iter().map(|&v| self.local(v)).collect();
            let footprint = || outline.iter().map(|p| p.truncate()).collect::<Vec<_>>();
            if n.abs() < 1e-7 {
                if !face.holes.is_empty() {
                    for hole in &face.holes {
                        let ring = hole.iter().map(|&v| self.local(v)).collect();
                        self.side_openings.push(ring);
                    }
                    self.warn(tr!("cnc.access"));
                }
                continue;
            }
            if n.abs() < 1. - 1e-7 || outline.iter().any(|p| (p.z - h).abs() > EPS) {
                self.angled_faces.push(outline);
                self.warn(tr!("cnc.bevel"));
                continue;
            }
            // For a prism with vertical walls, upward projected area must
            // balance the underside after accounting for all holes and floors.
            let mut area = |ring: &[DVec3]| {
                let mut sum = 0.;
                for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let u = self.local(*a).truncate();
                    let v = self.local(*b).truncate();
                    sum += u.perp_dot(v);
                    perimeter += u.distance(v);
                }
                sum.abs() / 2.
            };
            balance +=
                n.signum() * (area(&face.outer) - face.holes.iter().map(|h| area(h)).sum::<f64>());
            if n < 0. {
                if h.abs() > EPS {
                    self.warn(tr!("cnc.access"));
                    continue;
                }
                self.face_b.push(footprint());
                self.operation(Role::Outer, self.size.z, &face.outer, drills);
                for ring in &face.holes {
                    self.operation(Role::Inner, self.size.z, ring, drills);
                }
            } else if (h - self.size.z).abs() < EPS {
                self.face_a.push(footprint());
            } else {
                if !face.holes.is_empty() {
                    self.warn(tr!("cnc.ambiguous"));
                }
                let points: Vec<_> = face.outer.iter().map(|&p| self.local(p)).collect();
                let edge = points.iter().any(|p| {
                    p.x < EPS || p.y < EPS || self.size.x - p.x < EPS || self.size.y - p.y < EPS
                });
                self.operation(
                    if edge { Role::Groove } else { Role::Pocket },
                    self.size.z - h,
                    &face.outer,
                    drills,
                );
            }
        }
        if self.face_b.len() != 1 || self.face_a.is_empty() || balance.abs() > perimeter * EPS {
            self.warn(tr!("cnc.ambiguous"));
        }
        self.operations.sort_by_key(|op| op.role as u8);
    }
    fn operation(
        &mut self,
        mut role: Role,
        depth: f64,
        points: &[DVec3],
        drills: &BTreeMap<u64, Drill>,
    ) {
        let raw: Vec<_> = points.iter().map(|&p| self.local(p).truncate()).collect();
        // Remove subdivisions introduced by clipping, never approximate curves.
        let mut ring = Vec::with_capacity(raw.len());
        for (i, &p) in raw.iter().enumerate() {
            let a = raw[(i + raw.len() - 1) % raw.len()];
            let b = raw[(i + 1) % raw.len()];
            if (p - a).normalize_or_zero().dot((b - p).normalize_or_zero()) < 1. - 1e-12 {
                ring.push(p);
            }
        }
        if ring.len() < 3 || depth <= EPS {
            self.warn(tr!("cnc.ambiguous"));
            return;
        }
        let mut circle = None;
        let mut drill = None;
        if matches!(role, Role::Inner | Role::Pocket) && ring.len() >= 12 {
            let center = ring.iter().sum::<DVec2>() / ring.len() as f64;
            let r = ring[0].distance(center);
            let chord = 2. * r * (std::f64::consts::PI / ring.len() as f64).sin();
            if ring.iter().enumerate().all(|(i, p)| {
                (p.distance(center) - r).abs() < EPS
                    && (p.distance(ring[(i + 1) % ring.len()]) - chord).abs() < EPS
            }) {
                drill = drills.iter().find_map(|(&id, d)| {
                    let c = self.local(d.center);
                    (c.truncate().distance(center) < EPS
                        && ((self.size.z - c.z).abs() < EPS
                            || (role == Role::Inner && c.z.abs() < EPS))
                        && (d.settings.diameter * 1000. - 2. * r).abs() < EPS
                        && d.settings.depth.map_or(role == Role::Inner, |v| {
                            role == Role::Pocket && (v * 1000. - depth).abs() < EPS
                        }))
                    .then_some(id)
                });
                circle = Some((center, 2. * r));
                role = if role == Role::Inner {
                    Role::DrillThrough
                } else {
                    Role::DrillBlind
                };
            }
        }
        self.operations.push(Operation {
            role,
            depth,
            ring,
            circle,
            drill,
            confirmed: circle.is_none() || drill.is_some(),
            candidate: None,
        });
    }
}
