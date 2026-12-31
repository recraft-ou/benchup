//! Normal bores in a single connected shell. Retain the original face IDs,
//! boundary edges, profiles and group, including on the exit side.
use crate::{
    DVec3, Model,
    faces::{self, Plane, TOL},
    solids,
};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::{DVec2, drill_grid::Grid};

/// Row-major first-wall IDs. The placement pointer is local to the entry face.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Pattern {
    pub members: Vec<u64>,
    pub grid: Grid,
    pub(crate) pointer: DVec2,
}

impl Pattern {
    /// Pointer coordinates and offsets are lengths in the entry face frame.
    /// Scale from the source each time, including when reusing a preview.
    pub(crate) fn scaled(&self, factor: f64) -> Result<Self, &'static str> {
        let mut scaled = self.clone();
        scaled.pointer *= factor;
        for line in [&mut scaled.grid.columns, &mut scaled.grid.rows] {
            line.pitch *= factor;
            line.inset *= factor;
        }
        let mut checked = scaled.grid;
        checked.sanitize();
        if checked != scaled.grid || !scaled.pointer.is_finite() {
            return Err(tr!("drill.grid_invalid"));
        }
        Ok(scaled)
    }

    pub fn anchor(&self, plane: Plane) -> DVec3 {
        plane.origin + plane.u * self.pointer.x + plane.v * self.pointer.y
    }
}

#[derive(Clone, Copy)]
pub enum DrillEdit {
    Remove,
    Resize(DrillSettings),
    Layout(Grid, DrillSettings),
    Unlink,
    Link(Grid),
}

const SIDES: usize = 32;

pub fn rim(p: Plane, center: DVec3, diameter: f64) -> [DVec3; SIDES] {
    std::array::from_fn(|i| {
        let (s, c) = (i as f64 * std::f64::consts::TAU / SIDES as f64).sin_cos();
        center + (p.u * c + p.v * s) * (diameter * 0.5)
    })
}

