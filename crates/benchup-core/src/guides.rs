//! Construction references, deliberately separate from edges and faces.
use crate::{Camera, DVec2, DVec3, Model};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConstructionGuide {
    pub origin: DVec3,
    /// A unit direction for an infinite line; None denotes a guide point, a chain, a lath or a circle.
    pub direction: Option<DVec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain: Option<crate::Chain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lath: Option<crate::Lath>,
    /// A circle or arc around `origin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circle: Option<crate::CircleGuide>,
    /// Where a line drawn between two points began; it ended at `origin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<DVec3>,
    /// Marks on a line between those two points. A chain has its own setting.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_marks: bool,
}

impl ConstructionGuide {
    /// Clip the visible infinite line identically for drawing and picking.
    pub fn screen_segment(&self, camera: &Camera, size: DVec2) -> Option<(DVec2, DVec2)> {
        let direction = self.direction?;
        let center = self.origin + direction * (camera.target - self.origin).dot(direction);
        let extent = camera.distance.max(1.) * 100.;
        camera.segment(
            center - direction * extent,
            center + direction * extent,
            size,
        )
    }

    /// The guide with every point moved by `f`; None when that flattens it.
    pub fn map(&self, f: impl Fn(DVec3) -> DVec3) -> Option<Self> {
        let origin = f(self.origin);
        let direction = match self.direction {
            Some(d) => Some((f(self.origin + d) - origin).try_normalize()?),
            None => None,
        };
        let chain = self.chain.as_ref().map(|c| crate::Chain { end: f(c.end), top: f(c.top), settings: c.settings });
        let lath = match &self.lath {
            Some(l) => Some(l.map(self.origin, &f)?),
            None => None,
        };
        let circle = match &self.circle {
            Some(c) => Some(c.map(self.origin, &f)?),
            None => None,
        };
        let guide = Self { origin, direction, chain, lath, circle, start: self.start.map(&f), show_marks: self.show_marks };
        guide.valid().then_some(guide)
    }

    pub fn shift(&mut self, offset: DVec3) {
        self.origin += offset;
        if let Some(start) = &mut self.start {
            *start += offset;
        }
        if let Some(chain) = &mut self.chain {
            chain.end += offset;
            chain.top += offset;
        }
        if let Some(lath) = &mut self.lath {
            lath.shift(offset);
        }
        if let Some(circle) = &mut self.circle {
            circle.begin += offset;
        }
    }

    /// The points that say how much room the guide takes; a line has no end.
    pub fn extent(&self) -> Vec<DVec3> {
        if self.is_curve() { self.points() } else { vec![self.origin] }
    }

    /// What is seen of a line or a curve, for drawing and picking; empty for a point.
    pub fn screen_lines(&self, camera: &Camera, size: DVec2) -> Vec<(DVec2, DVec2)> {
        if !self.is_curve() {
            return self.screen_segment(camera, size).into_iter().collect();
        }
        screen_curve(&self.points(), self.drawn_step(), camera, size)
    }

    /// Every fourth point of a chain or lath is enough for the eye; a large circle needs all.
    pub fn drawn_step(&self) -> usize {
        if self.circle.is_some() { 1 } else { 4 }
    }

    pub fn is_point(&self) -> bool {
        self.direction.is_none() && !self.is_curve()
    }

    pub fn valid(&self) -> bool {
        self.origin.is_finite()
            && self.origin.abs().max_element() <= 1e10
            && self
                .direction
                .is_none_or(|d| d.is_finite() && (d.length() - 1.).abs() < 1e-7)
            && self.start.is_none_or(|p| self.direction.is_some() && p.is_finite() && p.abs().max_element() <= 1e10)
            && self.chain.as_ref().is_none_or(|chain| self.direction.is_none() && chain.valid(self.origin))
            && self.lath.as_ref().is_none_or(|lath| self.direction.is_none() && self.chain.is_none() && lath.valid(self.origin))
            && self.circle.as_ref().is_none_or(|circle| self.direction.is_none() && self.chain.is_none() && self.lath.is_none() && circle.valid(self.origin))
    }
}

/// The curve on the screen, through every `step`th point.
pub fn screen_curve(points: &[DVec3], step: usize, camera: &Camera, size: DVec2) -> Vec<(DVec2, DVec2)> {
    let points: Vec<_> = points.iter().step_by(step).collect();
    points.windows(2).filter_map(|p| camera.segment(*p[0], *p[1], size)).collect()
}

impl Model {
    pub fn clear_guides(&mut self) {
        let removed: std::collections::BTreeSet<_> = self.guides.keys().copied().collect();
        self.guides.clear();
        for object in self.objects.values_mut() {
            object
                .definition_entities
                .retain(|_, id| !removed.contains(id));
        }
        self.clean_entity_state();
    }

