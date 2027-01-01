//! The square and the bevel: a guide at a distance along an edge, across it or at a slope.
use super::*;
use benchup_core::{ConstructionGuide, tr};

/// How far from the edge the pointer must be, in points, before it chooses another face.
const CLEAR: f64 = 6.;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SquareSettings {
    /// At an angle to the edge instead of straight across it; never remembered.
    pub(super) bevel: bool,
    /// The bevel's angle as it was typed, such as 60 or 3:4; remembered.
    pub(super) angle: String,
}

impl Default for SquareSettings {
    fn default() -> Self {
        Self { bevel: false, angle: "45".into() }
    }
}

impl SquareSettings {
    /// A new session starts square, with the bevel's angle when it still makes sense.
    pub(super) fn remembered(angle: &str) -> Self {
        let kept = Self { bevel: true, angle: angle.into() };
        if kept.degrees().is_ok() { Self { bevel: false, ..kept } } else { Self::default() }
    }

    fn degrees(&self) -> Result<f64, &'static str> {
        if !self.bevel { return Ok(90.); }
        let degrees = precision::angle(&self.angle, benchup_core::AngleUnit::Degrees)?;
        if degrees > 0. && degrees < 180. { Ok(degrees) } else { Err(tr!("core.square.angle_between_0_and_180")) }
    }
}

/// A line that the square can be held against.
struct Edge {
    along: DVec3,
    /// The corners at its ends; none for a guide.
    ends: Option<(u64, u64)>,
}

impl BenchUpApp {
    fn drawing_square(&self) -> bool {
        self.tool == Tool::Square && self.measurement.as_ref().is_some_and(|m| !m.complete)
    }

    /// Every visible edge and straight guide through the point, ends included.
    fn square_edges(&self, point: DVec3) -> Vec<Edge> {
        let model = &self.doc.model;
        let nearby = self.picking_cache.reference_edges(
            &self.face_cache, &self.entity_cache, &self.doc.camera, dv(self.viewport.size()), point,
        );
        let edges: Vec<_> = match nearby {
            Some(ids) => ids.into_iter().filter_map(|id| model.edges.get(&id)).collect(),
            None => model.edges.values().collect(),
        };
        let edges = edges.into_iter().filter(|e| !model.is_hidden(e.id)).filter_map(|e| {
            let (a, b) = model.points(e);
            let along = (b - a).try_normalize()?;
            let t = (point - a).dot(along);
            (t > -1e-6 && t < a.distance(b) + 1e-6 && (point - a).cross(along).length() < 1e-6)
                .then_some(Edge { along, ends: Some((e.a, e.b)) })
        });
        let guides = model.guides.iter()
            .filter(|(id, _)| self.doc.display.guides && self.snap_to_guide && !model.is_hidden(**id))
            .filter_map(|(_, guide)| {
                let along = guide.direction?;
                ((point - guide.origin).cross(along).length() < 1e-6).then_some(Edge { along, ends: None })
            });
        edges.chain(guides).collect()
    }

    /// Of the edges at the start, the one that the pointer moves along on the screen.
    fn square_edge(&self, cursor: DVec2, start: DVec3) -> Option<Edge> {
        let mut edges = self.square_edges(start);
        if let Some(axis) = self.shape_lock() {
            // Edges that leave the chosen plane only count when there is no other.
            let inside = |e: &Edge| e.along.dot(axis.vector()).abs() < 1e-6;
            if edges.iter().any(inside) { edges.retain(inside); }
        }
        let size = dv(self.viewport.size());
        let project = |p| self.doc.camera.project(p, size);
        let at = project(start)?;
        let way = cursor - at;
        let held = self.measurement.as_ref().and_then(|m| m.reference_direction);
        let near = way.length() < 3.;
        let fit = |edge: &Edge| {
            if near && let Some(held) = held { return held.dot(edge.along).abs(); }
            let step = self.doc.camera.distance * 1e-3;
            let along = project(start + edge.along * step).map_or(DVec2::ZERO, |p| p - at);
            along.normalize_or_zero().dot(way.normalize_or_zero()).abs()
        };
        edges.into_iter().max_by(|a, b| fit(a).total_cmp(&fit(b)))
    }