impl Model {
    /// None drills to the first exit. A specified depth must leave a floor.
    pub fn drill(
        &mut self,
        face: u64,
        center: DVec3,
        diameter: f64,
        depth: Option<f64>,
    ) -> Result<(), &'static str> {
        self.drill_pattern(face, &[center], diameter, depth)
    }

    /// Cut parallel bores on one face as a single edit, including component sync.
    pub fn drill_pattern(
        &mut self,
        face: u64,
        centers: &[DVec3],
        diameter: f64,
        depth: Option<f64>,
    ) -> Result<(), &'static str> {
        self.drill_transaction(face, |m| m.bore(face, centers, diameter, depth).map(|_| ()))
    }

    pub(crate) fn mount_bores(
        &mut self,
        face: u64,
        centers: &[DVec3],
        diameter: f64,
        depth: Option<f64>,
    ) -> Result<Vec<u64>, &'static str> {
        self.drill_transaction(face, |m| m.bore(face, centers, diameter, depth))
    }

    pub fn drill_grid(
        &mut self,
        face: u64,
        pointer: DVec3,
        grid: Grid,
        settings: DrillSettings,
    ) -> Result<u64, &'static str> {
        self.drill_transaction(face, |m| m.cut_grid(face, pointer, grid, settings))
    }

    fn grid_plane(&self, face: u64, grid: Grid) -> Result<Plane, &'static str> {
        let mut checked = grid;
        checked.sanitize();
        if checked != grid {
            return Err(tr!("drill.grid_invalid"));
        }
        self.faces
            .get(&face)
            .and_then(|f| faces::plane(self, &f.vertices))
            .ok_or(tr!("drill.invalid"))
    }

    fn cut_grid(
        &mut self,
        face: u64,
        pointer: DVec3,
        grid: Grid,
        settings: DrillSettings,
    ) -> Result<u64, &'static str> {
        let plane = self.grid_plane(face, grid)?;
        let centers: Vec<_> = grid.layout(self, face, plane, pointer).centers().collect();
        let members = self.bore(face, &centers, settings.diameter, settings.depth)?;
        let leader = members[0];
        if grid.dynamic {
            self.drill_patterns.insert(
                leader,
                Pattern {
                    members,
                    grid,
                    pointer: plane.project(pointer),
                },
            );
        }
        Ok(leader)
    }

    fn drill_transaction<T>(
        &mut self,
        face: u64,
        edit: impl FnOnce(&mut Model) -> Result<T, &'static str>,
    ) -> Result<T, &'static str> {
        if self.is_hidden(face) || self.is_locked(face) || self.entity_in_context(face).is_none() {
            return Err(tr!("drill.invalid"));
        }
        let mut next = self.clone();
        let context = next.edit_context;
        next.edit_context = next.parent(face);
        let result = if next.edit_context.is_some() {
            next.edit_in_context(edit)?
        } else {
            edit(&mut next)?
        };
        next.edit_context = context;
        next.validate()?;
        *self = next;
        Ok(result)
    }

    fn bore(
        &mut self,
        id: u64,
        centers: &[DVec3],
        diameter: f64,
        depth: Option<f64>,
    ) -> Result<Vec<u64>, &'static str> {
        let invalid = tr!("drill.invalid");
        if centers.is_empty()
            || !diameter.is_finite()
            || diameter <= TOL
            || depth.is_some_and(|d| !d.is_finite() || d <= TOL)
            || self.is_hidden(id)
        {
            return Err(invalid);
        }
        self.editable_surface(id)?;
        let face = self.faces.get(&id).ok_or(invalid)?;
        let p = faces::plane(self, &face.vertices).ok_or(invalid)?;
        let ids = self.solid_entities(id)?;
        if self.selection_protected(&ids) {
            return Err(invalid);
        }
        let body = self.copy_entities(&ids);
        let frame = solids::Frame::new(&[&body])?;
        let shell = solids::import(&body, frame)?;
        // Check every bore against the same unmodified shell. Pairwise center
        // distances suffice for the new bores because all axes are parallel.
        let mut cuts = Vec::with_capacity(centers.len());
        for &center in centers {
            if !center.is_finite() || !self.face_contains(face, center, false) {
                return Err(invalid);
            }
            let center = center - p.normal * (center - p.origin).dot(p.normal);
            if cuts
                .iter()
                .any(|&(other, _, _, _, _)| center.distance(other) <= diameter + TOL)
            {
                return Err(invalid);
            }
            // Winding of a drawn face need not be outward.
            let axis = if solids::inside(frame.local(center + p.normal * 2. * TOL), &shell) {
                p.normal
            } else {
                -p.normal
            };
            let (exit, thickness, normal) = ids
                .iter()
                .filter_map(|other| {
                    if *other == id {
                        return None;
                    }
                    let f = self.faces.get(other)?;
                    let q = faces::plane(self, &f.vertices)?;
                    let t = (q.origin - center).dot(q.normal) / axis.dot(q.normal);
                    (t.is_finite() && t > TOL && self.face_contains(f, center + axis * t, true))
                        .then_some((*other, t, q.normal))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .ok_or(invalid)?;
            // An oblique exit cuts the cylinder in an ellipse. Reserve clearance
            // over the entire diameter, including the shallowest point.
            let gradient = normal / axis.dot(normal);
            let variation = (gradient - axis).length() * diameter * 0.5;
            if thickness - variation <= depth.unwrap_or_default() + TOL {
                return Err(invalid);
            }
            let length = depth.unwrap_or(thickness + variation);
            // Clip each boundary segment to the bore's axial interval, then
            // check radial clearance, including existing holes and recesses.
            for edge in body.edges.values() {
                let (a, b) = body.points(edge);
                let (mut a, mut b) = (a - center, b - center);
                if a.dot(axis) > b.dot(axis) {
                    std::mem::swap(&mut a, &mut b)
                }
                let (lo, hi) = (a.dot(axis), b.dot(axis));
                if hi < -TOL || lo > length + TOL {
                    continue;
                }
                let delta = b - a;
                if lo < -TOL {
                    a += delta * ((-TOL - lo) / (hi - lo))
                }
                if hi > length + TOL {
                    b -= delta * ((hi - length - TOL) / (hi - lo))
                }
                let a = a - axis * a.dot(axis);
                let d = b - axis * b.dot(axis) - a;
                let t = (-a.dot(d) / d.length_squared().max(1e-24)).clamp(0., 1.);
                if (a + d * t).length() <= diameter * 0.5 + TOL {
                    return Err(invalid);
                }
            }
            cuts.push((center, axis, thickness, gradient, exit));
        }

        let mut members = Vec::with_capacity(centers.len());
        for (center, axis, thickness, gradient, exit) in cuts {
            let points = rim(p, center, diameter);
            let top = points.map(|v| self.raw_vertex(v));
            let bottom = points.map(|v| {
                let distance = depth.unwrap_or(thickness - (v - center).dot(gradient));
                self.raw_vertex(v + axis * distance)
            });
            self.faces.get_mut(&id).unwrap().holes.push(top.to_vec());
            let color = self.face_colors.get(&id).copied();
            // Both rings consist entirely of fresh vertices. Only neighbouring
            // walls of this bore can share edges. Keep the original allocation
            // order because the first wall identifies the editable operation.
            let mut edges = HashMap::with_capacity(3 * SIDES);
            let mut edge = |model: &mut Model, a: u64, b: u64| {
                *edges.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let id = model.id();
                    model.edges.insert(id, crate::Edge { id, a, b });
                    id
                })
            };
            for i in 0..top.len() {
                // Keep the wall seams in the solid without stroking every facet.
                let seam = edge(self, top[i], bottom[i]);
                self.hidden.insert(seam);
                let j = (i + 1) % top.len();
                edge(self, top[i], top[j]);
                edge(self, top[j], bottom[j]);
                edge(self, bottom[j], bottom[i]);
                let wall = self.insert_new_face(vec![top[i], top[j], bottom[j], bottom[i]], vec![], color);
                if i == 0 {
                    members.push(wall);
                }
            }
            if depth.is_none() {
                self.faces
                    .get_mut(&exit)
                    .unwrap()
                    .holes
                    .push(bottom.to_vec());
            } else {
                self.insert_new_face(bottom.to_vec(), vec![], color);
            }
        }
        self.solid_volume(id)?;
        Ok(members)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrillSettings {
    pub diameter: f64,
    pub depth: Option<f64>,
}

