//! A bent lath: a fair curve between two ends, or around pins. It lies in one
//! plane and is equally thick all along.
use crate::{ConstructionGuide, DVec2, DVec3, Model, chain::ChainPlane};
use std::f64::consts::{FRAC_PI_2, PI};

/// Straight pieces along a curve, about; even along a bow, so that the crown is a point.
const PIECES: usize = 400;
pub const MAX_PINS: usize = 200;
/// Pins closer than this are one.
const APART: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LathShape {
    /// Bent by a string between its ends; `top` stands over the middle between them.
    Bow { end: DVec3, top: DVec3 },
    /// Around the guide's origin and then these pins. An end is free, or held in a direction.
    Pins { pins: Vec<DVec3>, ends: [Option<DVec3>; 2] },
}

/// The part of a guide that makes it a lath; the guide's origin is its first end.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lath {
    /// Square to the plane the lath lies in.
    pub normal: DVec3,
    pub shape: LathShape,
    #[serde(default)]
    pub show_bend: bool,
}

/// Points along a lath, how much it bends at each (1/radius), and which are pins.
struct Curve {
    points: Vec<DVec3>,
    bends: Vec<f64>,
    pins: Vec<usize>,
}

/// Width and height of a bow for a given sine of half its end angle; for both, one unit of bend.
fn bow_size(k: f64) -> (f64, f64) {
    // The complete elliptic integrals K and E by the arithmetic-geometric mean.
    let (mut a, mut b, mut c, mut sum, mut power) = (1., (1. - k * k).sqrt(), k, 0.5 * k * k, 0.5);
    while c > 1e-16 {
        (a, b, c) = ((a + b) * 0.5, (a * b).sqrt(), (a - b) * 0.5);
        power *= 2.;
        sum += power * c * c;
    }
    let first = PI / (2. * a);
    (2. * (2. * first * (1. - sum) - first), 2. * k)
}

/// A lath bent by a string between its ends, for a width of 1: points from (0, 0) to (1, 0),
/// the way the lath runs there, and its bend.
fn bow(height: f64) -> Vec<(DVec2, DVec2, f64)> {
    // At 0.9089 the ends meet.
    let (mut lo, mut hi) = (0., 0.9089);
    for _ in 0..60 {
        let k = (lo + hi) * 0.5;
        let (width, rise) = bow_size(k);
        if width > 0. && rise / width < height { lo = k } else { hi = k }
    }
    let k = (lo + hi) * 0.5;
    let width = bow_size(k).0;
    let along = |phi: f64| {
        let s = (k * phi.sin()).powi(2);
        (1. - 2. * s) / (1. - s).sqrt()
    };
    let step = PI / PIECES as f64;
    let mut x = 0.;
    (0..=PIECES).map(|i| {
        let phi = -FRAC_PI_2 + step * i as f64;
        if i > 0 {
            x += step / 6. * (along(phi - step) + 4. * along(phi - step * 0.5) + along(phi));
        }
        let angle = -2. * (k * phi.sin()).asin();
        let bend = if i % PIECES == 0 { 0. } else { -2. * k * phi.cos() * width };
        let y = if i % PIECES == 0 { 0. } else { 2. * k * phi.cos() / width };
        (DVec2::new(x / width, y), DVec2::from_angle(angle), bend)
    }).collect()
}

/// The smooth curve through the pins, over the distances between them.
fn around(pins: &[DVec3], ends: [Option<DVec3>; 2], normal: DVec3) -> Curve {
    let n = pins.len() - 1;
    let h: Vec<f64> = pins.windows(2).map(|p| p[0].distance(p[1])).collect();
    let slope: Vec<DVec3> = pins.windows(2).zip(&h).map(|(p, h)| (p[1] - p[0]) / h).collect();
    // Second derivatives at the pins: below, on and above the diagonal, and the right side.
    let mut rows: Vec<(f64, f64, f64, DVec3)> = (0..=n).map(|i| match i {
        0 => ends[0].map_or((0., 1., 0., DVec3::ZERO), |d| (0., 2. * h[0], h[0], (slope[0] - d) * 6.)),
        i if i == n => ends[1].map_or((0., 1., 0., DVec3::ZERO), |d| (h[n - 1], 2. * h[n - 1], 0., (d - slope[n - 1]) * 6.)),
        i => (h[i - 1], 2. * (h[i - 1] + h[i]), h[i], (slope[i] - slope[i - 1]) * 6.),
    }).collect();
    for i in 1..=n {
        let (_, on, above, right) = rows[i - 1];
        let f = rows[i].0 / on;
        rows[i].1 -= f * above;
        rows[i].3 -= right * f;
    }
    let mut m = vec![DVec3::ZERO; n + 1];
    for i in (0..=n).rev() {
        let next = if i < n { m[i + 1] } else { DVec3::ZERO };
        m[i] = (rows[i].3 - next * rows[i].2) / rows[i].1;
    }
    let whole: f64 = h.iter().sum();
    let mut curve = Curve { points: vec![], bends: vec![], pins: vec![0] };
    for i in 0..n {
        // Four pieces or a multiple, so that drawing every fourth point meets the pins.
        let pieces = 4 * (PIECES as f64 / 4. * h[i] / whole).ceil().max(1.) as usize;
        for step in usize::from(i > 0)..=pieces {
            let b = step as f64 / pieces as f64;
            let a = 1. - b;
            let point = match step {
                0 => pins[i],
                s if s == pieces => pins[i + 1],
                _ => pins[i] * a + pins[i + 1] * b
                    + (m[i] * (a * a * a - a) + m[i + 1] * (b * b * b - b)) * (h[i] * h[i] / 6.),
            };
            let first = slope[i] + (m[i + 1] * (3. * b * b - 1.) - m[i] * (3. * a * a - 1.)) * (h[i] / 6.);
            let second = m[i] * a + m[i + 1] * b;
            curve.points.push(point);
            curve.bends.push(first.cross(second).dot(normal) / first.length().powi(3).max(1e-300));
        }
        curve.pins.push(curve.points.len() - 1);
    }
    curve
}

