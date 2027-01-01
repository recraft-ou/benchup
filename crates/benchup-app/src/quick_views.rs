use super::*;
use benchup_core::{Projection, StandardView};

pub(super) const VIEW_TRANSITION_DURATION: f64 = 0.28;
const VIEW_CONTROL_HEIGHT: f32 = 36.;
const VIEW_STRIP_INSET: i8 = 3;
const VIEW_STRIP_BORDER: f32 = 1.;
const VIEW_STRIP_PADDING: f32 = 2. * (VIEW_STRIP_INSET as f32 + VIEW_STRIP_BORDER);

pub(in crate::app) struct ViewTransition {
    from: Camera,
    to: Camera,
    started: f64,
}

impl ViewTransition {
    pub(in crate::app) fn sample(&self, destination: &Camera, now: f64) -> Option<Camera> {
        let progress = ((now - self.started) / VIEW_TRANSITION_DURATION).max(0.);
        if progress >= 1. || &self.to != destination {
            return None;
        }
        if progress == 0. {
            return Some(self.from.clone());
        }
        let t = progress * progress * (3. - 2. * progress);
        Some(Self::interpolate(&self.from, &self.to, t))
    }

    pub(in crate::app) fn interpolate(from: &Camera, to: &Camera, t: f64) -> Camera {
        let lerp = |from, to| from + (to - from) * t;
        let yaw_delta = to.yaw - from.yaw;
        let weight = |camera: &Camera| {
            camera.projection_blend.unwrap_or_else(|| {
                f64::from(u8::from(camera.projection == Projection::Perspective))
            })
        };
        let from_weight = weight(from);
        let to_weight = weight(to);
        let perspective = lerp(from_weight, to_weight);
        Camera {
            target: from.target.lerp(to.target, t),
            distance: lerp(from.distance.ln(), to.distance.ln()).exp(),
            yaw: from.yaw + yaw_delta.sin().atan2(yaw_delta.cos()) * t,
            pitch: lerp(from.pitch, to.pitch),
            fov: lerp(from.fov, to.fov),
            projection: if perspective >= 0.5 {
                Projection::Perspective
            } else {
                Projection::Parallel
            },
            projection_blend: (from_weight != to_weight).then_some(perspective),
        }
    }
}

#[derive(Clone, Copy)]
enum QuickView {
    ThreeD,
    Direction(StandardView),
}

impl QuickView {
    fn selected(self, camera: &Camera) -> bool {
        match self {
            Self::ThreeD => camera.projection == Projection::Perspective,
            Self::Direction(view) => {
                camera.projection == Projection::Parallel && camera.standard_view() == Some(view)
            }
        }
    }

    fn apply(self, camera: &mut Camera) {
        match self {
            Self::ThreeD => {
                let default = Camera::default();
                camera.yaw = default.yaw;
                camera.pitch = default.pitch;
                camera.projection = Projection::Perspective;
            }
            Self::Direction(view) => {
                camera.set_standard_view(view);
                camera.projection = Projection::Parallel;
            }
        }
    }
}

pub(in crate::app) fn cube_icon(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(Vec2::splat(14.), move |ui, args| {
        let center = args.rect.center();
        let outline = [
            (0., -5.5),
            (5., -2.8),
            (5., 2.8),
            (0., 5.5),
            (-5., 2.8),
            (-5., -2.8),
        ]
        .map(|(x, y)| center + egui::vec2(x, y));
        let stroke = Stroke::new(1., color);
        ui.painter()
            .add(egui::Shape::closed_line(outline.to_vec(), stroke));
        for index in [1, 3, 5] {
            ui.painter().line_segment([outline[index], center], stroke);
        }
    })
}

#[cfg(test)]
fn materials_icon(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(Vec2::splat(18.), move |ui, args| {
        icons::line_icon(ui.painter(), args.rect.center(), "material_drop", color);
    })
}

impl BenchUpApp {
    pub(in crate::app) fn transition_to_view(&mut self, camera: Camera, ctx: &egui::Context) {
        if self.doc.camera == camera {
            return;
        }
        self.transition_to_section_view(camera, ctx);
        self.camera_changed(ctx);
    }

