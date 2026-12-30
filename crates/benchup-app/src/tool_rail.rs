use super::*;
use benchup_core::router::Profile;

const BUTTON_SIZE: Vec2 = egui::vec2(64., 54.);
const ITEM_GAP: f32 = 2.;
const SEPARATOR_WIDTH: f32 = 9.; // One-point rule and four points of padding on either side.
const EDGE_GAP: f32 = 18.;
const FRAME_INSET: f32 = 7.;
const SCROLLBAR_HEIGHT: f32 = 6.;
const GROUP_HOVER_SECONDS: f64 = 0.4;
const NAVIGATION_TOOLS: [Tool; 2] = [Tool::Select, Tool::Orbit];

#[derive(Clone, Copy, PartialEq, Eq)]
enum RailItem {
    Tool(Tool),
    Profile(Profile),
    Saved(usize),
    Library,
    Drill,
}

// Separate creation and navigation from modeling, then separate the utility tools.
pub(super) const DEFAULT_SEPARATORS: [usize; 2] = [3, 6];

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum GroupKind {
    Drawing,
    Advanced,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct RailGroup {
    // A member identifies the top-level slot. Replace the key if that member leaves.
    slot: Tool,
    kind: GroupKind,
    pub(super) choice: Tool,
    pub(super) members: Vec<Tool>,
}

pub(super) fn default_groups(drawing: Tool, advanced: Tool) -> Vec<RailGroup> {
    vec![
        RailGroup {
            slot: Tool::Line,
            kind: GroupKind::Drawing,
            choice: drawing,
            members: Tool::DRAWING.to_vec(),
        },
        RailGroup {
            slot: Tool::Scale,
            kind: GroupKind::Advanced,
            choice: advanced,
            members: Tool::ADVANCED_GROUPS.concat(),
        },
    ]
}

pub(super) fn valid_layout(order: &[Tool], groups: &[RailGroup]) -> bool {
    let mut tools = Vec::new();
    for &slot in order {
        if let Some(group) = groups.iter().find(|g| g.slot == slot) {
            if !group.members.contains(&slot) || !group.members.contains(&group.choice) {
                return false;
            }
            tools.extend_from_slice(&group.members);
        } else {
            tools.push(slot);
        }
    }
    groups.iter().enumerate().all(|(i, g)| {
        order.contains(&g.slot) && !groups[..i].iter().any(|other| other.slot == g.slot)
    }) && Tool::ALL.iter().all(|tool| {
        let expected =
            Tool::RAIL.contains(tool) || Tool::DRAWING.contains(tool) || tool.is_advanced();
        tools.iter().filter(|&item| item == tool).count() == usize::from(expected)
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RailDrag {
    Slot(Tool),
    Member(Tool),
}

#[derive(Clone, Copy)]
pub(super) enum RailDrop {
    Boundary(usize),
    Group(Tool, usize),
}

impl MainSection {
    pub(super) fn has_navigation_rail(self) -> bool {
        matches!(self, Self::Joinery | Self::Shaping)
    }
}

impl BenchUpApp {
    fn tool_rail_width(&self, viewport: Rect) -> f32 {
        match self.main_section {
            MainSection::Joinery => Self::rail_width(NAVIGATION_TOOLS.len(), 0),
            MainSection::Shaping => {
                let (count, separators) = self.shaping_rail_layout();
                let full = Self::rail_width(count, separators);
                (viewport.width() - EDGE_GAP * 2.).clamp(full - (BUTTON_SIZE.x - 48.) * count as f32, full)
            }
            _ => Self::rail_width(self.tool_rail_order.len(), self.tool_rail_separators.len()),
        }
    }

    fn rail_width(tools: usize, separators: usize) -> f32 {
        BUTTON_SIZE.x * tools as f32
            + SEPARATOR_WIDTH * separators as f32
            + ITEM_GAP * (tools + separators).saturating_sub(1) as f32
            + FRAME_INSET * 2.
    }

    pub(super) fn tool_rail_rect(&self, viewport: Rect) -> Option<Rect> {
        Self::rail_rect(viewport, self.tool_rail_width(viewport))
    }

    fn rail_rect(viewport: Rect, content_width: f32) -> Option<Rect> {
        let width = content_width.min(viewport.width() - EDGE_GAP * 2.);
        if width < BUTTON_SIZE.x + FRAME_INSET * 2. || viewport.height() < 100. {
            return None;
        }
        let scroll_height = if width < content_width {
            SCROLLBAR_HEIGHT
        } else {
            0.
        };
        let height = BUTTON_SIZE.y + FRAME_INSET * 2. + scroll_height;
        Some(Rect::from_center_size(
            viewport.center_bottom() - egui::vec2(0., EDGE_GAP + height * 0.5),
            egui::vec2(width, height),
        ))
    }

    pub(super) fn tool_rail(&mut self, ui: &mut egui::Ui, viewport: Rect) -> Option<Rect> {
        let rect = self.tool_rail_rect(viewport)?;
        let navigation = self.main_section.has_navigation_rail();
        let overflow = rect.width() < self.tool_rail_width(viewport);
        let inspecting = self.design_exploded();
        let enabled = ui.is_enabled() && self.gesture.is_none() && self.section_drag.is_none();
        let area = egui::Area::new(egui::Id::unique("floating_tool_rail"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .default_size(rect.size())
            .constrain_to(viewport)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                if !enabled {
                    ui.visuals_mut().disabled_alpha = 1.;
                    ui.disable();
                }
                let context_id = ui.make_persistent_id("tool_rail_context_menu");
                let context_open = egui::Popup::is_id_open(ui.ctx(), context_id);
                let secondary_down = ui.input(|input| input.pointer.secondary_down());
                let colors = ControlPalette::for_ui(ui);
                let response = rail_frame(ui, &colors)
                    .show(ui, |ui| {
                        let width = rect.width() - FRAME_INSET * 2.;
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = egui::vec2(ITEM_GAP, 0.);
                        let scroll_key = match self.main_section {
                            MainSection::Joinery => "joinery_stage/rail",
                            MainSection::Shaping => "shaping/rail",
                            _ => "sidebar_left",
                        };
                        let scroll_id = if self.main_section == MainSection::Shaping {
                            scroll_key
                        } else {
                            "tool_scroll"
                        };
                        let mut draw_tools = |ui: &mut egui::Ui| {
                            ui.horizontal(|ui| {
                                if navigation {
                                    self.navigation_rail_contents(ui, width);
                                    return (Vec::new(), Vec::new());
                                }
                                self.tool_rail_contents(
                                    ui,
                                    rect,
                                    overflow,
                                    context_open || secondary_down,
                                )
                            })
                            .inner
                        };
                        if !overflow {
                            return draw_tools(ui);
                        }
                        let scroll_style = &mut ui.spacing_mut().scroll;
                        scroll_style.floating = false;
                        scroll_style.bar_width = 4.;
                        scroll_style.bar_inner_margin = 2.;
                        scroll_style.bar_outer_margin = 0.;
                        ui.style_mut().always_scroll_the_only_direction = true;
                        let scroll = sidebar::restored_scroll_area(
                            ui,
                            scroll_key,
                            egui::ScrollArea::horizontal()
                                .id_salt(scroll_id)
                                .max_width(width)
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                                ),
                        )
                        .show(ui, draw_tools);
                        sidebar::remember_scroll(
                            ui.ctx(),
                            scroll_key,
                            scroll.state.clamped_offset(),
                        );
                        scroll.inner
                    });
                let (tools, separators) = response.inner;
                let frame = response.response;
                if navigation {
                    return frame.rect;
                }
                let over_rail = enabled
                    && ui.ctx().rect_contains_pointer(frame.layer_id, frame.rect)
                    && !egui::DragAndDrop::has_any_payload(ui.ctx());
                if over_rail && !overflow && !context_open {
                    self.cycle_rail_tools(ui);
                }
                let mut open_context = false;
                if over_rail && !inspecting
                    && ui.input(|input| input.pointer.secondary_clicked())
                    && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
                {
                    // Save the boundary so moving to the menu cannot change its target.
                    let target = separators
                        .iter()
                        .find(|(_, rect)| rect.x_range().contains(pointer.x))
                        .map(|&(index, _)| (true, index))
                        .unwrap_or_else(|| {
                            (
                                false,
                                tools
                                    .iter()
                                    .position(|rect| pointer.x < rect.left())
                                    .unwrap_or(tools.len()),
                            )
                        });
                    ui.ctx()
                        .data_mut(|data| data.insert_temp(context_id, target));
                    egui::Popup::close_all(ui.ctx());
                    open_context = true;
                }
                crate::menu::popup(&frame)
                    .id(context_id)
                    .open_memory(open_context.then_some(egui::SetOpenCommand::Bool(true)))
                    .at_pointer_fixed()
                    .show(|ui| {
                        if let Some((remove, index)) = ui
                            .ctx()
                            .data(|data| data.get_temp::<(bool, usize)>(context_id))
                        {
                            let label = if remove {
                                tr!("tools.remove_separator")
                            } else {
                                tr!("tools.add_separator")
                            };
                            let available = remove || !self.tool_rail_separators.contains(&index);
                            if ui
                                .add_enabled(available, egui::Button::new(label))
                                .clicked()
                            {
                                if remove {
                                    self.tool_rail_separators.retain(|&slot| slot != index);
                                } else {
                                    self.tool_rail_separators.push(index);
                                    self.tool_rail_separators.sort_unstable();
                                }
                                ui.close();
                            }
                        }
                    });
                frame.rect
            });
        Some(area.inner)
    }

    pub(super) fn show_tool_hint(&self, ui: &egui::Ui, viewport: Rect, rail: Rect) {
        let message = self.tool_hint(ui.ctx());
        // Keep the hint clear of the compass, which moves above the toolbar in narrow viewports.
        let compass_column = 26. + COMPASS_RADIUS * 2. + 8.;
        let width = (viewport.width() - compass_column * 2. - 24.)
            .min(760.)
            .max(160.);
        // A dark pill in both themes, so it reads as a note over the model and not as a control.
        let colors = ControlPalette::for_ui(ui);
        let appearance = Appearance::for_ui(ui);
        let ([fill, ink, keycap], border) = if appearance.theme == ColorTheme::Workshop {
            (crate::color_theme::workshop_hint(appearance.dark), Stroke::NONE)
        } else if appearance.dark {
            (
                [colors.subtle, colors.ink, colors.ink.gamma_multiply(0.16)],
                Stroke::new(1., colors.border),
            )
        } else {
            (
                [colors.ink, colors.surface, colors.surface.gamma_multiply(0.16)],
                Stroke::NONE,
            )
        };
        let hint = crate::key_hint::Hint::new(
            ui,
            &message,
            FontId::proportional(text_size::SECONDARY),
            FontId::proportional(text_size::SMALL),
            ink,
            width,
            3,
        );
        let size = hint.galley.size() + egui::vec2(24., 12.) + Vec2::splat(2. * border.width);
        let corner = egui::pos2(rail.center().x - size.x * 0.5, rail.top() - 8. - size.y);
        if corner.y < viewport.top() {
            return;
        }
        egui::Area::new(egui::Id::unique("floating_tool_hint"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .fixed_pos(corner)
            .default_size(size)
            .constrain_to(viewport)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(fill)
                    .stroke(border)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .corner_radius(16)
                    .show(ui, |ui| {
                        let caps = ui.painter().add(egui::Shape::Noop);
                        let text = ui.add(egui::Label::new(hint.galley.clone()).selectable(false));
                        ui.painter().set(caps, hint.keycaps(text.rect.min, keycap));
                    });
            });
    }

    fn tool_rail_contents(
        &mut self,
        ui: &mut egui::Ui,
        rail: Rect,
        overflow: bool,
        suppress_flyouts: bool,
    ) -> (Vec<Rect>, Vec<(usize, Rect)>) {
        let colors = ControlPalette::for_ui(ui);
        let selection_shape = ui.painter().add(egui::Shape::Noop);
        let content_left = ui.cursor().left();
        let dragged = egui::DragAndDrop::payload::<RailDrag>(ui.ctx());
        let dragged_separator = egui::DragAndDrop::payload::<RailSeparatorDrag>(ui.ctx());
        let preview_order = self.tool_rail_order.clone();
        let mut preview_separators = self.tool_rail_separators.clone();
        let mut separator_target = dragged_separator.as_ref().map(|dragged| dragged.0);
        let mut drop = None;
        let mut center_target = None;
        let mut insertion_x = None;
        let hover_id = ui.make_persistent_id("rail_group_hover");
        if ui.is_enabled() && (dragged.is_some() || dragged_separator.is_some()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let visible = rail.intersect(ui.clip_rect().expand(FRAME_INSET));
            if let Some(pointer) = ui.input(|input| input.pointer.hover_pos())
                && visible.contains(pointer)
            {
                let mut left = content_left;
                let mut boundary = None;
                for (index, &slot) in preview_order.iter().enumerate() {
                    if preview_separators.contains(&index) {
                        left += SEPARATOR_WIDTH + ITEM_GAP;
                    }
                    let offset = pointer.x - (left + BUTTON_SIZE.x * 0.5);
                    if boundary.is_none() && offset < 0. {
                        boundary = Some((index, left));
                    }
                    if offset.abs() < BUTTON_SIZE.x * 0.26
                        && let Some(&source) = dragged.as_deref()
                        && source != RailDrag::Slot(slot)
                        && self.can_group(source)
                    {
                        center_target = Some(slot);
                    }
                    left += BUTTON_SIZE.x + ITEM_GAP;
                }
                let (insertion, x) = boundary.unwrap_or((preview_order.len(), left - ITEM_GAP));
                if dragged.is_some() {
                    insertion_x = Some(x);
                    drop = Some(RailDrop::Boundary(insertion));
                    if let Some(slot) = center_target {
                        let now = ui.input(|i| i.time);
                        let start = ui.ctx().data_mut(|data| {
                            let (last, start) = data
                                .get_temp::<(Tool, f64)>(hover_id)
                                .unwrap_or((slot, now));
                            let start = if last == slot { start } else { now };
                            data.insert_temp(hover_id, (slot, start));
                            start
                        });
                        if now - start >= GROUP_HOVER_SECONDS {
                            drop = Some(RailDrop::Group(slot, usize::MAX));
                            insertion_x = None;
                        } else {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_secs_f64(
                                    GROUP_HOVER_SECONDS - (now - start),
                                ));
                        }
                    }
                }
                if let Some(source) = separator_target
                    && move_separator(&mut preview_separators, source, insertion)
                {
                    separator_target = Some(insertion);
                }
                if ui.input(|input| input.pointer.primary_released()) {
                    if let Some(source) = &dragged_separator {
                        self.reorder_rail_separator(source.0, insertion);
                    }
                    if dragged_separator.is_some() {
                        egui::DragAndDrop::clear_payload(ui.ctx());
                    }
                } else if overflow {
                    // Let a held tool or separator cross beyond the visible slots.
                    let edge = 24.;
                    let scroll = (visible.left() + edge - pointer.x).clamp(0., edge)
                        - (pointer.x - (visible.right() - edge)).clamp(0., edge);
                    if scroll != 0. {
                        ui.scroll_with_delta_animation(
                            egui::vec2(scroll * 0.25, 0.),
                            egui::style::ScrollAnimation::none(),
                        );
                        ui.ctx().request_repaint();
                    }
                }
            }
        }

        if center_target.is_none() {
            ui.ctx()
                .data_mut(|data| data.remove::<(Tool, f64)>(hover_id));
        }
        let mut tools = Vec::with_capacity(preview_order.len());
        let mut separators = Vec::with_capacity(preview_separators.len());
        for index in 0..=preview_order.len() {
            if preview_separators.contains(&index) {
                let source = dragged_separator
                    .as_deref()
                    .filter(|_| separator_target == Some(index));
                let placeholder = source.is_some();
                let slot = source.map_or(index, |dragged| dragged.0);
                let (_, target) = ui.allocate_space(egui::vec2(SEPARATOR_WIDTH, BUTTON_SIZE.y));
                let rect = slide(
                    ui,
                    target,
                    content_left,
                    ("tool_rail_separator_position", slot),
                );
                let response = ui.interact(
                    rect,
                    ui.scope_id().with(("tool_rail_separator", slot)),
                    if placeholder {
                        Sense::hover()
                    } else {
                        Sense::click_and_drag()
                    },
                );
                response.dnd_set_drag_payload(RailSeparatorDrag(slot));
                if response.drag_started() {
                    egui::Popup::close_all(ui.ctx());
                }
                if placeholder {
                    ui.painter().rect_filled(rect, 5, colors.hover);
                } else if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                ui.painter().vline(
                    rect.center().x,
                    rect.shrink2(egui::vec2(0., 6.)).y_range(),
                    Stroke::new(
                        if placeholder { 2. } else { 1. },
                        if placeholder {
                            colors.focus
                        } else {
                            Palette::for_ui(ui).border
                        },
                    ),
                );
                separators.push((index, rect));
            }
            if let Some(&slot) = preview_order.get(index) {
                let (_, target) = ui.allocate_space(BUTTON_SIZE);
                let rect = slide(
                    ui,
                    target,
                    content_left,
                    ("tool_rail_position", slot as usize),
                );
                let placeholder = dragged.as_deref() == Some(&RailDrag::Slot(slot));
                let grouping = matches!(drop, Some(RailDrop::Group(t, _)) if t == slot);
                self.tool_rail_button(ui, rect, slot, placeholder, suppress_flyouts, grouping);
                if grouping {
                    ui.painter().rect_stroke(
                        rect,
                        10,
                        Stroke::new(2., colors.focus),
                        egui::StrokeKind::Inside,
                    );
                }
                tools.push(rect);
            }
        }
        if let Some(index) = preview_order
            .iter()
            .position(|&slot| slot == self.active_rail_slot())
            && dragged.as_deref() != Some(&RailDrag::Slot(preview_order[index]))
        {
            let rect = slide(ui, tools[index], content_left, "tool_rail_selection");
            ui.painter().set(
                selection_shape,
                egui::Shape::rect_filled(rect, 10, colors.selected),
            );
        }
        if let Some(x) = insertion_x {
            ui.painter()
                .vline(x, tools[0].y_range(), Stroke::new(3., colors.focus));
        }
        if let (Some(&source), Some(target)) = (dragged.as_deref(), drop)
            && egui::DragAndDrop::has_payload_of_type::<RailDrag>(ui.ctx())
            && ui.input(|i| i.pointer.primary_released())
        {
            self.drop_rail_tool(source, target);
            egui::DragAndDrop::clear_payload(ui.ctx());
        }
        (tools, separators)
    }

    fn shaping_rail_layout(&self) -> (usize, usize) {
        let saved = self.router.library.saved.len();
        (NAVIGATION_TOOLS.len() + 4 + saved, 1 + usize::from(saved != 0))
    }

    fn navigation_rail_contents(&mut self, ui: &mut egui::Ui, width: f32) {
        let content_left = ui.cursor().left();
        let selection = ui.painter().add(egui::Shape::Noop);
        let shaping = self.main_section == MainSection::Shaping;
        let saved = self.router.library.saved.len();
        let current = if self.drilling() {
            RailItem::Drill
        } else if self.profile_dialog.is_some() {
            RailItem::Library
        } else if self.shaping_brush_profile() == Some(Profile::Library) {
            self.router.library.matching(&self.router.settings).map_or(RailItem::Library, RailItem::Saved)
        } else {
            self.shaping_brush_profile().map_or(RailItem::Tool(self.tool), RailItem::Profile)
        };
        let profile_choice = if router::SHAPING_PROFILES.contains(&self.router.settings.profile) {
            self.router.settings.profile
        } else {
            router::SHAPING_PROFILES[0]
        };
        let mut size = BUTTON_SIZE;
        if shaping {
            let (count, separators) = self.shaping_rail_layout();
            let gaps = (count + separators - 1) as f32 * ITEM_GAP;
            size.x = ((width - gaps - SEPARATOR_WIDTH * separators as f32) / count as f32)
                .clamp(48., BUTTON_SIZE.x);
        }
        let mut button = |ui: &mut egui::Ui, item: RailItem| {
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let active = current == item;
            if active {
                let rect = slide(
                    ui,
                    rect,
                    content_left,
                    ("navigation_rail_selection", self.main_section),
                );
                let fill = ControlPalette::for_ui(ui).selected;
                ui.painter().set(selection, egui::Shape::rect_filled(rect, 10, fill));
            }
            let color = self.paint_rail_slot(ui, &response, item, None, active, false);
            match item {
                RailItem::Saved(i) => {
                    let label = router::library::name(&self.router.library.saved[i]);
                    if response.on_hover_text(label).clicked() {
                        self.choose_saved_profile(i, ui.ctx());
                    }
                }
                RailItem::Library => {
                    if response.on_hover_text(tr!("bits.library")).clicked() {
                        self.open_profile_library();
                    }
                }
                RailItem::Drill => {
                    if self.doc.display.tool_tooltips {
                        response.clone().on_hover_text(self.router.grid.hint());
                    }
                    if response.clicked() {
                        self.arm_drill();
                    }
                }
                RailItem::Profile(profile) => {
                    Self::flyout_arrow(ui, rect, color);
                    let rows = router::SHAPING_PROFILES.len() + saved + usize::from(saved != 0);
                    Self::rail_flyout(ui, &response, false, rows, |ui| {
                        if let Some(choice) = router::profile_menu_items(ui, self.shaping_brush_profile()) {
                            self.choose_shaping_profile(choice, ui.ctx());
                            ui.close();
                        }
                        if saved > 0 {
                            ui.separator();
                        }
                        for i in 0..saved {
                            let s = &self.router.library.saved[i];
                            let icon = egui::Atom::paint(Vec2::splat(ui.spacing().icon_width), |ui, a| {
                                router::library::section(ui, a.rect, s);
                            });
                            let item = egui::Button::new((icon, router::library::name(s)))
                                .gap(ui.spacing().icon_spacing)
                                .selected(current == RailItem::Saved(i));
                            if ui.add(item).menu_activated() {
                                self.choose_saved_profile(i, ui.ctx());
                                ui.close();
                            }
                        }
                    });
                    if self.doc.display.tool_tooltips {
                        response.clone().on_hover_ui(|ui| {
                            ui.text_strong(profile.label());
                            ui.text_label(tr!("shaping.apply_profile"));
                        });
                    }
                    if response.clicked() {
                        self.choose_shaping_profile(profile, ui.ctx());
                    }
                }
                RailItem::Tool(tool) => {
                    if self.tool_tooltip(response, tool).clicked() {
                        self.set_tool(tool);
                    }
                }
            }
        };
        for tool in NAVIGATION_TOOLS {
            button(ui, RailItem::Tool(tool));
        }
        if shaping {
            button(ui, RailItem::Tool(Tool::Clean));
            let separator = |ui: &mut egui::Ui| {
                let (_, rect) = ui.allocate_space(egui::vec2(SEPARATOR_WIDTH, BUTTON_SIZE.y));
                ui.painter().vline(
                    rect.center().x,
                    rect.shrink2(egui::vec2(0., 6.)).y_range(),
                    Stroke::new(1., Palette::for_ui(ui).border),
                );
            };
            separator(ui);
            button(ui, RailItem::Profile(profile_choice));
            button(ui, RailItem::Library);
            button(ui, RailItem::Drill);
            if saved != 0 {
                separator(ui);
                for i in 0..saved {
                    button(ui, RailItem::Saved(i));
                }
            }
        }
    }

    fn paint_rail_slot(
        &self,
        ui: &egui::Ui,
        response: &egui::Response,
        item: RailItem,
        group: Option<GroupKind>,
        active: bool,
        placeholder: bool,
    ) -> Color32 {
        let rect = response.rect;
        let label = match (item, group) {
            (RailItem::Saved(i), _) => router::library::name(&self.router.library.saved[i]),
            (RailItem::Library, _) => tr!("bits.library"),
            (RailItem::Drill, _) => tr!("drill.tool"),
            (RailItem::Profile(_), _) => tr!("sidebar.profiles"),
            (RailItem::Tool(_), Some(GroupKind::Drawing)) => tr!("sketch.tool"),
            (RailItem::Tool(_), Some(GroupKind::Advanced)) => tr!("tools.advanced"),
            (RailItem::Tool(tool), _) => tool.label(),
        };
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                if group.is_none() && !matches!(item, RailItem::Profile(_)) {
                    egui::Role::RadioButton
                } else {
                    egui::Role::ComboBox
                },
                ui.is_enabled(),
                active,
                label,
            )
        });
        let highlighted = response.hovered() || response.has_focus();
        let colors = ControlPalette::for_ui(ui);
        if placeholder || !active && highlighted {
            ui.painter().rect_filled(rect, 10, Palette::for_ui(ui).hovered);
        }
        if placeholder || response.has_focus() || response.is_pointer_button_down_on() {
            colors.paint_focus_at(ui.painter(), rect, 10);
        }
        let color = if active {
            colors.selected_tool
        } else if highlighted {
            colors.ink
        } else {
            colors.muted
        };
        paint_rail_button(
            ui,
            rect,
            label,
            color,
            |painter, icon| match item {
                RailItem::Saved(i) => router::library::section(ui, icon, &self.router.library.saved[i]),
                RailItem::Library => crate::stroke_icons::paint(painter, icon, crate::stroke_icons::LAYERS, color),
                RailItem::Drill => drill::drill_icon(painter, icon, color),
                RailItem::Profile(profile) => router::profile_tile_icon(painter, icon, profile, color),
                // The group shows its open tool once that tool is in use.
                RailItem::Tool(_) if group == Some(GroupKind::Advanced) && !active => {
                    crate::stroke_icons::paint(painter, icon, crate::stroke_icons::LAYERS, color);
                }
                RailItem::Tool(tool) => icons::rail_tool(painter, icon, tool, color),
            },
        );
        color
    }

    fn tool_rail_button(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        slot: Tool,
        placeholder: bool,
        suppress_flyouts: bool,
        grouping: bool,
    ) {
        if !rect.intersects(ui.clip_rect()) {
            // The popup may still be open if scrolling moved its anchor offscreen.
            let id = ui.scope_id().with(("tool_rail_slot", slot as usize));
            egui::Popup::close_id(ui.ctx(), id.with("popup"));
            return;
        }
        let mut tool = self.tool_for_rail_slot(slot);
        let mut group = self.rail_groups.iter().find(|g| g.slot == slot).cloned();
        let inspecting = self.design_exploded();
        // Respect custom tool groups without changing the saved rail layout.
        if inspecting && let Some(group) = &mut group {
            group.members.retain(|item| NAVIGATION_TOOLS.contains(item));
            if !group.members.contains(&tool) && let Some(&first) = group.members.first() {
                tool = first;
            }
        }
        let disabled = inspecting && !NAVIGATION_TOOLS.contains(&tool);
        let mut inactive;
        let ui = if disabled {
            inactive = ui.new_child(egui::UiBuilder::new().max_rect(rect).disabled());
            &mut inactive
        } else {
            ui
        };
        let active = self.active_rail_slot() == slot;
        let response = ui.interact(
            rect,
            ui.scope_id().with(("tool_rail_slot", slot as usize)),
            if placeholder {
                Sense::hover()
            } else if inspecting {
                Sense::click()
            } else {
                Sense::click_and_drag()
            },
        );
        if !inspecting {
            response.dnd_set_drag_payload(RailDrag::Slot(slot));
        }
        if response.drag_started() {
            egui::Popup::close_all(ui.ctx());
        }
        let color = self.paint_rail_slot(
            ui,
            &response,
            RailItem::Tool(tool),
            group.as_ref().map(|g| g.kind),
            active,
            placeholder,
        );
        if let Some(group) = group {
            Self::flyout_arrow(ui, rect, color);
            if !disabled && !placeholder && !suppress_flyouts {
                self.tool_rail_flyout(ui, &response, &group, grouping);
            }
        }
        if self.tool_tooltip(response, tool).clicked() {
            self.activate_rail_tool(tool, ui.ctx());
        }
    }

    fn tool_rail_flyout(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        group: &RailGroup,
        grouping: bool,
    ) {
        let payload = egui::DragAndDrop::payload::<RailDrag>(ui.ctx());
        Self::rail_flyout(ui, response, grouping, group.members.len(), |ui| {
            let sections: &[&[Tool]] = match group.kind {
                GroupKind::Drawing => &Tool::DRAWING_GROUPS,
                GroupKind::Advanced => &Tool::ADVANCED_GROUPS,
                GroupKind::Custom => &[],
            };
            let mut previous = None;
            for (index, &option) in group.members.iter().enumerate() {
                let section = sections.iter().position(|s| s.contains(&option));
                if index > 0 && section != previous {
                    ui.separator();
                }
                previous = section;
                let item = self.tool_menu_item(ui, option, self.tool == option);
                item.dnd_set_drag_payload(RailDrag::Member(option));
                if let Some(&source) = payload.as_deref()
                    && self.can_group(source)
                    && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                    && item.interact_rect.contains(pos)
                {
                    let after = pos.y >= item.rect.center().y;
                    let y = if after {
                        item.rect.bottom()
                    } else {
                        item.rect.top()
                    };
                    ui.painter().hline(
                        item.rect.x_range(),
                        y,
                        Stroke::new(2., ControlPalette::for_ui(ui).focus),
                    );
                    if ui.input(|i| i.pointer.primary_released()) {
                        self.drop_rail_tool(
                            source,
                            RailDrop::Group(group.slot, index + usize::from(after)),
                        );
                        egui::DragAndDrop::clear_payload(ui.ctx());
                        ui.close();
                    }
                } else if item.clicked() {
                    self.activate_rail_tool(option, ui.ctx());
                    ui.close();
                }
            }
        });
    }

    fn flyout_arrow(ui: &egui::Ui, rect: Rect, color: Color32) {
        // Point toward the flyout without taking space from the label.
        let tip = egui::pos2(rect.right() - 9., rect.top() + 10.);
        ui.painter().line(
            vec![tip + egui::vec2(-3., 2.), tip, tip + egui::vec2(3., 2.)],
            Stroke::new(1., color),
        );
    }

    fn rail_flyout(
        ui: &egui::Ui,
        response: &egui::Response,
        grouping: bool,
        rows: usize,
        items: impl FnOnce(&mut egui::Ui),
    ) {
        let open = grouping
            || (!egui::DragAndDrop::has_any_payload(ui.ctx())
                && (response.hovered() || response.clicked()));
        let popup = crate::menu::popup(response)
            .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
            .align(egui::RectAlign::TOP_START)
            .gap(0.)
            .width(190.)
            .show(|ui| {
                let available = response.rect.top() - ui.ctx().content_rect().top() - 20.;
                let spacing = ui.spacing().item_spacing.y;
                if rows as f32 * (crate::menu::ITEM_HEIGHT + spacing) + 2. * (6. + spacing) > available {
                    egui::ScrollArea::vertical()
                        .max_height(available.max(32.))
                        .show(ui, items);
                } else {
                    items(ui);
                }
            });
        if let Some(popup) = popup {
            // Tool panels share the foreground layer order and can overlap flyout rows.
            ui.ctx().move_to_top(popup.response.layer_id);
            let hovering = ui
                .input(|input| input.pointer.hover_pos())
                .is_some_and(|pos| {
                    response.interact_rect.contains(pos) || popup.response.rect.contains(pos)
                });
            if !hovering {
                egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(response));
                ui.ctx().request_repaint();
            }
        }
    }

    fn active_rail_slot(&self) -> Tool {
        self.rail_groups
            .iter()
            .find(|g| g.members.contains(&self.tool))
            .map_or(self.tool, |g| g.slot)
    }

    fn tool_for_rail_slot(&self, slot: Tool) -> Tool {
        self.rail_groups
            .iter()
            .find(|g| g.slot == slot)
            .map_or(slot, |g| g.choice)
    }

    fn can_group(&self, source: RailDrag) -> bool {
        !matches!(source, RailDrag::Slot(slot) if self.rail_groups.iter().any(|g| g.slot == slot))
    }

    pub(super) fn drop_rail_tool(&mut self, source: RailDrag, target: RailDrop) {
        let tool = match source {
            RailDrag::Slot(tool) | RailDrag::Member(tool) => tool,
        };
        if let (RailDrag::Slot(_), RailDrop::Boundary(index)) = (source, target) {
            self.reorder_rail_tool(tool, index);
            return;
        }
        if let RailDrop::Group(slot, index) = target {
            if let Some(group) = self.rail_groups.iter_mut().find(|g| g.slot == slot)
                && group.members.contains(&tool)
            {
                if matches!(source, RailDrag::Member(_)) {
                    reorder_tool(&mut group.members, tool, index);
                }
                return;
            }
            if slot == tool || !self.can_group(source) {
                return;
            }
        }

        let removed_slot = match source {
            RailDrag::Slot(_) => Some(tool),
            RailDrag::Member(_) => {
                let Some(i) = self
                    .rail_groups
                    .iter()
                    .position(|g| g.members.contains(&tool))
                else {
                    return;
                };
                let group = &mut self.rail_groups[i];
                group.members.retain(|&member| member != tool);
                if let Some(&first) = group.members.first() {
                    if group.slot == tool {
                        let index = self
                            .tool_rail_order
                            .iter()
                            .position(|&t| t == tool)
                            .unwrap();
                        self.tool_rail_order[index] = first;
                        group.slot = first;
                    }
                    if group.choice == tool {
                        group.choice = first;
                    }
                    None
                } else {
                    Some(self.rail_groups.remove(i).slot)
                }
            }
        };
        let removed =
            removed_slot.and_then(|slot| self.tool_rail_order.iter().position(|&t| t == slot));
        if let Some(i) = removed {
            self.tool_rail_order.remove(i);
            for boundary in &mut self.tool_rail_separators {
                *boundary -= usize::from(*boundary > i);
            }
            self.tool_rail_separators.dedup();
        }
        match target {
            RailDrop::Boundary(index) => {
                let index = index - usize::from(removed.is_some_and(|i| i < index));
                self.tool_rail_order.insert(index, tool);
                for boundary in &mut self.tool_rail_separators {
                    *boundary += usize::from(*boundary > index);
                }
            }
            RailDrop::Group(slot, index) => {
                if let Some(group) = self.rail_groups.iter_mut().find(|g| g.slot == slot) {
                    group.members.insert(index.min(group.members.len()), tool);
                    if self.tool == tool {
                        group.choice = tool;
                    }
                } else {
                    self.rail_groups.push(RailGroup {
                        kind: GroupKind::Custom,
                        slot,
                        members: vec![slot, tool],
                        choice: if self.tool == tool { tool } else { slot },
                    });
                }
            }
        }
    }

    fn activate_rail_tool(&mut self, tool: Tool, ctx: &egui::Context) {
        if tool.is_solid() {
            self.start_solid_tool(tool, ctx);
        } else {
            self.set_tool(tool);
        }
    }

    fn cycle_rail_tools(&mut self, ui: &egui::Ui) {
        // Use raw wheel events for one tool change per input on a fully visible bar.
        let wheel = ui.input_mut(|input| {
            let mut delta = 0.;
            input.events.retain(|event| {
                if let egui::Event::MouseWheel { delta: scroll, .. } = event {
                    delta += scroll.y;
                    false
                } else {
                    true
                }
            });
            input.smooth_scroll_delta = Vec2::ZERO;
            delta
        });
        if wheel == 0. {
            return;
        }
        let active = self.active_rail_slot();
        let current = self
            .tool_rail_order
            .iter()
            .position(|&slot| slot == active)
            .unwrap_or(0);
        let available = |slot: &Tool| {
            let tool = self.tool_for_rail_slot(*slot);
            if !self.design_exploded() || NAVIGATION_TOOLS.contains(&tool) {
                return Some(tool);
            }
            self.rail_groups.iter().find(|group| group.slot == *slot)?
                .members.iter().copied().find(|tool| NAVIGATION_TOOLS.contains(tool))
        };
        let next = if wheel > 0. {
            self.tool_rail_order[..current].iter().rev().find_map(available)
        } else {
            self.tool_rail_order[current + 1..].iter().find_map(available)
        };
        if let Some(tool) = next {
            self.set_tool(tool);
        }
    }

    pub(super) fn reorder_rail_tool(&mut self, tool: Tool, insertion: usize) {
        reorder_tool(&mut self.tool_rail_order, tool, insertion);
    }

    pub(super) fn reorder_rail_separator(&mut self, from: usize, insertion: usize) {
        move_separator(
            &mut self.tool_rail_separators,
            from,
            insertion.min(self.tool_rail_order.len()),
        );
    }
}

