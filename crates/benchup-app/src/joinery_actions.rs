//! Scope and commit controls shared by new and saved joints.
use super::*;

impl BenchUpApp {
    fn joint_pair_ready(&mut self, ctx: &egui::Context) -> bool {
        let Some(pair) = self.joinery_edit_members() else {
            return false;
        };
        if !self.fastener_pair_eligible(ctx, pair) {
            return false;
        }
        // Eligibility concerns the boards. Keep Revert available if a later
        // change to the cut itself is invalid.
        let revision = self.document_revision(ctx);
        let settings = self.draft_settings().clone();
        self.joinery_dialog
            .orientations
            .supported(&self.doc.model, revision, pair, &settings);
        self.joinery_dialog.orientations.entries[&pair]
            .stock
            .is_some_and(|stock| !stock.has_face_contact() || settings.kind.supports_face_contact())
            || self.draft_extension(pair).is_some()
    }

    pub(super) fn update_joint_scope(&mut self, ctx: &egui::Context) {
        let mut peers = if !self.joint_pair_ready(ctx)
            || self.joinery_edit_members().and_then(|pair| self.draft_extension(pair)).is_some()
        {
            Vec::new()
        } else if let Some(edit) = &self.joinery_dialog.saved_edit {
            self.matching_joints(ctx, edit.id, &edit.original.clone())
                .into_iter()
                .map(Peer::Edit)
                .collect()
        } else {
            self.matching_contacts(
                ctx,
                self.joinery_edit_members().unwrap(),
                self.joinery.settings.depth_axis,
            )
        };
        peers.retain(|peer| peer.editable(self, ctx));
        self.joinery_dialog.peer_count = peers.len();
        if !self.joinery.apply_matching {
            peers.clear();
        }
        self.joinery_dialog.matching = peers;
    }

    fn joint_draft_dirty(&self) -> bool {
        if let Some(edit) = &self.joinery_dialog.saved_edit {
            return edit.members != edit.original.members
                || !matches!(&edit.original.operation, ConnectionOperation::Joinery(s) if *s == edit.settings);
        }
        if self.joinery_edit_members().and_then(|members| self.draft_extension(members)).is_some() {
            return true;
        }
        self.joinery_dialog
            .initial_creation
            .as_ref()
            .is_some_and(|(settings, reverse)| {
                *settings != self.joinery.settings || *reverse != self.joinery.reverse
            })
    }

    pub(super) fn revert_joint_draft(&mut self, ctx: &egui::Context) {
        if self.joinery_edit_members().and_then(|members| self.draft_extension(members)).is_some() {
            self.joinery.create_overlap = false;
        }
        self.joinery_dialog.pending = None;
        self.joinery_dialog.preview = None;
        if let Some(edit) = &self.joinery_dialog.saved_edit {
            self.joinery_dialog.saved_edit = SavedEdit::from_connection(edit.id, &edit.original);
        } else if let Some(initial) = &self.joinery_dialog.initial_creation {
            (self.joinery.settings, self.joinery.reverse) = initial.clone();
            self.update_joint_scope(ctx);
            self.refresh_joint_preview();
        }
        let revision = self.document_revision(ctx);
        self.inspect_joint(revision);
        ctx.request_repaint();
    }

