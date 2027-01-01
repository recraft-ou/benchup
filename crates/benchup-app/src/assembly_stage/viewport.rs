//! Design draws the finished boards and their edges. Hardware and travel
//! ribbons share the same camera, clip planes and depth buffer.
use super::*;
use controls::{panel, txt};
use egui::{pos2, vec2};

fn tag(p: &egui::Painter, at: Pos2, text: &str, c: &Palette, alert: bool) {
    let label = p.layout_no_wrap(
        text.into(),
        FontId::proportional(12.),
        if alert { c.accent } else { c.ink },
    );
    let rect = Rect::from_center_size(at, label.size() + vec2(22., 10.));
    panel(p, rect, c.surface, c.border, 6);
    p.galley(at - label.size() * 0.5, label, c.ink);
}
fn dot(p: &egui::Painter, at: Pos2, c: &Palette) {
    p.circle_filled(at, 11., c.accent.gamma_multiply(0.17));
    p.circle(at, 5.4, c.accent, Stroke::new(1.5, Color32::WHITE));
}
fn annotations(ui: &egui::Ui, rect: Rect, a: &State, view: &benchup_core::CameraView, pose: DMat4) {
    let c = Palette::for_ui(ui);
    let sc = a.scene.as_ref().unwrap();
    let Some(body) = sc.body else { return };
    let f = &a.draft;
    let project = |world: DVec3| {
        view.project(world)
            .map(|p| rect.min + vec2(p.x as f32, p.y as f32))
    };
    let local = |v: DVec3| project(pose.transform_point3(f.frame() * v));
    let p = ui.painter_at(rect);
    if f.lid {
        let axis = f.lid_axis(body);
        let fixed = |x| project(f.frame() * DVec3::new(x, axis.y, axis.z));
        if !a.lid_saved && a.options.lid_step < 3 {
            if let (Some(l), Some(r)) = (fixed(body.lo.x), fixed(body.hi.x)) {
                p.line_segment([l, r], Stroke::new(2., c.accent));
            }
            if f.support.is_some() {
                for (i, x) in f.lid_centers(body).enumerate() {
                    if let Some(at) = fixed(x) {
                        if a.options.lid_step == 1 && (i == 0 || i + 1 == f.count as usize) {
                            let label = at - vec2(0., 35.);
                            p.line_segment([at, label], Stroke::new(1., c.muted));
                            tag(&p, label, &format!("{} mm", f.offset), &c, false);
                        }
                        dot(&p, at, &c);
                    }
                }
            }
        }
        if a.options.lid_shelf && a.options.lid_step == 3 && !a.lid_saved {
            let mut plane: Vec<_> = [
                (body.lo.x, body.lo.y),
                (body.hi.x, body.lo.y),
                (body.hi.x, body.hi.y),
                (body.lo.x, body.hi.y),
            ]
            .into_iter()
            .filter_map(|(x, y)| project(f.frame() * DVec3::new(x, y, axis.z + 0.155)))
            .collect();
            if plane.len() == 4 {
                let orange = Color32::from_rgb(209, 151, 60);
                p.add(egui::Shape::convex_polygon(
                    plane.clone(),
                    orange.gamma_multiply(0.09),
                    Stroke::NONE,
                ));
                plane.push(plane[0]);
                p.extend(egui::Shape::dashed_line(
                    &plane,
                    Stroke::new(1., orange),
                    6.,
                    4.,
                ));
                tag(
                    &p,
                    plane[0] - vec2(0., 20.),
                    tr!("assembly.shelf"),
                    &c,
                    false,
                );
            }
        }
    }
    if !f.lid && f.kind == Kind::Hinge && a.options.mode == Mode::Hardware && a.position > 35. {
        for (z, title) in [
            (body.hi.z - f.top * 0.001, tr!("assembly.tophinge")),
            (body.lo.z + f.bottom * 0.001, tr!("assembly.bottomhinge")),
        ] {
            let x = if f.right {
                body.hi.x - 0.022
            } else {
                body.lo.x + 0.022
            };
            if let Some(pt) = local(DVec3::new(x, body.hi.y, z)) {
                if z == body.hi.z - f.top * 0.001
                    || ui.rect_contains_pointer(Rect::from_center_size(pt, Vec2::splat(28.)))
                {
                    let label = pt + vec2(if f.right { 65. } else { -65. }, -44.);
                    p.line_segment([pt, label], Stroke::new(1., c.muted));
                    tag(&p, label, title, &c, false);
                }
                dot(&p, pt, &c);
            }
        }
    }
    if a.options.path && f.max_travel() > 0. {
        let point = f.travel_point(body);
        if let Some(end) = local(point) {
            dot(&p, end, &c);
            let at = if !f.lid && f.kind == Kind::Hinge {
                project(
                    f.motion(body, a.position * 0.5)
                        .transform_point3(f.frame() * point),
                )
                .unwrap_or(end)
            } else {
                end
            };
            let label = at
                + if f.lid {
                    vec2(36., -20.)
                } else {
                    vec2(0., 30.)
                };
            p.line_segment([at, label], Stroke::new(1., c.accent));
            tag(
                &p,
                label,
                &format!("{:.0}{}", a.position, unit(f)),
                &c,
                true,
            );
        }
    }
}

// Keep the original grab point and the board's pose for the entire gesture.
// This also preserves the grip when grabbing one end of an off-center pull.
pub(super) struct PlacementDrag {
    original: Fitting,
    bounds: Bounds,
    center: DVec3,
    anchor: DVec3,
    normal: DVec3,
    axes: DMat3,
    // Query the actual mounting point, even when the user grabs a projecting
    // handle by one end. The ray still tracks that original grip.
    origin: DVec3,
    cache: Box<benchup_core::inference::MoveSnapCache>,
    target: Option<Snap>,
    guides: Vec<AxisGuide>,
}

impl PlacementDrag {
    fn constrained(&self, world: DVec3) -> DVec3 {
        let delta = self.axes.transpose() * (world - self.origin);
        if self.original.kind == Kind::Pull {
            DVec3::new(delta.x, 0., delta.z)
        } else if self.original.lid {
            DVec3::X * delta.x
        } else if self.original.kind == Kind::Pins {
            DVec3::Y * delta.y
        } else {
            DVec3::Z * delta.z
        }
    }

