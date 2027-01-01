//! Sheet interactions. All pointer tolerances and handles are in screen
//! points. Only normalized paper coordinates and topology enter a project.
use super::*;
use egui::{CursorIcon, PointerButton};
use page::{Label, LabelId, Page};

#[derive(Default)]
pub(super) struct Canvas {
    sheet: Option<usize>,
    pub selected: Option<u32>,
    selected_label: Option<LabelId>,
    pub(super) reveal: Option<Pos2>,
    drag: Option<Drag>,
    menu: Option<Menu>,
    sidebar_menu: Option<egui::Id>,
}

#[derive(Clone, Copy)]
enum Menu {
    Sheet {
        id: Option<u32>,
        at: Pos2,
        target: Option<LabelId>,
        edge: Option<DrawingEdge>,
    },
    Edge(u32, DrawingEdge),
}
struct Drag {
    id: u32,
    handle: usize,
    label: Option<Label>,
    origin: Pos2,
    rect: Rect,
}

fn label_at(view: &page::PlacedView, p: Pos2, zoom: f32) -> Option<Label> {
    // Text and numbered circles take precedence over crossing lines.
    view.labels
        .iter()
        .rev()
        .copied()
        .find(|l| l.bounds.expand(2. / zoom).contains(p))
        .or_else(|| {
            view.labels
                .iter()
                .rev()
                .filter_map(|label| {
                    let [a, b] = label.line?;
                    let d = b - a;
                    let t = ((p - a).dot(d) / d.length_sq()).clamp(0., 1.);
                    let distance = p.distance(a + d * t);
                    (distance * zoom <= 4.).then_some((distance, *label))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, label)| label)
        })
}

fn move_label(
    sheet: &mut DrawingSheet,
    block: &DrawingBlock,
    rect: Rect,
    label: Label,
    delta: Vec2,
) {
    let DrawingContent::View { orientation, .. } = block.content else {
        return;
    };
    let delta = label.normal().map_or(delta, |n| n * delta.dot(n));
    let mut position = (label.position + delta) / rect.size();
    match label.id {
        LabelId::Annotation(index) => {
            if let Some(a) = sheet
                .annotations
                .get_mut(index)
                .filter(|a| a.view == block.id)
            {
                a.label = position
                    .clamp(egui::vec2(0.04, 0.06), egui::vec2(0.96, 0.94))
                    .into();
            }
        }
        LabelId::Printed(target) => {
            if !matches!(target, DrawingTarget::Dimension(_)) {
                let inset = (Vec2::splat(9.) / rect.size()).min(Vec2::splat(0.49));
                position = position.clamp(inset, Vec2::splat(1.) - inset);
            }
            save_placement(sheet, block.id, orientation, target, position);
        }
    }
}

fn save_placement(
    sheet: &mut DrawingSheet,
    view: u32,
    orientation: u8,
    target: DrawingTarget,
    position: Vec2,
) -> &mut DrawingPlacement {
    if matches!(target, DrawingTarget::Part(_)) {
        sheet
            .hidden_indicators
            .retain(|&key| key != (view, orientation, target));
    }
    if let Some(index) = sheet
        .placements
        .iter()
        .position(|p| p.view == view && p.orientation == orientation && p.target == target)
    {
        // Dragging an existing balloon only changes its position.
        let p = &mut sheet.placements[index];
        p.position = position.into();
        p
    } else {
        sheet.placements.push(DrawingPlacement {
            view,
            orientation,
            target,
            face: None,
            position: position.into(),
        });
        sheet.placements.last_mut().unwrap()
    }
}

fn add_all_parts(sheet: &mut DrawingSheet, page: &Page, index: usize) {
    let block = &page.blocks[index];
    let DrawingContent::View { orientation, .. } = block.content else {
        return;
    };
    let layer = &page.layers[index];
    if let Some(view) = &layer.view {
        for (target, position) in view.missing_part_positions(layer.rect) {
            save_placement(sheet, block.id, orientation, target, position);
        }
    }
}

fn handles(rect: Rect) -> [Pos2; 9] {
    [
        rect.left_top(),
        rect.center_top(),
        rect.right_top(),
        rect.left_center(),
        rect.center(),
        rect.right_center(),
        rect.left_bottom(),
        rect.center_bottom(),
        rect.right_bottom(),
    ]
}
fn cursor(handle: usize) -> CursorIcon {
    match handle {
        0 | 8 => CursorIcon::ResizeNwSe,
        2 | 6 => CursorIcon::ResizeNeSw,
        1 | 7 => CursorIcon::ResizeVertical,
        3 | 5 => CursorIcon::ResizeHorizontal,
        _ => CursorIcon::Move,
    }
}

// Clamp in whole cells, so neither a minimum size nor the unprinted
// remainder at the right/bottom can push a snapped edge off the grid.
fn bounded(value: f32, low: f32, high: f32, step: Option<f32>) -> f32 {
    if let Some(step) = step {
        // Converting a saved fractional frame back to points may lose a few ulps.
        let first = (low / step - 0.0001).ceil();
        let last = (high / step + 0.0001).floor();
        if first <= last {
            return ((value / step).round().clamp(first, last) * step).clamp(low, high);
        }
    }
    value.clamp(low, high)
}

fn drag_rect(
    rect: Rect,
    handle: usize,
    delta: Vec2,
    size: Vec2,
    step: Option<f32>,
    minimum: Vec2,
) -> Rect {
    let mut result = rect;
    for (axis, side) in [handle % 3, handle / 3].into_iter().enumerate() {
        let end = size[axis];
        let min = minimum[axis].min(end);
        if handle == 4 {
            result.min[axis] = bounded(
                rect.min[axis] + delta[axis],
                0.,
                (end - rect.size()[axis]).max(0.),
                step,
            );
            result.max[axis] = result.min[axis] + rect.size()[axis];
        } else if side == 0 {
            result.min[axis] = bounded(
                rect.min[axis] + delta[axis],
                0.,
                (rect.max[axis] - min).max(0.),
                step,
            );
        } else if side == 2 {
            result.max[axis] = bounded(
                rect.max[axis] + delta[axis],
                (rect.min[axis] + min).min(end),
                end,
                step,
            );
        }
    }
    result
}

fn minimum(content: &DrawingContent) -> Vec2 {
    match content {
        DrawingContent::View { .. } => egui::vec2(100., 82.),
        DrawingContent::Title => egui::vec2(200., 44.),
        DrawingContent::Parts => egui::vec2(180., 46.),
        _ => egui::vec2(64., 25.),
    }
}

// Insertion always uses the sheet grid, even when subsequent edits are free.
fn insertion_rect(content: &DrawingContent, at: Pos2, paper: Vec2, step: f32) -> Rect {
    let share = match content {
        DrawingContent::View { .. } => egui::vec2(0.39, 0.40),
        DrawingContent::Parts | DrawingContent::Machining => egui::vec2(0.65, 0.22),
        DrawingContent::Title | DrawingContent::Stock => egui::vec2(0.80, 0.10),
        _ => egui::vec2(0.35, 0.16),
    };
    let min = minimum(content).min(paper);
    let mut size = paper * share;
    let mut pos = at;
    for axis in 0..2 {
        size[axis] = bounded(size[axis], min[axis], paper[axis], Some(step));
        pos[axis] = bounded(
            at[axis] - size[axis] * 0.5,
            0.,
            paper[axis] - size[axis],
            Some(step),
        );
    }
    Rect::from_min_size(pos, size)
}

fn block_mut<'a>(
    sheet: &'a mut DrawingSheet,
    page: &Page,
    id: u32,
) -> Option<&'a mut DrawingBlock> {
    sheet
        .blocks
        .get_or_insert_with(|| page.blocks.clone())
        .iter_mut()
        .find(|b| b.id == id)
}

fn remove(sheet: &mut DrawingSheet, page: &Page, id: u32) {
    let blocks = sheet.blocks.get_or_insert_with(|| page.blocks.clone());
    blocks.retain(|b| b.id != id);
    if !blocks
        .iter()
        .any(|b| matches!(b.content, DrawingContent::View { orientation: 8, .. }))
    {
        sheet.section = None;
    }
    sheet.annotations.retain(|a| a.view != id);
    sheet.placements.retain(|p| p.view != id);
    sheet.edge_tolerances.retain(|t| t.view != id);
    sheet.hidden_indicators.retain(|&(view, _, _)| view != id);
}

fn toggle(sheet: &mut DrawingSheet, page: &Page, index: usize, edge: DrawingEdge) {
    let Some(view) = &page.layers[index].view else {
        return;
    };
    let Some(block) = block_mut(sheet, page, page.blocks[index].id) else {
        return;
    };
    if let DrawingContent::View {
        orientation,
        dimensions,
        ..
    } = &mut block.content
    {
        // Use the resolved list so toggling an old segment removes the entire run.
        let mut ids = view.dimensions.clone();
        if ids.contains(&edge) {
            ids.retain(|&id| id != edge);
        } else {
            ids.push(edge);
        }
        let key = (block.id, *orientation, edge);
        dimensions.insert(*orientation, ids);
        if view.dimensions.contains(&edge) {
            sheet
                .edge_tolerances
                .retain(|t| (t.view, t.orientation, t.edge) != key);
        }
    }
}

fn orient(sheet: &mut DrawingSheet, page: &Page, id: u32, value: u8) {
    if let Some(block) = block_mut(sheet, page, id)
        && let DrawingContent::View { orientation, .. } = &mut block.content
    {
        *orientation = value;
    }
    if value == 8 {
        sheet.section.get_or_insert_with(Default::default);
    } else if !sheet
        .blocks
        .iter()
        .flatten()
        .any(|b| matches!(b.content, DrawingContent::View { orientation: 8, .. }))
    {
        sheet.section = None;
    }
}

fn content_label(content: &DrawingContent) -> &'static str {
    match content {
        DrawingContent::View { orientation, .. } => page::view_label(*orientation),
        DrawingContent::Parts => tr!("drawings.parts_schedule"),
        DrawingContent::Machining => tr!("drawings.machining"),
        DrawingContent::Sequence => tr!("drawings.assembly_sequence"),
        DrawingContent::Title => tr!("drawings.title_block"),
        DrawingContent::Note(_) => tr!("drawings.note"),
        DrawingContent::Stock => tr!("drawings.stock"),
        DrawingContent::Table(_) => tr!("drawings.table"),
    }
}

fn orientations(ui: &mut egui::Ui, current: Option<u8>, exploded: bool) -> Option<u8> {
    let mut result = None;
    for o in [1, 2, 3, 4, 5, 6, 7, 8] {
        if o == 8 && exploded {
            continue;
        }
        if ui
            .selectable_label(current == Some(o), page::view_label(o))
            .clicked()
        {
            result = Some(o);
            ui.close();
        }
    }
    result
}

fn view_scale_menu(ui: &mut egui::Ui, sheet: &mut DrawingSheet, page: &Page, block: &DrawingBlock) {
    let DrawingContent::View {
        orientation, scale, ..
    } = block.content
    else {
        return;
    };
    // Isometric projections always fit their frame.
    if orientation == 7 {
        return;
    }
    let mut choice = scale;
    BenchUpApp::menu_submenu(ui, tr!("tools.scale"), Some("units"), |ui| {
        crate::menu::style(ui.style_mut());
        ui.set_min_width(156.);
        for (value, label) in [
            (None, tr!("drawings.use_sheet_scale")),
            (Some(0), tr!("drawings.fit")),
        ] {
            if ui.selectable_value(&mut choice, value, label).clicked() {
                ui.close();
            }
        }
        ui.separator();
        for n in [1, 2, 4, 5, 8, 10, 20, 50, 100] {
            if ui
                .selectable_value(&mut choice, Some(n), format!("1:{n}"))
                .clicked()
            {
                ui.close();
            }
        }
    });
    // Opening the menu alone must leave an automatic template untouched.
    if choice != scale
        && let Some(view) = block_mut(sheet, page, block.id)
        && let DrawingContent::View { scale, .. } = &mut view.content
    {
        *scale = choice;
        ui.close();
    }
}

