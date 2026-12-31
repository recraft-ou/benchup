//! Input and rendering for the modeling viewport.
use super::*;
use benchup_core::tr;
use std::collections::BTreeMap;

#[path = "inspection.rs"]
mod inspection;
#[path = "quick_views.rs"]
pub(super) mod quick_views;
pub(super) use quick_views::ViewTransition;
#[path = "trackpad_navigation.rs"]
mod trackpad_navigation;
pub(super) use trackpad_navigation::TrackpadSwipe;

pub(super) const TOOL_PANEL_INSET: f32 = 8.;
pub(super) const TOOL_PANEL_GAP: f32 = 6.;
const AXIS_LOCK_BUTTON_HEIGHT: f32 = 36.;

pub(super) fn tool_panel_width(viewport: Rect) -> Option<f32> {
    let width = 440_f32.min(viewport.width() - 24.);
    (width >= 144.).then_some(width)
}

pub(super) fn sliding_tool_panel(
    ui: &egui::Ui,
    layer: egui::LayerId,
    mut clip: Rect,
    rect: Rect,
    progress: f32,
    interactive: bool,
    contents: impl FnOnce(&mut egui::Ui, Rect),
) -> Rect {
    clip.max.y = rect.bottom();
    let eased_progress = progress * progress * (3. - 2. * progress);
    let rect = rect.translate(egui::vec2(0., rect.height() * (1. - eased_progress)));
    let revealed = rect.intersect(clip);
    let colors = Palette::for_ui(ui);
    egui::Area::new(layer.id)
        .order(layer.order)
        .fixed_pos(revealed.min)
        .default_size(revealed.size())
        .constrain_to(clip)
        .constrain(false)
        .movable(false)
        .interactable(interactive)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            // Keep the hit area inside the revealed strip while the panel slides.
            ui.set_min_size(revealed.size());
            ui.painter().rect(
                rect,
                11,
                colors.surface,
                Stroke::new(1., colors.border),
                egui::StrokeKind::Inside,
            );
            contents(ui, rect.shrink(TOOL_PANEL_INSET));
        });
    revealed
}

pub(super) fn axis_lock_layer_id() -> egui::LayerId {
    egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("viewport_axis_locks"),
    )
}

pub(super) fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::X => tr!("settings.x_axis"),
        Axis::Y => tr!("settings.y_axis"),
        Axis::Z => tr!("settings.z_axis"),
    }
}

#[derive(Default)]
pub(super) struct TouchZoom {
    contacts: BTreeMap<(egui::TouchDeviceId, egui::TouchId), (Pos2, bool)>,
    started_in_viewport: bool,
    captured: bool,
    baseline: Option<(f32, Pos2)>,
}

impl TouchZoom {
    fn pair(&self) -> Option<(f32, Pos2)> {
        if self.contacts.len() != 2 {
            return None;
        }
        let mut contacts = self.contacts.iter();
        let (a_id, a) = contacts.next()?;
        let (b_id, b) = contacts.next()?;
        (a_id.0 == b_id.0 && a.1 && b.1 && self.started_in_viewport)
            .then_some((a.0.distance(b.0), a.0 + (b.0 - a.0) * 0.5))
    }

    fn motion(&mut self) -> (Vec2, f64, Option<Pos2>) {
        let Some((distance, center)) = self.pair() else {
            self.baseline = None;
            return (Vec2::ZERO, 0., None);
        };
        let (old_distance, old_center) = *self.baseline.get_or_insert((distance, center));
        let translation = center - old_center;
        let separation = (distance - old_distance).abs();
        // Compare complete contact snapshots, never individual finger events:
        // otherwise parallel movement briefly looks like a pinch. Accumulate
        // sub-threshold movement so slow deliberate gestures still work.
        let zooming = old_distance > 1.
            && distance > 1.
            && separation
                > 2.0_f32
                    .max(old_distance * 0.01)
                    .max(translation.length() * 0.3);
        let panning = translation.length() > 2.0_f32.max(separation * 0.35);
        if zooming || panning {
            self.baseline = Some((distance, center));
        }
        (
            if panning { translation } else { Vec2::ZERO },
            if zooming {
                (distance as f64 / old_distance as f64).ln() / 0.002
            } else {
                0.
            },
            Some(center),
        )
    }
}