    fn update(
        &mut self,
        doc: &Document,
        size: DVec2,
        cursor: DVec2,
        targets: benchup_core::inference::SnapTargets,
        grid_enabled: bool,
    ) -> Option<Fitting> {
        self.target = None;
        self.guides.clear();
        let camera = &doc.camera;
        let ray = camera.ray(cursor, size);
        let denom = ray.direction.dot(self.normal);
        if denom.abs() < 1e-6 {
            return None;
        }
        let t = (self.anchor - ray.origin).dot(self.normal) / denom;
        if t < 0. || !t.is_finite() {
            return None;
        }
        let free = self.origin
            + self.axes
                * self.constrained(self.origin + ray.origin + ray.direction * t - self.anchor);
        let pixel = camera.project(free, size)?;
        let mut snap = Snap {
            point: free,
            kind: Inference::Plane,
        };
        if let Some(inferred) = self.cache.infer_with_targets(
            camera,
            size,
            pixel,
            self.origin,
            None,
            doc.snap_to_geometry,
            doc.snap_to_axes,
            targets,
        ) {
            // The Move tool's free plane can differ from the mounting face.
            // Only transfer inferred references, never that fallback plane.
            let candidate = inferred.snap;
            let projected = self.origin + self.axes * self.constrained(candidate.point);
            let close = camera
                .project(projected, size)
                .is_some_and(|q| q.distance(pixel) <= 11.);
            let usable = match candidate.kind {
                Inference::Plane => false,
                Inference::Axis(_)
                | Inference::OnAxis(_)
                | Inference::Aligned
                | Inference::OnFace => close,
                _ => true,
            };
            if usable {
                snap = candidate;
                // Bores can shift the area centroid slightly. When acquiring
                // the mounting face's center, align with the same board datum
                // as the sidebar's Center on face action.
                if snap.kind == Inference::FaceCenter && self.original.kind == Kind::Pull {
                    let [x, y] = self.original.handle_displacement(self.bounds);
                    let up = if self.original.front == Fitting::BOTTOM {
                        -y
                    } else {
                        y
                    };
                    let middle = self.origin - self.axes * DVec3::new(x, 0., up) * 0.001;
                    if (snap.point - middle).dot(self.axes.y_axis).abs() < 1e-6
                        && camera
                            .project(middle, size)
                            .is_some_and(|p| p.distance(pixel) < 11.)
                    {
                        snap.point = middle;
                    }
                }
                self.guides = inferred.guides;
            }
        }
        if grid_enabled {
            let plane = (self.original.kind == Kind::Pull).then_some(self.axes.y_axis);
            let axis = [Axis::X, Axis::Y, Axis::Z].into_iter().find(|axis| {
                plane.is_none()
                    && self.constrained(self.origin + axis.vector()).length() > 1. - 1e-7
            });
            snap = grid::snap_with_geometry(
                snap,
                grid::configured_spacing(camera, &doc.display),
                plane,
                axis.or_else(|| {
                    grid::movement_axis(snap.point, Some(self.origin), None, doc.snap_to_axes)
                }),
                self.cache.geometry(),
                None,
            );
        }
        if snap.kind != Inference::Plane || grid_enabled {
            self.target = Some(snap);
        }
        let mut f = self.original.clone();
        controls::placement::move_hardware(
            &mut f,
            self.bounds,
            self.center,
            self.constrained(snap.point) * 1000.,
            grid_enabled || !matches!(snap.kind, Inference::Plane | Inference::OnFace),
        );
        Some(f)
    }
}

impl State {
    fn hardware_hit(
        &self,
        model: &Model,
        mut ray: benchup_core::Ray,
    ) -> Option<(u64, DVec3, DVec3, DMat4)> {
        let sc = self.scene.as_ref()?;
        if sc.hardware.is_empty() {
            return None;
        }
        let pose = self.pose();
        ray.origin = sc.gpu.point(ray.origin);
        let hit = sc.gpu.hit_surface(ray, sc.gpu.normalized(pose), false)?;
        let &(key, center) = sc.hardware.get(&(hit.body, hit.hardware?))?;
        if self.active != Some(key) && self.pending(model) {
            return None;
        }
        let transform = if sc.gpu.moving(hit.body) {
            pose
        } else {
            DMat4::IDENTITY
        };
        Some((key, center, hit.point, transform))
    }
}

impl BenchUpApp {
    // The cursor and the GPU use the same nearest visible fitting, even
    // when multiple assemblies are mounted on the same board.
    fn position_target(&self, res: &egui::Response, camera: &Camera) -> Option<u64> {
        let a = &self.assembly;
        if !a.positioning()
            || a.dialog_open()
            || self.navigating()
            || self.setting_orbit_focus
            || res.ctx.memory(|m| m.top_modal_layer().is_some())
        {
            return None;
        }
        if res.dragged() {
            return a.placement_drag.as_ref().and(a.active);
        }
        let pos = res.ctx.pointer_hover_pos()?;
        if !res.hovered()
            || !res.contains_pointer()
            || self.compass_contains(pos)
            || self.section_handle_at(pos)
        {
            return None;
        }
        let ray = camera.ray(dv(pos - res.rect.min), dv(res.rect.size()));
        a.hardware_hit(&self.doc.model, ray).map(|hit| hit.0)
    }

    fn start_placement(&mut self, ray: benchup_core::Ray, drag: bool) {
        let Some((key, center, anchor, pose)) = self.assembly.hardware_hit(&self.doc.model, ray)
        else {
            return;
        };
        if self.assembly.active != Some(key) {
            let part = self.assembly.draft.part;
            let position = self.assembly.position;
            self.select_fitting(key);
            self.assembly.position = if self.assembly.draft.part == part {
                position
            } else {
                0.
            };
            self.assembly
                .refresh(&self.doc.model, &mut self.joinery_geometry);
        }
        let a = &mut self.assembly;
        a.playing = false;
        if !a.draft.lid {
            a.options.mode = Mode::Hardware;
        }
        if !drag {
            return;
        }
        let f = &a.draft;
        let Some(bounds) = f.bounds(&self.doc.model, f.part) else {
            return;
        };
        let axes = DMat3::from_mat4(pose) * f.frame();
        // A pull follows its mounting plane. For single-axis fittings, choose
        // the plane containing the travel axis most nearly facing the viewer.
        let normal = if f.kind == Kind::Pull {
            if ray.direction.dot(axes.y_axis).abs() < 0.04 {
                ray.direction
            } else {
                axes.y_axis
            }
        } else {
            let axis = if f.lid {
                axes.x_axis
            } else if f.kind == Kind::Pins {
                axes.y_axis
            } else {
                axes.z_axis
            };
            (ray.direction - axis * axis.dot(ray.direction)).normalize_or_zero()
        };
        let mount = if f.kind == Kind::Pull {
            let [x, y] = f.handle_displacement(bounds);
            let up = if f.front == Fitting::BOTTOM { -y } else { y };
            DVec3::new(
                bounds.center().x + x * 0.001,
                bounds.lo.y,
                bounds.center().z + up * 0.001,
            )
        } else {
            center
        };
        let part_pose = a.pose();
        let boards = State::finished_boards(
            &self.doc.model,
            &mut self.joinery_geometry,
            &mut a.clean,
            a.active,
            true,
        );
        let cache =
            benchup_core::inference::MoveSnapCache::for_assembly(boards, key, f.part, part_pose)
                .with_measurement_visibility(self.doc.display.dimensions)
                .with_x_ray(self.doc.display.x_ray);
        a.placement_drag = Some(PlacementDrag {
            original: f.clone(),
            bounds,
            center,
            anchor,
            normal,
            axes,
            origin: pose.transform_point3(f.frame() * mount),
            cache: Box::new(cache),
            target: None,
            guides: Vec::new(),
        });
    }
}