    // Section navigation is persisted with the selection, without dirtying the project.
    pub(in crate::app) fn transition_to_section_view(&mut self, camera: Camera, ctx: &egui::Context) {
        if self.doc.camera == camera {
            return;
        }
        if self.tool == Tool::Walk {
            self.set_tool(Tool::Select);
        }
        // Canvas input pauses during a transition. Apply the view immediately
        // during a drag so the canvas can still handle its release.
        self.view_transition = (self.gesture.is_none() && self.section_drag.is_none()).then(|| {
            let started = ctx.input(|input| input.time);
            let from = self
                .view_transition
                .as_ref()
                .and_then(|transition| transition.sample(&self.doc.camera, started))
                .unwrap_or_else(|| self.doc.camera.clone());
            ViewTransition {
                from,
                to: camera.clone(),
                started,
            }
        });
        // Saving and control state use the exact destination from the first frame.
        self.doc.camera = camera;
        self.viewport_pointer = None;
        self.drawing_orbit_pivot = None;
        self.hover = None;
        self.flip_hover = None;
        self.snap = None;
        ctx.request_repaint();
    }

    pub(in crate::app) fn interrupt_view_transition(&mut self, ctx: &egui::Context) {
        if let Some(transition) = self.view_transition.take()
            && let Some(mut camera) =
                transition.sample(&self.doc.camera, ctx.input(|input| input.time))
        {
            camera.projection_blend = None;
            self.doc.camera = camera;
            self.camera_changed(ctx);
        }
    }

