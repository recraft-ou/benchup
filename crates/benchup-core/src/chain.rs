//! A hanging chain turned upside down: the line a load wants to follow down to
//! two feet. A guide to placing timbers, not a strength calculation.
use crate::{ConstructionGuide, DVec2, DVec3, Model};
use std::collections::BTreeSet;

/// Straight pieces along the curve; even, so that the crown is always a point.
const PIECES: usize = 400;
/// Parts of a height or half span worth marking: half, golden section, two thirds.
pub const MARKS: [f64; 3] = [0.5, 0.618_033_988_749_894_8, 2. / 3.];

/// What the chain carries, and what is shown with it.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ChainSettings {
    /// Only its own weight, evenly along the chain, instead of evenly across the span.
    pub own_weight: bool,
    /// The share of the whole load that rests on the crown, 0 to 1.
    pub ridge: f64,
    /// Also show where the curve goes when one side carries half.
    pub one_side_lighter: bool,
    pub marks: bool,
}

impl Default for ChainSettings {
    fn default() -> Self {
        Self { own_weight: false, ridge: 0., one_side_lighter: false, marks: true }
    }
}

/// The part of a guide that makes it a chain; the guide's origin is the first foot.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Chain {
    pub end: DVec3,
    /// The crown, above the middle of the line between the feet.
    pub top: DVec3,
    #[serde(default)]
    pub settings: ChainSettings,
}

/// How a chain runs through chosen parts, seen square to the chain's plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainFit {
    /// The share of the chain's length inside the parts, 0 to 1.
    pub inside: f64,
    /// The largest distance from the chain to the nearest part, and where.
    pub furthest: f64,
    pub at: DVec3,
}

/// How a chain pushes on whatever holds its feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainPush {
    /// The outward push at each foot, as a share of the whole load.
    pub outward: f64,
    /// The way the push points at the first and the second foot, in degrees from level.
    pub angles: [f64; 2],
}

/// The beam whose moment line is the curve, for a whole load and span of 1.
struct Beam {
    middle_moment: f64,
    /// What the support at the first foot carries.
    first: f64,
}

/// Height of the curve at each point from 0 at the feet to 1 at the crown: the
/// moment line of a beam with the same load. `light` is the half (0 or 1) that
/// carries half.
fn shape(settings: &ChainSettings, chord: DVec3, rise: DVec3, light: Option<usize>) -> (Vec<f64>, Beam) {
    let straight = |i: usize| 1. - (2. * i as f64 / PIECES as f64 - 1.).abs();
    let mut s: Vec<f64> = (0..=PIECES).map(straight).collect();
    let mut beam = Beam { middle_moment: 0.25, first: 0.5 };
    if settings.ridge >= 1. {
        return (s, beam);
    }
    // The load along the chain depends on its own shape: repeat until it settles.
    for _ in 0..200 {
        let piece = |i: usize| if settings.own_weight {
            (chord / PIECES as f64 + rise * (s[i + 1] - s[i])).length()
        } else {
            1.
        };
        let whole: f64 = (0..PIECES).map(piece).sum();
        let mut load = vec![0.; PIECES + 1];
        for i in 0..PIECES {
            let part = if light == Some(2 * i / PIECES) { 0.25 } else { 0.5 };
            load[i] += piece(i) * part;
            load[i + 1] += piece(i) * part;
        }
        load[PIECES / 2] += whole * settings.ridge / (1. - settings.ridge);
        let mut shear: f64 = load.iter().enumerate().map(|(i, w)| w * (1. - i as f64 / PIECES as f64)).sum();
        let first = shear;
        let mut moment = vec![0.; PIECES + 1];
        for i in 0..PIECES {
            shear -= load[i];
            moment[i + 1] = moment[i] + shear;
        }
        let crown = moment[PIECES / 2];
        let total: f64 = load.iter().sum();
        beam = Beam { middle_moment: crown / total / PIECES as f64, first: first / total };
        let change = s.iter_mut().zip(&moment).map(|(s, m)| {
            let old = std::mem::replace(s, m / crown);
            (*s - old).abs()
        }).fold(0., f64::max);
        if !settings.own_weight || change < 1e-12 {
            break;
        }
    }
    // Rounding must not leave the feet.
    (s[0], s[PIECES]) = (0., 0.);
    (s, beam)
}

