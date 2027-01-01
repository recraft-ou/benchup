//! Parametric joinery: source boards and their persistent relations stay intact.
//! Work on a clone and publish both members together, only after solid validation.
use crate::{
    DVec3, Model, ObjectKind,
    csg::{self, Boolean, Polygon},
    solids::{self, Frame},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Diameter in metres of the optional cross peg in a mortise and tenon.
pub const PEG_DIAMETER: f64 = 0.008;

#[path = "joinery_frame.rs"]
mod stock_frame;
pub use stock_frame::JoineryFrame;
#[path = "joinery_extension.rs"]
mod extension;
pub use extension::JoineryExtension;
use extension::TeeContact;
#[path = "joinery_trim.rs"]
mod trimming;
use trimming::trim_excess;
#[path = "joinery_validation.rs"]
mod validation;
pub use validation::{JointDefect, JointFault};
#[path = "joinery_slots.rs"]
mod slots;
#[path = "joinery_screws.rs"]
mod screws;
#[cfg(test)]
#[path = "joinery_angle_tests.rs"]
mod angle_tests;

const EPS: f64 = 1e-7;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JointKind {
    #[default]
    MortiseTenon,
    HalfLap,
    TongueGroove,
    Rabbet,
    Dovetail,
    Finger,
    Biscuit,
    Domino,
    Groove,
    LooseTongue,
    Dowel,
    PocketScrew,
    /// Straight, countersunk screws through the face of the first board.
    Screw,
}
impl JointKind {
    pub const ALL: [Self; 13] = [
        Self::MortiseTenon,
        Self::HalfLap,
        Self::TongueGroove,
        Self::Rabbet,
        Self::Dovetail,
        Self::Finger,
        Self::Biscuit,
        Self::Domino,
        Self::Groove,
        Self::LooseTongue,
        Self::Dowel,
        Self::PocketScrew,
        Self::Screw,
    ];
    pub fn uses_pockets(self) -> bool {
        matches!(self, Self::Screw | Self::PocketScrew | Self::Dowel | Self::Biscuit | Self::Domino | Self::Groove | Self::LooseTongue)
    }
    pub fn supports_face_contact(self) -> bool {
        self.uses_pockets()
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::MortiseTenon => tr!("core.joinery.mortise_and_tenon"),
            Self::HalfLap => tr!("core.joinery.half_lap"),
            Self::TongueGroove => tr!("core.joinery.tongue_and_groove"),
            Self::Rabbet => tr!("core.joinery.rabbet"),
            Self::Dovetail => tr!("core.joinery.dovetail"),
            Self::Finger => tr!("core.joinery.finger_joint"),
            Self::Biscuit => tr!("core.joinery.biscuit"),
            Self::PocketScrew => tr!("joinery.pocket_screws"),
            Self::Screw => tr!("joinery.tool_screws"),
            Self::Dowel => tr!("joinery.dowels"),
            Self::Domino => tr!("core.joinery.domino"),
            Self::Groove => tr!("core.joinery.groove"),
            Self::LooseTongue => tr!("core.joinery.loose_tongue"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrimBoard {
    #[default]
    None,
    First,
    Second,
}
impl TrimBoard {
    pub fn label(self) -> &'static str {
        match self { Self::None => tr!("common.none"), Self::First => tr!("core.joinery.first_board"), Self::Second => tr!("core.joinery.second_board") }
    }
    pub fn member(self) -> Option<usize> {
        match self { Self::None => None, Self::First => Some(0), Self::Second => Some(1) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeepEnd {
    #[default]
    Lower,
    Upper,
}
impl KeepEnd {
    pub fn label(self) -> &'static str {
        match self { Self::Lower => tr!("core.joinery.lower_end"), Self::Upper => tr!("core.joinery.upper_end") }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JointSettings {
    pub kind: JointKind,
    /// Axis in the first board's stock frame; width is a distinct stock axis.
    pub depth_axis: usize,
    pub width_axis: usize,
    pub width_ratio: f64,
    pub height_ratio: f64,
    /// Fraction of the combined shoulder width on the lower side.
    pub shoulder_balance: f64,
    /// None uses the full overlap, as in existing projects.
    pub tenon_length: Option<f64>,
    pub mortise_extra_depth: f64,
    pub mitred: bool,
    /// Bevel the opposite edge of the tenon when the mating rail approaches
    /// from the other side of the receiver.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reverse_mitre: bool,
    pub haunched: bool,
    pub pegged: bool,
    pub fingers: u32,
    /// Pocket dimensions in metres, in the joint's width/thickness/depth axes.
    pub pocket_width: f64,
    pub pocket_thickness: f64,
    /// Insertion depth into each board from the middle of the shared volume.
    pub pocket_depth: f64,
    /// Evenly spaced biscuits or loose tenons; grooves are continuous.
    pub pocket_count: u32,
    /// Overall screw length in metres, measured from the entry face.
    /// Straight screws use `pocket_thickness` as their diameter.
    pub screw_length: f64,
    /// Diameter of the countersink where it meets the entry face.
    pub screw_head: f64,
    /// Distance from each end of the joint to the nearest screw. One screw is centered.
    pub screw_end_distance: f64,
    /// Number of evenly spaced dovetail tails across the joint width.
    pub dovetails: u32,
    /// Tail width in metres; absent for legacy count-based joints.
    pub dovetail_width: Option<f64>,
    /// Tail length in metres. None cuts through the full overlap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dovetail_length: Option<f64>,
    /// Minimum wood between sockets at their widest point, after clearance.
    pub dovetail_pin_width: f64,
    pub taper_degrees: f64,
    /// Extra lateral clearance removed from the receiving part, in metres.
    pub clearance: f64,
    /// Shorten this board past the far face of the other board at the joint.
    pub trim: TrimBoard,
    /// Local trimming axis; absent selects the board's longest axis.
    pub trim_axis: Option<usize>,
    /// End to retain along the chosen local trimming axis.
    pub keep_end: KeepEnd,
}
impl Default for JointSettings {
    fn default() -> Self {
        Self {
            kind: JointKind::MortiseTenon,
            depth_axis: 0,
            width_axis: 1,
            width_ratio: 0.5,
            height_ratio: 0.5,
            shoulder_balance: 0.5,
            tenon_length: None,
            mortise_extra_depth: 0.,
            mitred: false,
            reverse_mitre: false,
            haunched: false,
            pegged: false,
            fingers: 4,
            pocket_width: 0.03,
            pocket_thickness: 0.004,
            pocket_depth: 0.01,
            pocket_count: 1,
            screw_length: 0.05,
            screw_head: 0.008,
            screw_end_distance: 0.04,
            dovetails: 1,
            dovetail_width: None,
            dovetail_length: None,
            dovetail_pin_width: 0.005,
            taper_degrees: 8.,
            clearance: 0.0001,
            trim: TrimBoard::None,
            trim_axis: None,
            keep_end: KeepEnd::Lower,
        }
    }
}
impl JointSettings {
    /// Fit fixed-width tails with explicit pin spacing, retaining count-based
    /// layouts for older joints. Each end receives half of the inter-tail gap.
    pub fn dovetail_layout(&self, span: f64) -> Option<(u32, f64)> {
        if !span.is_finite() || span <= 0. { return None; }
        if let Some(width) = self.dovetail_width {
            if !width.is_finite() || width <= 0. || width >= span { return None; }
            if !self.dovetail_pin_width.is_finite() || self.dovetail_pin_width <= 0.
                || !self.clearance.is_finite() || self.clearance < 0. { return None; }
            let pitch = width + self.dovetail_pin_width + 2. * self.clearance;
            let fit = span / pitch;
            // Do not lose a tail at an exact fit due to floating-point rounding.
            let count = (fit + f64::EPSILON * fit.abs().max(1.) * 8.).floor();
            if !(1. ..=64.).contains(&count) { return None; }
            Some((count as u32, width))
        } else {
            (self.dovetails > 0).then(|| (self.dovetails, span * self.width_ratio / self.dovetails as f64))
        }
    }
    pub fn valid(&self) -> bool {
        self.depth_axis < 3
            && self.width_axis < 3
            && self.depth_axis != self.width_axis
            && self.trim_axis.is_none_or(|axis| axis < 3)
            && (0.0..=1.0).contains(&self.shoulder_balance)
            && self.tenon_length.is_none_or(|l| l.is_finite() && l > EPS)
            && self.mortise_extra_depth.is_finite() && self.mortise_extra_depth >= 0.
            && self.width_ratio.is_finite()
            && (0.1..=0.9).contains(&self.width_ratio)
            && self.height_ratio.is_finite()
            && (0.1..=0.9).contains(&self.height_ratio)
            && [self.pocket_width, self.pocket_thickness, self.pocket_depth]
                .into_iter().all(|value| value.is_finite() && value > EPS * 10.)
            && (1..=16).contains(&self.pocket_count)
            && [self.screw_length, self.screw_head]
                .into_iter().all(|value| value.is_finite() && value > EPS * 10.)
            && self.screw_end_distance.is_finite() && self.screw_end_distance >= 0.
            && (2..=16).contains(&self.fingers)
            && (1..=16).contains(&self.dovetails)
            && self.dovetail_width.is_none_or(|width| width.is_finite() && width > 0.)
            && self.dovetail_length.is_none_or(|length| length.is_finite() && length > EPS)
            && self.dovetail_pin_width.is_finite()
            && self.dovetail_pin_width > 0.
            && self.taper_degrees.is_finite()
            && (1. ..=30.).contains(&self.taper_degrees)
            && self.clearance.is_finite()
            && (0. ..=0.01).contains(&self.clearance)
    }
}

fn board(model: &Model, id: u64, frame: JoineryFrame) -> Result<(DVec3, DVec3), &'static str> {
    let object = model
        .objects
        .get(&id)
        .ok_or(tr!("core.joinery.choose_two_groups_or_components"))?;
    if object
        .entities
        .iter()
        .any(|id| !model.edges.contains_key(id) && !model.faces.contains_key(id))
    {
        return Err(
            tr!("core.joinery.each_part_must_contain_only_board_geometry_select"),
        );
    }
    let (lo, hi) = frame.bounds(model, id).ok_or(tr!("core.joinery.the_board_has_no_geometry"))?;
    if !lo.is_finite() || !hi.is_finite() || (hi - lo).min_element() <= EPS * 10. {
        return Err(tr!("core.joinery.boards_must_have_finite_positive_dimensions"));
    }
    Ok((lo, hi))
}

/// Convex eight-corner prism, with winding determined in world coordinates.
fn prism(points: [DVec3; 8], frame: Frame) -> Result<Vec<Polygon>, &'static str> {
    let center = points.iter().copied().sum::<DVec3>() / 8.;
    [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ]
    .into_iter()
    .map(|ring| {
        let mut p = Polygon::new(
            ring.map(|i| frame.local(points[i])).to_vec(),
            None,
            frame.epsilon,
        )
        .ok_or(tr!("core.joinery.joint_details_are_too_small_for_the_model"))?;
        if p.normal
            .dot(frame.local(points[ring[0]]) - frame.local(center))
            < 0.
        {
            p.flip();
        }
        Ok(p)
    })
    .collect()
}
fn box_points(lo: DVec3, hi: DVec3) -> [DVec3; 8] {
    [
        DVec3::new(lo.x, lo.y, lo.z),
        DVec3::new(hi.x, lo.y, lo.z),
        DVec3::new(hi.x, hi.y, lo.z),
        DVec3::new(lo.x, hi.y, lo.z),
        DVec3::new(lo.x, lo.y, hi.z),
        DVec3::new(hi.x, lo.y, hi.z),
        DVec3::new(hi.x, hi.y, hi.z),
        DVec3::new(lo.x, hi.y, hi.z),
    ]
}
// The tail/tenon needs a shoulder on its own board. The receiver can
// continue along a different axis, as in a cabinet corner or a T joint.
fn joint_direction(a: (DVec3, DVec3), b: (DVec3, DVec3), lo: DVec3, hi: DVec3, d: usize) -> Option<bool> {
    let lower = lo[d] - a.0[d] > EPS;
    let upper = a.1[d] - hi[d] > EPS;
    let receiver_stock = (0..3).any(|axis| lo[axis] - b.0[axis] > EPS || b.1[axis] - hi[axis] > EPS);
    if (!lower && !upper) || !receiver_stock { return None; }
    Some(lower && (!upper || a.0[d] + a.1[d] < b.0[d] + b.1[d]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoineryOverlap {
    pub frame: JoineryFrame,
    pub bounds: (DVec3, DVec3),
}

/// Geometry-only orientation measurements. No camera or profile settings are
/// retained, and no CSG is needed when querying a different pocket dimension.
#[derive(Clone, Copy)]
pub struct JoineryOptions {
    geometry: JoineryOverlap,
    bounds: [(DVec3, DVec3); 2],
    tee: Option<TeeContact>,
    contact_axis: Option<usize>,
}
impl JoineryOptions {
    pub fn forward(&self, axis: usize) -> bool {
        if let Some(tee) = self.tee.filter(|tee| tee.axis == axis) {
            return tee.forward;
        }
        let [a,b] = self.bounds;
        let (lo,hi) = self.geometry.bounds;
        joint_direction(a,b,lo,hi,axis).unwrap_or(a.0[axis]+a.1[axis] <= b.0[axis]+b.1[axis])
    }
    pub fn requires_swapped_boards(&self, kind: JointKind) -> bool {
        if kind == JointKind::PocketScrew && let Some(depth) = self.contact_axis {
            // The entry face must be broad and perpendicular to the seam.
            // At a shelf-to-side joint only the shelf can carry the pocket.
            let can_enter = self.bounds.map(|(lo, hi)| {
                let size = hi - lo;
                (0..3).any(|i| i != depth && size[i] <= size.min_element() + EPS)
            });
            return can_enter == [false, true];
        }
        // Insertion profiles must follow the stem into the crossbar.
        self.tee.is_some_and(|tee| tee.stem != 0)
            && matches!(kind, JointKind::MortiseTenon | JointKind::Dovetail | JointKind::TongueGroove)
    }

    pub fn validate_contact(&self, settings: &JointSettings) -> Result<(), &'static str> {
        if let Some(axis) = self.contact_axis {
            if !settings.kind.supports_face_contact() {
                return Err(tr!("core.joinery.position_the_boards_with_a_shared_volume_their"));
            }
            if self.requires_swapped_boards(settings.kind) {
                return Err(tr!("joinery.swap_first_and_second_boards"));
            }
            if settings.depth_axis != axis {
                return Err(tr!("joinery.no_supported_orientation"));
            }
        } else if self.requires_swapped_boards(settings.kind) {
            return Err(tr!("joinery.tee_swap_boards"));
        }
        if let Some(tee) = self.tee
            && !matches!(settings.kind, JointKind::HalfLap | JointKind::Rabbet)
            && settings.depth_axis != tee.axis
        {
            return Err(tr!("joinery.tee_depth_axis"));
        }
        let (depth, width) = (settings.depth_axis, settings.width_axis);
        if settings.kind == JointKind::PocketScrew && depth < 3 && width < 3 && depth != width {
            // The third axis is normal to the drill entry face. Use the
            // first board's thickness so the stepped hole enters its wide face.
            let (lo, hi) = self.bounds[0];
            let size = hi - lo;
            if size[3 - depth - width] > size.min_element() + EPS {
                return Err(tr!("joinery.pocket_screw_broad_face"));
            }
        }
        Ok(())
    }
    pub fn board_bounds(&self) -> [(DVec3,DVec3);2] { self.bounds }
    pub fn overlap(&self) -> JoineryOverlap { self.geometry }
    pub fn has_face_contact(&self) -> bool { self.contact_axis.is_some() }

    /// Loose stock and hardware for an already validated cut. This model is
    /// for inspection only and is separate from the machined board geometry.
    pub fn connecting_parts(&self, detail: &Model, settings: &JointSettings) -> Result<Model, &'static str> {
        let mut parts = Model::default();
        let pegged = settings.kind == JointKind::MortiseTenon && settings.pegged;
        if !settings.valid() || self.validate_contact(settings).is_err()
            || !(pegged || matches!(settings.kind, JointKind::Biscuit | JointKind::Domino
                | JointKind::Dowel | JointKind::LooseTongue | JointKind::PocketScrew | JointKind::Screw))
        {
            return Ok(parts);
        }
        let frame = Frame::new(&[detail])?;
        let polygons = if pegged {
            vec![self.peg(settings, frame, false)?]
        } else {
            slots::loose_connectors(*self, frame, settings)?
        };
        let color = if matches!(settings.kind, JointKind::PocketScrew | JointKind::Screw) { [159, 168, 177] } else { [180, 135, 86] };
        for mut part in polygons {
            for face in &mut part { face.color = Some(color); }
            solids::output(&mut parts, part, frame, settings.kind.label(), false, true)?;
        }
        Ok(parts)
    }

    fn peg(&self, settings: &JointSettings, frame: Frame, drill: bool) -> Result<Vec<Polygon>, &'static str> {
        let (lo, hi) = self.geometry.bounds;
        let size = hi - lo;
        let (d, u) = (settings.depth_axis, settings.width_axis);
        let v = 3 - d - u;
        let length = settings.tenon_length.unwrap_or(size[d]);
        let radius = PEG_DIAMETER * 0.5;
        let usable = length - if settings.mitred { size[u] * settings.width_ratio } else { 0. };
        if usable <= 2. * radius || size[v] * settings.height_ratio <= 2. * radius {
            return Err(tr!("joinery.peg_exceeds"));
        }
        let mut center = (lo + hi) * 0.5;
        center[d] = if self.forward(d) { lo[d] + usable * 0.5 } else { hi[d] - usable * 0.5 };
        center[v] = lo[v] + size[v] * ((1. - settings.height_ratio) * settings.shoulder_balance + settings.height_ratio * 0.5);
        let ring: Vec<_> = (0..24).map(|i| {
            let angle = std::f64::consts::TAU * i as f64 / 24.;
            let mut p = center;
            p[d] += radius * angle.cos();
            p[v] += radius * angle.sin();
            p
        }).collect();
        let [a, b] = self.bounds;
        let (start, end) = if drill {
            (a.0[u].min(b.0[u]) - radius, a.1[u].max(b.1[u]) + radius)
        } else {
            (b.0[u], b.1[u])
        };
        slots::extrusion(&ring, u, start, end, self.geometry.frame, frame)
    }

    pub fn supported_axes(&self, settings: &JointSettings) -> Vec<(usize, usize)> {
        let (lo, hi) = self.geometry.bounds;
        let size = hi - lo;
        let mut supported = Vec::new();
        for d in 0..3 {
            for u in 0..3 {
                if u == d { continue; }
                let v = 3 - d - u;
                let mut candidate = settings.clone();
                candidate.depth_axis = d;
                candidate.width_axis = u;
                if !candidate.valid() || settings.clearance * 2. >= size[u].min(size[v]) * 0.1 { continue; }
                if self.validate_contact(&candidate).is_err() { continue; }
                if settings.kind.uses_pockets() && !slots::fits_bounds(*self, &candidate) { continue; }
                if settings.kind == JointKind::Dovetail {
                    let Some((_, width)) = settings.dovetail_layout(size[u]) else { continue; };
                    let length = settings.dovetail_length.unwrap_or(size[d]);
                    if length > size[d] + EPS
                        || length.min(size[d]) * settings.taper_degrees.to_radians().tan() * 2. >= width - EPS
                    { continue; }
                }
                supported.push((d, u));
            }
        }
        supported
    }
}

struct JointStock {
    geometry: JoineryOverlap,
    frame: Frame,
    bounds: [(DVec3, DVec3); 2],
    solids: [Vec<Polygon>; 2],
    overlap: Vec<Polygon>,
    tee: Option<TeeContact>,
    contact_axis: Option<usize>,
}
impl JointStock {
    fn options(&self) -> JoineryOptions {
        JoineryOptions {
            geometry: self.geometry, bounds: self.bounds, tee: self.tee, contact_axis: self.contact_axis,
        }
    }

    fn new(model: &Model, members: [u64; 2]) -> Result<Self, &'static str> {
        if members[0] == members[1] { return Err(tr!("core.joinery.choose_two_different_boards")); }
        let axes = model.joinery_frame(members[0])?;
        let bounds = [board(model, members[0], axes)?, board(model, members[1], axes)?];
        let [a, b] = bounds;
        let (mut lo, mut hi) = (a.0.max(b.0), a.1.min(b.1));
        let span = hi - lo;
        let rectangular = || members.into_iter().zip(bounds).all(|(id, bounds)| {
            extension::rectangular_faces(model, id, axes, bounds).is_some()
        });
        let contact = (0..3).find(|&axis| {
            span[axis].abs() <= EPS && (0..3).all(|i| i == axis || span[i] > EPS * 10.)
        }).filter(|_| rectangular())
            .map(|axis| (axis, (lo[axis] + hi[axis]) * 0.5))
            .or_else(|| extension::flush_seam(model, members, axes, bounds));
        let no_overlap = tr!("core.joinery.position_the_boards_with_a_shared_volume_their");
        if contact.is_none() && span.min_element() <= EPS * 10. {
            return Err(no_overlap);
        }
        let copies = members.map(|id| model.copy_entities(&BTreeSet::from([id])));
        let frame = Frame::new(&[&copies[0], &copies[1]])?;
        let solids = [solids::import(&copies[0], frame)?, solids::import(&copies[1], frame)?];
        if solids.iter().any(|solid| !csg::volume(solid).is_finite() || csg::volume(solid).abs() <= frame.epsilon.powi(3)) {
            return Err(tr!("core.joinery.choose_boards_with_positive_solid_volume"));
        }
        // Opposing faces of rectangular stock share a plane with area, even
        // when the solids have no intersection to partition.
        if let Some((axis, seam)) = contact {
            lo[axis] = seam;
            hi[axis] = seam;
            let geometry = JoineryOverlap { frame: axes, bounds: (lo, hi) };
            return Ok(Self {
                geometry, frame, bounds, solids, overlap: Vec::new(), tee: None,
                contact_axis: Some(axis),
            });
        }
        let overlap = csg::apply(solids[0].clone(), solids[1].clone(), Boolean::Intersect, frame.epsilon)?;
        let mut points = overlap.iter().flat_map(|polygon| &polygon.vertices)
            .map(|p| axes.local(frame.world(*p)));
        let first = points.next().ok_or(no_overlap)?;
        let (lo, hi) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        if (hi - lo).min_element() <= EPS * 10. || csg::volume(&overlap).abs() <= frame.epsilon.powi(3) * 8. {
            return Err(no_overlap);
        }
        let geometry = JoineryOverlap { frame: axes, bounds: (lo, hi) };
        let tee = TeeContact::from_bounds(geometry, bounds).filter(|_| rectangular());
        Ok(Self { geometry, frame, bounds, solids, overlap, tee, contact_axis: None })
    }
}

impl Model {
    /// Complete contours of material removed from one source board. Edges on
    /// the original stock rim can disappear from the retained solid entirely,
    /// but still belong to the closed cut outline shown by the viewport.
    pub fn joinery_cut_edges(
        &self,
        evaluated: &Model,
        member: u64,
    ) -> Result<Vec<[DVec3; 2]>, &'static str> {
        let roots = BTreeSet::from([member]);
        let stock = self.copy_entities(&roots);
        let retained = evaluated.copy_entities(&roots);
        let frame = Frame::new(&[&stock, &retained])?;
        let removed = csg::apply(
            solids::import(&stock, frame)?,
            solids::import(&retained, frame)?,
            Boolean::Difference,
            frame.epsilon,
        )?;
        if removed.is_empty() {
            return Ok(Vec::new());
        }
        let mut cut = Model::default();
        solids::output(&mut cut, removed, frame, tr!("core.joinery.joint_cut"), false, true)?;
        Ok(cut
            .edges
            .values()
            .map(|edge| {
                let (a, b) = cut.points(edge);
                [a, b]
            })
            .collect())
    }

    /// Build a small, capped inspection snapshot of already machined boards.
    /// The clips are local to this view. Source geometry and relations survive
    /// unchanged. The renderer retains this snapshot across camera motion.
    pub fn joint_detail(&self, boards: &BTreeSet<u64>, overlap: JoineryOverlap) -> Result<Model, &'static str> {
        let mut detail = self.copy_entities(boards);
        let (a,b) = overlap.bounds;
        let extent = (b-a).length() * 1.35;
        let center = (a+b)*0.5;
        let corners = box_points(center-DVec3::splat(extent),center+DVec3::splat(extent));
        for &id in boards {
            let board = self.copy_entities(&[id].into_iter().collect());
            let frame = Frame::new(&[&board])?;
            let block = prism(corners.map(|p|overlap.frame.world(p)),frame)?;
            let clipped = csg::apply(solids::import(&board,frame)?,block,Boolean::Intersect,frame.epsilon)?;
            let mut cut = Model { next_id: detail.next_id, ..Default::default() };
            let temp = solids::output(&mut cut,clipped,frame,tr!("core.joinery.joint_result"),false,true)?
                .ok_or(tr!("core.joinery.cannot_read_joint_result"))?;
            let contents = cut.object_contents(temp).ok_or(tr!("core.joinery.cannot_read_joint_result"))?;
            detail.replace_contents(id,&contents)?;
        }
        Ok(detail)
    }

    /// Smooth cut walls and inserts in an inspection snapshot. Keep cut rims
    /// and creases available for viewport outlines.
    pub fn finish_joint_detail(
        &mut self,
        stock: &Model,
        members: [u64; 2],
        overlap: JoineryOverlap,
        connectors: &BTreeSet<u64>,
    ) {
        let (lo, hi) = overlap.bounds;
        let center = (lo + hi) * 0.5;
        let extent = (hi - lo).length() * 1.35;
        let planes: BTreeMap<_, _> = self.faces.values().filter_map(|face| {
            crate::faces::plane(self, &face.vertices).map(|plane| (face.id, plane))
        }).collect();
        let mut faces: BTreeSet<_> = connectors.iter().copied()
            .filter(|id| self.faces.contains_key(id)).collect();
        for member in members {
            let ids = BTreeSet::from([member]);
            let source_planes: Vec<_> = stock.expand_entities(&ids).into_iter()
                .filter_map(|id| stock.faces.get(&id))
                .filter_map(|face| crate::faces::plane(stock, &face.vertices))
                .collect();
            for id in self.expand_entities(&ids) {
                let Some(plane) = planes.get(&id) else { continue; };
                let stock_face = source_planes.iter().any(|source| {
                    plane.normal.dot(source.normal).abs() > 1. - EPS
                        && (plane.origin - source.origin).dot(source.normal).abs() < EPS * 10.
                });
                let local_normal = overlap.frame.local(plane.normal);
                let position = overlap.frame.local(plane.origin) - center;
                let crop_cap = (0..3).any(|axis| local_normal[axis].abs() > 1. - EPS
                    && (position[axis].abs() - extent).abs() < EPS * 10.);
                if !stock_face && !crop_cap { faces.insert(id); }
            }
        }
        let normals = faces.iter()
            .filter_map(|&id| planes.get(&id).map(|plane| (id, plane.normal)))
            .collect();
        let smooth_threshold = 30_f64.to_radians().cos();
        let smooth = crate::router::smooth_surface_normals(self, &normals, &faces, smooth_threshold);
        let mut borders = BTreeMap::<_, Vec<_>>::new();
        for face in self.faces.values() {
            for ring in std::iter::once(&face.vertices).chain(&face.holes) {
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    borders.entry((a.min(b), a.max(b))).or_default().push(face.id);
                }
            }
        }
        let appearance = &mut self.routing_appearance;
        for edge in self.edges.values() {
            let Some(neighbors) = borders.get(&(edge.a.min(edge.b), edge.a.max(edge.b))) else { continue; };
            if !neighbors.iter().any(|id| faces.contains(id)) { continue; }
            appearance.edges.insert(edge.id);
            appearance.sharp_edges.remove(&edge.id);
            appearance.smooth_edges.remove(&edge.id);
            if connectors.contains(&edge.id) { continue; }

            // Keep the cut's rim on the stock and creases inside the cut.
            // Shallow seams between cut facets are part of the smooth surface.
            let sharp = match neighbors.as_slice() {
                [first, second] => planes.get(first).zip(planes.get(second)).is_none_or(|(a, b)| {
                    let threshold = if faces.contains(first) && faces.contains(second) {
                        smooth_threshold
                    } else {
                        1. - EPS
                    };
                    a.normal.dot(b.normal).abs() < threshold
                }),
                _ => true,
            };
            if sharp {
                appearance.sharp_edges.insert(edge.id);
            }
        }
        self.routing_appearance.faces.extend(faces);
        self.routing_appearance.normals.extend(smooth);
    }

    /// Axis pairs that can cut the selected stock with the current profile.
    pub fn supported_joinery_axes(&self, members: [u64; 2], settings: &JointSettings) -> Vec<(usize, usize)> {
        self.joinery_options(members, settings).1
    }

    /// Measure the overlap or face contact for the selected joint kind.
    pub fn joinery_options(&self, members: [u64; 2], settings: &JointSettings)
        -> (Option<JoineryOverlap>, Vec<(usize, usize)>)
    {
        let Ok(prepared) = self.prepare_joinery(members) else { return (None, Vec::new()); };
        if prepared.has_face_contact() && !settings.kind.supports_face_contact() {
            return (None, Vec::new());
        }
        (Some(prepared.overlap()), prepared.supported_axes(settings))
    }
    /// Validate/import stock and measure its contact once. The editor may reuse
    /// these measurements while dimensions and profile choices change.
    pub fn prepare_joinery(&self, members: [u64; 2]) -> Result<JoineryOptions, &'static str> {
        let stock = JointStock::new(self, members)?;
        Ok(stock.options())
    }
    /// Apply a relation to a disposable evaluated model. Original board bounds
    /// always come from stock, allowing multiple joints to affect the same board.
    pub(crate) fn cut_joint(
        &mut self,
        members: [u64; 2],
        settings: &JointSettings,
        stock: &Model,
    ) -> Result<(), &'static str> {
        if !settings.valid() || members[0] == members[1] {
            return Err(tr!("core.joinery.invalid_wood_joint_settings_or_pair_of_boards"));
        }
        let source = stock;
        let stock = JointStock::new(source, members)?;
        let options = stock.options();
        options.validate_contact(settings)?;
        let stock_frame = stock.geometry.frame;
        let (lo, hi) = stock.geometry.bounds;
        let [a, b] = stock.bounds;
        let size = hi - lo;
        let (d, u) = (settings.depth_axis, settings.width_axis);
        let v = 3 - d - u;
        let forward = options.forward(d);
        if settings.clearance * 2. >= size[u].min(size[v]) * 0.1 {
            return Err(tr!("core.joinery.clearance_is_too_large_for_this_joint"));
        }
        let copies = members.map(|id| self.copy_entities(&BTreeSet::from([id])));
        let frame = stock.frame;
        let mut solids = [
            solids::import(&copies[0], frame)?,
            solids::import(&copies[1], frame)?,
        ];
        let overlap = stock.overlap.clone();
        if settings.kind.uses_pockets() {
            solids = slots::cut(&stock, settings, solids)?;
        } else {
            let mut profiles = Vec::new();
            let mut pockets = Vec::new();
            let dovetail = if settings.kind == JointKind::Dovetail {
                let (count, width) = settings.dovetail_layout(size[u])
                    .ok_or(tr!("core.joinery.choose_a_tail_width_that_fits_the_overlap"))?;
                let length = settings.dovetail_length.unwrap_or(size[d]);
                if length > size[d] + EPS {
                    return Err(tr!("joinery.tail_length_exceeds_overlap"));
                }
                Some((count, width, length.min(size[d])))
            } else { None };
            let count = if settings.kind == JointKind::Finger {
                settings.fingers * 2
            } else if let Some((count, _, _)) = dovetail {
                count
            } else {
                1
            };
            for i in 0..count {
                if settings.kind == JointKind::Finger && i % 2 == 1 {
                    continue;
                }
                let (mut l, mut h) = (lo, hi);
                match settings.kind {
                    JointKind::MortiseTenon | JointKind::TongueGroove | JointKind::Dovetail => {
                        let slot_width = size[u] / count as f64;
                        let tail_width = dovetail.map_or(slot_width * settings.width_ratio, |(_, width, _)| width);
                        let margin = (slot_width - tail_width) * 0.5;
                        l[u] = lo[u] + slot_width * i as f64 + margin;
                        h[u] = lo[u] + slot_width * (i + 1) as f64 - margin;
                        if let Some((_, _, length)) = dovetail {
                            if forward { h[d] = lo[d] + length; } else { l[d] = hi[d] - length; }
                        }
                        if settings.kind == JointKind::MortiseTenon {
                            let shoulders = size[v] * (1. - settings.height_ratio);
                            l[v] += shoulders * settings.shoulder_balance;
                            h[v] -= shoulders * (1. - settings.shoulder_balance);
                            let length = settings.tenon_length.unwrap_or(size[d]);
                            let available = if forward { b.1[d] - lo[d] } else { hi[d] - b.0[d] };
                            if length > size[d] + EPS || length + settings.mortise_extra_depth > available + EPS {
                                return Err(tr!("joinery.depth_exceeds"));
                            }
                            if forward { h[d] = l[d] + length; } else { l[d] = h[d] - length; }
                            if settings.haunched && hi[v] - h[v] > EPS {
                                let (mut hl, mut hh) = (l, h);
                                hl[v] = h[v];
                                hh[v] = hi[v];
                                if forward { hh[d] = hl[d] + length / 3.; } else { hl[d] = hh[d] - length / 3.; }
                                profiles.push(prism(box_points(hl, hh).map(|p| stock_frame.world(p)), frame)?);
                                for axis in [u,v] { hl[axis] -= settings.clearance; hh[axis] += settings.clearance; }
                                pockets.push(prism(box_points(hl, hh).map(|p| stock_frame.world(p)), frame)?);
                            }
                        }
                    }
                    JointKind::HalfLap => {
                        h[v] = lo[v] + size[v] * 0.5;
                    }
                    JointKind::Rabbet => {
                        h[u] = lo[u] + size[u] * settings.width_ratio;
                    }
                    JointKind::Screw | JointKind::PocketScrew | JointKind::Dowel | JointKind::Biscuit | JointKind::Domino | JointKind::Groove | JointKind::LooseTongue => unreachable!(),
                    JointKind::Finger => {
                        l[u] = lo[u] + size[u] * i as f64 / count as f64;
                        h[u] = lo[u] + size[u] * (i + 1) as f64 / count as f64;
                    }
                }
                let mut points = box_points(l, h);
                if let Some((_, _, length)) = dovetail {
                    let taper = length * settings.taper_degrees.to_radians().tan();
                    if taper * 2. >= h[u] - l[u] - EPS {
                        return Err(tr!("core.joinery.dovetail_angle_or_depth_leaves_no_material_at"));
                    }
                    // A narrow neck at the first board's shoulder, widening into B.
                    for p in &mut points {
                        let neck = if forward {
                            (p[d] - lo[d]).abs() < EPS
                        } else {
                            (p[d] - hi[d]).abs() < EPS
                        };
                        if neck {
                            p[u] += if (p[u] - l[u]).abs() < EPS {
                                taper
                            } else {
                                -taper
                            };
                        }
                    }
                }
                let tip = if forward { h[d] } else { l[d] };
                let distal = points.map(|p| (p[d] - tip).abs() < EPS);
                if settings.kind == JointKind::MortiseTenon && settings.mitred {
                    let bevel = h[u] - l[u];
                    if bevel >= h[d] - l[d] - EPS { return Err(tr!("joinery.mitre_exceeds")); }
                    for (p, far) in points.iter_mut().zip(distal) {
                        if far && (p[u] - if settings.reverse_mitre { l[u] } else { h[u] }).abs() < EPS { p[d] += if forward { -bevel } else { bevel }; }
                    }
                }
                profiles.push(prism(points.map(|p| stock_frame.world(p)), frame)?);
                // Grow the receiver cut only laterally; clip it to its stock by CSG.
                let center = (l + h) * 0.5;
                for p in &mut points {
                    for axis in [u, v] {
                        p[axis] += if p[axis] < center[axis] {
                            -settings.clearance
                        } else {
                            settings.clearance
                        };
                    }
                }
                if settings.kind == JointKind::MortiseTenon {
                    for (p, far) in points.iter_mut().zip(distal) {
                        if far { p[d] += if forward { settings.mortise_extra_depth } else { -settings.mortise_extra_depth }; }
                    }
                }
                pockets.push(prism(points.map(|p| stock_frame.world(p)), frame)?);
            }
            let mut waste = overlap.clone();
            for profile in profiles {
                waste = csg::apply(waste, profile, Boolean::Difference, frame.epsilon)?;
            }
            let overlap_volume = csg::volume(&overlap).abs();
            let waste_volume = csg::volume(&waste).abs();
            let minimum = (overlap_volume * 1e-9).max(frame.epsilon.powi(3) * 8.);
            if waste_volume <= minimum || overlap_volume - waste_volume <= minimum {
                return Err(tr!("core.joinery.the_profile_does_not_divide_the_shared_material"));
            }
            solids[0] = csg::apply(solids[0].clone(), waste, Boolean::Difference, frame.epsilon)?;
            // Clip receiving pockets to the first board's stock, including a small
            // lateral allowance. An angled overlap's bounding box is not material.
            let envelope = stock.solids[0].iter().map(|polygon| {
                let center = (a.0 + a.1) * 0.5;
                let mut scale = DVec3::ONE;
                for axis in [u, v] { scale[axis] += 2. * settings.clearance / (a.1[axis] - a.0[axis]); }
                let extra = if settings.kind == JointKind::MortiseTenon { settings.mortise_extra_depth } else {0.};
                scale[d] += extra / (a.1[d]-a.0[d]);
                let mut shift = DVec3::ZERO;
                shift[d] = if forward {extra*0.5} else {-extra*0.5};
                Polygon::new(polygon.vertices.iter().map(|p| {
                    let local = stock_frame.local(frame.world(*p));
                    frame.local(stock_frame.world(center + (local - center) * scale + shift))
                }).collect(), polygon.color, frame.epsilon).ok_or(tr!("core.joinery.the_clearance_is_too_small_for_the_model"))
            }).collect::<Result<Vec<_>, _>>()?;
            let envelope = if settings.clearance > 0. {
                csg::apply(envelope, stock.solids[0].clone(), Boolean::Union, frame.epsilon)?
            } else { envelope };
            for pocket in pockets {
                let pocket = csg::apply(pocket, envelope.clone(), Boolean::Intersect, frame.epsilon)?;
                solids[1] = csg::apply(
                    solids[1].clone(),
                    pocket,
                    Boolean::Difference,
                    frame.epsilon,
                )?;
            }
        }
        if settings.kind == JointKind::MortiseTenon && settings.pegged {
            let drill = options.peg(settings, frame, true)?;
            for solid in &mut solids {
                *solid = csg::apply(std::mem::take(solid), drill.clone(), Boolean::Difference, frame.epsilon)?;
            }
        }
        // Flush stock has no overlapping end to trim back.
        if let Some(index) = settings.trim.member() && !options.has_face_contact() {
            solids[index] = trim_excess(source, members, index, settings,
                &stock.solids[1 - index], &overlap, solids[index].clone(), frame)?;
        }
        // Output and validate both members before replacing any live document
        // data. The volume check reads each board back as it will be saved.
        let mut next = self.clone();
        for (id, polygons) in members.into_iter().zip(solids) {
            let temp = solids::output(&mut next, polygons, frame, tr!("core.joinery.joint_result"), false, true)?
                .ok_or(tr!("core.joinery.the_joint_would_remove_an_entire_board"))?;
            let mut contents = next
                .object_contents(temp)
                .ok_or(tr!("core.joinery.cannot_read_joint_result"))?;
            if !self.wood_glue.is_empty() {
                let result_faces: Vec<_> = contents.faces.keys().copied().collect();
                let source_faces = self.expand_entities(&BTreeSet::from([id]));
                contents.transfer_glue_from(self, &source_faces, result_faces);
            }
            next.objects.remove(&temp);
            next.replace_contents(id, &contents)?;
            next.copy_entities(&BTreeSet::from([id])).solid_volume(id)?;
            let object = next.objects.get_mut(&id).unwrap();
            if matches!(object.kind, ObjectKind::Component { .. }) {
                object.kind = ObjectKind::Component {
                    definition: uuid::Uuid::new_v4(),
                };
                object.definition_entities = object.entities.iter().map(|id| (*id, *id)).collect();
            }
        }
        // Only the derived instances change. Refresh ancestor mappings without
        // propagating a cut into unconnected copies of a source component.
        let mut ancestors = BTreeSet::new();
        for member in members {
            let mut parent = next.parent(member);
            while let Some(id) = parent {
                ancestors.insert(id);
                parent = next.parent(id);
            }
        }
        for id in ancestors {
            let geometry = next
                .expand_entities(&next.objects[&id].entities)
                .into_iter()
                .filter(|id| !next.objects.contains_key(id))
                .map(|id| (id, id))
                .collect();
            let object = next.objects.get_mut(&id).unwrap();
            if matches!(object.kind, ObjectKind::Component { .. }) {
                object.kind = ObjectKind::Component {
                    definition: uuid::Uuid::new_v4(),
                };
                object.definition_entities = geometry;
            }
        }
        // Geometry replacement invalidates saved entry-face IDs. Re-evaluate the
        // existing hardware against the new surfaces without deleting relations.
        for connection in next.connections.values_mut() {
            if connection.members.iter().any(|id| members.contains(id)) {
                connection.entry_face = None;
            }
        }

        next.validate()
            .map_err(|_| tr!("core.joinery.the_joint_cannot_be_represented_as_valid_solid"))?;
        *self = next;
        Ok(())
    }
}

