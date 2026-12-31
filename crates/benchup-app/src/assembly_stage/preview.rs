//! The wizard keeps the evaluated project and the editable fitting in separate
//! GPU buffers. Orbiting changes only camera uniforms. Dimensions rebuild only
//! the small fitting, its travel ribbon and the drill validation data.
use super::*;
use benchup_core::{CameraView, Ray};
use cnc_view::{Finish, PreviewLayer};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::app::assembly_stage) struct View {
    angles: Option<[f64; 2]>,
    zoom: f64,
}
impl Default for View {
    fn default() -> Self {
        Self {
            angles: None,
            zoom: 1.,
        }
    }
}

#[derive(Clone)]
struct Boards {
    ids: Vec<u64>,
    mesh: Arc<cnc_view::Assembly>,
    hidden: Option<u64>,
}
impl Boards {
    fn build(
        m: &Model,
        hidden: Option<u64>,
        catalog: Option<&surface_appearance::Catalog>,
    ) -> Self {
        let (mut ids, mut parts, _) = Scene::boards(m, &BTreeSet::new());
        if let Some(i) = ids.iter().position(|id| Some(*id) == hidden) {
            ids.remove(i);
            parts.remove(i);
        }
        Self {
            ids,
            mesh: cnc_view::Assembly::build_with_surfaces(m, &parts, &[], catalog),
            hidden,
        }
    }
    fn for_edit(
        stock: &Model,
        finished: &Model,
        owner: Option<u64>,
        hidden: Option<u64>,
        catalog: Option<&surface_appearance::Catalog>,
    ) -> Self {
        // Never bake the previous drilling pattern into a movable preview.
        // Re-evaluate once on entry, not on orbit, part hover or slider ticks.
        if let Some(model) = boards_without_fitting(stock, owner) {
            return Self::build(&model, hidden, catalog);
        }
        Self::build(finished, hidden, catalog)
    }
    fn pick(&self, ray: Ray) -> Option<u64> {
        let ray = Ray {
            origin: self.mesh.point(ray.origin),
            direction: ray.direction,
        };
        self.mesh.pick(ray).map(|i| self.ids[i])
    }
}

#[derive(Clone)]
struct Draft {
    key: Fitting,
    mesh: Option<Arc<cnc_view::Assembly>>,
    bounds: Option<Bounds>,
    holes: Vec<(DVec3, f64)>,
    invalid: bool,
    end: Option<DVec3>,
}
impl Draft {
    fn build(m: &Model, f: &Fitting) -> Self {
        let frame = f.frame();
        let bounds = f.bounds(m, f.part);
        let mut out = Self {
            key: f.clone(),
            mesh: None,
            bounds,
            holes: vec![],
            invalid: false,
            end: None,
        };
        let Ok(layout) = f.layout(m) else {
            out.invalid = true;
            return out;
        };
        let mut geometry = Geometry::default();
        for (_, b) in layout.metal {
            geometry
                .hardware
                .push((b.corners().map(|v| frame * v), Scene::finish(f), None));
        }
        if f.drill {
            let owners: Vec<_> = f.parts().map(|id| (id, f.bounds(m, id))).collect();
            for hole in layout.bores {
                let point = frame * hole.center;
                let radius = hole.diameter * 0.0005;
                // A fast bounds check for feedback while dragging. Exact face
                // containment and drill validation remain in Model::set_fitting.
                let owner = owners.iter().find(|v| v.0 == hole.part).and_then(|v| v.1);
                if owner.is_none_or(|b| {
                    (0..3).any(|axis| {
                        let margin = if axis == hole.axis { 0. } else { radius };
                        hole.center[axis] < b.lo[axis] + margin - 1e-6
                            || hole.center[axis] > b.hi[axis] - margin + 1e-6
                    })
                }) {
                    out.invalid = true;
                }
                out.holes.push((point, radius));
            }
        }
        let path = if f.max_travel() > 0.
            && let Some(b) = bounds
        {
            Scene::travel_path(f, b, f.limit)
        } else {
            vec![]
        };
        out.end = path.last().map(|pair| pair[1]);
        out.mesh = Some(cnc_view::Assembly::build(m, &[geometry], &path));
        out
    }
}

