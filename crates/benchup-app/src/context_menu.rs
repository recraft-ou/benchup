//! Shared entity menu and commands for the app bar, viewport, and Outliner.
use benchup_core::tr;
use super::*;

#[derive(Clone, Copy)]
pub(super) enum ContextAction {
    Rename,
    AutomaticFasteners,
    WoodJoinery,
    EditText,
    EditObject,
    CloseContext,
    Group,
    Component,
    Ungroup,
    Explode,
    Cut,
    Copy,
    CopyDimensions,
    Duplicate,
    Flip(FlipDirection),
    CleanAligned,
    AddKnekts,
    Paste,
    PasteInPlace,
    Delete,
    Hide,
    HideFromInspector,
    Unhide,
    Lock,
    Unlock,
    FinishSide,
    FinishAllSides,
    PrimaryFace,
    SecondaryFace,
    ZeroEnd,
    ClearReferenceFaces,
}

impl BenchUpApp {
    pub(super) fn select_context_target(&mut self, id: Option<u64>) {
        if !id.is_some_and(|id| self.selected.contains(&id)) {
            self.selected = id.into_iter().collect();
        }
    }

    fn copy_part_dimensions(&mut self, ctx: &egui::Context) {
        // Use the same part-local axes and project units as the Parts tooltip.
        // Measure only on activation, including when selecting a large assembly.
        let revision = self.document_revision(ctx);
        let model = &self.doc.model;
        let mut parts = self.selected.iter().filter_map(|id| model.objects.get(id)).peekable();
        let mut text = String::new();
        while let Some(part) = parts.next() {
            let id = part.id;
            let Some(size) = self.outliner_cache.part_size(model, revision, id) else {
                // Keep the clipboard unchanged instead of copying a partial list.
                self.say(ctx, tr!("app.measurements_unavailable"));
                return;
            };
            let multiple = !text.is_empty() || parts.peek().is_some();
            if !text.is_empty() {
                text.push('\n');
            }
            if multiple {
                let name = if part.name.trim().is_empty() {
                    tr!("outliner.entity_number", id = id)
                } else {
                    part.name.replace(['\t', '\r', '\n'], " ")
                };
                text.push_str(&name);
                text.push('\t');
            }
            text.push_str(&sidebar::format_part_size(size.lengths(), self.doc.display.units));
        }
        if text.is_empty() {
            return;
        }
        clipboard::copy_text(ctx, &text);
        self.say(ctx, tr!("system_info.copied"));
    }