fn sections(ui: &mut egui::Ui, sheet: &DrawingSheet) -> Option<DrawingContent> {
    crate::menu::style(ui.style_mut());
    ui.set_min_width(184.);
    for (content, icon) in [
        (DrawingContent::Parts, "parts_schedule"),
        (DrawingContent::Title, "title_block"),
        (DrawingContent::Sequence, "assembly_sequence"),
        (
            DrawingContent::Note(tr!("drawings.note").into()),
            "sheet_note",
        ),
        (
            DrawingContent::Table(format!(
                "{} | {}\n1 | ",
                tr!("estimate_pdf.item"),
                tr!("drawings.note")
            )),
            "grid",
        ),
        (DrawingContent::Stock, "units"),
        (DrawingContent::Machining, "router"),
    ] {
        if matches!(content, DrawingContent::Stock | DrawingContent::Machining)
            && sheet.object.is_none()
        {
            continue;
        }
        if ui
            .add(BenchUpApp::menu_item_button(
                ui,
                content_label(&content),
                Some(icon),
            ))
            .clicked()
        {
            ui.close();
            return Some(content);
        }
    }
    None
}

// A non-interactive heading identifies the target of a drawing menu.
pub(super) fn menu_group(ui: &mut egui::Ui, icon: &str, title: &str) {
    let colors = ControlPalette::for_ui(ui);
    let width = ui.available_width();
    egui::Frame::new()
        .fill(colors.subtle.lerp_to_gamma(colors.border, 0.28))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.set_min_width((width - 16.).max(0.));
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.), Sense::hover());
                icons::sized_line_icon(ui.painter(), rect.center(), icon, colors.muted, 24.);
                ui.add(
                    egui::Label::new(section_label(ui, title))
                        .wrap()
                        .selectable(false),
                );
            });
        });
}

impl Canvas {
    pub fn activate(&mut self, index: usize) {
        if self.sheet != Some(index) {
            *self = Self {
                sheet: Some(index),
                ..Default::default()
            };
        }
    }