/// The first wall identifies a bore. Derive dimensions from its actual
/// vertices so existing documents, copies and rotated parts need no migration.
#[derive(Clone, Debug)]
pub struct Drill {
    pub entry: u64,
    pub exit: Option<u64>,
    pub center: DVec3,
    pub settings: DrillSettings,
    pub walls: BTreeSet<u64>,
    pub edges: BTreeSet<u64>,
    pub top: Vec<u64>,
    pub bottom: Vec<u64>,
}

#[derive(Default)]
pub struct DrillGeometry {
    pub edges: BTreeSet<u64>,
    pub faces: BTreeSet<u64>,
}

impl Model {
    /// Recognize only intact Drill topology. Both openings share the same
    /// wall strip, but only the entry follows the first edge of each quad.
    pub fn drills(&self) -> BTreeMap<u64, Drill> {
        self.inspect_drills(|_, _| {})
    }

    /// Find bore geometry even if a stock transform distorted its dimensions.
    pub fn drills_with_geometry(&self) -> (BTreeMap<u64, Drill>, DrillGeometry) {
        let mut geometry = DrillGeometry::default();
        let drills = self.inspect_drills(|edges, faces| {
            geometry.edges.extend(edges);
            geometry.faces.extend(faces);
        });
        (drills, geometry)
    }

    fn inspect_drills(
        &self,
        mut record_geometry: impl FnMut(&BTreeSet<u64>, &BTreeSet<u64>),
    ) -> BTreeMap<u64, Drill> {
        let mut result = BTreeMap::new();
        if self.hidden.len() < SIDES {
            return result;
        }
        let mut openings = HashMap::new();
        let mut floors = HashMap::new();
        for f in self.faces.values() {
            for ring in &f.holes {
                if ring.len() == SIDES {
                    openings.insert(ring[0], (f.id, ring));
                }
            }
            if f.vertices.len() == SIDES && f.holes.is_empty() {
                floors.insert(f.vertices[0], f);
            }
        }
        if openings.is_empty() {
            return result;
        }
        // Index only potential walls and their edges, even on large assemblies.
        let mut vertices: HashSet<_> = openings
            .values()
            .flat_map(|(_, ring)| ring.iter().copied())
            .collect();
        vertices.extend(
            floors
                .values()
                .flat_map(|floor| floor.vertices.iter().copied()),
        );
        let mut quads = HashMap::new();
        for f in self.faces.values().filter(|f| {
            f.vertices.len() == 4 && f.holes.is_empty() && vertices.contains(&f.vertices[0])
        }) {
            quads.insert((f.vertices[0], f.vertices[1]), f);
        }
        let mut edges = HashMap::new();
        for e in self.edges.values().filter(|e| vertices.contains(&e.a)) {
            edges.insert((e.a.min(e.b), e.a.max(e.b)), e.id);
        }
        let edge = |a: u64, b: u64| edges.get(&(a.min(b), a.max(b))).copied();
        for &(entry, top) in openings.values() {
            let mut candidate = || {
                let mut walls = BTreeSet::new();
                let mut boundary = BTreeSet::new();
                let mut bottom = vec![];
                let mut center = DVec3::ZERO;
                let mut next = None;
                for i in 0..SIDES {
                    let (a, b) = (top[i], top[(i + 1) % SIDES]);
                    let f = quads.get(&(a, b))?;
                    let (c, d) = (f.vertices[2], f.vertices[3]);
                    let seam = edge(a, d)?;
                    if !self.hidden.contains(&seam) || next.is_some_and(|v| v != d) {
                        return None;
                    }
                    next = Some(c);
                    boundary.extend([seam, edge(a, b)?, edge(c, d)?]);
                    walls.insert(f.id);
                    bottom.push(d);
                    center += self.vertices.get(&a)?.position;
                }
                if next != Some(bottom[0]) {
                    return None;
                }
                let exit = if let Some(&(exit, ring)) = openings.get(&bottom[0]) {
                    if ring != &bottom || entry == exit {
                        return None;
                    }
                    Some(exit)
                } else {
                    let floor = floors.get(&bottom[0])?;
                    if floor.vertices != bottom {
                        return None;
                    }
                    walls.insert(floor.id);
                    None
                };
                record_geometry(&boundary, &walls);

                center /= SIDES as f64;
                let p = faces::plane(self, top)?;
                let radius = self.vertices[&top[0]].position.distance(center);
                let mut lengths = vec![];
                for (&a, &b) in top.iter().zip(&bottom) {
                    let point = self.vertices[&a].position;
                    let delta = self.vertices.get(&b)?.position - point;
                    if (point.distance(center) - radius).abs() > TOL
                        || delta.cross(p.normal).length() > TOL
                    {
                        return None;
                    }
                    lengths.push(delta.length());
                }
                let depth = if exit.is_some() {
                    None
                } else {
                    if lengths.iter().any(|d| (d - lengths[0]).abs() > TOL) {
                        return None;
                    }
                    Some(lengths[0])
                };
                let id = quads[&(top[0], top[1])].id;
                Some((
                    id,
                    Drill {
                        entry,
                        exit,
                        center,
                        settings: DrillSettings {
                            diameter: radius * 2.,
                            depth,
                        },
                        walls,
                        edges: boundary,
                        top: top.clone(),
                        bottom,
                    },
                ))
            };
            if let Some((id, feature)) = candidate() {
                result.insert(id, feature);
            }
        }
        result
    }