impl Chain {
    pub(crate) fn valid(&self, start: DVec3) -> bool {
        let (chord, rise) = self.frame(start);
        self.end.is_finite() && self.end.abs().max_element() <= 1e10
            && self.top.is_finite() && self.top.abs().max_element() <= 1e10
            && chord.cross(rise).length() > 1e-9
            && (0. ..=1.).contains(&self.settings.ridge)
    }
    /// From foot to foot, and from the middle between them up to the crown.
    fn frame(&self, start: DVec3) -> (DVec3, DVec3) {
        (self.end - start, self.top - (start + self.end) * 0.5)
    }
    fn curve(&self, start: DVec3, light: Option<usize>) -> Vec<DVec3> {
        let (chord, rise) = self.frame(start);
        shape(&self.settings, chord, rise, light).0
            .into_iter()
            .enumerate()
            .map(|(i, s)| start + chord * (i as f64 / PIECES as f64) + rise * s)
            .collect()
    }
}

impl ConstructionGuide {
    pub fn chain_between(start: DVec3, end: DVec3, height: f64, settings: ChainSettings) -> Result<Self, &'static str> {
        if (end - start).truncate().length() < 1e-6 {
            return Err(tr!("core.chain.place_the_feet_apart"));
        }
        if height.is_nan() || height <= 1e-6 {
            return Err(tr!("core.chain.the_height_must_be_above_zero"));
        }
        let top = (start + end) * 0.5 + DVec3::Z * height;
        let guide = Self { origin: start, direction: None, chain: Some(Chain { end, top, settings }), lath: None, circle: None, start: None, show_marks: false };
        if guide.valid() { Ok(guide) } else { Err(tr!("core.guides.invalid_guide_coordinates")) }
    }
    /// The curve of a chain or a lath from end to end; empty for a line or a point.
    pub fn points(&self) -> Vec<DVec3> {
        if let Some(points) = self.lath_points() { return points; }
        if let Some(circle) = &self.circle { return circle.points(self.origin); }
        self.chain.as_ref().map(|c| c.curve(self.origin, None)).unwrap_or_default()
    }
    /// The curve with the first and with the second half carrying half, when shown.
    pub fn lighter(&self) -> Option<[Vec<DVec3>; 2]> {
        self.chain.as_ref().filter(|c| c.settings.one_side_lighter)
            .map(|c| [0, 1].map(|half| c.curve(self.origin, Some(half))))
    }
    /// Marks on the height and on both half spans of a chain, or on a line
    /// between its two points, counted from both ends; empty when not shown.
    pub fn marks(&self) -> Vec<DVec3> {
        if let Some(start) = self.start.filter(|_| self.show_marks) {
            let along = self.origin - start;
            return MARKS.into_iter().chain(MARKS[1..].iter().map(|f| 1. - f)).map(|f| start + along * f).collect();
        }
        let Some(chain) = self.chain.as_ref().filter(|c| c.settings.marks) else { return vec![] };
        let (chord, rise) = chain.frame(self.origin);
        let middle = (self.origin + chain.end) * 0.5;
        MARKS.into_iter().flat_map(|f| [middle + rise * f, middle - chord * 0.5 * f, middle + chord * 0.5 * f]).collect()
    }
    /// The plane of a chain or a lath.
    pub(crate) fn chain_plane(&self) -> Option<ChainPlane> {
        if let Some(lath) = &self.lath { return Some(lath.plane(self.origin)); }
        let (chord, rise) = self.chain.as_ref()?.frame(self.origin);
        let upright = rise.z > 0. && rise.truncate().length() <= 1e-6 * rise.z;
        let u = if upright { chord.truncate().extend(0.).normalize() } else { chord.normalize() };
        let v = if upright { DVec3::Z } else { chord.cross(rise).cross(chord).normalize() };
        Some(ChainPlane { origin: self.origin, u, v, n: u.cross(v) })
    }
    /// Whether one half of the chain mirrors the other: the feet stand level under the crown.
    pub(crate) fn chain_mirrors(&self) -> bool {
        self.chain.as_ref().is_some_and(|c| {
            let (chord, rise) = c.frame(self.origin);
            chord.dot(rise).abs() <= 1e-6 * chord.length() * rise.length()
        })
    }
    /// How the chain pushes at its feet; `None` unless it stands upright.
    pub fn chain_push(&self) -> Option<ChainPush> {
        let chain = self.chain.as_ref()?;
        let (chord, rise) = chain.frame(self.origin);
        if rise.z <= 0. || rise.truncate().length() > 1e-6 * rise.z {
            return None;
        }
        let (_, beam) = shape(&chain.settings, chord, rise, None);
        let span = chord.truncate().length();
        let outward = beam.middle_moment * span / rise.z;
        // With one foot higher, the push along the line between the feet moves load to the lower one.
        let tilt = outward * chord.z / span;
        let angles = [beam.first + tilt, 1. - beam.first - tilt].map(|down| down.atan2(outward).to_degrees());
        Some(ChainPush { outward, angles })
    }
    /// Exact points to snap to: the origin of a line or point; feet, crown and marks of a chain;
    /// the pins of a lath; both ends and marks of a line that shows them.
    pub fn snap_points(&self) -> Vec<DVec3> {
        if self.lath.is_some() { return self.lath_pins(); }
        let mut points = vec![self.origin];
        if self.circle.is_some() && !self.is_full_circle() { points.extend(self.circle_ends()); }
        if let Some(chain) = &self.chain {
            points.extend([chain.end, chain.top]);
        } else if self.show_marks {
            points.extend(self.start);
        }
        points.extend(self.marks());
        points
    }
    /// The point of a chain or a lath under the pointer, and whether it is a foot, the crown, a mark or a pin;
    /// of a line with marks only its ends and marks.
    pub fn chain_at(&self, camera: &crate::Camera, size: DVec2, cursor: DVec2, reach: f64, usable: impl Fn(DVec3) -> bool) -> Option<(DVec3, bool)> {
        let ray = camera.ray(cursor, size);
        let nearest = |points: Vec<DVec3>| points.into_iter()
            .filter_map(|p| Some((camera.project(p, size)?.distance(cursor), p)))
            .filter(|(distance, p)| *distance < reach && usable(*p))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p);
        if !self.is_curve() && !self.show_marks {
            return None;
        }
        if let Some(point) = nearest(self.snap_points()) {
            return Some((point, true));
        }
        let along = self.points().windows(2).filter_map(|p| {
            let direction = (p[1] - p[0]).normalize();
            let t = (ray.axis(p[0], direction)? - p[0]).dot(direction).clamp(0., p[0].distance(p[1]));
            Some(p[0] + direction * t)
        }).collect();
        nearest(along).map(|point| (self.on_circle(point).unwrap_or(point), false))
    }
    pub fn chain_height(&self) -> Option<f64> {
        self.chain.as_ref().map(|c| c.frame(self.origin).1.length())
    }
    pub fn chain_width(&self) -> Option<f64> {
        self.chain.as_ref().map(|c| c.frame(self.origin).0.length())
    }
}