    pub(super) fn context_action(&mut self, ctx: &egui::Context, action: ContextAction) {
        use ContextAction::*;
        // Placement needs a laid-out modeling viewport for picking and projection.
        if matches!(self.main_section, MainSection::CutList | MainSection::Estimate)
            && matches!(action, Duplicate | Paste | AutomaticFasteners)
        {
            self.switch_section_selection(MainSection::Design, true, ctx);
            self.pending_viewport_action = Some(action);
            ctx.request_repaint();
            return;
        }
        self.prune_design_machining_selection(ctx);
        let locked = self.doc.model.selection_protected(&self.selected);
        if !matches!(action, Copy | CopyDimensions) {
            self.last_move_copy = None;
            self.length_input.clear();
            self.measurement = None;
            self.drawing = None;
            self.modeling = None;
            self.gesture = None;
            self.line_start = None;
            self.line_group = None;
            self.snap = None;
        }
        match action {
            AutomaticFasteners => self.open_fasteners(ctx),
            WoodJoinery => self.open_joinery(ctx),
            Rename if !locked && self.selected.len() == 1 => {
                let id = *self.selected.first().unwrap();
                if let Some(object) = self.doc.model.objects.get(&id) {
                    self.object_rename = Some((id, object.name.clone()));
                    Self::request_name_input_focus(ctx, egui::Id::unique("rename_object_name"));
                }
            }
            EditText if !locked && self.selected.len() == 1 => {
                self.begin_text_edit(*self.selected.first().unwrap(), ctx);
            }
            EditObject => {
                if self.selected.len() == 1 {
                    self.enter_object(*self.selected.first().unwrap(), ctx);
                }
            }
            CloseContext => self.close_edit_context(ctx),
            Copy => self.copy_selection(ctx),
            CopyDimensions => self.copy_part_dimensions(ctx),
            Flip(direction) if self.quick_flip_visible() && self.quick_flip_enabled(ctx) => {
                self.apply_flip_direction(direction, ctx);
            }
            Duplicate if !locked && !self.selected.is_empty() => {
                let copy = self.doc.model.copy_entities(&self.selected);
                let before = self.doc.model.clone();
                let selected = self.doc.model.paste_entities(&copy, DVec3::ZERO);
                if !selected.is_empty() {
                    let previous_selection = std::mem::replace(&mut self.selected, selected);
                    if self.commit_changed_edit(tr!("context_menu.duplicate"), before, ctx) {
                        self.begin_moving_selection(ctx);
                    } else {
                        self.selected = previous_selection;
                    }
                }
            }
            AddKnekts if !locked => self.knekt_draft = Some(self.knekt_settings),
            CleanAligned if !locked && !self.selected.is_empty() => {
                let before = self.doc.model.clone();
                match self.doc.model.clean_collinear_vertices(&self.selected) {
                    Ok(0) => self.say(ctx, tr!("context_menu.no_redundant_aligned_vertices_in_the_selection")),
                    Ok(count) => {
                        self.finish_edit(tr!("context_menu.clean_aligned_vertices"), before, ctx);
                        self.say(ctx, tr!("context_menu.removed_redundant_vertices", count = count));
                    }
                    Err(error) => self.say(ctx, error),
                }
            }
            Cut if !locked => {
                self.copy_selection(ctx);
                self.erase_selected(ctx);
            }
            Delete if !locked => self.erase_selected(ctx),
            Group => self.begin_object_creation(ctx, false),
            Component => self.begin_object_creation(ctx, true),
            Paste | PasteInPlace => {
                let Some(clipboard) = self.clipboard.clone() else {
                    return;
                };
                self.set_tool(Tool::Select);
                if matches!(action, PasteInPlace) {
                    self.paste_at(ctx, &clipboard, DVec3::ZERO);
                } else {
                    let pos = self
                        .context_position
                        .take()
                        .or_else(|| ctx.input(|i| i.pointer.hover_pos()))
                        .filter(|p| self.viewport.contains(*p))
                        .unwrap_or(self.viewport.center());
                    self.prepare_picking();
                    let point = self
                        .infer_snap(pos, None, None, self.doc.snap_to_axes)
                        .map(|s| s.point)
                        .unwrap_or(clipboard.anchor);
                    self.paste_preview = Some(PastePreview { clipboard, point });
                    self.say(ctx, tr!("context_menu.click_to_place_the_copy_escape_to_cancel"));
                }
            }
            Ungroup | Explode if !locked => {
                let before = self.doc.model.clone();
                self.selected = self
                    .doc
                    .model
                    .dissolve_objects(&self.selected, matches!(action, Ungroup));
                self.finish_edit(
                    if matches!(action, Ungroup) {
                        tr!("context_menu.ungroup")
                    } else {
                        tr!("context_menu.explode")
                    },
                    before,
                    ctx,
                );
            }
            Hide | HideFromInspector | Lock
                if !locked
                    || (matches!(action, Lock)
                        && !self.doc.model.selection_locked(&self.selected)) =>
            {
                let keep_hidden = if matches!(action, HideFromInspector) {
                    let Some(id) = self.selected_part_id().filter(|&id| !self.doc.model.is_hidden(id)) else {
                        return;
                    };
                    if !self.selected_part_edit_allowed(ctx) {
                        return;
                    }
                    Some(id)
                } else {
                    None
                };
                let before = self.doc.model.clone();
                if matches!(action, Hide | HideFromInspector) {
                    self.doc.model.hidden.extend(&self.selected);
                    if keep_hidden.is_none() {
                        self.selected.clear();
                    }
                    self.hover = None;
                } else {
                    self.doc.model.locked.extend(&self.selected);
                }
                self.finish_context_state_edit_with_selection(
                    if matches!(action, Hide | HideFromInspector) {
                        tr!("context_menu.hide")
                    } else {
                        tr!("context_menu.lock")
                    },
                    before,
                    ctx,
                    keep_hidden,
                );
            }
            FinishSide | FinishAllSides if !locked => {
                self.set_finish_sides(matches!(action, FinishSide), ctx);
            }
            PrimaryFace | SecondaryFace | ZeroEnd | ClearReferenceFaces if !locked => {
                self.set_reference_faces(action, ctx);
            }
            Unlock => {
                let before = self.doc.model.clone();
                let ids = self.doc.model.expand_entities(&self.selected);
                self.doc.model.locked.retain(|id| !ids.contains(id));
                self.finish_context_state_edit(tr!("context_menu.unlock"), before, ctx);
            }
            Unhide => {
                let before = self.doc.model.clone();
                self.doc
                    .model
                    .hidden
                    .retain(|id| !self.selected.contains(id));
                self.finish_context_state_edit(tr!("context_menu.unhide"), before, ctx);
            }
            _ => {}
        }
    }
    /// Selected objects with everything in them, and the parts of selected faces.
    fn finish_side_parts(&self) -> BTreeSet<u64> {
        let model = &self.doc.model;
        let faces = self.selected.iter().filter(|id| model.faces.contains_key(id));
        model
            .expand_entities(&self.selected)
            .into_iter()
            .filter(|id| model.objects.contains_key(id))
            .chain(faces.filter_map(|id| model.parent(*id)))
            .collect()
    }

