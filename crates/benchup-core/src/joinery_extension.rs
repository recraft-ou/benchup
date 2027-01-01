//! Stock preparation for joinery between two touching rectangular boards.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoineryExtension {
    pub member: u64,
    pub distance: f64,
    pub preferred_orientation: (usize, usize),
    members: [u64; 2],
    face: u64,
    axis: usize,
    direction: f64,
    overlap: JoineryOverlap,
    bounds: [(DVec3, DVec3); 2],
}

impl JoineryExtension {
    pub fn options(self) -> JoineryOptions {
        JoineryOptions {
            geometry: self.overlap,
            bounds: self.bounds,
            tee: TeeContact::from_bounds(self.overlap, self.bounds),
            contact_axis: None,
        }
    }

    pub fn corners(self) -> [DVec3; 8] {
        let (lo, hi) = self.overlap.bounds;
        box_points(lo, hi).map(|p| self.overlap.frame.world(p))
    }
}

pub(super) fn rectangular_faces(
    model: &Model,
    id: u64,
    frame: JoineryFrame,
    bounds: (DVec3, DVec3),
) -> Option<[[u64; 2]; 3]> {
    rectangular_faces_within(model, id, frame, bounds, EPS)
}

fn rectangular_faces_within(
    model: &Model,
    id: u64,
    frame: JoineryFrame,
    (lo, hi): (DVec3, DVec3),
    tolerance: f64,
) -> Option<[[u64; 2]; 3]> {
    let mut sides = [[None; 2]; 3];
    let corners = box_points(lo, hi);
    for face in model.objects[&id]
        .entities
        .iter()
        .filter_map(|id| model.faces.get(id))
    {
        if face.vertices.len() != 4 || !face.holes.is_empty() {
            return None;
        }
        let mut mask = 0u8;
        for id in &face.vertices {
            let p = frame.local(model.vertices[id].position);
            let corner = corners
                .iter()
                .position(|corner| p.distance(*corner) <= tolerance)?;
            mask |= 1 << corner;
        }
        // Each mask identifies the four actual vertices of one box face.
        let (axis, side) = match mask {
            0b10011001 => (0, 0),
            0b01100110 => (0, 1),
            0b00110011 => (1, 0),
            0b11001100 => (1, 1),
            0b00001111 => (2, 0),
            0b11110000 => (2, 1),
            _ => return None,
        };
        if sides[axis][side].replace(face.id).is_some() {
            return None;
        }
    }
    let [[x0, x1], [y0, y1], [z0, z1]] = sides;
    Some([[x0?, x1?], [y0?, y1?], [z0?, z1?]])
}

/// A slight tilt can put a long board's bounding corner well past a short
/// support even though their faces meet. Check the planes over the common
/// patch, without snapping vertices or relaxing the stock extension rules.
pub(super) fn flush_seam(
    model: &Model,
    members: [u64; 2],
    frame: JoineryFrame,
    bounds: [(DVec3, DVec3); 2],
) -> Option<(usize, f64)> {
    // Allow up to 0.1 mm of corner drift for identifying the six faces only.
    const DRIFT: f64 = 0.0001;
    let [a, b] = bounds;
    let (lo, hi) = (a.0.max(b.0), a.1.min(b.1));
    let span = hi - lo;
    let d = (0..3).find(|&d| span[d] >= -2. * crate::faces::TOL && span[d] <= DRIFT
        && (0..3).all(|i| i == d || span[i] > 2. * DRIFT))?;
    let forward = a.0[d] < b.0[d];
    let surface = |i: usize, high: bool| {
        let (low, high_corner) = bounds[i];
        let drift = DRIFT.min((high_corner - low).min_element() * 0.01);
        let faces = rectangular_faces_within(model, members[i], frame, bounds[i], drift)?;
        let face = &model.faces[&faces[d][usize::from(high)]];
        let plane = crate::faces::plane(model, &face.vertices)?;
        let normal = frame.local(plane.normal);
        let origin = frame.local(plane.origin);
        Some((face, move |p: DVec3| p[d] + normal.dot(origin - p) / normal[d]))
    };
    let (a, first) = surface(0, forward)?;
    let (b, second) = surface(1, !forward)?;
    // Plane separation is affine. Check its extrema over the shared patch.
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for p in box_points(lo, hi) {
        let delta = first(p) - second(p);
        min = min.min(delta);
        max = max.max(delta);
    }
    let center = (lo + hi) * 0.5;
    let seam = (first(center) + second(center)) * 0.5;
    if max - min > crate::faces::TOL {
        return None;
    }
    if min > EPS || max < -EPS {
        // A project-axis copy along a slightly tilted side can leave parallel
        // faces just off the seam. Require both to stay within model precision
        // and their actual depth ranges to meet along the project axis.
        if max - min > EPS || box_points(lo, hi).into_iter().any(|p| {
            (first(p) - seam).abs().max((second(p) - seam).abs()) > crate::faces::TOL
        }) {
            return None;
        }
        let axis = frame.world(DVec3::AXES[d]).abs().max_position();
        let [(a0, a1), (b0, b1)] = [a, b].map(|face| {
            face.vertices.iter().map(|id| model.vertices[id].position[axis])
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)))
        });
        if a0.max(b0) > a1.min(b1) + EPS || (a1 - a0).max(b1 - b0) > DRIFT {
            return None;
        }
    }
    Some((d, seam))
}

fn longest_axis(size: DVec3) -> usize {
    (0..3).max_by(|&i, &j| size[i].total_cmp(&size[j])).unwrap()
}

/// A rectangular board ends within the side of a continuous crossbar.
#[derive(Clone, Copy)]
pub(super) struct TeeContact {
    pub stem: usize,
    pub axis: usize,
    pub forward: bool,
}