    pub(in crate::app) fn quick_view_bar(&mut self, ui: &egui::Ui, rect: Rect) -> Rect {
        let ctx = ui.ctx();
        let inset = rect.shrink(8.);
        if inset.width() < 30. || inset.height() < VIEW_CONTROL_HEIGHT + 2. {
            return Rect::from_min_size(rect.left_top(), Vec2::ZERO);
        }
        let (vertical, vertical_label) = if self.main_section == MainSection::Shaping {
            (StandardView::Bottom, tr!("shaping.below"))
        } else {
            (StandardView::Top, StandardView::Top.label())
        };
        let views = [
            (QuickView::ThreeD, tr!("viewports.three_d")),
            (
                QuickView::Direction(StandardView::Front),
                StandardView::Front.label(),
            ),
            (
                QuickView::Direction(StandardView::Right),
                tr!("viewports.side"),
            ),
            (QuickView::Direction(vertical), vertical_label),
        ];
        let gap = 6.;
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let tabs = (self.main_section == MainSection::Design && !self.design_exploded())
            .then(|| self.design_tabs(ui, inset));
        let start = tabs.map_or(inset.min, |tabs| {
            let width = view_strip_width(ui, views.map(|(_, label)| label)) + 18.;
            after_strip(inset, tabs, width)
        });
        let mut requested_view = None;
        let assembly = self.main_section == MainSection::Assembly && self.assembly.can_switch_view();
        let drilling = assembly && self.assembly.show_pattern();
        let mut requested_drilling = None;
        let bar = viewports::overlay("viewport-quick-views")
            .fixed_pos(start)
            .default_width(inset.right() - start.x)
            .constrain(false)
            .enabled(ui.is_enabled())
            .show(ctx, |ui| {
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                ui.set_max_width(inset.right() - start.x);
                ui.with_layout(layout.with_main_wrap(assembly), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(gap);
                    if assembly {
                        view_strip(ui, |ui| {
                            for (sheet, label) in [(false, tr!("assembly.hardware")), (true, tr!("assembly.drilling"))] {
                                if view_button(ui, label, sheet == drilling, None).clicked() {
                                    requested_drilling = Some(sheet);
                                }
                            }
                        });
                        if drilling { return; }
                        let camera_width = view_strip_width(ui, views.map(|(_, label)| label)) + 20.;
                        if ui.available_size_before_wrap().x < camera_width {
                            ui.end_row();
                        }
                    }
                    view_strip(ui, |ui| {
                        for (view, label) in views {
                            if view_button(
                                ui,
                                label,
                                view.selected(&self.doc.camera),
                                matches!(view, QuickView::ThreeD).then_some(cube_icon),
                            )
                            .clicked()
                            {
                                requested_view = Some(view);
                            }
                        }
                    });
                });
            });
        if let Some(sheet) = requested_drilling {
            self.assembly_drilling(sheet);
            ctx.request_repaint();
        }
        if let Some(view) = requested_view {
            let mut camera = self.doc.camera.clone();
            view.apply(&mut camera);
            if self.design_exploded() {
                camera.fit(self.exploded_bounds(), dv(rect.size()));
            }
            self.transition_to_view(camera, ctx);
        }
        tabs.map_or(bar.response.rect, |tabs| tabs.union(bar.response.rect))
    }

    pub(in crate::app) fn viewport_options_bar(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        views: Rect,
    ) -> Option<Rect> {
        // A selected joint owns its orbit pivot.
        let joinery = self.main_section == MainSection::Joinery;
        let design = self.main_section == MainSection::Design;
        let assembly = self.main_section == MainSection::Assembly;
        let show_navigation = !self.design_exploded()
            && (!joinery || (self.tool == Tool::Orbit && self.selected.is_empty()));
        if !show_navigation {
            self.setting_orbit_focus = false;
        }
        let inset = rect.shrink(8.);
        let navigation_fits = inset.width() >= 80. && inset.height() >= 100.;
        if (joinery && (inset.width() < 30. || inset.height() < VIEW_CONTROL_HEIGHT + 2.))
            || (!joinery && !navigation_fits)
        {
            return None;
        }
        let show_navigation = show_navigation && navigation_fits;
        let modes = [tr!("design.wood"), tr!("sidebar.x_ray")];
        let joinery_modes = [tr!("joinery.see_inside"), tr!("joinery.solid")];
        let explode = if assembly {
            tr!("assembly.pathshort")
        } else if design && self.doc.display.design_exploded {
            tr!("design.reassemble")
        } else if design {
            tr!("design.exploded_view")
        } else {
            tr!("joinery.explode")
        };
        let gap = 6.;
        let icon_width = 16. + 4.;
        let explode_width = if joinery || design || assembly {
            view_strip_width(ui, [explode]) + icon_width
        } else {
            0.
        };
        let surface_width = if joinery {
            view_strip_width(ui, joinery_modes) + icon_width + gap + explode_width
        } else {
            view_strip_width(ui, modes)
                + if design || assembly { gap + explode_width } else { 0. }
        };
        let poses = [tr!("assembly.closed"), tr!("assembly.open")];
        let pose_width = view_strip_width(ui, poses) + gap;
        let lid = assembly && self.assembly.can_move_lid()
            && inset.width() >= surface_width + pose_width;
        let surface_width = surface_width + if lid { pose_width } else { 0. };
        let contextual_width = if show_navigation {
            match self.tool {
                Tool::Orbit => {
                    view_strip_width(ui, [tr!("orbit.set_focus"), self.orbit_origin.label()]) + 40.
                }
                Tool::Polygon => view_strip_width(ui, [tr!("app.polygon_sides"), ": 64"]),
                Tool::Lath => view_strip_width(ui, [tr!("lath.bow"), tr!("lath.pins")]),
                Tool::Square => view_strip_width(ui, [tr!("square.square"), tr!("square.bevel")])
                    + if self.square_settings.bevel { square_tool::ANGLE_WIDTH + 8. + gap } else { 0. },
                Tool::Compass => view_strip_width(ui, [tr!("tools.circle"), tr!("tools.arc")]) + gap
                    + view_strip_width(ui, [tr!("compass.keep_radius")])
                    + if self.compass_settings.keep { compass_tool::RADIUS_WIDTH + 8. + gap } else { 0. },
                _ => 0.,
            }
        } else {
            0.
        };
        let needed = surface_width + contextual_width
            + if surface_width > 0. && contextual_width > 0. { gap } else { 0. };
        let top = if inset.right() - views.right() >= needed + 8. {
            inset.top()
        } else {
            views.bottom() + 6.
        };
        let response = viewports::overlay("viewport-design-appearance")
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(egui::pos2(inset.right(), top))
            .default_width(needed.min(inset.width()))
            .constrain(false)
            .enabled(ui.is_enabled())
            .show(ui.ctx(), |ui| {
                let painted_left = ui.max_rect().left();
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                ui.set_max_width(inset.width());
                ui.spacing_mut().item_spacing = Vec2::splat(gap);
                ui.spacing_mut().interact_size.y = VIEW_CONTROL_HEIGHT;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().button_padding = egui::vec2(8., 3.);
                    if show_navigation {
                        self.viewport_navigation_options(ui);
                    }
                    if joinery {
                        if show_navigation && ui.available_size_before_wrap().x < surface_width {
                            ui.end_row();
                        }
                        self.joinery_quick_controls(ui, joinery_modes, explode, explode_width);
                        return;
                    }
                    view_strip(ui, |ui| {
                        for (label, x_ray) in modes.into_iter().zip([false, true]) {
                            if view_button(ui, label, self.doc.display.x_ray == x_ray, None)
                                .clicked()
                            {
                                self.doc.display.x_ray = x_ray;
                            }
                        }
                    });
                    if lid {
                        view_strip(ui, |ui| {
                            for (i,label) in poses.into_iter().enumerate() {
                                if view_button(ui,label,self.assembly.at_endpoint(i==1),None).clicked() {
                                    self.assembly.set_endpoint(i==1);
                                }
                            }
                        });
                    }
                    if assembly {
                        view_strip(ui, |ui| {
                            let path = &mut self.assembly.options.path;
                            if view_button(ui, explode, *path, Some(assembly_stage::path_icon))
                                .on_hover_text(tr!("assembly.path")).clicked()
                            {
                                *path = !*path;
                            }
                        });
                    }
                    if design {
                        if ui.available_size_before_wrap().x < explode_width {
                            ui.end_row();
                        }
                        view_strip(ui, |ui| {
                            let active = self.doc.display.design_exploded;
                            let button = view_button(ui, explode, active, Some(joinery::move_arrows))
                                .on_hover_text(tr!("design.inspection_hint"));
                            if button.clicked() {
                                if active {
                                    self.end_inspection(ui.ctx());
                                } else {
                                    self.begin_inspection(ui.ctx());
                                }
                            }
                        });
                    }
                });
                painted_left
            });
        // A right-pivoted Area lays out at its previous width and updates its
        // bounds after drawing. Repaint at the measured position in this frame.
        if (response.inner - response.response.rect.left()).abs() > 1. {
            ui.ctx().request_discard("Realign resized viewport options");
        }
        Some(response.response.rect)
    }
}