    /// Heal the original face(s) and optionally re-bore in the same atomic edit.
    pub fn change_drill(
        &mut self,
        id: u64,
        settings: Option<DrillSettings>,
    ) -> Result<Option<u64>, &'static str> {
        self.edit_drill(id, settings.map_or(DrillEdit::Remove, DrillEdit::Resize))
    }

    pub fn drill_members<'a>(&'a self, leader: &'a u64) -> &'a [u64] {
        self.drill_patterns.get(leader).map_or(std::slice::from_ref(leader), |p| &p.members)
    }

    pub fn drill_leader(&self, id: u64) -> u64 {
        self.drill_patterns
            .iter()
            .find_map(|(&leader, p)| p.members.contains(&id).then_some(leader))
            .unwrap_or(id)
    }

    pub(crate) fn validate_drill_patterns(&self) -> Result<(), &'static str> {
        let mut seen = HashSet::new();
        for (id, p) in &self.drill_patterns {
            let mut checked = p.grid;
            checked.sanitize();
            if !p.grid.dynamic
                || checked != p.grid
                || !p.pointer.is_finite()
                || p.members.first() != Some(id)
                || p.members.len() != checked.columns.count * checked.rows.count
                || !p
                    .members
                    .iter()
                    .all(|key| self.faces.contains_key(key) && seen.insert(*key))
            {
                return Err(tr!("drill.grid_invalid"));
            }
        }
        Ok(())
    }

    pub fn edit_drill(&mut self, id: u64, edit: DrillEdit) -> Result<Option<u64>, &'static str> {
        if self.fitting_owner(id).is_some() {
            return Err(tr!("assembly.owned"));
        }
        let leader = self.drill_leader(id);
        let pattern = self.drill_patterns.get(&leader).cloned();
        let owned: HashSet<_> = self
            .fittings
            .values()
            .flat_map(|f| f.holes.iter().copied())
            .collect();
        self.drill_transaction(leader, |m| {
            let invalid = tr!("drill.grid_invalid");
            let holes = m.drills();
            let first = holes.get(&leader).ok_or(invalid)?;
            let face = first.entry;
            let plane = m.grid_plane(face, Grid::default())?;
            let anchor = pattern.as_ref().map_or(first.center, |p| p.anchor(plane));
            let members = pattern
                .as_ref()
                .map_or(std::slice::from_ref(&leader), |p| p.members.as_slice());
            let compatible = |key: u64, hole: &Drill| {
                hole.entry == face
                    && !m.is_locked(key)
                    && !m.is_hidden(key)
                    && (hole.settings.diameter - first.settings.diameter).abs() < TOL
                    && match (hole.settings.depth, first.settings.depth) {
                        (None, None) => true,
                        (Some(a), Some(b)) => (a - b).abs() < TOL,
                        _ => false,
                    }
            };
            if m.drill_patterns.get(&leader) != pattern.as_ref()
                || m.selection_protected(&m.solid_entities(face)?)
                || !members
                    .iter()
                    .all(|key| holes.get(key).is_some_and(|h| compatible(*key, h)))
            {
                return Err(invalid);
            }
            // Older files have no ownership data. Only an explicit link action
            // can adopt an exact complete layout containing the selected hole.
            if let DrillEdit::Link(grid) = edit {
                if pattern.is_some() || !grid.dynamic {
                    return Err(invalid);
                }
                let layout = grid.layout(m, face, m.grid_plane(face, grid)?, anchor);
                let mut linked = Vec::new();
                for center in layout.centers() {
                    let mut matches = holes.iter().filter(|(key, h)| {
                        h.center.distance(center) < TOL
                            && !owned.contains(*key)
                            && compatible(**key, h)
                            && !m.drill_patterns.contains_key(&m.drill_leader(**key))
                    });
                    let (&key, _) = matches.next().ok_or(invalid)?;
                    if matches.next().is_some() || linked.contains(&key) {
                        return Err(invalid);
                    }
                    linked.push(key);
                }
                if linked.len() < 2 || !linked.contains(&leader) {
                    return Err(invalid);
                }
                let key = linked[0];
                m.drill_patterns.insert(
                    key,
                    Pattern {
                        members: linked,
                        grid,
                        pointer: plane.project(anchor),
                    },
                );
                return Ok(Some(key));
            }
            // A size-only change preserves topology. Validate the replacement
            // against healed stock as usual, then transfer only the positions.
            // Constraints and dimensions can refer to any vertex of either rim.
            let original = match edit {
                DrillEdit::Resize(settings)
                    if settings.depth.is_some() == first.settings.depth.is_some() => Some(m.clone()),
                _ => None,
            };
            m.drill_patterns.remove(&leader);
            if let DrillEdit::Unlink = edit {
                return pattern.is_some().then_some(Some(leader)).ok_or(invalid);
            }
            let mut remove = BTreeSet::new();
            let mut vertices = BTreeSet::new();
            for key in members {
                let hole = &holes[key];
                remove.extend(&hole.edges);
                remove.extend(&hole.walls);
                vertices.extend(hole.top.iter().chain(&hole.bottom).copied());
            }
            if remove
                .iter()
                .any(|key| m.parent(*key).is_some() || m.routes.contains_key(key))
                || m.edges.values().any(|e| {
                    !remove.contains(&e.id) && (vertices.contains(&e.a) || vertices.contains(&e.b))
                })
            {
                return Err(invalid);
            }
            let exits: BTreeSet<_> = members.iter().filter_map(|key| holes[key].exit).collect();
            for surface in std::iter::once(face).chain(exits) {
                m.faces
                    .get_mut(&surface)
                    .ok_or(invalid)?
                    .holes
                    .retain(|ring| !ring.iter().any(|v| vertices.contains(v)));
            }
            m.erase(&remove);
            match edit {
                DrillEdit::Layout(grid, settings) if grid.dynamic => {
                    m.cut_grid(face, anchor, grid, settings).map(Some)
                }
                DrillEdit::Resize(settings) => {
                    let centers: Vec<_> = members.iter().map(|key| holes[key].center).collect();
                    let replacement = m.bore(face, &centers, settings.diameter, settings.depth)?;
                    if let Some(mut original) = original {
                        let recut = m.drills();
                        for (old, new) in members.iter().zip(&replacement) {
                            let source = &holes[old];
                            let target = recut.get(new).ok_or(invalid)?;
                            if source.entry != target.entry || source.exit != target.exit {
                                return Err(invalid);
                            }
                            let from = source.top.iter().chain(&source.bottom);
                            let to = target.top.iter().chain(&target.bottom);
                            for (id, replacement) in from.zip(to) {
                                original.vertices.get_mut(id).ok_or(invalid)?.position =
                                    m.vertices[replacement].position;
                            }
                        }
                        *m = original;
                        return Ok(Some(leader));
                    }
                    let key = replacement[0];
                    if let Some(mut p) = pattern {
                        p.members = replacement;
                        m.drill_patterns.insert(key, p);
                    }
                    Ok(Some(key))
                }
                DrillEdit::Remove => {
                    m.solid_volume(face)?;
                    Ok(None)
                }
                _ => Err(invalid),
            }
        })
    }
}
