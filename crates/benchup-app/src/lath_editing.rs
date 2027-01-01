//! Drawing a lath, and changing one by its pins while the Lath tool is active.
use super::*;
use benchup_core::lath::{onto_plane, upright};
use benchup_core::{ConstructionGuide, LathShape, tr};

/// How near the pointer must be to a pin or the curve, in points.
const REACH: f64 = 8.;

/// What the next lath is; remembered.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct LathSettings {
    /// Around pins, instead of a bow between two ends.
    pub(super) pins: bool,
    pub(super) show_bend: bool,
}

/// A pin held by the pointer; the model changes when it is let go.
pub(super) struct LathDrag {
    pub(super) id: u64,
    pub(super) guide: ConstructionGuide,
    pin: usize,
    start: Pos2,
    added: bool,
    moved: bool,
}

/// Up in the plane of a bow, square to the line between its ends.
fn rise(start: DVec3, end: DVec3, normal: DVec3) -> DVec3 {
    normal.cross(end - start).normalize_or_zero()
}

impl BenchUpApp {
    /// The one lath in the selection.
    pub(super) fn selected_lath(&self) -> Option<u64> {
        let mut laths = self.selected.iter().copied()
            .filter(|id| self.doc.model.guides.get(id).is_some_and(|g| g.lath.is_some()));
        let lath = laths.next()?;
        laths.next().is_none().then_some(lath)
    }

    /// The pin chosen on the selected lath.
    pub(super) fn chosen_lath_pin(&self) -> Option<usize> {
        let (id, pin) = self.lath_pin?;
        (self.tool == Tool::Lath && self.selected_lath() == Some(id)
            && pin < self.doc.model.guides[&id].lath_pins().len()).then_some(pin)
    }

    pub(super) fn drawing_lath(&self) -> bool {
        self.tool == Tool::Lath && self.measurement.as_ref().is_some_and(|m| !m.complete)
    }

    /// Square to the plane of the lath being drawn: the locked plane, the clicked face when the
    /// second point lies on it too, or else upright.
    pub(super) fn lath_normal(&self, points: &[DVec3]) -> Option<DVec3> {
        let m = self.measurement.as_ref()?;
        if m.complete {
            return Some(m.normal);
        }
        if let Some(axis) = self.shape_lock() {
            return Some(axis.vector());
        }
        let [start, second, ..] = points else { return None };
        let along = *second - *start;
        if m.normal != DVec3::ZERO && along.dot(m.normal).abs() < 1e-6 {
            return Some(m.normal);
        }
        Some(upright(*start, *second, self.doc.camera.target - self.doc.camera.eye()))
    }