    pub fn add_guide(
        &mut self,
        origin: DVec3,
        direction: Option<DVec3>,
    ) -> Result<u64, &'static str> {
        let direction = direction
            .map(|d| d.try_normalize().ok_or(tr!("core.guides.choose_a_direction_for_the_guide")))
            .transpose()?;
        self.insert_guide(ConstructionGuide { origin, direction, chain: None, lath: None, circle: None, start: None, show_marks: false })
    }

    /// Show or hide the marks on a line that was drawn between two points.
    pub fn set_guide_marks(&mut self, id: u64, show: bool) -> Result<(), &'static str> {
        if self.edit_context.is_some() {
            return self.edit_in_context(|model| model.set_guide_marks(id, show));
        }
        if self.is_locked(id) {
            return Err(tr!("core.modeling.unlock_the_selection_before_editing_it"));
        }
        if let Some(guide) = self.guides.get_mut(&id).filter(|g| g.start.is_some()) {
            guide.show_marks = show;
        }
        Ok(())
    }

    pub fn insert_guide(&mut self, guide: ConstructionGuide) -> Result<u64, &'static str> {
        if let Some(context) = self.edit_context {
            if !self.objects.contains_key(&context)
                || self
                    .edit_path()
                    .iter()
                    .any(|id| !matches!(self.objects[id].kind, crate::ObjectKind::Group))
            {
                return self.edit_in_context(|model| model.insert_guide(guide));
            }
            if self.is_locked(context) {
                return Err(tr!("core.edit_context.unlock_the_object_before_editing_it"));
            }
        }
        if !guide.valid() {
            return Err(tr!("core.guides.invalid_guide_coordinates"));
        }
        let id = self.id();
        self.guides.insert(id, guide);
        if let Some(context) = self.edit_context {
            self.objects.get_mut(&context).unwrap().entities.insert(id);
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, History};
    use std::collections::BTreeSet;

    #[test]
    fn guides_are_entities_and_locked_guides_cannot_be_erased() {
        let mut model = Model::default();
        let id = model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        let selected = BTreeSet::from([id]);
        assert!(model.contains_entity(&id));
        assert_eq!(model.entity_in_context(id), Some(id));
        assert_eq!(model.selectable_entities(), selected);
        model.locked.insert(id);
        model.erase(&selected);
        assert!(model.guides.contains_key(&id));
        assert!(model.move_selection(&selected, DVec3::Z).is_err());
        model.locked.clear();
        model.hidden.insert(id);
        assert!(model.selectable_entities().is_empty());
        model.validate().unwrap();
        model.hidden.clear();
        model.erase(&selected);
        assert!(model.guides.is_empty());
        assert!(!model.contains_entity(&id));
        model.validate().unwrap();
    }

    #[test]
    fn guide_selection_supports_copy_paste_transform_and_move_previews() {
        let mut model = Model::default();
        let id = model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        let point = model.add_guide(DVec3::new(1., 2., 3.), None).unwrap();
        let selected = BTreeSet::from([id, point]);
        let copy = model.copy_entities(&selected);
        assert_eq!(copy.guides, model.guides);
        assert!(copy.bounds().is_some());
        let before = model.clone();
        let moving = crate::modeling::MovePreview::new(&model, &selected).unwrap();
        let mut preview = model.clone();
        moving.update(&mut preview, DVec3::Z).unwrap();
        model.move_selection(&selected, DVec3::Z).unwrap();
        assert_eq!(preview, model);
        assert_eq!(model.guides[&id].origin, DVec3::Y + DVec3::Z);
        assert_eq!(model.guides[&point].origin, DVec3::new(1., 2., 4.));
        model
            .rotate_selection(&selected, DVec3::ZERO, DVec3::Z, 90.)
            .unwrap();
        assert!(model.guides[&id].direction.unwrap().distance(DVec3::Y) < 1e-6);
        let pasted = model.paste_entities(&copy, DVec3::X * 2.);
        assert_eq!(pasted.len(), 2);
        assert!(pasted.iter().all(|id| !selected.contains(id)));
        for id in pasted {
            let guide = &model.guides[&id];
            assert!(
                before
                    .guides
                    .values()
                    .any(|source| source.direction == guide.direction
                        && source.origin + DVec3::X * 2. == guide.origin)
            );
        }
        model.validate().unwrap();
    }

    #[test]
    fn guides_inside_components_copy_and_sync_and_clear_without_removing_geometry() {
        let mut model = Model::default();
        let guide = model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let group = model
            .make_object(&BTreeSet::from([guide, edge]), true, "Guides")
            .unwrap();
        let guide = *model.objects[&group]
            .entities
            .iter()
            .find(|id| model.guides.contains_key(id))
            .unwrap();
        assert_eq!(model.entity_in_context(guide), Some(group));
        let copy = model.copy_entities(&BTreeSet::from([group]));
        let peer = *model.paste_entities(&copy, DVec3::Y * 3.).first().unwrap();
        assert!(model.enter_object(group));
        model
            .move_selection(&BTreeSet::from([guide]), DVec3::Z)
            .unwrap();
        let peer_guide = *model.objects[&peer]
            .entities
            .iter()
            .find(|id| model.guides.contains_key(id))
            .unwrap();
        assert_eq!(
            model.guides[&peer_guide].origin,
            model.guides[&guide].origin + DVec3::Y * 3.
        );
        let created = model.add_guide(DVec3::Z * 2., Some(DVec3::Y)).unwrap();
        assert_eq!(model.entity_in_context(created), Some(created));
        assert!(model.objects[&group].entities.contains(&created));
        model.validate().unwrap();
        model.erase(&BTreeSet::from([created]));
        assert!(!model.guides.contains_key(&created));
        model.validate().unwrap();
        let edges = model.edges.clone();
        model.clear_guides();
        assert!(model.guides.is_empty());
        assert_eq!(model.edges, edges);
        model.validate().unwrap();
    }

    fn measured(start: DVec3, end: DVec3, show_marks: bool) -> ConstructionGuide {
        ConstructionGuide { origin: end, direction: Some((end - start).normalize()), chain: None, lath: None, circle: None, start: Some(start), show_marks }
    }

    #[test]
    fn a_line_between_two_points_is_marked_from_both_ends() {
        let guide = measured(DVec3::X, DVec3::X * 4., true);
        let golden = (5_f64.sqrt() - 1.) / 2.;
        let mut at: Vec<f64> = guide.marks().iter().map(|p| (p.x - 1.) / 3.).collect();
        at.sort_by(f64::total_cmp);
        let expected = [1. / 3., 1. - golden, 0.5, golden, 2. / 3.];
        assert_eq!(at.len(), 5);
        assert!(at.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-12), "{at:?}");
        // Both ends are caught as well, but only while the marks are shown.
        assert_eq!(guide.snap_points().len(), 7);
        let plain = measured(DVec3::X, DVec3::X * 4., false);
        assert!(plain.marks().is_empty());
        assert_eq!(plain.snap_points(), vec![DVec3::X * 4.]);
        let endless = ConstructionGuide { start: None, ..guide };
        assert!(endless.marks().is_empty() && endless.snap_points().len() == 1);
    }

    #[test]
    fn marks_follow_move_rotate_copy_and_groups_and_are_saved() {
        let mut model = Model::default();
        let id = model.insert_guide(measured(DVec3::ZERO, DVec3::X * 3., true)).unwrap();
        let selected = BTreeSet::from([id]);
        let middle = |model: &Model, id: u64| model.guides[&id].marks().into_iter()
            .find(|p| (p.distance(model.guides[&id].origin) - 1.5).abs() < 1e-6).unwrap();
        model.move_selection(&selected, DVec3::Y).unwrap();
        assert!(middle(&model, id).distance(DVec3::new(1.5, 1., 0.)) < 1e-6);
        model.rotate_selection(&selected, DVec3::ZERO, DVec3::Z, 90.).unwrap();
        assert!(middle(&model, id).distance(DVec3::new(-1., 1.5, 0.)) < 1e-6);
        let copy = model.copy_entities(&selected);
        let pasted = *model.paste_entities(&copy, DVec3::X * 2.).first().unwrap();
        assert!(middle(&model, pasted).distance(DVec3::new(1., 1.5, 0.)) < 1e-6);
        // Linked components: the marks of the other one stay on its own line.
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let group = model.make_object(&BTreeSet::from([id, edge]), true, "Wall").unwrap();
        let copy = model.copy_entities(&BTreeSet::from([group]));
        let peer = *model.paste_entities(&copy, DVec3::X * 5.).first().unwrap();
        let line_in = |model: &Model, object: u64| *model.objects[&object].entities.iter().find(|id| model.guides.contains_key(id)).unwrap();
        assert!(model.enter_object(group));
        let inner = line_in(&model, group);
        model.set_guide_marks(inner, false).unwrap();
        assert!(model.guides[&line_in(&model, peer)].marks().is_empty());
        model.set_guide_marks(inner, true).unwrap();
        let (own, other) = (line_in(&model, group), line_in(&model, peer));
        assert!(middle(&model, other).distance(middle(&model, own) + DVec3::X * 5.) < 1e-6);
        model.validate().unwrap();
        let doc = Document { model, ..Default::default() };
        let loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(loaded.model.guides, doc.model.guides);
    }

    #[test]
    fn marks_need_two_points_and_an_unlocked_line_and_leave_other_files_alone() {
        let mut model = Model::default();
        let line = model.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
        model.set_guide_marks(line, true).unwrap();
        assert!(!model.guides[&line].show_marks);
        let json = serde_json::to_string(&model.guides[&line]).unwrap();
        assert!(!json.contains("start") && !json.contains("marks"), "{json}");
        let id = model.insert_guide(measured(DVec3::ZERO, DVec3::X, false)).unwrap();
        model.locked.insert(id);
        assert!(model.set_guide_marks(id, true).is_err());
        let broken = ConstructionGuide { start: Some(DVec3::NAN), ..measured(DVec3::ZERO, DVec3::X, false) };
        assert!(model.insert_guide(broken).is_err());
    }

    #[test]
    fn picking_and_box_selection_use_the_visible_infinite_line_and_legacy_points() {
        let mut model = Model::default();
        let camera = Camera::default();
        let size = DVec2::new(900., 700.);
        let id = model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        let point = camera.project(DVec3::new(3., 1., 0.), size).unwrap();
        assert_eq!(
            crate::selection::pick_guide(&model, &camera, size, point, 8.),
            Some(id)
        );
        let start = point - DVec2::splat(15.);
        let end = point + DVec2::splat(15.);
        assert_eq!(
            crate::selection::box_select(&model, &camera, size, start, end),
            BTreeSet::from([id])
        );
        assert!(
            crate::selection::box_select_with_guides(&model, &camera, size, start, end, false)
                .is_empty()
        );
        model.hidden.insert(id);
        assert_eq!(
            crate::selection::pick_guide(&model, &camera, size, point, 8.),
            None
        );
        let point_id = model.add_guide(-DVec3::Y, None).unwrap();
        let point = camera.project(-DVec3::Y, size).unwrap();
        assert_eq!(
            crate::selection::pick_guide(&model, &camera, size, point, 8.),
            Some(point_id)
        );
    }

    #[test]
    fn guides_roundtrip_and_undo_without_creating_model_geometry() {
        let mut doc = Document::default();
        let before = doc.model.clone();
        doc.model.add_guide(DVec3::Y, Some(DVec3::X * 10.)).unwrap();
        doc.model.add_guide(DVec3::new(1., 2., 3.), None).unwrap();
        doc.model.validate().unwrap();
        doc.history.record("Add guides", before.clone(), &doc.model);
        let loaded = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(loaded.model, doc.model);
        let mut restored = loaded;
        assert!(restored.history.undo(&mut restored.model));
        assert_eq!(restored.model, before);
        assert!(restored.history.redo(&mut restored.model));
        assert_eq!(restored.model, doc.model);
        assert!(doc.model.vertices.is_empty());
        assert!(doc.model.edges.is_empty());
        assert!(doc.model.faces.is_empty());
        let mut history = History::default();
        history.record("No change", doc.model.clone(), &doc.model);
        assert!(history.undo_label().is_none());
    }

    #[test]
    fn old_documents_default_to_no_guides_and_invalid_guides_are_rejected() {
        let mut json = serde_json::to_value(Document::default()).unwrap();
        json["model"].as_object_mut().unwrap().remove("guides");
        let mut model = Document::from_json(&json.to_string()).unwrap().model;
        assert!(model.guides.is_empty());
        for (origin, direction) in [
            (DVec3::NAN, None),
            (DVec3::X * 1e11, None),
            (DVec3::ZERO, Some(DVec3::ZERO)),
            (DVec3::ZERO, Some(DVec3::NAN)),
        ] {
            assert!(model.add_guide(origin, direction).is_err());
            assert_eq!(model, Model::default());
        }
        let id = model.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
        model.guides.get_mut(&id).unwrap().direction = Some(DVec3::X * 2.);
        assert!(model.validate().is_err());
    }
}

#[cfg(test)]
mod local_guide_tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn plain_group_guides_match_transactions_and_reject_locked_or_invalid_edits() {
        let mut model = Model::default();
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let group = model
            .make_object(&BTreeSet::from([edge]), false, "Group")
            .unwrap();
        model.edit_context = Some(group);
        let mut reference = model.clone();
        reference
            .edit_in_context(|local| local.add_guide(DVec3::Y, Some(DVec3::X)))
            .unwrap();
        model.add_guide(DVec3::Y, Some(DVec3::X)).unwrap();
        assert_eq!(model, reference);
        let before = model.clone();
        assert!(model.add_guide(DVec3::splat(f64::NAN), None).is_err());
        assert_eq!(model, before);
        model.locked.insert(group);
        let before = model.clone();
        assert!(model.add_guide(DVec3::Y, None).is_err());
        assert_eq!(model, before);
        model.validate().unwrap();
    }
}