fn finite(p: DVec3) -> bool {
    p.is_finite() && p.abs().max_element() <= 1e10
}

impl Lath {
    pub(crate) fn valid(&self, start: DVec3) -> bool {
        let flat = |p: DVec3| finite(p) && (p - start).dot(self.normal).abs() <= 1e-6 * (1. + p.distance(start));
        if !self.normal.is_finite() || (self.normal.length() - 1.).abs() > 1e-7 {
            return false;
        }
        match &self.shape {
            LathShape::Bow { end, top } => {
                let rise = *top - (start + *end) * 0.5;
                flat(*end) && flat(*top) && (*end - start).cross(rise).length() > 1e-12
            }
            LathShape::Pins { pins, ends } => {
                let way = |d: &DVec3| d.is_finite() && (d.length() - 1.).abs() < 1e-7 && d.dot(self.normal).abs() < 1e-6;
                !pins.is_empty() && pins.len() < MAX_PINS && pins.iter().all(|p| flat(*p)) && ends.iter().flatten().all(way)
                    && std::iter::once(&start).chain(pins).zip(pins).all(|(a, b)| a.distance(*b) > 1e-9)
            }
        }
    }
    /// The lath with every point moved by `f`, as the guide's origin `start` is.
    pub(crate) fn map(&self, start: DVec3, f: impl Fn(DVec3) -> DVec3) -> Option<Self> {
        let way = |d: DVec3| f(start + d) - f(start);
        let (u, v) = self.normal.any_orthonormal_pair();
        let normal = (way(u).cross(way(v)) * u.cross(v).dot(self.normal).signum()).try_normalize()?;
        let shape = match &self.shape {
            LathShape::Bow { end, top } => LathShape::Bow { end: f(*end), top: f(*top) },
            LathShape::Pins { pins, ends } => {
                let mut held = [None; 2];
                for (held, end) in held.iter_mut().zip(ends) {
                    if let Some(d) = end { *held = Some(way(*d).try_normalize()?) }
                }
                LathShape::Pins { pins: pins.iter().map(|p| f(*p)).collect(), ends: held }
            }
        };
        Some(Self { normal, shape, show_bend: self.show_bend })
    }
    pub(crate) fn shift(&mut self, offset: DVec3) {
        match &mut self.shape {
            LathShape::Bow { end, top } => { *end += offset; *top += offset }
            LathShape::Pins { pins, .. } => for p in pins { *p += offset },
        }
    }
    fn curve(&self, start: DVec3) -> Curve {
        match &self.shape {
            LathShape::Bow { end, top } => {
                let (chord, rise) = (*end - start, *top - (start + *end) * 0.5);
                let height = rise.length() / chord.length();
                // The bow is calculated for a width of 1; `up` is as long there as `chord`.
                let up = rise / height;
                let (mut points, mut bends) = (vec![], vec![]);
                for (p, way, bend) in bow(height) {
                    points.push(start + chord * p.x + up * p.y);
                    let first = chord * way.x + up * way.y;
                    let second = (up * way.x - chord * way.y) * bend;
                    bends.push(first.cross(second).dot(self.normal) / first.length().powi(3));
                }
                points[PIECES / 2] = *top;
                points[PIECES] = *end;
                Curve { points, bends, pins: vec![0, PIECES / 2, PIECES] }
            }
            LathShape::Pins { pins, ends } => {
                let all: Vec<DVec3> = std::iter::once(start).chain(pins.iter().copied()).collect();
                around(&all, *ends, self.normal)
            }
        }
    }
    pub(crate) fn plane(&self, start: DVec3) -> ChainPlane {
        let end = match &self.shape {
            LathShape::Bow { end, .. } => *end,
            LathShape::Pins { pins, .. } => pins[pins.len() - 1],
        };
        let along = end - start;
        let u = (along - self.normal * along.dot(self.normal)).try_normalize().unwrap_or(self.normal.any_orthonormal_vector());
        ChainPlane { origin: start, u, v: self.normal.cross(u), n: self.normal }
    }
}

/// `p` put square onto the plane through `origin`.
pub fn onto_plane(p: DVec3, origin: DVec3, normal: DVec3) -> DVec3 {
    p - normal * (p - origin).dot(normal)
}

