//! Checks reuses Design's retained GPU scene. Only the small set of visible
//! badge hit targets needs a screen position for egui input and label layout.
use super::*;
use crate::app::viewports::quick_views::{after_strip, view_button, view_strip, view_strip_width};
use benchup_core::{Projection, StandardView};
// These are egui hit targets over the scene. Use the existing picking
// hierarchy instead of stalling the GPU to read back its depth texture.
// Cache only the current layout (at most 48 short screen-space leaders).
#[derive(Default)]
pub(super) struct LeaderCache {
    key: Option<(Camera, Rect, u64, u64, bool)>,
    lines: BTreeMap<usize, (usize, Pos2, Pos2, Leader)>,
}

struct Leader {
    spans: Vec<(Pos2, Pos2, bool)>,
    behind: bool,
}

impl Leader {
    fn trace(at: Pos2, pin: Pos2, hidden: impl Fn(Pos2) -> bool) -> Self {
        // Check the interior too: both ends can be visible on opposite
        // sides of a narrow stile. Refine only the transitions.
        let steps = (at.distance(pin) / 2.).ceil().clamp(1., 64.) as usize;
        let mut behind = hidden(at);
        let mut spans = Vec::new();
        let mut start = at;
        let mut previous = at;
        for i in 1..=steps {
            let next = at.lerp(pin, i as f32 / steps as f32);
            if hidden(next) != behind {
                let (mut a, mut b) = (previous, next);
                for _ in 0..3 {
                    let mid = a.lerp(b, 0.5);
                    if hidden(mid) == behind {
                        a = mid;
                    } else {
                        b = mid;
                    }
                }
                let boundary = a.lerp(b, 0.5);
                spans.push((start, boundary, behind));
                start = boundary;
                behind = !behind;
            }
            previous = next;
        }
        spans.push((start, pin, behind));
        Self { spans, behind }
    }

    fn paint(&self, painter: &egui::Painter, color: Color32) {
        for &(a, b, behind) in &self.spans {
            if behind {
                painter.extend(egui::Shape::dashed_line(
                    &[a, b],
                    Stroke::new(1.5, color.gamma_multiply(0.85)),
                    4.,
                    3.,
                ));
            } else {
                painter.line_segment([a, b], Stroke::new(1.4, color));
            }
        }
    }
}

#[test]
fn design_checks_leader_can_pass_behind_a_leg_and_emerge() {
    let trace = |end| {
        Leader::trace(Pos2::ZERO, egui::pos2(end, 0.), |p| {
            (11. ..29.).contains(&p.x)
        })
    };
    let line = trace(52.);
    assert_eq!(
        line.spans.iter().map(|s| s.2).collect::<Vec<_>>(),
        [false, true, false]
    );
    assert!((line.spans[1].0.x - 11.).abs() < 0.2);
    assert!((line.spans[1].1.x - 29.).abs() < 0.2);
    assert!(!line.behind);
    assert!(trace(23.).behind);
}