impl State {
    fn pose(&self) -> DMat4 {
        self.scene
            .as_ref()
            .and_then(|s| {
                s.body.map(|b| {
                    self.motion()
                        .motion(b, self.position.min(self.motion().limit))
                })
            })
            .unwrap_or(DMat4::IDENTITY)
    }
    pub(in crate::app) fn posed_bounds(&self, selected: bool) -> Option<(DVec3, DVec3)> {
        let scene = self.scene.as_ref()?;
        scene.gpu.posed_bounds(
            self.pose(),
            selected
                .then(|| scene.ids.iter().position(|&id| id == self.draft.part))
                .flatten(),
            selected,
        )
    }
    pub(in crate::app) fn interact_cursor(&self, res: &egui::Response) -> bool {
        // A grabbed part may move out from under the pointer during playback.
        self.interact_hover.is_some()
            || (self.dragging && res.dragged_by(egui::PointerButton::Primary))
    }
    pub(in crate::app) fn position_highlight(&self) -> Option<u64> {
        self.position_target
            .filter(|_| self.position_release.is_none())
    }

    fn can_drag_part(&self, index: usize) -> bool {
        !self.options.orbit
            && !self.options.positioning
            && self.motion().max_travel() > 0.
            && self.end() > 0.
            && self.scene.as_ref().is_some_and(|sc| sc.gpu.moving(index))
    }

    pub(in crate::app) fn hit(&self, mut ray: benchup_core::Ray) -> Option<(usize, DVec3)> {
        let gpu = &self.scene.as_ref()?.gpu;
        ray.origin = gpu.point(ray.origin);
        gpu.hit_visible_pose(ray, gpu.normalized(self.pose()), self.picker.is_some())
    }
}

impl BenchUpApp {
    fn interactive_body(&self, res: &egui::Response, camera: &Camera) -> Option<usize> {
        let a = &self.assembly;
        if a.navigation() != Some(Tool::Select)
            || a.picker.is_some()
            || a.dialog_open()
            || a.show_pattern()
            || !res.hovered()
            || !res.contains_pointer()
            || res.ctx.input(|i| i.pointer.any_down())
            || res.dragged()
            || a.playing
            || self.navigating()
            || self.setting_orbit_focus
            || res.ctx.memory(|m| m.top_modal_layer().is_some())
        {
            return None;
        }
        let pos = res.ctx.pointer_hover_pos()?;
        if self.compass_contains(pos) || self.section_handle_at(pos) {
            return None;
        }
        let can_switch = self.doc.model.fittings.len() > usize::from(a.active.is_some())
            && !a.pending(&self.doc.model);
        if !can_switch && a.motion().max_travel() <= 0. {
            return None;
        }
        // A single nearest-surface query drives both the hand and the GPU tint.
        let ray = camera.ray(dv(pos - res.rect.min), dv(res.rect.size()));
        let (index, _) = a.hit(ray)?;
        if a.can_drag_part(index) {
            return Some(index);
        }
        let id = a.scene.as_ref()?.ids[index];
        (can_switch
            && self
                .fitting_for_part(id)
                .is_some_and(|id| Some(id) != a.active))
        .then_some(index)
    }