/// The plane that stands upright through two points; of the many through two points straight
/// above each other, the one that `toward` looks at most.
pub fn upright(start: DVec3, end: DVec3, toward: DVec3) -> DVec3 {
    let across = (end - start).cross(DVec3::Z);
    if across.length() > 1e-6 * (end - start).length() {
        return across.normalize();
    }
    toward.with_z(0.).try_normalize().unwrap_or(DVec3::Y)
}

impl ConstructionGuide {
    fn with_lath(origin: DVec3, normal: DVec3, shape: LathShape) -> Result<Self, &'static str> {
        let lath = Some(Lath { normal, shape, show_bend: false });
        let guide = Self { origin, direction: None, chain: None, lath, circle: None, start: None, show_marks: false };
        if guide.valid() { Ok(guide) } else { Err(tr!("core.guides.invalid_guide_coordinates")) }
    }
    /// A lath bent by a string between its ends. It rises square to the line between them, in the
    /// plane square to `normal`, as far as `top` lies from that line.
    pub fn bow_between(start: DVec3, end: DVec3, top: DVec3, normal: DVec3) -> Result<Self, &'static str> {
        let normal = normal.try_normalize().ok_or(tr!("core.guides.invalid_guide_coordinates"))?;
        let end = onto_plane(end, start, normal);
        let chord = end - start;
        if chord.length() < APART {
            return Err(tr!("core.lath.place_the_ends_apart"));
        }
        let middle = (start + end) * 0.5;
        let up = normal.cross(chord).normalize();
        let height = (top - middle).dot(up);
        if height.is_nan() || height.abs() < APART {
            return Err(tr!("core.lath.the_height_must_be_above_zero"));
        }
        if height.abs() > chord.length() * (0.5 + 1e-9) {
            return Err(tr!("core.lath.at_most_half_as_high_as_wide"));
        }
        Self::with_lath(start, normal, LathShape::Bow { end, top: middle + up * height })
    }
    /// A lath around pins, which are put square onto the plane through the first.
    pub fn lath_around(pins: &[DVec3], normal: DVec3, ends: [Option<DVec3>; 2]) -> Result<Self, &'static str> {
        let invalid = tr!("core.guides.invalid_guide_coordinates");
        let normal = normal.try_normalize().ok_or(invalid)?;
        let [start, rest @ ..] = pins else { return Err(tr!("core.lath.place_two_pins")) };
        if rest.is_empty() {
            return Err(tr!("core.lath.place_two_pins"));
        }
        if pins.len() > MAX_PINS {
            return Err(tr!("core.lath.at_most_200_pins"));
        }
        let rest: Vec<DVec3> = rest.iter().map(|p| onto_plane(*p, *start, normal)).collect();
        if std::iter::once(start).chain(&rest).zip(&rest).any(|(a, b)| a.distance(*b) < APART) {
            return Err(tr!("core.lath.place_the_pins_apart"));
        }
        let mut held = [None; 2];
        for (held, end) in held.iter_mut().zip(ends) {
            if let Some(d) = end {
                let d = d - normal * d.dot(normal);
                if d.length().is_nan() || d.length() < 1e-6 { return Err(tr!("core.lath.hold_the_end_along_the_plane")) }
                *held = Some(d.normalize());
            }
        }
        Self::with_lath(*start, normal, LathShape::Pins { pins: rest, ends: held })
    }
    /// A chain, a lath or a circle: something with points along it.
    pub fn is_curve(&self) -> bool {
        self.chain.is_some() || self.lath.is_some() || self.circle.is_some()
    }
    pub(crate) fn lath_points(&self) -> Option<Vec<DVec3>> {
        self.lath.as_ref().map(|l| l.curve(self.origin).points)
    }
    /// The pins of a lath with its ends; both ends of a bow with the crown between them.
    pub fn lath_pins(&self) -> Vec<DVec3> {
        match self.lath.as_ref().map(|l| &l.shape) {
            None => vec![],
            Some(LathShape::Bow { end, top }) => vec![self.origin, *top, *end],
            Some(LathShape::Pins { pins, .. }) => std::iter::once(self.origin).chain(pins.iter().copied()).collect(),
        }
    }
    /// How much a lath bends at each of its points: 1/radius, with a sign for the side.
    pub fn lath_bends(&self) -> Vec<f64> {
        self.lath.as_ref().map(|l| l.curve(self.origin).bends).unwrap_or_default()
    }
    /// The smallest radius of a lath, and where; none when it is straight.
    pub fn tightest(&self) -> Option<(f64, DVec3)> {
        let curve = self.lath.as_ref()?.curve(self.origin);
        let (bend, at) = curve.bends.iter().map(|b| b.abs()).zip(&curve.points).max_by(|a, b| a.0.total_cmp(&b.0))?;
        let length: f64 = curve.points.windows(2).map(|p| p[0].distance(p[1])).sum();
        (bend * length > 1e-6).then_some((1. / bend, *at))
    }
    /// How far a lath would move at each pin with that pin pulled out; none for its ends and for a bow.
    pub fn pin_moves(&self) -> Vec<Option<f64>> {
        let all = self.lath_pins();
        let Some(Lath { normal, shape: LathShape::Pins { ends, .. }, .. }) = &self.lath else {
            return vec![None; all.len()];
        };
        (0..all.len()).map(|i| {
            if i == 0 || i + 1 == all.len() { return None }
            let mut left = all.clone();
            left.remove(i);
            // The pins beside it may stand at the same place.
            if left[i - 1].distance(left[i]) < APART { return None }
            around(&left, *ends, *normal).points.windows(2).map(|p| {
                let along = p[1] - p[0];
                let t = ((all[i] - p[0]).dot(along) / along.length_squared().max(1e-300)).clamp(0., 1.);
                all[i].distance(p[0] + along * t)
            }).min_by(f64::total_cmp)
        }).collect()
    }
    /// Which of a lath's points its pins are.
    pub fn lath_pin_points(&self) -> Vec<usize> {
        self.lath.as_ref().map(|l| l.curve(self.origin).pins).unwrap_or_default()
    }
    /// The direction in which a lath runs at its first or last point, from first to last.
    pub fn lath_way(&self, last: bool) -> Option<DVec3> {
        let points = self.lath_points()?;
        let n = points.len();
        let (a, b) = if last { (points[n - 2], points[n - 1]) } else { (points[0], points[1]) };
        (b - a).try_normalize()
    }
    /// Lines square to a lath on the outside of its bend, longer where it bends more.
    pub fn bend_lines(&self) -> Vec<[DVec3; 2]> {
        let (Some(lath), Some((radius, _))) = (&self.lath, self.tightest()) else { return vec![] };
        let curve = lath.curve(self.origin);
        let length: f64 = curve.points.windows(2).map(|p| p[0].distance(p[1])).sum();
        let last = curve.points.len() - 1;
        (0..=60).filter_map(|i| {
            let i = i * last / 60;
            let way = (curve.points[(i + 1).min(last)] - curve.points[i.max(1) - 1]).try_normalize()?;
            let out = way.cross(lath.normal) * (curve.bends[i] * radius * length / 8.);
            (out.length() > length * 1e-3).then_some([curve.points[i], curve.points[i] + out])
        }).collect()
    }
    fn bending_as(mut self, old: &Lath) -> Self {
        if let Some(lath) = &mut self.lath { lath.show_bend = old.show_bend }
        self
    }
    /// The lath with one of its pins (as `lath_pins` counts them) at another place. Moving the end
    /// of a bow keeps its height, as far as its new width allows.
    pub fn with_pin(&self, pin: usize, at: DVec3) -> Result<Self, &'static str> {
        let lath = self.lath.as_ref().ok_or(tr!("core.lath.choose_a_lath"))?;
        let mut pins = self.lath_pins();
        *pins.get_mut(pin).ok_or(tr!("core.lath.choose_a_lath"))? = onto_plane(at, self.origin, lath.normal);
        Ok(match &lath.shape {
            LathShape::Pins { ends, .. } => Self::lath_around(&pins, lath.normal, *ends)?,
            LathShape::Bow { end, top } => {
                let [start, over, last] = pins[..] else { unreachable!() };
                if pin == 1 { return Ok(Self::bow_between(start, last, over, lath.normal)?.bending_as(lath)) }
                let up = lath.normal.cross(*end - self.origin).normalize();
                let height = (*top - (self.origin + *end) * 0.5).dot(up);
                let half = start.distance(last) * 0.5;
                let up = lath.normal.cross(last - start).try_normalize().ok_or(tr!("core.lath.place_the_ends_apart"))?;
                Self::bow_between(start, last, (start + last) * 0.5 + up * height.clamp(-half, half), lath.normal)?
            }
        }.bending_as(lath))
    }
    /// The lath with another pin at the place on it nearest to `at`, and which pin that is. A bow
    /// then runs around pins: its ends, its crown and the new one.
    pub fn with_new_pin(&self, at: DVec3) -> Result<(Self, usize), &'static str> {
        let lath = self.lath.as_ref().ok_or(tr!("core.lath.choose_a_lath"))?;
        let curve = lath.curve(self.origin);
        let (_, piece, point) = curve.points.windows(2).enumerate().map(|(i, p)| {
            let along = p[1] - p[0];
            let on = p[0] + along * ((at - p[0]).dot(along) / along.length_squared().max(1e-300)).clamp(0., 1.);
            (on.distance(at), i, on)
        }).min_by(|a, b| a.0.total_cmp(&b.0)).ok_or(tr!("core.lath.choose_a_lath"))?;
        let pin = curve.pins.iter().filter(|i| **i <= piece).count();
        let mut pins = self.lath_pins();
        pins.insert(pin, point);
        let ends = match &lath.shape { LathShape::Pins { ends, .. } => *ends, LathShape::Bow { .. } => [None; 2] };
        Ok((Self::lath_around(&pins, lath.normal, ends)?.bending_as(lath), pin))
    }
    /// The lath with a pin pulled out; none for a bow and when fewer than two would be left.
    pub fn without_pin(&self, pin: usize) -> Option<Self> {
        let lath = self.lath.as_ref()?;
        let LathShape::Pins { ends, .. } = &lath.shape else { return None };
        let mut pins = self.lath_pins();
        if pins.len() < 3 || pin >= pins.len() { return None }
        pins.remove(pin);
        Some(Self::lath_around(&pins, lath.normal, *ends).ok()?.bending_as(lath))
    }
    /// The lath around pins with its first or last end held in a direction, or free.
    pub fn with_end(&self, last: bool, held: Option<DVec3>) -> Result<Self, &'static str> {
        let lath = self.lath.as_ref().ok_or(tr!("core.lath.choose_a_lath"))?;
        let mut ends = match &lath.shape { LathShape::Pins { ends, .. } => *ends, LathShape::Bow { .. } => [None; 2] };
        ends[usize::from(last)] = held;
        Ok(Self::lath_around(&self.lath_pins(), lath.normal, ends)?.bending_as(lath))
    }
}