/// The plane a chain lies in: `u` runs level from the first towards the second
/// foot (along the line between the feet when the chain was turned), `v` up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChainPlane {
    pub origin: DVec3,
    pub u: DVec3,
    pub v: DVec3,
    pub n: DVec3,
}

impl ChainPlane {
    pub fn flat(&self, p: DVec3) -> DVec2 {
        DVec2::new((p - self.origin).dot(self.u), (p - self.origin).dot(self.v))
    }
    /// The point at `p` in the plane, `out` in front of it.
    pub fn space(&self, p: DVec2, out: f64) -> DVec3 {
        self.origin + self.u * p.x + self.v * p.y + self.n * out
    }
}

/// Parts seen square to the chain's plane.
pub(crate) struct Outline {
    pub triangles: Vec<[DVec2; 3]>,
    /// How far the parts reach in front of and behind the plane.
    pub reach: (f64, f64),
}

impl Outline {
    pub fn new(model: &Model, entities: &BTreeSet<u64>, plane: &ChainPlane) -> Option<Self> {
        let mut reach = (f64::INFINITY, f64::NEG_INFINITY);
        let triangles: Vec<[DVec2; 3]> = entities.iter()
            .filter_map(|id| model.faces.get(id))
            .flat_map(|face| model.face_triangles(face))
            .map(|t| t.map(|p| {
                let out = (p - plane.origin).dot(plane.n);
                reach = (reach.0.min(out), reach.1.max(out));
                plane.flat(p)
            }))
            .collect();
        (!triangles.is_empty()).then_some(Self { triangles, reach })
    }
    /// 0 inside.
    pub fn distance(&self, p: DVec2) -> f64 {
        let mut best = f64::INFINITY;
        for t in &self.triangles {
            let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if (lo - p).max(p - hi).max(DVec2::ZERO).length() > best {
                continue;
            }
            let side = |i: usize| (t[(i + 1) % 3] - t[i]).perp_dot(p - t[i]);
            let (a, b, c) = (side(0), side(1), side(2));
            // Faces seen edge-on have no inside.
            if (t[1] - t[0]).perp_dot(t[2] - t[0]).abs() > 1e-12
                && ((a >= 0. && b >= 0. && c >= 0.) || (a <= 0. && b <= 0. && c <= 0.)) {
                return 0.;
            }
            for i in 0..3 {
                best = best.min(crate::selection::distance_to_segment(p, t[i], t[(i + 1) % 3]));
            }
        }
        best
    }
}

