//! Circles and arcs struck around a centre, as guides.
use crate::{ConstructionGuide, DVec2, DVec3, Model};
use std::f64::consts::TAU;

/// A circle around the guide's origin, or the part of it that a compass was swept over.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CircleGuide {
    pub normal: DVec3,
    /// Where it begins; its distance from the centre is the radius.
    pub begin: DVec3,
    /// In radians, counter-clockwise seen from the tip of the normal; a full turn is a circle.
    pub sweep: f64,
}

/// How many straight pieces a full circle is drawn with.
const PIECES: f64 = 720.;
const SMALLEST: f64 = 1e-6;

impl CircleGuide {
    pub fn valid(&self, centre: DVec3) -> bool {
        let arm = self.begin - centre;
        self.begin.is_finite() && self.begin.abs().max_element() <= 1e10
            && self.normal.is_finite() && (self.normal.length() - 1.).abs() < 1e-7
            && arm.length() >= SMALLEST
            && arm.dot(self.normal).abs() <= 1e-7 * arm.length()
            && self.sweep > 0. && self.sweep <= TAU
    }
    /// The circle with every point moved by `f`; None when that makes it an ellipse.
    pub(crate) fn map(&self, centre: DVec3, f: impl Fn(DVec3) -> DVec3) -> Option<Self> {
        let arm = self.begin - centre;
        let at = f(centre);
        let begin = f(self.begin);
        let (a, b) = (begin - at, f(centre + self.normal.cross(arm)) - at);
        let round = a.length();
        ((b.length() - round).abs() <= 1e-9 * round && a.dot(b).abs() <= 1e-9 * round * round).then_some(())?;
        Some(Self { normal: a.cross(b).try_normalize()?, begin, sweep: self.sweep })
    }
    /// Inside a linked component that is stretched, where nothing can be refused, a circle
    /// stays one through its beginning.
    pub(crate) fn carried(&self, centre: DVec3, linear: glam::DMat3, translation: DVec3) -> Self {
        let arm = linear * (self.begin - centre);
        let other = linear * self.normal.cross(self.begin - centre);
        let normal = arm.cross(other).try_normalize().unwrap_or(self.normal);
        Self { normal, begin: linear * self.begin + translation, sweep: self.sweep }
    }
    fn arms(&self, centre: DVec3) -> (DVec3, DVec3) {
        let arm = self.begin - centre;
        (arm, self.normal.cross(arm))
    }
    fn at(&self, centre: DVec3, angle: f64) -> DVec3 {
        let (u, v) = self.arms(centre);
        let (sin, cos) = angle.sin_cos();
        centre + u * cos + v * sin
    }
    fn full(&self) -> bool {
        self.sweep >= TAU - 1e-9
    }
    /// The turn from the beginning to the direction of `p`, from 0 up to a full one.
    fn turn(&self, centre: DVec3, p: DVec3) -> f64 {
        let (u, v) = self.arms(centre);
        let d = DVec2::new((p - centre).dot(u), (p - centre).dot(v));
        d.y.atan2(d.x).rem_euclid(TAU)
    }
    /// Whether the drawn part reaches a point of the circle, its ends included.
    pub(crate) fn reaches(&self, centre: DVec3, p: DVec3) -> bool {
        let (turn, slack) = (self.turn(centre, p), 1e-7 / self.begin.distance(centre));
        self.full() || turn <= self.sweep + slack || turn >= TAU - slack
    }
    pub(crate) fn points(&self, centre: DVec3) -> Vec<DVec3> {
        let pieces = (PIECES * self.sweep / TAU).ceil().max(8.) as usize;
        let mut points: Vec<_> = (0..=pieces).map(|i| self.at(centre, self.sweep * i as f64 / pieces as f64)).collect();
        points[0] = self.begin;
        if self.full() { points[pieces] = self.begin; }
        points
    }
}

