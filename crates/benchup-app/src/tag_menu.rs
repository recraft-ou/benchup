//! Tags menu in the viewport toolbar.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
use benchup_core::tr;

const TAGS_SCROLL_KEY: &str = "toolbar_tags/results";

enum TagEdit {
    Assign(u64, bool),
    Visibility(u64, bool),
    Rename(u64, String),
    Delete(u64),
    Color(u64, Color32),
}

fn tag_row_button(ui: &mut egui::Ui, kind: &'static str, label: &str) -> egui::Response {
    let icon = egui::Atom::paint(egui::vec2(18., 18.), move |ui, args| {
        icons::line_icon(
            ui.painter(),
            args.rect.center(),
            kind,
            args.fallback_text_color,
        );
    });
    ui.add(egui::Button::new(icon).frame_when_inactive(false))
        .accessible_name(label)
        .on_hover_text(label)
}

fn tag_color_picker(ui: &mut egui::Ui, name: &str, color: &mut Color32) -> bool {
    let header_height = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), header_height),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if tag_row_button(ui, "close", tr!("tag_menu.close_color_editor")).clicked() {
                ui.close();
            }
            ui.add(
                crate::natural_text::Label::new(
                    RichText::new(tr!("tag_menu.color_2", name)).strong(),
                )
                .truncate(),
            );
        },
    );
    ui.spacing_mut().slider_width = (ui.available_width() - 24.).clamp(56., 288.);
    egui::color_picker::color_picker_color32(ui, color, egui::color_picker::Alpha::Opaque)
}