    pub(in crate::app) fn wood_joinery_panel(&mut self, ui: &mut egui::Ui, fill_pane: bool) {
        if self.joinery_board_header(ui) {
            return;
        }
        if self.joinery_edit_members().is_some() {
            palette::group_separator(ui);
        }
        let ready = self.joint_pair_ready(ui.ctx());
        let saved = self.joinery_edit_members().and_then(|pair| self.saved_joint_for_pair(pair));
        let has_footer = ready || saved.is_some();
        let height = ui.available_height();
        let compact = height < 270.;
        let fixed_body = fill_pane
            && self.joinery_edit_members().is_some()
            && height >= 120.
            && ui.available_width() >= 180.;
        let footer_key = ui.make_persistent_id("joinery_actions_height");
        let measured_footer = ui.data(|data| data.get_temp::<f32>(footer_key));
        if fixed_body {
            let footer = if has_footer {
                measured_footer.unwrap_or(if !ready { 52. } else if compact { 120. } else { 166. })
            } else {
                0.
            };
            let body = ui.available_rect_before_wrap();
            let mut scroll_bounds = body;
            scroll_bounds.max.x = body.right().max(ui.clip_rect().right());
            // Extend only the scrollbar to the pane edge. Keep the right
            // gutter as content padding so fields still line up with Apply.
            let mut content_margin = ui.spacing().scroll.content_margin;
            content_margin.right = content_margin.right
                .saturating_add((scroll_bounds.right() - body.right()).round() as i8);
            let mut scroll_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("joinery_fields_viewport")
                    .max_rect(scroll_bounds),
            );
            scroll_ui.spacing_mut().scroll.bar_outer_margin = 0.;
            let key = "joinery_stage/editor/fields";
            let scroll = sidebar::restored_scroll_area(
                &scroll_ui,
                key,
                egui::ScrollArea::vertical()
                    .id_salt(key)
                    .content_margin(content_margin)
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.)
                    .max_height((height - footer).max(0.)),
            )
            .show(&mut scroll_ui, |ui| {
                self.wood_joinery_contents(ui);
                ui.add_space(6.);
            });
            ui.advance_cursor_after_rect(Rect::from_min_max(
                body.min,
                egui::pos2(body.right(), scroll.inner_rect.bottom()),
            ));
            sidebar::remember_scroll(ui.ctx(), key, scroll.state.clamped_offset());
        } else {
            self.wood_joinery_contents(ui);
        }
        let show_scope = self.joint_pair_ready(ui.ctx())
            && (self.joinery_dialog.saved_edit.is_some()
                || self.joinery_dialog.initial_creation.is_some());
        let saved = self.joinery_edit_members().and_then(|pair| self.saved_joint_for_pair(pair));
        if show_scope || saved.is_some() {
            let start = ui.next_widget_position().y;
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = if compact { 5. } else { 8. };
                palette::group_separator(ui);
                if show_scope {
                    self.joint_scope(ui, compact);
                }
                self.joint_actions(ui, show_scope, saved);
            });
            if fixed_body {
                let footer = ui.next_widget_position().y - start + ui.spacing().item_spacing.y;
                if measured_footer.is_none_or(|previous| (previous - footer).abs() > 0.5) || !has_footer {
                    ui.data_mut(|data| data.insert_temp(footer_key, footer));
                    ui.ctx().request_discard("Fit the joinery actions below the editor scroll area");
                }
            }
        }
    }

    fn joint_scope(&mut self, ui: &mut egui::Ui, compact: bool) {
        let ctx = ui.ctx().clone();
        let peers = self.joinery_dialog.peer_count;
        let all = peers > 0 && self.joinery.apply_matching;
        let members = self.joinery_edit_members().unwrap();
        let names = members
            .map(|id| stage_board_name(&self.doc.model, id))
            .join(" → ");
        let title = tr!("joinery.apply_matching", count = peers + 1);
        let hint = if peers == 0 {
            tr!("joinery.no_identical")
        } else if self.joinery_dialog.saved_edit.is_some() {
            tr!("joinery.identical_saved")
        } else {
            tr!("joinery.identical_contacts")
        };
        palette::group_heading(ui, tr!("joinery.apply_to"), None);
        let choose_all = ui
            .add_enabled_ui(peers > 0, |ui| scope_card(ui, all, &title, hint, compact))
            .inner;
        let choose_one = scope_card(ui, !all, tr!("joinery.only_this"), &names, compact);
        if (choose_all && !all) || (choose_one && all) {
            self.joinery.apply_matching = choose_all;
            self.update_joint_scope(&ctx);
            if self.joint_draft_dirty() && let Some(edit) = &self.joinery_dialog.saved_edit {
                self.refresh_saved_preview(&ctx, edit.id);
            } else if self.joinery_dialog.preview.is_some() {
                self.refresh_joint_preview();
                let revision = self.document_revision(&ctx);
                self.inspect_joint(revision);
            }
            ctx.request_repaint();
        }
    }

    fn joint_actions(&mut self, ui: &mut egui::Ui, show_edit_actions: bool, saved: Option<u64>) {
        let ctx = ui.ctx().clone();
        let members = self.joinery_edit_members().unwrap();
        let valid = self
            .joinery_dialog
            .preview
            .as_ref()
            .is_some_and(|p| p.result.is_ok())
            && self.joinery_dialog.pending.is_none()
            && self.active_defect(members).is_none();
        let dirty = self.joint_draft_dirty();
        let colors = ControlPalette::for_ui(ui);
        let delete = ui.vertical(|ui| {
            ui.visuals_mut().disabled_alpha = 0.42;
            ui.spacing_mut().button_padding.x = 4.;
            // Measure the translated labels with the same weights as the buttons.
            let width = ui.available_width();
            let gap = ui.spacing().item_spacing.x;
            let measure = |text: RichText| {
                egui::WidgetText::from(text)
                    .into_galley(ui, None, f32::INFINITY, egui::TextStyle::Button)
                    .size().x.ceil() + 2. * ui.spacing().button_padding.x + 2.
            };
            let remove = measure(RichText::new(tr!("common.delete")));
            // labeled_button reserves 16 points for the icon and a 6 point gap.
            let edit = 22. + measure(RichText::new(tr!("joinery.revert")))
                .max(measure(RichText::new(tr!("common.apply")).semibold()));
            let split = show_edit_actions && saved.is_some() && width < remove + 2. * (gap + edit);
            let delete = |app: &mut Self, ui: &mut egui::Ui| saved.is_some_and(|id| {
                let members = app.doc.model.connections[&id].members;
                let eligible = app.fastener_pair_eligible(&ctx, members);
                let button = egui::Button::new(tr!("common.delete"));
                let response = ui.add_enabled_ui(eligible, |ui| {
                    let width = if split { width } else if show_edit_actions { remove } else { 0. };
                    ui.add_sized([width, 30.], button.wrap())
                }).inner;
                if eligible {
                    response.clicked()
                } else {
                    response.on_disabled_hover_text(app.fastener_pair_block_reason(&ctx, members));
                    false
                }
            });
            if !show_edit_actions {
                return delete(self, ui);
            }
            let separate = split && delete(self, ui);
            let stack = width < 2. * edit + gap;
            let actions = |ui: &mut egui::Ui| {
                let delete = separate || (!split && delete(self, ui));
                let size = egui::vec2(if stack { width } else {
                    ((ui.available_width() - gap) * 0.5).max(1.)
                }, 30.);
                let revert = crate::icons::labeled_button("undo", tr!("joinery.revert"), colors.ink);
                if ui.add_enabled_ui(dirty, |ui| ui.add_sized(size, revert.wrap())).inner.clicked() {
                    self.revert_joint_draft(&ctx);
                }
                let apply = crate::icons::labeled_button(
                    "apply",
                    RichText::new(tr!("common.apply"))
                        .color(colors.surface)
                        .semibold(),
                    colors.surface,
                )
                .fill(colors.ink)
                .stroke(Stroke::NONE);
                if ui.add_enabled_ui(valid, |ui| ui.add_sized(size, apply.wrap())).inner.clicked() {
                    self.apply_joint_preview(&ctx);
                }
                delete
            };
            if stack { ui.vertical(actions).inner } else { ui.horizontal(actions).inner }
        }).inner;
        if delete && let Some(id) = saved {
            self.delete_saved_joint(id, &ctx);
        }
    }
}