impl ConstructionGuide {
    pub fn circle_around(centre: DVec3, begin: DVec3, normal: DVec3) -> Result<Self, &'static str> {
        Self::arc_around(centre, begin, normal, TAU)
    }
    /// An arc from `begin` over `sweep` radians; a negative sweep runs the other way round.
    /// Only the part of `begin - centre` square to the normal counts.
    pub fn arc_around(centre: DVec3, begin: DVec3, normal: DVec3, sweep: f64) -> Result<Self, &'static str> {
        let normal = normal.try_normalize().ok_or(tr!("core.compass.choose_a_plane"))?;
        let arm = begin - centre;
        let arm = arm - normal * arm.dot(normal);
        if arm.length().is_nan() || arm.length() < SMALLEST {
            return Err(tr!("core.compass.the_radius_must_be_above_zero"));
        }
        if !sweep.is_finite() || sweep.abs() < 1e-9 || sweep.abs() > TAU + 1e-9 {
            return Err(tr!("core.compass.angle_up_to_a_full_turn"));
        }
        let guide = Self {
            circle: Some(CircleGuide { normal: normal * sweep.signum(), begin: centre + arm, sweep: sweep.abs().min(TAU) }),
            origin: centre, direction: None, chain: None, lath: None, start: None, show_marks: false,
        };
        if guide.valid() { Ok(guide) } else { Err(tr!("core.guides.invalid_guide_coordinates")) }
    }
    pub fn radius(&self) -> Option<f64> {
        self.circle.as_ref().map(|c| c.begin.distance(self.origin))
    }
    pub fn is_full_circle(&self) -> bool {
        self.circle.as_ref().is_some_and(CircleGuide::full)
    }
    /// The same circle or arc with another radius, its centre and directions staying.
    pub fn with_radius(&self, radius: f64) -> Result<Self, &'static str> {
        let circle = self.circle.as_ref().ok_or(tr!("core.compass.choose_a_circle"))?;
        if !radius.is_finite() || radius < SMALLEST {
            return Err(tr!("core.compass.the_radius_must_be_above_zero"));
        }
        let arm = (circle.begin - self.origin).normalize();
        Self::arc_around(self.origin, self.origin + arm * radius, circle.normal, circle.sweep)
    }
    /// The same arc over another angle from its beginning, in radians.
    pub fn with_sweep(&self, sweep: f64) -> Result<Self, &'static str> {
        let circle = self.circle.as_ref().ok_or(tr!("core.compass.choose_a_circle"))?;
        Self::arc_around(self.origin, circle.begin, circle.normal, sweep)
    }
    /// The nearest point of the circle or arc; None for any other guide.
    pub fn on_circle(&self, p: DVec3) -> Option<DVec3> {
        let circle = self.circle.as_ref()?;
        let flat = (p - self.origin) - circle.normal * (p - self.origin).dot(circle.normal);
        let on = flat.try_normalize().map_or(circle.begin, |d| self.origin + d * circle.begin.distance(self.origin));
        Some(if circle.reaches(self.origin, on) { on } else {
            let ends = self.circle_ends();
            if p.distance(ends[0]) <= p.distance(ends[1]) { ends[0] } else { ends[1] }
        })
    }
    /// Where a circle or arc begins and ends.
    pub fn circle_ends(&self) -> [DVec3; 2] {
        self.circle.as_ref().map_or([self.origin; 2], |c| [c.begin, if c.full() { c.begin } else { c.at(self.origin, c.sweep) }])
    }
    /// Why `map` gives nothing.
    pub(crate) fn cannot_follow(&self) -> &'static str {
        if self.circle.is_some() { tr!("core.compass.a_circle_is_scaled_evenly") } else { tr!("core.modeling.this_change_would_collapse_a_guide") }
    }
}