#[derive(Default, Clone)]
pub(in crate::app::assembly_stage) struct Preview {
    product: Option<(Fitting, Arc<cnc_view::Assembly>)>,
    boards: Option<Boards>,
    draft: Option<Draft>,
    // A pan points into this model only and must never transfer to another project.
    pan: DVec3,
    product_pan: DVec3,
    pub(super) hovered: Option<u64>,
    pub(super) reveal: Option<u64>,
}

struct Canvas {
    rect: Rect,
    art: Rect,
    view: CameraView,
    painter: egui::Painter,
    pointer: Option<Ray>,
    clicked: bool,
}
impl Canvas {
    fn show(
        ui: &mut egui::Ui,
        settings: &settings::GeneralSettings,
        pref: &mut View,
        pan: &mut DVec3,
        center: DVec3,
        radius: f64,
        height: f32,
        caption: &str,
        product: bool,
    ) -> Self {
        let c = Palette::for_ui(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let painter = ui.painter_at(rect);
        panel(&painter, rect, Surfaces::for_ui(ui).report, c.border, 10);
        let fit = Rect::from_center_size(rect.right_top() + vec2(-21., 21.), Vec2::splat(28.));
        let show_fit = !product || *pref != View::default() || *pan != DVec3::ZERO;
        let reset = show_fit && {
            let button = ui
                .interact(fit, ui.scope_id().with("fit_preview"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tr!("app.fit_model_to_view"));
            if button.hovered() {
                painter.rect_filled(fit, 6, c.hovered);
            }
            icons::line_icon(&painter, fit.center(), "fit", c.muted);
            button.clicked()
        };
        let art = Rect::from_min_max(rect.min + vec2(4., 37.), rect.max - vec2(4., 61.));
        let response = ui.interact(
            art,
            ui.scope_id().with("orbit_preview"),
            Sense::click_and_drag(),
        );
        let size = dv(art.size());
        if reset || response.double_clicked() {
            *pref = View::default();
            *pan = DVec3::ZERO;
        }
        let mut cam = cnc_view::camera(pref.angles, size);
        pref.zoom = pref.zoom.clamp(0.3, 12.);
        cam.distance /= pref.zoom;
        cam.target = *pan;
        if response.dragged() {
            let delta = dv(response.drag_delta());
            if ui.input(|i| i.modifiers.shift) || response.dragged_by(egui::PointerButton::Middle) {
                cam.pan(delta * settings.mouse_pan_speed(), size.y);
            } else {
                cam.orbit(delta * 1.7 * settings.mouse_orbit_speed());
                pref.angles = Some([cam.yaw, cam.pitch]);
            }
        }
        if let Some(at) = response.hover_pos() {
            let scroll = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
            if scroll != 0. {
                let movement = f64::from(scroll) * settings.mouse_zoom_speed();
                let zoom = (pref.zoom * (movement * 0.002).exp()).clamp(0.3, 12.);
                cam.zoom((zoom / pref.zoom).ln() / 0.002, dv(at - art.min), size);
                pref.zoom = zoom;
            }
        }
        *pan = cam.target;
        cam.target = center + cam.target * radius;
        cam.distance *= radius;
        let depth = radius * 3. + pan.length() * radius;
        let view = cam.view_with_clip_planes(size, cam.distance - depth, cam.distance + depth);
        let pointer = response
            .hover_pos()
            .filter(|_| !response.dragged())
            .map(|pos| view.ray(dv(pos - art.min)));
        let clicked = response.clicked() && !response.double_clicked();
        let cursor = if response.dragged() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        };
        response.on_hover_and_drag_cursor(cursor);
        let top = painter.with_clip_rect(painter.clip_rect().intersect(Rect::from_min_max(
            rect.min,
            if show_fit {
                fit.left_bottom()
            } else {
                fit.right_bottom()
            },
        )));
        txt(
            &top,
            rect.left_top() + vec2(12., 21.),
            Align2::LEFT_CENTER,
            caption,
            12.,
            c.ink,
        );
        Self {
            rect,
            art,
            view,
            painter,
            pointer,
            clicked,
        }
    }
    fn project(&self, v: DVec3) -> Option<Pos2> {
        self.view
            .project(v)
            .map(|p| self.art.min + vec2(p.x as f32, p.y as f32))
    }
    fn footer(&self, ui: &egui::Ui, summary: &str, warning: bool) {
        let c = Palette::for_ui(ui);
        let rect = self.rect;
        let line = |y: f32, text: &str, size: f32, color: Color32| {
            let mut job = egui::text::LayoutJob::simple(
                text.to_owned(),
                FontId::proportional(size),
                color,
                rect.width() - 16.,
            );
            job.wrap.max_rows = 1;
            let galley = self.painter.layout_job(job);
            self.painter.galley(
                rect.center_bottom() - vec2(0., y) - galley.size() * 0.5,
                galley,
                color,
            );
        };
        line(43., summary, 12., if warning { c.accent } else { c.ink });
        line(17., tr!("assembly.orbit_hint"), 10.5, c.muted);
    }
}

impl Preview {
    pub(super) fn product(
        &mut self,
        ui: &mut egui::Ui,
        m: &Model,
        f: &Fitting,
        currency: &str,
        pref: &mut View,
        settings: &settings::GeneralSettings,
    ) {
        if self.product.as_ref().is_none_or(|(key, _)| key != f) {
            self.product = Some((f.clone(), product_mesh(m, f)));
        }
        let mesh = &self.product.as_ref().unwrap().1;
        let (title, detail) = product(f);
        let canvas = Canvas::show(
            ui,
            settings,
            pref,
            &mut self.product_pan,
            mesh.center,
            mesh.radius * 0.88,
            286.,
            title,
            true,
        );
        mesh.paint_preview(ui, canvas.art, &canvas.view, None, PreviewLayer::Product);
        canvas.footer(
            ui,
            &format!("{} · {}", detail, cost(currency, f.unit_price)),
            false,
        );
    }