impl BenchUpApp {
    pub(super) fn viewport_gestures_allowed(&self, ctx: &egui::Context, response: &egui::Response) -> bool {
        let allowed = self.tool != Tool::Walk
            && response.enabled()
            && ctx.input(|i| i.focused)
            && !self.project.blocked()
            && !self.screenshot.open
            && !self.settings_open
            && !self.help
            && !self.about
            && !self.release_notes.open
            && self.object_creation.is_none()
            && self.object_rename.is_none()
            && self.text_editor.is_none();
        #[cfg(not(target_arch = "wasm32"))]
        let allowed = allowed && !self.updates.open;
        allowed
    }

    // Read raw contacts before synthesized pointer events reach modeling tools.
    // Capture lasts until every finger lifts, including cancellation and 2 -> 1.
    pub(super) fn touch_viewport_zoom(&mut self, ctx: &egui::Context, response: &egui::Response) -> bool {
        if self.tool == Tool::Walk {
            return false;
        }
        let allowed = self.viewport_gestures_allowed(ctx, response);
        let state = &mut self.touch_zoom;
        let mut suppress = state.captured;

        for event in ctx.input(|i| i.events.clone()) {
            let egui::Event::Touch {
                device_id,
                id,
                phase,
                pos,
                ..
            } = event
            else {
                continue;
            };
            let key = (device_id, id);
            let old_count = state.contacts.len();
            match phase {
                egui::TouchPhase::Start => {
                    let in_viewport = allowed
                        && response.rect.contains(pos)
                        && ctx.layer_id_at(pos) == Some(response.layer_id);
                    state.contacts.insert(key, (pos, in_viewport));
                    if state.contacts.len() >= 2 {
                        state.captured |=
                            state.contacts.values().any(|(_, in_viewport)| *in_viewport);
                        if state.contacts.len() == 2 {
                            state.started_in_viewport |=
                                state.contacts.values().all(|(_, inside)| *inside);
                        }
                    }
                }
                egui::TouchPhase::Move => {
                    if let Some(contact) = state.contacts.get_mut(&key) {
                        contact.0 = pos;
                    }
                }
                egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                    state.contacts.remove(&key);
                }
            }
            if state.contacts.len() != old_count {
                // Rebase on membership changes, including 3 -> 2.
                state.baseline = state.pair();
            }
            suppress |= state.captured;
        }
        if !allowed {
            state.started_in_viewport = false;
            state.baseline = None;
            if !ctx.input(|i| i.focused) {
                state.contacts.clear();
            }
        }
        let (pan, scroll, anchor) = if allowed {
            state.motion()
        } else {
            (Vec2::ZERO, 0., None)
        };
        if state.contacts.is_empty() {
            state.started_in_viewport = false;
            state.captured = false;
        }
        if suppress {
            self.gesture = None;
            self.section_drag = None;
            if self.tool == Tool::Freehand {
                self.drawing = None;
            }
            self.viewport_pointer = None;
            self.hover = None;
            self.flip_hover = None;
            self.drawing_orbit_pivot = None;
            if pan != Vec2::ZERO {
                self.interrupt_view_transition(ctx);
                self.pan_viewport(dv(pan));
                self.camera_changed(ctx);
            }
            if scroll.abs() > 1e-9
                && let Some(anchor) = anchor
            {
                self.interrupt_view_transition(ctx);
                self.zoom_camera_at(scroll, anchor);
                self.camera_changed(ctx);
            }
        }
        suppress
    }

    pub(super) fn viewport_workspace(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|input| input.time);
        let rect = ui.available_rect_before_wrap();
        self.viewport = rect;
        let response = ui.interact(
            rect,
            ui.scope_id().with("viewport-canvas"),
            Sense::click_and_drag(),
        );
        #[cfg(target_arch = "wasm32")]
        if let Some(canvas) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("benchup-canvas"))
        {
            let scale = ctx.pixels_per_point()
                / web_sys::window()
                    .map(|w| w.device_pixel_ratio() as f32)
                    .unwrap_or(1.);
            let bounds =
                (response.enabled() && rect.width() > 1. && rect.height() > 1.).then_some([
                    rect.min.x * scale,
                    rect.min.y * scale,
                    rect.max.x * scale,
                    rect.max.y * scale,
                ]);
            let _ = canvas.set_attribute(
                "data-model-viewport",
                &serde_json::to_string(&bounds).unwrap_or_default(),
            );
        }
        if rect.width() <= 1. || rect.height() <= 1. {
            return;
        }
        if self.main_section == MainSection::Assembly {
            if self.doc.model.objects.is_empty() {
                let views = self.quick_view_bar(ui, rect);
                self.model_guidance(ui, rect, views, None);
            } else {
                self.assembly_body(ui, &response);
            }
            return;
        }
        if self.design_exploded() {
            self.inspection_viewport(ui, &response);
            return;
        }
        // The isolated example owns the viewport, including pointer input.
        // Skip rendering and navigating the actual assembly underneath it.
        if self.relationships.as_ref().is_some_and(|v| v.trying()) {
            self.sync_relationships(&ctx);
            if self.relationships.is_some() {
                self.show_constraint_badges(ui, rect, false);
                self.paint_compass(ui, &response);
                self.tool_rail(ui, rect);
                if self.relationships.is_some(){
                    self.relationship_card(ui, rect.shrink2(egui::vec2(10., 44.)));
                }
                return;
            }
        }
        let views = self.quick_view_bar(ui, rect);
        let (view_bar, rail) = if self.main_section == MainSection::Joinery {
            let overlays = self.stage_view_controls(ui, rect, views);
            self.update_joint_separation(&ctx);
            overlays
        } else {
            self.sync_material_tools();
            let rail = self.tool_rail(ui, rect);
            let view_bar = self
                .viewport_options_bar(ui, rect, views)
                .map_or(views, |bar| views.union(bar));
            (view_bar, rail)
        };
        if self.design_exploded() {
            // The activation click belongs to the button, never to a modeling tool.
            ui.ctx().request_discard("Switch to inspection controls");
            return;
        }
        if self.main_section == MainSection::Shaping {
            // On narrow panes the orbit and surface controls wrap below the views.
            self.shaping_section_card(ui, rect, view_bar);
        }
        let shaping_bar = (self.main_section == MainSection::Shaping)
            .then(|| self.shaping_options_bar(ui, rect, rail, view_bar))
            .flatten();
        self.router_editor.adjusting_drill = self.drilling() && ctx.input(|i| {
            let controls = |pos| shaping_bar.is_some_and(|bar| bar.contains(pos))
                || self.router.grid.dynamic && !rect.contains(pos);
            i.pointer.hover_pos().is_some_and(controls) || i.pointer.press_origin().is_some_and(controls)
        });
        let tool_options = shaping_bar
            .is_none()
            .then(|| self.drawing_options_bar(ui, rect, rail, view_bar))
            .flatten();
        let touch_navigation = self.touch_viewport_zoom(&ctx, &response);
        if !touch_navigation {
            self.trackpad_viewport_navigation(&ctx, &response);
        }
        if self.view_transition.is_some() && response.enabled() {
            let navigation_requested = if response.contains_pointer() {
                self.viewport_wheel_scroll(&ctx) != 0.
                    || ctx.input(|input| {
                        input.pointer.any_pressed()
                            || input.key_down(Key::V) && self.general_settings.hold_v_to_orbit
                            || self.drawing_orbit_down
                    })
            } else {
                let (v_down, pointer) =
                    ctx.input(|input| (input.key_down(Key::V), input.pointer.hover_pos()));
                self.general_settings.hold_v_to_orbit
                    && v_down
                    && pointer.is_some_and(|pos| {
                        rect.contains(pos)
                            && ctx.layer_id_at(pos) == Some(selection_toolbar::layer_id())
                    })
            };
            if navigation_requested {
                self.interrupt_view_transition(&ctx);
            }
        }
        let motion = self
            .view_transition
            .as_ref()
            .and_then(|transition| transition.sample(&self.doc.camera, now));
        let transitioning = motion.is_some();
        let show_live_snap = if transitioning {
            ctx.request_repaint();
            false
        } else {
            self.view_transition = None;
            !touch_navigation && self.viewport_input(&ctx, &response)
        };
        if !touch_navigation
            && !ctx
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|pos| self.compass_contains(pos))
            && self.tool != Tool::Walk
        {
            match self.main_section {
                MainSection::Joinery => crate::menu::context(&response, |ui| self.joinery_viewport_menu(ui)),
                MainSection::Shaping => crate::menu::context(&response, |ui| self.shaping_viewport_menu(ui)),
                MainSection::Design if self.pending_relation.is_some() => {
                    if response.secondary_clicked() {
                        self.cancel_relation(&ctx);
                    }
                }
                _ => self.context_menu(&response),
            }
        }

        let bottom_overlays = rail
            .into_iter()
            .chain(tool_options)
            .chain(shaping_bar)
            .reduce(Rect::union);
        if self.doc.display.tool_tooltips
            && (tool_options.is_none() || self.modeling.is_none())
            && let Some(overlay) = bottom_overlays
        {
            self.show_tool_hint(ui, rect, overlay);
        }

        // Only the rendered frame uses the interpolated camera. The document
        // and the shared preferences keep the exact destination.
        self.sync_relationships(&ctx);
        let destination = motion.map(|camera| std::mem::replace(&mut self.doc.camera, camera));
        if self.gpu_ready {
            self.paint_scene_with_background(ui, rect, true, show_live_snap, tool_options);
        } else {
            ui.painter().with_clip_rect(rect).text(
                rect.center(),
                Align2::CENTER_CENTER,
                tr!("viewports.a_compatible_gpu_renderer_is_required_try_updating"),
                FontId::proportional(text_size::SUBTITLE),
                ACCENT,
            );
        }
        // Input can move the camera this frame. Project annotations with
        // the same camera as the scene, including interpolated views.
        self.prepare_constraint_badges(ui, rect, view_bar, rail);
        self.show_constraint_badges(ui, rect, touch_navigation || transitioning);
        if self.main_section == MainSection::Joinery { self.stage_joint_labels(ui, rect); }
        if !touch_navigation && !transitioning {
            self.fastener_face_handles(ui, rect);
            self.joint_marker_handles(ui, rect);
        }
        let notice = self.paint_viewport_notice(ui, rect, view_bar);
        let top_overlays = notice.map_or(view_bar, |notice| view_bar.union(notice));
        if self.main_section == MainSection::Design && self.gpu_ready {
            let mut warning_area = rect;
            warning_area.min.y = top_overlays.bottom();
            self.paint_joinery(&ui.painter().with_clip_rect(rect), warning_area);
        }
        self.paint_sketch_feedback(ui, rect, top_overlays);
        self.paint_shared_presence(ui, rect);
        self.paint_compass(ui, &response);
        self.paint_section_handles(ui, &response);
        crate::environment::paint_sun_hint(ui.painter(), rect, &self.doc.camera, &self.doc.display);
        if self.general_settings.show_fps {
            crate::frame_rate::paint(ui, rect);
        } else {
            crate::frame_rate::reset(&ctx);
        }
        self.paint_tool_cursor(&ctx, &response);
        let selection_action = (self.gpu_ready
            && self.main_section == MainSection::Design
            && !touch_navigation)
        .then(|| self.show_selection_toolbar(ui, rect, top_overlays, bottom_overlays))
        .flatten();
        if let Some(camera) = destination {
            self.doc.camera = camera;
        }
        if let Some(action) = selection_action {
            self.apply_selection_toolbar_action(&ctx, action);
        }
        if !self.model_has_list_geometry() && self.paste_preview.is_none()
            && self.relationships.is_none() && self.pending_relation.is_none()
            && (self.main_section != MainSection::Design
                || (self.tool == Tool::Select && !self.checks.options.active))
        {
            self.model_guidance(ui, rect, top_overlays, bottom_overlays);
        }
    }

    fn model_guidance(&mut self, ui: &mut egui::Ui, rect: Rect, top: Rect, bottom: Option<Rect>) {
        use crate::empty_state::{EmptyState, Illustration};
        let (art, heading, hint) = match self.main_section {
            MainSection::Design => (Illustration::Design, tr!("empty.design"), tr!("empty.design_hint")),
            MainSection::Joinery => (Illustration::Joinery, tr!("empty.joinery"), tr!("empty.joinery_hint")),
            MainSection::Shaping => (Illustration::Shaping, tr!("empty.shaping"), tr!("empty.shaping_hint")),
            MainSection::Assembly => (Illustration::Hardware, tr!("empty.hardware"), tr!("empty.hardware_hint")),
            _ => return,
        };
        let draw = self.main_section == MainSection::Design;
        let label = if draw { tr!("app.draw_rectangle") } else { tr!("empty.design_action") };
        let mut space = rect.shrink(8.);
        space.min.y = space.min.y.max(top.bottom() + 8.);
        if let Some(rail) = bottom {
            space.max.y = rail.top() - if self.doc.display.tool_tooltips { 42. } else { 8. };
        }
        if space.height() < 155. || space.width() < 180. {
            return;
        }
        let card = Rect::from_center_size(space.center(), space.size().min(egui::vec2(512., 458.)));
        let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(card));
        panel.set_clip_rect(ui.clip_rect().intersect(card));
        panel.painter().rect_filled(card, 14., Palette::for_ui(ui).surface);
        let example = card.height() >= 225.;
        EmptyState::new(heading, hint).illustrated(art)
            .show_with_actions(&mut panel, if example { 2 } else { 1 }, |ui| {
                if crate::modal::primary_button(ui, label, true).clicked() {
                    if draw {
                        self.set_tool(Tool::Rectangle);
                    } else {
                        self.start_in_parts(ui.ctx());
                    }
                    ui.ctx().request_repaint();
                }
                if example && ui.button(tr!("empty.example")).clicked() {
                    self.request_project(projects::Action::Example, ui.ctx());
                }
            });
    }

    pub(super) fn can_lock_axes(&self) -> bool {
        self.paste_preview.is_none()
            && self.material_grain_preset().is_none()
            && self.sketch_thickness().is_none()
            && (self.tool.is_drawing()
                || self.tool.is_measuring()
                || matches!(
                    self.tool,
                    Tool::GrainDirection
                        | Tool::Move
                        | Tool::Rotate
                        | Tool::Scale
                        | Tool::PushPull
                        | Tool::Offset
                ))
    }

    fn axis_lock_status(&self) -> String {
        let single_axis_selects_plane =
            self.tool == Tool::Rotate || (self.tool.is_drawing() && self.tool != Tool::Line);
        let plane = self
            .plane_lock()
            .or_else(|| self.lock.filter(|_| single_axis_selects_plane));
        if let Some(normal) = plane {
            let plane = match normal {
                Axis::X => "YZ",
                Axis::Y => "XZ",
                Axis::Z => "XY",
            };
            tr!("viewports.plane_locked", plane = plane)
        } else if let Some(axis) = self.lock {
            tr!("viewports.axis_locked", axis = axis_name(axis))
        } else {
            tr!("viewports.axis_unlocked").into()
        }
    }

    fn drawing_options_bar(
        &mut self,
        ui: &egui::Ui,
        viewport: Rect,
        rail: Option<Rect>,
        view_bar: Rect,
    ) -> Option<Rect> {
        let layer = axis_lock_layer_id();
        let visible = self.can_lock_axes() && self.history_preview.is_none();
        let progress = ui.ctx().animate_bool(layer.id.with("slide"), visible);
        let stock = self.tool == Tool::Sketch && self.history_preview.is_none();
        if progress <= 0. && !stock {
            return None;
        }

        // Stock has its own panel and stays available while placing thickness.
        let panel_width = tool_panel_width(viewport)?;
        let gap = 8.;
        let available = viewport.width() - 24.;
        let inline = stock && available >= 600.;
        let stock_width = panel_width.min(sketch_tool::STOCK_PANEL_WIDTH);
        let stock_height = 2. * TOOL_PANEL_INSET + 20. + TOOL_PANEL_GAP + AXIS_LOCK_BUTTON_HEIGHT;
        let stock_size = egui::vec2(stock_width, stock_height);
        if progress <= 0. {
            let rect = self.tool_panel_rect(viewport, rail, view_bar, stock_size)?;
            return Some(self.sketch_stock_panel(ui, viewport, rect, 1.));
        }
        let width = if inline {
            panel_width.min(available - stock_width - gap)
        } else {
            panel_width
        };
        let inner_width = width - 2. * TOOL_PANEL_INSET;
        let colors = Palette::for_ui(ui);
        let title = ui.painter().layout_no_wrap(
            tr!("viewports.axis_lock").into(),
            semibold(text_size::BODY),
            colors.ink,
        );
        let status_color = if self.lock.is_some() {
            colors.green
        } else {
            colors.muted
        };
        let status = ui.painter().layout(
            self.axis_lock_status(),
            FontId::proportional(text_size::BODY),
            status_color,
            inner_width,
        );
        let title_inset = 22.;
        let stacked = title_inset + title.size().x + 12. + status.size().x > inner_width;
        let title_height = title.size().y.max(20.);
        let header_height = if stacked {
            title_height + status.size().y + 2.
        } else {
            title_height.max(status.size().y)
        };
        let clear = tr!("common.clear");
        let clear_width = ui
            .painter()
            .layout_no_wrap(
                clear.into(),
                FontId::proportional(text_size::BODY),
                colors.ink,
            )
            .size()
            .x;
        let columns = if inner_width >= 4. * (clear_width + 32.).max(44.) + 3. * TOOL_PANEL_GAP {
            4
        } else {
            2
        };
        let rows = 4 / columns;
        let height = 2. * TOOL_PANEL_INSET
            + header_height
            + rows as f32 * (AXIS_LOCK_BUTTON_HEIGHT + TOOL_PANEL_GAP);
        let size = if inline {
            egui::vec2(width + gap + stock_width, height.max(stock_size.y))
        } else if stock {
            egui::vec2(width, height + gap + stock_size.y)
        } else {
            egui::vec2(width, height)
        };
        let group = self.tool_panel_rect(viewport, rail, view_bar, size)?;
        let rect = Rect::from_min_max(group.max - egui::vec2(width, height), group.max);
        let stock_panel = stock.then(|| {
            let rect = if inline {
                Align2::LEFT_BOTTOM.align_size_within_rect(stock_size, group)
            } else {
                Align2::CENTER_TOP.align_size_within_rect(stock_size, group)
            };
            let slide = if visible { progress } else { 1. };
            self.sketch_stock_panel(ui, viewport, rect, slide)
        });
        let interactive = self.tool_panel_interactive(ui, visible);
        let axes = sliding_tool_panel(ui, layer, viewport, rect, progress, interactive, |ui, interior| {
            let painter = ui.painter();
            let top = interior.min;
            icons::sized_line_icon(
                painter,
                top + egui::vec2(8., title_height * 0.5),
                "lock",
                colors.ink,
                24.,
            );
            painter.galley(
                top + egui::vec2(title_inset, (title_height - title.size().y) * 0.5),
                title,
                colors.ink,
            );
            let status_at = if stacked {
                top + egui::vec2(0., title_height + 2.)
            } else {
                top + egui::vec2(
                    inner_width - status.size().x,
                    (header_height - status.size().y) * 0.5,
                )
            };
            painter.galley(status_at, status, status_color);

            let controls = Rect::from_min_max(
                top + egui::vec2(0., header_height + TOOL_PANEL_GAP),
                interior.max,
            );
            self.axis_lock_buttons(ui, controls, columns, interactive, colors);
        });
        Some(stock_panel.map_or(axes, |stock| stock.union(axes)))
    }

    pub(super) fn tool_panel_interactive(&self, ui: &egui::Ui, visible: bool) -> bool {
        visible && ui.is_enabled() && self.gesture.is_none() && self.section_drag.is_none()
    }

    pub(super) fn tool_panel_rect(
        &self,
        viewport: Rect,
        rail: Option<Rect>,
        view_bar: Rect,
        size: Vec2,
    ) -> Option<Rect> {
        let gap = 8.;
        let bottom = rail.map_or(viewport.bottom() - 18., |rail| rail.top() - gap);
        let mut rect = Rect::from_center_size(
            egui::pos2(viewport.center().x, bottom - size.y * 0.5),
            size,
        );
        if let Some(center) = self.compass_center() {
            let compass = Rect::from_center_size(center, Vec2::splat(2. * (COMPASS_RADIUS + gap)));
            if compass.intersects(rect) {
                rect = rect.translate(egui::vec2(0., compass.top() - rect.bottom()));
            }
        }
        (rect.top() >= view_bar.bottom() + gap).then_some(rect)
    }

    fn axis_lock_buttons(
        &mut self,
        ui: &egui::Ui,
        controls: Rect,
        columns: usize,
        interactive: bool,
        colors: Palette,
    ) {
        let palette = ControlPalette::for_ui(ui);
        let button_width =
            (controls.width() - (columns - 1) as f32 * TOOL_PANEL_GAP) / columns as f32;
        for (index, (axis, label, shortcut, tooltip)) in [
            (
                Some(Axis::X),
                "X",
                tr!("shortcuts.arrow_right"),
                tr!("app.toggle_x_axis_lock_select_up_to_two"),
            ),
            (
                Some(Axis::Y),
                "Y",
                tr!("shortcuts.arrow_left"),
                tr!("app.toggle_y_axis_lock_select_up_to_two"),
            ),
            (
                Some(Axis::Z),
                "Z",
                tr!("shortcuts.arrow_up"),
                tr!("app.toggle_z_axis_lock_select_up_to_two"),
            ),
            (
                None,
                tr!("common.clear"),
                tr!("shortcuts.arrow_down"),
                tr!("shortcuts.clear_all_axis_locks"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let button = Rect::from_min_size(
                egui::pos2(
                    controls.left() + (index % columns) as f32 * (button_width + TOOL_PANEL_GAP),
                    controls.top()
                        + (index / columns) as f32 * (AXIS_LOCK_BUTTON_HEIGHT + TOOL_PANEL_GAP),
                ),
                egui::vec2(button_width, AXIS_LOCK_BUTTON_HEIGHT),
            );
            let active = axis.is_some() && (axis == self.lock || axis == self.second_lock);
            let available = if axis.is_some() {
                active || self.second_lock.is_none()
            } else {
                self.lock.is_some()
            };
            let exposed = interactive && ui.clip_rect().contains_rect(button);
            let enabled = exposed && available;
            let response = ui.interact(
                button,
                ui.scope_id().with(index),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, enabled, active, tooltip)
            });
            let color = axis.map_or(colors.ink, |axis| self.axis_color(axis));
            // Keep the axis hue in the label and keycap. Use the same neutral
            // selection and keyboard focus as the other tool controls.
            let (fill, outline) = palette.choice(response.widget_state(), active);
            let ink = if available {
                color.lerp_to_gamma(colors.ink, 0.35)
            } else {
                colors.muted
            };
            let font = if axis.is_some() {
                medium(text_size::BODY)
            } else {
                FontId::proportional(text_size::BODY)
            };
            let label =
                ui.painter()
                    .layout(label.into(), font, ink, (button.width() - 30.).max(1.));
            let group_width = label.size().x + 23.;
            let label_x = button.center().x - group_width * 0.5;
            let keycap = Rect::from_center_size(
                egui::pos2(label_x + group_width - 8.5, button.center().y),
                egui::vec2(17., 17.),
            );
            ui.painter().rect(
                button,
                8,
                fill,
                outline,
                egui::StrokeKind::Inside,
            );
            ui.painter().galley(
                egui::pos2(label_x, button.center().y - label.size().y * 0.5),
                label,
                ink,
            );
            ui.painter().rect(
                keycap,
                4,
                colors.canvas,
                Stroke::new(1., colors.border),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                keycap.center(),
                Align2::CENTER_CENTER,
                shortcut,
                FontId::proportional(text_size::SECONDARY),
                ink,
            );
            if exposed {
                let tooltip = if axis.is_some() && !available {
                    tr!("app.unlock_an_axis_before_locking_another_maximum_two")
                } else {
                    tooltip
                };
                if response.on_hover_text(tooltip).clicked() && enabled {
                    if let Some(axis) = axis {
                        self.toggle_axis_lock(axis, ui.ctx());
                    } else {
                        self.set_axis_lock(None, ui.ctx());
                    }
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    fn paint_viewport_notice(&self, ui: &egui::Ui, rect: Rect, view_bar: Rect) -> Option<Rect> {
        let prompt;
        let notice = if let Some(notice) = self.notice.as_ref().filter(|n|ui.input(|i| i.time) < n.until) {
            notice
        } else if let Some(text) = self.relation_prompt() {
            prompt = ViewportNotice {
                text,
                until: f64::INFINITY,
                placement: NoticePlacement::BelowControls,
            };
            &prompt
        } else {
            return None;
        };
        let colors = Palette::for_ui(ui);
        let painter = ui.painter().with_clip_rect(rect);
        let galley = painter.layout(
            notice.text.clone(),
            FontId::proportional(text_size::SECONDARY),
            colors.ink,
            (rect.width() - 64.).clamp(1., 600.),
        );
        let size = galley.size() + egui::vec2(24., 20.);
        let bubble = match notice.placement {
            NoticePlacement::Center => Rect::from_center_size(rect.center(), size),
            NoticePlacement::BelowControls => {
                let top = (rect.top() + 20.).max(view_bar.bottom() + 8.);
                Rect::from_min_size(egui::pos2(rect.left() + 20., top), size)
            }
        };
        painter.rect_filled(bubble, 7, colors.paper);
        painter.rect_stroke(
            bubble,
            7,
            Stroke::new(1., colors.border),
            egui::StrokeKind::Inside,
        );
        painter.galley(bubble.min + egui::vec2(12., 10.), galley, colors.ink);
        (notice.placement == NoticePlacement::BelowControls).then_some(bubble)
    }

    fn viewport_navigation_options(&mut self, ui: &mut egui::Ui) {
        match self.tool {
            Tool::Polygon => {
                ui.add(
                    egui::DragValue::new(&mut self.polygon_sides)
                        .range(3..=64)
                        .prefix(format!("{}: ", tr!("app.polygon_sides"))),
                )
                .on_hover_text(tr!("app.polygon_sides"));
            }
            Tool::Orbit => {
                if ui
                    .add(egui::Button::new(tr!("orbit.set_focus")).selected(self.setting_orbit_focus))
                    .on_hover_text(tr!("orbit.set_focus_hint"))
                    .clicked()
                {
                    self.setting_orbit_focus = !self.setting_orbit_focus;
                }
                let colors = Palette::for_ui(ui);
                let icon = crate::icons::origin_atom(colors.ink);
                crate::theme::select_box("orbit-origin")
                    .width(0.)
                    .selected_text((icon, self.orbit_origin.label()))
                    .show_ui(ui, |ui| {
                        for origin in sidebar::OrbitOrigin::ALL {
                            ui.selectable_value(&mut self.orbit_origin, origin, origin.label());
                        }
                    })
                    .response
                    .on_hover_text(tr!("orbit.pivot_hint"));
            }
            _ => {}
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "viewport_tests.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "touch_navigation_tests.rs"]
mod touch_navigation_tests;
