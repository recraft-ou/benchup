//! Normal bores in a single connected shell. Retain the original face IDs,
//! boundary edges, profiles and group, including on the exit side.
use crate::{
    DVec3, Model,
    faces::{self, Plane, TOL},
    solids,
};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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
        let invalid = tr!("drill.invalid");
        if self.is_hidden(face) || self.is_locked(face) || self.entity_in_context(face).is_none() {
            return Err(invalid);
        }
        let mut next = self.clone();
        let context = next.edit_context;
        next.edit_context = next.parent(face);
        if next.edit_context.is_some() {
            next.edit_in_context(|m| m.bore(face, centers, diameter, depth))?;
        } else {
            next.bore(face, centers, diameter, depth)?;
        }
        next.edit_context = context;
        next.validate()?;
        *self = next;
        Ok(())
    }

    fn bore(
        &mut self,
        id: u64,
        centers: &[DVec3],
        diameter: f64,
        depth: Option<f64>,
    ) -> Result<u64, &'static str> {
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
            if cuts.iter().any(|&(other, _, _, _, _)| center.distance(other) <= diameter + TOL) {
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

        let mut first_wall = None;
        for (center, axis, thickness, gradient, exit) in cuts {
            let points = rim(p, center, diameter);
            let top = points.map(|v| self.raw_vertex(v));
            let bottom = points.map(|v| {
                let distance = depth.unwrap_or(thickness - (v - center).dot(gradient));
                self.raw_vertex(v + axis * distance)
            });
            self.faces.get_mut(&id).unwrap().holes.push(top.to_vec());
            let color = self.face_colors.get(&id).copied();
            for i in 0..top.len() {
                // Keep the wall seams in the solid without stroking every facet.
                let seam = self.insert_edge(top[i], bottom[i]);
                self.hidden.insert(seam);
                let j = (i + 1) % top.len();
                let wall = self.raw_face(vec![top[i], top[j], bottom[j], bottom[i]], vec![], color);
                first_wall.get_or_insert(wall);
            }
            if depth.is_none() {
                self.faces
                    .get_mut(&exit)
                    .unwrap()
                    .holes
                    .push(bottom.to_vec());
            } else {
                self.raw_face(bottom.to_vec(), vec![], color);
            }
        }
        self.solid_volume(id)?;
        first_wall.ok_or(invalid)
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
        let invalid = tr!("drill.invalid");
        if self.is_hidden(id) || self.is_locked(id) || self.entity_in_context(id).is_none() {
            return Err(invalid);
        }
        let mut next = self.clone();
        let context = next.edit_context;
        next.edit_context = next.parent(id);
        let edit = |m: &mut Model| {
            let hole = m.drills().remove(&id).ok_or(invalid)?;
            let mut remove = hole.edges.clone();
            remove.extend(&hole.walls);
            if m.selection_protected(&m.solid_entities(hole.entry)?)
                || remove
                    .iter()
                    .any(|key| m.parent(*key).is_some() || m.routes.contains_key(key))
            {
                return Err(invalid);
            }
            let vertices: BTreeSet<_> = hole.top.iter().chain(&hole.bottom).copied().collect();
            if m.edges.values().any(|e| {
                !remove.contains(&e.id) && (vertices.contains(&e.a) || vertices.contains(&e.b))
            }) {
                return Err(invalid);
            }
            m.faces
                .get_mut(&hole.entry)
                .unwrap()
                .holes
                .retain(|r| r != &hole.top);
            if let Some(exit) = hole.exit {
                m.faces
                    .get_mut(&exit)
                    .unwrap()
                    .holes
                    .retain(|r| r != &hole.bottom);
            }
            m.erase(&remove);
            if let Some(s) = settings {
                return m
                    .bore(hole.entry, &[hole.center], s.diameter, s.depth)
                    .map(Some);
            }
            m.solid_volume(hole.entry)?;
            Ok(None)
        };
        let replacement = if next.edit_context.is_some() {
            next.edit_in_context(edit)?
        } else {
            edit(&mut next)?
        };
        next.edit_context = context;
        next.validate()?;
        *self = next;
        Ok(replacement)
    }
}
