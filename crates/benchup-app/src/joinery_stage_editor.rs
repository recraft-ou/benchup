use super::*;

impl BenchUpApp {
    pub(in crate::app) fn joinery_quick_controls(
        &mut self,
        ui: &mut egui::Ui,
        modes: [&str; 2],
        explode: &str,
        explode_width: f32,
    ) {
        use crate::app::viewports::quick_views::{view_button, view_strip};
        view_strip(ui, |ui| {
            for (inside, label) in [true, false].into_iter().zip(modes) {
                if view_button(
                    ui,
                    label,
                    self.doc.display.x_ray == inside,
                    inside.then_some(palette::eye),
                )
                .clicked()
                {
                    self.doc.display.x_ray = inside;
                }
            }
        });
        if ui.available_size_before_wrap().x < explode_width {
            ui.end_row();
        }
        view_strip(ui, |ui| {
            ui.add_enabled_ui(self.joinery_dialog.members.is_some(), |ui| {
                if view_button(
                    ui,
                    explode,
                    self.doc.display.joinery_exploded,
                    Some(palette::move_arrows),
                )
                .clicked()
                {
                    self.toggle_joinery_explosion();
                }
            });
        });
    }

    pub(in crate::app) fn stage_view_controls(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        views: Rect,
    ) -> (Rect, Option<Rect>) {
        let options = self.viewport_options_bar(ui, rect, views);
        let ctx = ui.ctx();
        let members = self.joinery_edit_members();
        // The saved operation can reverse the pair's order as its editor opens.
        // Track the selected boards independently of that machining order.
        if self.tool == Tool::Orbit && self.joinery_dialog.framed_members != self.joinery_dialog.members {
            self.joinery_dialog.framed_members = self.joinery_dialog.members;
            if let Some(pair) = members && let Ok(options) = self.doc.model.prepare_joinery(pair) {
                let overlap = options.overlap();
                let span = (overlap.bounds.1 - overlap.bounds.0).length();
                let center = Self::joint_center(options);
                if self.doc.camera.distance > span * 8. || center.distance(self.doc.camera.target) > span * 2. {
                    self.focus_stage_joint(ctx);
                }
            }
        }
        // The locator models small furniture assemblies with board footprints.
        // Bound thumbnail work on large documents; full-scene navigation remains available.
        let mut overlays = options.map_or(views, |bar| views.union(bar));
        let mut status_space = rect.shrink(16.);
        status_space.min.y = overlays.bottom() + 16.;
        if rect.width() >= 460.
            && rect.height() >= 340.
            && self.doc.model.objects.len() <= 128
            && self.doc.model.vertices.len() <= 8192
            && let Some(members) = self.joinery_edit_members()
        {
            let top = options
                .filter(|bar| bar.top() >= views.bottom())
                .map_or(views.bottom(), |bar| bar.bottom());
            let location = egui::Area::new(egui::Id::unique("joinery_stage_location"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(views.left(), top + 16.))
                .movable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .corner_radius(12)
                        .inner_margin(10)
                        .show(ui, |ui| self.joinery_location(ui, members));
                });
            overlays = overlays.union(location.response.rect);
            status_space.min.x = location.response.rect.right() + 8.;
        }
        let mut below = overlays.bottom();
        if rect.width() > 660.
            && let Some(pair) = members
        {
            let names = pair.map(|id| {
                self.doc
                    .model
                    .objects
                    .get(&id)
                    .map(|o| o.name.clone())
                    .unwrap_or_default()
            });
            let label = names.join(" → ");
            let top = options.map_or(views.bottom(), |bar| bar.bottom()) + 16.;
            let caption = egui::Area::new(egui::Id::unique("joinery_pair_caption"))
                .order(egui::Order::Foreground)
                .pivot(Align2::RIGHT_TOP)
                .fixed_pos(egui::pos2(rect.right() - 16., top))
                .interactable(false)
                .movable(false)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(ui.visuals().panel_fill)
                        .stroke(palette::border(ui))
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            ui.set_max_width(rect.width() - 290.);
                            ui.add(egui::Label::new(label).truncate());
                        });
                });
            status_space.max.x = caption.response.rect.left() - 8.;
            below = below.max(caption.response.rect.bottom());
        }
        if members.is_some() && self.joinery_dialog.pending.is_some() {
            // Keep the status clear of both the locator and the board names.
            if status_space.width() < 180. {
                status_space = rect.shrink(16.);
                status_space.min.y = below + 8.;
            }
            egui::Area::new(egui::Id::unique("joinery_recalculating"))
                .order(egui::Order::Foreground)
                .pivot(Align2::CENTER_TOP)
                .fixed_pos(status_space.center_top())
                .constrain_to(rect)
                .interactable(false)
                .movable(false)
                .fade_in(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(egui::Spinner::new().size(18.));
                                ui.label(tr!("joinery.recalculating"));
                            });
                        });
                });
        }
        (overlays, self.tool_rail(ui, rect))
    }

    pub(in crate::app) fn toggle_joinery_explosion(&mut self) {
        self.doc.display.joinery_exploded = !self.doc.display.joinery_exploded;
        if self.doc.display.joinery_exploded {
            self.set_tool(Tool::Orbit);
        }
    }

    pub(super) fn select_joinery_boards(&mut self, ctx: &egui::Context) {
        self.doc.display.joinery_exploded = false;
        self.selected.clear();
        self.joinery_dialog = Default::default();
        self.set_tool(Tool::Select);
        self.interrupt_view_transition(ctx);
        self.fit(ctx);
    }

    pub(super) fn stage_board_pickers(
        &mut self,
        ui: &mut egui::Ui,
        ordered: [Option<u64>; 2],
    ) -> bool {
        let model = &self.doc.model;
        let mut picked = None;
        let mut hovered = None;
        for (index, role) in [
            tr!("core.joinery.first_board"),
            tr!("core.joinery.second_board"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut label = egui::text::LayoutJob::default();
            let font = egui::TextStyle::Body.resolve(ui.style());
            label.append(role, 0., egui::TextFormat::simple(font.clone(), palette::muted(ui)));
            label.append("\u{a0}\u{a0}●", 0., egui::TextFormat::simple(font, JOINERY_PART_COLORS[index]));
            inspector_field(ui, ("stage_board", index), label, |ui| {
                let name = |id| stage_board_name(model, id);
                let enabled = (index == 0 || ordered[0].is_some())
                    && self.history_preview.is_none()
                    && !self.project.blocked()
                    && !self.screenshot.open;
                ui.add_enabled_ui(enabled, |ui| {
                    let picker = crate::theme::select_box(("joinery_board", index))
                        .width(ui.available_width())
                        .truncate()
                        .selected_text(
                            ordered[index]
                                .map_or_else(|| tr!("joinery.choose_board").into(), name),
                        )
                        .show_ui(ui, |ui| {
                            for (&id, part) in &model.objects {
                                if Some(id) == ordered[1 - index]
                                    || model.entity_in_context(id) != Some(id)
                                    || model.is_hidden(id)
                                    || part
                                        .entities
                                        .iter()
                                        .any(|child| model.objects.contains_key(child))
                                    || model.selection_protected(&BTreeSet::from([id]))
                                {
                                    continue;
                                }
                                let option = ui.selectable_label(ordered[index] == Some(id), name(id));
                                if option.hovered() {
                                    hovered = Some(id);
                                }
                                if option.clicked() {
                                    picked = Some((index, id));
                                }
                            }
                        });
                    if picker.inner.is_none() && picker.response.hovered()
                        && let Some(id) = ordered[index]
                    {
                        hovered = Some(id);
                    }
                    picker.response
                })
                .inner
            });
        }
        self.outliner_hover.extend(hovered);
        let Some((index, id)) = picked else {
            return false;
        };
        let mut boards = ordered;
        boards[index] = Some(id);
        self.selected = boards.into_iter().flatten().collect();
        self.set_tool(Tool::Select);
        self.connection_sidebar_selection(ui.ctx());
        if let [Some(first), Some(second)] = boards {
            self.set_joinery_board_order([first, second]);
        }
        ui.ctx().request_repaint();
        true
    }

    pub(super) fn stage_saved_joint(&mut self, ui: &mut egui::Ui, id: u64, original: Connection) {
        let ConnectionOperation::Joinery(settings) = &original.operation else {
            return;
        };
        let ctx = ui.ctx().clone();
        if self
            .joinery_dialog
            .saved_edit
            .as_ref()
            .is_none_or(|edit| edit.id != id || edit.original != original)
        {
            self.joinery_dialog.pending = None;
            self.joinery_dialog.preview = None;
            self.joinery_dialog.saved_edit = SavedEdit::from_connection(id, &original);
        }
        let eligible = self.fastener_pair_eligible(&ctx, original.members);
        if !eligible {
            warning(ui, self.fastener_pair_block_reason(&ctx, original.members));
        }
        let revision = self.document_revision(&ctx);
        let edit = self.joinery_dialog.saved_edit.as_mut().unwrap();

        ui.add_enabled_ui(eligible, |ui| {
            palette::group_heading(ui, tr!("joinery.type_heading"), None);
            palette::selector(ui, &mut edit.settings.kind);
            fields(
                ui,
                self.doc.display.units,
                &mut edit.settings,
                &self.doc.model,
                edit.members,
                &mut self.joinery_dialog.orientations,
                revision,
                false,
                None,
            );
        });
        if ui.add_enabled(eligible, egui::Button::new(tr!("joinery.swap_parts"))).clicked() {
            edit.members.swap(0, 1);
        }
        let dirty = edit.members != original.members || &edit.settings != settings;
        self.update_joint_scope(&ctx);
        if dirty && eligible {
            self.refresh_saved_preview(&ctx, id);
        } else {
            self.joinery_dialog.pending = None;
            self.joinery_dialog.preview = None;
        }
        if let Some(stock) = self
            .joinery_dialog
            .orientations
            .entries
            .get(&original.members)
            .and_then(|e| e.stock)
            && self.draft_settings().kind == JointKind::MortiseTenon
        {
            let s = self.draft_settings();
            let overlap = stock.overlap();
            let units = self.doc.display.units;
            let span = overlap.bounds.1 - overlap.bounds.0;
            let length = s.tenon_length.unwrap_or(span[s.depth_axis]);
            sidebar::inspector_section(
                ui,
                tr!("joinery.machining"),
                "joinery_stage/machining_notes",
                false,
                |ui| {
                    ui.label(format!(
                        "{}  {} × {} × {}",
                        tr!("core.joinery.first_board"),
                        units.format_workshop_length(span[s.width_axis] * s.width_ratio),
                        units.format_workshop_length(span[3 - s.width_axis - s.depth_axis] * s.height_ratio),
                        units.format_workshop_length(length),
                    ));
                    ui.label(format!(
                        "{}  {}",
                        tr!("joinery.depth"),
                        units.format_workshop_length(length + s.mortise_extra_depth),
                    ));
                    if s.pegged {
                        ui.label(tr!("joinery.pegged", diameter = units.format_workshop_length(benchup_core::joinery::PEG_DIAMETER)));
                    }
                },
            );
        }
    }
}