    pub fn annotation_list(
        &mut self,
        ui: &mut egui::Ui,
        sheet: &mut DrawingSheet,
        page: &Page,
        prefs: &mut Preferences,
        editor: &mut layout::Editor,
    ) {
        if self.sheet != Some(prefs.current) {
            return;
        }
        let mut count = 0;
        for (i, (block, layer)) in page.blocks.iter().zip(&page.layers).enumerate() {
            let entries = layer.ink.annotations();
            if entries.len() == 0 {
                continue;
            }
            ui.label(crate::theme::section_label(
                ui,
                content_label(&block.content),
            ));
            for (id, mut value) in entries {
                let kind = match id {
                    LabelId::Annotation(n) => {
                        let Some(note) = sheet
                            .annotations
                            .get(n)
                            .filter(|note| note.view == block.id)
                        else {
                            continue;
                        };
                        if note.kind == DrawingTool::Leader {
                            value = Some(&note.text);
                        }
                        layout::tool_label(note.kind)
                    }
                    LabelId::Printed(DrawingTarget::Dimension(_)) => {
                        layout::tool_label(DrawingTool::Edge)
                    }
                    LabelId::Printed(_) => tr!("drawings.indicator"),
                };
                count += 1;
                let mut title = if matches!(id, LabelId::Printed(t) if !matches!(t, DrawingTarget::Dimension(_)))
                {
                    kind.to_owned()
                } else {
                    format!("{count}. {kind}")
                };
                if let Some(text) = value {
                    title.push_str(" · ");
                    title.push_str(text);
                }
                let active = self.selected == Some(block.id) && self.selected_label == Some(id);
                let response = ui.add(
                    egui::Button::selectable(active, title)
                        .truncate()
                        .min_size(egui::vec2(ui.available_width(), 26.)),
                );
                if response.clicked() || response.secondary_clicked() {
                    editor.cancel();
                    self.selected = Some(block.id);
                    self.selected_label = Some(id);
                    self.drag = None;
                    self.menu = None;
                    self.reveal = layer
                        .view
                        .as_ref()
                        .and_then(|view| view.labels.iter().find(|l| l.id == id))
                        .map(|label| label.bounds)
                        .or_else(|| layer.ink.target_bounds(id))
                        .map(|r| r.center());
                    ui.ctx().request_repaint();
                }
                let popup = egui::Popup::context_menu(&response);
                let popup_id = popup.get_id();
                popup
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        self.sidebar_menu = Some(popup_id);
                        crate::menu::style(ui.style_mut());
                        ui.set_width(244.);
                        self.annotation_menu(ui, sheet, page, i, id, prefs, editor);
                        self.sheet_menu(
                            ui,
                            sheet,
                            page,
                            Some(block.id),
                            layer.rect.center(),
                            prefs,
                            editor,
                        );
                    });
            }
        }
        if count == 0 {
            ui.weak(tr!("drawings.no_annotations"));
        }
    }

    pub fn controls(&self, ui: &mut egui::Ui, sheet: &mut DrawingSheet, page: Option<&Page>) {
        let (Some(page), Some(id)) = (page, self.selected) else {
            return;
        };
        let Some(old) = page.blocks.iter().find(|b| b.id == id) else {
            return;
        };
        let mut content = old.content.clone();
        ui.label(RichText::new(content_label(&content)).strong());
        ui.push_id(("drawing_block", id), |ui| match &mut content {
            DrawingContent::View { back_edges, .. } => {
                let mut show = back_edges.unwrap_or(sheet.back_edges);
                if ui
                    .control_checkbox(&mut show, tr!("sidebar.back_edges"))
                    .changed()
                {
                    *back_edges = Some(show);
                }
            }
            DrawingContent::Note(text) | DrawingContent::Table(text) => {
                let table = matches!(old.content, DrawingContent::Table(_));
                if table {
                    ui.weak(tr!("drawings.table_hint"));
                }
                ui.add(
                    egui::TextEdit::multiline(text)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                )
                .accessible_name(content_label(&old.content));
            }
            DrawingContent::Sequence if !sheet.exploded => {
                ui.add(
                    egui::TextEdit::multiline(&mut sheet.assembly_sequence)
                        .hint_text(tr!("drawings.assembly_sequence_hint"))
                        .desired_width(f32::INFINITY),
                )
                .accessible_name(tr!("drawings.assembly_sequence"));
            }
            _ => {}
        });
        if old.content != content
            && let Some(block) = block_mut(sheet, page, id)
        {
            block.content = content;
        }
    }

    pub(super) fn annotation_selected(&self) -> bool {
        self.selected_label.is_some()
    }

    fn delete_annotation(
        &mut self,
        sheet: &mut DrawingSheet,
        page: &Page,
        i: usize,
        target: LabelId,
        editor: &mut layout::Editor,
    ) {
        let block = &page.blocks[i];
        let DrawingContent::View { orientation, .. } = block.content else {
            return;
        };
        let Some(view) = &page.layers[i].view else {
            return;
        };
        match target {
            LabelId::Annotation(index) => {
                if !sheet
                    .annotations
                    .get(index)
                    .is_some_and(|a| a.view == block.id)
                {
                    return;
                }
                sheet.annotations.remove(index);
            }
            LabelId::Printed(DrawingTarget::Dimension(edge)) => {
                if !view.dimensions.contains(&edge) {
                    return;
                }
                toggle(sheet, page, i, edge);
            }
            LabelId::Printed(item @ DrawingTarget::Part(_)) => {
                sheet
                    .placements
                    .retain(|p| (p.view, p.orientation, p.target) != (block.id, orientation, item));
            }
            LabelId::Printed(item) => {
                let key = (block.id, orientation, item);
                if !view.labels.iter().any(|l| l.id == target)
                    || sheet.hidden_indicators.contains(&key)
                {
                    return;
                }
                sheet.hidden_indicators.push(key);
            }
        }
        self.selected_label = None;
        editor.cancel();
    }

    fn annotation_menu(
        &mut self,
        ui: &mut egui::Ui,
        sheet: &mut DrawingSheet,
        page: &Page,
        i: usize,
        target: LabelId,
        prefs: &mut Preferences,
        editor: &mut layout::Editor,
    ) {
        let block = &page.blocks[i];
        let DrawingContent::View { orientation, .. } = block.content else {
            return;
        };
        match target {
            LabelId::Annotation(index) => {
                let Some(note) = sheet
                    .annotations
                    .get_mut(index)
                    .filter(|a| a.view == block.id)
                else {
                    return;
                };
                menu_group(ui, "dimension", layout::tool_label(note.kind));
                if note.kind == DrawingTool::Leader {
                    ui.text_edit_singleline(&mut note.text)
                        .accessible_name(tr!("drawings.note"));
                }
                if !matches!(
                    note.kind,
                    DrawingTool::Center | DrawingTool::Leader | DrawingTool::Pan
                ) {
                    tolerance::menu(
                        ui,
                        &mut note.tolerance,
                        page.units,
                        note.kind == DrawingTool::Angle,
                        page.tolerances.resolve(note.kind, None),
                    );
                }
                let alternate = match note.kind {
                    DrawingTool::Radius => {
                        Some((tr!("drawings.as_diameter"), DrawingTool::Diameter))
                    }
                    DrawingTool::Diameter => Some((tr!("drawings.as_radius"), DrawingTool::Radius)),
                    _ => None,
                };
                if let Some((title, kind)) = alternate
                    && ui.button(title).clicked()
                {
                    // Preserve the allowable bore sizes across R ↔ Ø.
                    let ratio = if kind == DrawingTool::Radius { 0.5 } else { 2. };
                    note.tolerance = note.tolerance.map(|t| tolerance::rescale(t, ratio));
                    note.kind = kind;
                    ui.close();
                }
                if ui.button(tr!("drawings.reconnect")).clicked() {
                    editor.reconnect(prefs, index, note);
                    self.selected = Some(block.id);
                    self.selected_label = None;
                    ui.close();
                }
            }
            LabelId::Printed(item) => {
                let Some(view) = page.layers[i]
                    .view
                    .as_ref()
                    .filter(|view| view.labels.iter().any(|label| label.id == target))
                else {
                    return;
                };
                if let DrawingTarget::Dimension(edge) = item {
                    menu_group(ui, "dimension", layout::tool_label(DrawingTool::Edge));
                    tolerance::edge_menu(ui, sheet, block.id, orientation, edge, page);
                } else {
                    menu_group(ui, "dimension", tr!("drawings.indicator"));
                }
                if !matches!(item, DrawingTarget::Part(_))
                    && let Some(j) = sheet.placements.iter().position(|p| {
                        p.view == block.id && p.orientation == orientation && p.target == item
                    })
                    && ui.button(tr!("drawings.reset_position")).clicked()
                {
                    if matches!(item, DrawingTarget::Dimension(_))
                        && let Some(b) = block_mut(sheet, page, block.id)
                        && let DrawingContent::View { dimensions, .. } = &mut b.content
                    {
                        dimensions
                            .entry(orientation)
                            .or_insert_with(|| view.dimensions.clone());
                    }
                    sheet.placements.remove(j);
                    ui.close();
                }
            }
        }
        if ui.button(tr!("common.delete")).clicked() {
            self.delete_annotation(sheet, page, i, target, editor);
            ui.close();
        }
        ui.add_space(5.);
        menu_group(ui, "view", content_label(&block.content));
    }

    pub(super) fn blank_sheet(&mut self, ui: &mut egui::Ui, page: &Page,
        sheet: &mut DrawingSheet, prefs: &mut Preferences) {
        use crate::empty_state::{EmptyState, Illustration};
        EmptyState::new(tr!("empty.blank"), tr!("empty.blank_hint"))
            .illustrated(Illustration::Blank)
            .show_with_actions(ui, 1, |ui| {
                let button = crate::modal::primary_button(ui, tr!("empty.add_view"), true);
                egui::Popup::menu(&button).show(|ui| {
                    if let Some(orientation) = orientations(ui, None, sheet.exploded) {
                        let content = DrawingContent::View {
                            orientation, scale: None, back_edges: None, dimensions: Default::default(),
                        };
                        self.insert_content(sheet, page, prefs, (page.size * 0.5).to_pos2(), content);
                    }
                });
            });
    }

    fn insert_content(&mut self, sheet: &mut DrawingSheet, page: &Page, prefs: &mut Preferences,
        at: Pos2, content: DrawingContent) {
        if matches!(content, DrawingContent::View { orientation: 8, .. }) {
            sheet.section.get_or_insert_with(Default::default);
        }
        let rect = insertion_rect(&content, at, page.size, prefs.grid_step());
        let blocks = sheet.blocks.get_or_insert_with(|| page.blocks.clone());
        let id = (13..)
            .find(|&id| blocks.iter().all(|b| b.id != id))
            .unwrap();
        blocks.push(DrawingBlock {
            id,
            frame: page::normalized(rect, page.size),
            content,
        });
        self.selected = Some(id);
        self.selected_label = None;
        prefs.drawing_tool = DrawingTool::Select;
    }

    fn sheet_menu(
        &mut self,
        ui: &mut egui::Ui,
        sheet: &mut DrawingSheet,
        page: &Page,
        id: Option<u32>,
        at: Pos2,
        prefs: &mut Preferences,
        editor: &mut layout::Editor,
    ) {
        let block = page.blocks.iter().find(|b| Some(b.id) == id);
        let current = block.and_then(|b| match b.content {
            DrawingContent::View { orientation, .. } => Some(orientation),
            _ => None,
        });
        // A view has one orientation. Only empty paper offers insertion of a new view.
        let mut insert = None;
        let mut direction = None;
        if block.is_none() || current.is_some() {
            BenchUpApp::menu_submenu(ui, tr!("drawings.views"), Some("view"), |ui| {
                direction = orientations(ui, current, sheet.exploded);
            });
        }
        if let Some(orientation) = direction {
            if let Some(block) = block {
                if Some(orientation) != current {
                    orient(sheet, page, block.id, orientation);
                }
                ui.close();
                return;
            }
            insert = Some(DrawingContent::View {
                orientation,
                scale: None,
                back_edges: None,
                dimensions: Default::default(),
            });
        }
        if let Some(block) = block {
            view_scale_menu(ui, sheet, page, block);
        }
        BenchUpApp::menu_submenu(ui, tr!("drawings.sections"), Some("sheet_layout"), |ui| {
            if let Some(content) = sections(ui, sheet) {
                insert = Some(content);
            }
        });
        if let Some(block) = block {
            ui.separator();
            if let Some(orientation) = current {
                if let Some(index) = page.blocks.iter().position(|b| b.id == block.id)
                    && let Some(view) = &page.layers[index].view
                {
                    if !view.parts.is_empty() {
                        let missing = view
                            .parts
                            .iter()
                            .any(|part| !view.printed_parts.contains(&part.anchor.owner));
                        if ui
                            .add_enabled(
                                missing,
                                BenchUpApp::menu_item_button(
                                    ui,
                                    tr!("drawings.add_all_indicators"),
                                    Some("part_indicator"),
                                ),
                            )
                            .clicked()
                        {
                            editor.cancel();
                            add_all_parts(sheet, page, index);
                            ui.close();
                            ui.ctx().request_repaint();
                        }
                    }
                    for (label, add) in [
                        (tr!("drawings.auto_edges"), true),
                        (tr!("drawings.clear_edges"), false),
                    ] {
                        let enabled = if add {
                            view.projection
                                .automatic
                                .iter()
                                .any(|id| !view.dimensions.contains(id))
                        } else {
                            !view.dimensions.is_empty()
                        };
                        let icon = if add { "dimension" } else { "close" };
                        if ui
                            .add_enabled(
                                enabled,
                                BenchUpApp::menu_item_button(ui, label, Some(icon)),
                            )
                            .clicked()
                            && let Some(b) = block_mut(sheet, page, block.id)
                            && let DrawingContent::View { dimensions, .. } = &mut b.content
                        {
                            let mut ids = Vec::new();
                            if add {
                                ids = view.dimensions.clone();
                                for &edge in &view.projection.automatic {
                                    if !ids.contains(&edge) {
                                        ids.push(edge);
                                    }
                                }
                            }
                            dimensions.insert(orientation, ids);
                            if !add {
                                sheet
                                    .edge_tolerances
                                    .retain(|t| (t.view, t.orientation) != (block.id, orientation));
                            }
                            ui.close();
                        }
                    }
                }
                if sheet.hidden_indicators.iter().any(|&(v, o, t)| {
                    v == block.id && o == orientation && !matches!(t, DrawingTarget::Part(_))
                }) && ui
                    .add(BenchUpApp::menu_item_button(
                        ui,
                        tr!("drawings.restore_indicators"),
                        Some("history"),
                    ))
                    .clicked()
                {
                    sheet.hidden_indicators.retain(|&(v, o, t)| {
                        v != block.id || o != orientation || matches!(t, DrawingTarget::Part(_))
                    });
                    ui.close();
                }
                ui.separator();
            }
            let delete = if current.is_some() {
                tr!("drawings.delete_view")
            } else {
                tr!("common.delete")
            };
            if ui
                .add(BenchUpApp::menu_item_button(ui, delete, Some("delete")))
                .clicked()
            {
                remove(sheet, page, block.id);
                self.selected = None;
                ui.close();
            }
        }
        if let Some(content) = insert {
            self.insert_content(sheet, page, prefs, at, content);
            ui.close();
        }
    }

    /// Paint the sheet and return the pan delta. Egui only reports clicked() for gestures that
    /// stayed within its click threshold, never at the end of a drag.
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        canvas_keys: bool,
        body: Rect,
        page: &Page,
        sheet: &mut DrawingSheet,
        prefs: &mut Preferences,
        units: benchup_core::UnitSettings,
        editor: &mut layout::Editor,
    ) -> Vec2 {
        let zoom = body.width() / page.size.x;
        let screen = |p: Pos2| body.min + p.to_vec2() * zoom;
        let local = |p: Pos2| ((p - body.min) / zoom).to_pos2();
        let rect = |i: usize| {
            Rect::from_min_size(
                screen(page.layers[i].rect.min),
                page.layers[i].rect.size() * zoom,
            )
        };
        let tool = prefs.effective_tool(Some(page));
        let selected = page.blocks.iter().position(|b| Some(b.id) == self.selected);
        let resizing = self.selected_label.is_none();
        let hit = |p: Pos2| {
            if let Some(i) = selected
                && resizing
                && let Some(handle) = handles(rect(i))
                    .into_iter()
                    .enumerate()
                    .position(|(j, q)| j != 4 && (p - q).abs().max_elem() <= 6.)
            {
                return Some((i, handle));
            }
            (0..page.layers.len())
                .rev()
                .find(|&i| rect(i).contains(p))
                .map(|i| (i, 4))
        };
        let painter = ui
            .painter()
            .with_clip_rect(response.rect.intersect(ui.clip_rect()));
        let paper = painter.with_clip_rect(painter.clip_rect().intersect(body));
        let pointer = response.hover_pos();
        let resolve_edge = |id: u32, key: DrawingEdge| {
            let i = page.blocks.iter().position(|b| b.id == id)?;
            let view = page.layers[i].view.as_ref()?;
            Some((i, view, *view.projection.edges.get(&key)?))
        };
        let highlight_part = |i: usize, view: &page::PlacedView, face| {
            let clip = paper.with_clip_rect(paper.clip_rect().intersect(rect(i)));
            view.projection
                .highlight_part(&clip, screen(view.origin), view.factor * zoom, face);
        };
        // Placement owns the next click even when it lands on another label,
        // edge or handle. Keep the retained page unchanged until that click.
        if editor.placing() {
            self.drag = None;
            self.selected_label = None;
            page.paint_preview(&paper, body, editor.placing_part.as_ref());
            if response.secondary_clicked() {
                editor.cancel();
                ui.ctx().request_repaint();
                return Vec2::ZERO;
            }
            if response.dragged_by(PointerButton::Middle) {
                return response.drag_delta();
            }
            if let Some(p) = pointer {
                ui.ctx().set_cursor_icon(if editor.placing_part.is_some() {
                    CursorIcon::Crosshair
                } else {
                    CursorIcon::Move
                });
                if let Some(layout::PartPlacement {
                    view: id,
                    target,
                    face,
                    ..
                }) = editor.placing_part
                {
                    let Some((i, view, part)) =
                        page.blocks.iter().position(|b| b.id == id).and_then(|i| {
                            let view = page.layers[i].view.as_ref()?;
                            let part = view.parts.iter().find(|part| part.target == target)?;
                            Some((i, view, part))
                        })
                    else {
                        editor.cancel();
                        return Vec2::ZERO;
                    };
                    let frame = page.layers[i].rect;
                    let mut ink = layout::Ink::default();
                    let Some(label) = view.face_label(&mut ink, frame, part, face, local(p)) else {
                        editor.cancel();
                        return Vec2::ZERO;
                    };
                    highlight_part(i, view, face);
                    let clip = paper.with_clip_rect(paper.clip_rect().intersect(rect(i)));
                    ink.paint_at(&clip, body.min, zoom);
                    if response.clicked()
                        && let DrawingContent::View { orientation, .. } = page.blocks[i].content
                    {
                        save_placement(
                            sheet,
                            id,
                            orientation,
                            target,
                            label.position / frame.size(),
                        )
                        .face = Some(face);
                        self.selected = Some(id);
                        self.selected_label = Some(label.id);
                        editor.placing_part = None;
                        ui.ctx().request_repaint();
                    }
                } else if let Some((id, key)) = editor.placing_edge {
                    let Some((i, view, edge)) = resolve_edge(id, key)
                        .filter(|(_, view, _)| !view.dimensions.contains(&key))
                    else {
                        editor.cancel();
                        return Vec2::ZERO;
                    };
                    let frame = page.layers[i].rect;
                    let ends = view.ends(edge);
                    let mut ink = layout::Ink::default();
                    ink.color(ANNOTATION_INK);
                    let label = page::dimension(
                        &mut ink,
                        frame,
                        ends,
                        &tolerance::length(
                            units,
                            edge.length,
                            page.tolerances.resolve(DrawingTool::Edge, None),
                        ),
                        &[],
                        DrawingTarget::Dimension(key),
                        Some(local(p) - ends[0].lerp(ends[1], 0.5)),
                    );
                    let clip = paper.with_clip_rect(paper.clip_rect().intersect(rect(i)));
                    ink.paint_at(&clip, body.min, zoom);
                    if response.clicked() {
                        toggle(sheet, page, i, key);
                        move_label(sheet, &page.blocks[i], frame, label, Vec2::ZERO);
                        self.selected = Some(id);
                        self.selected_label = Some(label.id);
                        editor.placing_edge = None;
                        ui.ctx().request_repaint();
                    }
                }
            }
            return Vec2::ZERO;
        }
        let hovered = pointer.and_then(hit);
        let rim_hit = matches!(tool, DrawingTool::Edge | DrawingTool::Distance | DrawingTool::Radius | DrawingTool::Diameter | DrawingTool::Center)
            && hovered.is_some_and(|(i, handle)| handle == 4 && page.picks.iter().any(|v|
                v.has_rim(page.blocks[i].id, local(pointer.unwrap()), 5. / zoom)));
        let label_hit = |p| {
            let (i, 4) = hit(p)? else { return None };
            label_at(page.layers[i].view.as_ref()?, local(p), zoom).map(|l| (i, l))
        };
        let hovered_label = pointer.and_then(label_hit);
        // Include annotation strokes (leaders, arcs and center marks) on click.
        let clicked_label = if response.clicked() && !rim_hit {
            hovered_label.map(|(_, label)| label.id).or_else(|| {
                let (i, 4) = hovered? else { return None };
                page.layers[i].ink.target_at(local(pointer?), 4. / zoom)
            })
        } else {
            None
        };
        let mut pan = Vec2::ZERO;
        let accent = Color32::from_rgb(0, 119, 118);
        // Resolve the target once. Moving into the popup must not retarget
        // the menu to another edge or a different copy of the same view.
        let edge_hit = || {
            if hovered_label.is_some() || rim_hit {
                return None;
            }
            let (i, 4) = hovered? else { return None };
            let view = page.layers[i].view.as_ref()?;
            let edge = view.nearest(local(pointer?), 5. / zoom)?;
            Some((i, edge))
        };
        let popup = egui::Popup::context_menu(response);
        let was_open = popup.is_open();
        let mut open = false;
        if response.secondary_clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            let hit = hit(p);
            let id = hit.map(|(i, _)| page.blocks[i].id);
            let target = hit.and_then(|(i, _)| {
                let layer = &page.layers[i];
                let at = local(p);
                let label = layer
                    .view
                    .as_ref()?
                    .labels
                    .iter()
                    .rev()
                    .find(|l| l.bounds.expand(2. / zoom).contains(at));
                label
                    .map(|l| l.id)
                    .or_else(|| layer.ink.target_at(at, 4. / zoom))
            });
            self.selected = id;
            self.selected_label = target;
            let edge = if let (Some((i, 4)), None) = (hit, target) {
                page.layers[i]
                    .view
                    .as_ref()
                    .and_then(|view| view.nearest(local(p), 5. / zoom))
                    .map(|edge| edge.id)
            } else {
                None
            };
            self.menu = Some(Menu::Sheet {
                id,
                at: local(p),
                target,
                edge,
            });
            open = true;
        } else if !was_open
            && tool == DrawingTool::Edge
            && response.clicked()
            && clicked_label.is_none()
            && let Some((i, edge)) = edge_hit()
        {
            let id = page.blocks[i].id;
            self.selected = Some(id);
            self.selected_label = None;
            self.menu = Some(Menu::Edge(id, edge.id));
            open = true;
        }

        // Resolve the gesture before painting so the grid sits below the ink
        // from the first frame of a block drag through the last held frame.
        self.sidebar_menu = self
            .sidebar_menu
            .filter(|&id| egui::Popup::is_id_open(ui.ctx(), id));
        let context_open = open || was_open || self.sidebar_menu.is_some();
        if context_open {
            self.drag = None;
        } else if response.drag_started_by(PointerButton::Primary) {
            self.selected_label = None;
            self.drag = ui
                .input(|input| input.pointer.press_origin())
                .and_then(|p| {
                    let (i, handle) = hit(p)?;
                    let id = page.blocks[i].id;
                    self.selected = Some(id);
                    let label = label_hit(p).map(|(_, label)| label);
                    self.selected_label = label.map(|l| l.id);
                    Some(Drag {
                        label,
                        id,
                        handle,
                        origin: p,
                        rect: page.layers[i].rect,
                    })
                });
        }
        if self.drag.as_ref().is_some_and(|d| d.label.is_none())
            && response.dragged_by(PointerButton::Primary)
        {
            renderer::drawing_lines::Paths::grid(
                &paper,
                body,
                prefs.grid_step() * zoom,
                prefs.zoom / 100.,
            );
        }
        page.paint(&paper, body);

        let highlight = |i: usize, edge: projection::Edge| {
            let view = page.layers[i].view.as_ref().unwrap();
            let color = if view.dimensions.contains(&edge.id) {
                ANNOTATION_INK
            } else {
                accent
            };
            let clip = painter.with_clip_rect(rect(i).intersect(painter.clip_rect()));
            view.highlight(&clip, body.min, zoom, edge, Stroke::new(3., color));
            color
        };
        let outline = |i: usize, label: Label, strong: bool| {
            let p = painter.with_clip_rect(rect(i).intersect(painter.clip_rect()));
            let numbered = matches!(label.id, LabelId::Printed(target) if !matches!(target, DrawingTarget::Dimension(_)));
            let color = if numbered {
                INDICATOR_INK
            } else {
                ANNOTATION_INK
            };
            let stroke = Stroke::new(if strong { 2. } else { 1. }, color);
            if let Some(line) = label.line {
                p.line_segment(line.map(screen), stroke);
            }
            let bounds =
                Rect::from_min_max(screen(label.bounds.min), screen(label.bounds.max)).expand(2.);
            if numbered {
                p.circle_stroke(bounds.center(), bounds.width() * 0.5, stroke);
            } else {
                p.rect_stroke(bounds, 3, stroke, egui::StrokeKind::Outside);
            }
        };
        // Resolve the selection after the click. The hit-test selection above
        // may still refer to the previous section on the menu's first frame.
        let paint_selection = |canvas: &Self| {
            let Some(i) = page
                .blocks
                .iter()
                .position(|b| Some(b.id) == canvas.selected)
            else {
                return;
            };
            let r = rect(i);
            if context_open || canvas.selected_label.is_none() {
                painter.rect_stroke(r, 0, Stroke::new(1.2, accent), egui::StrokeKind::Middle);
            }
            if canvas.selected_label.is_none() {
                for (j, p) in handles(r).into_iter().enumerate() {
                    if j == 4 {
                        continue;
                    }
                    let active = canvas.drag.as_ref().is_some_and(|d| d.handle == j)
                        || !context_open && pointer.is_some_and(|q| (q - p).abs().max_elem() <= 6.);
                    painter.rect(
                        Rect::from_center_size(p, Vec2::splat(if active { 10. } else { 8. })),
                        1,
                        if active { accent } else { Color32::WHITE },
                        Stroke::new(1.3, accent),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            if let Some(id) = canvas.selected_label
                && let Some(view) = &page.layers[i].view
            {
                if let Some(label) = view.labels.iter().find(|l| l.id == id) {
                    outline(i, *label, true);
                } else if let Some(bounds) = page.layers[i].ink.target_bounds(id) {
                    painter.rect_stroke(
                        Rect::from_min_max(screen(bounds.min), screen(bounds.max)).expand(2.),
                        3,
                        Stroke::new(2., ANNOTATION_INK),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        };
        if context_open {
            paint_selection(self);
        }
        let popup = if open {
            popup.open_memory(egui::SetOpenCommand::Bool(true))
        } else {
            popup
        };
        let popup = if matches!(
            self.menu,
            Some(Menu::Sheet {
                target: Some(_),
                ..
            })
        ) {
            popup.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        } else {
            popup
        };
        popup.show(|ui| {
            crate::menu::style(ui.style_mut());
            match self.menu {
                Some(Menu::Sheet {
                    id,
                    at,
                    target,
                    edge,
                }) => {
                    if let (Some(id), Some(key)) = (id, edge)
                        && let Some((i, _, edge)) = resolve_edge(id, key)
                    {
                        highlight(i, edge);
                    }
                    if let Some(target) = target
                        && let Some(i) = page.blocks.iter().position(|b| Some(b.id) == id)
                    {
                        ui.set_width(244.);
                        self.annotation_menu(ui, sheet, page, i, target, prefs, editor);
                    }
                    self.sheet_menu(ui, sheet, page, id, at, prefs, editor);
                }
                Some(Menu::Edge(id, key)) => {
                    let Some((i, view, edge)) = resolve_edge(id, key) else {
                        ui.close();
                        return;
                    };
                    highlight(i, edge);
                    let exists = view.dimensions.contains(&key);
                    let action = if exists {
                        tr!("common.delete")
                    } else {
                        tr!("measurement_tools.add_dimension")
                    };
                    if ui.button(action).clicked() {
                        if exists {
                            toggle(sheet, page, i, key);
                        } else {
                            editor.placing_edge = Some((id, key));
                            ui.ctx().request_repaint();
                        }
                        ui.close();
                    }
                }
                None => ui.close(),
            }
        });
        if context_open {
            return Vec2::ZERO;
        }

        if response.dragged_by(PointerButton::Middle) {
            pan = response.drag_delta();
        }
        if response.dragged_by(PointerButton::Primary)
            || response.drag_stopped_by(PointerButton::Primary)
        {
            if let Some(drag) = &self.drag {
                if let Some(p) = response.interact_pointer_pos() {
                    let delta = (p - drag.origin) / zoom;
                    if let Some(label) = drag.label {
                        if let Some(block) = page.blocks.iter().find(|b| b.id == drag.id) {
                            move_label(sheet, block, drag.rect, label, delta);
                        }
                    } else if let Some(block) = block_mut(sheet, page, drag.id) {
                        let step = prefs.grid_snap.then(|| prefs.grid_step());
                        let new = drag_rect(
                            drag.rect,
                            drag.handle,
                            delta,
                            page.size,
                            step,
                            minimum(&block.content),
                        );
                        block.frame = page::normalized(new, page.size);
                    }
                }
            } else {
                // A drag that began on empty paper stays a pan across blocks.
                pan = response.drag_delta();
            }
        }
        if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        let mut icon = if tool == DrawingTool::PartIndicator {
            CursorIcon::Crosshair
        } else {
            CursorIcon::Grab
        };
        if let Some((i, handle)) = hovered {
            icon = cursor(handle);
            if Some(i) != selected {
                painter.rect_stroke(
                    rect(i),
                    0,
                    Stroke::new(1., accent.gamma_multiply(0.55)),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if response.clicked() {
            self.selected = hovered.map(|(i, _)| page.blocks[i].id);
            self.selected_label = clicked_label;
        } else if let Some(i) = selected
            && self.drag.is_none()
            && canvas_keys
            && response.enabled()
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Delete))
        {
            if let Some(target) = self.selected_label {
                self.delete_annotation(sheet, page, i, target, editor);
            } else {
                remove(sheet, page, page.blocks[i].id);
            }
            // A held Delete key must never cascade from a label to its parent.
            self.selected = None;
            return Vec2::ZERO;
        }
        paint_selection(self);
        let tip = |value: String, color: Color32| {
            let galley = painter.layout_no_wrap(value, FontId::proportional(12.), Color32::WHITE);
            let pos = pointer.unwrap() + egui::vec2(12., -26.);
            let bounds = painter.clip_rect().shrink2(egui::vec2(6., 3.));
            let pos = pos.min(bounds.max - galley.size()).max(bounds.min);
            painter.rect_filled(
                Rect::from_min_size(pos, galley.size()).expand2(egui::vec2(6., 3.)),
                4,
                color,
            );
            painter.galley(pos, galley, Color32::WHITE);
        };
        if let Some((i, label)) = hovered_label
            && !response.dragged()
        {
            if self.selected_label != Some(label.id) || selected != Some(i) {
                outline(i, label, false);
            }
            icon = CursorIcon::Move;
        } else if tool == DrawingTool::Edge
            && !response.dragged()
            && let Some((i, edge)) = edge_hit()
        {
            let color = highlight(i, edge);
            tip(units.format_length(edge.length), color);
            icon = CursorIcon::PointingHand;
        } else if tool == DrawingTool::PartIndicator
            && !response.dragged()
            && let Some((i, 4)) = hovered
            && let Some(view) = &page.layers[i].view
            && let Some((part, face)) = view.part_at(local(pointer.unwrap()))
        {
            highlight_part(i, view, face);
            tip(part.title.clone(), accent);
            if response.clicked() && clicked_label.is_none() {
                editor.placing_part = Some(layout::PartPlacement {
                    view: page.blocks[i].id,
                    target: part.target,
                    face,
                    base: page.layers[i]
                        .ink
                        .without_target(LabelId::Printed(part.target)),
                });
            }
            icon = CursorIcon::Crosshair;
        } else if !matches!(tool, DrawingTool::Select | DrawingTool::Edge)
            && let Some((i, 4)) = hovered
            && page.layers[i].view.is_some()
        {
            icon = CursorIcon::Crosshair;
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(if let Some(drag) = &self.drag {
                cursor(drag.handle)
            } else if response.dragged() {
                CursorIcon::Grabbing
            } else {
                icon
            });
        }
        if response.clicked() || response.secondary_clicked() || response.dragged() {
            ui.ctx().request_repaint();
        }
        pan
    }
}

#[derive(Default)]
pub(super) struct History {
    undo: Vec<(DrawingSet, usize)>,
    redo: Vec<(DrawingSet, usize)>,
    grouping: bool,
}
impl History {
    pub fn record(&mut self, before: DrawingSet, index: usize, changed: bool, active: bool) {
        if changed {
            if !self.grouping {
                if self.undo.len() >= 100 {
                    self.undo.remove(0);
                }
                self.undo.push((before, index));
            }
            self.redo.clear();
            self.grouping = active;
        }
        if !active {
            self.grouping = false;
        }
    }
    pub fn available(&self, redo: bool) -> bool {
        !(if redo { &self.redo } else { &self.undo }).is_empty()
    }
    pub fn restore(&mut self, set: &mut DrawingSet, index: &mut usize, redo: bool) -> bool {
        self.grouping = false;
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some((previous, at)) = from.pop() else {
            return false;
        };
        to.push((
            std::mem::replace(set, previous),
            std::mem::replace(index, at),
        ));
        true
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn assert_aligned(rect: Rect, paper: Vec2, step: f32) {
        assert!(
            Rect::from_min_size(Pos2::ZERO, paper)
                .expand(0.001)
                .contains_rect(rect)
        );
        for edge in [rect.left(), rect.top(), rect.right(), rect.bottom()] {
            let units = edge / step;
            assert!(
                (units - units.round()).abs() < 0.0001,
                "off grid: {edge} at step {step}"
            );
        }
    }

    #[test]
    fn drawings_new_blocks_snap_position_and_size_at_all_sheet_boundaries() {
        let contents = [
            view(13, 0.).content,
            DrawingContent::Note(String::new()),
            DrawingContent::Table(String::new()),
            DrawingContent::Title,
            DrawingContent::Stock,
            DrawingContent::Parts,
            DrawingContent::Machining,
            DrawingContent::Sequence,
        ];
        for paper in [Paper::A3, Paper::A5, Paper::Letter] {
            for landscape in [false, true] {
                let prefs = Preferences {
                    paper,
                    landscape,
                    grid_snap: false,
                    ..Default::default()
                };
                let size = page::body_size(&settings(&DrawingSheet::default(), &prefs), "Test");
                for mm in [1., 7., 10., 27., 50.] {
                    let step = page::grid_step(mm);
                    for content in &contents {
                        for pos in [
                            egui::pos2(212.4, 163.8),
                            Pos2::ZERO,
                            size.to_pos2(),
                            egui::pos2(size.x, 0.),
                            egui::pos2(0., size.y),
                        ] {
                            let rect = insertion_rect(content, pos, size, step);
                            assert_aligned(rect, size, step);
                            let min = minimum(content);
                            assert!(
                                rect.width() >= min.x - 0.001 && rect.height() >= min.y - 0.001
                            );
                            for handle in 0..9 {
                                for delta in [size, -size] {
                                    assert_aligned(
                                        drag_rect(rect, handle, delta, size, Some(step), min),
                                        size,
                                        step,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn drawings_template_spacing_is_frozen_and_legacy_frames_are_unchanged() {
        let mut set = assembly_set();
        let mut prefs = Preferences {
            grid_mm: 7.,
            grid_snap: false,
            ..Default::default()
        };
        prefs.initialize_sheets(&mut set.sheets);
        prefs.grid_mm = 15.;
        let serialized = serde_json::to_string(&set).unwrap();
        let restored: DrawingSet = serde_json::from_str(&serialized).unwrap();
        assert_eq!(restored.sheets[0].template_grid_mm, Some(7.));
        let old: DrawingSheet = serde_json::from_str(r#"{"title":"Old"}"#).unwrap();
        assert_eq!(old.template_grid_mm, None);
        let block = view(7, 0.123);
        let rect = page::frame(&block, egui::vec2(623., 420.));
        assert!((rect.min.x - 0.123 * 623.).abs() < 0.001);
        let free = drag_rect(
            rect,
            4,
            Vec2::splat(3.4),
            egui::vec2(623., 420.),
            None,
            minimum(&block.content),
        );
        assert!(free.min.distance(rect.min + Vec2::splat(3.4)) < 0.001);
        assert_ne!(prefs.grid_step(), page::grid_step(7.));
    }

    #[test]
    fn drawings_drag_all_handles_snap_and_history() {
        let size = egui::vec2(500., 400.);
        let rect = Rect::from_min_size(egui::pos2(50., 50.), egui::vec2(200., 130.));
        for (handle, point) in handles(rect).iter().enumerate() {
            let next = drag_rect(
                rect,
                handle,
                egui::vec2(17., 18.),
                size,
                Some(10.),
                Vec2::splat(20.),
            );
            let direction = egui::vec2(
                if handle == 4 || handle % 3 != 1 {
                    20.
                } else {
                    0.
                },
                if handle == 4 || handle / 3 != 1 {
                    20.
                } else {
                    0.
                },
            );
            assert_eq!(handles(next)[handle], *point + direction);
            if handle == 4 {
                assert_eq!(next.size(), rect.size());
            } else {
                assert_eq!(handles(next)[8 - handle], handles(rect)[8 - handle]);
            }
        }
        let mut history = History::default();
        let mut set = assembly_set();
        let mut index = 0;
        for value in ["drag", "release"] {
            let old = set.clone();
            set.sheets[0].title = value.into();
            history.record(old, 0, true, value == "drag");
        }
        assert!(history.restore(&mut set, &mut index, false));
        assert_eq!(set, assembly_set());
        assert!(!history.available(false));
        assert!(history.restore(&mut set, &mut index, true));
        assert_eq!(set.sheets[0].title, "release");
    }

    fn view(id: u32, x: f32) -> DrawingBlock {
        DrawingBlock {
            id,
            frame: [x, 0.02, 0.45, 0.52],
            content: DrawingContent::View {
                orientation: 7,
                scale: None,
                back_edges: None,
                dimensions: Default::default(),
            },
        }
    }

    #[test]
    fn drawings_empty_paper_pans_and_views_are_directly_editable() {
        use crate::test_ui::ContextExt as _;
        let mut doc = Document::default();
        doc.drawings = assembly_set();
        let edge = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        doc.drawings.sheets[0].blocks = Some(vec![view(13, 0.02)]);
        let scene = Scene::new("Rail".into(), doc.display.clone(), doc.model.clone());
        let units = benchup_core::UnitSettings::default();
        let mut source = None;
        page::Source::update(&mut source, &scene, &doc.drawings, 0, units, 1, false).unwrap();
        let settings = settings(&doc.drawings.sheets[0], &Preferences::default());
        let page = Page::build(
            source.as_mut().unwrap(),
            &scene,
            &doc.drawings,
            0,
            &settings,
            false,
        );
        let point = page.layers[0].view.as_ref().unwrap().origin;
        let body = Rect::from_min_size(Pos2::ZERO, page.size);
        let ctx = egui::Context::default();
        let mut state = State::default();
        let sheet = &mut doc.drawings.sheets[0];
        let original = sheet.clone();
        let frame_with = |state: &mut State,
                          sheet: &mut DrawingSheet,
                          pos: Pos2,
                          pressed: Option<bool>,
                          button: PointerButton| {
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut pan = Vec2::ZERO;
            let out = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(body),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(body, Sense::click_and_drag());
                    pan = state.canvas.show(
                        ui,
                        &response,
                        true,
                        body,
                        &page,
                        sheet,
                        &mut state.preferences,
                        units,
                        &mut state.editor,
                    );
                },
            );
            (pan, out)
        };
        let frame =
            |state: &mut State, sheet: &mut DrawingSheet, pos: Pos2, pressed: Option<bool>| {
                frame_with(state, sheet, pos, pressed, PointerButton::Primary)
            };
        let paper = body.center();
        let moved = paper + egui::vec2(-100., -70.);
        frame(&mut state, sheet, paper, None);
        frame(&mut state, sheet, paper, Some(true));
        let callbacks = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter(|shape| matches!(shape.shape, egui::Shape::Callback(_)))
                .count()
        };
        let (pan, panned) = frame(&mut state, sheet, moved, None);
        let ink = callbacks(&panned);
        assert_eq!(ink, 1, "panning paints only the view");
        assert_eq!(pan, moved - paper);
        frame(&mut state, sheet, moved, Some(false));
        let click = |state: &mut State, sheet: &mut DrawingSheet, at| {
            for pressed in [None, Some(true), Some(false)] {
                frame(state, sheet, at, pressed);
            }
        };
        let empty = point + egui::vec2(0., 40.);
        // The menu stays attached to the click even over empty paper. The
        // paper menu must never inherit the previously selected block.
        let has_frame = |output: &egui::FullOutput| {
            output.shapes.iter().any(|s| {
                matches!(&s.shape,
            egui::Shape::Rect(r) if r.stroke.width == 1.2 && r.rect.center().distance(point) < 0.01)
            })
        };
        for pos in [empty, point, paper] {
            for pressed in [None, Some(true), Some(false)] {
                let (_, output) =
                    frame_with(&mut state, sheet, pos, pressed, PointerButton::Secondary);
                if pressed == Some(false) {
                    assert_eq!(has_frame(&output), pos != paper);
                }
            }
            let (_, held) = frame(&mut state, sheet, paper, None);
            assert!(egui::Popup::is_any_open(&ctx));
            assert_eq!(has_frame(&held), pos != paper);
            let edge_highlight = held.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::LineSegment { stroke, .. } if stroke.width == 3. && stroke.color == Color32::from_rgb(0, 119, 118)));
            assert_eq!(edge_highlight, pos == point);
            egui::Popup::close_all(&ctx);
        }
        click(&mut state, sheet, empty);
        assert_eq!(state.canvas.selected, Some(13));
        assert_eq!(state.preferences.drawing_tool, DrawingTool::Select);
        click(&mut state, sheet, point);
        assert_eq!(state.canvas.selected, Some(13));
        assert!(!egui::Popup::is_any_open(&ctx));
        assert_eq!(*sheet, original);
        state.preferences.drawing_tool = DrawingTool::Edge;
        click(&mut state, sheet, point);
        assert!(
            matches!(state.canvas.menu, Some(Menu::Edge(13, DrawingEdge::Model(id))) if id == edge)
        );
        assert!(egui::Popup::is_any_open(&ctx));
        assert_eq!(*sheet, original);
        let (_, menu) = frame(&mut state, sheet, point, None);
        assert!(has_frame(&menu));
        assert!(!menu.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == tr!("drawings.copy_length")
                || t.galley.text() == units.format_length(1.))));
        let action = menu
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == tr!("measurement_tools.add_dimension") =>
                {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("add dimension menu action");
        click(&mut state, sheet, action);
        assert!(!egui::Popup::is_any_open(&ctx));
        assert!(state.editor.placing());
        assert_eq!(state.editor.hint(), tr!("drawings.place_dimension"));
        let view = page.layers[0].view.as_ref().unwrap();
        let key = DrawingEdge::Model(edge);
        let [a, b] = view.ends(view.projection.edges[&key]);
        let mid = a.lerp(b, 0.5);
        let offset = (b - a).normalized().rot90() * 6.;
        let preview = |out: &egui::FullOutput| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == units.format_length(1.) => {
                        Some(t.pos)
                    }
                    _ => None,
                })
                .expect("moving dimension preview")
        };
        let (_, left) = frame(&mut state, sheet, mid - offset, None);
        let (_, right) = frame(&mut state, sheet, mid + offset, None);
        assert_ne!(preview(&left), preview(&right));
        assert_eq!(*sheet, original, "hovering must not create undo entries");
        click(&mut state, sheet, mid + offset);
        assert!(!state.editor.placing());
        assert!(!egui::Popup::is_any_open(&ctx));
        let target = DrawingTarget::Dimension(key);
        assert_eq!(state.canvas.selected_label, Some(LabelId::Printed(target)));
        assert_eq!(sheet.placements.len(), 1);
        assert_eq!(sheet.placements[0].target, target);
        let saved = Vec2::from(sheet.placements[0].position) * page.layers[0].rect.size();
        assert!((saved - offset).length() < 0.01);
        let block = &sheet.blocks.as_ref().unwrap()[0];
        assert_eq!(block.frame, page.blocks[0].frame);
        let DrawingContent::View { dimensions, .. } = &block.content else {
            panic!()
        };
        assert_eq!(dimensions[&7], [DrawingEdge::Model(edge)]);

        click(&mut state, sheet, empty);
        // Only moving and resizing a block adds a grid GPU callback.
        for start in [point, page.layers[0].rect.right_bottom(), body.center()] {
            state.preferences.grid_snap = false;
            frame(&mut state, sheet, start, None);
            let (_, pressed) = frame(&mut state, sheet, start, Some(true));
            assert_eq!(callbacks(&pressed), ink);
            let end = start + egui::vec2(36., 26.);
            let (_, held) = frame(&mut state, sheet, end, None);
            let show = start != body.center();
            assert_eq!(callbacks(&held), ink + usize::from(show));
            let (_, released) = frame(&mut state, sheet, end, Some(false));
            assert_eq!(callbacks(&released), ink);
        }
    }

    fn place_birdhouse_labels(sheet: &mut DrawingSheet, page: &Page) {
        let front = page.layers[0].view.as_ref().unwrap();
        assert!(front.dimensions.is_empty());
        let block = block_mut(sheet, page, page.blocks[0].id).unwrap();
        let DrawingContent::View {
            orientation,
            dimensions,
            ..
        } = &mut block.content
        else {
            unreachable!()
        };
        dimensions.insert(*orientation, front.projection.automatic.clone());
        let iso = page.layers[1].view.as_ref().unwrap();
        assert!(iso.printed_parts.is_empty());
        assert_eq!(iso.parts.len(), 5);
        let rect = page.layers[1].rect;
        for (i, part) in iso.parts.iter().enumerate() {
            let center = rect.min + egui::vec2(rect.width() * (0.1 + i as f32 * 0.19), 19.);
            let label = iso.part_label(&mut layout::Ink::default(), rect, part, center);
            move_label(sheet, &page.blocks[1], rect, label, Vec2::ZERO);
        }
    }

    #[test]
    fn drawings_part_indicator_picks_back_through_the_birdhouse_hole() {
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        let mut front = view(13, 0.02);
        let DrawingContent::View {
            orientation,
            back_edges,
            ..
        } = &mut front.content
        else {
            unreachable!()
        };
        *orientation = 2;
        *back_edges = Some(true);
        doc.drawings.sheets[0].blocks = Some(vec![front]);
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let settings = settings(&doc.drawings.sheets[0], &Preferences::default());
        let mut source = None;
        page::Source::update(
            &mut source,
            &scene,
            &doc.drawings,
            0,
            Default::default(),
            1,
            false,
        )
        .unwrap();
        let page = Page::build(
            source.as_mut().unwrap(),
            &scene,
            &doc.drawings,
            0,
            &settings,
            false,
        );
        let view = page.layers[0].view.as_ref().unwrap();
        // Center of the opening, then 40 mm to either side on the front panel.
        let hole = view.origin - Vec2::Y * view.factor * view.projection.span.y * 0.10;
        let offset = Vec2::X * view.factor * 0.04;
        let (back, back_face) = view.part_at(hole).unwrap();
        let (front, front_face) = view.part_at(hole - offset).unwrap();
        assert_eq!(view.part_at(hole + offset).unwrap().1, front_face);
        assert_ne!(back_face, front_face);
        assert!(back.title.ends_with("Back"), "{}", back.title);
        assert!(front.title.ends_with("Front"), "{}", front.title);
        assert_ne!(back.target, front.target);
    }

    #[test]
    fn drawings_part_indicator_picks_one_visible_face_and_keeps_it_after_moving_and_reopening() {
        use crate::test_ui::ContextExt as _;
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        doc.drawings.sheets[0].blocks = Some(vec![view(13, 0.02), view(14, 0.52)]);
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let settings = settings(&doc.drawings.sheets[0], &Preferences::default());
        let mut source = None;
        let units = benchup_core::UnitSettings::default();
        page::Source::update(&mut source, &scene, &doc.drawings, 0, units, 1, false).unwrap();
        let mut build = |set: &DrawingSet| {
            Page::build(source.as_mut().unwrap(), &scene, set, 0, &settings, false)
        };
        let page = build(&doc.drawings);
        let frame = page.layers[0].rect;
        let iso = page.layers[0].view.as_ref().unwrap();
        assert!(iso.part_at(frame.min).is_none());
        // A thin side face of a board whose automatic leader would land elsewhere.
        let (point, target, face, anchor) = (0..frame.height() as i32)
            .find_map(|y| {
                (0..frame.width() as i32).find_map(|x| {
                    let point = frame.min + egui::vec2(x as f32 + 0.5, y as f32 + 0.5);
                    let (part, face) = iso.part_at(point)?;
                    let (_, row) = iso
                        .projection
                        .pick_face((point - iso.origin) / iso.factor)?;
                    let anchor = iso.projection.face_anchor(face, row)?;
                    assert!(iso.projection.face_anchor(face, row + 1).is_none());
                    (anchor.point.distance(part.anchor.point) > 0.005 && !anchor.behind)
                        .then_some((point, part.target, face, anchor))
                })
            })
            .expect("a visible face distinct from the automatic face");
        let body = Rect::from_min_size(Pos2::ZERO, page.size);
        let ctx = egui::Context::default();
        let mut state = State::default();
        state.preferences.drawing_tool = DrawingTool::PartIndicator;
        state.editor.activate(0, DrawingTool::PartIndicator);
        assert_eq!(state.editor.hint(), tr!("drawings.pick_part_face"));
        let click =
            |state: &mut State, sheet: &mut DrawingSheet, pos: Pos2, button: PointerButton| {
                for pressed in [None, Some(true), Some(false)] {
                    let mut events = vec![egui::Event::PointerMoved(pos)];
                    if let Some(pressed) = pressed {
                        events.push(egui::Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    let output = ctx.run_test_ui(
                        egui::RawInput {
                            screen_rect: Some(body),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            let response = ui.allocate_rect(body, Sense::click_and_drag());
                            state.canvas.show(
                                ui,
                                &response,
                                true,
                                body,
                                &page,
                                sheet,
                                &mut state.preferences,
                                units,
                                &mut state.editor,
                            );
                        },
                    );
                    if pressed == Some(true) {
                        assert_eq!(output.platform_output.cursor_icon, CursorIcon::Crosshair);
                    }
                }
            };
        let sheet = &mut doc.drawings.sheets[0];
        let original = sheet.clone();
        let destination = frame.right_top() + egui::vec2(-24., 26.);
        click(&mut state, sheet, point, PointerButton::Primary);
        let pick = state.editor.placing_part.as_ref().unwrap();
        assert_eq!((pick.view, pick.target, pick.face), (13, target, face));
        assert!(pick.base.is_none());
        assert_eq!(state.editor.hint(), tr!("drawings.place_indicator"));
        click(&mut state, sheet, destination, PointerButton::Secondary);
        assert!(!state.editor.placing());
        assert_eq!(*sheet, original);
        click(&mut state, sheet, point, PointerButton::Primary);
        click(&mut state, sheet, destination, PointerButton::Primary);
        assert!(!state.editor.placing());
        assert_eq!(sheet.placements.len(), 1);
        assert_eq!(sheet.placements[0].face, Some(face));
        assert_eq!(state.canvas.selected_label, Some(LabelId::Printed(target)));
        let printed = build(&doc.drawings);
        let label = printed.layers[0].view.as_ref().unwrap().labels[0];
        assert!(label.bounds.center().distance(destination) < 0.01);
        let sheet = &mut doc.drawings.sheets[0];
        move_label(
            sheet,
            &printed.blocks[0],
            frame,
            label,
            egui::vec2(-12., 20.),
        );
        sheet.blocks.as_mut().unwrap()[0].frame[2] = 0.38;
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let restored = project_files::decode(&bytes).unwrap();
        assert_eq!(restored.drawings.sheets[0].placements[0].face, Some(face));
        let resized = build(&restored.drawings);
        let view = resized.layers[0].view.as_ref().unwrap();
        let choice = view.parts.iter().find(|p| p.target == target).unwrap();
        assert_eq!(choice.anchor.point, anchor.point);
        assert_eq!(view.labels.len(), 1);
        assert!(resized.layers[1].view.as_ref().unwrap().labels.is_empty());
        let start = view.origin + pv(anchor.projected.truncate()) * view.factor;
        assert_eq!(resized.layers[0].ink.target_at(start, 0.01), Some(label.id));
        add_all_parts(&mut doc.drawings.sheets[0], &resized, 0);
        assert_eq!(doc.drawings.sheets[0].placements.len(), 5);
        assert_eq!(
            doc.drawings.sheets[0].placements[0],
            restored.drawings.sheets[0].placements[0]
        );
    }

    #[test]
    fn drawings_all_parts_fills_only_missing_indicators_in_one_view_and_one_history_step() {
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        doc.drawings.sheets[0].blocks = Some(vec![view(13, 0.02), view(14, 0.52)]);
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let settings = settings(&doc.drawings.sheets[0], &Preferences::default());
        let mut source = None;
        page::Source::update(
            &mut source,
            &scene,
            &doc.drawings,
            0,
            Default::default(),
            1,
            false,
        )
        .unwrap();
        let mut build = |set: &DrawingSet| {
            Page::build(source.as_mut().unwrap(), &scene, set, 0, &settings, false)
        };
        let empty = build(&doc.drawings);
        let target = empty.layers[0].view.as_ref().unwrap().parts[0].target;
        save_placement(
            &mut doc.drawings.sheets[0],
            13,
            7,
            target,
            egui::vec2(0.1, 0.5),
        );
        let before = doc.drawings.clone();
        let partial = build(&before);
        add_all_parts(&mut doc.drawings.sheets[0], &partial, 0);
        let mut history = History::default();
        history.record(before.clone(), 0, true, false);
        let filled = doc.drawings.clone();
        assert_eq!(filled.sheets[0].placements.len(), 5);
        assert_eq!(
            filled.sheets[0].placements[0],
            before.sheets[0].placements[0]
        );
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let restored = project_files::decode(&bytes).unwrap();
        assert_eq!(restored.drawings, filled);
        let page = build(&restored.drawings);
        let iso = page.layers[0].view.as_ref().unwrap();
        assert_eq!(iso.printed_parts.len(), 5);
        assert!(
            page.layers[1]
                .view
                .as_ref()
                .unwrap()
                .printed_parts
                .is_empty()
        );
        let model = Rect::from_center_size(iso.origin, iso.projection.span * iso.factor);
        for (i, label) in iso.labels.iter().enumerate() {
            assert!(page.layers[0].rect.contains_rect(label.bounds));
            assert!(!label.bounds.intersects(model));
            assert!(
                !iso.labels[..i]
                    .iter()
                    .any(|other| label.bounds.intersects(other.bounds))
            );
        }
        add_all_parts(&mut doc.drawings.sheets[0], &page, 0);
        assert_eq!(doc.drawings, filled);
        let mut current = 0;
        assert!(history.restore(&mut doc.drawings, &mut current, false));
        assert_eq!(doc.drawings, before);
        assert!(history.restore(&mut doc.drawings, &mut current, true));
        assert_eq!(doc.drawings, filled);
    }

    #[test]
    fn drawings_delete_key_removes_selected_annotation_without_removing_view() {
        use crate::test_ui::ContextExt as _;
        use benchup_core::document::{DrawingAnchor, DrawingAnnotation};
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        doc.display.drawing_part_indicators = false;
        let mut front = view(13, 0.02);
        if let DrawingContent::View { orientation, .. } = &mut front.content {
            *orientation = 2;
        }
        doc.drawings.sheets[0].blocks = Some(vec![front, view(14, 0.52)]);
        doc.drawings.sheets[0].annotations.push(DrawingAnnotation {
            tolerance: None,
            kind: DrawingTool::Leader,
            view: 13,
            // A broken leader must remain selectable for reconnect or deletion.
            anchors: vec![DrawingAnchor::Vertex(u64::MAX)],
            label: [0.25, 0.18],
            text: "Test".into(),
            running: false,
        });
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let settings = settings(&doc.drawings.sheets[0], &Preferences::default());
        let mut source = None;
        let units = benchup_core::UnitSettings::default();
        page::Source::update(&mut source, &scene, &doc.drawings, 0, units, 1, false).unwrap();
        let mut build = |set: &DrawingSet| {
            Page::build(source.as_mut().unwrap(), &scene, set, 0, &settings, false)
        };
        let empty = build(&doc.drawings);
        place_birdhouse_labels(&mut doc.drawings.sheets[0], &empty);
        let before = build(&doc.drawings);
        let entries: Vec<_> = before
            .layers
            .iter()
            .flat_map(|l| l.ink.annotations())
            .collect();
        assert!(entries.contains(&(LabelId::Annotation(0), None)));
        assert!(entries.iter().any(|(id, value)| matches!(
            id,
            LabelId::Printed(DrawingTarget::Dimension(_))
        ) && value.is_some()));
        assert!(entries.iter().any(|(id, value)| matches!(
            id,
            LabelId::Printed(DrawingTarget::Part(_))
        ) && value.is_some()));
        let ctx = egui::Context::default();
        let mut canvas = Canvas::default();
        let body = Rect::from_min_size(Pos2::ZERO, before.size);
        let mut sheet = doc.drawings.sheets[0].clone();
        let mut delete_label = |i: usize, id: LabelId| {
            canvas.selected = Some(before.blocks[i].id);
            canvas.selected_label = Some(id);
            for key in [Key::Enter, Key::Delete, Key::Delete] {
                let events = [true, false].map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
                let _ = ctx.run_test_ui(
                    egui::RawInput {
                        screen_rect: Some(body),
                        events: events.into(),
                        ..Default::default()
                    },
                    |ui| {
                        let response = ui.allocate_rect(body, Sense::click_and_drag());
                        canvas.show(
                            ui,
                            &response,
                            true,
                            body,
                            &before,
                            &mut sheet,
                            &mut Preferences::default(),
                            units,
                            &mut layout::Editor::default(),
                        );
                    },
                );
                if key == Key::Enter {
                    assert_eq!(canvas.selected_label, Some(id));
                } else {
                    assert_eq!(canvas.selected_label, None);
                    assert_eq!(canvas.selected, None);
                }
            }
        };
        let dim = before.layers[0].view.as_ref().unwrap().dimensions[0];
        let number = before.layers[1].view.as_ref().unwrap().labels[0].id;
        delete_label(0, LabelId::Annotation(0));
        delete_label(0, LabelId::Printed(DrawingTarget::Dimension(dim)));
        delete_label(1, number);
        assert!(sheet.annotations.is_empty());
        assert!(sheet.hidden_indicators.is_empty());
        assert_eq!(sheet.placements.len(), 4);
        doc.drawings.sheets[0] = sheet;
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let restored = project_files::decode(&bytes).unwrap();
        let after = build(&restored.drawings);
        assert_eq!(after.blocks.len(), 2);
        assert!(
            !after.layers[0]
                .view
                .as_ref()
                .unwrap()
                .dimensions
                .contains(&dim)
        );
        let iso = after.layers[1].view.as_ref().unwrap();
        assert_eq!(iso.labels.len(), 4);
        assert!(iso.labels.iter().all(|l| l.id != number));
    }

    #[test]
    fn drawings_labels_move_independently_and_restore_with_history_and_project() {
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        doc.display.drawing_part_indicators = true;
        let mut front = view(13, 0.02);
        if let DrawingContent::View { orientation, .. } = &mut front.content {
            *orientation = 2;
        }
        doc.drawings.sheets[0].blocks = Some(vec![front, view(14, 0.52)]);
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let settings = settings(&doc.drawings.sheets[0], &Preferences::default());
        let mut source = None;
        let units = benchup_core::UnitSettings::default();
        page::Source::update(&mut source, &scene, &doc.drawings, 0, units, 1, false).unwrap();
        let mut build = |set: &DrawingSet| {
            Page::build(source.as_mut().unwrap(), &scene, set, 0, &settings, false)
        };
        let empty = build(&doc.drawings);
        place_birdhouse_labels(&mut doc.drawings.sheets[0], &empty);
        let original = doc.drawings.clone();
        let before = build(&original);
        let front = before.layers[0].view.as_ref().unwrap();
        let iso = before.layers[1].view.as_ref().unwrap();
        let dim = *front
            .labels
            .iter()
            .find(|l| l.normal().is_some_and(|n| n.x.abs() > 0.99))
            .unwrap();
        let mut commands = String::new();
        before.layers[0].ink.write_pdf(&mut commands, 0., 800., 1.);
        assert!(commands.contains("0.098 0.357 0.784 RG"));
        assert!(commands.contains("0.098 0.357 0.784 rg BT"));
        assert!(!commands.contains("0.827 0.192 0.165"));
        commands.clear();
        before.layers[1].ink.write_pdf(&mut commands, 0., 800., 1.);
        let red = commands
            .split("0.827 0.192 0.165 RG")
            .nth(1)
            .unwrap()
            .split("0.098 0.357 0.784 RG")
            .next()
            .unwrap();
        assert!(red.matches(" l S").count() >= 24);
        assert!(red.contains("0.827 0.192 0.165 rg BT"));
        let targets = &iso.projection.part_anchors;
        assert_eq!(targets.len(), 5);
        let silhouette = Rect::from_center_size(iso.origin, iso.projection.span * iso.factor);
        assert_eq!(iso.labels.len(), 5);
        for label in &iso.labels {
            assert!(!label.bounds.intersects(silhouette));
        }
        // Assembly grouping can change the order of the parts list.
        let anchor = |name: &str| {
            targets
                .iter()
                .flatten()
                .find(|a| doc.model.objects[&a.owner].name == name)
                .unwrap()
        };
        let concealed = [anchor("Back").owner, anchor("Floor").owner];
        for target in targets {
            let target = target.unwrap();
            assert_eq!(target.behind, concealed.contains(&target.owner));
        }
        for owner in &concealed {
            let marked = BTreeSet::from([*owner]);
            assert!(
                iso.projection
                    .strokes(&marked)
                    .flat_map(|p| &p.segments)
                    .any(|s| s[5] < 0.)
            );
        }
        assert!(
            iso.projection
                .strokes(&BTreeSet::new())
                .flat_map(|p| &p.segments)
                .all(|s| s[5] == 0.)
        );
        let mut sheet_pdf = String::new();
        build(&doc.drawings)
            .into_ink()
            .write_pdf(&mut sheet_pdf, 0., 800., 1.);
        assert!(sheet_pdf.contains("q 0.827 0.192 0.165 RG [3 2] 0 d"));
        assert!(!sheet_pdf.contains("q 0.57 0.6 0.58 RG [3 2] 0 d"));
        let roof = anchor("Roof");
        assert!(
            (roof.point.x - 0.08).abs() < 1e-5 && (roof.point.y - 0.075).abs() < 0.01,
            "{targets:?}"
        );
        // Back and floor begin hidden and finish in clear paper. The
        // other three leaders start solid at their visible face centers.
        let leaders = commands
            .split("0.827 0.192 0.165 RG\n")
            .skip(1)
            .collect::<Vec<_>>();
        assert_eq!(leaders.len(), 5);
        for (target, leader) in targets.iter().zip(leaders) {
            let behind = target.unwrap().behind;
            let strokes = leader
                .lines()
                .take_while(|line| line.contains("0.7500 w "))
                .collect::<Vec<_>>();
            assert_eq!(strokes[0].contains("] 0 d "), behind, "{strokes:?}");
            assert!(!strokes.last().unwrap().contains("] 0 d "), "{strokes:?}");
            if behind {
                assert!(strokes.len() >= 2);
            }
        }
        let balloon = iso.labels[0];
        assert!(matches!(
            balloon.id,
            LabelId::Printed(DrawingTarget::Part(_))
        ));
        let [a, b] = dim.line.unwrap();
        assert_eq!(label_at(front, a.lerp(b, 0.5), 1.).unwrap().id, dim.id);
        assert_eq!(label_at(front, dim.bounds.center(), 2.).unwrap().id, dim.id);
        assert_eq!(
            label_at(iso, balloon.bounds.center(), 0.7).unwrap().id,
            balloon.id
        );
        let sheet = &mut doc.drawings.sheets[0];
        let away = dim.position.normalized();
        for d in [4., 12.] {
            move_label(
                sheet,
                &before.blocks[0],
                before.layers[0].rect,
                dim,
                away * d + Vec2::Y * 20.,
            );
        }
        let shift = egui::vec2(12., -9.);
        move_label(
            sheet,
            &before.blocks[1],
            before.layers[1].rect,
            balloon,
            shift,
        );
        assert_eq!(sheet.placements.len(), 6);
        assert_eq!(sheet.blocks, original.sheets[0].blocks);
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let restored = project_files::decode(&bytes).unwrap();
        assert_eq!(restored.drawings, doc.drawings);
        let after = build(&restored.drawings);
        let moved_view = after.layers[0].view.as_ref().unwrap();
        assert!(Arc::ptr_eq(&front.projection, &moved_view.projection));
        let moved = moved_view.labels.iter().find(|l| l.id == dim.id).unwrap();
        assert!((moved.position - dim.position - away * 12.).length() < 0.001);
        let moved_iso = after.layers[1].view.as_ref().unwrap();
        assert!((moved_iso.labels[0].position - balloon.position - shift).length() < 0.001);
        for (a, b) in iso.labels.iter().zip(&moved_iso.labels).skip(1) {
            assert_eq!(a.bounds, b.bounds);
        }
        let mut history = History::default();
        history.record(original.clone(), 0, true, false);
        let mut index = 0;
        assert!(history.restore(&mut doc.drawings, &mut index, false));
        assert_eq!(doc.drawings, original);
        assert!(history.restore(&mut doc.drawings, &mut index, true));
        assert_eq!(doc.drawings, restored.drawings);
        let sheet = &mut doc.drawings.sheets[0];
        move_label(
            sheet,
            &after.blocks[0],
            after.layers[0].rect,
            *moved,
            -away * 16.,
        );
        let closer = build(&doc.drawings);
        let closer = closer.layers[0]
            .view
            .as_ref()
            .unwrap()
            .labels
            .iter()
            .find(|l| l.id == dim.id)
            .unwrap();
        assert!((closer.position - dim.position + away * 4.).length() < 0.001);
        remove(&mut doc.drawings.sheets[0], &after, 14);
        assert_eq!(doc.drawings.sheets[0].placements.len(), 1);
    }

    #[test]
    fn drawings_duplicate_views_keep_independent_back_edges_in_pdf_and_project() {
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        let sheet = &mut doc.drawings.sheets[0];
        sheet.blocks = Some(vec![view(13, 0.02), view(14, 0.52)]);
        sheet.back_edges = true;
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let settings = settings(sheet, &Preferences::default());
        let mut source = None;
        page::Source::update(
            &mut source,
            &scene,
            &doc.drawings,
            0,
            Default::default(),
            1,
            false,
        )
        .unwrap();
        let mut build = |set: &DrawingSet| {
            Page::build(source.as_mut().unwrap(), &scene, set, 0, &settings, false)
        };
        let flags = |page: &Page| {
            page.layers
                .iter()
                .map(|l| {
                    l.view
                        .as_ref()
                        .unwrap()
                        .strokes()
                        .flat_map(|paths| &paths.segments)
                        .any(|s| s[5] > 0.)
                })
                .collect::<Vec<_>>()
        };
        // Old projects have the sheet field but no per-view override.
        let reopen = |doc: &Document| {
            let bytes = project_files::encode(&serde_json::to_string(doc).unwrap()).unwrap();
            project_files::decode(&bytes).unwrap()
        };
        let first = build(&reopen(&doc).drawings);
        assert_eq!(flags(&first), [true, true]);
        let block = block_mut(&mut doc.drawings.sheets[0], &first, 13).unwrap();
        let DrawingContent::View { back_edges, .. } = &mut block.content else {
            unreachable!()
        };
        *back_edges = Some(false);
        let restored = reopen(&doc);
        assert_eq!(restored.drawings, doc.drawings);
        let mixed = build(&restored.drawings);
        assert_eq!(flags(&mixed), [false, true]);
        let mut commands = String::new();
        mixed.into_ink().write_pdf(&mut commands, 0., 800., 1.);
        let dashed: Vec<_> = commands
            .split(" re W n")
            .skip(1)
            .map(|s| s.contains("0.57 0.6 0.58 RG [3 2] 0 d"))
            .collect();
        assert_eq!(dashed, [false, true]);
        orient(&mut doc.drawings.sheets[0], &first, 13, 2);
        assert_eq!(flags(&build(&doc.drawings)), [false, true]);
    }

    #[test]
    fn drawings_duplicate_views_keep_true_edge_lengths_after_resize_and_reopen() {
        let mut doc = Document::default();
        doc.drawings = assembly_set();
        let edge = doc
            .model
            .add_edge(DVec3::ZERO, DVec3::new(0.3, 0.4, 0.))
            .unwrap();
        let id = DrawingEdge::Model(edge);
        let sheet = &mut doc.drawings.sheets[0];
        sheet.blank = true;
        sheet.blocks = Some(vec![
            view(13, 0.02),
            view(14, 0.52),
            DrawingBlock {
                id: 15,
                frame: [0.03, 0.64, 0.45, 0.12],
                content: DrawingContent::Note("Sand edges".into()),
            },
            DrawingBlock {
                id: 16,
                frame: [0.53, 0.64, 0.40, 0.16],
                content: DrawingContent::Table("Part | Qty\nRail | 2".into()),
            },
        ]);
        let scene = Scene::new("Rail".into(), doc.display.clone(), doc.model.clone());
        let settings = settings(sheet, &Preferences::default());
        let mut source = None;
        let units = benchup_core::UnitSettings {
            length: benchup_core::LengthUnit::Millimeters,
            ..Default::default()
        };
        page::Source::update(&mut source, &scene, &doc.drawings, 0, units, 1, false).unwrap();
        let mut build = |set: &DrawingSet| {
            Page::build(source.as_mut().unwrap(), &scene, set, 0, &settings, false)
        };
        let first = build(&doc.drawings);
        let placed = first.layers[0].view.as_ref().unwrap();
        let edge = placed.nearest(placed.origin, 1.).unwrap();
        assert_eq!(edge.id, id);
        assert!((edge.length - 0.5).abs() < 1e-9);
        assert!(
            (placed.ends(edge)[0].distance(placed.ends(edge)[1]) / placed.factor - 0.5).abs()
                > 0.001
        );
        let sheet = &mut doc.drawings.sheets[0];
        toggle(sheet, &first, 0, id);
        sheet
            .edge_tolerances
            .push(benchup_core::document::DrawingEdgeTolerance {
                view: 13,
                orientation: 7,
                edge: id,
                tolerance: benchup_core::document::DrawingTolerance::Symmetric(0.00025),
            });
        block_mut(sheet, &first, 13).unwrap().frame[2] = 0.22;
        orient(sheet, &first, 14, 3);
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        let mut restored = project_files::decode(&bytes).unwrap();
        assert_eq!(restored.drawings, doc.drawings);
        let second = build(&restored.drawings);
        let resized = second.layers[0].view.as_ref().unwrap();
        assert!(Arc::ptr_eq(&placed.projection, &resized.projection));
        assert_eq!(resized.dimensions, [id]);
        assert_ne!(resized.factor, placed.factor);
        assert!(matches!(
            second.blocks[1].content,
            DrawingContent::View { orientation: 3, .. }
        ));
        assert_eq!(
            resized.nearest(resized.origin, 1.).unwrap().length,
            edge.length
        );
        let value = second.layers[0].ink.annotations().next().unwrap().1;
        assert_eq!(value, Some("500.000 ±0.25 mm"));
        orient(&mut restored.drawings.sheets[0], &second, 14, 7);
        let duplicate = build(&restored.drawings);
        toggle(&mut restored.drawings.sheets[0], &duplicate, 1, id);
        let both = build(&restored.drawings);
        assert_eq!(
            both.layers[1].ink.annotations().next().unwrap().1,
            Some(units.format_length(0.5).as_str())
        );
        // Both views share projection and edge ID, only the first has a local override.
        let nominal = units.format_length(0.5);
        let mut values = |set: &DrawingSet| {
            build(set).layers[..2]
                .iter()
                .map(|layer| {
                    layer
                        .ink
                        .annotations()
                        .next()
                        .unwrap()
                        .1
                        .unwrap()
                        .to_owned()
                })
                .collect::<Vec<_>>()
        };
        restored.drawings.tolerances.length = Some(DrawingTolerance::Symmetric(0.0005));
        assert_eq!(
            values(&restored.drawings),
            ["500.000 ±0.25 mm", "500.000 ±0.5 mm"]
        );
        restored.drawings.sheets[0].edge_tolerances[0].tolerance = DrawingTolerance::Off;
        restored.drawings.tolerances.length = Some(DrawingTolerance::Symmetric(0.001));
        assert_eq!(
            values(&restored.drawings),
            [nominal.as_str(), "500.000 ±1 mm"]
        );
        let local = restored.drawings.sheets[0].edge_tolerances.pop().unwrap();
        assert_eq!(values(&restored.drawings), ["500.000 ±1 mm"; 2]);
        restored.drawings.sheets[0].edge_tolerances.push(local);
        toggle(&mut restored.drawings.sheets[0], &second, 0, id);
        assert!(restored.drawings.sheets[0].edge_tolerances.is_empty());
        assert!(
            build(&restored.drawings).layers[0]
                .view
                .as_ref()
                .unwrap()
                .dimensions
                .is_empty()
        );
        let pdf = screenshots::pdf_book(
            settings.paper_mm(),
            second.into_pdf_pages(settings.paper_mm(), "Rail").collect(),
            "Rail",
            "Drawings",
            &[],
        );
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("Sand edges") && text.contains("Qty"));
        assert!(
            text.lines()
                .any(|line| line.starts_with("0.098 0.357 0.784 rg BT")
                    && line.contains("Sand edges"))
        );
        assert!(text.contains(r"500.000 \2610.25 mm"));
        assert_eq!(text.matches("/Subtype /Image").count(), 1);
        assert!(!text.contains("/View Do"));
        assert!(text.contains("/Logo Do") && text.contains(" l S"));
    }

    #[test]
    fn drawings_birdhouse_roof_picks_and_dimensions_the_full_board() {
        let doc =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        let scene = Scene::new(doc.name, doc.display, doc.model);
        let mut set = assembly_set();
        let mut front = view(13, 0.02);
        front.content = DrawingContent::View {
            orientation: 2,
            scale: None,
            back_edges: None,
            dimensions: Default::default(),
        };
        set.sheets[0].blocks = Some(vec![front]);
        let (model, _) = scene.geometry.model_for(&set.sheets[0]);
        let segments: Vec<_> = model
            .edges
            .values()
            .filter_map(|edge| {
                let (a, b) = model.points(edge);
                (a.z.min(b.z) > 0.2626).then_some(DrawingEdge::Model(edge.id))
            })
            .collect();
        assert!(segments.len() >= 2);
        let units = benchup_core::UnitSettings {
            length: benchup_core::LengthUnit::Millimeters,
            ..Default::default()
        };
        let mut source = None;
        page::Source::update(&mut source, &scene, &set, 0, units, 1, false).unwrap();
        let settings = settings(&set.sheets[0], &Preferences::default());
        let mut build = |set: &DrawingSet| {
            Page::build(source.as_mut().unwrap(), &scene, set, 0, &settings, false)
        };
        let first = build(&set);
        let view = first.layers[0].view.as_ref().unwrap();
        let top = view.origin - Vec2::Y * (view.projection.span.y * view.factor * 0.5);
        let mut picked = None;
        for x in [-0.101, -0.090, -0.080, 0., 0.101] {
            let edge = view
                .nearest(top + Vec2::X * (x * view.factor), 0.1)
                .unwrap();
            assert_eq!(edge.id, segments[0]);
            assert!((edge.length - 0.204).abs() < 1e-8);
            assert!(((edge.ends[0] - edge.ends[1]).length() - 0.204).abs() < 1e-6);
            picked = Some(edge.id);
        }
        assert!(view.dimensions.is_empty());
        assert!(
            view.projection
                .automatic
                .iter()
                .any(|id| (view.projection.edges[id].length - 0.204).abs() < 1e-8)
        );
        // Previously saved selections of the 22 and 182 mm fragments become one dimension.
        let block = &mut set.sheets[0].blocks.as_mut().unwrap()[0];
        let DrawingContent::View { dimensions, .. } = &mut block.content else {
            unreachable!()
        };
        dimensions.insert(2, segments.clone());
        let restored = build(&set);
        assert_eq!(
            restored.layers[0].view.as_ref().unwrap().dimensions,
            [segments[0]]
        );
        toggle(&mut set.sheets[0], &restored, 0, picked.unwrap());
        assert!(
            build(&set).layers[0]
                .view
                .as_ref()
                .unwrap()
                .dimensions
                .is_empty()
        );
        let pdf = screenshots::pdf_book(
            settings.paper_mm(),
            restored
                .into_pdf_pages(settings.paper_mm(), "Birdhouse")
                .collect(),
            "Birdhouse",
            "Drawings",
            &[],
        );
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches(&units.format_length(0.204)).count(), 1);
        assert!(!text.contains(&units.format_length(0.182)));
    }

    #[test]
    fn drawings_occlusion_splits_edge_and_preserves_length() {
        let mut model = Model::default();
        let edge = model.add_edge(-DVec3::X, DVec3::X).unwrap();
        let z = DVec3::Z * 0.1;
        model
            .draw_polyline(
                &[
                    z + DVec3::new(-0.5, -0.5, 0.),
                    z + DVec3::new(0.5, -0.5, 0.),
                    z + DVec3::new(0.5, 0.5, 0.),
                    z + DVec3::new(-0.5, 0.5, 0.),
                    z + DVec3::new(-0.5, -0.5, 0.),
                ],
                false,
            )
            .unwrap();
        let mut entities = renderer::EntityCache::default();
        entities.update(&model);
        let points = screenshots::visible_points_with_entities(&model, &entities);
        let runs = projection::EdgeRuns::new(&model, &entities, true);
        let view =
            projection::Projection::new(&model, &entities, &runs, &points, 1, None, false, &[]);
        assert!(view.nearest(Vec2::ZERO, 0.01).is_none());
        for side in [-0.8, 0.8] {
            let hit = view.nearest(egui::vec2(side, 0.), 0.01).unwrap();
            assert_eq!(hit.id, DrawingEdge::Model(edge));
            assert_eq!(hit.length, 2.);
        }
        let back =
            projection::Projection::new(&model, &entities, &runs, &points, 1, None, true, &[]);
        assert_eq!(
            back.nearest(Vec2::ZERO, 0.01).unwrap().id,
            DrawingEdge::Model(edge)
        );
        for projection in [&view, &back] {
            let hit = projection.nearest(egui::vec2(0.8, 0.), 0.01).unwrap();
            let [start, end] = hit.highlight;
            let spans = &projection.highlights.segments[start as usize..end as usize];
            assert_eq!(spans.len(), 3);
            for (segment, (lo, hi, style)) in
                spans
                    .iter()
                    .zip([(-1., -0.5, 0.), (-0.5, 0.5, 1.), (0.5, 1., 0.)])
            {
                assert_eq!((segment[0], segment[2], segment[5]), (lo, hi, style));
            }
        }
    }
}