    /// The lath through the clicked points, and where the pointer is.
    pub(super) fn drawn_lath(&self, points: &[DVec3]) -> Result<ConstructionGuide, &'static str> {
        let normal = self.lath_normal(points).ok_or(tr!("core.lath.place_two_pins"))?;
        let mut guide = match points {
            _ if self.lath_settings.pins => ConstructionGuide::lath_around(points, normal, [None; 2]),
            [start, end, top] => ConstructionGuide::bow_between(*start, *end, *top, normal),
            _ => Err(tr!("core.lath.choose_a_lath")),
        }?;
        if let Some(lath) = &mut guide.lath {
            lath.show_bend = self.lath_settings.show_bend;
        }
        Ok(guide)
    }

    /// Where the pointer is in a plane: what it catches, put square onto the plane, or else the plane itself.
    fn snap_in_plane(&self, pos: Pos2, origin: DVec3, normal: DVec3, from: Option<DVec3>) -> Option<Snap> {
        let caught = self.infer_snap(pos, from, None, self.doc.snap_to_axes).filter(|snap| match snap.kind {
            Inference::Plane => false,
            Inference::OnFace | Inference::OnAxis(_) | Inference::Axis(_) | Inference::Aligned =>
                (snap.point - origin).dot(normal).abs() < 1e-6,
            _ => true,
        });
        let snap = if let Some(snap) = caught { snap } else {
            let ray = self.doc.camera.ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
            let facing = ray.direction.dot(normal);
            let t = (origin - ray.origin).dot(normal) / facing;
            (facing.abs() > 1e-3 && t > 0.).then(|| Snap { point: ray.origin + ray.direction * t, kind: Inference::Plane })?
        };
        let snap = if self.snap_to_grid {
            let step = grid::configured_spacing(&self.doc.camera, &self.doc.display);
            grid::snap_with_geometry(snap, step, Some(normal), None, &self.doc.model, None)
        } else {
            snap
        };
        Some(Snap { point: onto_plane(snap.point, origin, normal), ..snap })
    }

    /// The crown of a bow stands over the middle between its ends, as high as the pointer.
    fn snap_crown(&self, pos: Pos2, start: DVec3, end: DVec3, normal: DVec3) -> Option<Snap> {
        let middle = (start + end) * 0.5;
        let up = rise(start, end, normal);
        let caught = self.infer_snap(pos, None, None, false).filter(|s| matches!(s.kind,
            Inference::Endpoint | Inference::Midpoint | Inference::FaceCenter | Inference::Origin
            | Inference::OnEdge | Inference::OnGuide | Inference::GuidePoint));
        let (height, kind) = if let Some(snap) = caught {
            ((snap.point - middle).dot(up), snap.kind)
        } else {
            let ray = self.doc.camera.ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
            let facing = ray.direction.dot(normal);
            // Seen from its side the plane is a line; the height is still clear.
            let point = if facing.abs() > 1e-3 {
                let t = (middle - ray.origin).dot(normal) / facing;
                (t > 0.).then(|| ray.origin + ray.direction * t)?
            } else {
                ray.axis(middle, up)?
            };
            let height = (point - middle).dot(up);
            let step = grid::configured_spacing(&self.doc.camera, &self.doc.display);
            (if self.snap_to_grid { (height / step).round() * step } else { height }, Inference::Plane)
        };
        Some(Snap { point: middle + up * height, kind })
    }

    /// Returns whether the pointer is dealt with; the first points of a lath are found as for other tools.
    pub(super) fn update_lath(&mut self, pos: Pos2) -> bool {
        let snap = if self.lath_end_pick.is_some() {
            self.infer_snap(pos, None, None, false)
        } else if self.lath_drag.is_some() {
            self.drag_lath_pin(pos)
        } else {
            let points = self.measurement.as_ref().filter(|m| !m.complete).map_or(vec![], |m| m.points.clone());
            let Some((start, normal)) = points.first().copied().zip(self.lath_normal(&points)) else { return false };
            match points[..] {
                [_, end] if !self.lath_settings.pins => self.snap_crown(pos, start, end, normal),
                _ => self.snap_in_plane(pos, start, normal, points.last().copied()),
            }
        };
        self.drawing_reference = None;
        self.drawing_guide = None;
        self.drawing_axis_guides.clear();
        self.drawing_projection = None;
        self.snap = snap;
        true
    }

    pub(super) fn lath_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        if self.lath_end_pick.is_some() {
            return self.pick_lath_end(pos, ctx);
        }
        if self.measurement_precision_available() && !self.length_input.trim().is_empty() {
            return self.commit_measurement_value(ctx);
        }
        if !self.drawing_lath() {
            self.length_input.clear();
            self.measurement = None;
            self.snap = None;
            self.lath_pin = None;
            self.selected.clear();
        }
        self.update_measurement(pos);
        let points = self.measurement.as_ref().map_or(vec![], |m| m.points.clone());
        let near_last = |p: DVec3| self.screen_distance(p, pos).is_some_and(|d| d < REACH);
        if self.lath_settings.pins && points.len() > 1 && near_last(points[points.len() - 1]) {
            return self.finish_lath(ctx);
        }
        let Some(snap) = self.snap else {
            return self.say(ctx, tr!("measurement_tools.move_over_the_model_or_drawing_plane_to"));
        };
        if points.is_empty() {
            let size = dv(self.viewport.size());
            let ray = self.doc.camera.ray(dv(pos - self.viewport.min), size);
            // None when nothing but the ground is clicked.
            let normal = self.picking_cache.nearest(&self.face_cache, &self.entity_cache, ray, false)
                .and_then(|(id, _, _)| benchup_core::faces::plane(&self.doc.model, &self.doc.model.faces[&id].vertices))
                .filter(|plane| (snap.point - plane.origin).dot(plane.normal).abs() < 1e-6)
                .map_or(DVec3::ZERO, |plane| plane.normal);
            self.measurement = Some(measurement_tools::Measurement { points: vec![snap.point], normal, ..Default::default() });
            return;
        }
        self.add_lath_point(snap.point, ctx);
    }

    fn screen_distance(&self, p: DVec3, pos: Pos2) -> Option<f64> {
        Some(self.doc.camera.project(p, dv(self.viewport.size()))?.distance(dv(pos - self.viewport.min)))
    }

    /// Take the next point if the lath can be made with it; the third completes a bow.
    fn add_lath_point(&mut self, point: DVec3, ctx: &egui::Context) {
        let mut points = self.measurement.as_ref().map_or(vec![], |m| m.points.clone());
        points.push(point);
        let pins = self.lath_settings.pins;
        let possible = if pins || points.len() == 3 {
            self.drawn_lath(&points).map(|_| ())
        } else if points[0].distance(point) < 1e-6 {
            Err(tr!("core.lath.place_the_ends_apart"))
        } else {
            Ok(())
        };
        if let Err(message) = possible {
            return self.say(ctx, message);
        }
        let complete = !pins && points.len() == 3;
        self.measurement.as_mut().unwrap().points = points;
        self.length_input.clear();
        if complete {
            self.finish_lath(ctx);
        }
    }

    /// Enter: a typed height of a bow, a typed distance to the next pin, or the last pin.
    pub(super) fn commit_lath_value(&mut self, ctx: &egui::Context) {
        let typed = !self.length_input.trim().is_empty();
        if self.lath_settings.pins && !typed {
            return self.finish_lath(ctx);
        }
        let point = match self.precise_lath_point() {
            Ok(point) => point,
            Err(message) => return self.say(ctx, message),
        };
        let m = self.measurement.as_mut().unwrap();
        if m.complete {
            // The bow just drawn gets another height.
            m.points[2] = point;
            self.finish_lath(ctx);
        } else {
            self.add_lath_point(point, ctx);
        }
    }

    pub(super) fn precise_lath_point(&self) -> Result<DVec3, &'static str> {
        let length = precision::positive_length(&self.length_input, self.doc.display.units.length)?;
        let m = self.measurement.as_ref().ok_or(tr!("measurement_tools.choose_a_starting_point_first"))?;
        let pointer = m.points.get(2).copied().filter(|_| !self.lath_settings.pins).or(self.snap.map(|s| s.point));
        if self.lath_settings.pins {
            let last = m.points[m.points.len() - 1];
            let way = pointer.and_then(|p| (p - last).try_normalize())
                .ok_or(tr!("measurement_tools.move_the_pointer_to_choose_a_direction_first"))?;
            return Ok(last + way * length);
        }
        let normal = self.lath_normal(&m.points).ok_or(tr!("core.lath.place_the_ends_apart"))?;
        let middle = (m.points[0] + m.points[1]) * 0.5;
        let up = rise(m.points[0], m.points[1], normal);
        let side = if pointer.is_some_and(|p| (p - middle).dot(up) < 0.) { -1. } else { 1. };
        Ok(middle + up * (length * side))
    }

    /// Add the drawn lath, or give the bow just drawn its typed height.
    fn finish_lath(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.measurement.clone() else { return };
        let (guide, normal) = match self.drawn_lath(&m.points) {
            Ok(guide) => { let normal = guide.lath.as_ref().unwrap().normal; (guide, normal) }
            Err(message) => return self.say(ctx, message),
        };
        let before = self.doc.model.clone();
        let drawn = m.guide_id.filter(|id| before.guides.contains_key(id));
        let result = match drawn {
            Some(id) => self.doc.model.set_lath(id, guide).map(|()| id),
            None => self.doc.model.add_lath(guide),
        };
        let id = match result {
            Ok(id) => id,
            Err(message) => {
                self.measurement = None;
                return self.say(ctx, message);
            }
        };
        self.finish_edit(if drawn.is_some() { tr!("lath.change") } else { tr!("lath.add") }, before, ctx);
        self.reset_axis_locks_after_action();
        self.length_input.clear();
        if !self.doc.model.guides.contains_key(&id) { return; }
        self.doc.display.guides = true;
        self.selected = BTreeSet::from([id]);
        self.lath_pin = None;
        m.guide_id = Some(id);
        m.normal = normal;
        m.complete = true;
        self.measurement = Some(m);
    }

    /// Change one lath as an undo step of its own. Returns whether it was possible.
    pub(super) fn change_lath(&mut self, id: u64, guide: ConstructionGuide, label: &str, ctx: &egui::Context) -> bool {
        let before = self.doc.model.clone();
        if let Err(message) = self.doc.model.set_lath(id, guide) {
            self.say(ctx, message);
            return false;
        }
        // A typed value would go to the lath as it was drawn.
        self.measurement = None;
        self.length_input.clear();
        self.finish_edit(label, before, ctx);
        true
    }

    /// Take the pin under the pointer, or put a new one on the curve there.
    pub(super) fn grab_lath(&mut self, pos: Pos2) -> bool {
        if self.drawing_lath() || self.lath_end_pick.is_some() || !self.doc.display.guides || !self.length_input.trim().is_empty() {
            return false;
        }
        let Some(id) = self.selected_lath().filter(|id| !self.doc.model.is_locked(*id) && !self.doc.model.is_hidden(*id)) else { return false };
        let guide = &self.doc.model.guides[&id];
        let near = guide.lath_pins().into_iter().enumerate()
            .filter_map(|(pin, p)| Some((pin, self.screen_distance(p, pos)?)))
            .filter(|(_, d)| *d < REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let (guide, pin, added) = if let Some((pin, _)) = near {
            (guide.clone(), pin, false)
        } else {
            let Some((at, _)) = guide.chain_at(&self.doc.camera, dv(self.viewport.size()), dv(pos - self.viewport.min), REACH, |_| true) else { return false };
            let Ok((guide, pin)) = guide.with_new_pin(at) else { return false };
            (guide, pin, true)
        };
        self.lath_pin = Some((id, pin));
        self.lath_drag = Some(LathDrag { id, guide, pin, start: pos, added, moved: false });
        true
    }

    fn drag_lath_pin(&mut self, pos: Pos2) -> Option<Snap> {
        let drag = self.lath_drag.as_ref()?;
        // A click that shakes a little moves nothing.
        if !drag.moved && drag.start.distance(pos) < 4. {
            return None;
        }
        let lath = drag.guide.lath.as_ref()?;
        let pins = drag.guide.lath_pins();
        let snap = match lath.shape {
            LathShape::Bow { .. } if drag.pin == 1 => self.snap_crown(pos, pins[0], pins[2], lath.normal),
            _ => self.snap_in_plane(pos, drag.guide.origin, lath.normal, None),
        }?;
        // Where no lath is possible, such as on the next pin, it stays as it was.
        let guide = drag.guide.with_pin(drag.pin, snap.point).ok()?;
        let drag = self.lath_drag.as_mut()?;
        drag.guide = guide;
        drag.moved = true;
        Some(snap)
    }

    pub(super) fn drop_lath_pin(&mut self, pos: Pos2, ctx: &egui::Context) {
        if self.viewport.contains(pos) {
            self.update_measurement(pos);
        }
        let Some(drag) = self.lath_drag.take() else { return };
        self.snap = None;
        if drag.added || drag.moved {
            let label = if drag.added { tr!("lath.add_pin") } else { tr!("lath.move_pin") };
            if !self.change_lath(drag.id, drag.guide, label, ctx) {
                self.lath_pin = None;
            }
        }
    }

    /// Delete pulls the chosen pin out. Returns false when the lath itself is meant.
    pub(super) fn pull_lath_pin(&mut self, ctx: &egui::Context) -> bool {
        let Some((id, pin)) = self.selected_lath().zip(self.chosen_lath_pin()) else { return false };
        if self.lath_drag.is_some() {
            return true;
        }
        let Some(guide) = self.doc.model.guides[&id].without_pin(pin) else { return false };
        self.lath_pin = None;
        self.change_lath(id, guide, tr!("lath.pull_pin"), ctx);
        true
    }

    /// Esc lets go of a pin, then of the lath; drawing is stopped as for other tools.
    pub(super) fn cancel_lath(&mut self) -> bool {
        if self.lath_drag.take().is_some() {
            self.gesture = None;
            self.snap = None;
            return true;
        }
        if self.lath_end_pick.take().is_some() {
            return true;
        }
        if self.tool != Tool::Lath || self.drawing_lath() || self.selected_lath().is_none() {
            return false;
        }
        self.measurement = None;
        self.length_input.clear();
        self.lath_pin = None;
        self.selected.clear();
        true
    }

    pub(super) fn start_lath_end_pick(&mut self, id: u64, last: bool) {
        self.set_tool(Tool::Lath);
        self.lath_end_pick = Some((id, last));
    }

    fn pick_lath_end(&mut self, pos: Pos2, ctx: &egui::Context) {
        self.update_measurement(pos);
        let Some(direction) = self.snap.and_then(|snap| self.tape_reference_direction(snap)) else {
            return self.say(ctx, tr!("lath.click_a_line_for_the_end"));
        };
        if let Some((id, last)) = self.lath_end_pick.take() {
            self.hold_lath_end(id, last, Some(direction), ctx);
        }
    }

    /// Hold an end along a line, whichever way the line was drawn, or let it go free.
    pub(super) fn hold_lath_end(&mut self, id: u64, last: bool, along: Option<DVec3>, ctx: &egui::Context) {
        let Some(guide) = self.doc.model.guides.get(&id) else { return };
        let way = guide.lath_way(last).unwrap_or_default();
        match guide.with_end(last, along.map(|d| if d.dot(way) < 0. { -d } else { d })) {
            Ok(guide) => { self.change_lath(id, guide, tr!("lath.change"), ctx); }
            Err(message) => self.say(ctx, message),
        }
    }

    /// Bow or pins, in the strip over the model.
    pub(super) fn lath_shape_choice(&mut self, ui: &mut egui::Ui) {
        viewports::quick_views::view_strip(ui, |ui| {
            for (pins, label) in [(false, tr!("lath.bow")), (true, tr!("lath.pins"))] {
                if viewports::quick_views::view_button(ui, label, self.lath_settings.pins == pins, None)
                    .on_hover_text(tr!("lath.shape_hint")).clicked() && self.lath_settings.pins != pins
                {
                    self.lath_settings.pins = pins;
                    self.measurement = None;
                    self.length_input.clear();
                }
            }
        });
    }

    pub(super) fn lath_status(&self) -> &'static str {
        if self.lath_end_pick.is_some() {
            return tr!("lath.click_a_line_for_the_end");
        }
        match &self.measurement {
            Some(m) if m.complete && !self.lath_settings.pins => tr!("lath.added_type_a_height_to_adjust"),
            None | Some(measurement_tools::Measurement { complete: true, .. }) => if self.selected_lath().is_some() {
                tr!("lath.change_its_pins")
            } else {
                self.tool.instructions()
            },
            Some(_) if self.lath_settings.pins => tr!("lath.click_the_next_pin"),
            Some(m) if m.points.len() == 1 => tr!("lath.click_the_other_end"),
            Some(_) => tr!("lath.click_the_crown_or_type_the_height"),
        }
    }

    /// The pins of the lath that the tool can change.
    pub(super) fn paint_lath_pins(&self, p: &egui::Painter, rect: Rect, color: Color32) {
        if self.tool != Tool::Lath || self.drawing_lath() || self.history_preview.is_some() || !self.doc.display.guides { return; }
        let Some(id) = self.selected_lath().filter(|id| !self.doc.model.is_hidden(*id)) else { return };
        let guide = self.lath_drag.as_ref().filter(|d| d.id == id).map_or(&self.doc.model.guides[&id], |d| &d.guide);
        let chosen = self.lath_drag.as_ref().map(|d| d.pin).or(self.chosen_lath_pin());
        for (pin, at) in guide.lath_pins().into_iter().enumerate() {
            let Some(at) = self.doc.camera.project(at, dv(rect.size())) else { continue };
            let at = rect.min + pv(at);
            p.circle_filled(at, 4., if chosen == Some(pin) { color } else { Palette::for_painter(p).paper });
            p.circle_stroke(at, 4., Stroke::new(1.5, color));
        }
    }
}
