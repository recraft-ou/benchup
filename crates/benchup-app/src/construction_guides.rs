use benchup_core::tr;
use super::*;
use benchup_core::ConstructionGuide;

const GUIDE_COLOR: Color32 = Color32::from_rgb(0, 174, 214);
/// Matches the eraser's pending highlight for faces and edges.
const ERASING_COLOR: Color32 = Color32::from_rgb(220, 91, 76);

impl BenchUpApp {
    pub(super) fn guide_modifier(
        &mut self,
        ctx: &egui::Context,
        modifiers: egui::Modifiers,
        shortcuts: bool,
    ) {
        let down = modifiers.ctrl || modifiers.command || modifiers.mac_cmd;
        let pressed = down && !self.guide_modifier_down;
        let released = !down && self.guide_modifier_down;
        self.guide_modifier_down = down;
        let eligible =
            ctx.input(|i| i.focused) && matches!(self.tool, Tool::TapeMeasure | Tool::Protractor);
        if pressed {
            self.guide_toggle_pending = eligible;
        }
        if shortcuts || !eligible {
            self.guide_toggle_pending = false;
        }
        // Commit a standalone modifier tap on release, so Ctrl/Cmd shortcuts
        // (including ones whose key arrives in a later frame) never change mode.
        let toggle = released && self.guide_toggle_pending;
        if released {
            self.guide_toggle_pending = false;
        }
        if toggle {
            self.create_guides = !self.create_guides;
            self.length_input.clear();
            if self.measurement.as_ref().is_some_and(|m| m.complete) {
                self.measurement = None;
            }
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                self.update_measurement(pos);
            }
            ctx.request_repaint();
        }
    }

    pub(super) fn construction_snap(
        &self,
        pos: Pos2,
        start: Option<DVec3>,
        constraint: Option<AxisConstraint>,
    ) -> Option<Snap> {
        if !self.doc.display.guides || !self.snap_to_guide {
            return None;
        }
        let size = dv(self.viewport.size());
        let cursor = dv(pos - self.viewport.min);
        let ray = self.doc.camera.ray(cursor, size);
        let visible = |point| !self.snap_only_visible || self.picking_cache.marker_visible(
            &self.face_cache, &self.entity_cache, &self.doc.camera, size, point, &BTreeSet::new(),
        );
        let mut nearby = vec![];
        let (mut chain, mut crossing) = (None, None);
        for (_, guide) in self.doc.model.guides.iter().filter(|(id, _)| {
            !self.doc.model.is_hidden(**id)
                && self
                    .modeling
                    .as_ref()
                    .is_none_or(|edit| !edit.snap_excluded.contains(id))
                && self.lath_drag.as_ref().is_none_or(|drag| drag.id != **id)
        }) {
            if guide.is_curve() {
                // A plane or an axis crosses the curve at points of its own.
                let on_lock = |p: DVec3| start.zip(constraint).is_none_or(|(start, c)| c.contains(p - start));
                let hit = guide.chain_at(&self.doc.camera, size, cursor, 8., |p| on_lock(p) && visible(p));
                let plane = matches!(start.zip(constraint), Some((_, AxisConstraint::Plane(_))));
                if let Some((point, exact)) = hit.filter(|(_, exact)| *exact || !plane) {
                    chain.get_or_insert(Snap { point, kind: if exact { Inference::GuidePoint } else { Inference::OnGuide } });
                } else if let Some((start, AxisConstraint::Plane(normal))) = start.zip(constraint) {
                    let side = |p: DVec3| (p - start).dot(normal.vector());
                    crossing = crossing.or_else(|| guide.points().windows(2).find_map(|p| {
                        let (a, b) = (side(p[0]), side(p[1]));
                        if a * b > 0. || a == b { return None; }
                        let point = p[0] + (p[1] - p[0]) * (a / (a - b));
                        let near = self.doc.camera.project(point, size)?.distance(cursor) < 8.;
                        (near && visible(point)).then_some(Snap { point, kind: Inference::OnGuide })
                    }));
                }
                continue;
            }
            if let Some((point, _)) = guide.chain_at(&self.doc.camera, size, cursor, 8., |p| {
                start.zip(constraint).is_none_or(|(start, c)| c.contains(p - start)) && visible(p)
            }) {
                chain.get_or_insert(Snap { point, kind: Inference::GuidePoint });
            }
            let point = match guide.direction {
                None => guide.origin,
                Some(direction) => match start.zip(constraint) {
                    Some((start, AxisConstraint::Axis(axis))) => {
                        let Some(point) = (benchup_core::Ray {
                            origin: start,
                            direction: axis.vector(),
                        })
                        .axis(guide.origin, direction) else {
                            continue;
                        };
                        if !AxisConstraint::Axis(axis).contains(point - start) {
                            continue;
                        }
                        point
                    }
                    Some((start, AxisConstraint::Plane(normal)))
                        if direction.dot(normal.vector()).abs() > 1e-9 =>
                    {
                        guide.origin
                            + direction
                                * ((start - guide.origin).dot(normal.vector())
                                    / direction.dot(normal.vector()))
                    }
                    _ => {
                        let Some(point) = ray.axis(guide.origin, direction) else {
                            continue;
                        };
                        point
                    }
                },
            };
            if start
                .zip(constraint)
                .is_some_and(|(start, constraint)| !constraint.contains(point - start))
            {
                continue;
            }
            let Some(screen) = self.doc.camera.project(point, size) else {
                continue;
            };
            let distance = screen.distance(cursor);
            if distance < 8. && visible(point) {
                nearby.push((guide, point, distance));
            }
        }
        // Intersections are exact targets even when the cursor is a few pixels away.
        for (i, (a, _, _)) in nearby.iter().enumerate() {
            let Some(ad) = a.direction else {
                continue;
            };
            for (b, _, _) in &nearby[i + 1..] {
                let Some(bd) = b.direction else {
                    continue;
                };
                let Some(point) = (benchup_core::Ray {
                    origin: a.origin,
                    direction: ad,
                })
                .axis(b.origin, bd) else {
                    continue;
                };
                if visible(point)
                    && (point - a.origin).cross(ad).length() < 1e-6
                    && start
                        .zip(constraint)
                        .is_none_or(|(start, c)| c.contains(point - start))
                    && self
                        .doc
                        .camera
                        .project(point, size)
                        .is_some_and(|p| p.distance(cursor) < 11.)
                {
                    return Some(Snap {
                        point,
                        kind: Inference::GuidePoint,
                    });
                }
            }
        }
        if let Some(snap) = chain.filter(|s| s.kind == Inference::GuidePoint) {
            return Some(snap);
        }
        nearby
            .into_iter()
            .min_by(|a, b| {
                a.0.direction
                    .is_some()
                    .cmp(&b.0.direction.is_some())
                    .then(a.2.total_cmp(&b.2))
            })
            .map(|(guide, point, _)| Snap {
                point,
                kind: if guide.direction.is_some() {
                    Inference::OnGuide
                } else {
                    Inference::GuidePoint
                },
            })
            .or(chain)
            .or(crossing)
    }

    pub(super) fn tape_reference_direction(&self, snap: Snap) -> Option<DVec3> {
        if snap.kind == Inference::OnGuide {
            return self
                .doc
                .model
                .guides
                .iter()
                .filter(|(id, _)| !self.doc.model.is_hidden(**id))
                .find_map(|(_, g)| {
                    let direction = g.direction?;
                    ((snap.point - g.origin).cross(direction).length() < 1e-6).then_some(direction)
                });
        }
        if !matches!(
            snap.kind,
            Inference::OnEdge | Inference::Midpoint | Inference::Origin
        ) {
            return None;
        }
        let nearby = self.picking_cache.reference_edges(
            &self.face_cache,
            &self.entity_cache,
            &self.doc.camera,
            dv(self.viewport.size()),
            snap.point,
        );
        let edges: Vec<_> = if let Some(ids) = nearby {
            ids.into_iter()
                .filter_map(|id| self.doc.model.edges.get(&id))
                .collect()
        } else {
            self.doc.model.edges.values().collect()
        };
        edges
            .into_iter()
            .filter(|e| !self.doc.model.is_hidden(e.id))
            .find_map(|e| {
                let (a, b) = self.doc.model.points(e);
                let direction = (b - a).normalize();
                let t = (snap.point - a).dot(direction);
                (t > 1e-7
                    && t < a.distance(b) - 1e-7
                    && (snap.point - a).cross(direction).length() < 1e-6)
                    .then_some(direction)
            })
    }

    /// The line whose marks the checkbox shows: the one selected, or the one just measured.
    fn guide_with_marks(&self) -> Option<u64> {
        let drawn = self.measurement.as_ref().filter(|_| self.tool == Tool::TapeMeasure).and_then(|m| m.guide_id);
        let mut selected = self.selected.iter().copied();
        let only = selected.next().filter(|_| selected.next().is_none());
        [drawn, only].into_iter().flatten()
            .find(|id| self.doc.model.guides.get(id).is_some_and(|g| g.start.is_some()))
    }

    /// Show or hide marks on a measured line as one undo step, and on the next ones.
    pub(super) fn change_guide_marks(&mut self, show: bool, ctx: &egui::Context) {
        self.guide_marks = show;
        let Some(id) = self.guide_with_marks() else { return };
        let before = self.doc.model.clone();
        match self.doc.model.set_guide_marks(id, show) {
            Ok(()) => {
                // An edit ends the measurement; a length can still be typed for this line.
                let measurement = self.measurement.take();
                self.finish_edit(tr!("construction_guides.change_marks"), before, ctx);
                self.measurement = measurement;
            }
            Err(message) => self.say(ctx, message),
        }
    }

    pub(super) fn guide_marks_inspector(&mut self, ui: &mut egui::Ui) {
        let guide = self.guide_with_marks();
        if guide.is_none() && !(self.tool == Tool::TapeMeasure && self.create_guides) {
            return;
        }
        let mut show = guide.map_or(self.guide_marks, |id| self.doc.model.guides[&id].show_marks);
        let editable = guide.is_none_or(|id| !self.doc.model.is_locked(id) && self.shared_edit_allowed(ui.ctx()));
        if ui.add_enabled(editable, egui::Checkbox::new(&mut show, tr!("chain.marks"))).changed() {
            self.change_guide_marks(show, ui.ctx());
        }
        ui.add_space(12.);
    }

    pub(super) fn delete_construction_guides(&mut self, ctx: &egui::Context) {
        let before = self.doc.model.clone();
        self.doc.model.clear_guides();
        self.finish_edit(tr!("construction_guides.delete_guides"), before, ctx);
    }

    pub(super) fn paint_construction_guides(&self, p: &egui::Painter, rect: Rect) {
        if !self.doc.display.guides {
            return;
        }
        let model = self
            .history_preview
            .as_ref()
            .or_else(|| {
                self.modeling
                    .as_ref()
                    .and_then(|edit| edit.preview.as_ref())
            })
            .unwrap_or(&self.doc.model);
        let colors = Palette::for_painter(p);
        let erasing = match &self.gesture {
            Some(Gesture { kind: GestureKind::Erase { ids }, .. }) => Some(ids),
            _ => None,
        };
        for (id, guide) in model.guides.iter().filter(|(id, _)| !model.is_hidden(**id)) {
            let root = model.entity_in_context(*id);
            let hovered = self.hover.is_some() && self.hover == root;
            let (color, width) = if erasing.is_some_and(|ids| root.is_some_and(|id| ids.contains(&id))) {
                (ERASING_COLOR, 2.)
            } else if self.entity_cache.selected(model, *id, &self.selected) {
                (colors.accent, 2.5)
            } else if hovered {
                (colors.green, 2.)
            } else {
                (GUIDE_COLOR, 1.5)
            };
            let guide = self.lath_drag.as_ref().filter(|drag| drag.id == *id).map_or(guide, |drag| &drag.guide);
            self.paint_construction_guide(p, rect, guide, color, width);
        }
        if let Some(preview) = &self.paste_preview {
            let offset = preview.point - preview.clipboard.anchor;
            for (id, guide) in &preview.clipboard.model.guides {
                if preview.clipboard.model.is_hidden(*id) {
                    continue;
                }
                let mut guide = guide.clone();
                guide.shift(offset);
                self.paint_construction_guide(p, rect, &guide, GUIDE_COLOR, 1.5);
            }
        }
        if self.history_preview.is_none()
            && (matches!(self.tool, Tool::Chain | Tool::Lath | Tool::Square | Tool::Compass)
                || self.create_guides && matches!(self.tool, Tool::TapeMeasure | Tool::Protractor))
            && self
                .measurement
                .as_ref()
                .is_some_and(|m| !m.complete || !self.length_input.is_empty())
            && let Some(guide) = self.measurement_guide()
        {
            self.paint_construction_guide(p, rect, &guide, GUIDE_COLOR, 1.5);
        }
        if self.history_preview.is_none()
            && let Some(guide) = p.ctx().pointer_hover_pos().filter(|pos| rect.contains(*pos)).and_then(|pos| self.compass_at(pos))
        {
            self.paint_construction_guide(p, rect, &guide, GUIDE_COLOR, 1.5);
        }
        self.paint_chain_placing(p, rect, GUIDE_COLOR);
        self.paint_lath_pins(p, rect, colors.accent);
    }

    fn paint_construction_guide(
        &self,
        p: &egui::Painter,
        rect: Rect,
        guide: &ConstructionGuide,
        color: Color32,
        width: f32,
    ) {
        let camera = &self.doc.camera;
        let size = dv(rect.size());
        // On a line the crosses must show beside its dashes, and its ends count too.
        let (arm, ends) = if guide.is_curve() { (3., vec![]) } else {
            (5., guide.start.filter(|_| guide.show_marks).map_or(vec![], |start| vec![start, guide.origin]))
        };
        let centre = guide.circle.as_ref().map(|_| guide.origin);
        for mark in guide.marks().into_iter().chain(ends).chain(centre) {
            if let Some(at) = camera.project(mark, size) {
                let at = rect.min + pv(at);
                p.line_segment([at - egui::vec2(arm, 0.), at + egui::vec2(arm, 0.)], Stroke::new(1., color));
                p.line_segment([at - egui::vec2(0., arm), at + egui::vec2(0., arm)], Stroke::new(1., color));
            }
        }
        if guide.lath.as_ref().is_some_and(|lath| lath.show_bend) {
            for [a, b] in guide.bend_lines() {
                if let Some((a, b)) = camera.segment(a, b, size) {
                    p.line_segment([rect.min + pv(a), rect.min + pv(b)], Stroke::new(1., color.gamma_multiply(0.6)));
                }
            }
        }
        if guide.is_curve() {
            let dashed = |points: &[DVec3], width: f32| {
                let mut path: Vec<Pos2> = vec![];
                for (a, b) in benchup_core::guides::screen_curve(points, guide.drawn_step(), camera, size) {
                    let (a, b) = (rect.min + pv(a), rect.min + pv(b));
                    if path.last().is_none_or(|last| last.distance(a) > 0.01) {
                        p.extend(egui::Shape::dashed_line(&path, Stroke::new(width, color), 6., 4.));
                        path = vec![a];
                    }
                    path.push(b);
                }
                p.extend(egui::Shape::dashed_line(&path, Stroke::new(width, color), 6., 4.));
            };
            dashed(&guide.points(), width);
            for curve in guide.lighter().into_iter().flatten() {
                dashed(&curve, width * 0.5);
            }
        } else if guide.direction.is_some() {
            if let Some((a, b)) = guide.screen_segment(camera, size) {
                p.extend(egui::Shape::dashed_line(
                    &[rect.min + pv(a), rect.min + pv(b)],
                    Stroke::new(width, color),
                    6.,
                    4.,
                ));
            }
        } else if let Some(point) = camera.project(guide.origin, size) {
            let point = rect.min + pv(point);
            for delta in [egui::vec2(4., 4.), egui::vec2(4., -4.)] {
                p.line_segment([point - delta, point + delta], Stroke::new(width, color));
            }
        }
    }
}
