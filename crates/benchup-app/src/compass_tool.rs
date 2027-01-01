//! The compass: circles and arcs around a centre, as guides.
use super::*;
use benchup_core::{ConstructionGuide, tr};
use std::f64::consts::TAU;

/// The box for the kept radius, in points.
pub(super) const RADIUS_WIDTH: f32 = 76.;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct CompassSettings {
    /// Part of a circle: the second click is also where it begins, the third where it ends.
    pub(super) arc: bool,
    /// The compass stays set at the last radius.
    pub(super) keep: bool,
}

impl BenchUpApp {
    fn drawing_compass(&self) -> bool {
        self.tool == Tool::Compass && self.measurement.as_ref().is_some_and(|m| !m.complete)
    }

    /// An arc's beginning is placed: what is typed is its angle.
    pub(super) fn compass_angle(&self) -> bool {
        self.tool == Tool::Compass && self.compass_settings.arc && self.measurement.as_ref().is_some_and(|m| m.points.len() > 1)
    }

    fn kept_radius(&self) -> Option<f64> {
        self.compass_radius.filter(|_| self.compass_settings.keep)
    }

    /// Square to the face that is clicked at that point; None when nothing but the ground is.
    pub(super) fn clicked_plane(&self, pos: Pos2, point: DVec3) -> Option<DVec3> {
        let ray = self.doc.camera.ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
        self.picking_cache.nearest(&self.face_cache, &self.entity_cache, ray, false)
            .and_then(|(id, _, _)| benchup_core::faces::plane(&self.doc.model, &self.doc.model.faces[&id].vertices))
            .filter(|plane| (point - plane.origin).dot(plane.normal).abs() < 1e-6)
            .map(|plane| plane.normal)
    }

    /// Square to the circle; an arrow key can change it until the radius is set.
    fn compass_normal(&self) -> DVec3 {
        let Some(m) = &self.measurement else { return DVec3::Z };
        self.shape_lock().filter(|_| m.points.len() < 2).map_or(m.normal, Axis::vector)
    }