impl TeeContact {
    pub fn from_bounds(geometry: JoineryOverlap, bounds: [(DVec3, DVec3); 2]) -> Option<Self> {
        let (lo, hi) = geometry.bounds;
        for stem in 0..2 {
            let (end_lo, end_hi) = bounds[stem];
            let (bar_lo, bar_hi) = bounds[1 - stem];
            let axis = longest_axis(end_hi - end_lo);
            let bar_axis = longest_axis(bar_hi - bar_lo);
            if axis == bar_axis
                || lo[bar_axis] - bar_lo[bar_axis] <= EPS
                || bar_hi[bar_axis] - hi[bar_axis] <= EPS
                || (0..3).any(|i| i != axis && (lo[i] - end_lo[i] > EPS || end_hi[i] - hi[i] > EPS))
            {
                continue;
            }
            let below = lo[axis] - end_lo[axis] > EPS;
            let above = end_hi[axis] - hi[axis] > EPS;
            if below != above {
                return Some(Self { stem, axis, forward: below == (stem == 0) });
            }
        }
        None
    }
}

impl Model {
    pub fn touching_joinery_extension(&self, members: [u64; 2]) -> Option<JoineryExtension> {
        let frame = self.joinery_frame(members[0]).ok()?;
        let mut bounds = [
            board(self, members[0], frame).ok()?,
            board(self, members[1], frame).ok()?,
        ];
        let [a, b] = bounds;
        let lo = a.0.max(b.0);
        let hi = a.1.min(b.1);
        let axis = (0..3).find(|&axis| (hi[axis] - lo[axis]).abs() <= EPS)?;
        if (0..3).any(|i| i != axis && hi[i] - lo[i] <= EPS * 10.) {
            return None;
        }
        let faces = [
            rectangular_faces(self, members[0], frame, a)?,
            rectangular_faces(self, members[1], frame, b)?,
        ];
        let length = bounds.map(|(lo, hi)| hi - lo);
        let stem =
            (0..2).find(|&i| longest_axis(length[i]) == axis && longest_axis(length[1 - i]) != axis)?;
        let (end_lo, end_hi) = bounds[stem];
        let (mate_lo, mate_hi) = bounds[1 - stem];
        // The whole end must fit through the mating board.
        if (0..3)
            .any(|i| i != axis && (end_lo[i] < mate_lo[i] - EPS || end_hi[i] > mate_hi[i] + EPS))
        {
            return None;
        }
        let (side, distance, direction) = if (end_hi[axis] - mate_lo[axis]).abs() <= EPS {
            bounds[stem].1[axis] = mate_hi[axis];
            (1, mate_hi[axis] - end_hi[axis], 1.)
        } else if (end_lo[axis] - mate_hi[axis]).abs() <= EPS {
            bounds[stem].0[axis] = mate_lo[axis];
            (0, end_lo[axis] - mate_lo[axis], -1.)
        } else {
            return None;
        };
        let overlap = JoineryOverlap {
            frame,
            bounds: (bounds[0].0.max(bounds[1].0), bounds[0].1.min(bounds[1].1)),
        };
        let width_axis = longest_axis(length[1 - stem]);
        Some(JoineryExtension {
            member: members[stem],
            distance,
            preferred_orientation: (axis, width_axis),
            members,
            face: faces[stem][axis][side],
            axis,
            direction,
            overlap,
            bounds,
        })
    }

    /// Extend the contact end in a transaction, preserving stock IDs and the open group.
    pub fn extend_joinery_stock(
        &mut self,
        extension: JoineryExtension,
    ) -> Result<(), &'static str> {
        let invalid = tr!("joinery.overlap_extension_unavailable");
        if self.touching_joinery_extension(extension.members) != Some(extension)
            || self.selection_protected(&BTreeSet::from(extension.members))
        {
            return Err(invalid);
        }
        let mut ancestor = Some(extension.member);
        while let Some(id) = ancestor {
            if let ObjectKind::Component { definition } = self.objects[&id].kind
                && self.objects.values().any(|object| {
                    object.id != id && object.kind == ObjectKind::Component { definition }
                })
            {
                return Err(tr!("joinery.overlap_linked_component"));
            }
            ancestor = self.parent(id);
        }

        let (lo, hi) = extension.overlap.bounds;
        let axes = extension.overlap.frame;
        let delta =
            axes.world(DVec3::AXES[extension.axis] * (extension.direction * extension.distance));
        let mut next = self.clone();
        let context = next.edit_context.replace(extension.member);
        next.push_pull_along(extension.face, delta)?;
        next.edit_context = context;
        next.prepare_joinery(extension.members)?;

        // Check only solids whose bounds intersect the extra stock. Verify the
        // actual volume so cutouts and rotated neighbors do not block valid laps.
        let corners = extension.corners();
        for (&id, object) in &self.objects {
            if extension.members.contains(&id)
                || object
                    .entities
                    .iter()
                    .any(|id| self.objects.contains_key(id))
            {
                continue;
            }
            let Some((other_lo, other_hi)) = axes.bounds(self, id) else {
                continue;
            };
            if (hi.min(other_hi) - lo.max(other_lo)).min_element() <= EPS {
                continue;
            }
            let other = self.copy_entities(&BTreeSet::from([id]));
            let stock = self.copy_entities(&BTreeSet::from([extension.member]));
            let frame = Frame::new(&[&stock, &other])?;
            let Ok(solid) = solids::import(&other, frame) else {
                continue;
            };
            let added = prism(corners, frame)?;
            let interference = csg::apply(added, solid, Boolean::Intersect, frame.epsilon)?;
            if csg::volume(&interference).abs() > frame.epsilon.powi(3) * 8. {
                return Err(tr!("joinery.overlap_hits_board"));
            }
        }
        *self = next;
        Ok(())
    }
}
