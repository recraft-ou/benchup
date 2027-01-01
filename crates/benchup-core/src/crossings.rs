//! Where guides and edges cross.
use crate::{ConstructionGuide, DVec3, compass::CircleGuide};

/// How near two lines must pass each other to meet, in metres.
const MEET: f64 = 1e-6;
/// Below this two directions or planes count as the same.
const SAME_WAY: f64 = 1e-7;

#[derive(Clone, Debug)]
pub enum Path {
    /// A straight guide; the direction is a unit vector.
    Line { origin: DVec3, direction: DVec3 },
    /// An edge.
    Segment(DVec3, DVec3),
    Circle { centre: DVec3, circle: CircleGuide },
    /// A chain or a lath, by the points along it.
    Curve(Vec<DVec3>),
}

impl Path {
    /// The course of a guide; None for a guide point.
    pub fn of(guide: &ConstructionGuide) -> Option<Self> {
        if let Some(circle) = &guide.circle {
            return Some(Self::Circle { centre: guide.origin, circle: circle.clone() });
        }
        if guide.is_curve() {
            return Some(Self::Curve(guide.points()));
        }
        guide.direction.map(|direction| Self::Line { origin: guide.origin, direction })
    }
    fn straight(&self) -> Option<Straight> {
        match *self {
            Self::Line { origin, direction } => Some(Straight { origin, direction, length: None }),
            Self::Segment(a, b) => Straight::between(a, b),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Straight {
    origin: DVec3,
    direction: DVec3,
    length: Option<f64>,
}

impl Straight {
    fn between(a: DVec3, b: DVec3) -> Option<Self> {
        Some(Self { origin: a, direction: (b - a).try_normalize()?, length: Some(a.distance(b)) })
    }
    fn holds(&self, p: DVec3) -> bool {
        let t = (p - self.origin).dot(self.direction);
        self.length.is_none_or(|length| (-MEET..=length + MEET).contains(&t))
    }
    fn with_straight(&self, other: &Self) -> Option<DVec3> {
        let n = self.direction.cross(other.direction);
        if n.length() < SAME_WAY { return None; }
        let gap = other.origin - self.origin;
        let p = self.origin + self.direction * (gap.cross(other.direction).dot(n) / n.length_squared());
        let q = other.origin + other.direction * (gap.cross(self.direction).dot(n) / n.length_squared());
        (p.distance(q) <= MEET && self.holds(p) && other.holds(q)).then_some(p)
    }
    fn with_circle(&self, centre: DVec3, circle: &CircleGuide) -> Vec<DVec3> {
        let radius = circle.begin.distance(centre);
        let slope = self.direction.dot(circle.normal);
        let found = if slope.abs() < SAME_WAY {
            if (self.origin - centre).dot(circle.normal).abs() > MEET { return vec![]; }
            let foot = self.origin + self.direction * (centre - self.origin).dot(self.direction);
            let away = foot.distance(centre);
            if (away - radius).abs() <= touch(radius) {
                vec![foot]
            } else if away > radius {
                return vec![];
            } else {
                let half = self.direction * (radius * radius - away * away).sqrt();
                vec![foot - half, foot + half]
            }
        } else {
            let p = self.origin + self.direction * ((centre - self.origin).dot(circle.normal) / slope);
            if (p.distance(centre) - radius).abs() > MEET { return vec![]; }
            vec![p]
        };
        found.into_iter().filter(|p| self.holds(*p) && circle.reaches(centre, *p)).collect()
    }
}

/// How far two circles may miss each other and still touch in one point.
fn touch(radius: f64) -> f64 {
    1e-9 * radius.max(1.)
}

fn circles(c1: DVec3, a: &CircleGuide, c2: DVec3, b: &CircleGuide) -> Vec<DVec3> {
    let (r1, r2) = (a.begin.distance(c1), b.begin.distance(c2));
    let shared = a.normal.cross(b.normal);
    let found = if shared.length() < SAME_WAY {
        let gap = c2 - c1;
        if gap.dot(a.normal).abs() > MEET { return vec![]; }
        let gap = gap - a.normal * gap.dot(a.normal);
        let apart = gap.length();
        if apart < MEET { return vec![]; }
        let way = gap / apart;
        let along = (apart * apart + r1 * r1 - r2 * r2) / (2. * apart);
        let slack = touch(r1.max(r2));
        if (apart - r1 - r2).abs() <= slack || (apart - (r1 - r2).abs()).abs() <= slack {
            vec![c1 + way * r1 * along.signum()]
        } else if apart > r1 + r2 || apart < (r1 - r2).abs() {
            return vec![];
        } else {
            let half = a.normal.cross(way) * (r1 * r1 - along * along).max(0.).sqrt();
            vec![c1 + way * along + half, c1 + way * along - half]
        }
    } else {
        // Both can only meet on the line that their planes share.
        let direction = shared.normalize();
        let across = direction.cross(a.normal);
        let origin = c1 + across * ((c2 - c1).dot(b.normal) / across.dot(b.normal));
        Straight { origin, direction, length: None }.with_circle(c1, a).into_iter()
            .filter(|p| (p.distance(c2) - r2).abs() <= MEET).collect()
    };
    found.into_iter().filter(|p| a.reaches(c1, *p) && b.reaches(c2, *p)).collect()
}

/// The points where two of them cross or touch; none between two curves, or a curve and a circle.
pub fn crossings(a: &Path, b: &Path) -> Vec<DVec3> {
    match (a, b) {
        (Path::Circle { centre: c1, circle: a }, Path::Circle { centre: c2, circle: b }) => circles(*c1, a, *c2, b),
        (Path::Circle { centre, circle }, other) | (other, Path::Circle { centre, circle }) =>
            other.straight().map_or(vec![], |s| s.with_circle(*centre, circle)),
        (Path::Curve(points), other) | (other, Path::Curve(points)) => {
            let Some(line) = other.straight() else { return vec![] };
            let mut found: Vec<DVec3> = vec![];
            for p in points.windows(2).filter_map(|p| Straight::between(p[0], p[1])?.with_straight(&line)) {
                // Two pieces share the point between them.
                if found.last().is_none_or(|last| last.distance(p) > 10. * MEET) { found.push(p); }
            }
            found
        }
        _ => a.straight().zip(b.straight()).and_then(|(a, b)| a.with_straight(&b)).into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChainSettings;
    use std::f64::consts::PI;

    fn circle(x: f64, radius: f64) -> Path {
        let centre = DVec3::X * x;
        Path::of(&ConstructionGuide::circle_around(centre, centre + DVec3::X * radius, DVec3::Z).unwrap()).unwrap()
    }
    fn line(origin: DVec3, direction: DVec3) -> Path { Path::Line { origin, direction: direction.normalize() } }
    fn same(a: &Path, b: &Path, mut expected: Vec<DVec3>) {
        for (a, b) in [(a, b), (b, a)] {
            let mut found = crossings(a, b);
            assert_eq!(found.len(), expected.len(), "{found:?}");
            for list in [&mut found, &mut expected] { list.sort_by(|a, b| (a.y + a.x * 1e-3 + a.z * 1e-4).total_cmp(&(b.y + b.x * 1e-3 + b.z * 1e-4))); }
            for (p, q) in found.iter().zip(&expected) { assert!(p.distance(*q) < 1e-9, "{p} is not {q}"); }
        }
    }

    #[test]
    fn a_three_four_five_corner() {
        same(&circle(0., 3.), &circle(4., 5.), vec![DVec3::Y * 3., DVec3::Y * -3.]);
        // Far from the origin and turned over as well.
        let far = DVec3::new(300., -200., 40.);
        let arc = |x: f64, r: f64, n| Path::of(&ConstructionGuide::circle_around(far + DVec3::X * x, far + DVec3::new(x, 0., r), n).unwrap()).unwrap();
        same(&arc(0., 3., DVec3::Y), &arc(4., 5., DVec3::NEG_Y), vec![far + DVec3::Z * 3., far - DVec3::Z * 3.]);
    }

    #[test]
    fn two_equal_arcs_find_the_middle() {
        let y = 5_f64.sqrt();
        same(&circle(0., 3.), &circle(4., 3.), vec![DVec3::new(2., y, 0.), DVec3::new(2., -y, 0.)]);
    }

    #[test]
    fn touching_gives_one_point() {
        same(&circle(0., 1.), &circle(3., 2.), vec![DVec3::X]);
        same(&circle(0., 3.), &circle(1., 2.), vec![DVec3::X * 3.]);
        same(&circle(0., 2.), &circle(1., 3.), vec![DVec3::X * -2.]);
        same(&circle(0., 0.1 + 0.2), &line(DVec3::new(-5., 0.3, 0.), DVec3::X), vec![DVec3::Y * 0.3]);
    }

    #[test]
    fn missing_and_same_centre_give_none() {
        for other in [circle(4., 2.9), circle(0.5, 0.2), circle(0., 2.), circle(0., 1.), line(DVec3::Y * 1.1, DVec3::X), line(DVec3::Z * 0.1, DVec3::X)] {
            same(&circle(0., 1.), &other, vec![]);
        }
    }

    #[test]
    fn only_the_drawn_part_of_an_arc_counts() {
        let arc = |sweep| Path::of(&ConstructionGuide::arc_around(DVec3::ZERO, DVec3::X * 3., DVec3::Z, sweep).unwrap()).unwrap();
        same(&arc(PI), &circle(4., 5.), vec![DVec3::Y * 3.]);
        same(&arc(-PI), &circle(4., 5.), vec![DVec3::Y * -3.]);
        same(&arc(1.), &circle(4., 5.), vec![]);
        // Its very ends belong to it.
        same(&arc(PI / 2.), &line(DVec3::ZERO, DVec3::Y), vec![DVec3::Y * 3.]);
        same(&arc(PI / 2.), &line(DVec3::ZERO, DVec3::X), vec![DVec3::X * 3.]);
    }

    #[test]
    fn an_edge_ends_where_it_ends() {
        let edge = |a: f64, b: f64| Path::Segment(DVec3::X * a, DVec3::X * b);
        same(&circle(0., 3.), &edge(0., 5.), vec![DVec3::X * 3.]);
        same(&circle(0., 3.), &edge(-5., 5.), vec![DVec3::X * 3., DVec3::X * -3.]);
        same(&circle(0., 3.), &edge(1., 3.), vec![DVec3::X * 3.]);
        same(&circle(0., 3.), &edge(-1., 1.), vec![]);
        same(&line(DVec3::X * 2., DVec3::Y), &edge(0., 5.), vec![DVec3::X * 2.]);
        same(&line(DVec3::X * 6., DVec3::Y), &edge(0., 5.), vec![]);
    }

    #[test]
    fn circles_in_different_planes_meet_only_at_shared_points() {
        let upright = |x: f64, r: f64| Path::of(&ConstructionGuide::circle_around(DVec3::X * x, DVec3::X * (x + r), DVec3::Y).unwrap()).unwrap();
        same(&circle(0., 2.), &upright(0., 2.), vec![DVec3::X * 2., DVec3::X * -2.]);
        same(&circle(0., 2.), &upright(1., 1.), vec![DVec3::X * 2.]);
        same(&circle(0., 2.), &upright(0., 1.), vec![]);
    }

    #[test]
    fn a_line_through_the_plane_of_a_circle() {
        same(&circle(0., 2.), &line(DVec3::new(0., 2., -4.), DVec3::Z), vec![DVec3::Y * 2.]);
        same(&circle(0., 2.), &line(DVec3::new(0., 1.9, -4.), DVec3::Z), vec![]);
    }

    #[test]
    fn lines_that_pass_each_other_do_not_cross() {
        let other = |gap: f64| line(DVec3::new(1., 0., gap), DVec3::Y);
        same(&line(DVec3::ZERO, DVec3::X), &other(0.), vec![DVec3::X]);
        same(&line(DVec3::ZERO, DVec3::X), &other(2e-6), vec![]);
        same(&line(DVec3::ZERO, DVec3::X), &line(DVec3::Y, DVec3::X), vec![]);
    }

    #[test]
    fn a_chain_and_a_lath_cross_a_line() {
        let bow = ConstructionGuide::bow_between(DVec3::ZERO, DVec3::X * 3., DVec3::new(1.5, 0., 0.6), DVec3::Y).unwrap();
        let chain = ConstructionGuide::chain_between(DVec3::ZERO, DVec3::X * 3., 0.6, ChainSettings::default()).unwrap();
        for guide in [bow, chain] {
            let points = guide.points();
            let found = crossings(&Path::of(&guide).unwrap(), &line(DVec3::Z * 0.3, DVec3::X));
            assert_eq!(found.len(), 2, "{found:?}");
            assert!((found[0].x + found[1].x - 3.).abs() < 1e-4);
            for p in found {
                let i = points.partition_point(|q| q.x < p.x);
                let (a, b) = (points[i - 1], points[i]);
                let height = a.z + (b.z - a.z) * (p.x - a.x) / (b.x - a.x);
                assert!((height - 0.3).abs() < 1e-4 && (p.z - 0.3).abs() < 1e-9);
            }
            // At the crown only once, though two pieces meet there; and a lath and a circle give none.
            assert_eq!(crossings(&Path::of(&guide).unwrap(), &line(DVec3::X * 1.5, DVec3::Z)).len(), 1);
            assert!(crossings(&Path::of(&guide).unwrap(), &circle(0., 1.)).is_empty());
        }
    }
}