    pub(super) fn assembly_view(&mut self, ui: &mut egui::Ui, res: &egui::Response) {
        let r = res.rect;
        if r.width() < 165. || r.height() < 120. {
            return;
        }
        let ctx = ui.ctx().clone();
        if std::mem::take(&mut self.assembly.frame_model)
            && let Some(bounds) = self.assembly.scene.as_ref().and_then(|s| s.travel_bounds)
        {
            // Keep the projection, field of view and orientation restored by
            // SectionView. Only fit the space needed for the first playback.
            self.fit_viewport_bounds(Some(bounds));
            self.view_transition = None;
        }
        let views = self.quick_view_bar(ui, r);
        if self.assembly.show_pattern() {
            let a = &self.assembly;
            let m = &self.doc.model;
            let f = &a.draft;
            if f.part != 0 && f.drill {
                if f.lid {
                    lid_pattern(ui, r, m, f, a.options.lid_face, views.bottom());
                } else {
                    pattern(ui, r, m, f, a.options.face, views.bottom());
                }
            } else {
                txt(
                    ui.painter(),
                    r.center(),
                    Align2::CENTER_CENTER,
                    tr!("assembly.no_holes"),
                    13.,
                    Palette::for_ui(ui).muted,
                );
            }
            return;
        }
        let (top, rail) = if self.assembly.picker.is_none() {
            let rail = self.tool_rail(ui, r);
            if let Some(rail) = rail && self.doc.display.tool_tooltips {
                self.show_tool_hint(ui, r, rail);
            }
            let top = self.viewport_options_bar(ui, r, views).map_or(views, |bar| views.union(bar));
            (top, rail)
        } else {
            (views, None)
        };
        let a = &mut self.assembly;
        if a.playing {
            let end = a.end();
            let delta = ui.input(|i| i.stable_dt as f64) * a.motion().max_travel() / 1.7;
            if a.closing {
                a.position = (a.position - delta).max(0.);
                a.playing = a.position > 0.;
            } else {
                a.position = (a.position + delta).min(end);
                a.playing = a.position < end;
            }
            ctx.request_repaint();
        }
        if self.assembly.picker.is_some()
            && res.hovered()
            && let Some(pos) = ctx.pointer_hover_pos()
        {
            let ray = self.doc.camera.ray(dv(pos - r.min), dv(r.size()));
            let a = &mut self.assembly;
            let hit = a.hit(ray).map(|(i, _)| a.scene.as_ref().unwrap().ids[i]);
            if let Some(p) = &mut a.picker {
                p.hover = hit.filter(|id| p.walls.iter().any(|w| w.id == *id));
                if p.hover.is_some() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        }
        let touch = self.touch_viewport_zoom(&ctx, res);
        if !touch && self.viewport_gestures_allowed(&ctx, res) && !self.assembly.dialog_open() {
            self.trackpad_viewport_navigation(&ctx, res);
            self.assembly_input(&ctx, res);
        }
        let motion = self
            .view_transition
            .as_ref()
            .and_then(|t| t.sample(&self.doc.camera, ctx.input(|i| i.time)));
        if motion.is_some() {
            ctx.request_repaint();
        } else {
            self.view_transition = None;
        }
        let camera = motion.as_ref().unwrap_or(&self.doc.camera);
        let size = dv(r.size());
        let appearance = Appearance::for_ui(ui);
        let display = display_scene::effective_display(&self.doc.display, &self.doc.model, appearance);
        let painter = ui.painter_at(r);
        crate::environment::paint(
            &painter,
            r,
            camera,
            &display,
            appearance,
            self.doc.display.shadows,
        );
        self.assembly.interact_hover = self.interactive_body(res, camera);
        self.assembly.position_target = self.position_target(res, camera);
        // A dropped fitting is usually still under the pointer. Wait for a
        // fresh pointer movement before showing the hover feedback again.
        if self.assembly.position_release != ctx.pointer_hover_pos() || res.dragged() {
            self.assembly.position_release = None;
        }
        let a = &mut self.assembly;
        let sc = a.scene.as_ref().unwrap();
        let pose = a.pose();
        let conflict = a
            .contact()
            .filter(|(n, _)| a.position >= *n - 0.01)
            .and_then(|(_, id)| sc.ids.iter().position(|i| *i == id));
        let selected = sc
            .ids
            .iter()
            .position(|i| *i == a.draft.part)
            .unwrap_or(usize::MAX);
        let choosing = a.picker.is_some();
        let highlight = if let Some(p) = &a.picker {
            p.hover.or(p.selected)
        } else if !a.lid_saved && a.draft.lid && a.options.lid_step == 0 {
            a.draft.support
        } else {
            None
        };
        let tint = highlight.and_then(|id| sc.ids.iter().position(|i| *i == id));
        let preview = sc.preview && !choosing && !a.positioning();
        let focus = if choosing { tint } else { conflict.or(tint) };
        let boards = &mut a.boards;
        let model = boards.snapshot.shared();
        let revision = boards.snapshot.revision();
        let cache = &mut boards.cache;
        if self.gpu_ready && display.ground_shadow
            && display.face_style != benchup_core::FaceStyle::Wireframe
        {
            cache.ground_shadow.paint(
                &painter, r, camera, &model, &boards.entities, revision, None, None,
                &display, ui.visuals().dark_mode,
            );
        }
        let key = renderer::SceneKey {
            stage_joint: false,
            joinery_members: None,
            joint_preview: None,
            model_revision: revision,
            edit_context: None,
            camera: camera.clone(),
            size,
            pixels_per_point: ctx.pixels_per_point(),
            display: display.clone(),
            surface_catalog: a.surfaces.clone(),
            appearance,
            tool: Tool::Select,
            selected: preview.then_some(a.draft.part).into_iter().collect(),
            hidden_wireframes: Default::default(),
            hover: None,
            outliner_hover: focus.or(a.interact_hover).map(|i| sc.ids[i]).into_iter().collect(),
            solid_sidebar_hover: focus.is_some(),
            constraint_focus: None,
            design_checks: false,
            review_hover: Default::default(),
            erasing: Default::default(),
            reference_bounds: self.general_settings.volume.visible
                .then(|| self.general_settings.volume.bounds()),
        };
        cache.assembly_pose = Some(renderer::AssemblyPose {
            part: a.draft.part,
            transform: pose,
            hidden: choosing,
            travel_bounds: sc.travel_bounds,
        });
        let mut references = if model.vertices.is_empty() {
            let mut mesh = renderer::Mesh::cached(camera, size, cache);
            mesh.set_scene_clip_planes(camera, key.reference_bounds);
            mesh.set_pixels_per_point(key.pixels_per_point);
            mesh
        } else {
            cache.prepare_resident(&key, &model, &boards.faces, &boards.entities, ui);
            cache.resident_reference_mesh(&key, &model)
        };
        references.set_display(&display);
        grid::paint_references(&mut references, ui, camera, &display, size, &mut boards.snapshot);
        if self.general_settings.volume.visible {
            self.general_settings.volume.paint(&mut references);
        }
        if display.guides
            && let Some(drag) = &a.placement_drag
        {
            for guide in &drag.guides {
                let extent = guide.axis.vector() * camera.distance * 5.;
                let [r, g, b] = display.axis_colors[guide.axis as usize];
                let color = Color32::from_rgb(r, g, b);
                references.overlay_line(
                    guide.origin - extent,
                    guide.origin + extent,
                    1.,
                    color,
                    true,
                );
            }
        }
        let view = references.camera_view().clone();
        if model.vertices.is_empty() {
            references.paint_cached(&painter, r, cache);
        } else {
            cache.paint_resident(&key, &model, &boards.faces, &boards.entities, ui, r, references);
        }
        if !sc.gpu.is_empty() {
            sc.gpu.paint_pose(
                ui,
                r,
                &view,
                if preview { selected } else { usize::MAX },
                focus,
                sc.gpu.normalized(pose),
                Some(cnc_view::AssemblyView {
                    path: a.options.path && !choosing && sc.parent_motion.is_none(),
                    display: &display,
                    hide_moving: choosing,
                    interact_hover: a.interact_hover,
                    highlighted_fitting: if preview {
                        a.active
                    } else {
                        a.position_highlight()
                    },
                    camera,
                }),
            );
        }
        if display.axes {
            grid::paint_origin(&painter, r, &view, Palette::for_ui(ui).muted, |ray| {
                a.hit(ray).map(|(_, point)| point.distance(ray.origin))
            });
        }
        if let Some(p) = &mut a.picker {
            panel_targets(ui, r, &view, p);
        } else {
            annotations(ui, r, a, &view, pose);
            if a.draft.lid
                && !a.lid_saved
                && a.options.lid_step == 0
                && a.draft.support.is_some()
                && let Some(b) = sc.body
                && let Some(pt) = view.project(a.draft.frame() * a.draft.lid_axis(b))
            {
                let pivot = r.min + vec2(pt.x as f32, pt.y as f32);
                let side = if pivot.x < r.center().x { -1. } else { 1. };
                let at = pivot + vec2(side * (r.width() * 0.28).min(212.), 35.);
                if callout(
                    ui,
                    r,
                    pivot,
                    at,
                    controls::panels::panel_name(a.draft.front),
                    true,
                    4,
                )
                .clicked()
                {
                    a.start_pick(&self.doc.model);
                }
            }
        }
        if self.assembly.positioning() {
            self.paint_construction_guides(&painter, r);
            if let Some(drag) = &self.assembly.placement_drag
                && let Some(snap) = drag.target
                && let Some(pixel) = view.project(snap.point)
            {
                let paper = Palette::for_ui(ui).paper;
                let point = r.min + pv(pixel);
                let color = self.snap_marker(&painter, point, paper, snap, None);
                let at = point
                    + vec2(
                        if point.x + 155. > r.right() {
                            -144.
                        } else {
                            20.
                        },
                        -30.,
                    );
                Self::snap_badge(&painter, at, paper, color, snap.kind.label());
            }
        }
        // Paint after the retained scene so the grid cannot cover the action.
        if self.assembly.picker.is_some() {
            let cancel = Rect::from_center_size(r.center_bottom() - vec2(0., 38.), vec2(132., 34.));
            let c = Palette::for_ui(ui);
            let response = ui
                .interact(
                    cancel,
                    ui.make_persistent_id("cancel_panel_pick"),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let painter = ui.painter_at(r);
            panel(
                &painter,
                cancel,
                if response.hovered() {
                    c.hovered
                } else {
                    c.surface
                },
                c.border,
                8,
            );
            txt(
                &painter,
                cancel.center(),
                Align2::CENTER_CENTER,
                format!("{}   {}", tr!("common.cancel"), tr!("shortcuts.escape")),
                12.,
                c.ink,
            );
            if response.clicked() {
                self.assembly.picker = None;
            }
            if self.doc.display.tool_tooltips {
                self.show_tool_hint(ui, r, cancel);
            }
        }
        if !touch
            && self.assembly.picker.is_none()
            && !self.assembly.dialog_open()
            && ctx.memory(|memory| memory.top_modal_layer().is_none())
        {
            self.paint_tool_cursor(&ctx, res);
        }
        if self.doc.model.objects.is_empty() {
            self.model_guidance(ui, r, top, rail);
        }
        self.paint_compass(ui, res);
        if self.general_settings.show_fps {
            crate::frame_rate::paint(ui, r);
        }
    }

    fn assembly_input(&mut self, ctx: &egui::Context, res: &egui::Response) {
        let rect = res.rect;
        let (shift, pan, orbit) = ctx.input(|i| {
            (
                i.modifiers.shift,
                self.general_settings.hold_space_to_pan && i.key_down(Key::Space),
                self.general_settings.hold_v_to_orbit && i.key_down(Key::V),
            )
        });
        let typing = ctx.egui_wants_keyboard_input();
        if res.hovered() {
            if self.viewport_wheel_scroll(ctx).abs() > 0.01 {
                self.interrupt_view_transition(ctx);
                self.zoom_viewport(ctx);
            }
            if !typing && !res.dragged() && (pan || orbit) {
                let delta = ctx.input(|i| dv(i.pointer.delta()));
                if delta != DVec2::ZERO {
                    self.interrupt_view_transition(ctx);
                    if pan {
                        self.pan_viewport(delta);
                        self.camera_changed(ctx);
                    } else {
                        let mut pivot = self.assembly.pivot.take();
                        self.navigate(ctx, delta, &mut pivot, None);
                        self.assembly.pivot = pivot;
                    }
                }
            }
        }
        if res.secondary_clicked() {
            self.setting_orbit_focus = false;
        }
        if !res.dragged_by(egui::PointerButton::Primary)
            && self.assembly.placement_drag.take().is_some()
        {
            self.assembly.position_release = ctx.pointer_hover_pos();
        }
        if res.drag_started() {
            self.assembly.dragging = false;
            self.assembly.pivot = None;
        }
        // The drag threshold can put the pointer beyond a thin lid or drawer.
        // Pick the part under the initial press and keep it for the whole drag.
        let pick_at = if res.drag_started_by(egui::PointerButton::Primary) {
            ctx.input(|i| i.pointer.press_origin())
        } else if res.clicked() {
            res.interact_pointer_pos()
        } else {
            None
        };
        if let Some(pos) = pick_at
            && !self.compass_contains(pos)
        {
            self.interrupt_view_transition(ctx);
            let ray = self.doc.camera.ray(dv(pos - rect.min), dv(rect.size()));
            let a = &self.assembly;
            if a.options.positioning && a.picker.is_none() && !self.setting_orbit_focus {
                if !shift && !pan && !orbit {
                    self.start_placement(ray, res.drag_started());
                    ctx.request_repaint();
                }
            } else {
                let sc = a.scene.as_ref().unwrap();
                let hit = a.hit(ray);
                if res.clicked() && a.picker.is_some() {
                    let id = hit.map(|(i, _)| sc.ids[i]);
                    if let Some(id) = id
                        && let Some(p) = &mut self.assembly.picker
                    {
                        p.select(id);
                    }
                    return;
                }
                if res.clicked() && self.setting_orbit_focus {
                    if let Some((_, point)) = hit {
                        self.doc.orbit_focus = Some(point);
                        self.orbit_origin = sidebar::OrbitOrigin::Focused;
                        self.setting_orbit_focus = false;
                        self.camera_changed(ctx);
                    }
                } else if res.clicked()
                    && !a.options.orbit
                    && let Some((i, _)) = hit
                {
                    if a.can_move_lid() && sc.ids[i] == a.draft.part {
                        let a = &mut self.assembly;
                        a.closing = a.position >= a.end();
                        a.playing = !a.playing;
                        ctx.request_repaint();
                        return;
                    }
                    if a.pending(&self.doc.model) {
                        return;
                    }
                    let mode = a.options.mode;
                    self.pick_assembly(sc.ids[i]);
                    if !self.assembly.draft.lid && self.assembly.draft.max_travel() > 0. {
                        self.assembly.options.mode = mode;
                    }
                    self.assembly
                        .refresh(&self.doc.model, &mut self.joinery_geometry);
                    ctx.request_repaint();
                } else if res.drag_started() {
                    self.assembly.dragging = !shift && hit.is_some_and(|(i, _)| a.can_drag_part(i));
                }
            }
        }
        if res.dragged() {
            let targets = self.snap_targets();
            self.interrupt_view_transition(ctx);
            let d = dv(res.drag_delta());
            if !typing && pan {
                self.pan_viewport(d);
                self.camera_changed(ctx);
            } else if let Some(drag) = &mut self.assembly.placement_drag {
                if let Some(pos) = res.interact_pointer_pos()
                    && let Some(candidate) = drag.update(
                        &self.doc,
                        dv(rect.size()),
                        dv(pos - rect.min),
                        targets,
                        self.snap_to_grid,
                    )
                    && candidate != self.assembly.draft
                    && candidate.layout(&self.doc.model).is_ok()
                {
                    let a = &mut self.assembly;
                    if a.draft.lid && (a.lid_saved || a.options.lid_step != 1) {
                        let position = a.position;
                        a.go_lid(1);
                        a.position = position;
                    }
                    a.draft = candidate;
                    a.error = None;
                    a.refresh(&self.doc.model, &mut self.joinery_geometry);
                }
            } else if self.assembly.dragging && !shift && !orbit {
                let a = &mut self.assembly;
                a.playing = false;
                a.position = (a.position
                    + (if a.can_move_lid() { -d.y } else { d.y - d.x }) * a.motion().max_travel()
                        / 230.)
                    .clamp(0., a.end());
            } else {
                let button = if res.dragged_by(egui::PointerButton::Middle) {
                    egui::PointerButton::Middle
                } else {
                    egui::PointerButton::Primary
                };
                // A missed grab in Interact must never rotate the model.
                if self.assembly.options.orbit
                    || orbit
                    || self.general_settings.navigation_pans(Some(button), shift)
                {
                    let mut pivot = self.assembly.pivot.take();
                    self.navigate(ctx, d, &mut pivot, Some(button));
                    self.assembly.pivot = pivot;
                }
            }
            ctx.request_repaint();
        } else if !orbit {
            self.assembly.pivot = None;
        }
    }
}

pub(super) fn pattern_faces(layout: &benchup_core::assembly::Layout) -> Vec<(u64, usize, f64)> {
    let mut faces = vec![];
    for b in &layout.bores {
        let key = (b.part, b.axis, b.center[b.axis]);
        if !faces.contains(&key) {
            faces.push(key);
        }
    }
    faces
}
fn pattern(ui: &egui::Ui, r: Rect, m: &Model, f: &Fitting, index: usize, top: f32) {
    let p = ui.painter_at(r);
    let c = Palette::for_ui(ui);
    p.rect_filled(
        r,
        0,
        if ui.visuals().dark_mode {
            c.paper
        } else {
            Color32::from_rgb(251, 250, 249)
        },
    );
    let Ok(layout) = f.layout(m) else {
        txt(
            &p,
            r.center(),
            Align2::CENTER_CENTER,
            tr!("assembly.invalid"),
            13.,
            c.muted,
        );
        return;
    };
    let faces = pattern_faces(&layout);
    if faces.is_empty() {
        return;
    }
    let index = index.min(faces.len() - 1);
    let names: Vec<_> = faces
        .iter()
        .map(|(id, _, _)| {
            if *id == f.part && f.kind == Kind::Hinge {
                tr!("assembly.inside")
            } else {
                m.objects[id].name.as_str()
            }
        })
        .collect();
    let (id, axis, value) = faces[index];
    let Some(b) = f.bounds(m, id) else { return };
    let u = if axis == 0 { 1 } else { 0 };
    let (w, h) = (b.hi[u] - b.lo[u], b.hi.z - b.lo.z);
    let space = Rect::from_min_max(pos2(r.left() + 84., top + 65.), r.max - vec2(84., 78.));
    let scale = (space.width() / w as f32).min(space.height() / h as f32);
    if !scale.is_finite() || scale <= 0. {
        return;
    }
    let board = Rect::from_center_size(space.center(), vec2(w as f32, h as f32) * scale);
    panel(
        &p,
        board,
        Color32::from_rgb(235, 197, 146),
        Color32::from_rgb(145, 110, 65),
        1,
    );
    for i in 1..(board.width() / 10.) as i32 {
        p.vline(
            board.left() + i as f32 * 10.,
            board.y_range(),
            Stroke::new(1., Color32::from_black_alpha(9)),
        );
    }
    let pen = Stroke::new(1., c.muted);
    p.extend(egui::Shape::dashed_line(
        &[board.center_top(), board.center_bottom()],
        Stroke::new(1., Color32::from_black_alpha(92)),
        4.,
        4.,
    ));
    let mut centers = vec![];
    for hole in layout
        .bores
        .iter()
        .filter(|v| v.part == id && v.axis == axis && v.center[axis] == value)
    {
        let x = hole.center[u] - b.lo[u];
        let z = if f.front == Fitting::BOTTOM && f.horizontal_mount() {
            hole.center.z - b.lo.z
        } else {
            b.hi.z - hole.center.z
        };
        let pt = board.min + vec2(x as f32, z as f32) * scale;
        let radius = (hole.diameter as f32 * scale * 0.0005).max(2.);
        p.circle(
            pt,
            radius,
            Color32::from_rgb(250, 249, 246),
            Stroke::new(1.4, c.accent),
        );
        let cross = Stroke::new(1., Color32::from_black_alpha(131));
        for dir in [Vec2::X, Vec2::Y] {
            p.line_segment([pt - dir * (radius + 4.), pt + dir * (radius + 4.)], cross);
        }
        let detail = format!(
            "Ø{} × {}",
            hole.diameter,
            hole.depth
                .map_or_else(|| tr!("drill.through").into(), |v| v.to_string())
        );
        if ui.rect_contains_pointer(Rect::from_center_size(pt, Vec2::splat((radius + 4.) * 2.))) {
            tag(
                &p,
                pt + vec2(30., radius + 23.),
                &format!("{detail} · {:.1}, {:.1} mm", x * 1000., z * 1000.),
                &c,
                false,
            );
        }
        centers.push((pt, radius, detail));
    }
    centers.sort_by(|(a, x, _), (b, y, _)| {
        y.total_cmp(x)
            .then(a.y.total_cmp(&b.y))
            .then(a.x.total_cmp(&b.x))
    });
    let Some((pt, radius, detail)) = centers.first() else {
        return;
    };
    if f.kind == Kind::Pull {
        let x = pt.x;
        let y = board.top() - 21.;
        for (a, b) in [
            (pos2(board.left(), board.top()), pos2(board.left(), y - 5.)),
            (pos2(board.left(), y), pos2(x, y)),
            (pos2(x, y - 5.), *pt),
            (
                pos2(board.left() - 25., board.top()),
                pos2(board.left(), board.top()),
            ),
            (
                pos2(board.left() - 20., board.top()),
                pos2(board.left() - 20., pt.y),
            ),
            (pos2(board.left() - 25., pt.y), *pt),
        ] {
            p.line_segment([a, b], pen);
        }
        txt(
            &p,
            pos2((x + board.left()) * 0.5, y - 12.),
            Align2::CENTER_CENTER,
            format!("{:.1}", (x - board.left()) / scale * 1000.),
            13.,
            c.ink,
        );
        txt(
            &p,
            pos2(board.left() - 27., (board.top() + pt.y) * 0.5),
            Align2::RIGHT_CENTER,
            format!("{:.1}", (pt.y - board.top()) / scale * 1000.),
            13.,
            c.ink,
        );
        if let Some((end, _, _)) = centers.get(1) {
            p.extend(egui::Shape::dashed_line(
                &[*pt, *end],
                Stroke::new(1., Color32::from_black_alpha(95)),
                4.,
                4.,
            ));
            let off = if f.vertical {
                vec2(if pt.x > board.center().x { -27. } else { 27. }, 0.)
            } else {
                vec2(0., if pt.y > board.center().y { -14. } else { 14. })
            };
            txt(
                &p,
                pt.lerp(*end, 0.5) + off,
                Align2::CENTER_CENTER,
                format!("{}", f.spacing),
                13.,
                Color32::from_rgb(68, 42, 31),
            );
        }
        for (i, (point, _, _)) in centers.iter().enumerate() {
            let at = *point
                + vec2(
                    0.,
                    if point.y >= board.center().y {
                        -27.
                    } else {
                        27.
                    },
                );
            p.circle_filled(at, 10., Color32::from_rgb(68, 42, 31));
            txt(&p, at, Align2::CENTER_CENTER, i + 1, 11.5, Color32::WHITE);
        }
        txt(
            &p,
            board.center_bottom() + vec2(0., 24.),
            Align2::CENTER_CENTER,
            format!("{} · {:.0} × {:.0} mm", names[index], w * 1000., h * 1000.),
            14.,
            c.ink,
        );
        txt(
            &p,
            board.center_bottom() + vec2(0., 46.),
            Align2::CENTER_CENTER,
            format!("{} · {detail}", tr!("assembly.holes", centers.len())),
            12.,
            c.muted,
        );
        return;
    }
    let right = pt.x > board.center().x;
    let edge = if right { board.right() } else { board.left() };
    let dir = if right { -1. } else { 1. };
    let y = board.top() - 24.;
    p.add(egui::Shape::line(
        vec![
            pos2(edge, board.top()),
            pos2(edge, y - 6.),
            pos2(edge, y),
            pos2(pt.x, y),
            pos2(pt.x, y - 6.),
            *pt,
        ],
        pen,
    ));
    txt(
        &p,
        pos2((edge + pt.x) / 2., y - 14.),
        Align2::CENTER_CENTER,
        format!("{:.0}", (pt.x - edge).abs() / scale * 1000.),
        13.,
        c.ink,
    );
    let end = *pt + vec2(dir * 85., -34.);
    p.line_segment([*pt + vec2(dir * radius * 0.72, -radius * 0.3), end], pen);
    txt(
        &p,
        end + vec2(dir * 8., 0.),
        if right {
            Align2::RIGHT_CENTER
        } else {
            Align2::LEFT_CENTER
        },
        detail,
        13.,
        Color32::from_rgb(48, 39, 32),
    );
    let last = centers
        .iter()
        .rev()
        .find(|(_, v, _)| v == radius)
        .unwrap()
        .0;
    for (hole, from) in [(*pt, board.top()), (last, board.bottom())] {
        let x = edge - dir * 28.;
        p.add(egui::Shape::line(
            vec![
                hole,
                pos2(x - dir * 5., hole.y),
                pos2(x, hole.y),
                pos2(x, from),
                pos2(x - dir * 5., from),
                pos2(edge, from),
            ],
            pen,
        ));
        txt(
            &p,
            pos2(x - dir * 19., (hole.y + from) * 0.5),
            Align2::CENTER_CENTER,
            format!("{:.0}", (hole.y - from).abs() / scale * 1000.),
            13.,
            c.ink,
        );
    }
    txt(
        &p,
        board.center_bottom() + vec2(0., 24.),
        Align2::CENTER_CENTER,
        format!("{} · {:.0} × {:.0} mm", names[index], w * 1000., h * 1000.),
        14.,
        c.ink,
    );
    if f.kind == Kind::Hinge && id == f.part {
        txt(
            &p,
            board.center_bottom() + vec2(0., 46.),
            Align2::CENTER_CENTER,
            if f.right {
                tr!("assembly.rightedge")
            } else {
                tr!("assembly.leftedge")
            },
            12.,
            c.muted,
        );
    }
}

fn lid_pattern(ui: &egui::Ui, r: Rect, m: &Model, f: &Fitting, index: usize, top: f32) {
    let c = Palette::for_ui(ui);
    let p = ui.painter_at(r);
    p.rect_filled(r, 0, crate::color_theme::Surfaces::for_ui(ui).report);
    let index = index.min(1);
    let Some(id) = (if index == 0 { Some(f.part) } else { f.support }) else {
        return;
    };
    let Some(b) = f.bounds(m, id) else { return };
    let Ok(layout) = f.layout(m) else { return };
    let w = (b.hi.x - b.lo.x) as f32;
    let h = (b.hi.y - b.lo.y) as f32;
    let area = Rect::from_min_max(pos2(r.left() + 53., top + 88.), r.max - vec2(53., 78.));
    let k = (area.width() / w).min(area.height() / h);
    if k <= 0. || !k.is_finite() {
        return;
    }
    let board = Rect::from_center_size(area.center(), vec2(w, h) * k);
    let face = if index == 0 {
        tr!("assembly.lid_under")
    } else {
        tr!("assembly.lid_top")
    };
    txt(
        &p,
        board.center_top() - vec2(0., 61.),
        Align2::CENTER_CENTER,
        face,
        16.,
        c.ink,
    );
    let wood = Color32::from_rgb(183, 132, 82);
    panel(&p, board, wood.gamma_multiply(0.22), wood, 2);
    p.hline(board.x_range(), board.top(), Stroke::new(2., c.accent));
    let pen = Stroke::new(1., c.muted);
    p.hline(board.x_range(), board.top() - 15., pen);
    for x in [board.left(), board.right()] {
        p.vline(x, board.top() - 20.0..=board.top(), pen);
    }
    let pos = |x: f64, y: f64| board.min + vec2((x - b.lo.x) as f32, (b.hi.y - y) as f32) * k;
    if let Some(body) = f.bounds(m, f.part) {
        for x in f.lid_centers(body) {
            let at = pos(x, body.hi.y - 0.006);
            let center = pos2(at.x, board.top());
            p.vline(at.x, center.y - 20.0..=center.y, pen);
            txt(
                &p,
                center - vec2(0., 29.),
                Align2::CENTER_CENTER,
                format!("{:.0}", (x - b.lo.x) * 1000.),
                11.5,
                c.ink,
            );
            panel(
                &p,
                Rect::from_center_size(at, vec2(f.size() as f32 * 0.001, 0.011) * k),
                c.accent.gamma_multiply(0.12),
                c.accent,
                2,
            );
        }
    }
    for bore in layout.bores.iter().filter(|b| b.part == id) {
        let at = pos(bore.center.x, bore.center.y);
        p.circle(at, (0.001 * k).max(3.), c.paper, Stroke::new(1.5, c.accent));
        if ui.rect_contains_pointer(Rect::from_center_size(at, Vec2::splat(13.))) {
            tag(
                &p,
                at + vec2(0., 30.),
                &format!(
                    "{:.1}, {:.1} mm",
                    (bore.center.x - b.lo.x) * 1000.,
                    (b.hi.y - bore.center.y) * 1000.
                ),
                &c,
                false,
            )
        }
    }
    txt(
        &p,
        board.left_center() - vec2(10., 0.),
        Align2::RIGHT_CENTER,
        format!("{:.0}", h * 1000.),
        12.,
        c.muted,
    );
    txt(
        &p,
        board.center_bottom() + vec2(0., 18.),
        Align2::CENTER_CENTER,
        format!("{:.0} mm", w * 1000.),
        12.,
        c.muted,
    );
    txt(
        &p,
        board.center_bottom() + vec2(0., 43.),
        Align2::CENTER_CENTER,
        format!("{} · Ø 2 × 8 mm", tr!("assembly.holes", f.count * 2)),
        13.,
        c.ink,
    );
}

fn callout(
    ui: &mut egui::Ui,
    r: Rect,
    target: Pos2,
    at: Pos2,
    label: &str,
    selected: bool,
    id: u8,
) -> egui::Response {
    let c = Palette::for_ui(ui);
    let p = ui.painter_at(r);
    let col = if selected { c.accent } else { c.ink };
    let text = p.layout_no_wrap(label.into(), FontId::proportional(12.), col);
    let size = vec2((text.size().x + 40.).min(r.width() - 8.), 33.);
    let center = pos2(
        at.x.clamp(r.left() + size.x * 0.5 + 3., r.right() - size.x * 0.5 - 3.),
        at.y.clamp(r.top() + 57., r.bottom() - 55.),
    );
    let rect = Rect::from_center_size(center, size);
    let result = ui
        .interact(
            rect,
            ui.make_persistent_id(("panel_pin", id)),
            Sense::click(),
        )
        .accessible_name(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    p.line_segment(
        [target, center],
        Stroke::new(2.8, Color32::BLACK.gamma_multiply(0.4)),
    );
    p.line_segment([target, center], Stroke::new(1.3, col));
    p.circle(target, 5., col, Stroke::new(1.4, Color32::WHITE));
    panel(
        &p,
        rect,
        c.surface,
        if selected || result.hovered() {
            c.accent
        } else {
            c.border
        },
        8,
    );
    let q = rect.left_center() + vec2(15., 0.);
    p.circle(
        q,
        7.,
        if selected {
            c.accent
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(1., if selected { c.accent } else { c.border }),
    );
    if selected {
        p.add(egui::Shape::line(
            vec![q + vec2(-3., 0.), q + vec2(-1., 2.), q + vec2(3., -2.)],
            Stroke::new(1.3, c.surface),
        ));
    }
    p.with_clip_rect(rect).galley(
        rect.left_center() + vec2(27., -text.size().y * 0.5),
        text,
        col,
    );
    result
}
fn panel_targets(
    ui: &mut egui::Ui,
    r: Rect,
    view: &benchup_core::CameraView,
    p: &mut controls::panels::Picker,
) {
    let mut selected = None;
    let c = Palette::for_ui(ui);
    tag(
        &ui.painter_at(r),
        r.center_top() + vec2(0., 67.),
        tr!("assembly.hidden_lid"),
        &c,
        false,
    );
    for w in &p.walls {
        let Some(pt) = view.project(w.anchor) else {
            continue;
        };
        let point = r.min + vec2(pt.x as f32, pt.y as f32);
        let delta = point - r.center();
        let dir = if delta.length() > 1. {
            delta.normalized()
        } else {
            Vec2::Y
        };
        let at = point + dir * (r.width() * 0.22).clamp(75., 176.);
        let res = callout(
            ui,
            r,
            point,
            at,
            controls::lid::edge_name(w.edge),
            p.selected == Some(w.id),
            w.edge,
        );
        if res.hovered() {
            p.hover = Some(w.id);
        }
        if res.clicked() {
            selected = Some(w.id);
        }
    }
    if let Some(id) = selected {
        p.select(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use benchup_core::Ray;

    #[test]
    fn empty_assembly_matches_shaping_grid_and_axes() {
        use crate::test_ui::ContextExt;

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(900., 700.));
        for (grid, fade) in [(true, true), (true, false), (false, true)] {
            app.doc.display.grid = grid;
            app.doc.display.grid_fade_beyond_model = fade;
            app.switch_main_section(MainSection::Shaping, &ctx);
            let _ = ctx.run_test_ui(Default::default(), |ui| app.paint_scene(ui, rect));
            let expected = app.scene_cache.retained_vertex_bytes().to_vec();
            assert!(!expected.is_empty());

            app.switch_main_section(MainSection::Assembly, &ctx);
            let _ = ctx.run_test_ui(Default::default(), |ui| {
                let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                app.assembly_body(ui, &response);
            });
            let actual = app.assembly.boards.cache.retained_vertex_bytes();
            assert!(actual == expected, "grid={grid}, fade={fade}");
        }
    }

    #[test]
    fn position_snap_uses_the_mounting_center_edges_other_hardware_and_menu_preferences() {
        use benchup_core::inference::{MoveSnapCache, SnapTargets};
        let mut doc =
            crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
                .unwrap();
        doc.camera
            .set_standard_view(benchup_core::StandardView::Top);
        doc.camera.projection = benchup_core::Projection::Parallel;
        doc.camera.distance = 0.4;
        doc.snap_to_axes = false;
        doc.snap_to_geometry = true;
        let mut f = Fitting {
            part: 346,
            ..Default::default()
        };
        f.set_product(Kind::Pull, false);
        f.front = Fitting::TOP;
        let b = f.bounds(&doc.model, f.part).unwrap();
        let origin = f.frame() * DVec3::new(b.center().x, b.lo.y, b.center().z);
        doc.camera.target = origin;
        let active = doc.model.set_fitting(None, Some(f.clone())).unwrap();
        let mut other = f.clone();
        other.handle_position = Some([HandleAxis::Center(42.), HandleAxis::Center(44.)]);
        doc.model.set_fitting(None, Some(other)).unwrap();
        let guide = origin + DVec3::new(-0.047, -0.033, 0.);
        doc.model.add_guide(guide, None).unwrap();
        let start = origin + DVec3::new(0.035, -0.045, 0.);
        doc.model
            .add_dimension(start, start + DVec3::X * 0.025, DVec3::Y * 0.02)
            .unwrap();
        let boards = boards_without_fitting(&doc.model, Some(active)).unwrap();
        let mut drag = PlacementDrag {
            origin,
            anchor: origin + DVec3::new(0.02, 0., 0.032),
            normal: DVec3::Z,
            axes: f.frame(),
            bounds: b,
            center: b.center(),
            cache: Box::new(MoveSnapCache::for_assembly(
                &boards,
                active,
                f.part,
                DMat4::IDENTITY,
            )),
            target: None,
            guides: vec![],
            original: f,
        };
        let size = DVec2::splat(900.);
        doc.display.grid_auto_size = false;
        doc.display.grid_spacing = 0.01;
        let mut at = |dx: f64, dy: f64, targets, grid| {
            let cursor = doc
                .camera
                .project(drag.anchor + DVec3::new(dx, dy, 0.) * 0.001, size)
                .unwrap();
            let candidate = drag.update(&doc, size, cursor, targets, grid).unwrap();
            let displacement = candidate.handle_displacement(b);
            (
                drag.target.map(|s| s.kind),
                displacement.map(|v| (v * 100.).round() / 100.),
            )
        };
        let targets = SnapTargets::default();
        assert_eq!(
            at(2., 1., targets, false),
            (Some(Inference::FaceCenter), [0., 0.])
        );
        let off = SnapTargets {
            edges: false,
            face_centers: false,
            faces: false,
            ..targets
        };
        assert_eq!(at(1., 1., off, false), (None, [1., 1.]));
        assert_eq!(
            at(41., 43., targets, false),
            (Some(Inference::FaceCenter), [42., 44.])
        );
        assert_eq!(
            at(
                -46.,
                -32.,
                SnapTargets {
                    guides: true,
                    ..off
                },
                false
            ),
            (Some(Inference::GuidePoint), [-47., -33.])
        );
        assert_eq!(
            at(
                36.,
                -44.,
                SnapTargets {
                    measurements: true,
                    ..off
                },
                false
            ),
            (Some(Inference::GuidePoint), [35., -45.])
        );
        let edge = (b.hi.z - b.center().z) * 1000.;
        assert_eq!(
            at(1., edge - 1., targets, false),
            (Some(Inference::Midpoint), [0., (edge - 6.).round()])
        );
        assert_eq!(
            at(30., edge - 1., targets, false).0,
            Some(Inference::OnEdge)
        );
        assert_eq!(at(24., 17., off, true).1, [20., 20.]);
    }

    #[test]
    fn position_picks_the_exposed_handle_on_an_open_lid_and_respects_pending_edits() {
        let mut m =
            crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
                .unwrap()
                .model;
        let mut a = State::default();
        assert!(a.begin_lid(&m, 346, false));
        let hinge = m.set_fitting(None, Some(a.draft.clone())).unwrap();
        let mut pull = Fitting {
            part: 346,
            ..Default::default()
        };
        pull.set_product(Kind::Pull, false);
        pull.front = Fitting::TOP;
        let center = pull.frame() * pull.layout(&m).unwrap().metal.last().unwrap().1.center();
        let handle = m.set_fitting(None, Some(pull)).unwrap();
        a.active = Some(hinge);
        a.draft = m.fittings[&hinge].clone();
        a.reset();
        a.refresh(&m, &mut joinery::GeometryCache::default());
        for angle in [0., 60.] {
            a.position = angle;
            let pose = a.pose();
            let ray = |dir: DVec3| Ray {
                origin: pose.transform_point3(center - dir * 0.1),
                direction: pose.transform_vector3(dir),
            };
            assert_eq!(a.hardware_hit(&m, ray(-DVec3::Z)).unwrap().0, handle);
            assert!(a.hardware_hit(&m, ray(DVec3::Z)).is_none());
            a.editing = true;
            assert!(a.hardware_hit(&m, ray(-DVec3::Z)).is_none());
            a.editing = false;
        }
    }
}