impl BenchUpApp {
    fn set_selection_tag_membership(
        &mut self,
        ctx: &egui::Context,
        tag: u64,
        assigned: bool,
    ) -> Result<(), &'static str> {
        let targets = if assigned {
            self.selected.clone()
        } else {
            self.selected
                .iter()
                .copied()
                .filter(|id| self.doc.model.entity_tags.get(id) == Some(&tag))
                .collect()
        };
        let before = self.doc.model.clone();
        self.doc
            .model
            .assign_tag(&targets, if assigned { Some(tag) } else { None })?;
        self.finish_context_state_edit(
            if assigned {
                tr!("tag_menu.assign_tag")
            } else {
                tr!("tag_menu.unassign_tag")
            },
            before,
            ctx,
        );
        Ok(())
    }

    pub(super) fn tags_contents(&mut self, ui: &mut egui::Ui, max_height: f32) {
        // Let new rows grow past the previous popup height.
        ui.set_max_height(max_height);
        ui.spacing_mut().item_spacing.y = 8.;
        let top = ui.cursor().top();
        self.add_tag_controls(ui);
        let height = (max_height - (ui.cursor().top() - top)).max(0.);
        let output = sidebar::restored_scroll_area(
            ui,
            TAGS_SCROLL_KEY,
            egui::ScrollArea::vertical()
                .id_salt(TAGS_SCROLL_KEY)
                .max_height(height)
                .min_scrolled_height(0.)
                .auto_shrink([false, true]),
        )
        .show(ui, |ui| self.tag_list(ui));
        sidebar::remember_scroll(ui.ctx(), TAGS_SCROLL_KEY, output.state.clamped_offset());
    }

    fn add_tag_controls(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        let add_label = tr!("tag_menu.add_tag");
        let add_width = ui
            .painter()
            .layout_no_wrap(
                add_label.into(),
                egui::TextStyle::Button.resolve(ui.style()),
                colors.ink,
            )
            .size()
            .x
            + 2. * ui.spacing().button_padding.x;
        let add = ui
            .horizontal(|ui| {
                let name_label = tr!("tag_menu.new_tag_name");
                let width =
                    (ui.available_width() - add_width - ui.spacing().item_spacing.x).max(32.);
                let input = ui
                    .add_sized(
                        [width, 30.],
                        egui::TextEdit::singleline(&mut self.new_tag_name)
                            .hint_text(name_label)
                            .align(Align2::LEFT_CENTER)
                            .char_limit(128),
                    )
                    .accessible_name(name_label);
                let submitted = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let has_name = !self.new_tag_name.trim().is_empty();
                let clicked = ui
                    .add_enabled(
                        has_name,
                        egui::Button::new(add_label)
                            .min_size(egui::vec2(add_width, 30.)),
                    )
                    .clicked();
                has_name && (clicked || submitted)
            })
            .inner;
        if add {
            let before = self.doc.model.clone();
            match self.doc.model.add_tag(&self.new_tag_name) {
                Ok(_) => {
                    self.new_tag_name.clear();
                    self.finish_context_state_edit(add_label, before, ui.ctx());
                }
                Err(error) => self.say(ui.ctx(), error),
            }
        }
    }

    fn tag_list(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        if self.doc.model.tags.is_empty() {
            crate::empty_state::EmptyState::new(
                tr!("tag_menu.no_tags_yet"),
                tr!("tag_menu.create_a_tag_above_to_organize_objects_and"),
            )
            .fit_content()
            .show(ui);
            return;
        }

        let protected = self.doc.model.selection_protected(&self.selected);
        let can_assign = !self.selected.is_empty() && !protected;
        let assignment_hint = if self.selected.is_empty() {
            tr!("tag_menu.select_objects_to_assign_tags")
        } else if protected {
            tr!("core.tags.unlock_the_selection_before_assigning_a_tag")
        } else {
            tr!("tag_menu.assign_this_tag_to_the_selection_untick_to")
        };
        ui.text_label(RichText::new(assignment_hint).small().color(colors.muted));
        ui.separator();

        let mut selection_counts = std::collections::HashMap::<u64, usize>::new();
        for id in &self.selected {
            if let Some(&tag) = self.doc.model.entity_tags.get(id) {
                *selection_counts.entry(tag).or_default() += 1;
            }
        }

        let width = ui.available_width();
        let status_width = (width * 0.19).min(72.);
        let control_width = (width * 0.10).min(30.);
        let mut table = InspectorTable::with_column_spacing(
            width,
            [
                Column::fixed(control_width),
                Column::flex(1.),
                Column::fixed(status_width),
                Column::fixed(status_width),
                Column::fixed(control_width),
                Column::fixed(control_width),
            ],
            4.,
        )
        .striped();
        table.header(
            ui,
            [
                "",
                tr!("common.name"),
                tr!("tag_menu.visibility"),
                tr!("tag_menu.assign_column"),
                "",
                "",
            ],
        );

        let mut rename = self
            .tag_rename
            .take()
            .filter(|(id, _)| self.doc.model.tags.contains_key(id));
        let mut edit = None;
        for tag in self.doc.model.tags.values() {
            let rename_id = egui::Id::unique(("rename_tag_name", tag.id));
            let editing = rename.as_ref().is_some_and(|(id, _)| *id == tag.id);
            let mut swatch = None;
            let row = table.row(ui, tag.id, |column, cell| match column {
                0 => {
                    let popup_id = cell.make_persistent_id("tag_color_picker");
                    let selected = egui::Popup::is_id_open(cell.ctx(), popup_id);
                    let rgb = Color32::from_rgb(tag.color[0], tag.color[1], tag.color[2]);
                    let button = cell
                        .add(egui::Button::new("").fill(rgb).stroke(Stroke::new(
                            if selected { 2. } else { 1. },
                            if selected {
                                colors.accent
                            } else {
                                colors.border
                            },
                        )))
                        .accessible_name(tr!("tag_menu.color", tag.name))
                        .on_hover_text(tr!("tag_menu.click_to_edit_the_tag_color"));
                    if button.interact_rect.is_positive() {
                        swatch = Some((button, popup_id));
                    }
                }
                1 => {
                    if let Some((_, name)) = rename.as_mut().filter(|(id, _)| *id == tag.id) {
                        let input = Self::name_input(cell, name, rename_id)
                            .accessible_name(tr!("tag_menu.rename", tag.name));
                        if input.lost_focus() && cell.input(|i| i.key_pressed(Key::Enter)) {
                            edit = Some(TagEdit::Rename(tag.id, name.clone()));
                        }
                        if input.has_focus()
                            && cell.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
                        {
                            rename = None;
                        }
                    } else if cell
                        .add(crate::natural_text::Label::new(&tag.name).truncate())
                        .on_hover_text(&tag.name)
                        .double_clicked()
                    {
                        rename = Some((tag.id, tag.name.clone()));
                        Self::request_name_input_focus(cell.ctx(), rename_id);
                    }
                }
                2 => {
                    let (kind, verb) = if tag.visible {
                        ("eye", tr!("tag_menu.hide"))
                    } else {
                        ("eye_closed", tr!("tag_menu.show"))
                    };
                    if tag_row_button(cell, kind, &tr!("tag_menu.tag", verb, tag.name)).clicked() {
                        edit = Some(TagEdit::Visibility(tag.id, !tag.visible));
                    }
                }
                3 => {
                    let count = selection_counts.get(&tag.id).copied().unwrap_or(0);
                    let mut assigned = count > 0 && count == self.selected.len();
                    let mixed = count > 0 && !assigned;
                    let checkbox_size =
                        egui::vec2(cell.available_width(), cell.spacing().interact_size.y);
                    let changed = cell
                        .allocate_ui_with_layout(
                            checkbox_size,
                            egui::Layout::left_to_right(egui::Align::Center)
                                .with_main_align(egui::Align::Center),
                            |ui| {
                                ui.add_enabled(
                                    can_assign,
                                    crate::theme::checkbox_widget(&mut assigned, "", mixed),
                                )
                                .accessible_name(tr!("tag_menu.assign", tag.name))
                                .on_disabled_hover_text(assignment_hint)
                                .on_hover_text(assignment_hint)
                                .changed()
                            },
                        )
                        .inner;
                    if changed {
                        edit = Some(TagEdit::Assign(tag.id, assigned));
                    }
                }
                4 => {
                    if editing {
                        if tag_row_button(cell, "save", tr!("tag_menu.save_name")).clicked()
                            && let Some((_, name)) = &rename
                        {
                            edit = Some(TagEdit::Rename(tag.id, name.clone()));
                        }
                    } else if tag_row_button(cell, "rename", &tr!("tag_menu.rename", tag.name))
                        .clicked()
                    {
                        rename = Some((tag.id, tag.name.clone()));
                        Self::request_name_input_focus(cell.ctx(), rename_id);
                    }
                }
                _ => {
                    if editing {
                        if tag_row_button(cell, "close", tr!("tag_menu.cancel_renaming")).clicked()
                        {
                            rename = None;
                        }
                    } else if tag_row_button(
                        cell,
                        "delete",
                        tr!("tag_menu.delete_tag_its_entities_become_untagged"),
                    )
                    .accessible_name(tr!("tag_menu.delete", tag.name))
                    .clicked()
                    {
                        edit = Some(TagEdit::Delete(tag.id));
                    }
                }
            });

            if let Some((button, popup_id)) = swatch {
                let screen = ui.ctx().content_rect();
                let width = (screen.width() - 24.).clamp(1., 250.);
                egui::Popup::menu(&button)
                    .id(popup_id)
                    .anchor(row.intersect(ui.clip_rect()))
                    .align(egui::RectAlign::RIGHT_START)
                    .gap(8.)
                    .width(width)
                    .style(Self::menu_style)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_width(width);
                        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                            ui.close();
                        }
                        egui::ScrollArea::vertical()
                            .max_height((screen.height() - 24.).max(1.))
                            .show(ui, |ui| {
                                let mut color =
                                    Color32::from_rgb(tag.color[0], tag.color[1], tag.color[2]);
                                if tag_color_picker(ui, &tag.name, &mut color) {
                                    edit = Some(TagEdit::Color(tag.id, color));
                                }
                            });
                    });
            }
        }
        self.tag_rename = rename;
        if let Some(edit) = edit {
            self.apply_tag_edit(ui.ctx(), edit);
        }
    }

    fn apply_tag_edit(&mut self, ctx: &egui::Context, edit: TagEdit) {
        if let TagEdit::Assign(id, assigned) = edit {
            if let Err(error) = self.set_selection_tag_membership(ctx, id, assigned) {
                self.say(ctx, error);
            }
            return;
        }

        let before = self.doc.model.clone();
        let action = match edit {
            TagEdit::Visibility(id, visible) => {
                self.doc.model.tags.get_mut(&id).unwrap().visible = visible;
                if visible {
                    tr!("tag_menu.show_tag")
                } else {
                    tr!("tag_menu.hide_tag")
                }
            }
            TagEdit::Rename(id, name) => {
                if let Err(error) = self.doc.model.rename_tag(id, &name) {
                    self.say(ctx, error);
                    return;
                }
                self.tag_rename = None;
                tr!("tag_menu.rename_tag")
            }
            TagEdit::Delete(id) => {
                self.doc.model.remove_tag(id);
                tr!("tag_menu.delete_tag")
            }
            TagEdit::Color(id, color) => {
                self.doc.model.tags.get_mut(&id).unwrap().color = [color.r(), color.g(), color.b()];
                tr!("tag_menu.tag_color")
            }
            TagEdit::Assign(..) => unreachable!(),
        };
        self.finish_context_state_edit(action, before, ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn tag_checkboxes_assign_and_remove_without_hiding_or_touching_other_tags() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let a = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let b = app
            .doc
            .model
            .add_edge(DVec3::Y, DVec3::Y + DVec3::X)
            .unwrap();
        let first = app.doc.model.add_tag("First").unwrap();
        let other = app.doc.model.add_tag("Other").unwrap();
        app.doc
            .model
            .assign_tag(&BTreeSet::from([a]), Some(first))
            .unwrap();
        app.doc
            .model
            .assign_tag(&BTreeSet::from([b]), Some(other))
            .unwrap();
        app.selected = BTreeSet::from([a, b]);
        let before = app.doc.model.clone();
        app.set_selection_tag_membership(&ctx, first, false)
            .unwrap();
        assert!(!app.doc.model.entity_tags.contains_key(&a));
        assert_eq!(app.doc.model.entity_tags.get(&b), Some(&other));
        assert!(app.doc.model.tags[&first].visible);
        assert!(app.doc.model.hidden.is_empty());
        app.undo(&ctx, false);
        assert_eq!(app.doc.model, before);
        app.selected = BTreeSet::from([a, b]);
        app.set_selection_tag_membership(&ctx, first, true).unwrap();
        assert_eq!(app.doc.model.entity_tags.get(&a), Some(&first));
        assert_eq!(app.doc.model.entity_tags.get(&b), Some(&first));
    }

    #[test]
    fn tag_eye_precedes_rename_and_visibility_is_undoable_and_saved() {
        fn frame(
            app: &mut BenchUpApp,
            ctx: &egui::Context,
            events: Vec<egui::Event>,
        ) -> egui::FullOutput {
            ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(340.);
                    app.tags_contents(ui, 700.);
                },
            )
        }

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let tag = app.doc.model.add_tag("Sample").unwrap();
        let other = app.doc.model.add_tag("Other").unwrap();
        app.doc
            .model
            .assign_tag(&BTreeSet::from([edge]), Some(tag))
            .unwrap();
        let mut nodes = std::collections::BTreeMap::new();
        for _ in 0..2 {
            let output = frame(&mut app, &ctx, vec![]);
            if let Some(update) = output.platform_output.accesskit_update {
                nodes.extend(update.nodes);
            }
        }
        let bounds = |name| {
            let rect = nodes
                .values()
                .find(|node| node.label() == Some(name))
                .unwrap()
                .bounds()
                .unwrap();
            Rect::from_min_max(
                Pos2::new(rect.x0 as f32, rect.y0 as f32),
                Pos2::new(rect.x1 as f32, rect.y1 as f32),
            )
        };
        let eye = bounds("Hide tag: Sample");
        let rename = bounds("Rename: Sample");
        assert!(eye.right() <= rename.left());
        assert!((eye.center().y - rename.center().y).abs() < 1.);

        for visible in [false, true] {
            for pressed in [true, false] {
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(eye.center()),
                        egui::Event::PointerButton {
                            pos: eye.center(),
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            assert_eq!(app.doc.model.tags[&tag].visible, visible);
            assert_eq!(app.doc.model.is_hidden(edge), !visible);
            assert!(app.doc.model.tags[&other].visible);
            assert_eq!(app.doc.model.entity_tags.get(&edge), Some(&tag));
            let restored = Document::from_json(&serde_json::to_string(&app.doc).unwrap()).unwrap();
            assert_eq!(restored.model.tags[&tag].visible, visible);
        }
        app.undo(&ctx, false);
        assert!(!app.doc.model.tags[&tag].visible);
        app.undo(&ctx, false);
        assert!(app.doc.model.tags[&tag].visible);
    }

    #[test]
    fn clicking_a_tag_swatch_opens_a_color_submenu() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.model.add_tag("Sample").unwrap();
        app.tags_menu_open = true;
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 720.));
        let frame = |app: &mut BenchUpApp, events| {
            ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| app.viewport_menus(ui));
                },
            )
        };
        let click = |app: &mut BenchUpApp, pos| {
            for pressed in [true, false] {
                frame(
                    app,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        let tag = *app.doc.model.tags.keys().next().unwrap();
        let original = app.doc.model.tags[&tag].color;
        ctx.enable_accesskit();
        let mut nodes = std::collections::BTreeMap::new();
        for _ in 0..4 {
            if let Some(update) = frame(&mut app, vec![]).platform_output.accesskit_update {
                nodes.extend(update.nodes);
            }
        }
        let swatch = nodes
            .values()
            .find(|node| node.label() == Some(&tr!("tag_menu.color", "Sample")))
            .unwrap()
            .bounds()
            .unwrap();
        let swatch = egui::pos2(
            ((swatch.x0 + swatch.x1) * 0.5) as f32,
            ((swatch.y0 + swatch.y1) * 0.5) as f32,
        );
        let parent_layer = ctx.layer_id_at(swatch).unwrap();
        let parent_rect = ctx.memory(|m| m.area_rect(parent_layer.id)).unwrap();
        click(&mut app, swatch);
        frame(&mut app, vec![]);
        let submenu = frame(&mut app, vec![]);
        let gradient = submenu
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.brush.is_some() && rect.rect.height() > 100. => {
                    Some(rect.rect.center())
                }
                _ => None,
            })
            .unwrap();
        let child_layer = ctx.layer_id_at(gradient).unwrap();
        assert_ne!(parent_layer, child_layer);
        assert!(screen.contains_rect(ctx.memory(|m| m.area_rect(child_layer.id)).unwrap()));
        assert_eq!(
            ctx.memory(|m| m.area_rect(parent_layer.id)).unwrap(),
            parent_rect
        );
        click(&mut app, gradient);
        assert_ne!(app.doc.model.tags[&tag].color, original);
        assert!(app.tags_menu_open && egui::Popup::is_id_open(&ctx, child_layer.id));

        frame(
            &mut app,
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(app.tags_menu_open);
        assert!(!egui::Popup::is_id_open(&ctx, child_layer.id));
        app.undo(&ctx, false);
        assert_eq!(app.doc.model.tags[&tag].color, original);
    }
}