/// Keep each control group together when a narrow viewport needs a second row.
pub(in crate::app) fn after_strip(inset: Rect, previous: Rect, width: f32) -> Pos2 {
    if previous.right() + 6. + width <= inset.right() {
        previous.right_top() + egui::vec2(6., 0.)
    } else {
        egui::pos2(inset.left(), previous.bottom() + 6.)
    }
}

pub(in crate::app) fn view_strip_width<const N: usize>(ui: &egui::Ui, labels: [&str; N]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let label_width = labels
        .into_iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .sum::<f32>();
    // Include the frame, button padding, and space between buttons.
    label_width + VIEW_STRIP_PADDING + 16. * N as f32 + 2. * N.saturating_sub(1) as f32
}

pub(in crate::app) fn view_strip(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    view_strip_sized(ui, VIEW_CONTROL_HEIGHT, VIEW_STRIP_INSET, contents);
}

pub(in crate::app) fn view_strip_sized(
    ui: &mut egui::Ui,
    height: f32,
    inset: i8,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let button_height = height - 2. * (f32::from(inset) + VIEW_STRIP_BORDER);
    crate::theme::segment_group_sized(ui, inset, button_height, egui::vec2(8., 2.), contents);
}

pub(in crate::app) fn view_button(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<fn(Color32) -> egui::Atom<'static>>,
) -> egui::Response {
    view_button_sized(ui, label, selected, icon, 0.)
}

pub(in crate::app) fn view_button_sized(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<fn(Color32) -> egui::Atom<'static>>,
    strip_width: f32,
) -> egui::Response {
    let colors = crate::theme::ControlPalette::for_ui(ui);
    // The active view is a solid fill, legible over any model behind the strip.
    let ink = if selected { colors.surface } else { colors.muted };
    let mut text = egui::RichText::new(label);
    if selected {
        text = text.color(ink);
    }
    let mut button = if let Some(icon) = icon {
        egui::Button::new((icon(ink), text)).gap(4.)
    } else {
        egui::Button::new(text)
    };
    if selected {
        button = button.fill(colors.ink);
    }
    if strip_width > VIEW_STRIP_PADDING {
        button = button.min_size(egui::vec2(strip_width - VIEW_STRIP_PADDING, 0.));
    }
    ui.add(button.selected(selected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn view_strip_buttons_share_the_same_height() {
        let ctx = egui::Context::default();
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            view_strip(ui, |ui| {
                let shape = view_button(ui, "Shape", true, None);
                let materials = view_button(ui, "Materials", false, Some(materials_icon));
                assert!((shape.rect.height() - 28.).abs() <= 0.5);
                assert!((materials.rect.height() - 28.).abs() <= 0.5);
            });
            view_strip(ui, |ui| {
                let wood = view_button(ui, "Wood", false, None);
                assert!((wood.rect.height() - 28.).abs() <= 0.5);
            });
        });
    }
}