    /// Limit the finish of the selected faces' parts to the sides they look to,
    /// or finish the selected parts all round again.
    fn set_finish_sides(&mut self, limit: bool, ctx: &egui::Context) {
        use benchup_tools::{finish_sides, scene};
        let before = self.doc.model.clone();
        let mut sides: std::collections::BTreeMap<u64, Vec<DVec3>> = Default::default();
        if limit {
            for &face in self.selected.iter().filter(|id| before.faces.contains_key(id)) {
                let Some(owner) = before.parent(face) else { continue };
                let side = scene::outward_normal(&before, face)
                    .and_then(|normal| finish_sides::to_part(&before.objects[&owner], normal));
                let chosen = sides.entry(owner).or_default();
                chosen.extend(side.filter(|side| chosen.iter().all(|other| other.dot(*side) < 0.999)));
            }
        } else {
            sides.extend(self.finish_side_parts().into_iter()
                .filter(|id| !before.objects[id].surface_treatment.sides.is_empty())
                .map(|id| (id, Vec::new())));
        }
        for (id, sides) in sides {
            let object = self.doc.model.objects.get_mut(&id).unwrap();
            let mut settings = object.surface_treatment_override().unwrap_or(&self.time_estimates).clone();
            settings.sides = sides;
            object.surface_treatment = settings;
            object.surface_treatment_customized = true;
        }
        self.finish_edit(tr!("time_estimates.change_sanding_and_finishing"), before, ctx);
    }

    /// Lay the selected face's timber out from that face or end, or forget the choice.
    pub(super) fn set_reference_faces(&mut self, action: ContextAction, ctx: &egui::Context) {
        use benchup_tools::{finish_sides, scene};
        let before = self.doc.model.clone();
        if let ContextAction::ClearReferenceFaces = action {
            for id in self.finish_side_parts() {
                self.doc.model.objects.get_mut(&id).unwrap().reference_faces = Default::default();
            }
        }
        for &face in self.selected.iter().filter(|id| before.faces.contains_key(id)) {
            let Some(owner) = before.parent(face) else { continue };
            let Some(side) = scene::outward_normal(&before, face)
                .and_then(|normal| finish_sides::to_part(&before.objects[&owner], normal)) else { continue };
            let faces = &mut self.doc.model.objects.get_mut(&owner).unwrap().reference_faces;
            let slot = match action {
                ContextAction::PrimaryFace => &mut faces.primary,
                ContextAction::SecondaryFace => &mut faces.secondary,
                ContextAction::ZeroEnd => &mut faces.zero_end,
                _ => continue,
            };
            *slot = Some(side);
            // A new choice on the same axis replaces the old one.
            let chosen = *slot;
            for other in [&mut faces.primary, &mut faces.secondary, &mut faces.zero_end] {
                if *other != chosen && other.is_some_and(|other| other.dot(side).abs() > 0.5) {
                    *other = None;
                }
            }
        }
        self.finish_edit(tr!("context_menu.reference_faces"), before, ctx);
    }

    pub(super) fn context_menu(&mut self, response: &egui::Response) {
        self.context_menu_with(response, |app, ui| {
            app.face_svg_menu(ui);
            if app.main_section == MainSection::Design
                && !app.selected.is_empty()
                && app.selected.iter().all(|id| app.doc.model.objects.contains_key(id))
            {
                app.part_assignment_menus(ui);
            }
        });
    }

