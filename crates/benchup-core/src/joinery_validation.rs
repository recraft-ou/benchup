//! Non-destructive checks on full, machined stock, before inspection clipping.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum JointFault {
    Detached,
    Interference,
    TenonsCollide,
    ReversedTee,
    InvalidCut,
    NoOverlap,
}

impl JointFault {
    pub fn label(self) -> &'static str {
        match self {
            Self::Detached => tr!("joinery.detached"),
            Self::Interference => tr!("joinery.interference"),
            Self::TenonsCollide => tr!("joinery.collision"),
            Self::ReversedTee => tr!("joinery.swap_first_and_second_boards"),
            Self::NoOverlap => tr!("joinery.no_overlap"),
            Self::InvalidCut => tr!("joinery.invalid_cut"),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct JointDefect {
    pub fault: JointFault,
    /// A fragment belongs to one board. A shared cut volume belongs to both.
    pub member: Option<usize>,
    pub anchor: DVec3,
    pub triangles: Vec<[DVec3; 3]>,
}

impl JointDefect {
    fn from_polygons(
        fault: JointFault,
        member: Option<usize>,
        polygons: &[Polygon],
        frame: Frame,
    ) -> Self {
        let mut triangles = Vec::new();
        let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
        for polygon in polygons {
            let a = frame.world(polygon.vertices[0]);
            for edge in polygon.vertices[1..].windows(2) {
                let triangle = [a, frame.world(edge[0]), frame.world(edge[1])];
                for point in triangle {
                    lo = lo.min(point);
                    hi = hi.max(point);
                }
                triangles.push(triangle);
            }
        }
        Self {
            fault,
            member,
            anchor: (lo + hi) * 0.5,
            triangles,
        }
    }
}

impl JoineryOptions {
    /// Highlight the shared patch of two touching rectangular boards.
    pub fn face_contact_defect(&self) -> Option<JointDefect> {
        let axis = self.contact_axis?;
        let (lo, hi) = self.geometry.bounds;
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let mut along_u = lo;
        let mut along_v = lo;
        along_u[u] = hi[u];
        along_v[v] = hi[v];
        let frame = self.geometry.frame;
        let [a, b, c, d] = [lo, along_u, hi, along_v].map(|point| frame.world(point));
        Some(JointDefect {
            fault: JointFault::NoOverlap,
            member: None,
            anchor: frame.world((lo + hi) * 0.5),
            triangles: vec![[a, b, c], [a, c, d]],
        })
    }
}

impl Model {
    /// A failed boolean has no machined result. Mark the actual stock
    /// intersection instead of labelling the two uncut boards a collision.
    pub fn invalid_joint_regions(
        &self,
        members: [u64; 2],
    ) -> Result<Vec<JointDefect>, &'static str> {
        let [a, b] = members.map(|id| self.copy_entities(&BTreeSet::from([id])));
        let frame = Frame::new(&[&a, &b])?;
        let overlap = csg::apply(
            solids::import(&a, frame)?,
            solids::import(&b, frame)?,
            Boolean::Intersect,
            frame.epsilon,
        )?;
        if csg::volume(&overlap).abs() > 1e-15 {
            return Ok(vec![JointDefect::from_polygons(
                JointFault::InvalidCut,
                None,
                &overlap,
                frame,
            )]);
        }
        // A saved relation may lose its overlap when a board is moved.
        // Highlight the two facing surfaces rather than a fictitious cut.
        let mut regions = Vec::with_capacity(2);
        for (member, (board, other)) in [(&a, &b), (&b, &a)].into_iter().enumerate() {
            let (lo, hi) = other
                .bounds()
                .ok_or(tr!("core.joinery.the_board_has_no_geometry"))?;
            let (_, face, center) = board
                .faces
                .values()
                .map(|face| {
                    let center = face
                        .vertices
                        .iter()
                        .map(|v| board.vertices[v].position)
                        .sum::<DVec3>()
                        / face.vertices.len() as f64;
                    (center.distance_squared(center.clamp(lo, hi)), face, center)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .ok_or(tr!("core.joinery.the_board_has_no_geometry"))?;
            regions.push(JointDefect {
                fault: JointFault::NoOverlap,
                member: Some(member),
                anchor: center,
                triangles: board.face_triangles(face),
            });
        }
        Ok(regions)
    }

    /// Only inspect newly separated *board* volumes. Loose fasteners and inserts
    /// have their own identities and never participate in this shell count.
    pub fn joint_defects(
        &self,
        stock: &Model,
        members: [u64; 2],
        overlap: JoineryOverlap,
        settings: &JointSettings,
    ) -> Result<Vec<JointDefect>, &'static str> {
        let copies = members.map(|id| self.copy_entities(&BTreeSet::from([id])));
        let frame = Frame::new(&[&copies[0], &copies[1]])?;
        let bodies = [
            solids::import(&copies[0], frame)?,
            solids::import(&copies[1], frame)?,
        ];
        let mut defects = Vec::new();
        for (index, body) in bodies.iter().enumerate() {
            let shells = solids::material_shells(body, frame)?;
            if shells.len() <= 1 {
                continue;
            }
            let source = stock.copy_entities(&BTreeSet::from([members[index]]));
            let before = solids::material_shells(&solids::import(&source, frame)?, frame)?;
            let (mut lo, mut hi) = overlap.bounds;
            if index == 1 {
                // Receiver clearance can push the entire severed face outside
                // the original stock intersection, as with a through rabbet.
                let lateral = DVec3::from_array(std::array::from_fn(|axis| {
                    if axis == settings.depth_axis { 0. } else { settings.clearance }
                }));
                lo -= lateral;
                hi += lateral;
            }
            // Shells are sorted by decreasing volume. Keep the largest
            // remnant of EACH original body, even for multi-body imports.
            let mut retained = BTreeSet::new();
            for shell in &shells {
                let origin = if before.len() == 1 {
                    0
                } else {
                    let face = &shell[0];
                    let sample = face.vertices.iter().copied().sum::<DVec3>()
                        / face.vertices.len() as f64
                        - face.normal * (frame.epsilon * 2.);
                    let Some(origin) = before.iter().rposition(|body| solids::inside(sample, body))
                    else {
                        continue;
                    };
                    origin
                };
                if retained.insert(origin) {
                    continue;
                }
                // A second joint may have split the same long board elsewhere.
                if shell.iter().flat_map(|p| &p.vertices).any(|&p| {
                    let local = overlap.frame.local(frame.world(p));
                    local.distance(local.clamp(lo, hi)) < EPS * 10.
                }) {
                    defects.push(JointDefect::from_polygons(
                        JointFault::Detached,
                        Some(index),
                        shell,
                        frame,
                    ));
                }
            }
        }
        let [a, b] = bodies;
        match csg::apply(a, b, Boolean::Intersect, frame.epsilon) {
            Ok(intersection) if csg::volume(&intersection).abs() > 1e-15 => {
                // Faces accepted as flush can leave a microscopic wedge.
                // Keep reporting any material outside the seam tolerance.
                let d = settings.depth_axis;
                let (lo, hi) = overlap.bounds;
                if lo[d] == hi[d] && intersection.iter().flat_map(|face| &face.vertices).all(|p| {
                    (overlap.frame.local(frame.world(*p))[d] - lo[d]).abs() <= crate::faces::TOL
                }) {
                    return Ok(defects);
                }
                defects.push(JointDefect::from_polygons(
                    JointFault::Interference,
                    None,
                    &intersection,
                    frame,
                ));
            }
            Err(error) if defects.is_empty() => return Err(error),
            _ => {}
        }
        Ok(defects)
    }

    /// Boolean convenience for callers that do not display diagnostic geometry.
    pub fn tenons_collide(&self, stock: &Model, first: u64, other: u64, receiver: u64) -> bool {
        matches!(
            self.joint_interference(stock, first, other, receiver),
            Ok(Some(_))
        )
    }

    /// Measure the shared volume of two machined parts *inside* their receiver.
    pub fn joint_interference(
        &self,
        stock: &Model,
        first: u64,
        other: u64,
        receiver: u64,
    ) -> Result<Option<JointDefect>, &'static str> {
        let [a, b] = [first, other].map(|id| self.copy_entities(&BTreeSet::from([id])));
        let c = stock.copy_entities(&BTreeSet::from([receiver]));
        let frame = Frame::new(&[&a, &b, &c])?;
        let intersection = csg::apply(
            solids::import(&a, frame)?,
            solids::import(&b, frame)?,
            Boolean::Intersect,
            frame.epsilon,
        )?;
        if intersection.is_empty() {
            return Ok(None);
        }
        let inside = csg::apply(
            intersection,
            solids::import(&c, frame)?,
            Boolean::Intersect,
            frame.epsilon,
        )?;
        Ok((csg::volume(&inside).abs() > 1e-15)
            .then(|| JointDefect::from_polygons(JointFault::Interference, Some(0), &inside, frame)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{board_at, pair, pair_settings};
    use super::*;

    #[test]
    fn touching_tee_highlights_only_the_shared_rectangle_in_both_orders() {
        let mut stock = Model::default();
        let crossbar = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04), false);
        let stem = board_at(
            &mut stock,
            DVec3::new(0.15, 0.1, 0.),
            DVec3::new(0.25, 0.4, 0.04),
            false,
        );
        let angle = 27_f64;
        stock.rotate_selection(&BTreeSet::from([crossbar, stem]), DVec3::ZERO, DVec3::Z, angle).unwrap();
        let unrotate = glam::DQuat::from_rotation_z(-angle.to_radians());
        let lo = DVec3::new(0.15, 0.1, 0.);
        let hi = DVec3::new(0.25, 0.1, 0.04);
        for members in [[crossbar, stem], [stem, crossbar]] {
            let contact = stock.prepare_joinery(members).unwrap().face_contact_defect().unwrap();
            assert_eq!(contact.member, None);
            assert!((unrotate * contact.anchor).distance((lo + hi) * 0.5) < EPS);
            let mut area = 0.;
            for triangle in contact.triangles {
                let [a, b, c] = triangle.map(|point| unrotate * point);
                for point in [a, b, c] {
                    assert!(point.distance(point.clamp(lo, hi)) < EPS);
                }
                area += (b - a).cross(c - a).length() * 0.5;
            }
            assert!((area - 0.004).abs() < EPS);
        }
    }

    #[test]
    fn wrong_axis_detaches_a_tenon_and_correction_removes_the_fault() {
        let (stock, members) = pair();
        let overlap = stock.prepare_joinery(members).unwrap().overlap();
        for (d, u, detached) in [(1, 0, true), (0, 1, false), (2, 0, true)] {
            let mut result = stock.clone();
            let settings = JointSettings { depth_axis: d, width_axis: u, ..Default::default() };
            result.test_cut_joint(members, &settings).unwrap();
            let defect = result.joint_defects(&stock, members, overlap, &settings).unwrap();
            assert_eq!(defect.len(), usize::from(detached));
            if let Some(issue) = defect.first() {
                assert_eq!(issue.fault, JointFault::Detached);
                assert_eq!(issue.member, Some(0));
                assert!(issue.anchor.distance(DVec3::new(0.275, 0.05, 0.02)) < EPS);
                assert!(!issue.triangles.is_empty());
            }
        }
    }

    fn finger_fragments(stock: &Model, members: [u64; 2], fingers: u32) -> Vec<JointDefect> {
        let overlap = stock.prepare_joinery(members).unwrap().overlap();
        let mut result = stock.clone();
        let settings = JointSettings {
            kind: JointKind::Finger,
            depth_axis: 2,
            width_axis: 0,
            fingers,
            ..Default::default()
        };
        result.test_cut_joint(members, &settings).unwrap();
        result.joint_defects(stock, members, overlap, &settings).unwrap()
    }

    #[test]
    fn through_rabbet_reports_the_fragment_beyond_the_original_overlap() {
        let mut stock = Model::default();
        let stem = board_at(&mut stock, DVec3::new(0.2, 0.089, 0.),
            DVec3::new(0.3, 0.489, 0.04), false);
        let bar = board_at(&mut stock, DVec3::ZERO, DVec3::new(0.8, 0.089, 0.04), false);
        let members = [stem, bar];
        let extension = stock.touching_joinery_extension(members).unwrap();
        stock.extend_joinery_stock(extension).unwrap();
        let overlap = stock.prepare_joinery(members).unwrap().overlap();
        let settings = JointSettings {
            kind: JointKind::Rabbet,
            depth_axis: 1,
            width_axis: 0,
            clearance: 0.0002,
            ..Default::default()
        };

        let mut result = stock.clone();
        result.test_cut_joint(members, &settings).unwrap();
        let defects = result.joint_defects(&stock, members, overlap, &settings).unwrap();
        assert_eq!(defects.len(), 1);
        let defect = &defects[0];
        assert_eq!((defect.fault, defect.member), (JointFault::Detached, Some(1)));
        assert!(!defect.triangles.is_empty());
        assert!(defect.triangles.iter().flatten().all(|point| point.x < overlap.bounds.0.x - EPS));

        let across_thickness = JointSettings { width_axis: 2, ..settings };
        let mut result = stock.clone();
        result.test_cut_joint(members, &across_thickness).unwrap();
        assert!(result.joint_defects(&stock, members, overlap, &across_thickness).unwrap().is_empty());
    }

    #[test]
    fn four_detached_fingers_on_the_apron_leave_real_gaps() {
        let mut stock = Model::default();
        let apron = board_at(
            &mut stock,
            DVec3::new(0.059, 0.03, 0.34),
            DVec3::new(0.841, 0.05, 0.425),
            false,
        );
        let leg = board_at(
            &mut stock,
            DVec3::new(0.02, 0.02, 0.),
            DVec3::new(0.065, 0.065, 0.425),
            false,
        );
        let mut issues = finger_fragments(&stock, [apron, leg], 4);
        issues.sort_by(|a, b| a.anchor.x.total_cmp(&b.anchor.x));
        assert_eq!(issues.len(), 4);
        let mut previous = f64::NEG_INFINITY;
        for issue in issues {
            assert_eq!((issue.fault, issue.member), (JointFault::Detached, Some(0)));
            assert!(!issue.triangles.is_empty());
            let mut right = previous;
            for p in issue.triangles.iter().flatten() {
                assert!(p.x > previous + EPS && p.x <= 0.065 + EPS);
                right = right.max(p.x);
            }
            previous = right;
        }
    }

    #[test]
    fn detached_fingers_are_reported_on_both_members() {
        let (stock, members) = pair();
        for n in [3, 5, 8] {
            let issues = finger_fragments(&stock, members, n);
            for member in 0..2 {
                let count = issues
                    .iter()
                    .filter(|d| d.member == Some(member) && d.fault == JointFault::Detached)
                    .count();
                assert_eq!(count, n as usize - 1, "member={member}, fingers={n}");
            }
        }
    }

    #[test]
    fn valid_profiles_including_loose_inserts_have_no_fault() {
        let (stock, members) = pair();
        let overlap = stock.prepare_joinery(members).unwrap().overlap();
        for kind in JointKind::ALL {
            let mut result = stock.clone();
            let settings = pair_settings(kind);
            result
                .test_cut_joint(members, &settings)
                .unwrap_or_else(|e| panic!("{kind:?}: {e}"));
            let defect = result.joint_defects(&stock, members, overlap, &settings).unwrap();
            assert!(defect.is_empty(), "{kind:?}: {defect:?}");
        }
    }

    #[test]
    fn a_preexisting_separate_body_is_not_a_fragment_of_the_new_cut() {
        let (mut stock, [a, b]) = pair();
        let extra = board_at(
            &mut stock,
            DVec3::new(0., 0.15, 0.),
            DVec3::new(0.02, 0.17, 0.02),
            false,
        );
        // Importers can group several disjoint shells as one board.
        let extra = stock.objects.remove(&extra).unwrap();
        stock
            .objects
            .get_mut(&a)
            .unwrap()
            .entities
            .extend(extra.entities);
        let members = [a, b];
        let overlap = stock.prepare_joinery(members).unwrap().overlap();
        let mut machined = stock.clone();
        machined
            .test_cut_joint(members, &JointSettings::default())
            .unwrap();
        assert!(
            machined
                .joint_defects(&stock, members, overlap, &Default::default())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn interference_requires_shared_volume_inside_the_receiver() {
        let (mut stock, [a, b]) = pair();
        let overlap = stock.prepare_joinery([a, b]).unwrap().overlap();
        let issue = stock
            .joint_defects(&stock, [a, b], overlap, &Default::default())
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(issue.fault, JointFault::Interference);
        assert_eq!(issue.member, None);
        let outside = board_at(&mut stock, DVec3::splat(2.), DVec3::splat(2.1), false);
        assert!(
            stock
                .joint_interference(&stock, a, b, outside)
                .unwrap()
                .is_none()
        );
        let receiver = board_at(
            &mut stock,
            DVec3::new(0.26, 0., 0.),
            DVec3::new(0.29, 0.1, 0.2),
            false,
        );
        let issue = stock
            .joint_interference(&stock, a, b, receiver)
            .unwrap()
            .unwrap();
        assert!(
            issue
                .triangles
                .iter()
                .flatten()
                .all(|p| p.x >= 0.26 - EPS && p.x <= 0.29 + EPS)
        );
    }
}