fn scope_card(ui: &mut egui::Ui, checked: bool, title: &str, detail: &str, compact: bool) -> bool {
    let size = egui::vec2(ui.available_width(), if compact { 26. } else { 38. });
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), checked, title)
    });
    let colors = ControlPalette::for_ui(ui);
    let (fill, border) = colors.choice(response.widget_state(), checked);
    let stroke = if response.has_focus() {
        Stroke::new(1., colors.focus)
    } else if checked {
        Stroke::new(1., colors.hover_border)
    } else {
        border
    };
    let p = ui.painter();
    p.rect(rect.shrink(0.5), 8, fill, stroke, egui::StrokeKind::Inside);
    let center = rect.left_center() + egui::vec2(14., 0.);
    p.circle_stroke(center, 6., stroke);
    if checked {
        p.circle_filled(center, 3.5, colors.ink);
    }
    let mut truncated = compact;
    for (text, y, size, color) in [
        (title, if compact { 0. } else { -7. }, text_size::BODY, colors.ink),
        (detail, 7., text_size::SMALL, colors.muted),
    ] {
        if compact && y > 0. {
            break;
        }
        let mut job = egui::text::LayoutJob::simple(
            text.to_owned(),
            FontId::proportional(size),
            color,
            (rect.width() - 34.).max(1.),
        );
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = p.layout_job(job);
        truncated |= galley.elided;
        p.galley(
            egui::pos2(rect.left() + 26., center.y + y - galley.size().y * 0.5),
            galley,
            color,
        );
    }
    let clicked = response.clicked();
    if truncated {
        response.on_hover_text(format!("{title}\n{detail}"));
    }
    clicked
}

#[cfg(test)]
#[test]
fn saved_joint_action_labels_fit_localized_sidebars() {
    use crate::test_ui::ContextExt;
    use benchup_core::i18n::set_language;
    let (mut app, ctx, _) = super::tests::fixture();
    app.main_section = MainSection::Joinery;
    app.connection_sidebar_selection(&ctx);
    app.refresh_joint_preview();
    assert!(app.apply_joint_preview(&ctx));
    let id = *app.doc.model.connections.keys().next().unwrap();
    let mut issues = Vec::new();
    for locale in ["fr_FR", "en_US", "es_419", "it_IT", "pt_BR", "vi_VN", "zh_CN"] {
        set_language(locale);
        for width in [264., 210., 400.] {
            let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                ui.set_width(width);
                app.joint_actions(ui, true, Some(id));
            });
            for label in [tr!("common.delete"), tr!("joinery.revert"), tr!("common.apply")] {
                let fits = output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text)
                        if text.galley.text() == label && text.galley.rows.len() == 1
                        && text.pos.x + text.galley.size().x <= width + 1.)
                });
                if !fits {
                    issues.push((locale, width, label));
                }
            }
        }
    }
    set_language("en_US");
    assert!(issues.is_empty(), "{issues:?}");
}