/// Derived geometry is deliberately absent from saved projects and history.
/// Invalid or separated pairs retain their source boards and their relation, so
/// bringing them back into a usable position reactivates the joint automatically.
pub struct GeometryEvaluation {
    pub model: Model,
    pub errors: Vec<(u64, String)>,
}

impl GeometryEvaluation {
    /// Reuse the assembly when pulling loose geometry (None) or a freestanding
    /// root group. Edits inside components and on joined boards need normal evaluation.
    pub fn update_pull_preview(&mut self, before: &Model, after: &Model, group: Option<u64>) -> bool {
        if before.edit_context.is_some() || after.edit_context.is_some()
            || !before.routes.is_empty() || !self.errors.is_empty()
            || machining_base(before.next_id) != machining_base(after.next_id)
            || self.model.next_id < machining_base(after.next_id)
        {
            return false;
        }
        if let Some(id) = group
            && (before.parent(id).is_some() || after.parent(id).is_some()
                || before.objects.get(&id).is_none_or(|o| o.kind != crate::ObjectKind::Group)
                || before.connections.values().any(|c| c.members.contains(&id)))
        {
            return false;
        }
        crate::history::ModelChange::between(before, after)
            .apply_pull_geometry(before, after, &mut self.model, group)
    }
}

/// Reuse each cut while its stock, incoming machined boards and allocation
/// preconditions remain unchanged. Checked deltas preserve unrelated edits and
/// naturally invalidate downstream cuts that share a changed board.
#[derive(Default)]
pub struct EvaluationCache {
    cuts: std::collections::BTreeMap<u64, CachedCut>,
    #[cfg(test)]
    evaluations: usize,
}