    /// Across the edge in the face the line goes into: the chosen plane, the face under the
    /// pointer, the face held so far, the edge's face that looks at the viewer most, or level.
    fn square_side(&self, cursor: DVec2, start: DVec3, edge: &Edge) -> DVec3 {
        let m = self.measurement.as_ref();
        let along = edge.along;
        let across = |toward: DVec3| (toward - along * toward.dot(along)).try_normalize();
        if let Some(axis) = self.shape_lock() {
            let normal = axis.vector();
            return if along.dot(normal).abs() < 1e-6 { normal.cross(along).normalize() } else { DVec3::ZERO };
        }
        let size = dv(self.viewport.size());
        let ray = self.doc.camera.ray(cursor, size);
        let clear = ray.axis(start, along).and_then(|p| self.doc.camera.project(p, size))
            .is_none_or(|p| p.distance(cursor) > CLEAR);
        if clear
            && let Some((id, _, hit)) = self.picking_cache.nearest(&self.face_cache, &self.entity_cache, ray, false)
            && let Some(plane) = benchup_core::faces::plane(&self.doc.model, &self.doc.model.faces[&id].vertices)
            && plane.normal.dot(along).abs() < 1e-6
            && (hit - start).dot(plane.normal).abs() < 1e-5
            && let Some(side) = across(hit - start)
        {
            return side;
        }
        if let Some(m) = m.filter(|m| m.side != DVec3::ZERO && m.reference_direction.is_some_and(|d| d.cross(along).length() < 1e-6)) {
            return m.side;
        }
        let view = (self.doc.camera.eye() - start).normalize_or_zero();
        let faces = edge.ends.map_or(&[][..], |(a, b)| self.face_cache.adjacent_faces(a, b));
        faces.iter().filter(|id| !self.doc.model.is_hidden(**id))
            .filter_map(|id| {
                let plane = benchup_core::faces::plane(&self.doc.model, &self.doc.model.faces.get(id)?.vertices)?;
                let side = across(self.face_cache.snap_center(&self.doc.model, *id)? - start)?;
                Some((plane.normal.dot(view).abs(), side))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, side)| side)
            .or_else(|| DVec3::Z.cross(along).try_normalize().filter(|_| along.z.abs() < 1. - 1e-9))
            .unwrap_or_else(|| DVec3::Z.cross((-view).with_z(0.)).try_normalize().unwrap_or(DVec3::X))
    }

    /// Move the square along its edge; false while there is no start yet.
    pub(super) fn update_square(&mut self, pos: Pos2) -> bool {
        if !self.drawing_square() { return false; }
        let start = self.measurement.as_ref().unwrap().points[0];
        let cursor = dv(pos - self.viewport.min);
        let Some(edge) = self.square_edge(cursor, start) else { return true };
        let side = self.square_side(cursor, start, &edge);
        // What the pointer catches puts the line level with it; else the nearest place on the edge.
        let caught = self.infer_snap(pos, None, None, false).filter(|s| matches!(s.kind,
            Inference::Endpoint | Inference::Midpoint | Inference::FaceCenter | Inference::Origin
            | Inference::OnEdge | Inference::OnGuide | Inference::GuidePoint | Inference::Crossing));
        let free = || self.doc.camera.ray(cursor, dv(self.viewport.size())).axis(start, edge.along);
        let step = self.snap_to_grid.then(|| grid::configured_spacing(&self.doc.camera, &self.doc.display));
        let held = self.measurement.as_ref().unwrap().reference_direction;
        let t = match caught.map(|s| s.point).or_else(free) {
            Some(point) => (point - start).dot(edge.along),
            // Seen from its end the edge is a point.
            None => 0.,
        };
        let t = match step {
            Some(step) if caught.is_none_or(|s| matches!(s.kind, Inference::OnEdge | Inference::OnGuide)) => (t / step).round() * step,
            _ => t,
        };
        let along = if t.abs() > 1e-9 { edge.along * t.signum() }
            else { held.filter(|d| d.cross(edge.along).length() < 1e-6).unwrap_or(edge.along) };
        let m = self.measurement.as_mut().unwrap();
        m.reference_direction = Some(along);
        m.side = side;
        self.drawing_reference = None;
        self.drawing_guide = None;
        self.drawing_axis_guides.clear();
        self.drawing_projection = None;
        self.snap = Some(Snap { point: start + along * t.abs(), kind: caught.map_or(Inference::OnEdge, |s| s.kind) });
        true
    }