impl Model {
    pub fn add_circle(&mut self, circle: ConstructionGuide) -> Result<u64, &'static str> {
        if circle.circle.is_none() {
            return Err(tr!("core.compass.choose_a_circle"));
        }
        self.insert_guide(circle)
    }
    /// Change a circle or arc in place.
    pub fn set_circle(&mut self, id: u64, circle: ConstructionGuide) -> Result<(), &'static str> {
        if self.edit_context.is_some() {
            return self.edit_in_context(|model| model.set_circle(id, circle));
        }
        if circle.circle.is_none() || self.guides.get(&id).is_none_or(|g| g.circle.is_none()) {
            return Err(tr!("core.compass.choose_a_circle"));
        }
        if self.is_locked(id) {
            return Err(tr!("core.modeling.unlock_the_selection_before_editing_it"));
        }
        if !circle.valid() {
            return Err(tr!("core.guides.invalid_guide_coordinates"));
        }
        self.guides.insert(id, circle);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Camera, Document};
    use std::collections::BTreeSet;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn circle(radius: f64) -> ConstructionGuide {
        ConstructionGuide::circle_around(DVec3::ZERO, DVec3::X * radius, DVec3::Z).unwrap()
    }
    fn arc(sweep: f64) -> ConstructionGuide {
        ConstructionGuide::arc_around(DVec3::ZERO, DVec3::X, DVec3::Z, sweep).unwrap()
    }
    fn near(a: DVec3, b: DVec3) { assert!(a.distance(b) < 1e-9, "{a} is not {b}"); }

    #[test]
    fn a_circle_has_its_radius_all_round() {
        let guide = ConstructionGuide::circle_around(DVec3::new(1., 2., 3.), DVec3::new(1., 2.5, 9.), DVec3::Z * 4.).unwrap();
        let points = guide.points();
        assert_eq!((points.len(), points[0]), (721, points[720]));
        for p in &points { assert!((p.distance(guide.origin) - 0.5).abs() < 1e-12 && (p.z - 3.).abs() < 1e-12); }
        assert_eq!(guide.snap_points(), [guide.origin]);
        assert!(guide.is_full_circle() && guide.is_curve() && !guide.is_point() && guide.marks().is_empty());
        let quarter = arc(FRAC_PI_2);
        assert_eq!(quarter.snap_points().len(), 3);
        assert!(!quarter.is_full_circle());
    }

    #[test]
    fn an_arc_runs_from_its_beginning() {
        let middle = (0.5_f64).sqrt();
        for (sweep, end, half) in [
            (FRAC_PI_2, DVec3::Y, DVec3::new(middle, middle, 0.)),
            (-FRAC_PI_2, DVec3::NEG_Y, DVec3::new(middle, -middle, 0.)),
            (3. * FRAC_PI_2, DVec3::NEG_Y, DVec3::new(-middle, middle, 0.)),
        ] {
            let guide = arc(sweep);
            let points = guide.points();
            near(guide.circle_ends()[1], end);
            near(points[points.len() - 1], end);
            near(points[points.len() / 2], half);
            near(guide.on_circle(half * 3. + DVec3::Z).unwrap(), half);
        }
        // Beside the arc its nearest end.
        near(arc(FRAC_PI_2).on_circle(DVec3::new(0.1, -2., 0.)).unwrap(), DVec3::X);
        near(arc(FRAC_PI_2).on_circle(DVec3::new(-2., 0.1, 0.)).unwrap(), DVec3::Y);
        near(circle(2.).with_radius(3.).unwrap().circle_ends()[0], DVec3::X * 3.);
        near(arc(-FRAC_PI_2).with_sweep(PI).unwrap().circle_ends()[1], DVec3::NEG_X);
        near(arc(-FRAC_PI_2).with_sweep(0.5 * FRAC_PI_2).unwrap().circle_ends()[1], DVec3::new(middle, -middle, 0.));
    }

    #[test]
    fn a_circle_follows_move_turn_mirror_and_even_scaling() {
        let mut model = Model::default();
        let id = model.add_circle(arc(FRAC_PI_2)).unwrap();
        let selected = BTreeSet::from([id]);
        model.move_selection(&selected, DVec3::Z).unwrap();
        model.rotate_selection(&selected, DVec3::ZERO, DVec3::X, 90.).unwrap();
        model.scale_selection(&selected, DVec3::ZERO, 2.).unwrap();
        // Up at Z = 1, over to Y = -1, and twice as large.
        let guide = &model.guides[&id];
        near(guide.origin, DVec3::Y * -2.);
        near(guide.circle_ends()[0], DVec3::new(2., -2., 0.));
        near(guide.circle_ends()[1], DVec3::new(0., -2., 2.));
        let mirrored = arc(FRAC_PI_2).map(|p| DVec3::new(-p.x, p.y, p.z)).unwrap();
        for (a, b) in mirrored.points().iter().zip(arc(FRAC_PI_2).points()) { near(*a, DVec3::new(-b.x, b.y, b.z)); }
        // A linked copy follows, also one that is turned.
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let group = model.make_object(&BTreeSet::from([id, edge]), true, "Window").unwrap();
        let copy = model.copy_entities(&BTreeSet::from([group]));
        let peer = *model.paste_entities(&copy, DVec3::X * 5.).first().unwrap();
        model.rotate_selection(&BTreeSet::from([peer]), DVec3::X * 5., DVec3::Z, 90.).unwrap();
        let inside = |model: &Model, object: u64| *model.objects[&object].entities.iter().find(|id| model.guides.contains_key(id)).unwrap();
        assert!(model.enter_object(group));
        let inner = inside(&model, group);
        model.set_circle(inner, model.guides[&inner].with_radius(0.5).unwrap()).unwrap();
        let other = &model.guides[&inside(&model, peer)];
        near(other.origin, DVec3::new(7., 0., 0.));
        near(other.circle_ends()[0], DVec3::new(7., 0.5, 0.));
        near(other.circle_ends()[1], DVec3::new(7., 0., 0.5));
        model.validate().unwrap();
    }

    #[test]
    fn uneven_scaling_of_a_circle_is_refused() {
        for component in [None, Some(false), Some(true)] {
            let mut model = Model::default();
            let line = model.add_guide(DVec3::X, Some(DVec3::X)).unwrap();
            let mut selected = BTreeSet::from([line, model.add_circle(circle(1.)).unwrap()]);
            if let Some(component) = component {
                let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
                selected.insert(edge);
                selected = BTreeSet::from([model.make_object(&selected, component, "Window").unwrap()]);
            }
            let before = model.clone();
            let flat = Some(crate::inference::AxisConstraint::Axis(crate::Axis::X));
            let message = model.scale_selection_constrained(&selected, DVec3::ZERO, 2., flat).unwrap_err();
            assert_eq!(message, tr!("core.compass.a_circle_is_scaled_evenly"));
            assert_eq!(model, before, "{component:?}");
            // Across its plane nothing happens to it.
            model.scale_selection_constrained(&selected, DVec3::ZERO, 2., Some(crate::inference::AxisConstraint::Axis(crate::Axis::Z))).unwrap();
        }
    }

    #[test]
    fn bad_circles_are_refused() {
        let bad = |begin, normal, sweep| ConstructionGuide::arc_around(DVec3::ZERO, begin, normal, sweep).is_err();
        assert!(!bad(DVec3::X, DVec3::Z, 1.));
        assert!(bad(DVec3::X * 1e-7, DVec3::Z, 1.) && bad(DVec3::X, DVec3::ZERO, 1.) && bad(DVec3::Z, DVec3::Z, 1.));
        for sweep in [0., 7., -7., f64::NAN, f64::INFINITY] { assert!(bad(DVec3::X, DVec3::Z, sweep), "{sweep}"); }
        assert!(bad(DVec3::X * f64::NAN, DVec3::Z, 1.) && bad(DVec3::X * 1e11, DVec3::Z, 1.));
        assert!(circle(1.).with_radius(0.).is_err() && circle(1.).with_radius(-1.).is_err());
        let mut model = Model::default();
        let id = model.add_circle(circle(1.)).unwrap();
        let line = model.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
        assert!(model.set_circle(line, circle(2.)).is_err());
        model.set_circle(id, circle(2.)).unwrap();
        assert_eq!(model.guides[&id].radius(), Some(2.));
    }

    #[test]
    fn projects_without_circles_are_saved_as_before() {
        let mut doc = Document::default();
        doc.model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        assert!(!serde_json::to_string(&doc).unwrap().contains("circle"));
        doc.model.add_circle(circle(0.7)).unwrap();
        doc.model.add_circle(arc(-2.)).unwrap();
        let loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(loaded.model, doc.model);
    }

    #[test]
    fn a_circle_is_picked_on_its_line_and_not_inside() {
        let mut model = Model::default();
        let id = model.add_circle(circle(2.)).unwrap();
        let (camera, size) = (Camera::default(), DVec2::new(900., 700.));
        let pick = |p| crate::selection::pick_guide(&model, &camera, size, camera.project(p, size).unwrap(), 6.);
        assert_eq!((pick(DVec3::Y * 2.), pick(DVec3::ZERO), pick(DVec3::Y)), (Some(id), None, None));
        let guide = &model.guides[&id];
        let at = |p| guide.chain_at(&camera, size, camera.project(p, size).unwrap(), 8., |_| true);
        let on = DVec3::new(2. * 0.3_f64.cos(), 2. * 0.3_f64.sin(), 0.);
        let (caught, exact) = at(on).unwrap();
        assert!(!exact && caught.distance(on) < 1e-5 && (caught.length() - 2.).abs() < 1e-12);
        assert_eq!(at(DVec3::ZERO), Some((DVec3::ZERO, true)));
    }
}