struct CachedCut {
    start: u64,
    members: [u64; 2],
    settings: JointSettings,
    stock: BoardSnapshot,
    input: BoardSnapshot,
    change: crate::history::ModelChange,
    error: Option<String>,
}

/// Small source keys for machining and guide caches. Unlike copy_entities,
/// constructing a key never clones unrelated objects or their preferences.
#[derive(PartialEq)]
pub struct BoardSnapshot {
    vertices: Vec<crate::Vertex>,
    edges: Vec<crate::Edge>,
    faces: Vec<crate::Face>,
    objects: Vec<crate::Object>,
    colors: Vec<(u64, [u8; 3])>,
    glue: Vec<(u64, crate::wood_glue::Coverage)>,
    connections: Vec<(u64, crate::connections::Connection)>,
    hidden: Vec<u64>,
    locked: Vec<u64>,
    tags: Vec<(u64, u64)>,
}

impl BoardSnapshot {
    pub fn new(model: &Model, members: [u64; 2]) -> Self {
        let mut ids = model.expand_entities(&BTreeSet::from(members));
        ids.extend(model.boundary_edges(&ids));
        let edges: Vec<_> = ids.iter().filter_map(|id| model.edges.get(id).cloned()).collect();
        let vertices: BTreeSet<_> = edges.iter().flat_map(|edge| [edge.a, edge.b]).collect();
        Self {
            vertices: vertices.iter().filter_map(|id| model.vertices.get(id).cloned()).collect(),
            edges,
            faces: ids.iter().filter_map(|id| model.faces.get(id).cloned()).collect(),
            objects: ids.iter().filter_map(|id| model.objects.get(id).cloned()).collect(),
            colors: ids.iter().filter_map(|id| model.face_colors.get(id).map(|color| (*id, *color))).collect(),
            glue: ids.iter().filter_map(|id| model.wood_glue.get(id).map(|coverage| (*id, coverage.clone()))).collect(),
            connections: model.connections.iter().filter(|(_, c)| c.members.iter().any(|id| ids.contains(id)))
                .map(|(id, c)| (*id, c.clone())).collect(),
            hidden: model.hidden.intersection(&ids).copied().collect(),
            locked: model.locked.intersection(&ids).copied().collect(),
            tags: ids.iter().filter_map(|id| model.entity_tags.get(id).map(|tag| (*id, *tag))).collect(),
        }
    }

