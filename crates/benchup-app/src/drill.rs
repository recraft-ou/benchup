use super::*;
use benchup_core::{
    drill::{DrillSettings, rim},
    faces, tr,
};

pub(super) fn drill_icon(painter: &egui::Painter, rect: Rect, ink: Color32) {
    let scale = rect.width().min(rect.height()) / 24.;
    let point = |x, y| rect.center() + egui::vec2(x - 12., y - 12.) * scale;
    let stroke = Stroke::new((1.7 * scale).max(1.), ink);
    let path = |points: &[(f32, f32)]| {
        painter.add(egui::Shape::line(
            points.iter().map(|&(x, y)| point(x, y)).collect(),
            stroke,
        ));
    };
    path(&[
        (3., 3.),
        (14., 3.),
        (14., 11.),
        (10., 11.),
        (9., 18.),
        (11., 18.),
        (12., 21.),
        (2., 21.),
        (3., 18.),
        (5., 18.),
        (6., 11.),
        (3., 11.),
        (2., 10.),
        (2., 4.),
        (3., 3.),
    ]);
    path(&[(14., 4.), (18., 5.), (18., 9.), (14., 10.)]);
    path(&[(18., 7.), (23., 7.)]);
    path(&[(5., 6.), (9., 6.)]);
    path(&[(5., 18.), (9., 18.)]);
}

impl BenchUpApp {
    pub(super) fn drilling(&self) -> bool {
        self.main_section == MainSection::Shaping && self.tool == Tool::Router && self.router.drill
    }

    pub(super) fn arm_drill(&mut self) {
        self.set_tool(Tool::Router);
        self.router_editor = Default::default();
        self.router.brush = false;
        self.router.drill = true;
        self.router.shaping_orbit = false;
    }

    pub(super) fn drill_target(&mut self, pos: Pos2) -> Option<(u64, Snap)> {
        self.prepare_picking();
        let ray = self
            .doc
            .camera
            .ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
        let (id, _, point) =
            self.picking_cache
                .nearest(&self.face_cache, &self.entity_cache, ray, false)?;
        let model = &self.doc.model;
        if !model.faces.contains_key(&id)
            || model.is_locked(id)
            || model.is_hidden(id)
            || model.entity_in_context(id).is_none()
            || model.reference_images.contains_key(&id)
            || !self.doc.display.section_contains(point)
        {
            return None;
        }
        let inferred = self.infer_snap(pos, None, None, self.doc.snap_to_axes);
        self.snap_on_face(id, point, inferred)
    }