    /// The angle swept so far, or the typed one, on the side the pointer went.
    fn compass_sweep(&self) -> Result<f64, &'static str> {
        let swept = self.measurement.as_ref().map_or(0., |m| m.sweep);
        if self.length_input.trim().is_empty() { return Ok(swept); }
        let typed = precision::angle(&self.length_input, self.doc.display.units.angle)?.to_radians();
        Ok(if swept < 0. { -typed } else { typed })
    }

    /// The circle or arc for the clicked points and the turn.
    pub(super) fn compass_guide(&self, points: &[DVec3]) -> Result<ConstructionGuide, &'static str> {
        let normal = self.compass_normal();
        match *points {
            [centre, begin, _] if self.compass_settings.arc => ConstructionGuide::arc_around(centre, begin, normal, self.compass_sweep()?),
            [centre, begin] if !self.compass_settings.arc => ConstructionGuide::circle_around(centre, begin, normal),
            _ => Err(tr!("measurement_tools.choose_a_starting_point_first")),
        }
    }

    /// The circle that a click at the pointer would strike with the kept radius.
    pub(super) fn compass_at(&self, pos: Pos2) -> Option<ConstructionGuide> {
        let radius = self.kept_radius()?;
        if self.tool != Tool::Compass || self.compass_settings.arc || self.drawing_compass() || !self.length_input.is_empty() { return None; }
        let centre = self.snap?.point;
        let normal = self.shape_lock().map(Axis::vector).or_else(|| self.clicked_plane(pos, centre)).unwrap_or(DVec3::Z);
        ConstructionGuide::circle_around(centre, centre + normal.any_orthonormal_vector() * radius, normal).ok()
    }

    /// Open the compass or swing it; false while there is no centre yet.
    pub(super) fn update_compass(&mut self, pos: Pos2) -> bool {
        if !self.drawing_compass() { return false; }
        let normal = self.compass_normal();
        let points = self.measurement.as_ref().unwrap().points.clone();
        let centre = points[0];
        let mut snap = self.snap_in_plane(pos, centre, normal, Some(centre));
        let way = snap.and_then(|s| (s.point - centre).try_normalize());
        if let (Some(snap), Some(way)) = (&mut snap, way) {
            if let Some(begin) = points.get(1) {
                let arm = *begin - centre;
                let angle = way.dot(normal.cross(arm)).atan2(way.dot(arm));
                let m = self.measurement.as_mut().unwrap();
                // The shortest way from where the pointer was; past a full turn it starts over.
                let mut sweep = angle + ((m.sweep - angle) / TAU).round() * TAU;
                if sweep.abs() > TAU + 1e-9 { sweep -= TAU * sweep.signum(); }
                m.sweep = sweep;
                snap.point = centre + glam::DQuat::from_axis_angle(normal, angle) * arm;
            } else if let Some(radius) = self.kept_radius() {
                snap.point = centre + way * radius;
            }
        }
        self.drawing_reference = None;
        self.drawing_guide = None;
        self.drawing_axis_guides.clear();
        self.drawing_projection = None;
        self.snap = snap;
        true
    }

    pub(super) fn compass_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        if !self.length_input.trim().is_empty() && self.measurement_precision_available() {
            return self.commit_measurement_value(ctx);
        }
        self.length_input.clear();
        let drawing = self.drawing_compass();
        if !drawing {
            self.measurement = None;
            self.snap = None;
        }
        self.update_measurement(pos);
        let Some(snap) = self.snap else {
            return self.say(ctx, tr!("measurement_tools.move_over_the_model_or_drawing_plane_to"));
        };
        if drawing { return self.place_compass(snap.point, ctx); }
        let normal = self.clicked_plane(pos, snap.point).unwrap_or(DVec3::Z);
        self.measurement = Some(measurement_tools::Measurement { points: vec![snap.point], normal, ..Default::default() });
        if let Some(radius) = self.kept_radius().filter(|_| !self.compass_settings.arc) {
            self.place_compass(snap.point + self.compass_normal().any_orthonormal_vector() * radius, ctx);
        }
    }

    /// The point for a typed radius or angle.
    pub(super) fn precise_compass_point(&self) -> Result<DVec3, &'static str> {
        let m = self.measurement.as_ref().ok_or(tr!("measurement_tools.choose_a_starting_point_first"))?;
        let centre = m.points[0];
        if self.compass_angle() {
            return Ok(ConstructionGuide::arc_around(centre, m.points[1], m.normal, self.compass_sweep()?)?.circle_ends()[1]);
        }
        let radius = precision::positive_length(&self.length_input, self.doc.display.units.length)?;
        let normal = self.compass_normal();
        let way = m.points.get(1).copied().or(self.snap.map(|s| s.point)).and_then(|p| {
            let way = p - centre;
            (way - normal * way.dot(normal)).try_normalize()
        });
        Ok(centre + way.unwrap_or_else(|| normal.any_orthonormal_vector()) * radius)
    }

    /// Take the next point, or the typed value of the circle or arc just struck; the last one makes the guide.
    /// When it cannot be, say why and keep what there was.
    pub(super) fn place_compass(&mut self, at: DVec3, ctx: &egui::Context) {
        let Some(mut m) = self.measurement.clone() else { return };
        m.normal = self.compass_normal();
        let angle = self.compass_angle();
        m.points.truncate(if angle { 2 } else { 1 });
        m.points.push(at);
        let made = if angle {
            self.compass_sweep().and_then(|sweep| { m.sweep = sweep; self.compass_guide(&m.points) })
        } else {
            ConstructionGuide::circle_around(m.points[0], at, m.normal)
        };
        let guide = match made {
            Ok(guide) => guide,
            Err(message) => return self.say(ctx, message),
        };
        self.length_input.clear();
        self.compass_radius = guide.radius();
        m.complete = angle || !self.compass_settings.arc;
        self.measurement = Some(m);
        if self.measurement.as_ref().is_some_and(|m| !m.complete) { return; }
        self.finish_measurement(ctx);
        self.reset_axis_locks_after_action();
        if let Some(id) = self.measurement.as_ref().and_then(|m| m.guide_id) {
            self.selected = BTreeSet::from([id]);
        }
    }

    pub(super) fn compass_status(&self) -> &'static str {
        match &self.measurement {
            Some(m) if m.complete && self.compass_settings.arc => tr!("compass.arc_added"),
            Some(m) if m.complete => tr!("compass.circle_added"),
            Some(m) if m.points.len() > 1 => tr!("compass.swing_and_click_or_type_the_angle"),
            Some(_) if self.compass_settings.arc => tr!("compass.click_where_the_arc_begins"),
            Some(_) => tr!("compass.click_or_type_the_radius"),
            None => self.tool.instructions(),
        }
    }

    /// Circle or arc, and the radius that is kept, in the strip over the model.
    pub(super) fn compass_choice(&mut self, ui: &mut egui::Ui) {
        let before = self.compass_settings;
        viewports::quick_views::view_strip(ui, |ui| {
            for (arc, label) in [(false, tr!("tools.circle")), (true, tr!("tools.arc"))] {
                if viewports::quick_views::view_button(ui, label, self.compass_settings.arc == arc, None)
                    .on_hover_text(tr!("compass.shape_hint")).clicked()
                {
                    self.compass_settings.arc = arc;
                }
            }
        });
        viewports::quick_views::view_strip(ui, |ui| {
            if viewports::quick_views::view_button(ui, tr!("compass.keep_radius"), self.compass_settings.keep, None)
                .on_hover_text(tr!("compass.keep_hint")).clicked()
            {
                self.compass_settings.keep ^= true;
            }
        });
        if self.compass_settings.keep {
            let units = self.doc.display.units;
            let shown = self.compass_radius.map(|r| units.format_length(r)).unwrap_or_default();
            let typed = selection_toolbar::dimension_field(ui, egui::Id::unique("compass-kept-radius"), &shown, true, |ui, edit| {
                ui.add(edit.desired_width(RADIUS_WIDTH)).accessible_name(tr!("app.radius")).on_hover_text(tr!("compass.keep_hint"))
            });
            if let Some(text) = typed {
                match precision::positive_length(&text, units.length) {
                    Ok(radius) => self.compass_radius = Some(radius),
                    Err(message) => self.say(ui.ctx(), message),
                }
            }
        }
        if self.compass_settings != before {
            // What is half drawn would mean something else; what was placed stays as it is.
            self.measurement = None;
            self.length_input.clear();
        }
    }
}