impl Model {
    pub fn add_lath(&mut self, lath: ConstructionGuide) -> Result<u64, &'static str> {
        if lath.lath.is_none() {
            return Err(tr!("core.lath.choose_a_lath"));
        }
        self.insert_guide(lath)
    }
    /// Change a lath in place.
    pub fn set_lath(&mut self, id: u64, lath: ConstructionGuide) -> Result<(), &'static str> {
        if self.edit_context.is_some() {
            return self.edit_in_context(|model| model.set_lath(id, lath));
        }
        if lath.lath.is_none() || self.guides.get(&id).is_none_or(|g| g.lath.is_none()) {
            return Err(tr!("core.lath.choose_a_lath"));
        }
        if self.is_locked(id) {
            return Err(tr!("core.modeling.unlock_the_selection_before_editing_it"));
        }
        if !lath.valid() {
            return Err(tr!("core.guides.invalid_guide_coordinates"));
        }
        self.guides.insert(id, lath);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Camera, ChainSettings, Document};
    use std::collections::BTreeSet;

    const BRACE: [(f64, f64); 5] = [(0., 0.), (0.4, 0.18), (0.8, 0.27), (1.2, 0.25), (1.5, 0.15)];
    /// Upright, seen from the front.
    fn upright(points: &[(f64, f64)]) -> Vec<DVec3> {
        points.iter().map(|(x, z)| DVec3::new(*x, 0., *z)).collect()
    }
    fn pins(points: &[(f64, f64)]) -> ConstructionGuide {
        ConstructionGuide::lath_around(&upright(points), DVec3::Y, [None; 2]).unwrap()
    }
    fn bow_of(width: f64, height: f64) -> ConstructionGuide {
        ConstructionGuide::bow_between(DVec3::ZERO, DVec3::X * width, DVec3::new(width / 2., 0., height), DVec3::Y).unwrap()
    }
    fn to_line(p: DVec3, line: &[DVec3]) -> f64 {
        line.windows(2).map(|q| {
            let along = q[1] - q[0];
            p.distance(q[0] + along * ((p - q[0]).dot(along) / along.length_squared()).clamp(0., 1.))
        }).fold(f64::INFINITY, f64::min)
    }
    fn largest(a: &[DVec3], b: &[DVec3]) -> f64 {
        a.iter().map(|p| to_line(*p, b)).fold(0., f64::max)
    }
    fn height_at(points: &[DVec3], x: f64) -> f64 {
        points.windows(2).find(|p| p[0].x <= x && x <= p[1].x)
            .map(|p| p[0].z + (p[1].z - p[0].z) * (x - p[0].x) / (p[1].x - p[0].x)).unwrap()
    }

    // The expected numbers come from separate calculations with SciPy.
    #[test]
    fn a_bow_is_a_bent_lath() {
        for (height, radius, angle, quarter) in [(0.6, 1.7435, 34.11, 0.14639), (1.5, 1.1547, 69.48, 0.41151)] {
            let guide = bow_of(3., height);
            let points = guide.points();
            let (tightest, at) = guide.tightest().unwrap();
            assert!((tightest - radius).abs() < 1e-3, "{tightest}");
            assert!(at.distance(DVec3::new(1.5, 0., height)) < 1e-9, "{at}");
            let d = points[1] - points[0];
            assert!((d.z.atan2(d.x).to_degrees() - angle).abs() < 0.05, "{}", d.z.atan2(d.x).to_degrees());
            assert!((height_at(&points, 0.75) - 3. * quarter).abs() < 5e-4);
            let bends = guide.lath_bends();
            assert!(bends[0].abs() < 1e-9 && bends[400].abs() < 1e-9 && bends.len() == points.len());
            assert!(points[0].distance(DVec3::ZERO) < 1e-12 && points[400].distance(DVec3::X * 3.) < 1e-12);
            // The calculated curve meets the given ends and crown by itself.
            assert!(points[399].distance(points[400]) < 0.02 && points[199].distance(points[200]) < 0.02);
        }
    }

    #[test]
    fn a_bow_is_neither_circle_nor_chain() {
        let bow = bow_of(3., 0.6).points();
        let radius = (1.5 * 1.5 + 0.36) / 1.2;
        let circle = bow.iter().map(|p| (p.distance(DVec3::new(1.5, 0., 0.6 - radius)) - radius).abs()).fold(0., f64::max);
        assert!((circle - 0.0362).abs() < 1e-3, "{circle}");
        let chain = ConstructionGuide::chain_between(DVec3::ZERO, DVec3::X * 3., 0.6, ChainSettings::default()).unwrap();
        let chain = largest(&chain.points(), &bow);
        assert!((chain - 0.0155).abs() < 1e-3, "{chain}");
        let three = largest(&pins(&[(0., 0.), (1.5, 0.6), (3., 0.)]).points(), &bow);
        assert!((three - 0.0256).abs() < 1e-3, "{three}");
    }

    #[test]
    fn pins_give_a_fair_curve() {
        let ridge = [(0., 0.), (1.5, -0.06), (3., -0.09), (4.5, -0.07), (6., 0.)];
        let arch = [(0., 0.), (0.5, 0.8), (1.5, 1.2), (2.5, 0.8), (3., 0.)];
        for (given, radius, at) in [(BRACE, 1.03, Some(3)), (ridge, 36.273, Some(3)), (arch, 1.287, None)] {
            let guide = pins(&given);
            let (tightest, place) = guide.tightest().unwrap();
            assert!((tightest / radius - 1.).abs() < 5e-3, "{tightest}");
            let all = guide.lath_pins();
            if let Some(i) = at { assert!(place.distance(all[i]) < 1e-9, "{place}"); }
            let points = guide.points();
            assert_eq!((points.len() - 1) % 4, 0);
            for (pin, i) in all.iter().zip(guide.lath_pin_points()) {
                assert!(points[i].distance(*pin) < 1e-9 && i % 4 == 0);
            }
            assert_eq!(guide.lath_bends().len(), points.len());
        }
    }

    #[test]
    fn pulling_a_pin_shows_what_it_does() {
        let moves = pins(&BRACE).pin_moves();
        assert_eq!((moves[0], moves[4]), (None, None));
        for (found, expected) in moves[1..4].iter().zip([8.57, 1.38, 19.78]) {
            assert!((found.unwrap() * 1000. - expected).abs() < 0.05, "{moves:?}");
        }
        assert_eq!(bow_of(3., 0.6).pin_moves(), [None; 3]);
    }

    #[test]
    fn a_held_end_keeps_its_direction() {
        let guide = ConstructionGuide::lath_around(&upright(&[(0., 0.), (1.5, 1.2)]), DVec3::Y, [None, Some(DVec3::X * 2.)]).unwrap();
        let points = guide.points();
        assert!((height_at(&points, 0.75) - 0.895).abs() < 5e-4, "{}", height_at(&points, 0.75));
        assert!((guide.tightest().unwrap().0 - 0.987).abs() < 2e-3);
        let last = points[points.len() - 1] - points[points.len() - 2];
        assert!(last.z.abs() / last.x < 0.01);
        let both = ConstructionGuide::lath_around(&upright(&[(0., 0.), (1., 1.)]), DVec3::Y, [Some(DVec3::Z), Some(DVec3::X)]).unwrap();
        let first = both.points()[1];
        assert!(first.x.abs() / first.z < 0.01);
    }

    #[test]
    fn pins_on_a_circle_stay_close() {
        let quarter: Vec<(f64, f64)> = (0..7).map(|i| (i as f64 * FRAC_PI_2 / 6.).sin_cos()).map(|(s, c)| (2. * c, 2. * s)).collect();
        let off = pins(&quarter).points().iter().map(|p| (p.length() - 2.).abs()).fold(0., f64::max);
        assert!((off - 0.00676).abs() < 1e-4, "{off}");
    }

    #[test]
    fn a_straight_lath_has_no_tightest_radius() {
        let guide = pins(&[(0., 0.), (0.1, 0.1), (1., 1.), (3., 3.)]);
        assert!(guide.tightest().is_none());
        assert!(guide.pin_moves()[1].unwrap() < 1e-9);
        assert!(guide.points().iter().all(|p| (p.x - p.z).abs() < 1e-12));
    }

    #[test]
    fn pins_are_put_onto_the_plane() {
        let guide = ConstructionGuide::lath_around(&[DVec3::Y, DVec3::new(1., 3., 0.5), DVec3::new(2., -1., 0.)], DVec3::Y * 2., [None; 2]).unwrap();
        assert_eq!(guide.lath_pins(), [DVec3::Y, DVec3::new(1., 1., 0.5), DVec3::new(2., 1., 0.)]);
        // The bow rises square to the line between its ends, whatever lies under the pointer.
        let bow = ConstructionGuide::bow_between(DVec3::ZERO, DVec3::X * 2., DVec3::new(1.7, 4., -0.5), DVec3::Y).unwrap();
        assert!(bow.lath_pins()[1].distance(DVec3::new(1., 0., -0.5)) < 1e-12);
    }

    #[test]
    fn bad_laths_are_refused() {
        let bow = |end, top| ConstructionGuide::bow_between(DVec3::ZERO, end, top, DVec3::Y);
        for (end, top) in [(DVec3::ZERO, DVec3::Z), (DVec3::Y, DVec3::Z), (DVec3::X, DVec3::X * 0.5), (DVec3::X, DVec3::new(0.5, 0., 0.51)),
            (DVec3::X, DVec3::NAN), (DVec3::NAN, DVec3::Z), (DVec3::X * 1e11, DVec3::Z)] {
            assert!(bow(end, top).is_err(), "{end} {top}");
        }
        assert!(bow(DVec3::X, DVec3::new(0.5, 0., 0.5)).is_ok());
        let around = |pins: &[DVec3]| ConstructionGuide::lath_around(pins, DVec3::Y, [None; 2]);
        let many: Vec<DVec3> = (0..=MAX_PINS).map(|i| DVec3::X * i as f64).collect();
        for bad in [&[][..], &[DVec3::X], &[DVec3::ZERO, DVec3::X, DVec3::X], &[DVec3::ZERO, DVec3::Y], &[DVec3::ZERO, DVec3::NAN], &many] {
            assert!(around(bad).is_err());
        }
        assert!(around(&many[1..]).is_ok());
        assert!(ConstructionGuide::lath_around(&[DVec3::ZERO, DVec3::X], DVec3::Y, [Some(DVec3::Y), None]).is_err());
        assert!(ConstructionGuide::lath_around(&[DVec3::ZERO, DVec3::X], DVec3::ZERO, [None; 2]).is_err());
        let mut model = Model::default();
        let line = model.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
        assert!(model.set_lath(line, pins(&BRACE)).is_err() && model.add_lath(model.guides[&line].clone()).is_err());
        let id = model.add_lath(pins(&BRACE)).unwrap();
        model.locked.insert(id);
        let before = model.clone();
        assert!(model.set_lath(id, bow_of(1., 0.2)).is_err());
        assert_eq!(model, before);
    }

    #[test]
    fn a_lath_follows_move_rotate_mirror_scale_copy_and_groups() {
        let held = ConstructionGuide::lath_around(&upright(&BRACE), DVec3::Y, [Some(DVec3::Z), None]).unwrap();
        for guide in [bow_of(3., 0.6), held] {
            let mut model = Model::default();
            let id = model.add_lath(guide).unwrap();
            let start = model.guides[&id].points();
            let selected = BTreeSet::from([id]);
            let same = |model: &Model, id: u64, f: &dyn Fn(DVec3) -> DVec3| {
                for (a, b) in model.guides[&id].points().iter().zip(&start) { assert!(a.distance(f(*b)) < 1e-6, "{a} {b}"); }
            };
            let moving = crate::modeling::MovePreview::new(&model, &selected).unwrap();
            let mut preview = model.clone();
            moving.update(&mut preview, DVec3::Y).unwrap();
            model.move_selection(&selected, DVec3::Y).unwrap();
            assert_eq!(preview, model);
            model.rotate_selection(&selected, DVec3::ZERO, DVec3::Z, 90.).unwrap();
            let turned = |p: DVec3| { let p = p + DVec3::Y; DVec3::new(-p.y, p.x, p.z) };
            same(&model, id, &turned);
            assert!(model.guides[&id].lath.as_ref().unwrap().normal.dot(DVec3::X).abs() > 1. - 1e-9);
            let copy = model.copy_entities(&selected);
            let pasted = *model.paste_entities(&copy, DVec3::X * 2.).first().unwrap();
            same(&model, pasted, &|p| turned(p) + DVec3::X * 2.);
            // Mirrored, leaning, and scaled unevenly: still through every moved pin, with the same kind of ends.
            let uneven = |p: DVec3| DVec3::new(-2. * p.x, p.y + 0.3 * p.x, 0.5 * p.z + 1.);
            let guide = &model.guides[&pasted];
            let mapped = guide.map(uneven).unwrap();
            assert!(mapped.valid());
            let points = mapped.points();
            for (pin, i) in guide.lath_pins().iter().zip(mapped.lath_pin_points()) { assert!(points[i].distance(uneven(*pin)) < 1e-9); }
            assert!(guide.map(|p| p * DVec3::new(0., 0., 1.)).is_none());
            // Linked components: a change in one shows in the other.
            let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
            let group = model.make_object(&BTreeSet::from([id, edge]), true, "Arch").unwrap();
            let copy = model.copy_entities(&BTreeSet::from([group]));
            let peer = *model.paste_entities(&copy, DVec3::X * 5.).first().unwrap();
            let lath_in = |model: &Model, object: u64| *model.objects[&object].entities.iter().find(|id| model.guides.contains_key(id)).unwrap();
            assert!(model.enter_object(group));
            let inner = lath_in(&model, group);
            model.set_lath(inner, bow_of(2., 0.3)).unwrap();
            let (a, b) = (lath_in(&model, group), lath_in(&model, peer));
            assert!(model.guides[&b].points()[100].distance(model.guides[&a].points()[100] + DVec3::X * 5.) < 1e-6);
            model.validate().unwrap();
        }
    }

    #[test]
    fn pins_are_moved_added_and_pulled() {
        let guide = pins(&BRACE);
        let moved = guide.with_pin(2, DVec3::new(0.8, 5., 0.4)).unwrap();
        assert_eq!(moved.lath_pins()[2], DVec3::new(0.8, 0., 0.4));
        assert!(guide.with_pin(2, guide.lath_pins()[3]).is_err() && guide.with_pin(9, DVec3::ZERO).is_err());
        assert_eq!(guide.with_pin(0, DVec3::NEG_X).unwrap().origin, DVec3::NEG_X);
        // On the curve between the second and third, without changing it much.
        let (more, pin) = guide.with_new_pin(DVec3::new(0.6, 0.1, 0.3)).unwrap();
        assert_eq!((pin, more.lath_pins().len()), (2, 6));
        assert!(largest(&more.points(), &guide.points()) < 2e-3);
        assert_eq!(more.without_pin(2).unwrap(), guide);
        assert!(pins(&[(0., 0.), (1., 0.)]).without_pin(0).is_none());
        // A bow keeps its height when an end moves, as far as it can, and its side.
        let down = ConstructionGuide::bow_between(DVec3::ZERO, DVec3::X * 3., DVec3::new(1.5, 0., -0.6), DVec3::Y).unwrap();
        assert!(down.with_pin(2, DVec3::X * 2.).unwrap().lath_pins()[1].distance(DVec3::new(1., 0., -0.6)) < 1e-12);
        assert!(down.with_pin(2, DVec3::X).unwrap().lath_pins()[1].distance(DVec3::new(0.5, 0., -0.5)) < 1e-12);
        assert!(down.with_pin(0, DVec3::X * 3.).is_err());
        assert!((down.with_pin(1, DVec3::new(0.2, 0., 0.4)).unwrap().lath_pins()[1].z - 0.4).abs() < 1e-12);
        // With a pin it runs around its ends, its crown and that pin.
        let bow = bow_of(3., 0.6);
        let (round, pin) = bow.with_new_pin(bow.points()[100]).unwrap();
        assert_eq!((pin, round.lath_pins().len()), (1, 4));
        assert!(largest(&round.points(), &bow.points()) < 0.025, "{}", largest(&round.points(), &bow.points()));
        let held = guide.with_end(true, Some(DVec3::X)).unwrap();
        assert!(held.lath_way(true).unwrap().distance(DVec3::X) < 0.02);
        assert_eq!(held.with_end(true, None).unwrap(), guide);
    }

    #[test]
    fn bend_lines_grow_with_the_bend_on_its_outside() {
        let guide = pins(&BRACE);
        let lines = guide.bend_lines();
        let length: f64 = guide.points().windows(2).map(|p| p[0].distance(p[1])).sum();
        let longest = lines.iter().max_by(|a, b| a[0].distance(a[1]).total_cmp(&b[0].distance(b[1]))).unwrap();
        assert!((longest[0].distance(longest[1]) / length - 0.125).abs() < 0.01);
        assert!((longest[0].x - 1.2).abs() < 0.03 && longest[1].z > longest[0].z);
        // None at the free ends.
        assert!(lines[0][0].distance(DVec3::ZERO) > 0.005);
        for [a, b] in bow_of(3., 0.6).bend_lines() { assert!(b.z > a.z || (b.z - a.z).abs() < 1e-6); }
        assert!(pins(&[(0., 0.), (1., 1.)]).bend_lines().is_empty());
    }

    #[test]
    fn projects_without_laths_are_saved_as_before() {
        let mut doc = Document::default();
        doc.model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        doc.model.add_chain(DVec3::ZERO, DVec3::X, 1., ChainSettings::default()).unwrap();
        assert!(!serde_json::to_string(&doc).unwrap().contains("lath"));
        doc.model.add_lath(bow_of(3., 0.6)).unwrap();
        doc.model.add_lath(ConstructionGuide::lath_around(&upright(&BRACE), DVec3::Y, [None, Some(DVec3::X)]).unwrap()).unwrap();
        let loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(loaded.model, doc.model);
    }

    #[test]
    fn picking_and_box_selection_use_the_lath() {
        let mut model = Model::default();
        let id = model.add_lath(bow_of(3., 0.6)).unwrap();
        let (camera, size) = (Camera::default(), DVec2::new(900., 700.));
        let on = camera.project(model.guides[&id].points()[120], size).unwrap();
        let off = camera.project(DVec3::new(1.5, 0., 0.2), size).unwrap();
        let pick = |at| crate::selection::pick_guide(&model, &camera, size, at, 6.);
        assert_eq!((pick(on), pick(off)), (Some(id), None));
        let around = |at: DVec2| crate::selection::box_select(&model, &camera, size, at - DVec2::splat(5.), at + DVec2::splat(5.));
        assert_eq!(around(on), BTreeSet::from([id]));
        assert!(around(off).is_empty());
        let guide = &model.guides[&id];
        let crown = camera.project(DVec3::new(1.5, 0., 0.6), size).unwrap();
        assert_eq!(guide.chain_at(&camera, size, crown, 8., |_| true), Some((DVec3::new(1.5, 0., 0.6), true)));
        assert!(!guide.chain_at(&camera, size, on, 8., |_| true).unwrap().1);
        assert!(guide.chain_push().is_none() && guide.marks().is_empty() && !guide.is_point());
    }

    #[test]
    fn fit_measures_wood_around_a_lath() {
        let mut model = Model::default();
        // A board 200 mm high in front of a straight lath, covering its first half.
        let base = upright(&[(0., -0.1), (1., -0.1), (1., 0.1), (0., 0.1)]);
        for i in 0..4 { model.add_edge(base[i] + DVec3::Y * 0.3, base[(i + 1) % 4] + DVec3::Y * 0.3).unwrap(); }
        let parts: BTreeSet<u64> = model.faces.keys().copied().collect();
        assert_eq!(parts.len(), 1);
        let fit = model.chain_fit(&pins(&[(0., 0.), (2., 0.)]), &parts).unwrap();
        assert!((fit.inside - 0.5).abs() < 0.01 && (fit.furthest - 1.).abs() < 1e-9 && (fit.at.x - 2.).abs() < 1e-9, "{fit:?}");
    }
}
