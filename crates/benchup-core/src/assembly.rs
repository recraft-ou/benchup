//! A fitting owns real drill operations. Dimensions in the catalog are in mm.
//! Placement and motion use a cabinet frame (right, back, up), in metres.
use crate::{DVec3, Model, ObjectKind};
use glam::{DMat3, DMat4};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Hinge,
    Slide,
    Pull,
    Pins,
}

/// Captured at placement. Documents never depend on a local catalog index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Specification {
    pub name: String,
    pub finish: String,
    /// Leaf width, opening angle, slide length, center spacing, or pin diameter.
    pub size: f64,
}

/// Position along one mounting-face axis in mm. Edge distances refer to the
/// nearest mounting hole. Center offsets refer to the midpoint of the handle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum HandleAxis {
    Start(f64),
    Center(f64),
    End(f64),
}

impl Default for HandleAxis {
    fn default() -> Self {
        Self::Center(0.)
    }
}

impl HandleAxis {
    pub fn displacement(self, half_free: f64) -> f64 {
        match self {
            Self::Start(mm) => mm - half_free,
            Self::Center(mm) => mm,
            Self::End(mm) => half_free - mm,
        }
    }
    pub fn distance_mut(&mut self) -> &mut f64 {
        match self {
            Self::Start(mm) | Self::Center(mm) | Self::End(mm) => mm,
        }
    }
    fn valid(self) -> bool {
        match self {
            Self::Center(mm) => mm.abs() <= 1e7,
            Self::Start(mm) | Self::End(mm) => (0.0..=1e7).contains(&mm),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fitting {
    pub kind: Kind,
    pub part: u64,
    pub support: Option<u64>,
    pub opposite: Option<u64>,
    /// Cabinet front (0–3), or the mounting face for a handle (also TOP and BOTTOM).
    pub front: u8,
    pub right: bool,
    /// A box hinge turns around the local X axis along the rear of a horizontal
    /// panel. The four cabinet frames place that edge at back, left, front or right.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lid: bool,
    pub alternate: bool,
    pub vertical: bool,
    /// A single fixing on the same mounting plane as a two-post handle.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub knob: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle_position: Option<[HandleAxis; 2]>,
    pub count: u8,
    pub top: f64,
    pub bottom: f64,
    pub offset: f64,
    pub spacing: f64,
    pub rise: f64,
    pub limit: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spec: Option<Specification>,
    pub unit_price: f64,
    pub drill: bool,
    pub holes: Vec<u64>,
}

impl Default for Fitting {
    fn default() -> Self {
        Self {
            kind: Kind::Hinge,
            part: 0,
            support: None,
            opposite: None,
            front: 0,
            right: false,
            lid: false,
            alternate: false,
            vertical: false,
            knob: false,
            handle_position: None,
            count: 2,
            top: 95.,
            bottom: 95.,
            offset: 35.,
            spacing: 128.,
            rise: 0.,
            limit: 110.,
            spec: None,
            unit_price: 6.50,
            drill: true,
            holes: vec![],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub lo: DVec3,
    pub hi: DVec3,
}
impl Bounds {
    pub fn center(self) -> DVec3 {
        (self.lo + self.hi) * 0.5
    }
    pub fn from_points(points: impl Iterator<Item = DVec3>) -> Option<Self> {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for p in points {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        lo.is_finite().then_some(Self { lo, hi })
    }
    pub fn corners(self) -> [DVec3; 8] {
        std::array::from_fn(|i| {
            DVec3::from_array(std::array::from_fn(|a| {
                if i & (1 << a) == 0 {
                    self.lo[a]
                } else {
                    self.hi[a]
                }
            }))
        })
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Bore {
    pub part: u64,
    pub center: DVec3,
    pub axis: usize,
    pub diameter: f64,
    pub depth: Option<f64>,
}
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub bores: Vec<Bore>,
    /// Cabinet-local fitting envelopes with the part that carries them.
    pub metal: Vec<(u64, Bounds)>,
}
impl Layout {
    fn block(&mut self, owner: u64, c: DVec3, size: DVec3) {
        self.metal.push((
            owner,
            Bounds {
                lo: c - size * 0.5,
                hi: c + size * 0.5,
            },
        ));
    }
    fn bore(&mut self, part: u64, center: DVec3, axis: usize, diameter: f64, depth: Option<f64>) {
        self.bores.push(Bore {
            part,
            center,
            axis,
            diameter,
            depth,
        });
    }
}

impl crate::inference::MoveSnapCache {
    /// Build once per gesture. The moving boards are targets in their displayed
    /// pose. Only the fitting being positioned is absent from the snap scene.
    pub fn for_assembly(model: &Model, active: u64, part: u64, pose: DMat4) -> Self {
        let mut geometry = Self::visible_geometry(model, &BTreeSet::new());
        geometry.edit_context = None;
        let moving = model.expand_entities(&BTreeSet::from([part]));
        if pose != DMat4::IDENTITY {
            for id in model.selection_vertices(&BTreeSet::from([part])) {
                if let Some(v) = geometry.vertices.get_mut(&id) {
                    v.position = pose.transform_point3(v.position);
                }
            }
        }
        for (&id, fitting) in &model.fittings {
            if id == active {
                continue;
            }
            let Ok(layout) = fitting.layout(model) else {
                continue;
            };
            let frame = fitting.frame();
            for (owner, bounds) in layout.metal {
                if model.is_hidden(owner) {
                    continue;
                }
                let transform = if moving.contains(&owner) {
                    pose
                } else {
                    DMat4::IDENTITY
                };
                let vertices = bounds
                    .corners()
                    .map(|p| geometry.raw_vertex(transform.transform_point3(frame * p)));
                // Each corner index uses one bit per axis. Insert each edge
                // once, without scanning the board geometry for duplicates.
                for i in 0..8 {
                    for bit in [1, 2, 4] {
                        if i & bit == 0 {
                            let id = geometry.id();
                            geometry.edges.insert(
                                id,
                                crate::Edge {
                                    id,
                                    a: vertices[i],
                                    b: vertices[i | bit],
                                },
                            );
                        }
                    }
                }
                for face in [
                    [0, 2, 3, 1],
                    [4, 5, 7, 6],
                    [0, 1, 5, 4],
                    [2, 6, 7, 3],
                    [0, 4, 6, 2],
                    [1, 3, 7, 5],
                ] {
                    geometry.insert_new_face(face.map(|i| vertices[i]).to_vec(), vec![], None);
                }
            }
        }
        Self::from_geometry(geometry)
    }
}

impl Fitting {
    pub const TOP: u8 = 4;
    pub const BOTTOM: u8 = 5;

    pub fn horizontal_mount(&self) -> bool {
        self.kind == Kind::Pull && matches!(self.front, Self::TOP | Self::BOTTOM)
    }

    /// Older projects centered horizontal pulls and located vertical pulls
    /// from one edge. Read those dimensions without rewriting the document.
    pub fn handle_axes(&self) -> [HandleAxis; 2] {
        self.handle_position.unwrap_or_else(|| {
            [
                if !self.vertical {
                    HandleAxis::Center(0.)
                } else if self.right {
                    HandleAxis::End(self.offset)
                } else {
                    HandleAxis::Start(self.offset)
                },
                HandleAxis::Center(self.rise),
            ]
        })
    }

    /// Half the space outside the drilling pattern along each face axis.
    pub fn handle_half_free(&self, b: Bounds) -> [f64; 2] {
        let size = b.hi - b.lo;
        let mut free = [size.x * 500., size.z * 500.];
        if !self.knob {
            free[usize::from(self.vertical)] -= self.spacing / 2.;
        }
        free
    }

    /// Right and up (toward the back on either horizontal face), in mm.
    pub fn handle_displacement(&self, b: Bounds) -> [f64; 2] {
        let axes = self.handle_axes();
        let free = self.handle_half_free(b);
        std::array::from_fn(|i| axes[i].displacement(free[i]))
    }

    pub fn lid_pitch(&self) -> f64 {
        self.size() + 10.
    }
    pub fn min_lid_offset(&self) -> f64 {
        (self.size() * 0.5 + 7.).ceil()
    }
    pub fn max_lid_count(&self, b: Bounds) -> u8 {
        let span = (b.hi.x - b.lo.x) * 1000.;
        (((span - self.min_lid_offset() * 2. + 1e-6) / self.lid_pitch()).floor() as u8)
            .saturating_add(1)
            .clamp(2, 4)
    }
    pub fn lid_edge(&mut self, model: &Model, front: u8) {
        self.front = front;
        self.support = None;
        let Some(b) = self.bounds(model, self.part) else {
            return;
        };
        self.count = self.count.clamp(2, self.max_lid_count(b));
        self.offset = self
            .offset
            .clamp(self.min_lid_offset(), self.max_lid_offset(b));
        // Match the panel whose top edge sits under the hinge line. Names are
        // user-editable and several sides can have the same display name.
        let mut best = f64::INFINITY;
        for &id in model.objects.keys() {
            if id == self.part
                || !model.is_board_object(id)
                || model.is_hidden(id)
                || model.is_locked(id)
            {
                continue;
            }
            let Some(side) = self.bounds(model, id) else {
                continue;
            };
            let gap = b.lo.z - side.hi.z;
            let setback = b.hi.y - side.hi.y;
            let margin = self.offset * 0.001 - self.size() * 0.0005;
            if !(-1e-6..=0.010).contains(&gap)
                || setback.abs() > 0.004
                || side.lo.x > b.lo.x + margin + 1e-6
                || side.hi.x < b.hi.x - margin - 1e-6
                || side.hi.z - side.lo.z <= side.hi.y - side.lo.y
            {
                continue;
            }
            let score = gap.abs() + setback.abs();
            if score < best {
                best = score;
                self.support = Some(id)
            }
        }
    }
    pub fn max_lid_offset(&self, b: Bounds) -> f64 {
        ((b.hi.x - b.lo.x) * 500. - self.lid_pitch() * 0.5 * (self.count.saturating_sub(1) as f64)
            + 1e-6)
            .floor()
            .max(self.min_lid_offset())
    }
    pub fn lid_centers(&self, b: Bounds) -> impl Iterator<Item = f64> {
        let lo = b.lo.x + self.offset * 0.001;
        let hi = b.hi.x - self.offset * 0.001;
        let count = self.count;
        (0..count)
            .map(move |i| lo + (hi - lo) * f64::from(i) / f64::from(count.saturating_sub(1).max(1)))
    }
    pub fn lid_axis(&self, b: Bounds) -> DVec3 {
        DVec3::new(b.center().x, b.hi.y, b.lo.z - 0.0015)
    }
    pub fn travel_point(&self, b: Bounds) -> DVec3 {
        DVec3::new(
            if self.right && !self.lid {
                b.lo.x
            } else {
                b.hi.x
            },
            b.lo.y,
            if self.lid { b.center().z } else { b.lo.z },
        )
    }
    pub fn overhead_mm(&self, b: Bounds) -> f64 {
        let d = b.hi.y - b.lo.y;
        let h = b.hi.z - self.lid_axis(b).z;
        let angle = self.limit.to_radians().min(d.atan2(h));
        ((d * angle.sin() + h * angle.cos()) * 1000.).ceil()
    }
    fn lid_layout(&self, b: Bounds, id: u64, panel: Bounds) -> Result<Layout, &'static str> {
        let mut out = Layout::default();
        let y = b.hi.y - 0.006;
        if b.hi.x - b.lo.x + 1e-6
            < self.offset * 0.002 + self.lid_pitch() * 0.001 * f64::from(self.count - 1)
            || self.offset < self.min_lid_offset()
            || self.count > 4
            || b.hi.z - b.lo.z <= 0.008
            || b.hi.y - b.lo.y < 0.011
            || panel.hi.z - panel.lo.z <= 0.008
            || y < panel.lo.y + 0.001
            || y > panel.hi.y - 0.001
            || !(-1e-6..=0.010).contains(&(b.lo.z - panel.hi.z))
        {
            return Err(tr!("assembly.invalid"));
        }
        let axis = self.lid_axis(b);
        for x in self.lid_centers(b) {
            let half = self.size() * 0.0005;
            if x - half < panel.lo.x - 1e-6 || x + half > panel.hi.x + 1e-6 {
                return Err(tr!("assembly.invalid"));
            }
            for (owner, z, dir) in [(self.part, b.lo.z, -1.), (id, panel.hi.z, 1.)] {
                for dx in [-(half - 0.006), half - 0.006] {
                    out.bore(owner, DVec3::new(x + dx, y, z), 2, 2., Some(8.));
                }
                out.block(
                    owner,
                    DVec3::new(x, y, z + dir * 0.0007),
                    DVec3::new(2. * half, 0.011, 0.0014),
                );
            }
            for k in -2..=2 {
                out.block(
                    if k % 2 == 0 { id } else { self.part },
                    DVec3::new(x + 0.006 * f64::from(k), axis.y, axis.z),
                    DVec3::new(0.0058, 0.004, 0.004),
                );
            }
        }
        Ok(out)
    }

    pub fn parts(&self) -> impl Iterator<Item = u64> + '_ {
        std::iter::once(self.part)
            .chain(self.support)
            .chain(self.opposite)
    }
    pub(crate) fn remap(&self, ids: &BTreeMap<u64, u64>) -> Option<Self> {
        let mut f = self.clone();
        f.part = *ids.get(&f.part)?;
        if let Some(id) = f.support {
            f.support = Some(*ids.get(&id)?);
        }
        if let Some(id) = f.opposite {
            f.opposite = Some(*ids.get(&id)?);
        }
        for hole in &mut f.holes {
            *hole = *ids.get(hole)?;
        }
        Some(f)
    }
    pub fn product(&self) -> &str {
        if let Some(spec) = &self.spec {
            return &spec.name;
        }
        if self.lid {
            return if self.alternate {
                tr!("assembly.lid_steel")
            } else {
                tr!("assembly.lid_brass")
            };
        }
        match (self.kind, self.alternate) {
            (Kind::Hinge, false) => tr!("assembly.hinge110"),
            (Kind::Hinge, true) => tr!("assembly.hinge95"),
            (Kind::Slide, false) => tr!("assembly.slide350"),
            (Kind::Slide, true) => tr!("assembly.slide260"),
            (Kind::Pull, false) => tr!("assembly.brass"),
            (Kind::Pull, true) => tr!("assembly.black"),
            (Kind::Pins, false) => tr!("assembly.pin5"),
            (Kind::Pins, true) => tr!("assembly.pin6"),
        }
    }
    pub fn set_product(&mut self, kind: Kind, alternate: bool) {
        self.spec = None;
        self.lid = false;
        self.knob = false;
        if self.horizontal_mount() && kind != Kind::Pull {
            self.front = 0;
        }
        self.kind = kind;
        self.alternate = alternate;
        self.limit = self.max_travel();
        self.unit_price = match kind {
            Kind::Hinge => [6.5, 5.25],
            Kind::Slide => [24., 16.],
            Kind::Pull => [8., 6.],
            Kind::Pins => [0.5, 0.85],
        }[alternate as usize];
        if kind == Kind::Pull {
            self.support = None;
        }
        if !matches!(kind, Kind::Slide | Kind::Pins) {
            self.opposite = None;
        }
    }
    pub fn size(&self) -> f64 {
        self.spec.as_ref().map_or_else(
            || match self.kind {
                Kind::Hinge if self.lid => 30.,
                Kind::Pull => self.spacing,
                Kind::Pins => {
                    if self.alternate {
                        6.
                    } else {
                        5.
                    }
                }
                Kind::Slide => 350., // Both legacy runners used the same drilling length.
                Kind::Hinge => self.max_travel(),
            },
            |spec| spec.size,
        )
    }
    pub fn size_range(&self) -> std::ops::RangeInclusive<f64> {
        match self.kind {
            Kind::Hinge if self.lid => 24.0..=120.,
            Kind::Hinge => 1.0..=180.,
            Kind::Slide => 80.0..=3000.,
            Kind::Pins => 2.0..=12.,
            Kind::Pull if self.knob => 12.0..=120.,
            Kind::Pull => 16.0..=2000.,
        }
    }
    pub fn max_travel(&self) -> f64 {
        if !self.lid
            && matches!(self.kind, Kind::Hinge | Kind::Slide)
            && let Some(spec) = &self.spec
        {
            return spec.size;
        }
        match self.kind {
            Kind::Hinge if self.lid => 110.,
            Kind::Hinge => {
                if self.alternate {
                    95.
                } else {
                    110.
                }
            }
            Kind::Slide => {
                if self.alternate {
                    260.
                } else {
                    350.
                }
            }
            _ => 0.,
        }
    }
    pub fn quantity(&self) -> usize {
        match self.kind {
            Kind::Hinge => self.count as usize,
            Kind::Pins => 4,
            _ => 1,
        }
    }
    pub fn clips(&self) -> usize {
        if !self.lid && self.kind == Kind::Hinge && self.limit == 90. {
            self.quantity()
        } else {
            0
        }
    }
    pub fn cost(&self) -> f64 {
        self.unit_price * self.quantity() as f64 + self.clips() as f64 * 1.25
    }
    pub fn frame(&self) -> DMat3 {
        // Local -Y points out of the mounting face. Keep +X to the right
        // on both flat faces so edge offsets keep their meaning.
        match (self.kind, self.front) {
            (Kind::Pull, Self::TOP) => DMat3::from_cols(DVec3::X, -DVec3::Z, DVec3::Y),
            (Kind::Pull, Self::BOTTOM) => DMat3::from_cols(DVec3::X, DVec3::Z, -DVec3::Y),
            _ => DMat3::from_rotation_z(self.front as f64 * std::f64::consts::FRAC_PI_2),
        }
    }
    pub fn bounds(&self, m: &Model, id: u64) -> Option<Bounds> {
        let local = self.frame().transpose();
        let ids = m.expand_entities(&BTreeSet::from([id]));
        Bounds::from_points(
            ids.iter()
                .filter_map(|k| m.edges.get(k))
                .flat_map(|e| [e.a, e.b])
                .filter_map(|v| m.vertices.get(&v))
                .map(|v| local * v.position),
        )
    }
    fn valid(&self) -> bool {
        self.spec.as_ref().is_none_or(|spec| {
            !spec.name.trim().is_empty() && self.size_range().contains(&spec.size)
        }) && (!self.knob || (self.kind == Kind::Pull && self.spec.is_some()))
            && (self.front < 4 || self.horizontal_mount())
            && (!self.lid || (self.kind == Kind::Hinge && self.count <= 4 && self.limit >= 1.))
            && (2..=6).contains(&self.count)
            && self.holes.len() <= 30
            && self
                .handle_position
                .is_none_or(|axes| axes.into_iter().all(HandleAxis::valid))
            && [
                self.top,
                self.bottom,
                self.offset,
                self.spacing,
                self.unit_price,
                self.rise.abs(),
            ]
            .into_iter()
            .all(|v| (0.0..=1e7).contains(&v))
            && (0.0..=self.max_travel()).contains(&self.limit)
            && self.parts().collect::<BTreeSet<_>>().len() == self.parts().count()
            && self.support.is_some() == (self.kind != Kind::Pull)
            && self.opposite.is_some() == matches!(self.kind, Kind::Pins | Kind::Slide)
    }
    pub fn layout(&self, m: &Model) -> Result<Layout, &'static str> {
        let invalid = tr!("assembly.invalid");
        if !self.valid() {
            return Err(invalid);
        }
        let board = |id| self.bounds(m, id).ok_or(invalid);
        let b = board(self.part)?;
        let mut out = Layout::default();
        let sign = if self.right { -1. } else { 1. };
        let edge = if self.right { b.hi.x } else { b.lo.x };
        match self.kind {
            Kind::Hinge => {
                let side = self.support.ok_or(invalid)?;
                let panel = board(side)?;
                if self.lid {
                    return self.lid_layout(b, side, panel);
                }
                let x = if self.right { panel.lo.x } else { panel.hi.x };
                let low = b.lo.z + self.bottom * 0.001;
                let high = b.hi.z - self.top * 0.001;
                if high - low < 0.055 * (self.count - 1) as f64 {
                    return Err(invalid);
                }
                for i in 0..self.count {
                    let z = low + (high - low) * i as f64 / (self.count - 1) as f64;
                    let p = DVec3::new(edge + sign * 0.022, b.hi.y, z);
                    out.bore(self.part, p, 1, 35., Some(13.));
                    for dz in [-1., 1.] {
                        out.bore(
                            self.part,
                            p + DVec3::new(sign * 0.01, 0., dz * 0.0225),
                            1,
                            3.,
                            Some(10.),
                        );
                        out.bore(
                            side,
                            DVec3::new(x, panel.lo.y + 0.037, z + dz * 0.016),
                            0,
                            5.,
                            Some(12.),
                        );
                    }
                    out.block(
                        self.part,
                        p + DVec3::Y * 0.003,
                        DVec3::new(0.04, 0.006, 0.054),
                    );
                    out.block(
                        side,
                        DVec3::new(x + sign * 0.006, panel.lo.y + 0.03, z),
                        DVec3::new(0.012, 0.055, 0.042),
                    );
                }
            }
            Kind::Pull => {
                let mut c = b.center();
                c.y = b.lo.y;
                let [x, y] = self.handle_displacement(b);
                c.x += x * 0.001;
                c.z += y * if self.front == Self::BOTTOM {
                    -0.001
                } else {
                    0.001
                };
                if self.knob {
                    let side = self.size() * 0.001;
                    out.bore(self.part, c, 1, 5., None);
                    out.block(
                        self.part,
                        c - DVec3::Y * 0.008,
                        DVec3::new(0.010, 0.016, 0.010),
                    );
                    out.block(
                        self.part,
                        c - DVec3::Y * 0.021,
                        DVec3::new(side, 0.010, side),
                    );
                } else {
                    let axis = if self.vertical { DVec3::Z } else { DVec3::X };
                    let reach = if self.alternate { 0.024 } else { 0.032 };
                    for d in [-0.5, 0.5] {
                        let p = c + axis * d * self.spacing * 0.001;
                        out.bore(self.part, p, 1, 5., None);
                        out.block(
                            self.part,
                            p - DVec3::Y * reach * 0.5,
                            DVec3::new(0.012, reach, 0.012),
                        );
                    }
                    out.block(
                        self.part,
                        c - DVec3::Y * (reach - 0.005),
                        DVec3::new(0.012, 0.01, 0.012) + axis * (self.spacing * 0.001 + 0.012),
                    );
                }
            }
            Kind::Slide | Kind::Pins => {
                // Wide overlay fronts must not move the side-mount datum outward.
                let b = if self.kind == Kind::Slide && !m.is_board_object(self.part) {
                    let members = m.expand_entities(&BTreeSet::from([self.part]));
                    Bounds::from_points(
                        members
                            .into_iter()
                            .filter(|id| m.is_board_object(*id))
                            .filter_map(|id| self.bounds(m, id))
                            .filter(|bb| bb.hi.y - bb.lo.y > 0.30)
                            .flat_map(|bb| bb.corners()),
                    )
                    .ok_or(invalid)?
                } else {
                    b
                };
                for (id, right) in [(self.support, false), (self.opposite, true)] {
                    let id = id.ok_or(invalid)?;
                    let panel = board(id)?;
                    let x = if right { panel.lo.x } else { panel.hi.x };
                    let s = if right { -1. } else { 1. };
                    if x * s > (if right { b.hi.x } else { b.lo.x }) * s + 1e-6 {
                        return Err(invalid);
                    }
                    if self.kind == Kind::Pins {
                        for y in [b.lo.y + self.offset * 0.001, b.hi.y - self.offset * 0.001] {
                            let p = DVec3::new(x, y, b.lo.z - 0.004);
                            out.bore(id, p, 0, self.size(), Some(10.));
                            out.block(id, p + DVec3::X * s * 0.005, DVec3::new(0.01, 0.008, 0.008));
                        }
                    } else {
                        let inner = if right { b.hi.x } else { b.lo.x };
                        let z = b.center().z + self.rise * 0.001;
                        let start = b.lo.y.max(panel.lo.y);
                        let len = self.size() * 0.001;
                        for y in [self.offset * 0.001, len * 0.5, len - self.offset * 0.001] {
                            out.bore(id, DVec3::new(x, start + y, z), 0, 3., Some(12.));
                            out.bore(self.part, DVec3::new(inner, start + y, z), 0, 3., Some(10.));
                        }
                        for (owner, u) in [(id, x + s * 0.003), (self.part, inner - s * 0.003)] {
                            out.block(
                                owner,
                                DVec3::new(u, start + len * 0.5, z),
                                DVec3::new(0.006, len, 0.032),
                            );
                        }
                    }
                }
            }
        }
        Ok(out)
    }
    pub fn motion(&self, b: Bounds, amount: f64) -> DMat4 {
        let frame = self.frame();
        match self.kind {
            Kind::Slide => DMat4::from_translation(-frame.y_axis * amount * 0.001),
            Kind::Hinge if self.lid => {
                let pivot = frame * self.lid_axis(b);
                DMat4::from_translation(pivot)
                    * DMat4::from_axis_angle(frame.x_axis, -amount.to_radians())
                    * DMat4::from_translation(-pivot)
            }
            Kind::Hinge => {
                let pivot =
                    frame * DVec3::new(if self.right { b.hi.x } else { b.lo.x }, b.lo.y, 0.);
                DMat4::from_translation(pivot)
                    * DMat4::from_rotation_z(if self.right {
                        amount.to_radians()
                    } else {
                        -amount.to_radians()
                    })
                    * DMat4::from_translation(-pivot)
            }
            _ => DMat4::IDENTITY,
        }
    }
}
impl Model {
    pub fn fitting_owner(&self, hole: u64) -> Option<u64> {
        self.fittings
            .iter()
            .find_map(|(&id, f)| f.holes.contains(&hole).then_some(id))
    }
    pub fn hardware_cost(&self, scope: &BTreeSet<u64>) -> f64 {
        if self.fittings.is_empty() {
            return 0.;
        }
        let expanded = self.expand_entities(scope);
        self.fittings
            .values()
            .filter(|f| !self.is_hidden(f.part) && (scope.is_empty() || expanded.contains(&f.part)))
            .map(Fitting::cost)
            .sum()
    }
    pub(crate) fn validate_fittings(&self) -> Result<(), &'static str> {
        let mut seen = BTreeSet::new();
        for (&id, f) in &self.fittings {
            if id > self.next_id
                || !f.valid()
                || !f.parts().all(|p| self.objects.contains_key(&p))
                || !f.holes.iter().all(|h| {
                    self.faces.contains_key(h)
                        && seen.insert(*h)
                        && !self.drill_patterns.contains_key(&self.drill_leader(*h))
                })
            {
                return Err(tr!("assembly.invalid"));
            }
        }
        Ok(())
    }
    /// Work on a private model until all boards have been healed and recut.
    pub fn set_fitting(
        &mut self,
        key: Option<u64>,
        replacement: Option<Fitting>,
    ) -> Result<u64, &'static str> {
        let mut m = self.clone();
        let invalid = tr!("assembly.invalid");
        let context = m.edit_context.take();
        let id = key.unwrap_or_else(|| m.id());
        let old = m.fittings.remove(&id);
        if old.is_none() && (key.is_some() || replacement.is_none()) {
            return Err(invalid);
        }
        for f in old.iter().chain(replacement.iter()) {
            for part in f.parts() {
                if !m.objects.contains_key(&part) || m.is_hidden(part) || m.is_locked(part) {
                    return Err(invalid);
                }
                let mut current = Some(part);
                while let Some(p) = current {
                    if let ObjectKind::Component { definition } = m.objects[&p].kind
                        && m.objects
                            .values()
                            .any(|o| o.id != p && o.kind == ObjectKind::Component { definition })
                    {
                        return Err(tr!("assembly.unique"));
                    }
                    current = m.parent(p);
                }
            }
        }
        let unchanged = old
            .as_ref()
            .zip(replacement.as_ref())
            .is_some_and(|(a, b)| {
                a.drill == b.drill
                    && (!a.drill
                        || (a.kind == b.kind
                            && a.front == b.front
                            && a.parts().eq(b.parts())
                            && a.layout(&m)
                                .is_ok_and(|x| b.layout(&m).is_ok_and(|y| x.bores == y.bores))))
            });
        if !unchanged && let Some(f) = &old {
            for &hole in &f.holes {
                m.change_drill(hole, None)?;
            }
        }
        if let Some(mut f) = replacement {
            f.holes.clear();
            let layout = f.layout(&m)?;
            if unchanged {
                f.holes = old.unwrap().holes
            } else if f.drill {
                let mut batches: BTreeMap<(u64, u32, Option<u32>), Vec<DVec3>> = BTreeMap::new();
                for b in layout.bores {
                    let point = f.frame() * b.center;
                    let axis = f.frame().col(b.axis);
                    let faces = m.expand_entities(&BTreeSet::from([b.part]));
                    let face = faces
                        .into_iter()
                        .find(|id| {
                            m.faces.get(id).is_some_and(|face| {
                                crate::faces::plane(&m, &face.vertices).is_some_and(|p| {
                                    p.normal.dot(axis).abs() > 0.999999
                                        && (point - p.origin).dot(p.normal).abs() < 1e-6
                                        && m.face_contains(face, point, false)
                                })
                            })
                        })
                        .ok_or(invalid)?;
                    batches
                        .entry((face, b.diameter as u32, b.depth.map(|v| v as u32)))
                        .or_default()
                        .push(point);
                }
                for ((face, d, depth), centers) in batches {
                    f.holes.extend(m.mount_bores(
                        face,
                        &centers,
                        d as f64 * 0.001,
                        depth.map(|v| v as f64 * 0.001),
                    )?);
                }
            }
            m.fittings.insert(id, f);
        }
        m.edit_context = context;
        m.validate()?;
        *self = m;
        Ok(id)
    }
}

/// Construct the example with the same board, fitting and drill operations as a
/// user project. No saved camera pose or preview geometry is baked into it.
pub fn sample() -> Result<Model, &'static str> {
    fn board(m: &mut Model, name: &str, lo: [f64; 3], hi: [f64; 3]) -> Result<u64, &'static str> {
        let mut body = Model::default();
        let a = DVec3::from_array(lo) * 0.001;
        let b = DVec3::from_array(hi) * 0.001;
        let corners = [
            a,
            DVec3::new(b.x, a.y, a.z),
            DVec3::new(b.x, b.y, a.z),
            DVec3::new(a.x, b.y, a.z),
        ];
        for i in 0..4 {
            body.add_edge(corners[i], corners[(i + 1) % 4])?;
        }
        let face = body.faces.values().next().ok_or(tr!("assembly.invalid"))?;
        let normal = crate::faces::plane(&body, &face.vertices)
            .ok_or(tr!("assembly.invalid"))?
            .normal;
        body.push_pull(face.id, (b.z - a.z) / normal.z)?;
        let ids = m.paste_entities(&body, DVec3::ZERO);
        m.make_object(&ids, false, name)
            .ok_or(tr!("assembly.invalid"))
    }
    let mut m = Model::default();
    let panel = tr!("assembly.panel");
    let left = board(
        &mut m,
        tr!("assembly.lpanel"),
        [0., 2., 166.],
        [18., 414., 728.],
    )?;
    let mid = board(
        &mut m,
        tr!("assembly.divider"),
        [491., 2., 166.],
        [509., 414., 728.],
    )?;
    let right = board(
        &mut m,
        tr!("assembly.rpanel"),
        [982., 2., 166.],
        [1000., 414., 728.],
    )?;
    board(
        &mut m,
        tr!("core.camera.top"),
        [-6., -24., 728.],
        [1006., 418., 752.],
    )?;
    board(
        &mut m,
        tr!("core.camera.bottom"),
        [0., 2., 144.],
        [1000., 414., 166.],
    )?;
    for x in [52., 900.] {
        for y in [40., 340.] {
            board(&mut m, panel, [x, y, 0.], [x + 48., y + 48., 144.])?;
        }
    }
    board(&mut m, panel, [18., 400., 166.], [491., 414., 728.])?;
    board(&mut m, panel, [72., 64., 113.], [925., 86., 144.])?;
    let wall = board(
        &mut m,
        tr!("assembly.wall"),
        [-118., -540., 0.],
        [-100., 410., 806.],
    )?;
    let door = board(
        &mut m,
        tr!("assembly.leftdoor"),
        [2., -20., 169.],
        [498., -2., 725.],
    )?;
    let shelf = board(
        &mut m,
        tr!("assembly.adjust"),
        [20., 14., 432.],
        [489., 393., 450.],
    )?;
    let mut drawers = Vec::new();
    for (name, z) in [
        (tr!("assembly.dtop"), 541.),
        (tr!("assembly.dmid"), 355.),
        (tr!("assembly.dbot"), 169.),
    ] {
        let mut parts = BTreeSet::new();
        for x in [525., 950.] {
            parts.insert(board(
                &mut m,
                panel,
                [x, 2., z + 19.],
                [x + 16., 355., z + 159.],
            )?);
        }
        parts.insert(board(
            &mut m,
            panel,
            [541., 2., z + 19.],
            [950., 355., z + 35.],
        )?);
        parts.insert(board(
            &mut m,
            panel,
            [541., 339., z + 35.],
            [950., 355., z + 159.],
        )?);
        parts.insert(board(
            &mut m,
            tr!("core.camera.front"),
            [502., -20., z],
            [998., -2., z + 184.],
        )?);
        drawers.push(
            m.make_object(&parts, false, name)
                .ok_or(tr!("assembly.invalid"))?,
        );
    }
    let mut hinge = Fitting {
        part: door,
        support: Some(left),
        ..Default::default()
    };
    m.set_fitting(None, Some(hinge.clone()))?;
    hinge.set_product(Kind::Pull, false);
    hinge.vertical = true;
    hinge.right = true;
    hinge.offset = 48.;
    m.set_fitting(None, Some(hinge))?;
    let mut pins = Fitting {
        part: shelf,
        support: Some(left),
        opposite: Some(mid),
        ..Default::default()
    };
    pins.set_product(Kind::Pins, false);
    m.set_fitting(None, Some(pins))?;
    for drawer in drawers {
        let mut slide = Fitting {
            part: drawer,
            support: Some(mid),
            opposite: Some(right),
            ..Default::default()
        };
        slide.set_product(Kind::Slide, false);
        m.set_fitting(None, Some(slide))?;
        let mut pull = Fitting {
            part: drawer,
            ..Default::default()
        };
        pull.set_product(Kind::Pull, false);
        m.set_fitting(None, Some(pull))?;
    }
    m.locked.insert(wall);
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assembly_sample_edits_are_atomic_owned_and_undoable() {
        let mut m = sample().unwrap();
        let key = *m.fittings.keys().next().unwrap();
        let mut f = m.fittings[&key].clone();
        assert_eq!(f.holes.len(), 10);
        assert_eq!(m.drills().len(), 58);
        let before = m.clone();
        assert!(m.change_drill(f.holes[0], None).is_err());
        f.top = 4.;
        assert!(m.set_fitting(Some(key), Some(f.clone())).is_err());
        assert_eq!(m, before);
        f.top = 115.;
        m.set_fitting(Some(key), Some(f.clone())).unwrap();
        assert_eq!(m.drills().len(), 58);
        assert!(f.holes.iter().all(|h| !m.faces.contains_key(h)));
        let mut history = crate::History::default();
        history.record("edit", before.clone(), &m);
        assert!(history.undo(&mut m));
        assert_eq!(m, before);
        assert!(history.redo(&mut m));
        let mut m: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        m.validate().unwrap();
        m.set_fitting(Some(key), None).unwrap();
        assert_eq!(m.drills().len(), 48);
        assert_eq!(m.fittings.len(), 8);
        assert_eq!(m.hardware_cost(&BTreeSet::new()), 106.);
    }

    #[test]
    fn assembly_sample_paste_regroup_and_restrict_travel_preserve_links() {
        let mut m = Model::default();
        let example = sample().unwrap();
        assert!(!m.paste_entities(&example, DVec3::X).is_empty());
        m.validate().unwrap();
        assert_eq!(m.fittings.len(), 9);
        let key = *m.fittings.keys().next().unwrap();
        let part = m.fittings[&key].part;
        m.make_object(&BTreeSet::from([part]), false, "Cabinet door")
            .unwrap();
        m.validate().unwrap();
        let mut hinge = m.fittings[&key].clone();
        assert_ne!(part, hinge.part);
        assert_eq!(m.fitting_owner(hinge.holes[0]), Some(key));
        hinge.limit = 90.;
        m.set_fitting(Some(key), Some(hinge.clone())).unwrap();
        assert_eq!(hinge.holes, m.fittings[&key].holes);
        assert_eq!(m.hardware_cost(&BTreeSet::new()), 121.5);
        m.set_fitting(Some(key), None).unwrap();
        assert_eq!(m.drills().len(), 48);
    }
}