    pub(super) fn context_menu_with(
        &mut self,
        response: &egui::Response,
        extra: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        crate::menu::context(response, |ui| self.entity_menu(ui, extra));
    }

    pub(super) fn menu_item_icon(ui: &egui::Ui, icon: Option<&'static str>) -> egui::Atom<'static> {
        egui::Atom::paint(egui::Vec2::splat(ui.spacing().icon_width), move |ui, args| {
            if let Some(icon) = icon {
                icons::menu_icon(ui.painter(), args.rect.center(), icon);
            }
        })
    }

    pub(super) fn menu_item_button(
        ui: &egui::Ui,
        label: impl Into<egui::WidgetText>,
        icon: Option<&'static str>,
    ) -> egui::Button<'static> {
        egui::Button::new((Self::menu_item_icon(ui, icon), label.into()))
            .gap(ui.spacing().icon_spacing)
    }

    pub(super) fn menu_submenu(
        ui: &mut egui::Ui,
        label: &str,
        icon: Option<&'static str>,
        content: impl FnOnce(&mut egui::Ui),
    ) {
        egui::menu::SubMenuButton::from_button(
            Self::menu_item_button(ui, label, icon)
                .right_text(crate::menu::submenu_arrow()),
        )
        .ui(ui, content)
        .0
        .menu_press_target();
    }

