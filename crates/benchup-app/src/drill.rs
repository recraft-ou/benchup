use super::*;
use benchup_core::{
    drill::{DrillEdit, DrillSettings, rim},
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
        let (id, snap) = self.snap_on_face(id, point, inferred)?;
        self.router_editor.last_drill_target = self.drill_surface(id, snap.point, ray.direction);
        Some((id, snap))
    }

    pub(super) fn drill_settings(&self) -> DrillSettings {
        DrillSettings {
            diameter: self.router.diameter,
            depth: (!self.router.through).then_some(self.router.drill_depth),
        }
    }

    pub(super) fn drill_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        if self.project.blocked()
            || self.history_preview.is_some()
            || !self.shared_edit_allowed(ctx)
        {
            return;
        }
        let Some((id, _)) = self.drill_target(pos) else {
            self.say(ctx, tr!("drill.invalid"));
            return;
        };
        let targets = self.doc.model.entity_in_context(id).into_iter().collect();
        if !self.shared_fastener_edit_allowed(ctx, &targets) {
            return;
        }
        let Some(target) = self.router_editor.last_drill_target else {
            return;
        };
        let before = self.doc.model.clone();
        let settings = self.drill_settings();
        match self
            .doc
            .model
            .drill_grid(id, target.center, self.router.grid, settings)
        {
            Ok(_) => {
                self.hover = None;
                self.snap = None;
                self.finish_edit(tr!("drill.tool"), before, ctx);
            }
            Err(error) if self.router.grid.dynamic && error == tr!("drill.invalid") => {
                self.say(ctx, tr!("drill.grid_invalid"))
            }
            Err(error) => self.say(ctx, error),
        }
    }

    // Keep the last valid target while the pointer travels across empty canvas
    // to the depth control. Never reuse it across document edits.
    fn drill_surface(&self, id: u64, center: DVec3, direction: DVec3) -> Option<Placement> {
        let model = &self.doc.model;
        let plane = faces::plane(model, &model.faces.get(&id)?.vertices)?;
        // Face winding is arbitrary. The picking ray enters the visible surface.
        let axis = plane.normal * plane.normal.dot(direction).signum();
        Some(Placement {
            face: id,
            revision: self.document_model.revision(),
            plane,
            center,
            axis,
        })
    }

    pub(super) fn drill_placement(&self) -> Option<Placement> {
        let target = self.router_editor.last_drill_target?;
        (target.revision == self.document_model.revision()
            && (self.router_editor.adjusting_drill || self.hover.is_some() && self.snap.is_some()))
        .then_some(target)
    }

    pub(super) fn draft_preview(&self) -> Option<(Placement, DrillSettings)> {
        let draft = self.router_editor.drill?;
        let id = self.selected_drill()?;
        let hole = self.shaping_lists.drills.get(&id)?;
        let settings = draft.settings();
        if draft.id != id
            || draft.original != hole.settings
            || draft.revision != self.document_model.revision()
            || !draft.changed()
            || draft.unlinking()
        {
            return None;
        }
        let model = &self.doc.model;
        let plane = faces::plane(model, &model.faces.get(&hole.entry)?.vertices)?;
        let axis = (model.vertices.get(&hole.bottom[0])?.position
            - model.vertices.get(&hole.top[0])?.position)
            .try_normalize()?;
        Some((
            Placement {
                face: hole.entry,
                revision: self.document_model.revision(),
                plane,
                center: model
                    .drill_patterns
                    .get(&id)
                    .map_or(hole.center, |p| p.anchor(plane)),
                axis,
            },
            settings,
        ))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Placement {
    face: u64,
    revision: u64,
    plane: faces::Plane,
    center: DVec3,
    axis: DVec3,
}

#[derive(PartialEq)]
enum Overlay {
    Layout(drill_grid::Layout, u64, DVec3, DrillSettings),
    Resize(u64, DrillSettings),
    Highlight(Option<u64>, Option<u64>, Color32),
}

#[derive(PartialEq)]
pub(super) struct PreviewKey {
    overlay: Overlay,
    revision: u64,
    camera: benchup_core::Camera,
    size: benchup_core::DVec2,
    scale: f32,
    display: benchup_core::DisplaySettings,
    color: Color32,
}

impl Placement {
    pub(super) fn layout(self, app: &BenchUpApp) -> drill_grid::Layout {
        app.router
            .grid
            .layout(&app.doc.model, self.face, self.plane, self.center)
    }

    pub(super) fn offset(self, settings: DrillSettings) -> Option<DVec3> {
        settings.depth.map(|depth| self.axis * depth)
    }

    fn paint(self, mesh: &mut renderer::Mesh, color: Color32, settings: DrillSettings) {
        let points = rim(self.plane, self.center, settings.diameter);
        if let Some(offset) = self.offset(settings) {
            let hidden = color.gamma_multiply(0.75);
            for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                mesh.overlay_line(*a + offset, *b + offset, 1.5, hidden, false);
            }
            for &a in points.iter().step_by(points.len() / 4) {
                mesh.overlay_line(a, a + offset, 1.5, hidden, true);
            }
        }
        for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
            mesh.overlay_line(*a, *b, 2., color, false);
        }
        for axis in [self.plane.u, self.plane.v] {
            let offset = axis * settings.diameter * 0.18;
            mesh.overlay_line(self.center - offset, self.center + offset, 2., color, false);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Draft {
    id: u64,
    original: DrillSettings,
    revision: u64,
    pub(super) grid: drill_grid::Grid,
    saved: drill_grid::Grid,
    diameter: f64,
    depth: f64,
    through: bool,
}

impl Draft {
    fn unlinking(self) -> bool {
        self.saved.dynamic && !self.grid.dynamic
    }

    fn changed(self) -> bool {
        self.settings() != self.original
            || self.grid.dynamic != self.saved.dynamic
            || self.grid.dynamic && self.grid != self.saved
    }

    fn settings(self) -> DrillSettings {
        DrillSettings {
            diameter: self.diameter,
            depth: (!self.through).then_some(self.depth),
        }
    }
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
            return nearest.map(|id| self.shaping_lists.drill_leader(id));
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
        self.shaping_lists.drills.iter().find_map(|(&id, h)| {
            (visible(id) && h.edges.contains(&edge)).then_some(self.shaping_lists.drill_leader(id))
        })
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
        let id = self.shaping_lists.drill_leader(id);
        self.navigate_context(self.doc.model.parent(id), ctx);
        self.selected.insert(id);
        self.router_editor = Default::default();
        self.router_editor.reveal = true;
        self.reveal_router_section(ctx);
    }

    pub(super) fn modify_drill(&mut self, id: u64, edit: Option<DrillEdit>, ctx: &egui::Context) {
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
        let id = self.doc.model.drill_leader(id);
        match self
            .doc
            .model
            .edit_drill(id, edit.unwrap_or(DrillEdit::Remove))
        {
            Ok(new) => {
                self.hover = None;
                self.snap = None;
                self.router_editor.drill = None;
                if self.selected.remove(&id) {
                    self.selected.extend(new);
                }
                self.finish_edit(
                    if edit.is_some() {
                        tr!("drill.edit")
                    } else {
                        tr!("drill.remove")
                    },
                    before,
                    ctx,
                );
            }
            Err(_) if matches!(edit, Some(DrillEdit::Link(_))) => {
                self.say(ctx, tr!("drill.link_invalid"))
            }
            Err(error) => self.say(ctx, error),
        }
    }

    pub(super) fn drill_inspector(&mut self, id: u64, ui: &mut egui::Ui) {
        if let Some(owner) = self.doc.model.fitting_owner(id) {
            ui.text_label(self.doc.model.fittings[&owner].product());
            ui.text_weak(tr!("assembly.owned"));
            if ui.button(tr!("assembly.edit")).clicked() {
                self.switch_main_section(MainSection::Assembly, ui.ctx());
                self.select_fitting(owner);
            }
            return;
        }
        let original = self.shaping_lists.drills[&id].settings;
        let revision = self.document_model.revision();
        if self
            .router_editor
            .drill
            .is_none_or(|d| d.id != id || d.original != original || d.revision != revision)
        {
            let saved = self.doc.model.drill_patterns.get(&id).map_or_else(
                || {
                    let mut grid = drill_grid::Grid::default();
                    for line in [&mut grid.columns, &mut grid.rows] {
                        line.count = 1;
                        line.align = drill_grid::Align::Pointer;
                    }
                    grid
                },
                |p| p.grid,
            );
            self.router_editor.drill = Some(Draft {
                revision,
                saved,
                grid: saved,
                id,
                original,
                diameter: original.diameter,
                depth: original.depth.unwrap_or(self.router.drill_depth),
                through: original.depth.is_none(),
            });
        }
        let draft = self.router_editor.drill.as_mut().unwrap();
        let units = self.doc.display.units;
        drill_grid::controls(&mut draft.grid, ui, true, units);
        if draft.unlinking() {
            ui.text_weak(tr!("drill.unlink_hint"));
            if ui.button(tr!("common.apply")).clicked() {
                self.modify_drill(id, Some(DrillEdit::Unlink), ui.ctx());
            }
            return;
        }
        router::size_field(
            ui, units,
            "drill_diameter",
            tr!("joinery.diameter"),
            &mut draft.diameter,
        );
        ui.checkbox(&mut draft.through, tr!("drill.through"));
        if !draft.through {
            router::size_field(ui, units, "drill_depth", tr!("router.depth"), &mut draft.depth);
        }
        let draft = *draft;
        let settings = draft.settings();
        if !draft.saved.dynamic && draft.grid.dynamic {
            ui.text_weak(tr!("drill.convert_hint"));
            if draft.grid.columns.count * draft.grid.rows.count > 1
                && ui
                    .add_enabled(settings == original, egui::Button::new(tr!("drill.link")))
                    .clicked()
            {
                self.modify_drill(id, Some(DrillEdit::Link(draft.grid)), ui.ctx());
                return;
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(draft.changed(), egui::Button::new(tr!("common.apply")))
                .clicked()
            {
                let edit = if draft.grid.dynamic && draft.grid != draft.saved {
                    DrillEdit::Layout(draft.grid, settings)
                } else {
                    DrillEdit::Resize(settings)
                };
                self.modify_drill(id, Some(edit), ui.ctx());
            }
            if ui.button(tr!("common.remove")).clicked() {
                self.modify_drill(id, None, ui.ctx());
            }
        });
    }

    pub(super) fn drill_preview_key(
        &self,
        camera: &benchup_core::Camera,
        size: benchup_core::DVec2,
        scale: f32,
        display: &benchup_core::DisplaySettings,
        color: Color32,
        hover: Color32,
    ) -> Option<PreviewKey> {
        let overlay = if self.drilling() {
            let target = self.drill_placement()?;
            Overlay::Layout(
                target.layout(self),
                target.face,
                target.axis,
                self.drill_settings(),
            )
        } else if let Some((target, settings)) = self.draft_preview() {
            let draft = self.router_editor.drill?;
            if draft.grid == draft.saved {
                // Keep actual centers on transformed stock for size-only edits.
                Overlay::Resize(draft.id, settings)
            } else {
                let layout =
                    draft
                        .grid
                        .layout(&self.doc.model, target.face, target.plane, target.center);
                Overlay::Layout(layout, target.face, target.axis, settings)
            }
        } else {
            Overlay::Highlight(self.selected_drill(), self.hover, hover)
        };
        Some(PreviewKey {
            overlay,
            revision: self.document_model.revision(),
            camera: camera.clone(),
            size,
            scale,
            display: display.clone(),
            color,
        })
    }

    pub(super) fn drill_overlay_lines(
        &self,
        mesh: &mut renderer::Mesh,
        selected: Color32,
        hover: Color32,
        preview: Option<&PreviewKey>,
    ) {
        let Some(preview) = preview else { return };
        match preview.overlay {
            Overlay::Layout(layout, face, axis, settings) => {
                let model = &self.doc.model;
                let Some(plane) = faces::plane(model, &model.faces[&face].vertices) else {
                    return;
                };
                for center in layout.centers() {
                    Placement {
                        center,
                        face,
                        axis,
                        plane,
                        revision: preview.revision,
                    }
                    .paint(mesh, selected, settings);
                }
                return;
            }
            Overlay::Resize(id, settings) => {
                let Some((target, _)) = self.draft_preview() else {
                    return;
                };
                for member in self.doc.model.drill_members(&id) {
                    if let Some(hole) = self.shaping_lists.drills.get(member) {
                        Placement {
                            center: hole.center,
                            ..target
                        }
                        .paint(mesh, selected, settings);
                    }
                }
                return;
            }
            Overlay::Highlight(..) => {}
        }
        for (key, color) in [(self.hover, hover), (self.selected_drill(), selected)] {
            let Some(id) = key else { continue };
            for member in self.doc.model.drill_members(&id) {
                let Some(hole) = self.shaping_lists.drills.get(member) else {
                    continue;
                };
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

#[cfg(test)]
impl PreviewKey {
    pub(super) fn layout_centers(&self) -> Vec<DVec3> {
        match &self.overlay {
            Overlay::Layout(layout, ..) => layout.centers().collect(),
            _ => panic!("expected a drill layout preview"),
        }
    }
}