    pub fn same_geometry(&self, other: &Self) -> bool {
        self.vertices == other.vertices && self.edges == other.edges
            && self.faces == other.faces && self.objects == other.objects
    }

}

// Leave room for new source geometry before the first derived vertex. Drawing
// and extruding unrelated parts must not renumber every machined board. Once
// the source grows past the boundary, move the ranges and invalidate the cuts.
fn machining_base(next_id: u64) -> u64 {
    next_id.checked_next_multiple_of(65_536)
        .filter(|base| *base <= u64::MAX - 4_000_000)
        .unwrap_or(next_id)
}

impl EvaluationCache {
    pub fn evaluate(&mut self, source: &Model) -> GeometryEvaluation {
        self.evaluate_view(source, source)
    }

    /// Evaluate the view's active joints while keeping the saved joints' cache
    /// entries and ID ranges available when leaving an editing scope.
    pub fn evaluate_view(&mut self, source: &Model, view: &Model) -> GeometryEvaluation {
        use crate::connections::ConnectionOperation;
        self.cuts.retain(|id, _| source.connections.get(id)
            .is_some_and(|c| matches!(c.operation, ConnectionOperation::Joinery(_))));
        // Derived IDs are not saved. Give independent cuts stable disjoint
        // allocation ranges so a changed upstream cut cannot invalidate every
        // later cached cut merely by allocating a different number of faces.
        const STRIDE: u64 = 2_000_000;
        let base = machining_base(source.next_id.max(view.next_id));
        let count = self.cuts.len().max(source.connections.len()) as u64;
        if count.checked_add(2).and_then(|n| n.checked_mul(STRIDE))
            .and_then(|n| base.checked_add(n)).is_none()
        { return view.evaluate_joinery(); }
        let mut model = view.clone();
        model.routes.clear();
        let context = model.edit_context.take();
        let mut errors = Vec::new();
        let mut slot = 0;
        for (&id, connection) in &source.connections {
            let ConnectionOperation::Joinery(settings) = &connection.operation else { continue };
            let start = base + slot * STRIDE;
            slot += 1;
            if !view.connections.contains_key(&id) { continue; }
            model.next_id = start;
            let stock = BoardSnapshot::new(view, connection.members);
            let input = BoardSnapshot::new(&model, connection.members);
            if let Some(cut) = self.cuts.get(&id) {
                if cut.start == start && cut.members == connection.members && cut.settings == *settings
                    && cut.stock == stock && cut.input == input
                    && cut.change.apply_checked(&mut model, true)
                {
                    if let Some(error) = &cut.error { errors.push((id, error.clone())); }
                    continue;
                }
            }
            let before = model.clone();
            let result = model.cut_joint(connection.members, settings, view);
            let error = result.err().map(str::to_owned);
            if model.next_id >= start + STRIDE {
                self.cuts.clear();
                return view.evaluate_joinery();
            }
            if let Some(error) = &error { errors.push((id, error.clone())); }
            #[cfg(test)] { self.evaluations += 1; }
            self.cuts.insert(id, CachedCut {
                start, members: connection.members, settings: settings.clone(), stock, input,
                change: crate::history::ModelChange::between(&before, &model), error,
            });
        }
        if !view.routes.is_empty() {
            // Route IDs are keyed to original stock. Allocate after all joint
            // ranges so routing cannot collide with derived joinery geometry.
            if slot > 0 {
                model.next_id = model.next_id.max(base + slot * STRIDE);
            }
            crate::router::evaluate(view, &mut model, &mut errors);
        }
        model.edit_context = context;
        model.connections.retain(|_, c| matches!(c.operation, ConnectionOperation::Fasteners(_)));
        GeometryEvaluation { model, errors }
    }
}
impl Model {
    pub fn evaluate_joinery(&self) -> GeometryEvaluation {
        use crate::connections::ConnectionOperation;
        let mut model = self.clone();
        model.routes.clear();
        let context = model.edit_context.take();
        let mut errors = Vec::new();
        let mut base = Some(machining_base(self.next_id));
        for (id, connection) in &self.connections {
            if let ConnectionOperation::Joinery(settings) = &connection.operation {
                if let Some(start) = base.take() {
                    model.next_id = start;
                }
                if let Err(error) = model.cut_joint(connection.members, settings, self) {
                    errors.push((*id, error.into()));
                }
            }
        }
        if !self.routes.is_empty() {
            crate::router::evaluate(self, &mut model, &mut errors);
        }
        model.edit_context = context;
        // An evaluated mesh is a terminal product, not another source model.
        // Keeping only hardware prevents accidental repeated evaluation of cuts.
        model
            .connections
            .retain(|_, c| matches!(c.operation, ConnectionOperation::Fasteners(_)));
        GeometryEvaluation { model, errors }
    }
    #[cfg(test)]
    fn test_cut_joint(
        &mut self,
        members: [u64; 2],
        settings: &JointSettings,
    ) -> Result<(), &'static str> {
        if self.selection_protected(&BTreeSet::from(members))
            || members.iter().any(|id| self.is_hidden(*id))
        {
            return Err("Protected board");
        }
        let stock = self.clone();
        let context = self.edit_context.take();
        let result = self.cut_joint(members, settings, &stock);
        self.edit_context = context;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Document, History, SolidOperation,
        connections::{Connection, ConnectionOperation},
    };

    pub(super) fn board_at(model: &mut Model, lo: DVec3, hi: DVec3, component: bool) -> u64 {
        let mut body = Model::default();
        let corners = [
            lo,
            DVec3::new(hi.x, lo.y, lo.z),
            DVec3::new(hi.x, hi.y, lo.z),
            DVec3::new(lo.x, hi.y, lo.z),
        ];
        for i in 0..4 {
            body.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *body.faces.keys().next().unwrap();
        let normal = crate::faces::plane(&body, &body.faces[&face].vertices)
            .unwrap()
            .normal;
        body.push_pull(face, (hi.z - lo.z) / normal.z).unwrap();
        let ids = model.paste_entities(&body, DVec3::ZERO);
        model.make_object(&ids, component, "Board").unwrap()
    }
    pub(super) fn pair() -> (Model, [u64; 2]) {
        let mut model = Model::default();
        let a = board_at(&mut model, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04), false);
        let b = board_at(
            &mut model,
            DVec3::new(0.25, 0., 0.),
            DVec3::new(0.55, 0.1, 0.04),
            false,
        );
        (model, [a, b])
    }
    /// Default settings that can cut `pair`. Straight screws enter the far end
    /// of its first board, so they have to be longer than that board.
    pub(super) fn pair_settings(kind: JointKind) -> JointSettings {
        let screw_length = if kind == JointKind::Screw { 0.3 } else { JointSettings::default().screw_length };
        JointSettings { kind, screw_length, ..Default::default() }
    }
    #[test]
    fn incremental_joinery_reuses_unaffected_cuts_and_matches_fresh_evaluation() {
        let (mut model, members) = pair();
        model.add_connection(Connection { members, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()) }).unwrap();
        let unrelated = board_at(&mut model, DVec3::splat(2.), DVec3::splat(2.2), false);
        let mut cache = EvaluationCache::default();
        cache.evaluate(&model);
        assert_eq!(cache.evaluations, 1);
        for vertex in model.selection_vertices(&BTreeSet::from([unrelated])) {
            model.vertices.get_mut(&vertex).unwrap().position.x += 0.1;
        }
        let cached = cache.evaluate(&model);
        assert_eq!(cache.evaluations, 1, "unrelated movement must reuse machining");
        assert_eq!(cached.model.vertices, model.evaluate_joinery().model.vertices);
        for offset in [0.01, 1., -1., -0.01] {
            for vertex in model.selection_vertices(&BTreeSet::from([members[1]])) {
                model.vertices.get_mut(&vertex).unwrap().position.x += offset;
            }
            let cached = cache.evaluate(&model);
            let fresh = model.evaluate_joinery();
            assert_eq!(cached.errors, fresh.errors);
            assert_eq!(cached.model.vertices, fresh.model.vertices);
            assert_eq!(cached.model.edges, fresh.model.edges);
            assert_eq!(cached.model.faces, fresh.model.faces);
            cached.model.validate().unwrap();
        }
        model.connections.clear();
        assert!(cache.evaluate(&model).errors.is_empty());
        assert!(cache.cuts.is_empty());
    }

    fn joint(model: &mut Model, members: [u64; 2]) -> u64 {
        model.add_connection(Connection { members, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()) }).unwrap()
    }

    #[test]
    fn erasing_a_board_removes_its_joints_and_undo_restores_them() {
        let (mut model, members) = pair();
        let removed = joint(&mut model, members);
        let others = [
            board_at(&mut model, DVec3::Y, DVec3::new(0.3, 1.1, 0.04), false),
            board_at(&mut model, DVec3::new(0.25, 1., 0.), DVec3::new(0.55, 1.1, 0.04), false),
        ];
        let kept = joint(&mut model, others);
        let unrelated = board_at(&mut model, DVec3::splat(2.), DVec3::splat(2.2), false);
        model.erase(&BTreeSet::from([unrelated]));
        assert_eq!(model.connections.len(), 2, "erasing an unjoined board keeps every joint");
        // Boards moved apart keep their relation so it can reactivate.
        for vertex in model.selection_vertices(&BTreeSet::from([members[1]])) {
            model.vertices.get_mut(&vertex).unwrap().position.x += 1.;
        }
        assert!(model.connections.contains_key(&removed));
        let before = model.clone();
        let mut history = History::default();
        model.erase(&BTreeSet::from([members[1]]));
        history.record("Erase", before.clone(), &model);
        assert!(!model.connections.contains_key(&removed));
        assert!(model.connections.contains_key(&kept), "joints of other boards stay");
        assert!(model.objects.contains_key(&members[0]));
        assert!(history.undo(&mut model));
        assert_eq!(model, before);
        assert!(history.redo(&mut model));
        assert!(!model.connections.contains_key(&removed));
    }

    #[test]
    fn erasing_another_board_keeps_an_entry_face_on_joint_cut_geometry() {
        let (mut model, members) = pair();
        joint(&mut model, members);
        let unrelated = board_at(&mut model, DVec3::splat(2.), DVec3::splat(2.2), false);
        // Fasteners are evaluated on the joint-cut geometry, whose cut faces
        // only exist in the evaluated model.
        let geometry = model.evaluate_joinery();
        let cut_face = geometry.model.expand_entities(&BTreeSet::from([members[0]])).into_iter()
            .find(|id| geometry.model.faces.contains_key(id) && !model.faces.contains_key(id))
            .unwrap();
        let fasteners = model.id();
        model.connections.insert(fasteners, Connection { members, entry_face: Some(cut_face),
            operation: ConnectionOperation::Fasteners(Default::default()) });
        assert!(model.erase(&BTreeSet::from([unrelated])).is_empty());
        assert_eq!(model.connections[&fasteners].entry_face, Some(cut_face));
    }

    #[test]
    fn erasing_a_group_removes_the_joints_of_its_boards() {
        let (mut model, members) = pair();
        joint(&mut model, members);
        let outside = board_at(&mut model, DVec3::new(0.5, 0., 0.), DVec3::new(0.8, 0.1, 0.04), false);
        let group = model.make_object(&BTreeSet::from(members), false, "Pair").unwrap();
        let grouped = model.connections.values().next().unwrap().members;
        assert!(grouped.iter().all(|id| model.parent(*id) == Some(group)));
        model.erase(&BTreeSet::from([group]));
        assert!(model.connections.is_empty());
        assert!(model.objects.contains_key(&outside));
    }

    #[test]
    fn erasing_a_board_inside_an_open_group_or_component_removes_its_joints() {
        for component in [false, true] {
            let (mut model, members) = pair();
            let parent = model.make_object(&BTreeSet::from(members), component, "Pair").unwrap();
            assert!(model.enter_object(parent));
            let inner: Vec<u64> = model.objects[&parent].entities.iter().copied()
                .filter(|id| model.objects.contains_key(id)).collect();
            let removed = joint(&mut model, [inner[0], inner[1]]);
            model.erase(&BTreeSet::from([inner[1]]));
            assert!(!model.objects.contains_key(&inner[1]), "component={component}");
            assert!(!model.connections.contains_key(&removed), "component={component}");
            assert!(model.objects.contains_key(&inner[0]), "component={component}");
        }
    }

    fn assert_connections_resolve(model: &Model) {
        for connection in model.connections.values() {
            assert!(connection.members.iter().all(|id| model.objects.contains_key(id)), "{connection:?}");
            assert!(connection.entry_face.is_none_or(|face| model.faces.contains_key(&face)));
        }
    }

    #[test]
    fn editing_one_component_instance_keeps_the_joints_of_its_peers() {
        // Board x is jointed to an outside board z, and to its neighbour y
        // inside the same component.
        let (mut model, [x, y]) = pair();
        let z = board_at(&mut model, DVec3::new(-0.25, 0., 0.), DVec3::new(0.05, 0.1, 0.04), false);
        joint(&mut model, [x, y]);
        let outside = joint(&mut model, [x, z]);
        let first = model.make_object(&BTreeSet::from([x, y]), true, "Pair").unwrap();
        let copy = model.copy_entities(&BTreeSet::from([first]));
        let second = *model.paste_entities(&copy, DVec3::Z * 2.).first().unwrap();
        assert_eq!(model.connections.len(), 3, "the copy brings its own inner joint");
        // Draw and erase a stray edge in the second instance: each edit pastes
        // the first instance's boards again under new ids.
        assert!(model.enter_object(second));
        let stray = model.add_edge(DVec3::splat(5.), DVec3::new(5.1, 5., 5.)).unwrap();
        let before: BTreeSet<_> = model.connections.keys().copied().collect();
        let removed: BTreeSet<_> = model.erase(&BTreeSet::from([stray])).into_iter().collect();
        let after: BTreeSet<_> = model.connections.keys().copied().collect();
        assert_eq!(removed, before.difference(&after).copied().collect::<BTreeSet<_>>());
        assert_eq!(removed.len(), 1, "report the peer joint replaced during propagation");
        assert!(!model.objects.contains_key(&x), "the peer's boards were pasted again");
        assert_eq!(model.connections.len(), 3, "inner joints are not duplicated");
        assert_connections_resolve(&model);
        let relinked = model.connections[&outside].members;
        assert_eq!(relinked[1], z);
        assert_eq!(model.parent(relinked[0]), Some(first));
        for instance in [first, second] {
            let inner = model.connections.values()
                .filter(|c| c.members.iter().all(|id| model.parent(*id) == Some(instance)))
                .count();
            assert_eq!(inner, 1, "each instance keeps one inner joint");
        }
        // Erasing a board from the definition removes its joints in every
        // instance, including the one to the outside board.
        let board = model.objects[&second].entities.iter().copied()
            .find(|id| model.objects.contains_key(id)).unwrap();
        let expected: Vec<_> = model.connections.keys().copied().collect();
        assert_eq!(model.erase(&BTreeSet::from([board])), expected);
        assert!(model.connections.is_empty());
    }

    #[test]
    fn exploding_a_board_removes_its_joints() {
        let (mut model, members) = pair();
        let removed = joint(&mut model, members);
        model.dissolve_objects(&BTreeSet::from([members[1]]), false);
        assert!(!model.connections.contains_key(&removed));
        // Exploding the group around jointed boards keeps their joint.
        let (mut model, members) = pair();
        let kept = joint(&mut model, members);
        let group = model.make_object(&BTreeSet::from(members), false, "Pair").unwrap();
        model.dissolve_objects(&BTreeSet::from([group]), false);
        assert!(model.connections.contains_key(&kept));
    }

    #[test]
    fn solid_operations_move_joints_to_the_resulting_body() {
        use crate::SolidOperation;
        for (operation, open) in [SolidOperation::Trim, SolidOperation::Union, SolidOperation::Split]
            .into_iter().flat_map(|operation| [(operation, false), (operation, true)])
        {
            let (mut model, [a, b]) = pair();
            let c = board_at(&mut model, DVec3::new(0.5, 0., 0.), DVec3::new(0.8, 0.1, 0.04), false);
            let between = joint(&mut model, [a, b]);
            let outside = joint(&mut model, [b, c]);
            if open {
                let group = model.make_object(&BTreeSet::from([a, b, c]), false, "Boards").unwrap();
                assert!(model.enter_object(group));
            }
            // Grouping gives the boards new ids.
            let [a, b] = model.connections[&between].members;
            let c = model.connections[&outside].members[1];
            let result = model.boolean_solids(a, b, operation).unwrap();
            assert_connections_resolve(&model);
            let moved = model.connections[&outside].members;
            assert!(result.contains(&moved[0]) && moved[1] == c, "{operation:?}");
            assert_eq!(model.connections.contains_key(&between), operation != SolidOperation::Union,
                "{operation:?}: a joint survives only while its two boards stay distinct");
        }
    }

    #[test]
    fn solid_operations_preserve_joints_in_component_copies() {
        for operation in [SolidOperation::Trim, SolidOperation::Union, SolidOperation::Split] {
            for nested in [false, true] {
                let (mut model, [a, b]) = pair();
                let c = board_at(&mut model, DVec3::new(0.5, 0., 0.), DVec3::new(0.8, 0.1, 0.04), false);
                let between = joint(&mut model, [a, b]);
                let neighbour = joint(&mut model, [b, c]);
                let mut roots = BTreeSet::from([a, b, c]);
                if nested {
                    roots = BTreeSet::from([model.make_object(&roots, false, "Boards").unwrap()]);
                }
                let first = model.make_object(&roots, true, "Assembly").unwrap();
                let copy = model.copy_entities(&BTreeSet::from([first]));
                let second = *model.paste_entities(&copy, DVec3::Z * 2.).first().unwrap();
                assert!(model.enter_object(first));
                if nested {
                    let group = *model.objects[&first].entities.first().unwrap();
                    assert!(model.enter_object(group));
                }
                let [a, b] = model.connections[&between].members;
                let c = model.connections[&neighbour].members[1];
                let before = model.clone();
                assert!(model.boolean_solids(a, a, operation).is_err());
                assert_eq!(model, before, "a failed operation must preserve every joint");

                let result = model.boolean_solids(a, b, operation).unwrap();
                let expected = if operation == SolidOperation::Union { 1 } else { 2 };
                assert_eq!(model.connections.len(), expected * 2, "{operation:?}, nested={nested}");
                assert_connections_resolve(&model);
                model.validate().unwrap();
                let moved = model.connections[&neighbour].members;
                assert!(result.contains(&moved[0]) && moved[1] == c);
                for instance in [first, second] {
                    let contents = model.expand_entities(&model.objects[&instance].entities);
                    let joints = model.connections.values()
                        .filter(|joint| joint.members.iter().all(|id| contents.contains(id)))
                        .count();
                    assert_eq!(joints, expected, "{operation:?}, nested={nested}, instance={instance}");
                }
            }
        }
    }

    #[test]
    fn drawing_and_extruding_a_separate_rectangle_reuses_existing_cuts() {
        let (mut source, members) = pair();
        joint(&mut source, members);
        let mut cache = EvaluationCache::default();
        let initial = cache.evaluate(&source);
        assert!(initial.errors.is_empty());

        let mut rectangle = Model::default();
        let a = DVec3::X;
        let b = a + DVec3::X;
        rectangle.draw_polyline(&[a, b, b + DVec3::Y, a + DVec3::Y, a], true).unwrap();
        let ids = source.paste_entities(&rectangle, DVec3::ZERO);
        let group = source.make_object(&ids, false, "Rectangle").unwrap();
        let face = *source.objects[&group].entities.iter().find(|id| source.faces.contains_key(id)).unwrap();
        let mut displayed = cache.evaluate(&source);
        let mut previous = source.clone();
        for distance in [0., 0.1, 0.2, 0.] {
            let mut preview = source.clone();
            if distance != 0. {
                preview.edit_context = Some(group);
                preview.push_pull(face, distance).unwrap();
                preview.edit_context = None;
            }
            let result = cache.evaluate(&preview);
            assert_eq!(cache.evaluations, 1);
            assert!(displayed.update_pull_preview(&previous, &preview, Some(group)));
            assert_eq!(displayed.model, result.model);
            assert_eq!(result.model, preview.evaluate_joinery().model);
            previous = preview;
            result.model.validate().unwrap();
        }

        let mut moved = source.clone();
        moved.move_selection(&BTreeSet::from([members[0]]), DVec3::Z).unwrap();
        assert!(!displayed.update_pull_preview(&source, &moved, Some(members[0])));
        assert!(!displayed.update_pull_preview(&source, &moved, Some(group)));
        assert_eq!(displayed.model, cache.evaluate(&source).model);

        // Occupying the first derived ID must force a new disjoint range.
        source.next_id = machining_base(source.next_id);
        source.add_edge(DVec3::Z, DVec3::Z + DVec3::Y).unwrap();
        assert!(!displayed.update_pull_preview(&previous, &source, Some(group)));
        let result = cache.evaluate(&source);
        assert_eq!(cache.evaluations, 2);
        assert_eq!(result.model, source.evaluate_joinery().model);
        result.model.validate().unwrap();
    }

    #[test]
    fn loose_pull_matches_full_evaluation_and_rejects_changes_to_joined_stock() {
        let (mut source, members) = pair();
        joint(&mut source, members);
        let a = DVec3::X;
        let b = a + DVec3::X;
        source.draw_polyline(&[a, b, b + DVec3::Y, a + DVec3::Y, a], true).unwrap();
        let face = *source.faces.keys().find(|&&id| source.parent(id).is_none()).unwrap();
        let mut cache = EvaluationCache::default();
        let mut displayed = cache.evaluate(&source);
        assert!(displayed.errors.is_empty());
        let mut previous = source.clone();
        for distance in [0.1, 0.2, -0.1, 0.] {
            let mut preview = source.clone();
            if distance != 0. {
                preview.push_pull(face, distance).unwrap();
            }
            assert!(displayed.update_pull_preview(&previous, &preview, None));
            assert_eq!(displayed.model, cache.evaluate(&preview).model);
            previous = preview;
        }
        let mut changed = source.clone();
        let vertex = *source.selection_vertices(&BTreeSet::from([members[0]])).first().unwrap();
        changed.vertices.get_mut(&vertex).unwrap().position.z += 0.01;
        assert!(!displayed.update_pull_preview(&source, &changed, None));
        assert_eq!(displayed.model, cache.evaluate(&source).model);
    }

    #[test]
    fn editing_scope_keeps_suspended_cuts_and_allocation_ranges() {
        let (mut source, first) = pair();
        let second = [
            board_at(&mut source, DVec3::Y, DVec3::new(0.3, 1.1, 0.04), false),
            board_at(&mut source, DVec3::new(0.25, 1., 0.), DVec3::new(0.55, 1.1, 0.04), false),
        ];
        let joints = [first, second].map(|members| source.add_connection(Connection {
            members, entry_face: None,
            operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap());
        let assembly = source.make_object(&BTreeSet::from(second), false, "Assembly").unwrap();
        let second = source.connections[&joints[1]].members;
        let mut cache = EvaluationCache::default();
        let assembled = cache.evaluate(&source);
        assert!(assembled.errors.is_empty());
        assert_eq!(cache.evaluations, 2);

        assert!(source.enter_object(assembly));
        let mut view = source.clone();
        view.connections.remove(&joints[0]);
        let scoped = cache.evaluate_view(&source, &view);
        assert_eq!(cache.evaluations, 2);
        assert!(scoped.errors.is_empty());
        assert_eq!(scoped.model.edit_context, Some(assembly));
        assert_eq!(scoped.model.objects[&first[0]].entities, source.objects[&first[0]].entities);
        assert_eq!(scoped.model.objects[&second[0]].entities, assembled.model.objects[&second[0]].entities);

        source.edit_context = None;
        assert_eq!(cache.evaluate(&source).model, assembled.model);
        assert_eq!(cache.evaluations, 2);

        for id in source.selection_vertices(&BTreeSet::from([first[1]])) {
            source.vertices.get_mut(&id).unwrap().position.x += 1.;
        }
        let changed = cache.evaluate(&source);
        assert_eq!(cache.evaluations, 3);
        assert_eq!(changed.errors, source.evaluate_joinery().errors);
        assert_eq!(changed.errors[0].0, joints[0]);
    }

    #[test]
    fn changed_cut_allocation_does_not_invalidate_independent_joints() {
        let (mut source, first) = pair();
        let second = [
            board_at(&mut source, DVec3::Y, DVec3::new(0.3, 1.1, 0.04), false),
            board_at(&mut source, DVec3::new(0.25, 1., 0.), DVec3::new(0.55, 1.1, 0.04), false),
        ];
        for members in [first, second] {
            source.add_connection(Connection { members, entry_face: None,
                operation: ConnectionOperation::Joinery(Default::default()) }).unwrap();
        }
        let mut cache = EvaluationCache::default();
        cache.evaluate(&source);
        assert_eq!(cache.evaluations, 2);
        for id in source.selection_vertices(&BTreeSet::from([first[1]])) {
            source.vertices.get_mut(&id).unwrap().position.x += 1.;
        }
        let result = cache.evaluate(&source);
        assert_eq!(cache.evaluations, 3, "an independent joint must keep its geometry and IDs");
        let fresh = source.evaluate_joinery();
        assert_eq!(result.errors, fresh.errors);
        for id in second {
            assert!((result.model.solid_volume(id).unwrap() - fresh.model.solid_volume(id).unwrap()).abs() < 1e-9);
        }
        result.model.validate().unwrap();
    }
    #[test]
    fn integral_profiles_remove_only_overlap_and_leave_two_valid_nonintersecting_boards() {
        for kind in JointKind::ALL.into_iter().filter(|kind| !kind.uses_pockets()) {
            for reverse in [false, true] {
                let (mut model, mut members) = pair();
                if reverse {
                    members.swap(0, 1);
                }
                let settings = JointSettings {
                    kind,
                    clearance: 0.,
                    ..Default::default()
                };
                let before = model.clone();
                model
                    .test_cut_joint(members, &settings)
                    .unwrap_or_else(|e| panic!("{kind:?}, reverse={reverse}: {e}"));
                model.validate().unwrap();
                let volumes = members.map(|id| model.solid_volume(id).unwrap());
                assert!(
                    (volumes[0] + volumes[1] - 0.0022).abs() < 1e-9,
                    "{kind:?}: {volumes:?}"
                );
                for (id, volume) in members.into_iter().zip(volumes) {
                    assert!(volume > 0. && volume < before.solid_volume(id).unwrap());
                    assert_eq!(model.objects[&id].name, before.objects[&id].name);
                }
                assert!(
                    model
                        .boolean_solids(members[0], members[1], SolidOperation::Intersect)
                        .is_err(),
                    "{kind:?} still intersects"
                );
            }
        }
    }
    #[test]
    fn cropped_joint_keeps_separate_closed_board_meshes() {
        let (stock,pair) = pair();
        let mut model = stock.clone();
        model.test_cut_joint(pair,&JointSettings::default()).unwrap();
        let overlap = stock.prepare_joinery(pair).unwrap().overlap();
        let mut detail = model.joint_detail(&pair.into_iter().collect(), overlap).unwrap();
        detail.finish_joint_detail(&stock, pair, overlap, &BTreeSet::new());
        detail.validate().unwrap();
        for id in pair {
            assert!(detail.solid_volume(id).unwrap() > 0.);
            assert!(detail.solid_volume(id).unwrap() < model.solid_volume(id).unwrap());
        }
        assert!(detail.objects[&pair[0]].entities.is_disjoint(&detail.objects[&pair[1]].entities));

        let receiver = &detail.objects[&pair[1]];
        let rim: BTreeSet<_> = receiver.entities.iter().filter_map(|id| detail.faces.get(id))
            .flat_map(|face| &face.holes)
            .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
            .map(|(&a, &b)| (a.min(b), a.max(b)))
            .collect();
        assert!(!rim.is_empty(), "the receiver should have a mortise opening");
        let sharp: BTreeSet<_> = receiver.entities.intersection(&detail.routing_appearance.sharp_edges)
            .map(|id| &detail.edges[id])
            .map(|edge| (edge.a.min(edge.b), edge.a.max(edge.b)))
            .collect();
        assert!(rim.is_subset(&sharp), "the entire mortise rim must receive an edge stroke");
        assert!(sharp.difference(&rim).next().is_some(), "the mortise must also have interior creases");
    }

    #[test]
    fn mortise_options_cut_the_requested_profile_and_receiver() {
        let (stock,members) = pair();
        let base = JointSettings { width_ratio: 0.12, height_ratio: 0.55, tenon_length: Some(0.035),
            shoulder_balance: 0.3, clearance: 0., ..Default::default() };
        let volumes = |settings: JointSettings| {
            let mut model = stock.clone();
            model.test_cut_joint(members,&settings).unwrap();
            model.validate().unwrap();
            members.map(|id| model.solid_volume(id).unwrap())
        };
        let plain = volumes(base.clone());
        let extra = volumes(JointSettings { mortise_extra_depth: 0.003,..base.clone() });
        assert!((plain[0]-extra[0]).abs() < 1e-10 && extra[1] < plain[1]);
        let mitred = volumes(JointSettings { mitred: true,..base.clone() });
        assert!(mitred[0] < plain[0] && mitred[1] > plain[1]);
        let haunched = volumes(JointSettings { haunched: true,..base.clone() });
        assert!(haunched[0] > plain[0] && haunched[1] < plain[1]);
        let pegged = volumes(JointSettings { pegged: true,..base });
        assert!(pegged[0] < plain[0] && pegged[1] < plain[1]);
    }
    #[test]
    fn clearance_removes_more_receiver_stock_without_altering_first_member() {
        for kind in JointKind::ALL {
            let (mut tight, members) = pair();
            let mut loose = tight.clone();
            tight
                .test_cut_joint(
                    members,
                    &JointSettings {
                        clearance: 0.,
                        ..pair_settings(kind)
                    },
                )
                .unwrap();
            loose
                .test_cut_joint(members, &pair_settings(kind))
                .unwrap();
            assert!(
                (tight.solid_volume(members[0]).unwrap() - loose.solid_volume(members[0]).unwrap())
                    .abs()
                    < 1e-10
            );
            assert!(
                loose.solid_volume(members[1]).unwrap() < tight.solid_volume(members[1]).unwrap()
            );
        }
    }
    #[test]
    fn joinery_extension_requires_face_contact_and_rejects_interference() {
        let mut stock = Model::default();
        let receiver = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.8, 0.15, 0.04), false);
        let stem = board_at(&mut stock, DVec3::new(0.2, 0.15, 0.),
            DVec3::new(0.3, 0.65, 0.04), false);
        let members = [receiver, stem];
        assert!(stock.prepare_joinery(members).unwrap().has_face_contact());
        assert!(stock.joinery_options(members, &JointSettings::default()).0.is_none());
        let extension = stock.touching_joinery_extension(members).unwrap();
        assert_eq!(extension.member, stem);
        assert!((extension.distance - 0.15).abs() < EPS);
        assert_eq!(stock.touching_joinery_extension([stem, receiver]).unwrap().member, stem);

        for delta in [DVec3::Y * 0.001, DVec3::X * 0.6, -DVec3::Y * 0.01] {
            let mut moved = stock.clone();
            moved.move_selection(&BTreeSet::from([stem]), delta).unwrap();
            assert!(moved.touching_joinery_extension(members).is_none());
        }

        let mut blocked = stock.clone();
        board_at(&mut blocked, DVec3::new(0.2, -0.1, 0.), DVec3::new(0.3, 0.05, 0.04), false);
        let before = blocked.clone();
        assert!(blocked.extend_joinery_stock(extension).is_err());
        assert_eq!(blocked, before);

        stock.rotate_selection(&BTreeSet::from(members), DVec3::ZERO, DVec3::Z, 27.).unwrap();
        let extension = stock.touching_joinery_extension(members).unwrap();
        stock.extend_joinery_stock(extension).unwrap();
        let (depth_axis, width_axis) = extension.preferred_orientation;
        assert!(stock.test_cut_joint(members, &JointSettings {
            kind: JointKind::HalfLap, depth_axis, width_axis, ..Default::default()
        }).is_ok());
    }

    #[test]
    fn tee_contact_constrains_insertion_profiles_on_extended_and_existing_stock() {
        let mut stock = Model::default();
        let bar = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.8, 0.1, 0.04), false);
        let stem = board_at(&mut stock, DVec3::new(0.2, 0.1, 0.),
            DVec3::new(0.3, 0.5, 0.04), false);
        stock.rotate_selection(&BTreeSet::from([bar, stem]), DVec3::ZERO, DVec3::Z, 27.).unwrap();
        let extension = stock.touching_joinery_extension([stem, bar]).unwrap();
        stock.extend_joinery_stock(extension).unwrap();

        for (members, stem_first) in [([stem, bar], true), ([bar, stem], false)] {
            // Each ordering can have a different board-local coordinate frame.
            let contact = stock.prepare_joinery(members).unwrap();
            let tee = contact.tee.unwrap();
            let depth_axis = tee.axis;
            let width_axis = (0..3).find(|&axis| axis != depth_axis).unwrap();
            for kind in JointKind::ALL {
                let settings = JointSettings { kind, depth_axis, width_axis, ..Default::default() };
                let sideways = JointSettings { depth_axis: width_axis, width_axis: depth_axis, ..settings.clone() };
                let role_is_invalid = !stem_first && matches!(kind,
                    JointKind::MortiseTenon | JointKind::Dovetail | JointKind::TongueGroove);
                let uses_insertion_axis = !matches!(kind, JointKind::HalfLap | JointKind::Rabbet);
                let expected = if role_is_invalid {
                    Err(tr!("joinery.tee_swap_boards"))
                } else if uses_insertion_axis {
                    Err(tr!("joinery.tee_depth_axis"))
                } else {
                    Ok(())
                };
                assert_eq!(contact.validate_contact(&settings).is_err(), role_is_invalid, "{kind:?}");
                assert_eq!(contact.validate_contact(&sideways), expected, "{kind:?}");
                if let Err(error) = expected {
                    let mut result = stock.clone();
                    assert_eq!(result.test_cut_joint(members, &sideways), Err(error), "{kind:?}");
                    assert!(!contact.supported_axes(&sideways).contains(&(width_axis, depth_axis)), "{kind:?}");
                    assert_eq!(result, stock);
                }
            }
        }
    }

    #[test]
    fn invalid_settings_missing_locked_and_touching_boards_are_atomic() {
        let (model, members) = pair();
        for settings in [
            JointSettings {
                depth_axis: 3,
                ..Default::default()
            },
            JointSettings {
                clearance: f64::NAN,
                ..Default::default()
            },
            JointSettings {
                width_axis: 0,
                ..Default::default()
            },
            JointSettings {
                taper_degrees: 30.,
                kind: JointKind::Dovetail,
                ..Default::default()
            },
        ] {
            let mut next = model.clone();
            assert!(next.test_cut_joint(members, &settings).is_err());
            assert_eq!(next, model);
        }
        for variant in 0..4 {
            let mut next = model.clone();
            match variant {
                0 => {
                    next.locked.insert(members[0]);
                }
                1 => {
                    next.hidden.insert(members[1]);
                }
                2 => {
                    next.objects.remove(&members[1]);
                }
                _ => {
                    let ids = next.selection_vertices(&BTreeSet::from([members[1]]));
                    for id in ids {
                        next.vertices.get_mut(&id).unwrap().position.x += 0.05;
                    }
                }
            }
            let before = next.clone();
            assert!(next.test_cut_joint(members, &Default::default()).is_err());
            assert_eq!(next, before);
        }
    }
    #[test]
    fn independent_components_preserve_materials_peers_and_history_roundtrip() {
        let (mut model, members) = pair();
        let definition = uuid::Uuid::new_v4();
        let object = model.objects.get_mut(&members[0]).unwrap();
        object.kind = ObjectKind::Component { definition };
        object.definition_entities = object.entities.iter().map(|id| (*id, *id)).collect();
        object.stock_material = Some(crate::StockMaterial {
            name: "Oak".into(),
            dimensions: [400, 1000, 3000],
            species: None,
        });
        let peer_source = model.copy_entities(&BTreeSet::from([members[0]]));
        let peer = *model
            .paste_entities(&peer_source, DVec3::Y)
            .first()
            .unwrap();
        let peer_before = model.object_contents(peer).unwrap();
        let before = model.clone();
        model.test_cut_joint(members, &Default::default()).unwrap();
        let peer_after = model.object_contents(peer).unwrap();
        assert_eq!(peer_after.vertices, peer_before.vertices);
        assert_eq!(peer_after.faces, peer_before.faces);
        assert_eq!(peer_after.objects, peer_before.objects);
        assert_ne!(model.objects[&members[0]].kind, model.objects[&peer].kind);
        assert_eq!(
            model.objects[&members[0]].stock_material,
            before.objects[&members[0]].stock_material
        );
        let after = model.clone();
        let mut history = History::default();
        history.record("Wood joint", before.clone(), &model);
        assert!(history.undo(&mut model));
        assert_eq!(model, before);
        assert!(history.redo(&mut model));
        assert_eq!(model, after);
        let doc = Document {
            model,
            history,
            ..Default::default()
        };
        let restored = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(restored.model, doc.model);
    }
    #[test]
    fn perpendicular_boards_support_corner_joinery_in_both_part_orders() {
        for reverse in [false, true] {
            for kind in JointKind::ALL {
                let mut model = Model::default();
                let horizontal = board_at(&mut model, DVec3::ZERO, DVec3::new(0.3, 0.3, 0.04), false);
                let vertical = board_at(&mut model, DVec3::new(0.26, 0., 0.), DVec3::new(0.3, 0.3, 0.3), false);
                let members = if reverse { [vertical, horizontal] } else { [horizontal, vertical] };
                let mut settings = JointSettings { kind, clearance: 0., ..Default::default() };
                let orientations = model.supported_joinery_axes(members, &settings);
                assert!(!orientations.is_empty(), "{kind:?}, reverse={reverse}");
                (settings.depth_axis, settings.width_axis) = orientations[0];
                model.test_cut_joint(members, &settings).unwrap();
                model.validate().unwrap();
                let total: f64 = members.into_iter().map(|id| model.solid_volume(id).unwrap()).sum();
                let union_volume = 0.3 * 0.3 * 0.04 + 0.04 * 0.3 * 0.3 - 0.04 * 0.3 * 0.04;
                if kind.uses_pockets() {
                    assert!(total < union_volume - 1e-9);
                } else {
                    assert!((total - union_volume).abs() < 1e-9);
                }
            }
        }
    }

    #[test]
    fn rotated_corner_boards_cut_all_profiles_in_both_part_orders() {
        for reverse in [false, true] {
            for kind in JointKind::ALL {
                let mut stock = Model::default();
                let horizontal = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.3, 0.3, 0.04), false);
                let vertical = board_at(&mut stock, DVec3::new(0.26, 0., 0.), DVec3::new(0.3, 0.3, 0.3), true);
                let members = if reverse { [vertical, horizontal] } else { [horizontal, vertical] };
                let mut settings = JointSettings { kind, clearance: 0., ..Default::default() };
                let supported = stock.supported_joinery_axes(members, &settings);
                (settings.depth_axis, settings.width_axis) = supported[0];
                let mut aligned = stock.clone();
                aligned.test_cut_joint(members, &settings).unwrap();
                let expected = members.map(|id| aligned.solid_volume(id).unwrap());
                for degrees in [23., 117.] {
                    let mut rotated = stock.clone();
                    rotated.rotate_selection(&BTreeSet::from(members), DVec3::new(2., -3., 1.),
                        DVec3::new(1., 2., 3.), degrees).unwrap();
                    assert_eq!(rotated.supported_joinery_axes(members, &settings), supported);
                    rotated.test_cut_joint(members, &settings)
                        .unwrap_or_else(|error| panic!("{kind:?}, reverse={reverse}, angle={degrees}: {error}"));
                    rotated.validate().unwrap();
                    for (id, expected) in members.into_iter().zip(expected) {
                        assert!((rotated.solid_volume(id).unwrap() - expected).abs() < 1e-9);
                    }
                    assert!(rotated.boolean_solids(members[0], members[1], SolidOperation::Intersect).is_err());
                }
            }
        }
    }

    #[test]
    fn rotated_imported_stock_and_cached_motion_match_fresh_cuts() {
        let (mut stock, members) = pair();
        let settings = JointSettings::default();
        let id = stock.add_connection(Connection { members, entry_face: None,
            operation: ConnectionOperation::Joinery(settings.clone()) }).unwrap();
        let mut cache = EvaluationCache::default();
        assert!(cache.evaluate(&stock).errors.is_empty());
        stock.rotate_selection(&BTreeSet::from(members), DVec3::ZERO,
            DVec3::new(1., 2., 3.), 23.).unwrap();
        // Imported/older projects may have no retained instance frames.
        for object in stock.objects.values_mut() { object.transform = None; }
        let frame = stock.joinery_frame(members[0]).unwrap();
        assert!(stock.supported_joinery_axes(members, &settings).contains(&(0, 1)));
        let restored = Document::from_json(&serde_json::to_string(&Document {
            model: stock.clone(), ..Default::default()
        }).unwrap()).unwrap();
        assert_eq!(restored.model.connections[&id], stock.connections[&id]);
        for offset in [0., 0.01, 1., -1., -0.01] {
            stock.move_selection(&BTreeSet::from([members[1]]), frame.world(DVec3::X * offset)).unwrap();
            let saved = stock.clone();
            let cached = cache.evaluate(&stock);
            let fresh = stock.evaluate_joinery();
            assert_eq!(cached.errors, fresh.errors);
            assert_eq!(cached.errors.is_empty(), offset != 1.);
            for id in members {
                assert!((cached.model.solid_volume(id).unwrap() - fresh.model.solid_volume(id).unwrap()).abs() < 1e-9);
            }
            cached.model.validate().unwrap();
            assert_eq!(stock, saved, "evaluation must preserve source stock and relations");
        }
        assert!(cache.evaluate(&restored.model).errors.is_empty());
    }

    #[test]
    fn only_one_wood_joint_is_allowed_per_unordered_pair() {
        let (mut model, members) = pair();
        let connection = Connection {
            members, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()),
        };
        let id = model.add_connection(connection.clone()).unwrap();
        let saved = model.clone();
        assert!(model.has_joinery_between(members));
        assert!(model.has_joinery_between([members[1], members[0]]));
        for reversed in [false, true] {
            let mut duplicate = connection.clone();
            if reversed { duplicate.members.swap(0, 1); }
            assert!(model.add_connection(duplicate).unwrap_err().contains("already have a wood joint"));
            assert_eq!(model, saved);
        }
        model.connections.remove(&id);
        assert!(!model.has_joinery_between(members));
        assert!(model.add_connection(connection).is_ok());
    }

    #[test]
    fn multiple_dovetails_cut_matching_tails_and_sockets() {
        for reverse in [false, true] {
            let mut previous = f64::INFINITY;
            for dovetails in 1..=4 {
                let (mut model, mut members) = pair();
                if reverse { members.swap(0, 1); }
                let settings = JointSettings {
                    kind: JointKind::Dovetail, dovetails, taper_degrees: 1.,
                    clearance: 0., ..Default::default()
                };
                assert!(model.supported_joinery_axes(members, &settings).contains(&(0, 1)));
                model.test_cut_joint(members, &settings).unwrap();
                model.validate().unwrap();
                let volumes = members.map(|id| model.solid_volume(id).unwrap());
                assert!((volumes[0] + volumes[1] - 0.0022).abs() < 1e-9);
                assert!(volumes[0] < previous, "each additional tapered tail removes more neck material");
                previous = volumes[0];
            }
        }
    }

    #[test]
    fn dovetail_width_fits_cuts_and_remains_fixed_when_span_changes() {
        let settings = JointSettings {
            kind: JointKind::Dovetail, dovetail_width: Some(0.01),
            taper_degrees: 1., clearance: 0., ..Default::default()
        };
        assert_eq!(settings.dovetail_layout(0.1), Some((6, 0.01)));
        assert_eq!(settings.dovetail_layout(0.2), Some((13, 0.01)));
        assert_eq!(settings.dovetail_layout(0.005), None);
        let (mut model, members) = pair();
        model.test_cut_joint(members, &settings).unwrap();
        model.validate().unwrap();
        let total: f64 = members.into_iter().map(|id| model.solid_volume(id).unwrap()).sum();
        assert!((total - 0.0022).abs() < 1e-9);
        let restored: JointSettings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.dovetail_width, Some(0.01));
        assert_eq!(restored.dovetail_pin_width, settings.dovetail_pin_width);
        assert!(!JointSettings { dovetail_width: Some(0.), ..Default::default() }.valid());
    }

    #[test]
    fn fixed_tail_density_uses_pin_width_and_clearance_instead_of_hidden_coverage() {
        let settings = JointSettings {
            kind: JointKind::Dovetail, dovetail_width: Some(0.05),
            clearance: 0.00157, ..Default::default()
        };
        let (count, width) = settings.dovetail_layout(0.35).unwrap();
        assert_eq!((count, width), (6, 0.05));
        for width_ratio in [0.1, 0.5, 0.9] {
            assert_eq!(JointSettings { width_ratio, ..settings.clone() }.dovetail_layout(0.35), Some((count, width)));
        }
        let pin_left = 0.35 / count as f64 - width - 2. * settings.clearance;
        assert!(pin_left >= settings.dovetail_pin_width);
        assert!((count + 1) as f64 * (width + settings.dovetail_pin_width + 2. * settings.clearance) > 0.35);
        assert_eq!(JointSettings { dovetail_pin_width: 0.02, ..settings.clone() }.dovetail_layout(0.35), Some((4, 0.05)));
        assert_eq!(settings.dovetail_layout(0.055), None, "do not squeeze out the pins to force one tail");
        let exact = JointSettings { clearance: 0., ..settings.clone() };
        assert_eq!(exact.dovetail_layout(0.33), Some((6, 0.05)), "exact fits must survive rounding");
        assert_eq!(exact.dovetail_layout(0.33 - 1e-6), Some((5, 0.05)));
        assert_eq!(exact.dovetail_layout(64. * 0.055), Some((64, 0.05)));
        assert_eq!(exact.dovetail_layout(65. * 0.055), None);
        for invalid in [0., -0.001, f64::NAN, f64::INFINITY] {
            let invalid = JointSettings { dovetail_pin_width: invalid, ..settings.clone() };
            assert!(!invalid.valid());
            assert_eq!(invalid.dovetail_layout(0.35), None);
        }
    }

    #[test]
    fn dense_fifty_mm_tails_generate_the_count_and_width_shown_in_the_editor() {
        let mut model = Model::default();
        let members = [
            board_at(&mut model, DVec3::ZERO, DVec3::new(0.3, 0.35, 0.04), false),
            board_at(&mut model, DVec3::new(0.28, 0., 0.), DVec3::new(0.58, 0.35, 0.04), false),
        ];
        let settings = JointSettings {
            kind: JointKind::Dovetail, dovetail_width: Some(0.05),
            taper_degrees: 10., clearance: 0.00157, ..Default::default()
        };
        let (count, width) = settings.dovetail_layout(0.35).unwrap();
        assert_eq!(count, 6);
        model.test_cut_joint(members, &settings).unwrap();
        model.validate().unwrap();
        let average_tail_width = width - 0.02 * settings.taper_degrees.to_radians().tan();
        let expected = 0.28 * 0.35 * 0.04 + count as f64 * average_tail_width * 0.02 * 0.04;
        assert!((model.solid_volume(members[0]).unwrap() - expected).abs() < 1e-9);
        assert!(model.boolean_solids(members[0], members[1], SolidOperation::Intersect).is_err());
    }

    #[test]
    fn stopped_dovetail_keeps_the_receiving_board_in_one_piece() {
        for (stem_lo, stem_hi) in [(-0.4, 0.), (0.089, 0.489)] {
            let mut stock = Model::default();
            let stem = board_at(&mut stock, DVec3::new(0.2, stem_lo, 0.),
                DVec3::new(0.3, stem_hi, 0.04), false);
            let bar = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.8, 0.089, 0.04), false);
            let members = [stem, bar];
            let extension = stock.touching_joinery_extension(members).unwrap();
            let (depth_axis, width_axis) = extension.preferred_orientation;
            stock.extend_joinery_stock(extension).unwrap();
            let options = stock.prepare_joinery(members).unwrap();
            let through = JointSettings {
                kind: JointKind::Dovetail,
                depth_axis,
                width_axis,
                dovetail_width: Some(0.059),
                taper_degrees: 10.,
                clearance: 0.,
                ..Default::default()
            };
            let mut cut = stock.clone();
            cut.test_cut_joint(members, &through).unwrap();
            assert!(cut.joint_defects(&stock, members, options.overlap(), &through).unwrap().iter()
                .any(|fault| fault.fault == JointFault::Detached && fault.member == Some(1)));

            let length = 0.04;
            let stopped = JointSettings { dovetail_length: Some(length), ..through };
            assert!(options.supported_axes(&stopped).contains(&(depth_axis, width_axis)));
            let restored: JointSettings = serde_json::from_value(serde_json::to_value(&stopped).unwrap()).unwrap();
            assert_eq!(restored, stopped);
            let mut cut = stock.clone();
            cut.test_cut_joint(members, &stopped).unwrap();
            assert!(cut.joint_defects(&stock, members, options.overlap(), &stopped).unwrap().is_empty());
            let removed = stock.solid_volume(bar).unwrap() - cut.solid_volume(bar).unwrap();
            let average_width = 0.059 - length * stopped.taper_degrees.to_radians().tan();
            assert!((removed - length * average_width * 0.04).abs() < 1e-9);

            let too_long = JointSettings { dovetail_length: Some(0.09), ..stopped };
            assert!(!options.supported_axes(&too_long).contains(&(depth_axis, width_axis)));
            let mut cut = stock.clone();
            assert_eq!(cut.test_cut_joint(members, &too_long), Err(tr!("joinery.tail_length_exceeds_overlap")));
            assert_eq!(cut, stock);
        }
    }

    #[test]
    fn dovetail_count_defaults_and_round_trips() {
        let old: JointSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.dovetails, 1);
        assert_eq!(old.dovetail_width, None);
        assert_eq!(old.dovetail_length, None);
        assert_eq!(old.dovetail_pin_width, 0.005);
        let legacy: JointSettings = serde_json::from_str(r#"{"dovetails":3,"width_ratio":0.5}"#).unwrap();
        let (count, width) = legacy.dovetail_layout(0.3).unwrap();
        assert_eq!(count, 3, "saved count-based layouts must remain unchanged");
        assert!((width - 0.05).abs() < 1e-12);
        let settings = JointSettings { dovetails: 4, ..Default::default() };
        let restored: JointSettings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored, settings);
        assert!(!JointSettings { dovetails: 0, ..Default::default() }.valid());
        assert!(!JointSettings { dovetails: 17, ..Default::default() }.valid());
    }

    #[test]
    fn supported_orientations_match_stock_and_profile_limits() {
        let (model, members) = pair();
        for kind in JointKind::ALL {
            let settings = pair_settings(kind);
            let supported = model.supported_joinery_axes(members, &settings);
            assert!(!supported.is_empty());
            for (depth_axis, width_axis) in supported {
                assert_ne!(depth_axis, width_axis);
                let mut evaluated = model.clone();
                evaluated.test_cut_joint(members, &JointSettings {
                    depth_axis, width_axis, ..settings.clone()
                }).unwrap();
            }
        }
        assert!(model.supported_joinery_axes([members[0], members[0]], &JointSettings::default()).is_empty());
        let invalid = JointSettings { clearance: 0.01, ..Default::default() };
        assert!(model.supported_joinery_axes(members, &invalid).is_empty());
    }

    #[test]
    fn all_axis_pairs_and_nested_editing_contexts_work() {
        for d in 0..3 {
            for u in 0..3 {
                if d == u {
                    continue;
                }
                let (mut model, members) = pair();
                for vertex in model.vertices.values_mut() {
                    let p = vertex.position;
                    let mut q = DVec3::ZERO;
                    q[d] = p.x;
                    q[u] = p.y;
                    q[3 - d - u] = p.z;
                    vertex.position = q;
                }
                assert!(model.supported_joinery_axes(members, &JointSettings::default())
                    .contains(&(d, u)));
                let container = model
                    .make_object(&BTreeSet::from(members), true, "Assembly")
                    .unwrap();
                let members: Vec<_> = model.objects[&container].entities.iter().copied().collect();
                assert!(model.enter_object(container));
                model
                    .test_cut_joint(
                        [members[0], members[1]],
                        &JointSettings {
                            depth_axis: d,
                            width_axis: u,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                model.validate().unwrap();
            }
        }
    }
    #[test]
    fn existing_fasteners_survive_machining_and_follow_actual_pocket_surfaces() {
        let (mut model, members) = pair();
        let id = model
            .add_connection(Connection {
                members,
                entry_face: None,
                operation: ConnectionOperation::Fasteners(Default::default()),
            })
            .unwrap();
        model
            .test_cut_joint(
                members,
                &JointSettings {
                    clearance: 0.,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(model.connections.contains_key(&id));
        assert_eq!(model.connections[&id].entry_face, None);
        let result = model.connections[&id].evaluate(&model);
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.placements.len(), 1);
        assert!((result.placements[0].first_depth - 0.3).abs() < EPS);
        assert!((result.placements[0].penetration - 0.125).abs() < EPS);
    }
}

#[cfg(test)]
mod dynamic_tests {
    use super::*;
    use crate::{
        Document, History,
        connections::{Connection, ConnectionOperation},
    };
    fn pair() -> (Model, [u64; 2]) {
        super::tests::pair()
    }
    fn add(model: &mut Model, members: [u64; 2], kind: JointKind) -> u64 {
        model
            .add_connection(Connection {
                members,
                entry_face: None,
                operation: ConnectionOperation::Joinery(JointSettings {
                    clearance: 0.,
                    ..super::tests::pair_settings(kind)
                }),
            })
            .unwrap()
    }
    fn shift(model: &mut Model, id: u64, delta: DVec3) {
        for vertex in model.selection_vertices(&BTreeSet::from([id])) {
            model.vertices.get_mut(&vertex).unwrap().position += delta;
        }
    }
    #[test]
    fn moves_recompute_all_profiles_and_separation_recovers_without_baking_source() {
        for kind in JointKind::ALL {
            let (mut model, members) = pair();
            let source = model.clone();
            let id = add(&mut model, members, kind);
            assert_eq!(model.vertices, source.vertices);
            assert_eq!(model.faces, source.faces);
            assert_eq!(model.objects, source.objects);
            let first = model.evaluate_joinery();
            assert!(first.errors.is_empty(), "{kind:?}: {:?}", first.errors);
            let volume = first.model.solid_volume(members[0]).unwrap();
            shift(&mut model, members[1], DVec3::X * 0.01);
            let moved_source = model.clone();
            let moved = model.evaluate_joinery();
            assert!(moved.errors.is_empty(), "{kind:?}: {:?}", moved.errors);
            assert!((moved.model.solid_volume(members[0]).unwrap() - volume).abs() > 1e-8);
            assert_eq!(model, moved_source, "Evaluation mutated the source");
            shift(&mut model, members[1], DVec3::X);
            let separated = model.evaluate_joinery();
            assert_eq!(separated.errors.len(), 1);
            assert_eq!(separated.errors[0].0, id);
            assert_eq!(separated.model.vertices, model.vertices);
            assert!(model.connections.contains_key(&id));
            shift(&mut model, members[1], -DVec3::X);
            assert!(model.evaluate_joinery().errors.is_empty());
            model.connections.remove(&id);
            assert_eq!(model.evaluate_joinery().model.vertices, model.vertices);
        }
    }
    #[test]
    fn relation_roundtrip_undo_copy_and_grouping_keep_dynamic_members() {
        let (mut model, members) = pair();
        let before = model.clone();
        let id = add(&mut model, members, JointKind::MortiseTenon);
        let mut history = History::default();
        history.record("Dynamic joint", before.clone(), &model);
        assert!(history.undo(&mut model));
        assert_eq!(model, before);
        assert!(history.redo(&mut model));
        assert!(model.connections.contains_key(&id));
        let doc = Document {
            model: model.clone(),
            history,
            ..Default::default()
        };
        let loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(loaded.model, model);
        assert!(loaded.model.evaluate_joinery().errors.is_empty());
        assert!(
            model
                .copy_entities(&BTreeSet::from([members[0]]))
                .connections
                .is_empty()
        );
        let copy = model.copy_entities(&BTreeSet::from(members));
        model.paste_entities(&copy, DVec3::Y);
        assert_eq!(model.connections.len(), 2);
        assert!(model.evaluate_joinery().errors.is_empty());
        model
            .make_object(&BTreeSet::from(members), false, "Assembly")
            .unwrap();
        assert!(model.evaluate_joinery().errors.is_empty());
    }
    #[test]
    fn settings_edits_deletion_and_invalid_positions_restore_source_without_accumulating_cuts() {
        let (mut model, members) = pair();
        let source = model.clone();
        let id = add(&mut model, members, JointKind::MortiseTenon);
        let baseline = model
            .evaluate_joinery()
            .model
            .solid_volume(members[0])
            .unwrap();
        if let ConnectionOperation::Joinery(settings) =
            &mut model.connections.get_mut(&id).unwrap().operation
        {
            settings.width_ratio = 0.7;
        }
        let edited = model.evaluate_joinery();
        assert!(edited.errors.is_empty());
        assert!(edited.model.solid_volume(members[0]).unwrap() > baseline);
        model.locked.insert(members[0]);
        assert!(
            model.evaluate_joinery().errors.is_empty(),
            "Locking must not suppress an existing joint"
        );
        model.locked.clear();
        model.connections.remove(&id);
        let restored = model.evaluate_joinery();
        assert_eq!(restored.model.vertices, source.vertices);
        assert_eq!(restored.model.faces, source.faces);
        assert_eq!(restored.model.objects, source.objects);
        let mut legacy = serde_json::to_value(Document::default()).unwrap();
        legacy["model"]
            .as_object_mut()
            .unwrap()
            .remove("connections");
        assert!(
            Document::from_json(&legacy.to_string())
                .unwrap()
                .model
                .evaluate_joinery()
                .errors
                .is_empty()
        );
    }

    #[test]
    fn multiple_relations_on_one_board_evaluate_from_original_stock() {
        let (mut model, members) = pair();
        let copy = model.copy_entities(&BTreeSet::from([members[1]]));
        let c = *model
            .paste_entities(&copy, DVec3::X * -0.5)
            .first()
            .unwrap();
        add(&mut model, members, JointKind::MortiseTenon);
        add(&mut model, [members[0], c], JointKind::Finger);
        let evaluation = model.evaluate_joinery();
        assert!(evaluation.errors.is_empty(), "{:?}", evaluation.errors);
        evaluation.model.validate().unwrap();
        assert_eq!(
            model.objects[&members[0]].entities.len(),
            model.objects[&members[1]].entities.len()
        );
    }
}