impl Model {
    pub fn add_chain(&mut self, start: DVec3, end: DVec3, height: f64, settings: ChainSettings) -> Result<u64, &'static str> {
        self.insert_guide(ConstructionGuide::chain_between(start, end, height, settings)?)
    }

    /// Change a chain in place. A chain that was turned keeps the way it points.
    pub fn set_chain(&mut self, id: u64, start: DVec3, end: DVec3, height: f64, settings: ChainSettings) -> Result<(), &'static str> {
        if self.edit_context.is_some() {
            return self.edit_in_context(|model| model.set_chain(id, start, end, height, settings));
        }
        let old = self.guides.get(&id).filter(|g| g.chain.is_some()).ok_or(tr!("core.chain.choose_a_chain"))?;
        if self.is_locked(id) {
            return Err(tr!("core.modeling.unlock_the_selection_before_editing_it"));
        }
        if height.is_nan() || height <= 1e-6 {
            return Err(tr!("core.chain.the_height_must_be_above_zero"));
        }
        let up = old.chain.as_ref().unwrap().frame(old.origin).1.normalize();
        let top = (start + end) * 0.5 + up * height;
        let guide = ConstructionGuide { origin: start, direction: None, chain: Some(Chain { end, top, settings }), lath: None, circle: None, start: None, show_marks: false };
        if !guide.valid() {
            return Err(tr!("core.chain.place_the_feet_apart"));
        }
        self.guides.insert(id, guide);
        Ok(())
    }

    /// How much of a chain runs inside `parts` (groups count with all their parts).
    pub fn chain_fit(&self, guide: &ConstructionGuide, parts: &BTreeSet<u64>) -> Option<ChainFit> {
        let plane = guide.chain_plane()?;
        let outline = Outline::new(self, &self.expand_entities(parts), &plane)?;
        let distance = |p: DVec3| outline.distance(plane.flat(p));
        let points = guide.points();
        let (mut inside, mut whole) = (0., 0.);
        for pair in points.windows(2) {
            let length = pair[0].distance(pair[1]);
            whole += length;
            if distance((pair[0] + pair[1]) * 0.5) == 0. {
                inside += length;
            }
        }
        let (furthest, at) = points.iter().map(|p| (distance(*p), *p))
            .max_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(ChainFit { inside: inside / whole, furthest, at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Camera, Document};

    const A: f64 = 2.7;
    const H: f64 = 2.225;
    fn guide(settings: ChainSettings) -> ConstructionGuide {
        ConstructionGuide::chain_between(DVec3::X * -A, DVec3::X * A, H, settings).unwrap()
    }
    fn even() -> ChainSettings { ChainSettings::default() }
    fn largest(a: &[DVec3], b: &[DVec3]) -> f64 {
        a.iter().zip(b).map(|(a, b)| (a.z - b.z).abs()).fold(0., f64::max)
    }

    #[test]
    fn even_load_is_a_parabola() {
        let points = guide(even()).points();
        assert_eq!(points.len(), 401);
        for p in &points {
            assert!((p.z - H * (1. - (p.x / A).powi(2))).abs() < 1e-9 && p.y == 0.);
        }
        assert!((points[200] - DVec3::Z * H).length() < 1e-9);
    }

    #[test]
    fn the_push_at_the_feet_follows_from_the_shape() {
        let push = |settings| guide(settings).chain_push().unwrap();
        for (ridge, outward, angle) in [(0., 0.3034, 58.76), (0.25, 0.3792, 52.82), (1., 0.6067, 39.49)] {
            let p = push(ChainSettings { ridge, ..even() });
            assert!((p.outward - outward).abs() < 1e-3, "{p:?}");
            for a in p.angles { assert!((a - angle).abs() < 0.05, "{p:?}"); }
        }
        // The catenary: load per length w, thrust w k, whole load 2 w k sinh(a / k).
        let (mut lo, mut hi) = (0.2, 50.);
        for _ in 0..200 {
            let k = (lo + hi) / 2.;
            if k * ((A / k).cosh() - 1.) > H { lo = k } else { hi = k }
        }
        assert!((push(ChainSettings { own_weight: true, ..even() }).outward - 0.5 / (A / lo).sinh()).abs() < 1e-3);
    }

    #[test]
    fn pushes_and_load_balance_when_the_feet_differ() {
        for own_weight in [false, true] {
            let settings = ChainSettings { own_weight, ridge: 0.2, ..even() };
            let guide = ConstructionGuide::chain_between(DVec3::ZERO, DVec3::new(3., 4., 1.), 2., settings).unwrap();
            let push = guide.chain_push().unwrap();
            let [a, b] = push.angles.map(|a| a.to_radians().tan() * push.outward);
            assert!((a + b - 1.).abs() < 1e-9, "{push:?}");
            // The angle is the direction of the drawn curve at the foot.
            let points = guide.points();
            for (angle, p, q) in [(push.angles[0], points[0], points[1]), (push.angles[1], points[400], points[399])] {
                let d = q - p;
                assert!((d.z.atan2(d.truncate().length()).to_degrees() - angle).abs() < 0.3, "{push:?}");
            }
        }
    }

    #[test]
    fn a_chain_that_does_not_stand_upright_has_no_push() {
        let mut model = Model::default();
        let id = model.add_chain(DVec3::X * -A, DVec3::X * A, H, even()).unwrap();
        let selected = BTreeSet::from([id]);
        model.rotate_selection(&selected, DVec3::ZERO, DVec3::Z, 30.).unwrap();
        assert!(model.guides[&id].chain_push().is_some());
        model.rotate_selection(&selected, DVec3::ZERO, DVec3::X, 30.).unwrap();
        assert!(model.guides[&id].chain_push().is_none());
        assert!(ConstructionGuide { origin: DVec3::ZERO, direction: None, chain: None, lath: None, circle: None, start: None, show_marks: false }.chain_push().is_none());
    }

    #[test]
    fn own_weight_matches_the_catenary() {
        let points = guide(ChainSettings { own_weight: true, ..even() }).points();
        // k from k (cosh(a / k) - 1) = h, by halving.
        let (mut lo, mut hi) = (0.2, 50.);
        for _ in 0..200 {
            let k = (lo + hi) / 2.;
            if k * ((A / k).cosh() - 1.) > H { lo = k } else { hi = k }
        }
        for p in &points {
            assert!((p.z - (H - lo * ((p.x / lo).cosh() - 1.))).abs() < 1e-4, "{p}");
        }
        let gap = largest(&points, &guide(even()).points());
        assert!((gap - 0.086).abs() < 0.001, "{gap}");
    }

    #[test]
    fn ridge_load_goes_from_round_to_straight() {
        let slope = |points: &[DVec3]| ((points[200].z - points[201].z) / (points[201].x - points[200].x)).atan().to_degrees();
        let ridge = |ridge| guide(ChainSettings { ridge, ..even() }).points();
        assert!(slope(&ridge(0.)) < 0.5);
        assert!((slope(&ridge(0.25)) - 18.3).abs() < 0.5, "{}", slope(&ridge(0.25)));
        for p in ridge(1.) {
            assert!((p.z - H * (1. - p.x.abs() / A)).abs() < 1e-9);
        }
        let mixed = guide(ChainSettings { ridge: 1., own_weight: true, ..even() }).points();
        assert!(largest(&mixed, &ridge(1.)) < 1e-9);
    }

    #[test]
    fn a_lighter_side_moves_the_curve() {
        assert!(guide(even()).lighter().is_none());
        let shown = guide(ChainSettings { one_side_lighter: true, ..even() });
        let [first, second] = shown.lighter().unwrap();
        let gap = largest(&second, &shown.points());
        assert!((gap - 0.186).abs() < 0.001, "{gap}");
        for (a, b) in first.iter().zip(second.iter().rev()) {
            assert!((a.z - b.z).abs() < 1e-9);
        }
    }

    #[test]
    fn feet_may_stand_at_different_heights() {
        let (start, end) = (DVec3::new(1., 2., 0.), DVec3::new(4., 6., 1.));
        let guide = ConstructionGuide::chain_between(start, end, 2., even()).unwrap();
        let points = guide.points();
        assert!(points[0].distance(start) < 1e-9 && points[400].distance(end) < 1e-9);
        assert!(points[200].distance(DVec3::new(2.5, 4., 2.5)) < 1e-9);
        assert!((guide.chain_height().unwrap() - 2.).abs() < 1e-9);
    }

    #[test]
    fn marks_lie_on_the_height_and_both_half_spans() {
        let marks = guide(even()).marks();
        assert_eq!(marks.len(), 9);
        let golden = (5_f64.sqrt() - 1.) / 2.;
        for p in [DVec3::Z * H * golden, DVec3::X * A * golden, DVec3::X * -A * 2. / 3., DVec3::Z * H / 2.] {
            assert!(marks.iter().any(|m| m.distance(p) < 1e-9), "{p}");
        }
        assert!(guide(ChainSettings { marks: false, ..even() }).marks().is_empty());
    }

    #[test]
    fn bad_chains_are_refused() {
        let mut model = Model::default();
        for (end, height) in [(DVec3::ZERO, 1.), (DVec3::Z, 1.), (DVec3::X, 0.), (DVec3::X, -1.), (DVec3::X, f64::NAN), (DVec3::X * f64::NAN, 1.)] {
            assert!(model.add_chain(DVec3::ZERO, end, height, even()).is_err(), "{end} {height}");
        }
        assert!(model.add_chain(DVec3::ZERO, DVec3::X, 1., ChainSettings { ridge: 1.1, ..even() }).is_err());
        assert_eq!(model, Model::default());
        let line = model.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
        assert!(model.set_chain(line, DVec3::ZERO, DVec3::X, 1., even()).is_err());
    }

    #[test]
    fn a_chain_can_be_changed_unless_it_is_locked() {
        let mut model = Model::default();
        let id = model.add_chain(DVec3::X * -A, DVec3::X * A, H, even()).unwrap();
        let settings = ChainSettings { ridge: 0.5, ..even() };
        model.set_chain(id, DVec3::X * -3., DVec3::X * 3., 1., settings).unwrap();
        let guide = &model.guides[&id];
        assert_eq!((guide.chain_width(), guide.chain_height()), (Some(6.), Some(1.)));
        assert_eq!(guide.chain.as_ref().unwrap().settings, settings);
        model.locked.insert(id);
        let before = model.clone();
        assert!(model.set_chain(id, DVec3::ZERO, DVec3::X, 1., even()).is_err());
        assert_eq!(model, before);
    }

    #[test]
    fn a_chain_follows_move_rotate_copy_and_groups() {
        let mut model = Model::default();
        let id = model.add_chain(DVec3::X * -A, DVec3::X * A, H, ChainSettings { own_weight: true, ..even() }).unwrap();
        let start = model.guides[&id].points();
        let selected = BTreeSet::from([id]);
        let same = |model: &Model, id: u64, f: &dyn Fn(DVec3) -> DVec3| {
            for (a, b) in model.guides[&id].points().iter().zip(&start) {
                assert!(a.distance(f(*b)) < 1e-6, "{a} {b}");
            }
        };
        let moving = crate::modeling::MovePreview::new(&model, &selected).unwrap();
        let mut preview = model.clone();
        moving.update(&mut preview, DVec3::Y).unwrap();
        model.move_selection(&selected, DVec3::Y).unwrap();
        assert_eq!(preview, model);
        same(&model, id, &|p| p + DVec3::Y);
        model.rotate_selection(&selected, DVec3::ZERO, DVec3::Z, 90.).unwrap();
        let turned = |p: DVec3| { let p = p + DVec3::Y; DVec3::new(-p.y, p.x, p.z) };
        same(&model, id, &turned);
        let (lo, hi) = model.selection_bounds(&selected).unwrap();
        assert!((lo.y + A).abs() < 1e-6 && (hi.y - A).abs() < 1e-6 && (hi.z - H).abs() < 1e-6);
        assert!((model.bounds().unwrap().1.z - H).abs() < 1e-6);
        let copy = model.copy_entities(&selected);
        let pasted = *model.paste_entities(&copy, DVec3::X * 2.).first().unwrap();
        same(&model, pasted, &|p| turned(p) + DVec3::X * 2.);
        // Linked components: a change in one shows in the other.
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let group = model.make_object(&BTreeSet::from([id, edge]), true, "Bent").unwrap();
        let copy = model.copy_entities(&BTreeSet::from([group]));
        let peer = *model.paste_entities(&copy, DVec3::X * 5.).first().unwrap();
        let chain_in = |model: &Model, object: u64| *model.objects[&object].entities.iter().find(|id| model.guides.contains_key(id)).unwrap();
        assert!(model.enter_object(group));
        let inner = chain_in(&model, group);
        let guide = model.guides[&inner].clone();
        model.set_chain(inner, guide.origin, guide.chain.as_ref().unwrap().end, 1., even()).unwrap();
        let (a, b) = (chain_in(&model, group), chain_in(&model, peer));
        assert!((model.guides[&b].chain_height().unwrap() - 1.).abs() < 1e-6);
        assert!(model.guides[&b].points()[100].distance(model.guides[&a].points()[100] + DVec3::X * 5.) < 1e-6);
        model.validate().unwrap();
    }

    #[test]
    fn projects_without_chains_are_saved_as_before() {
        let mut doc = Document::default();
        doc.model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        assert!(!serde_json::to_string(&doc).unwrap().contains("chain"));
        doc.model.add_chain(DVec3::ZERO, DVec3::X, 1., ChainSettings { ridge: 0.25, ..even() }).unwrap();
        let loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(loaded.model, doc.model);
    }

    #[test]
    fn picking_and_box_selection_use_the_curve() {
        let mut model = Model::default();
        let id = model.add_chain(DVec3::X * -A, DVec3::X * A, H, even()).unwrap();
        let (camera, size) = (Camera::default(), DVec2::new(900., 700.));
        let on = camera.project(DVec3::new(A / 2., 0., H * 0.75), size).unwrap();
        let pick = |at| crate::selection::pick_guide(&model, &camera, size, at, 6.);
        assert_eq!(pick(on), Some(id));
        assert_eq!(pick(camera.project(DVec3::new(0., 0., H / 3.), size).unwrap()), None);
        let around = |at: DVec2| crate::selection::box_select(&model, &camera, size, at - DVec2::splat(5.), at + DVec2::splat(5.));
        assert_eq!(around(on), BTreeSet::from([id]));
        assert!(around(camera.project(DVec3::new(0., 0., H / 3.), size).unwrap()).is_empty());
    }

    #[test]
    fn fit_measures_the_wood_around_the_chain() {
        let mut model = Model::default();
        // A beam lying across the middle half of the span, 100 mm to either side of the crown,
        // in front of the chain, as when the chain was drawn on the face of the timbers.
        let mut beam = |x0: f64, x1: f64, z0: f64, z1: f64| {
            let base = [DVec3::new(x0, 0., z0), DVec3::new(x1, 0., z0), DVec3::new(x1, 0.1, z0), DVec3::new(x0, 0.1, z0)];
            let before: BTreeSet<_> = model.edges.keys().chain(model.faces.keys()).copied().collect();
            for lift in [0., z1 - z0] {
                for i in 0..4 { model.add_edge(base[i] + DVec3::Z * lift, base[(i + 1) % 4] + DVec3::Z * lift).unwrap(); }
            }
            for p in base { model.add_edge(p, p + DVec3::Z * (z1 - z0)).unwrap(); }
            let new: BTreeSet<_> = model.edges.keys().chain(model.faces.keys()).filter(|id| !before.contains(id)).copied().collect();
            model.make_object(&new, false, "Beam").unwrap()
        };
        let collar = beam(-1.35, 1.35, H - 0.1, H + 0.1);
        let chain = guide(even());
        let fit = model.chain_fit(&chain, &BTreeSet::from([collar])).unwrap();
        // Inside while h (x / a)^2 < 0.1.
        let half = A * (0.1_f64 / H).sqrt();
        let (mut inside, mut whole) = (0., 0.);
        for i in 0..10_000 {
            let x = A * (i as f64 + 0.5) / 10_000.;
            let piece = (1. + (2. * H * x / A / A).powi(2)).sqrt();
            whole += piece;
            if x < half { inside += piece }
        }
        assert!((fit.inside - inside / whole).abs() < 0.005, "{} {}", fit.inside, inside / whole);
        // The feet are furthest: below and beside the collar's end.
        let far = DVec2::new(A - 1.35, H - 0.1).length();
        assert!((fit.furthest - far).abs() < 1e-6 && (fit.at.x.abs() - A).abs() < 1e-6, "{fit:?}");
        assert!(model.chain_fit(&chain, &BTreeSet::new()).is_none());
        let line = ConstructionGuide { origin: DVec3::ZERO, direction: Some(DVec3::X), chain: None, lath: None, circle: None, start: None, show_marks: false };
        assert!(model.chain_fit(&line, &BTreeSet::from([collar])).is_none());
    }
}