    /// The line for the clicked start and the place of the square.
    pub(super) fn square_line(&self, points: &[DVec3]) -> Result<ConstructionGuide, &'static str> {
        let (m, [start, at]) = self.measurement.as_ref().zip(points.first_chunk::<2>())
            .ok_or(tr!("measurement_tools.choose_a_starting_point_first"))?;
        let along = m.reference_direction.ok_or(tr!("square.click_an_edge_first"))?;
        if m.side == DVec3::ZERO {
            return Err(tr!("square.the_edge_leaves_that_plane"));
        }
        let distance = (*at - *start).dot(along).max(0.);
        ConstructionGuide::square_to(*start, along, m.side, distance, self.square_settings.degrees()?, self.square_back)
    }

    pub(super) fn square_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        if !self.length_input.trim().is_empty() && self.measurement_precision_available() {
            return self.commit_measurement_value(ctx);
        }
        self.length_input.clear();
        let drawing = self.drawing_square();
        if !drawing {
            self.measurement = None;
            self.snap = None;
        }
        self.update_measurement(pos);
        let Some(snap) = self.snap else {
            return self.say(ctx, tr!("square.click_an_edge_first"));
        };
        if drawing {
            self.place_square(snap.point, ctx);
        } else if self.square_edges(snap.point).is_empty() {
            self.say(ctx, tr!("square.click_an_edge_first"));
        } else {
            self.square_back = false;
            self.measurement = Some(measurement_tools::Measurement { points: vec![snap.point], ..Default::default() });
            self.update_square(pos);
        }
    }

    /// Put the line there; when it cannot be, say why and keep the start.
    pub(super) fn place_square(&mut self, at: DVec3, ctx: &egui::Context) {
        let Some(start) = self.measurement.as_ref().map(|m| m.points[0]) else { return };
        if let Err(message) = self.square_line(&[start, at]) {
            return self.say(ctx, message);
        }
        let m = self.measurement.as_mut().unwrap();
        m.points = vec![start, at];
        m.complete = true;
        self.finish_measurement(ctx);
        self.reset_axis_locks_after_action();
        self.length_input.clear();
    }

    /// Tab leans the bevel being drawn the other way.
    pub(super) fn lean_bevel(&mut self) -> bool {
        let leans = self.drawing_square() && self.square_settings.bevel;
        self.square_back ^= leans;
        leans
    }

    pub(super) fn square_status(&self) -> &'static str {
        match &self.measurement {
            None => self.tool.instructions(),
            Some(m) if m.complete => tr!("square.added_type_a_distance_to_adjust"),
            Some(_) if self.square_settings.bevel => tr!("square.click_or_type_the_distance_tab"),
            Some(_) => tr!("square.click_or_type_the_distance"),
        }
    }

    /// Square or bevel and its angle, in the strip over the model.
    pub(super) fn square_shape_choice(&mut self, ui: &mut egui::Ui) {
        let before = self.square_settings.clone();
        viewports::quick_views::view_strip(ui, |ui| {
            for (bevel, label) in [(false, tr!("square.square")), (true, tr!("square.bevel"))] {
                if viewports::quick_views::view_button(ui, label, self.square_settings.bevel == bevel, None)
                    .on_hover_text(tr!("square.shape_hint")).clicked()
                {
                    self.square_settings.bevel = bevel;
                }
            }
        });
        if self.square_settings.bevel {
            let bad = self.square_settings.degrees().is_err();
            let colors = Palette::for_ui(ui);
            let edit = egui::TextEdit::singleline(&mut self.square_settings.angle)
                .id(egui::Id::unique("square-bevel-angle"))
                .char_limit(precision::MAX_INPUT_LEN)
                .desired_width(ANGLE_WIDTH)
                .align(egui::Align2::LEFT_CENTER)
                .text_color(if bad { colors.accent } else { colors.ink });
            ui.add(edit).on_hover_text(tr!("square.angle_hint"));
        }
        if self.square_settings != before && self.measurement.as_ref().is_some_and(|m| m.complete) {
            // The line that was placed stays as it is.
            self.measurement = None;
            self.length_input.clear();
        }
    }

    /// The corner of the square at the foot of the line, or the bevel's angle.
    pub(super) fn paint_square_foot(&self, p: &egui::Painter, rect: Rect, color: Color32) {
        let points = self.measurement_points();
        let Ok(guide) = self.square_line(&points) else { return };
        let (Some(m), Some(direction)) = (&self.measurement, guide.direction) else { return };
        let size = dv(rect.size());
        let screen = |at| self.doc.camera.project(at, size).map(|q| rect.min + pv(q));
        let Some(foot) = screen(guide.origin) else { return };
        if self.square_settings.bevel {
            let Ok(degrees) = self.square_settings.degrees() else { return };
            return measurement_tools::measurement_label(p, foot + egui::vec2(-30., 18.), self.doc.display.units.format_angle(degrees), color);
        }
        // About ten points long, whatever the zoom.
        let back = -m.reference_direction.unwrap_or_default();
        let step = self.doc.camera.distance * 1e-3;
        let reach = [back, direction].into_iter().filter_map(|d| Some(screen(guide.origin + d * step)?.distance(foot))).fold(0_f32, f32::max);
        if reach < 1e-3 { return; }
        let arm = step * f64::from(10. / reach);
        let corner: Option<Vec<_>> = [back * arm, (back + direction) * arm, direction * arm].into_iter().map(|d| screen(guide.origin + d)).collect();
        if let Some(corner) = corner {
            p.add(egui::Shape::line(corner, Stroke::new(1.5, color)));
        }
    }
}

/// The box for the bevel's angle, in points.
pub(super) const ANGLE_WIDTH: f32 = 56.;