    pub(super) fn menu_checkbox(
        ui: &mut egui::Ui,
        checked: &mut bool,
        label: &str,
    ) -> egui::Response {
        // Reserve the background before painting the checkbox and its label.
        let background = ui.painter().add(egui::Shape::Noop);
        let padding = ui.spacing().button_padding.x as i8;
        let row = ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
            egui::Layout::top_down_justified(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(padding, 0))
                    .show(ui, |ui| ui.control_checkbox(checked, label))
                    .inner
            },
        );
        let mut response = row.inner;
        let padding_response = row.response.interact(egui::Sense::click());
        let press = padding_response.menu_press_target();
        if (padding_response.clicked() || press == Some(MenuPress::Released)) && !response.clicked() {
            *checked = !*checked;
            response.mark_changed();
        }
        let response = response.union(padding_response);
        if press.is_some() || response.hovered() || response.has_focus() || response.is_pointer_button_down_on() {
            let visuals = if press.is_some() {
                &ui.visuals().widgets.hovered
            } else {
                ui.style().interact(&response)
            };
            ui.painter().set(
                background,
                egui::Shape::rect_filled(
                    response.rect,
                    visuals.corner_radius,
                    visuals.weak_bg_fill,
                ),
            );
        }
        response
    }

    pub(super) fn configure_entity_menu(ui: &mut egui::Ui) {
        ui.set_min_width(230.);
    }

    pub(super) fn entity_menu(
        &mut self,
        ui: &mut egui::Ui,
        extra: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        let mut action = None;
        let mut flip = None;
        Self::configure_entity_menu(ui);
        let selected = !self.selected.is_empty();
        let editable = selected && !self.doc.model.selection_protected(&self.selected);
        let objects = self
            .selected
            .iter()
            .any(|id| self.doc.model.objects.contains_key(id));
        let groups = self.selected.iter().any(|id| {
            self.doc
                .model
                .objects
                .get(id)
                .is_some_and(|o| o.kind == ObjectKind::Group)
        });
        let cut_list = self.main_section == MainSection::CutList;
        let knekts = self.knekts_offered(ui.ctx());
        let mut item = |ui: &mut egui::Ui, label: &str, enabled: bool, command| {
            if cut_list && !enabled {
                return;
            }
            let shortcut = match command {
                ContextAction::Cut => Some((egui::Modifiers::COMMAND, Key::X)),
                ContextAction::Copy => Some((egui::Modifiers::COMMAND, Key::C)),
                ContextAction::Paste => Some((egui::Modifiers::COMMAND, Key::V)),
                ContextAction::PasteInPlace => {
                    Some((egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::V))
                }
                ContextAction::Delete => Some((egui::Modifiers::NONE, Key::Delete)),
                _ => None,
            };
            let icon = match command {
                ContextAction::Rename => Some("rename"),
                ContextAction::EditObject => Some(if groups { "group" } else { "component" }),
                ContextAction::EditText => Some("text"),
                ContextAction::CloseContext => Some("close"),
                ContextAction::Group => Some("group"),
                ContextAction::Component => Some("component"),
                ContextAction::AutomaticFasteners => Some("connections/fasteners"),
                ContextAction::WoodJoinery => Some("connections/wood_joinery"),
                ContextAction::Cut => Some("cut"),
                ContextAction::Copy => Some("copy"),
                ContextAction::CopyDimensions => Some("dimension"),
                ContextAction::Duplicate => Some("duplicate"),
                ContextAction::Paste | ContextAction::PasteInPlace => Some("paste"),
                ContextAction::Delete => Some("delete"),
                ContextAction::Hide | ContextAction::HideFromInspector => Some("eye_closed"),
                ContextAction::Unhide => Some("eye"),
                ContextAction::Lock => Some("lock"),
                ContextAction::Unlock => Some("unlock"),
                ContextAction::CleanAligned => Some("clean_aligned"),
                ContextAction::Ungroup | ContextAction::Explode | ContextAction::AddKnekts
                | ContextAction::FinishSide | ContextAction::FinishAllSides
                | ContextAction::PrimaryFace | ContextAction::SecondaryFace
                | ContextAction::ZeroEnd | ContextAction::ClearReferenceFaces
                | ContextAction::Flip(_) => None,
            };
            let mut button = Self::menu_item_button(ui, label, icon);
            if let Some((modifiers, key)) = shortcut {
                button = crate::menu::with_shortcut(ui.ctx(), button, modifiers, key);
            }
            if ui.add_enabled(enabled, button).menu_activated() {
                action = Some(command);
                ui.close();
            }
        };
        item(
            ui,
            tr!("context_menu.rename"),
            editable && self.selected.len() == 1 && objects,
            ContextAction::Rename,
        );
        if !cut_list {
            if self.selected.len() == 1
                && self
                    .selected
                    .first()
                    .is_some_and(|id| self.doc.model.texts.contains_key(id))
            {
                item(ui, tr!("context_menu.edit_text"), editable, ContextAction::EditText);
            }
            if self.part_edit_mode_available() && self.selected.len() == 1 && objects {
                let object = &self.doc.model.objects[self.selected.first().unwrap()];
                let label = if object.kind == ObjectKind::Group {
                    tr!("context_menu.edit_group")
                } else {
                    tr!("context_menu.edit_component")
                };
                item(
                    ui,
                    label,
                    !self.doc.model.is_locked(object.id) && !self.doc.model.is_hidden(object.id),
                    ContextAction::EditObject,
                );
                ui.separator();
            }
            if self.doc.model.edit_context.is_some() {
                item(
                    ui,
                    tr!("context_menu.close_editing_context"),
                    true,
                    ContextAction::CloseContext,
                );
                ui.separator();
            }
            item(ui, tr!("context_menu.make_group"), editable, ContextAction::Group);
            item(ui, tr!("context_menu.create_component"), editable, ContextAction::Component);
            item(ui, tr!("context_menu.ungroup"), editable && groups, ContextAction::Ungroup);
            item(ui, tr!("context_menu.explode"), editable && objects, ContextAction::Explode);
            if self.quick_flip_visible() {
                let enabled = self.quick_flip_enabled(ui.ctx());
                Self::menu_submenu(ui, Tool::Flip.label(), Some("flip"), |ui| {
                    let menu = selection_toolbar::flip_menu(ui, self, enabled);
                    self.selection_toolbar.context_preview = menu.hovered;
                    flip = menu.clicked;
                });
            }
            ui.separator();
            if matches!(self.main_section, MainSection::Design | MainSection::Shaping)
                && let Some(members) = self.selected_fastener_pair(ui.ctx())
            {
                let label = self.saved_joint_for_pair(members).map_or_else(
                    || tr!("joinery.create_joinery").to_owned(),
                    |id| tr!("joinery.edit_wood_joint", id = id),
                );
                item(ui, &label, true, ContextAction::WoodJoinery);
                ui.separator();
            }
            if fasteners::AVAILABLE {
                let pair_editable = self.selected_fastener_pair(ui.ctx()).is_some();
                item(ui, tr!("context_menu.automatic_fasteners"), pair_editable, ContextAction::AutomaticFasteners);
                ui.separator();
            }
            item(ui, tr!("context_menu.cut"), editable, ContextAction::Cut);
            item(ui, tr!("context_menu.copy"), selected, ContextAction::Copy);
        }
        if objects {
            item(ui, tr!("context_menu.copy_dimensions"), true, ContextAction::CopyDimensions);
        }
        if !cut_list {
            item(ui, tr!("context_menu.duplicate"), editable, ContextAction::Duplicate);
            item(ui, tr!("context_menu.paste"), self.clipboard.is_some(), ContextAction::Paste);
            item(
                ui,
                tr!("context_menu.paste_in_place"),
                self.clipboard.is_some(),
                ContextAction::PasteInPlace,
            );
            item(ui, tr!("common.delete"), editable, ContextAction::Delete);
            ui.separator();
            item(
                ui,
                tr!("context_menu.clean_aligned_vertices"),
                editable,
                ContextAction::CleanAligned,
            );
            if knekts {
                item(ui, tr!("knekt.add_knekts_menu"), editable, ContextAction::AddKnekts);
            }
            ui.separator();
        }
        if !cut_list {
            let model = &self.doc.model;
            let faces = self.selected.iter().any(|id| {
                model.faces.contains_key(id) && model.parent(*id).is_some()
            });
            let one_sided = self.finish_side_parts().iter().any(|id| {
                !model.objects[id].surface_treatment.sides.is_empty()
            });
            if faces {
                item(ui, tr!("context_menu.finish_side"), editable, ContextAction::FinishSide);
            }
            if one_sided {
                item(ui, tr!("context_menu.finish_all_sides"), editable, ContextAction::FinishAllSides);
            }
            let referenced = self.finish_side_parts().iter().any(|id| {
                !model.objects[id].reference_faces.is_empty()
            });
            if faces {
                item(ui, tr!("context_menu.primary_face"), editable, ContextAction::PrimaryFace);
                item(ui, tr!("context_menu.secondary_face"), editable, ContextAction::SecondaryFace);
                item(ui, tr!("context_menu.zero_end"), editable, ContextAction::ZeroEnd);
            }
            if referenced {
                item(ui, tr!("context_menu.clear_reference_faces"), editable, ContextAction::ClearReferenceFaces);
            }
            if faces || one_sided || referenced {
                ui.separator();
            }
        }
        if self
            .selected
            .iter()
            .any(|id| self.doc.model.hidden.contains(id))
        {
            item(ui, tr!("context_menu.unhide"), selected, ContextAction::Unhide);
        } else {
            item(ui, tr!("context_menu.hide"), editable, ContextAction::Hide);
        }
        if self.doc.model.selection_locked(&self.selected) {
            item(ui, tr!("context_menu.unlock"), selected, ContextAction::Unlock);
        } else {
            item(ui, tr!("context_menu.lock"), selected, ContextAction::Lock);
        }
        extra(self, ui);
        if let Some(action) = action.or_else(|| flip.map(ContextAction::Flip)) {
            self.context_action(ui.ctx(), action);
            self.context_position = None;
        }
    }

    pub(super) fn rename_object_window(&mut self, ctx: &egui::Context) {
        let Some((id, mut name)) = self.object_rename.take() else {
            return;
        };
        if !self.doc.model.objects.contains_key(&id) {
            return;
        }
        let mut save = false;
        let mut cancel = false;
        let response = Modal::new("rename_object", 360.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(tr!("context_menu.rename_2"));
                ui.text_weak(tr!("context_menu.choose_a_name_for_this_object"));
            });
            modal.body(|ui| {
                ui.text_label(tr!("common.name"));
                let input = Self::name_input(ui, &mut name, egui::Id::unique("rename_object_name"));
                if name.len() > 1024 {
                    name.truncate(name.floor_char_boundary(1024));
                }
                save = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                let valid = !name.trim().is_empty();
                save = (primary_button(ui, tr!("common.save"), valid).clicked() || save) && valid;
            });
        });
        if save {
            self.rename_object(id, &name, ctx);
        } else if !cancel && !response.should_close() {
            self.object_rename = Some((id, name));
        }
    }

    fn rename_object(&mut self, id: u64, name: &str, ctx: &egui::Context) {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 1024
            || self.doc.model.selection_protected(&BTreeSet::from([id]))
            || !self.doc.model.objects.contains_key(&id)
        {
            return;
        }
        let before = self.doc.model.clone();
        self.doc.model.objects.get_mut(&id).unwrap().name = name.to_owned();
        self.finish_context_state_edit(tr!("context_menu.rename_2"), before, ctx);
    }
}
