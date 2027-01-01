//! The square and the bevel: a guide at a distance along an edge, across it or at a slope.
use crate::{ConstructionGuide, DVec3};

impl ConstructionGuide {
    /// A line at `distance` from `start` along an edge that runs `along`, at `degrees` to it.
    /// `side` points from the edge into the face the line lies in; `back` leans it towards the start.
    pub fn square_to(start: DVec3, along: DVec3, side: DVec3, distance: f64, degrees: f64, back: bool) -> Result<Self, &'static str> {
        let along = along.try_normalize().ok_or(tr!("core.square.choose_an_edge"))?;
        let across = side - along * side.dot(along);
        if !across.is_finite() || across.length() <= 1e-6 * side.length() {
            return Err(tr!("core.square.choose_an_edge"));
        }
        if !distance.is_finite() || distance < 0. {
            return Err(tr!("core.square.distance_zero_or_more"));
        }
        if !(degrees > 0. && degrees < 180.) {
            return Err(tr!("core.square.angle_between_0_and_180"));
        }
        let (sin, cos) = if degrees == 90. { (1., 0.) } else { degrees.to_radians().sin_cos() };
        let direction = along * if back { -cos } else { cos } + across.normalize() * sin;
        let guide = Self {
            origin: start + along * distance,
            direction: Some(direction.normalize()),
            chain: None, lath: None, circle: None, start: None, show_marks: false,
        };
        if guide.valid() { Ok(guide) } else { Err(tr!("core.guides.invalid_guide_coordinates")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: DVec3, b: DVec3) { assert!(a.distance(b) < 1e-9, "{a} is not {b}"); }
    fn bevel() -> f64 { 3_f64.atan2(4.).to_degrees() }

    #[test]
    fn a_square_stands_at_its_distance() {
        let slope = DVec3::new(3., 0., 4.);
        let guide = ConstructionGuide::square_to(DVec3::ZERO, slope, DVec3::Y, 0.3, 90., false).unwrap();
        near(guide.origin, DVec3::new(0.18, 0., 0.24));
        near(guide.direction.unwrap(), DVec3::Y);
        assert!(guide.start.is_none() && !guide.show_marks);
        // Only the part of the side across the edge counts.
        let guide = ConstructionGuide::square_to(DVec3::ZERO, slope, DVec3::Y * 2. + slope, 0.3, 90., false).unwrap();
        near(guide.direction.unwrap(), DVec3::Y);
    }

    #[test]
    fn a_bevel_leans_both_ways() {
        for (back, x) in [(false, 0.8), (true, -0.8)] {
            let guide = ConstructionGuide::square_to(DVec3::ZERO, DVec3::X, DVec3::Y, 1., bevel(), back).unwrap();
            near(guide.origin, DVec3::X);
            near(guide.direction.unwrap(), DVec3::new(x, 0.6, 0.));
        }
    }

    #[test]
    fn a_square_can_stand_at_the_start() {
        near(ConstructionGuide::square_to(DVec3::Z, DVec3::X, DVec3::Y, 0., 90., false).unwrap().origin, DVec3::Z);
    }

    #[test]
    fn bad_squares_are_refused() {
        let square = |along, side, distance, degrees| ConstructionGuide::square_to(DVec3::ZERO, along, side, distance, degrees, false);
        assert!(square(DVec3::X, DVec3::Y, 1., 90.).is_ok());
        for (along, side, distance, degrees) in [
            (DVec3::X, DVec3::Y, -0.1, 90.), (DVec3::X, DVec3::Y, f64::NAN, 90.), (DVec3::X, DVec3::Y, f64::INFINITY, 90.),
            (DVec3::X, DVec3::Y, 1., 0.), (DVec3::X, DVec3::Y, 1., 180.), (DVec3::X, DVec3::Y, 1., 190.), (DVec3::X, DVec3::Y, 1., f64::NAN),
            (DVec3::X, DVec3::X * 3., 1., 90.), (DVec3::X, DVec3::ZERO, 1., 90.), (DVec3::ZERO, DVec3::Y, 1., 90.),
        ] {
            assert!(square(along, side, distance, degrees).is_err(), "{along} {side} {distance} {degrees}");
        }
    }
}