impl BenchUpApp {
    pub(in crate::app) fn check_canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        self.viewport = rect;
        let c = Palette::for_ui(ui);
        ui.painter().rect_filled(rect, 0, c.canvas);
        let ctx = ui.ctx().clone();
        let inner = rect.shrink(8.);
        let tabs = self.design_tabs(ui, inner);
        if self.checks.report.boards.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() / 2. - 65.).max(0.));
                ui.heading(tr!("checks.project"));
                ui.text_weak(tr!("checks.empty"));
                if self.doc.model == Model::default()
                    && primary_button(ui, tr!("checks.insert"), true).clicked()
                {
                    self.insert_bench(&ctx);
                }
                if let Some(e) = &self.checks.error {
                    ui.label(e);
                }
                if ui.button(tr!("cutting_view.parts")).clicked() {
                    self.checks.options.active = false;
                }
            });
            return;
        }
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        // Keep the detached pose alive for the return trip as well. The
        // target changes immediately, so another click can reverse mid-flight.
        let target = self.checks.options.mode == Mode::Exploded;
        let amount = self.separation(&ctx, "checks/explosion-motion", target);
        self.checks.separation = amount;
        if target || (amount > 0. && self.checks.exploded.is_some()) {
            let after = self.checks.showing_after();
            if self
                .checks
                .exploded
                .as_ref()
                .is_none_or(|pose| pose.after != after)
            {
                let source = if after {
                    self.checks.preview.as_ref().unwrap()
                } else {
                    &self.doc.model
                };
                self.checks.exploded = Exploded::new(source, after);
                if self.checks.exploded.is_none() {
                    self.checks.options.mode = Mode::Model;
                    self.say(&ctx, tr!("design.need_parts"));
                }
            }
        } else {
            self.checks.exploded = None;
            self.checks.exploded_camera = None;
        }
        let mode = self.checks.options.mode;
        let moving = self.checks.exploded.is_some() && (amount < 1. || !target);
        // Match Parts inspection: navigating separated boards must not
        // overwrite the assembled camera or the project's saved view.
        let assembled = self.checks.exploded.is_some().then(|| {
            let camera = self.checks.exploded_camera.take().unwrap_or_else(|| {
                self.checks.fit = true;
                self.doc.camera.clone()
            });
            std::mem::replace(&mut self.doc.camera, camera)
        });
        let finding = self.checks.current().cloned();
        if self.checks.fit && (!moving || target) {
            let bounds = if let Some(model) = self.checks.exploded_model() {
                model.bounds()
            } else if mode == Mode::Isolate {
                finding.as_ref().and_then(|f| {
                    self.doc
                        .model
                        .selection_bounds(&f.parts.iter().copied().collect())
                })
            } else {
                None
            }
            .or_else(|| self.doc.model.bounds());
            self.doc
                .camera
                .fit_with_bottom_inset(bounds, dv(rect.size()), 52.);
            self.doc.camera.distance *= 0.87;
            self.checks.fit = false;
            self.camera_changed(&ctx);
        }
        if self.checks.options.orbit {
            response.clone().on_hover_cursor(if response.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        }
        let touch = self.touch_viewport_zoom(&ctx, &response);
        let enabled = !moving && !touch && self.viewport_gestures_allowed(&ctx, &response);
        let compass = response
            .hover_pos()
            .is_some_and(|pos| self.compass_contains(pos));
        if response.drag_started() || !response.dragged() {
            self.checks.orbit_pivot = None;
        }
        if enabled {
            self.trackpad_viewport_navigation(&ctx, &response);
            let button = [egui::PointerButton::Primary, egui::PointerButton::Middle]
                .into_iter()
                .find(|b| response.dragged_by(*b));
            if let Some(button) = button {
                let mut pivot = self.checks.orbit_pivot.take();
                self.navigate(&ctx, dv(response.drag_delta()), &mut pivot, Some(button));
                self.checks.orbit_pivot = pivot;
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if response.hovered() && !compass {
                self.zoom_viewport(&ctx);
            }
        }
        crate::menu::context(&response, |ui| {
            Self::configure_entity_menu(ui);
            Self::menu_checkbox(ui, &mut self.doc.display.check_x_ray, tr!("sidebar.x_ray"));
            Self::menu_checkbox(
                ui,
                &mut self.doc.display.check_markers,
                tr!("checks.markers"),
            );
            ui.separator();
            if ui
                .add(Self::menu_item_button(ui, tr!("drawings.fit"), Some("fit")))
                .clicked()
            {
                self.checks.fit = true;
                ui.close();
            }
        });
        let select = enabled && !compass && !self.checks.options.orbit && !response.dragged();
        let click = select && response.clicked();
        let pointer = if click {
            response.interact_pointer_pos()
        } else if select {
            response.hover_pos()
        } else {
            None
        };
        // Use the same eased fraction for the camera, board transforms and
        // issue anchors. Never save an intermediate camera as either endpoint.
        let destination = assembled.as_ref().filter(|_| moving).map(|original| {
            let sample = viewports::ViewTransition::interpolate(original, &self.doc.camera, amount);
            std::mem::replace(&mut self.doc.camera, sample)
        });
        self.paint_checks_model(ui, rect, finding.as_ref(), pointer, click);
        self.paint_compass(ui, &response);
        if let Some(camera) = destination {
            self.doc.camera = camera;
        }
        let area = |key: &'static str, align: Align2, pos: Pos2| {
            egui::Area::new(egui::Id::unique(key))
                .movable(false)
                .order(egui::Order::Foreground)
                .pivot(align)
                .fixed_pos(pos)
                .constrain_to(rect)
                .enabled(ui.is_enabled())
        };

        let views = [
            (None, tr!("viewports.three_d")),
            (Some(StandardView::Front), tr!("core.camera.front")),
            (Some(StandardView::Right), tr!("viewports.side")),
            (Some(StandardView::Top), tr!("core.camera.top")),
        ];
        let start = after_strip(
            inner,
            tabs,
            view_strip_width(ui, views.map(|(_, name)| name)),
        );
        let bar = area("checks/views", Align2::LEFT_TOP, start)
            .constrain(false)
            .show(&ctx, |ui| {
                ui.set_max_width(inner.right() - start.x);
                view_strip(ui, |ui| {
                    for (v, name) in views {
                        if view_button(ui, name, self.doc.camera.standard_view() == v, None)
                            .clicked()
                        {
                            if let Some(view) = v {
                                self.doc.camera.set_standard_view(view);
                            } else {
                                self.doc.camera.yaw = -1.04;
                                self.doc.camera.pitch = 0.39;
                            }
                            self.doc.camera.projection = Projection::Parallel;
                            self.checks.fit = true;
                        }
                    }
                });
            });
        let left = tabs.union(bar.response.rect);
        let modes = [
            (Mode::Model, tr!("app.model")),
            (Mode::Isolate, tr!("checks.isolate")),
        ];
        let mode_width = view_strip_width(ui, modes.map(|(_, name)| name));
        let exploded = mode == Mode::Exploded;
        let label = if exploded {
            tr!("design.reassemble")
        } else {
            tr!("design.exploded_view")
        };
        // Reserve room for both labels so Model/Isolate stays put when
        // the action changes between Exploded view and Reassemble.
        let explode_width = view_strip_width(ui, [tr!("design.exploded_view")])
            .max(view_strip_width(ui, [tr!("design.reassemble")]))
            + 20.;
        let row_width = mode_width + 6. + explode_width;
        let mut right = inner.right_top();
        if left.right() + 6. + row_width > inner.right() {
            right.y = left.bottom() + 6.;
        }
        let stacked = row_width > inner.width();
        let mode_pos = if stacked {
            right
        } else {
            right - egui::vec2(explode_width + 6., 0.)
        };
        let mode_bar = area("checks/mode", Align2::RIGHT_TOP, mode_pos).show(&ctx, |ui| {
            view_strip(ui, |ui| {
                for (v, label) in modes {
                    if view_button(ui, label, mode == v, None).clicked() && mode != v {
                        self.checks.options.mode = v;
                        self.checks.fit = mode == Mode::Isolate || v == Mode::Isolate;
                    }
                }
            });
        });
        if stacked {
            right.y = mode_bar.response.rect.bottom() + 6.;
        }
        let explode_bar = area("checks/explode", Align2::RIGHT_TOP, right).show(&ctx, |ui| {
            ui.set_max_width(inner.width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            view_strip(ui, |ui| {
                if self.checks.options.mode == Mode::Isolate {
                    ui.disable();
                }
                if viewports::quick_views::view_button_sized(
                    ui,
                    label,
                    exploded,
                    Some(joinery::move_arrows),
                    explode_width,
                )
                .on_hover_text(tr!("design.inspection_hint"))
                .clicked()
                {
                    self.checks.options.mode = if exploded {
                        Mode::Model
                    } else {
                        Mode::Exploded
                    };
                    self.checks.fit = false;
                }
            });
        });
        if self.checks.preview.is_some() {
            area(
                "checks/compare",
                Align2::CENTER_TOP,
                egui::pos2(inner.center().x, explode_bar.response.rect.bottom() + 8.),
            )
            .show(&ctx, |ui| {
                view_strip(ui, |ui| {
                    for (v, label) in [(true, tr!("checks.before")), (false, tr!("checks.after"))] {
                        if view_button(ui, label, self.checks.options.before == v, None).clicked() {
                            self.checks.options.before = v;
                            self.checks.refresh_outlines();
                            self.checks.isolated = None;
                        }
                    }
                });
            });
        }
        if rect.width() > 520. && rect.height() > 550. {
            let center = inner.center_bottom() - egui::vec2(0., 100.);
            let galley = ui.painter().layout_no_wrap(
                tr!("checks.hint").to_owned(),
                FontId::proportional(11.5),
                Color32::WHITE,
            );
            let hint = Rect::from_center_size(center, galley.size());
            ui.painter().rect_filled(
                hint.expand2(egui::vec2(10., 6.)),
                13,
                Color32::from_black_alpha(182),
            );
            ui.painter().galley(hint.min, galley, Color32::WHITE);
        }
        self.tool_rail(ui, rect);
        if let Some(original) = assembled {
            self.checks.exploded_camera = Some(std::mem::replace(&mut self.doc.camera, original));
        }
    }
    fn paint_checks_model(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        f: Option<&Finding>,
        pointer: Option<Pos2>,
        click: bool,
    ) {
        let parts: BTreeSet<_> = f
            .into_iter()
            .flat_map(|f| f.parts.iter().copied())
            .collect();
        let isolate = self.checks.options.mode == Mode::Isolate
            && self.checks.exploded.is_none()
            && !parts.is_empty();
        let proposal = self.checks.showing_after();
        // Isolate is a render-only copy, never a visibility edit. The preview
        // is moved through the same slot as an ordinary history inspection.
        if isolate {
            if self.checks.isolated.is_none() {
                let source = if proposal {
                    self.checks.preview.as_ref().unwrap()
                } else {
                    &self.doc.model
                };
                let mut sub = source.copy_entities(&parts);
                sub.edit_context = None;
                self.checks.isolated = Some(sub);
            }
            self.history_preview = self.checks.isolated.take();
        } else if proposal && self.checks.exploded_model().is_none() {
            self.history_preview = self.checks.preview.take();
        }
        let previous = self.doc.display.clone();
        let d = &mut self.doc.display;
        d.axes = false;
        d.hidden_objects = false;
        d.grid &= !isolate;
        d.grain_direction = false;
        d.wood_joinery = false;
        d.selected_dimensions = false;
        d.x_ray = d.check_x_ray;
        d.section_cuts = false;
        d.section_planes = false;

        // The list was painted first. Invalidate it on exit as well as entry.
        if pointer.is_none() && self.checks.hovered_part.take().is_some() {
            ui.ctx().request_repaint();
        }
        let hover = self.hover.take();
        self.paint_scene_with_background(ui, rect, true, false, None);

        let evaluated = self.checks.exploded_model().is_some()
            || self.history_preview.is_some()
            || !self.doc.model.connections.is_empty()
            || !self.doc.model.routes.is_empty();
        // Picking after rendering keeps hover and clicks on the same evaluated
        // geometry. Only a change of board needs another appearance pass.
        let picked = pointer.and_then(|pos| self.review_part_at(rect, pos, evaluated));
        if picked.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if self.checks.hovered_part != picked {
            self.checks.hovered_part = picked;
            ui.ctx().request_repaint();
        }
        // review_part_at already updated this cache when a pointer was present.
        if pointer.is_none()
            && (self.doc.display.check_markers || isolate || self.checks.exploded_model().is_some())
        {
            let (faces, picking) = if evaluated {
                (&self.render_face_cache, &mut self.render_picking_cache)
            } else {
                (&self.face_cache, &mut self.picking_cache)
            };
            picking.set_display(&self.doc.display);
            picking.update(faces);
        }
        self.hover = hover;
        self.doc.display = previous;
        if isolate {
            self.checks.isolated = self.history_preview.take();
        } else if proposal && self.checks.exploded_model().is_none() {
            self.checks.preview = self.history_preview.take();
        }
        let previous_marker = self.checks.hovered_marker.take();
        if self.doc.display.check_markers {
            self.check_markers(ui, rect, evaluated);
        }
        if previous_marker != self.checks.hovered_marker {
            ui.ctx().request_repaint();
        }
        if click {
            if let Some(part) = picked {
                self.checks.select_part(part);
            } else {
                self.checks.focused_parts.clear();
            }
            ui.ctx().request_repaint();
        }
    }

    fn review_part_at(&mut self, rect: Rect, pos: Pos2, evaluated: bool) -> Option<u64> {
        // Use the same cached geometry the renderer just drew, including
        // machined faces, nested boards, isolated parts and proposed fixes.
        let model = self.render_model.shared();
        let (faces, entities, picking) = if evaluated {
            (
                &self.render_face_cache,
                &self.render_entity_cache,
                &mut self.render_picking_cache,
            )
        } else {
            (
                &self.face_cache,
                &self.entity_cache,
                &mut self.picking_cache,
            )
        };
        picking.set_display(&self.doc.display);
        picking.update(faces);
        let hit = picking.pick_hit(
            &model,
            faces,
            entities,
            &self.doc.camera,
            dv(rect.size()),
            dv(pos - rect.min),
            8.,
            true,
            false,
        )?;
        std::iter::successors(Some(hit.primitive), |&id| entities.parent(id))
            .chain([hit.target])
            .find(|id| self.checks.review_parts.contains(id))
    }
    fn check_markers(&mut self, ui: &mut egui::Ui, rect: Rect, evaluated: bool) {
        let (faces, entities, picking) = if evaluated {
            (
                &self.render_face_cache,
                &self.render_entity_cache,
                &self.render_picking_cache,
            )
        } else {
            (&self.face_cache, &self.entity_cache, &self.picking_cache)
        };
        let c = &mut self.checks;
        let key = (
            self.doc.camera.clone(),
            rect,
            faces.revision(),
            entities.revision(),
            evaluated,
        );
        if c.leaders.key.as_ref() != Some(&key) {
            c.leaders.key = Some(key);
            c.leaders.lines.clear();
        }
        let after = c.showing_after();
        let moving = c.exploded.is_some() && c.separation < 1.;
        let p = Palette::for_ui(ui);
        let view = self.doc.camera.view(dv(rect.size()));
        let painter = ui.painter().with_clip_rect(rect);
        let mut pick = None;
        let mut centers = Vec::<Pos2>::new();
        // Bound the number of egui targets even on dense imports. The current
        // finding always has priority. All results remain in the sidebar.
        for (idx, f) in c
            .report
            .findings
            .iter()
            .enumerate()
            .filter(|(i, f)| *i == c.selected && !after && f.pending())
            .chain(c.report.findings.iter().enumerate().filter(|(i, f)| {
                c.options.mode != Mode::Isolate && *i != c.selected && f.pending()
            }))
            .take(48)
        {
            let anchor = if let Some(pose) = &c.exploded {
                let Some(point) = pose.anchor(f, c.separation) else {
                    continue;
                };
                point
            } else {
                f.anchor
            };
            let Some(projected) = view.project_depth(anchor) else {
                continue;
            };
            let at = rect.min + pv(projected.truncate());
            if !rect.contains(at) {
                continue;
            }
            let sign = if at.x > rect.center().x { 1. } else { -1. };
            let above = if at.y < rect.center().y { -1. } else { 1. };
            let bounds = rect.shrink2(egui::vec2(20., 85.));
            if !bounds.is_positive() {
                return;
            }
            let Some(pin) = [
                (52., 56.),
                (30., -58.),
                (-42., 50.),
                (-66., -36.),
                (0., 80.),
            ]
            .into_iter()
            .map(|(dx, dy)| bounds.clamp(at + egui::vec2(dx * sign, dy * above)))
            .find(|v| centers.iter().all(|o| o.distance(*v) > 32.)) else {
                continue;
            };
            centers.push(pin);
            let res = ui
                .interact(
                    Rect::from_center_size(pin, Vec2::splat(30.)),
                    ui.make_persistent_id(("checks/badge", idx)),
                    if moving {
                        Sense::hover()
                    } else {
                        Sense::click()
                    },
                )
                .accessible_name(title(f.kind))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let color = tint(f, p);
            let slot = centers.len() - 1;
            if !c
                .leaders
                .lines
                .get(&slot)
                .is_some_and(|(id, a, b, _)| *id == idx && *a == at && *b == pin)
            {
                let owners = f.parts.iter().copied().collect();
                let line = Leader::trace(at, pin, |pos| {
                    // While the GPU moves parts, the picking hierarchy still
                    // describes the final pose. Resume depth queries on arrival.
                    self.scene_cache.explosion.is_none()
                        && picking.leader_occluded(
                            faces,
                            entities,
                            &view,
                            dv(pos - rect.min).extend(projected.z),
                            &owners,
                        )
                });
                c.leaders.lines.insert(slot, (idx, at, pin, line));
            }
            let line = &c.leaders.lines[&slot].3;
            line.paint(&painter, color);
            painter.circle(at, 3., color, Stroke::new(1., Color32::WHITE));
            // Fade the disk more than the numeral. Keep the same click target
            // and restore full contrast when the pointer reaches the badge.
            if res.hovered() && !moving {
                c.hovered_marker = Some(idx);
            }
            let linked = res.hovered() || c.linked(idx, f);
            let faded = line.behind && !linked;
            let opacity = if faded { 0.68 } else { 1. };
            painter.circle(
                pin,
                if linked {
                    16.
                } else if idx == c.selected {
                    14.
                } else {
                    12.
                },
                color.gamma_multiply(opacity),
                Stroke::new(2., Color32::WHITE.gamma_multiply(opacity)),
            );
            painter.text(
                pin,
                Align2::CENTER_CENTER,
                (idx + 1).to_string(),
                FontId::proportional(13.),
                Color32::WHITE.gamma_multiply(if faded { 0.9 } else { 1. }),
            );
            if idx == c.selected && f.measure > 0. {
                let label = mm(if f.kind == Thin {
                    f.size - f.measure
                } else {
                    f.measure
                });
                let x = if pin.x > rect.right() - 105. {
                    -53.
                } else {
                    53.
                };
                let r = Rect::from_center_size(pin + egui::vec2(x, 0.), egui::vec2(72., 27.));
                painter.rect_filled(r, 6, p.surface);
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(12.),
                    color,
                );
            }
            if res.on_hover_text(title(f.kind)).clicked() {
                pick = Some(idx);
            }
        }
        if let Some(i) = pick {
            c.select(i);
        }
    }
}