impl BenchUpApp {
    fn annotation_frame(&self, members: [u64; 2]) -> Option<(benchup_core::joinery::JoineryOptions, [DVec3; 2])> {
        // Both rendering paths report the actual pose, even when the precision
        // renderer has already baked its translation into a temporary model.
        if let Some((stock, pose)) = self.scene_cache.detail_pose.filter(|(_, p)| p.members == members) {
            return Some((stock, pose.offsets()));
        }
        let stock = self.active_joint_preview().and_then(|p| p.extension).map(JoineryExtension::options)
            .or_else(|| self.joinery_dialog.orientations.entries.get(&members)?.stock)?;
        Some((stock, [DVec3::ZERO; 2]))
    }

    pub(in crate::app) fn stage_joint_labels(&mut self, ui: &egui::Ui, rect: Rect) {
        let Some(members) = self.joinery_edit_members() else {
            return;
        };
        let revision = self.document_revision(ui.ctx());
        self.inspect_joint(revision);
        let frame = self.annotation_frame(members);
        let p = ui.painter().with_clip_rect(rect);
        let offsets = frame.map_or([DVec3::ZERO; 2], |(_, offsets)| offsets);
        let defect = self.paint_defect(&p, rect, members, offsets);
        let mut occupied = Vec::<Rect>::with_capacity(6);
        let mut chip = |point: Pos2, text: String, color: Color32, alert: bool| {
            let padding = egui::vec2(13., 6.);
            let margin = 4.;
            let wrap_width = if alert {
                (rect.width() - padding.x - 2. * margin).max(1.)
            } else {
                f32::INFINITY
            };
            let text = p.layout(text, FontId::proportional(text_size::SMALL), color, wrap_width);
            let size = text.size() + padding;
            let inset = (size * 0.5 + egui::Vec2::splat(margin)).min(rect.size() * 0.5);
            let place = |dy| Rect::from_center_size(rect.shrink2(inset).clamp(point + egui::vec2(0., dy)), size);
            let bounds = [0., -24., 24., -48., 48., -72., 72.].into_iter().map(place)
                .find(|r| !occupied.iter().any(|b| b.intersects(*r))).unwrap_or_else(|| place(0.));
            occupied.push(bounds.expand(2.));
            if alert {
                p.rect_filled(bounds, 10, Color32::from_rgb(203, 45, 35));
            } else {
                p.rect(bounds, 6, ui.visuals().panel_fill,
                    Stroke::new(1., ui.visuals().widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
            }
            p.galley(bounds.center() - text.size() * 0.5, text, color);
            bounds.center()
        };
        if let Some((anchor, message)) = defect {
            let target = anchor - egui::vec2(0., 62.);
            p.line_segment([anchor, target], Stroke::new(1.3, Color32::from_rgb(203, 45, 35)));
            chip(target, message, Color32::WHITE, true);
        }
        let Some((stock, _)) = frame else { return; };
        let overlap = stock.overlap();
        let (lo, hi) = overlap.bounds;
        let size = hi - lo;
        let center = (lo + hi) * 0.5;
        let screen = |local, offset| {
            self.doc
                .camera
                .project(overlap.frame.world(local) + offset, dv(rect.size()))
                .map(|pt| rect.min + pv(pt))
        };
        for (index, id) in members.into_iter().enumerate() {
            let Some(board) = self.doc.model.objects.get(&id) else { continue; };
            let (a, b) = stock.board_bounds()[index];
            let direction = (a + b) * 0.5 - center;
            let local = center + direction.clamp_length_max(size.length() * 1.05);
            if let Some(pt) = screen(local, offsets[index]) {
                chip(pt, board.name.clone(), ui.visuals().text_color(), false);
            }
        }
        let s = self.draft_settings();
        if s.kind != JointKind::MortiseTenon {
            return;
        }
        let d = s.depth_axis;
        let u = s.width_axis;
        let v = 3 - d - u;
        let forward = stock.forward(d);
        let length = s.tenon_length.unwrap_or(size[d]);
        let mut start = center;
        start[d] = if forward { lo[d] } else { hi[d] };
        start[u] -= size[u] * s.width_ratio * 0.5;
        start[v] = lo[v] + size[v] * (1. - s.height_ratio) * s.shoulder_balance;
        let ink = if ui.visuals().dark_mode {
            Color32::LIGHT_RED
        } else {
            Color32::from_rgb(197, 56, 44)
        };
        for (axis, delta, offset) in [
            (
                d,
                if forward { length } else { -length },
                egui::vec2(0., -26.),
            ),
            (u, size[u] * s.width_ratio, egui::vec2(0., 24.)),
            (v, size[v] * s.height_ratio, egui::vec2(34., 0.)),
        ] {
            let mut end = start;
            end[axis] += delta;
            let (Some(a), Some(b)) = (screen(start, offsets[0]), screen(end, offsets[0])) else {
                continue;
            };
            let stroke = Stroke::new(0.85, ink);
            p.line_segment([a, a + offset], stroke);
            p.line_segment([b, b + offset], stroke);
            p.line_segment([a + offset, b + offset], stroke);
            let midpoint = a.lerp(b, 0.5) + offset;
            let label = chip(
                midpoint,
                self.doc.display.units.format_workshop_length(delta.abs()),
                ink, false,
            );
            if label.distance(midpoint) > 12. {
                p.line_segment([midpoint, label - (label - midpoint).normalized() * 10.], stroke);
            }
        }
    }
}