    pub(super) fn drill_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        if self.project.blocked()
            || self.history_preview.is_some()
            || !self.shared_edit_allowed(ctx)
        {
            return;
        }
        let Some((id, snap)) = self.drill_target(pos) else {
            self.say(ctx, tr!("drill.invalid"));
            return;
        };
        let targets = self.doc.model.entity_in_context(id).into_iter().collect();
        if !self.shared_fastener_edit_allowed(ctx, &targets) {
            return;
        }
        let before = self.doc.model.clone();
        let depth = (!self.router.through).then_some(self.router.drill_depth);
        match self
            .doc
            .model
            .drill(id, snap.point, self.router.diameter, depth)
        {
            Ok(()) => {
                self.hover = None;
                self.snap = None;
                self.finish_edit(tr!("drill.tool"), before, ctx);
            }
            Err(error) => self.say(ctx, error),
        }
    }

    pub(super) fn drill_preview(&self, mesh: &mut renderer::Mesh, color: Color32) {
        let Some(face) = self.hover.and_then(|id| self.doc.model.faces.get(&id)) else {
            return;
        };
        let Some(snap) = self.snap else { return };
        let Some(p) = faces::plane(&self.doc.model, &face.vertices) else {
            return;
        };
        let points = rim(p, snap.point, self.router.diameter);
        let mut line = |a, b| {
            if let Some((a, b)) = self.doc.display.section_segment(a, b) {
                mesh.overlay_line(a, b, 2., color, false);
            }
        };
        for i in 0..points.len() {
            line(points[i], points[(i + 1) % points.len()]);
        }
        for axis in [p.u, p.v] {
            let offset = axis * self.router.diameter * 0.18;
            line(snap.point - offset, snap.point + offset);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Draft {
    id: u64,
    original: DrillSettings,
    diameter: f64,
    depth: f64,
    through: bool,
}

pub(super) fn menu(ui: &mut egui::Ui) -> Option<bool> {
    let remove = if ui.button(tr!("router.edit")).clicked() {
        false
    } else if ui.button(tr!("common.remove")).clicked() {
        true
    } else {
        return None;
    };
    ui.close();
    Some(remove)
}

impl BenchUpApp {
    pub(super) fn selected_drill(&self) -> Option<u64> {
        if self.main_section != MainSection::Shaping
            || self.history_preview.is_some()
            || self.selected.len() != 1
        {
            return None;
        }
        self.selected
            .first()
            .copied()
            .filter(|id| self.shaping_lists.drills.contains_key(id))
    }

    pub(super) fn drill_at(&mut self, pos: Pos2) -> Option<u64> {
        if self.shaping_lists.drills.is_empty() || self.history_preview.is_some() {
            return None;
        }
        self.prepare_picking();
        let model = &self.doc.model;
        let size = dv(self.viewport.size());
        let pixel = dv(pos - self.viewport.min);
        let ray = self.doc.camera.ray(pixel, size);
        let hit = self
            .picking_cache
            .nearest(&self.face_cache, &self.entity_cache, ray, false);
        let visible = |id: u64| {
            let state = self.entity_cache.get(id);
            !state.hidden && !state.locked && state.context.is_some()
        };
        // A ray through the empty center may hit another part or nothing.
        // Test the virtual opening only up to the first visible obstruction.
        let mut nearest = None;
        let mut limit = hit.map_or(f64::INFINITY, |(_, t, _)| t + 1e-6);
        for (&id, hole) in &self.shaping_lists.drills {
            if !visible(id) {
                continue;
            }
            if nearest.is_none() && hit.is_some_and(|(face, _, _)| hole.walls.contains(&face)) {
                nearest = Some(id);
            }
            let (Some(top), Some(bottom)) = (
                model.vertices.get(&hole.top[0]),
                model.vertices.get(&hole.bottom[0]),
            ) else {
                continue;
            };
            let axis = (top.position - bottom.position).normalize();
            for ring in [&hole.top, &hole.bottom] {
                let (Some(a), Some(b), Some(c)) = (
                    model.vertices.get(&ring[0]),
                    model.vertices.get(&ring[8]),
                    model.vertices.get(&ring[16]),
                ) else {
                    continue;
                };
                let center = (a.position + c.position) * 0.5;
                let n = (a.position - center).cross(b.position - center);
                let t = (center - ray.origin).dot(n) / ray.direction.dot(n);
                if !(t > 0.005 && t < limit) {
                    continue;
                }
                let point = ray.origin + ray.direction * t;
                let delta = point - center;
                if delta.cross(axis).length() <= hole.settings.diameter * 0.5
                    && self.doc.display.section_contains(point)
                {
                    nearest = Some(id);
                    limit = t;
                }
            }
        }
        if nearest.is_some() {
            return nearest;
        }
        let (edge, _) = self.picking_cache.pick_edge(
            model,
            &self.face_cache,
            &self.entity_cache,
            &self.doc.camera,
            size,
            pixel,
            6.,
        )?;
        self.shaping_lists
            .drills
            .iter()
            .find_map(|(&id, h)| (visible(id) && h.edges.contains(&edge)).then_some(id))
    }

    pub(super) fn drill_action(&mut self, id: u64, remove: bool, ctx: &egui::Context) {
        if remove {
            self.modify_drill(id, None, ctx)
        } else {
            self.inspect_drill(id, ctx)
        }
        self.context_position = None;
    }

    pub(super) fn inspect_drill(&mut self, id: u64, ctx: &egui::Context) {
        if self.history_preview.is_some()
            || self.doc.model.is_locked(id)
            || self.doc.model.is_hidden(id)
        {
            return;
        }
        self.navigate_context(self.doc.model.parent(id), ctx);
        self.selected.insert(id);
        self.router_editor = Default::default();
        self.router_editor.reveal = true;
        self.reveal_router_section(ctx);
    }

    pub(super) fn modify_drill(
        &mut self,
        id: u64,
        settings: Option<DrillSettings>,
        ctx: &egui::Context,
    ) {
        if self.project.blocked()
            || self.history_preview.is_some()
            || !self.shared_edit_allowed(ctx)
        {
            return;
        }
        let targets = self.doc.model.entity_in_context(id).into_iter().collect();
        if !self.shared_fastener_edit_allowed(ctx, &targets) {
            return;
        }
        let before = self.doc.model.clone();
        match self.doc.model.change_drill(id, settings) {
            Ok(new) => {
                self.hover = None;
                self.snap = None;
                self.router_editor.drill = None;
                if self.selected.remove(&id) {
                    self.selected.extend(new);
                }
                self.finish_edit(
                    if settings.is_some() {
                        tr!("drill.edit")
                    } else {
                        tr!("drill.remove")
                    },
                    before,
                    ctx,
                );
            }
            Err(error) => self.say(ctx, error),
        }
    }

    pub(super) fn drill_inspector(&mut self, id: u64, ui: &mut egui::Ui) {
        let original = self.shaping_lists.drills[&id].settings;
        if self
            .router_editor
            .drill
            .is_none_or(|d| d.id != id || d.original != original)
        {
            self.router_editor.drill = Some(Draft {
                id,
                original,
                diameter: original.diameter,
                depth: original.depth.unwrap_or(self.router.drill_depth),
                through: original.depth.is_none(),
            });
        }
        let draft = self.router_editor.drill.as_mut().unwrap();
        router::size_field(
            ui,
            "drill_diameter",
            tr!("joinery.diameter"),
            &mut draft.diameter,
        );
        ui.checkbox(&mut draft.through, tr!("drill.through"));
        if !draft.through {
            router::size_field(ui, "drill_depth", tr!("router.depth"), &mut draft.depth);
        }
        let settings = DrillSettings {
            diameter: draft.diameter,
            depth: (!draft.through).then_some(draft.depth),
        };
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(settings != original, egui::Button::new(tr!("common.apply")))
                .clicked()
            {
                self.modify_drill(id, Some(settings), ui.ctx());
            }
            if ui.button(tr!("common.remove")).clicked() {
                self.modify_drill(id, None, ui.ctx());
            }
        });
    }

    pub(super) fn drill_overlay_lines(
        &self,
        mesh: &mut renderer::Mesh,
        selected: Color32,
        hover: Color32,
    ) {
        if self.drilling() {
            self.drill_preview(mesh, selected);
            return;
        }
        for (key, color) in [(self.hover, hover), (self.selected_drill(), selected)] {
            if let Some(hole) = key.and_then(|id| self.shaping_lists.drills.get(&id)) {
                // Highlight the near opening only. Showing the far opening
                // through the stock makes a single bore look like two holes.
                let vertices = &self.doc.model.vertices;
                let (Some(top), Some(bottom)) =
                    (vertices.get(&hole.top[0]), vertices.get(&hole.bottom[0]))
                else {
                    continue;
                };
                let camera = &self.doc.camera;
                let near_exit = hole.exit.is_some()
                    && (bottom.position - top.position).dot(camera.eye() - camera.target) > 0.;
                let ring = if near_exit { &hole.bottom } else { &hole.top };
                for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    if let (Some(a), Some(b)) = (vertices.get(a), vertices.get(b)) {
                        mesh.overlay_line(a.position, b.position, 2.5, color, false);
                    }
                }
            }
        }
    }
}
