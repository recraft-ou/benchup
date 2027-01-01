//! A read-only Design workspace. The original camera is never saved over by inspection.
use super::*;

impl BenchUpApp {
    pub(in crate::app) fn design_exploded(&self) -> bool {
        self.main_section == MainSection::Design
            && !self.project.start_open
            && (self.doc.display.design_exploded || self.inspection_camera.is_some())
    }

    fn ensure_inspection_tool(&mut self) {
        if !matches!(self.tool, Tool::Select | Tool::Orbit) {
            self.set_tool(Tool::Select);
        }
    }

    pub(super) fn begin_inspection(&mut self, ctx: &egui::Context) {
        if self.user_operation_active() || self.section_drag.is_some() {
            self.say(ctx, tr!("design.finish_operation"));
            return;
        }
        if self.exploded_bounds().is_none() {
            self.say(ctx, tr!("design.need_parts"));
            return;
        }
        if self.inspection_camera.is_none() {
            self.inspection_separation = self.separation(ctx, "design/explosion-motion", false);
        }
        // Inspection renders the committed assembly in a different pose.
        self.relationships = None;
        self.constraint_badges = Default::default();
        self.doc.display.design_exploded = true;
        self.view_transition = None;
        self.pending_viewport_action = None;
        self.ensure_inspection_tool();
        ctx.request_repaint();
    }

    pub(in crate::app) fn end_inspection(&mut self, ctx: &egui::Context) {
        self.doc.display.design_exploded = false;
        self.view_transition = None;
        self.hover = None;
        ctx.request_repaint();
    }

    pub(in crate::app) fn separation(
        &self,
        ctx: &egui::Context,
        key: &'static str,
        target: bool,
    ) -> f64 {
        let id = egui::Id::unique(key).with(self.doc_epoch);
        let t = f64::from(ctx.animate_bool_with_time(id, target, 0.30));
        t * t * (3. - 2. * t)
    }

    pub(in crate::app) fn finish_inspection(&mut self, ctx: &egui::Context) {
        self.inspection_camera = None;
        self.exploded_pose = Default::default();
        self.scene_cache.explosion = None;
        self.inspection_separation = 1.;
        ctx.request_repaint();
    }

    pub(super) fn inspection_viewport(&mut self, ui: &mut egui::Ui, response: &egui::Response) {
        let ctx = &ui.ctx().clone();
        let rect = response.rect;
        let camera = match self.inspection_camera.clone() {
            Some((epoch, camera)) if epoch == self.doc_epoch => camera,
            _ => {
                // A restored preference can also open on a new, empty document.
                let Some(bounds) = self.exploded_bounds() else {
                    self.end_inspection(ctx);
                    self.finish_inspection(ctx);
                    return;
                };
                self.ensure_inspection_tool();
                self.view_transition = None;
                let mut camera = self.doc.camera.clone();
                camera.fit(Some(bounds), dv(rect.size()));
                camera
            }
        };
        let original = std::mem::replace(&mut self.doc.camera, camera);
        self.tool_rail(ui, rect);
        let views = self.quick_view_bar(ui, rect);
        self.viewport_options_bar(ui, rect, views);
        let target = self.doc.display.design_exploded;
        let amount = self.separation(ctx, "design/explosion-motion", target);
        self.inspection_separation = amount;
        self.inspection_camera = Some((self.doc_epoch, self.doc.camera.clone()));
        if amount < 1. || !target {
            // Keep picking paused until the camera and the geometry have both settled.
            self.hover = None;
            self.doc.camera = ViewTransition::interpolate(&original, &self.doc.camera, amount);
            if self.gpu_ready {
                self.paint_scene_with_background(ui, rect, true, false, None);
            }
        } else {
            self.inspect_parts(ui, response);
            self.inspection_camera = Some((self.doc_epoch, self.doc.camera.clone()));
        }
        self.paint_compass(ui, response);
        if self.general_settings.show_fps {
            crate::frame_rate::paint(ui, rect);
        }
        self.doc.camera = original;
        if !target && amount == 0. {
            self.finish_inspection(ctx);
        }
    }

    fn inspect_parts(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let ctx = ui.ctx();
        self.hover = None;
        let touch = self.touch_viewport_zoom(ctx, response);
        if !touch && self.viewport_gestures_allowed(ctx, response) {
            self.trackpad_viewport_navigation(ctx, response);
            let shift = ctx.input(|i| i.modifiers.shift);
            if response.dragged() {
                self.interrupt_view_transition(ctx);
                let delta = dv(response.drag_delta());
                if shift || response.dragged_by(egui::PointerButton::Middle) {
                    self.pan_viewport(delta);
                } else {
                    self.doc
                        .camera
                        .orbit(delta * self.general_settings.mouse_orbit_speed());
                }
                ctx.request_repaint();
            } else if response.hovered() {
                if self.viewport_wheel_scroll(ctx).abs() > 0.01 {
                    self.interrupt_view_transition(ctx);
                    self.zoom_viewport(ctx);
                }
                if response.clicked() {
                    self.interrupt_view_transition(ctx);
                }
                if self.tool == Tool::Orbit {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                } else if self.view_transition.is_none()
                    && let Some(pos) = response.hover_pos()
                {
                    self.hover = self.exploded_pick(pos);
                    if self.hover.is_some() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if response.clicked() {
                        self.inspect_selection(self.hover, shift, ctx);
                    }
                }
            }
        }
        let now = ctx.input(|i| i.time);
        let motion = self
            .view_transition
            .as_ref()
            .and_then(|t| t.sample(&self.doc.camera, now));
        let destination = motion.map(|camera| std::mem::replace(&mut self.doc.camera, camera));
        if destination.is_some() {
            ctx.request_repaint();
        } else {
            self.view_transition = None;
        }
        if self.gpu_ready {
            self.paint_scene_with_background(ui, response.rect, true, false, None);
        }
        if let Some(camera) = destination {
            self.doc.camera = camera;
        }
    }

    fn inspect_selection(&mut self, hit: Option<u64>, additive: bool, ctx: &egui::Context) {
        // Never enter a locked group when returning to the editing tools.
        let hit = hit.map(|mut id| {
            while let Some(parent) = self.doc.model.parent(id)
                && self.doc.model.is_locked(parent)
            {
                id = parent;
            }
            id
        });
        let parent = hit.and_then(|id| self.doc.model.parent(id));
        if !additive || (hit.is_some() && parent != self.doc.model.edit_context) {
            self.selected.clear();
        }
        if let Some(id) = hit {
            self.doc.model.edit_context = parent;
            if !self.selected.insert(id) {
                self.selected.remove(&id);
            }
        }
        self.outliner_anchor = None;
        ctx.request_repaint();
    }
}