pub(super) fn rail_frame(ui: &egui::Ui, colors: &ControlPalette) -> egui::Frame {
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1., Palette::for_ui(ui).border))
        .inner_margin(6)
        .corner_radius(14)
        .shadow(if ui.visuals().dark_mode {
            egui::epaint::Shadow {
                offset: [0, 10],
                blur: 28,
                spread: 0,
                color: Color32::from_black_alpha(115),
            }
        } else {
            egui::epaint::Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(30, 30, 30, 26),
            }
        })
}

pub(super) fn paint_rail_button(
    ui: &egui::Ui,
    rect: Rect,
    label: &str,
    color: Color32,
    icon: impl FnOnce(&egui::Painter, Rect),
) {
    let galley = tool_label_galley(ui, label, color, rect.width() - 6., 2);
    let icon_size = 20.;
    let label_gap = 4.;
    let top = rect.center().y - (icon_size + label_gap + galley.size().y) * 0.5;
    let center = egui::pos2(rect.center().x, top + icon_size * 0.5);
    icon(
        ui.painter(),
        Rect::from_center_size(center, Vec2::splat(icon_size)),
    );
    ui.painter().galley(
        egui::pos2(rect.center().x, top + icon_size + label_gap),
        galley,
        color,
    );
}

/// A centered label below a tool icon. It wraps between words, and shrinks a
/// little before a long word would break.
pub(super) fn tool_label_galley(
    ui: &egui::Ui,
    label: &str,
    color: Color32,
    width: f32,
    max_rows: usize,
) -> std::sync::Arc<egui::Galley> {
    const MINIMUM_SIZE: f32 = 9.;
    let fits = |size: f32| {
        // Ideographic text can wrap between any two characters.
        label
            .split(|ch: char| ch.is_whitespace() || ch >= '\u{2e80}')
            .all(|word| {
                let font = FontId::proportional(size);
                ui.painter()
                    .layout_no_wrap(word.to_owned(), font, color)
                    .size()
                    .x
                    <= width
            })
    };
    let mut size = text_size::SMALL;
    while size > MINIMUM_SIZE && !fits(size) {
        size -= 0.5;
    }
    let mut job =
        egui::text::LayoutJob::simple(label.to_owned(), FontId::proportional(size), color, width);
    job.halign = egui::Align::Center;
    job.wrap.max_rows = max_rows;
    if !fits(size) {
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
    }
    ui.painter().layout_job(job)
}

fn slide(ui: &egui::Ui, rect: Rect, content_left: f32, id: impl egui::AsIdSalt) -> Rect {
    // Animate relative to the content so scrolling does not lag.
    let offset = ui.ctx().animate_value_with_time(
        ui.scope_id().with(id),
        rect.left() - content_left,
        ui.style().animation_time.min(0.14),
    );
    rect.translate(egui::vec2(content_left + offset - rect.left(), 0.))
}

fn reorder_tool(order: &mut Vec<Tool>, tool: Tool, insertion: usize) {
    if let Some(from) = order.iter().position(|&slot| slot == tool) {
        let insertion = insertion.min(order.len());
        order.remove(from);
        order.insert(insertion - usize::from(from < insertion), tool);
    }
}

fn move_separator(separators: &mut [usize], from: usize, insertion: usize) -> bool {
    if separators.contains(&insertion) {
        return false;
    }
    if let Some(slot) = separators.iter_mut().find(|slot| **slot == from) {
        *slot = insertion;
        separators.sort_unstable();
        return true;
    }
    false
}