    pub(super) fn placement(
        &mut self,
        ui: &mut egui::Ui,
        m: &Model,
        finished: &Model,
        catalog: Option<&surface_appearance::Catalog>,
        owner: Option<u64>,
        f: &Fitting,
        pref: &mut View,
        settings: &settings::GeneralSettings,
        parts: bool,
        hidden: Option<u64>,
        highlighted: Option<u64>,
        eligible: impl Fn(u64) -> bool,
        caption: &str,
        currency: &str,
    ) -> Option<u64> {
        if self.boards.as_ref().is_none_or(|v| v.hidden != hidden) {
            self.boards = Some(Boards::for_edit(m, finished, owner, hidden, catalog));
            self.pan = DVec3::ZERO;
        }
        let boards = self.boards.as_ref().unwrap();
        if self.draft.as_ref().is_none_or(|v| v.key != *f) {
            self.draft = Some(Draft::build(m, f));
        }
        let draft = self.draft.as_ref().unwrap();
        let mesh = &boards.mesh;
        let c = Palette::for_ui(ui);
        if mesh.is_empty() {
            ui.text_weak(tr!("screenshot_dialog.preview_unavailable"));
            return None;
        }
        let mut radius = mesh.radius.max(0.001);
        let mut center = mesh.center;
        // Fit even an outlying handle or travel endpoint without changing the
        // user's orbit, pan or zoom when a placement parameter changes.
        if !parts {
            for point in draft.end.into_iter().chain(
                draft
                    .mesh
                    .iter()
                    .filter_map(|gpu| gpu.posed_bounds(DMat4::IDENTITY, None, false))
                    .flat_map(|(lo, hi)| Bounds { lo, hi }.corners()),
            ) {
                let v = point - center;
                let excess = (v.length() - radius).max(0.) * 0.5;
                center += v.normalize_or_zero() * excess;
                radius += excess;
            }
        }
        let canvas = Canvas::show(
            ui,
            settings,
            pref,
            &mut self.pan,
            center,
            radius,
            if parts {
                354.
            } else if f.kind == Pull {
                300.
            } else {
                248.
            },
            caption,
            false,
        );
        let pick = if parts {
            canvas
                .pointer
                .and_then(|ray| boards.pick(ray))
                .filter(|&id| eligible(id))
        } else {
            None
        };
        if self.hovered != pick {
            self.hovered = pick;
            self.reveal = pick;
            // Wide dialogs draw the list first. Repaint even if the cursor stops.
            ui.ctx().request_repaint();
        }
        let selected = pick.or(highlighted);
        let tint = selected
            .filter(|_| parts)
            .and_then(|part| boards.ids.iter().position(|&id| id == part));
        mesh.paint_preview(ui, canvas.art, &canvas.view, tint, PreviewLayer::Boards);
        let p = ui.painter_at(canvas.art);
        // The four points describe the cabinet datum, including when the
        // selected side is behind the model or the fitting is not valid yet.
        if !parts && let Some(b) = draft.bounds {
            let side_y = if f.lid { b.hi.y } else { b.lo.y };
            let at = |x, z| canvas.project(f.frame() * DVec3::new(x, side_y, z));
            if let (Some(l), Some(r), Some(t), Some(u)) = (
                at(b.lo.x, b.lo.z),
                at(b.hi.x, b.lo.z),
                at(b.hi.x, b.hi.z),
                at(b.lo.x, b.hi.z),
            ) {
                p.add(egui::Shape::convex_polygon(
                    vec![l, r, t, u],
                    c.accent.gamma_multiply(0.20),
                    Stroke::new(1.6, c.accent),
                ));
                let mid = l.lerp(r, 0.5);
                let normal = f.frame().y_axis * if f.lid { 1. } else { -1. };
                if let Some(out) = canvas
                    .project(f.frame() * DVec3::new(b.center().x, side_y, b.lo.z) + normal * radius)
                {
                    let d = (out - mid).normalized();
                    if d.length_sq() > 0. {
                        p.arrow(mid, d * 22., Stroke::new(2., c.accent));
                    }
                }
            }
        }
        if let Some(metal) = &draft.mesh {
            metal.paint_preview(ui, canvas.art, &canvas.view, None, PreviewLayer::Fitting);
        }
        let summary = if parts {
            match selected {
                Some(id) if hidden.is_some() && Some(id) == f.support => {
                    panels::panel_name(f.front).to_owned()
                }
                Some(id) => name(m, id).to_owned(),
                None => tr!("assembly.complete_parts").to_owned(),
            }
        } else {
            let count = format!(
                "{} · {}",
                name(m, f.part),
                tr!("assembly.holes", draft.holes.len())
            );
            let travel = if f.max_travel() > 0. {
                format!(" · {}{}", f.limit, unit(f))
            } else {
                String::new()
            };
            format!("{}{} · {}", count, travel, cost(currency, f.cost()))
        };
        canvas.footer(ui, &summary, !parts && draft.invalid);
        if !parts && draft.invalid {
            notice(ui, true, tr!("assembly.preview_invalid"));
        }
        pick.filter(|_| canvas.clicked)
    }
}

// Standalone product samples in millimetres, before there is a mounting face.
// After part selection, only the authoritative fitting layout is drawn.
fn product_mesh(m: &Model, f: &Fitting) -> Arc<cnc_view::Assembly> {
    let mut geo = Geometry::default();
    let metal = Scene::finish(f);
    let mut block = |center: DVec3, size: DVec3, rot: DMat3, material: Finish| {
        let half = size * 0.5;
        let b = Bounds {
            lo: -half,
            hi: half,
        };
        geo.hardware.push((
            b.corners().map(|v| (center + rot * v) * 0.001),
            material,
            None,
        ));
    };
    let v = DVec3::new;
    let axis = DMat3::IDENTITY;
    let size = f.size();
    match f.kind {
        Pull if f.knob => {
            block(v(0., 0., 8.), v(10., 10., 16.), axis, metal);
            block(v(0., 0., 21.), v(size, size, 10.), axis, metal);
        }
        Pull => {
            let reach = if f.alternate { 24. } else { 32. };
            let over = if f.alternate { 24. } else { 12. };
            for s in [-0.5, 0.5] {
                block(
                    v(s * f.spacing, 0., reach * 0.5),
                    v(12., 12., reach),
                    axis,
                    metal,
                );
                block(v(s * f.spacing, 0., 1.), v(15., 15., 2.), axis, metal);
            }
            block(v(0., 0., reach), v(f.spacing + over, 12., 10.), axis, metal);
        }
        Hinge if f.lid => {
            for rot in [axis, DMat3::from_rotation_x(-std::f64::consts::FRAC_PI_2)] {
                block(rot * v(0., -6., 0.), v(size, 10., 1.4), rot, metal);
                for s in [-1., 1.] {
                    block(
                        rot * v(s * (size * 0.5 - 6.), -6., 0.),
                        v(2., 2., 1.6),
                        rot,
                        Finish::Black,
                    );
                }
            }
            for i in -2..=2 {
                block(v(f64::from(i) * 6., 0., 0.), v(5.8, 4., 4.), axis, metal);
            }
        }
        Hinge => {
            let rot = DMat3::from_rotation_z((size - 90.).to_radians());
            block(v(-19., 0., 0.), v(38., 6., 54.), axis, metal);
            block(v(-15., -5., 0.), v(28., 6., 26.), axis, Finish::Black);
            block(rot * v(26., 0., 0.), v(52., 12., 42.), rot, metal);
            block(rot * v(17., -7., 0.), v(57., 8., 15.), rot, metal);
            for s in [-1., 1.] {
                block(v(-23., -3., s * 22.), v(4., 2., 4.), axis, Finish::Black);
                block(
                    rot * v(36., -6., s * 16.),
                    v(5., 2., 5.),
                    rot,
                    Finish::Black,
                );
            }
        }
        Slide => {
            for side in [-1., 1.] {
                let y = side * size * 0.12;
                block(v(0., y, 0.), v(size, 6., 32.), axis, metal);
                block(v(0., y - 4., 0.), v(size, 4., 22.), axis, Finish::Black);
                block(
                    v(-size * 0.1, y - 8., 0.),
                    v(size * 0.92, 6., 14.),
                    axis,
                    metal,
                );
                for x in [-0.45, 0., 0.35] {
                    block(v(x * size, y - 11., 0.), v(4., 1., 4.), axis, Finish::Black);
                }
            }
        }
        Pins => {
            for (x, len, d) in [(-5., 10., size), (5., 10., 8.)] {
                for i in 0..10 {
                    let angle = std::f64::consts::PI * f64::from(i) / 10.;
                    block(
                        v(x, 0., 0.),
                        v(len, d, d * 0.15),
                        DMat3::from_rotation_x(angle),
                        metal,
                    );
                }
            }
        }
    }
    cnc_view::Assembly::build(m, &[geo], &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_fronts_and_drilling_follow_the_draft_without_applying_it() {
        let m = crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
            .unwrap()
            .model;
        let mut f = Fitting {
            part: 346,
            ..Default::default()
        };
        f.set_product(Pull, true);
        for front in 0..=Fitting::BOTTOM {
            f.front = front;
            let draft = Draft::build(&m, &f);
            assert_eq!(draft.holes.len(), 2);
            assert!(!draft.invalid);
            let local = f.frame().transpose();
            let b = draft.bounds.unwrap();
            let a = local * draft.holes[0].0;
            let z = local * draft.holes[1].0;
            assert!((a.y - b.lo.y).abs() < 1e-9);
            assert!((z.x - a.x - f.spacing * 0.001).abs() < 1e-9);
        }
        f.front = 0;
        f.rise = 60.;
        assert!(Draft::build(&m, &f).invalid);
        f.drill = false;
        let draft = Draft::build(&m, &f);
        assert!(draft.holes.is_empty());
        assert!(!draft.mesh.unwrap().is_empty());
        assert!(m.fittings.is_empty());
    }
    #[test]
    fn handle_mounts_on_either_lid_face_and_moves_linked_drills() {
        let mut m =
            crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
                .unwrap()
                .model;
        let mut f = Fitting {
            part: 346,
            rise: 15.,
            ..Default::default()
        };
        f.set_product(Pull, false);
        let b = f.bounds(&m, f.part).unwrap();
        let mut owner = None;
        for (face, z, sign) in [(Fitting::TOP, b.hi.z, 1.), (Fitting::BOTTOM, b.lo.z, -1.)] {
            f.front = face;
            assert!((f.frame().determinant() - 1.).abs() < 1e-9);
            for (_, block) in f.layout(&m).unwrap().metal {
                for pt in block.corners() {
                    assert!(((f.frame() * pt).z - z) * sign >= -1e-9);
                }
            }
            let draft = Draft::build(&m, &f);
            assert!(!draft.invalid);
            let key = m.set_fitting(owner, Some(f.clone())).unwrap();
            owner = Some(key);
            let drills = m.drills();
            assert_eq!(drills.len(), 2);
            assert_eq!(m.fittings[&key].holes.len(), 2);
            for hole in &m.fittings[&key].holes {
                assert_eq!(m.fitting_owner(*hole), owner);
                let drill = &drills[hole];
                assert!(drill.exit.is_some());
                assert!((drill.center.z - z).abs() < 1e-8);
                assert!((drill.center.y - b.center().y - 0.015).abs() < 1e-8);
                assert!(
                    draft
                        .holes
                        .iter()
                        .any(|(pt, _)| pt.distance(drill.center) < 1e-8)
                );
            }
            m = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
            m.validate().unwrap();
            assert_eq!(m.fittings[&key].front, face);
        }
        f.vertical = true;
        let draft = Draft::build(&m, &f);
        let delta = draft.holes[1].0 - draft.holes[0].0;
        assert!((delta.y.abs() - f.spacing * 0.001).abs() < 1e-9);
        assert!(delta.x.abs() < 1e-9);
        m.set_fitting(owner, None).unwrap();
        assert!(m.drills().is_empty());
    }

    #[test]
    fn remembered_handle_face_is_independent_of_cabinet_front() {
        let mut options = Options {
            front: 2,
            ..Default::default()
        };
        assert_eq!(options.face_for(Pull), 2);
        options.handle_face = Some(Fitting::BOTTOM);
        assert_eq!(options.face_for(Pull), Fitting::BOTTOM);
        for kind in [Slide, Pins, Hinge] {
            assert_eq!(options.face_for(kind), 2);
        }
    }

    #[test]
    fn preview_covers_every_family_and_updates_travel_and_hardware() {
        let m = crate::app::assembly_stage::tests::fitting_test_model();
        for f in m.fittings.values() {
            let draft = Draft::build(&m, f);
            assert!(!draft.invalid);
            assert!(!draft.mesh.as_ref().unwrap().is_empty());
            assert_eq!(draft.holes.len(), f.layout(&m).unwrap().bores.len());
            if f.max_travel() > 0. {
                let mut changed = f.clone();
                changed.limit *= 0.5;
                assert_ne!(draft.end, Draft::build(&m, &changed).end);
            }
        }
        let b = crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
            .unwrap()
            .model;
        let mut f = State::lid_draft(&Options::default(), 346);
        for item in catalog::Catalog::default().items {
            item.apply(&mut f);
            assert!(!product_mesh(&m, &f).is_empty());
        }
        let mut lid = State::lid_draft(&Options::default(), 346);
        for edge in 0..4 {
            lid.lid_edge(&b, edge);
            let draft = Draft::build(&b, &lid);
            assert!(!draft.invalid);
            assert_eq!(draft.holes.len(), 8);
            assert!(draft.end.is_some());
            let boards = Boards::build(&b, Some(lid.part), None);
            assert!(!boards.ids.contains(&lid.part));
            assert!(boards.ids.contains(&lid.support.unwrap()));
        }
    }
}
