//! Sheet-space coordinates are always in mm, with +Y up. Drawing and dragging
//! share a single scale across all sheets, including mixed formats.
use super::controls::sheet_label;
use super::*;
use egui::{StrokeKind, pos2, vec2};

// Two small repeating textures keep the grid and wood grain independent
// of viewport area and zoom, including on the browser backend.
pub(super) struct Textures {
    dots: egui::TextureHandle,
    grain: egui::TextureHandle,
}
impl Textures {
    fn new(ctx: &egui::Context) -> Self {
        let options = egui::TextureOptions::LINEAR_REPEAT;
        let mut dots = egui::ColorImage::filled([16, 16], Color32::TRANSPARENT);
        for x in 7..9 {
            for y in 7..9 {
                dots[(x, y)] = Color32::from_white_alpha(49);
            }
        }
        let mut grain = egui::ColorImage::filled([128, 128], Color32::WHITE);
        for x in 0..128 {
            for y in 0..128 {
                let phase = y as f32 * std::f32::consts::TAU / 128.;
                let t = x as f32 + 0.46 * phase.sin();
                let shade = (t * 1.816).sin() * 2.
                    + (t * 0.736 + phase).cos() * 2.
                    + (t * 3.93 - phase).sin() * 1.5;
                grain[(x, y)] = Color32::from_gray((249. + shade) as u8);
            }
        }
        Self {
            dots: ctx.load_texture("cnc_grid", dots, options),
            grain: ctx.load_texture("cnc_veneer", grain, options),
        }
    }
}

pub(super) struct Drag {
    origin: Pos2,
    sheet: usize,
    parts: Vec<(usize, Placement)>,
}

pub(super) fn usage(job: &Job, plan: &Plan, i: usize) -> (usize, f64) {
    layout::included(job, plan)
        .filter(|p| plan.placements[&p.id].sheet == Some(i))
        .fold((0, 0.), |(n, area), p| (n + 1, area + p.size.x * p.size.y))
}
fn board_rect(r: Rect, a: Placement, size: DVec2, k: f32) -> Rect {
    let min = r.left_bottom() + vec2(a.x as f32, -a.y as f32) * k;
    let s = a.size(size).as_vec2() * k;
    Rect::from_min_size(min - vec2(0., s.y), vec2(s.x, s.y))
}
fn icon(ui: &mut egui::Ui, id: &str, label: &str, on: bool) -> bool {
    let pal = Palette::for_ui(ui);
    let (r, res) = ui.allocate_exact_size(Vec2::splat(29.), Sense::click());
    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if on || res.hovered() {
        ui.painter().rect_filled(
            r,
            5,
            if on {
                pal.accent.gamma_multiply(0.13)
            } else {
                pal.hovered
            },
        );
    }
    icons::sized_line_icon(
        ui.painter(),
        r.center(),
        id,
        if on { pal.accent } else { pal.ink },
        26.,
    );
    res.on_hover_text(label).clicked()
}
fn minimum_header_width(area: Rect) -> f32 {
    if area.width() < 570. { 131. } else { 175. }
}
fn sheet_header(sheet: Rect, area: Rect, zoom: f32) -> Rect {
    let width = sheet.width().max(minimum_header_width(area) * zoom.min(1.));
    Rect::from_center_size(sheet.center_top() - vec2(0., 32.), vec2(width, 56.))
}

// At 100% every sheet shares the same physical scale. Reserve room for
// material labels even for narrow boards and nest mixed widths side by side.
fn sheets(plan: &Plan, show: Option<usize>, area: Rect) -> (Vec<(usize, Rect)>, f32, Vec2) {
    let list: Vec<_> = plan
        .sheets
        .iter()
        .enumerate()
        .filter(|(i, _)| show.is_none_or(|j| j == *i))
        .map(|(i, f)| (i, vec2(f.width as f32, f.height as f32)))
        .collect();
    if list.is_empty() {
        return (Vec::new(), 1., area.size());
    }
    let h = list.iter().map(|(_, size)| size.y).fold(1., f32::max);
    let min_width = minimum_header_width(area);
    // Leave breathing room above the first row, without multiplying it
    // by the number of rows or moving the zoom anchor.
    let inset = 20_f32.min(area.height() * 0.08);
    let gap = 24.;
    let row_width = |row: &[(usize, Vec2)], k: f32| {
        row.iter()
            .map(|(_, s)| (s.x * k).max(min_width) + gap)
            .sum::<f32>()
    };
    let mut best = (0., 1);
    for cols in 1..=list
        .len()
        .min((area.width() / (gap + min_width)).floor().max(1.) as usize)
    {
        let rows = list.len().div_ceil(cols) as f32;
        let max = ((area.height() - inset) / rows - 122.) / h;
        if max <= best.0 {
            continue;
        }
        let mut hi = max;
        let mut lo = 0.;
        for _ in 0..15 {
            let k = (lo + hi) * 0.5;
            if list
                .chunks(cols)
                .all(|row| row_width(row, k) <= area.width())
            {
                lo = k;
            } else {
                hi = k;
            }
        }
        if lo > best.0 {
            best = (lo, cols);
        }
    }
    let (scale, cols) = best;
    let k = if scale > 0. { scale } else { 0.02 };
    let pitch = h * k + 122.;
    let height = list.len().div_ceil(cols) as f32 * pitch;
    let mut width = 0_f32;
    let mut panels = Vec::with_capacity(list.len());
    for (row_index, row) in list.chunks(cols).enumerate() {
        let span = row_width(row, k);
        width = width.max(span);
        let mut x = -span / 2.;
        for &(i, size) in row {
            let w = (size.x * k).max(min_width) + gap;
            let center = pos2(
                x + w / 2.,
                (row_index as f32 + 0.5) * pitch - height / 2. + inset / 2.,
            );
            panels.push((i, Rect::from_center_size(center, size * k)));
            x += w;
        }
    }
    (panels, k, vec2(width, height + inset))
}

impl Sections<'_> {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        if self.job.parts.is_empty() && self.ws.plan.sheets.is_empty() {
            return;
        }
        let units = self.app.doc.display.units;
        let prefs = &mut self.app.cnc_options;
        let w = &mut self.ws;
        let mut view = drawings::PaperView {
            zoom: (prefs.zoom * 100.).clamp(50., 1200.),
            pan: w.pan,
        };
        let old = if w.single { w.sheet + 1 } else { 0 };
        let mut current = old;
        let item = |i: usize| {
            if i == 0 {
                return tr!("cnc.all").to_owned();
            }
            let f = &w.plan.sheets[i - 1];
            format!(
                "{} · {} · {}",
                sheet_label(i - 1),
                f.material.as_deref().unwrap_or(tr!("app.unassigned")),
                units.format_workshop_length(f.thickness / 1000.)
            )
        };
        drawings::sheet_controls(ui, "cnc_preview_controls", &mut view, 38., |ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let width = (ui.available_width() - 36.).max(115.);
            ui.allocate_ui_with_layout(
                vec2(width, 32.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let label = if old == 0 {
                        tr!("cnc.all").to_owned()
                    } else {
                        sheet_label(old - 1)
                    };
                    drawings::sheet_navigation(
                        ui,
                        &mut current,
                        w.plan.sheets.len() + 1,
                        label,
                        item(old),
                        item,
                    );
                },
            );
            if icon(ui, "cnc_plus", tr!("cnc.add"), false)
                && let Some(f) = w
                    .plan
                    .sheets
                    .get(w.sheet)
                    .cloned()
                    .or_else(|| self.job.parts.get(self.active).map(Part::blank))
            {
                w.dialog = Some(Dialog::Add(f));
            }
        });
        prefs.zoom = view.zoom / 100.;
        w.pan = view.pan;
        if current != old {
            if current > 0 {
                w.show(current - 1);
                prefs.tab = Tab::Sheet;
            }
            w.single(current != 0);
            prefs.zoom = 1.;
        }
    }

    fn toggle_lock(&mut self) {
        let ws = &mut self.ws;
        let lock = !ws.selected.iter().all(|id| ws.plan.placements[id].locked);
        for id in &ws.selected {
            let a = ws.plan.placements.get_mut(id).unwrap();
            if a.sheet.is_some() {
                a.locked = lock;
            }
        }
    }
    fn rotate(&mut self) {
        if self
            .ws
            .selected
            .iter()
            .any(|id| self.ws.plan.placements[id].locked)
        {
            return;
        }
        for p in &self.job.parts {
            if self.ws.selected.contains(&p.id) {
                let a = self.ws.plan.placements.get_mut(&p.id).unwrap();
                for delta in 1..=4 {
                    let t = (a.turns + delta) % 4;
                    if !a.grain || p.fits_grain(t) {
                        a.turns = t;
                        break;
                    }
                }
            }
        }
    }
    fn tools(&mut self, ui: &egui::Ui, viewport: Rect, compact: bool) {
        let colors = ControlPalette::for_ui(ui);
        let size = if compact {
            Vec2::splat(36.)
        } else {
            vec2(64., 54.)
        };
        let enabled = ui.is_enabled();
        let hand = self.app.cnc_options.hand;
        let locked = self
            .ws
            .selected
            .iter()
            .any(|id| self.ws.plan.placements[id].locked);
        let has = !self.ws.selected.is_empty();
        let tools = [
            ("cnc_select", tr!("tools.select"), !hand, true),
            ("cnc_hand", tr!("drawings.pan"), hand, true),
            ("cnc_rotate", tr!("tools.rotate"), false, has && !locked),
            (
                if locked { "lock" } else { "unlock" },
                if locked {
                    tr!("context_menu.unlock")
                } else {
                    tr!("context_menu.lock")
                },
                locked,
                has,
            ),
            ("settings", tr!("cnc.options"), false, true),
        ];
        egui::Area::new(egui::Id::unique("cnc/tool_rail"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(viewport.center_bottom() - Vec2::Y * 16.)
            .constrain_to(viewport)
            .movable(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                if !enabled {
                    ui.disable();
                }
                tool_rail::rail_frame(ui, &colors).show(ui, |ui| {
                    workshop_controls::controls(ui);
                    ui.spacing_mut().item_spacing = vec2(2., 0.);
                    ui.horizontal(|ui| {
                        for (i, (symbol, label, active, available)) in tools.into_iter().enumerate()
                        {
                            if i == 2 || i == 4 {
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(7., size.y), Sense::hover());
                                ui.painter().vline(
                                    r.center().x,
                                    r.top() + 6. ..=r.bottom() - 6.,
                                    Stroke::new(1., colors.border),
                                );
                            }
                            let response = ui.add_enabled(available, |ui: &mut egui::Ui| {
                                ui.allocate_exact_size(size, Sense::click()).1
                            });
                            let r = response.rect;
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::Button,
                                    response.enabled(),
                                    label,
                                )
                            });
                            let hover = response.hovered() || response.has_focus();
                            if active || hover {
                                ui.painter().rect_filled(
                                    r,
                                    9,
                                    if active {
                                        colors.selected
                                    } else {
                                        colors.hover
                                    },
                                );
                            }
                            if response.has_focus() {
                                colors.paint_focus_at(ui.painter(), r, 9);
                            }
                            let ink = if !available {
                                colors.muted.gamma_multiply(0.35)
                            } else if active {
                                colors.focus
                            } else if hover {
                                colors.ink
                            } else {
                                colors.muted
                            };
                            let draw = |p: &egui::Painter, rect: Rect| {
                                if i == 0 {
                                    icons::rail_tool(
                                        p,
                                        Rect::from_center_size(rect.center(), Vec2::splat(30.)),
                                        Tool::Select,
                                        ink,
                                    );
                                } else {
                                    icons::sized_line_icon(p, rect.center(), symbol, ink, 29.);
                                }
                            };
                            if compact {
                                draw(ui.painter(), r);
                            } else {
                                tool_rail::paint_rail_button(ui, r, label, ink, draw);
                            }
                            if response
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(label)
                                .clicked()
                            {
                                match i {
                                    0 | 1 => self.app.cnc_options.hand = i == 1,
                                    2 => self.rotate(),
                                    3 => self.toggle_lock(),
                                    _ => self.ws.dialog = Some(Dialog::Options),
                                }
                            }
                        }
                    });
                });
            });
    }

    fn keys(&mut self, ui: &egui::Ui) {
        if self.ws.dialog.is_some()
            || egui::Popup::is_any_open(ui.ctx())
            || ui.ctx().egui_wants_keyboard_input()
        {
            return;
        }
        let (mods, key) = ui.input(|i| {
            (
                i.modifiers,
                i.keys_down.iter().find(|k| i.key_pressed(**k)).copied(),
            )
        });
        let Some(key) = key else { return };
        match key {
            Key::A if mods.command => {
                self.ws.selected = layout::included(self.job, &self.ws.plan)
                    .map(|p| p.id.clone())
                    .collect();
                if let Some(index) = self
                    .job
                    .parts
                    .iter()
                    .position(|p| self.ws.selected.contains(&p.id))
                {
                    self.active = index;
                }
                self.app.cnc_options.tab = Tab::Part;
            }
            Key::R if !mods.command => self.rotate(),
            Key::V if !mods.command => self.toggle_lock(),
            Key::Escape => {
                self.ws.single(false);
                self.app.cnc_options.zoom = 1.;
                self.app.cnc_options.tab = Tab::Batch;
            }
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => {
                let d = if mods.shift { 10. } else { 1. };
                if self
                    .ws
                    .selected
                    .iter()
                    .any(|id| self.ws.plan.placements[id].locked)
                {
                    return;
                }
                for id in &self.ws.selected {
                    let a = self.ws.plan.placements.get_mut(id).unwrap();
                    match key {
                        Key::ArrowUp => a.y += d,
                        Key::ArrowDown => a.y -= d,
                        Key::ArrowLeft => a.x -= d,
                        _ => a.x += d,
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn canvas(&mut self, ui: &mut egui::Ui) {
        let units = self.app.doc.display.units;
        let bg = Palette::sidebar_fill(ui);
        let pal = Palette::for_ui(ui);
        let outer = ui.available_rect_before_wrap();
        let foot = Rect::from_min_size(
            outer.left_bottom() - vec2(0., 34.),
            vec2(outer.width(), 34.),
        );
        ui.painter()
            .rect(foot, 0, bg, Stroke::new(1., pal.border), StrokeKind::Inside);
        let viewport = Rect::from_min_max(outer.min, foot.right_top());
        let compact = viewport.width() < 446. || viewport.height() < 275.;
        let area = Rect::from_min_max(
            viewport.min,
            viewport.max - vec2(0., if compact { 68. } else { 86. }),
        );
        if !area.is_positive() {
            return;
        }
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        if self.job.parts.is_empty() {
            use crate::empty_state::{EmptyState, Illustration};
            let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
            if self.selection && !self.app.doc.model.objects.is_empty() {
                if EmptyState::new(tr!("empty.cnc_selection"), tr!("cutting_view.selection_hint"))
                    .illustrated(Illustration::Cnc)
                    .show_action(&mut panel, tr!("cutting_view.show_project"))
                {
                    self.selection = false;
                }
            } else if EmptyState::new(tr!("cnc.empty"), tr!("empty.cnc_hint"))
                .illustrated(Illustration::Cnc)
                .show_action(&mut panel, tr!("empty.design_action"))
            {
                self.app.start_in_parts(ui.ctx());
            }
            return;
        }
        let textures = self
            .ws
            .textures
            .get_or_insert_with(|| Textures::new(ui.ctx()));
        painter.image(
            textures.dots.id(),
            area,
            Rect::from_min_size(Pos2::ZERO, area.size() / 16.),
            pal.muted,
        );
        self.keys(ui);
        let (mut boxes, scale, fit) =
            sheets(&self.ws.plan, self.ws.single.then_some(self.ws.sheet), area);
        if boxes.is_empty() {
            use crate::empty_state::{EmptyState, Illustration};
            let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(area));
            if EmptyState::new(tr!("empty.cnc_sheet"), tr!("empty.cnc_sheet_hint"))
                .illustrated(Illustration::Cnc)
                .show_action(&mut panel, tr!("cnc.add"))
                && let Some(part) = self.job.parts.get(self.active)
            {
                self.ws.dialog = Some(Dialog::Add(part.blank()));
            }
            self.tools(ui, viewport, compact);
            return;
        }
        let response = ui.interact(
            area,
            ui.scope_id().with("cnc_canvas"),
            Sense::click_and_drag(),
        );
        let mut view = drawings::PaperView {
            zoom: self.app.cnc_options.zoom * 100.,
            pan: self.ws.pan,
        };
        if let Some(cursor) = response.hover_pos() {
            view.scroll_paper(
                ui,
                area,
                fit,
                cursor,
                self.app.general_settings.mouse_zoom_speed() as f32,
            );
        }
        let paper = view.paper_rect(area, fit, Vec2::ZERO);
        let zoom = view.zoom / 100.;
        self.app.cnc_options.zoom = zoom;
        self.ws.pan = view.pan;
        for (_, r) in &mut boxes {
            *r = Rect::from_center_size(
                paper.center() + r.center().to_vec2() * zoom,
                r.size() * zoom,
            );
        }
        let k = scale * zoom;
        self.interact(ui, response, &boxes, k, paper.size());
        let mut left = foot.left_center() + vec2(12., 0.);
        for role in [Role::Outer, Role::Groove, Role::DrillBlind, Role::Inner] {
            let label = role.label();
            let galley = painter.layout_no_wrap(label.to_string(), medium(11.), pal.muted);
            if left.x + galley.size().x > foot.right() - 155. {
                break;
            }
            ui.painter()
                .rect_filled(Rect::from_center_size(left, Vec2::splat(8.)), 2, ink(role));
            left.x += 10.;
            let size = galley.size();
            ui.painter()
                .galley(left - vec2(0., size.y / 2.), galley, pal.muted);
            left.x += size.x + 15.;
        }
        ui.painter().text(
            foot.right_center() - vec2(12., 0.),
            Align2::RIGHT_CENTER,
            tr!("cnc.top"),
            medium(11.),
            pal.muted,
        );
        for (i, r) in boxes {
            if !r.expand(82.).intersects(area) || i >= self.ws.plan.sheets.len() {
                continue;
            }
            let header = sheet_header(r, area, zoom);
            self.paint_sheet(&painter, r, i, k, pal, header);
            let f = &self.ws.plan.sheets[i];
            let label = header.intersect(area);
            if label.is_positive() {
                ui.interact(
                    label,
                    ui.scope_id().with(("sheet_material", i)),
                    Sense::hover(),
                )
                .on_hover_text(format!(
                    "{} · {}",
                    f.material.as_deref().unwrap_or(tr!("app.unassigned")),
                    units.format_workshop_length(f.thickness / 1000.)
                ));
            }
            let rect = Rect::from_min_size(header.right_top() - vec2(26., 0.), vec2(26., 22.))
                .intersect(area);
            if rect.is_positive() {
                let more = ui.interact(
                    rect,
                    ui.scope_id().with(("sheet_actions", i)),
                    Sense::click(),
                );
                if more.hovered() {
                    painter.rect_filled(rect, 5, pal.hovered);
                }
                for x in [-5., 0., 5.] {
                    painter.circle_filled(rect.center() + vec2(x, 0.), 1.5, pal.ink);
                }
                more.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        format!("{} · {}", tr!("cnc.sheet_menu"), sheet_label(i)),
                    )
                });
                // One popup owns both mouse buttons. A separate context menu
                // would close the primary-click popup with the same widget ID.
                let popup = crate::menu::popup(&more);
                let popup = if more.secondary_clicked() {
                    popup.open_memory(Some(true.into()))
                } else {
                    popup
                };
                popup.show(|ui| self.sheet_menu(ui, i));
                more.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr!("cnc.sheet_menu"));
            }
        }
        self.tools(ui, viewport, compact);
    }
    fn interact(
        &mut self,
        ui: &mut egui::Ui,
        response: egui::Response,
        boxes: &[(usize, Rect)],
        k: f32,
        paper_size: Vec2,
    ) {
        let pos = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());
        let origin = ui.input(|i| i.pointer.press_origin()).or(pos);
        let hit = |q: Pos2| -> Option<(usize, Rect, Option<usize>)> {
            let &(i, r) = boxes.iter().find(|(_, r)| {
                r.contains(q)
                    || sheet_header(*r, response.rect, self.app.cnc_options.zoom).contains(q)
            })?;
            let part = self
                .job
                .parts
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, p)| {
                    let a = self.ws.plan.placements[&p.id];
                    (a.sheet == Some(i)
                        && !self.ws.plan.excluded.contains(&p.id)
                        && board_rect(r, a, p.size.truncate(), k).contains(q))
                    .then_some(index)
                });
            Some((i, r, part))
        };
        let under = origin.and_then(hit);
        if response.secondary_clicked() {
            self.ws.context_sheet = under.map(|(i, _, _)| i);
        }
        if let Some(i) = self.ws.context_sheet {
            crate::menu::context(&response, |ui| self.sheet_menu(ui, i));
        }
        if response.hovered() {
            if let Some((_, _, Some(index))) = under {
                self.pointer_part = Some(index);
                let p = &self.job.parts[index];
                response.clone().on_hover_text(format!(
                    "{} · {}\n{}",
                    p.id,
                    p.name,
                    dimensions(p.size, self.app.doc.display.units)
                ));
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        if response.double_clicked()
            && let Some((i, _, _)) = under
        {
            self.ws.show(i);
            self.ws.single(!self.ws.single);
            self.app.cnc_options.zoom = 1.;
        } else if response.clicked() {
            match under {
                Some((_, _, Some(index))) => self.select(ui, index),
                Some((i, _, None)) => {
                    self.ws.sheet = i;
                    self.app.cnc_options.tab = Tab::Sheet;
                }
                None => self.app.cnc_options.tab = Tab::Batch,
            }
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && let (Some(origin), Some((sheet, _, Some(index)))) = (origin, under)
            && !self.app.cnc_options.hand
        {
            if !self.ws.selected.contains(&self.job.parts[index].id) {
                self.select(ui, index);
            }
            let parts = self
                .job
                .parts
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    let a = self.ws.plan.placements[&p.id];
                    (self.ws.selected.contains(&p.id) && a.sheet == Some(sheet)).then_some((i, a))
                })
                .collect();
            self.ws.drag = Some(Drag {
                origin,
                sheet,
                parts,
            });
        }
        if response.dragged() || response.drag_stopped() {
            if let Some(drag) = &self.ws.drag {
                if let Some(pos) = pos
                    && let Some((_, from)) = boxes.iter().find(|(i, _)| *i == drag.sheet)
                    && let Some(&(dest, to)) = boxes.iter().find(|(_, r)| r.contains(pos))
                    && drag.parts.iter().all(|(_, a)| !a.locked)
                {
                    let d = ((pos - to.left_bottom()) - (drag.origin - from.left_bottom())) / k;
                    let mut delta = DVec2::new(d.x as f64, -d.y as f64);
                    let f = &self.ws.plan.sheets[dest];
                    if !ui.input(|i| i.modifiers.alt) {
                        if self.app.cnc_options.grid_snap {
                            let step = self.app.cnc_options.grid_mm.clamp(1., 50.) as f64;
                            let origin = DVec2::new(drag.parts[0].1.x, drag.parts[0].1.y);
                            delta = ((origin + delta) / step).round() * step - origin;
                        }
                        let margin = self.ws.plan.margin;
                        let mut nearest = DVec2::splat(6. / k as f64);
                        let mut correction = DVec2::ZERO;
                        for &(index, a) in &drag.parts {
                            let b = layout::Bounds::of(&self.job.parts[index], a);
                            let mut snap = |offset: DVec2| {
                                for j in 0..2 {
                                    if offset[j].abs() < nearest[j] {
                                        correction[j] = offset[j];
                                        nearest[j] = offset[j].abs();
                                    }
                                }
                            };
                            snap(DVec2::splat(margin) - b.min - delta);
                            snap(
                                DVec2::new(f.width, f.height)
                                    - DVec2::splat(margin)
                                    - b.max
                                    - delta,
                            );
                            for p in layout::included(self.job, &self.ws.plan) {
                                let at = self.ws.plan.placements[&p.id];
                                if at.sheet != Some(dest) || self.ws.selected.contains(&p.id) {
                                    continue;
                                }
                                let q = layout::Bounds::of(p, at);
                                let gap = DVec2::splat(self.ws.plan.gap);
                                snap(q.max + gap - b.min - delta);
                                snap(q.min - gap - b.max - delta);
                            }
                        }
                        delta += correction;
                    }
                    for &(i, a) in &drag.parts {
                        let id = &self.job.parts[i].id;
                        self.ws.plan.placements.insert(
                            id.clone(),
                            Placement {
                                sheet: Some(dest),
                                x: a.x + delta.x,
                                y: a.y + delta.y,
                                ..a
                            },
                        );
                    }
                    self.ws.sheet = dest;
                }
            } else if response.dragged_by(egui::PointerButton::Middle)
                || response.dragged_by(egui::PointerButton::Primary)
            {
                self.ws.pan += response.drag_delta() / paper_size;
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.ws.drag = None;
        }
    }
    fn paint_sheet(
        &mut self,
        painter: &egui::Painter,
        r: Rect,
        i: usize,
        k: f32,
        pal: Palette,
        header: Rect,
    ) {
        let units = self.app.doc.display.units;
        let f = &self.ws.plan.sheets[i];
        let (count, area) = usage(self.job, &self.ws.plan, i);
        let swatch = stock_color(&self.app.general_settings.stock, f);
        let wood = swatch.lerp_to_gamma(Color32::WHITE, 0.24);
        let edge = swatch.lerp_to_gamma(Color32::BLACK, 0.36);
        let bounds = painter.with_clip_rect(header.intersect(painter.clip_rect()));
        let material = f.material.as_deref().unwrap_or(tr!("app.unassigned"));
        let active = self.app.cnc_options.tab == Tab::Sheet && self.ws.sheet == i;
        let name = if header.width() < 135. {
            format!("{:02}", i + 1)
        } else {
            sheet_label(i)
        };
        let title = if active {
            // Keep the outline outside the stock and its machining marks.
            painter.rect_stroke(
                r.expand(3.),
                3,
                Stroke::new(2.5, pal.ink),
                StrokeKind::Outside,
            );
            let label = bounds.layout_no_wrap(name, semibold(12.), pal.surface);
            let pad = if label.size().x + 56. <= header.width() {
                22.
            } else {
                5.
            };
            let badge = Rect::from_min_size(header.min, vec2(label.size().x + pad + 7., 22.));
            bounds.rect_filled(badge, 6, pal.ink);
            if pad > 5. {
                let center = badge.left_center() + vec2(12., 0.);
                bounds.add(egui::Shape::line(
                    vec![
                        center + vec2(-5., 0.),
                        center + vec2(-1., 3.5),
                        center + vec2(5., -3.5),
                    ],
                    Stroke::new(1.8, pal.surface),
                ));
            }
            bounds.galley(
                badge.left_center() + vec2(pad, -label.size().y / 2.),
                label,
                pal.surface,
            );
            badge
        } else {
            bounds.text(
                header.left_top() + vec2(0., 11.),
                Align2::LEFT_CENTER,
                name,
                medium(12.),
                pal.muted,
            )
        };
        let thickness = units.format_workshop_length(f.thickness / 1000.);
        let size = bounds.layout_no_wrap(thickness, semibold(12.), pal.ink);
        if title.right() + size.size().x + 36. < header.right() {
            bounds.galley(
                pos2(title.right() + 9., title.center().y - size.size().y / 2.),
                size,
                pal.ink,
            );
        }
        let mark = Rect::from_min_size(header.min + vec2(0., 28.), vec2(19., 19.));
        bounds.rect(
            mark,
            5,
            swatch,
            Stroke::new(1., Color32::from_black_alpha(50)),
            StrokeKind::Inside,
        );
        let mut job =
            egui::text::LayoutJob::simple_singleline(material.to_owned(), semibold(15.), pal.ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width((header.width() - 26.).max(1.));
        let label = bounds.layout_job(job);
        bounds.galley(
            mark.right_center() + vec2(7., -label.size().y / 2.),
            label,
            pal.ink,
        );
        let rate = area / (f.width * f.height) * 100.;
        let ok = layout::fits_machine(f, self.app.cnc_options.machine);
        painter.rect_filled(r.translate(vec2(1., 3.)), 1, Color32::from_black_alpha(18));
        painter.rect(r, 0, wood, Stroke::new(1., edge), StrokeKind::Outside);
        hatch(painter, r, Color32::from_black_alpha(24));
        if !ok {
            painter.rect_filled(
                Rect::from_min_size(r.min, vec2(r.width(), 4.)),
                0,
                Color32::from_rgb(200, 105, 28),
            );
        }
        let margin = r.shrink(self.ws.plan.margin as f32 * k);
        if margin.is_positive() {
            painter.add(egui::Shape::dashed_line(
                &[
                    margin.left_top(),
                    margin.right_top(),
                    margin.right_bottom(),
                    margin.left_bottom(),
                    margin.left_top(),
                ],
                Stroke::new(0.8, edge),
                4.,
                3.,
            ));
        }
        let caption =
            Rect::from_center_size(r.center_bottom() + vec2(0., 18.), vec2(header.width(), 25.));
        let text = painter.with_clip_rect(caption.intersect(painter.clip_rect()));
        if !ok {
            text.rect_filled(caption, 2, pal.hovered);
            text.text(
                caption.left_center(),
                Align2::LEFT_CENTER,
                tr!("cnc.capacity"),
                semibold(11.),
                Color32::from_rgb(200, 105, 28),
            );
        } else {
            let info = text.text(
                caption.left_center(),
                Align2::LEFT_CENTER,
                format!(
                    "{} × {}",
                    units.format_workshop_length(f.width / 1000.),
                    units.format_workshop_length(f.height / 1000.)
                ),
                medium(11.),
                pal.muted,
            );
            let stats = if header.width() > 210. {
                format!("{count}  ·  {rate:.0} %")
            } else {
                format!("{rate:.0} %")
            };
            let stat = text.layout_no_wrap(stats, medium(11.), pal.muted);
            if info.right() + stat.size().x + 5. < caption.right() {
                text.galley(
                    caption.right_center() - vec2(stat.size().x, stat.size().y / 2.),
                    stat,
                    pal.muted,
                );
            }
            if info.right() + 160. < caption.right() {
                text.text(
                    caption.right_center() - vec2(78., 0.),
                    Align2::RIGHT_CENTER,
                    format!("↕ {}", tr!("cnc.grain")),
                    medium(11.),
                    pal.muted,
                );
            }
        }
        let display = &self.app.doc.display;
        let plan = &self.ws.plan;
        for (index, p) in self.job.parts.iter().enumerate() {
            let a = plan.placements[&p.id];
            if a.sheet != Some(i) || plan.excluded.contains(&p.id) {
                continue;
            }
            let part = board_rect(r, a, p.size.truncate(), k);
            if !part.intersects(painter.clip_rect()) || !part.is_positive() {
                continue;
            }
            let sel = self.ws.selected.contains(&p.id);
            let bad = self.ws.issues.contains_key(&p.id);
            let highlight = self.ws.highlighted == Some(index);
            let line = if highlight {
                PART_HOVER
            } else if bad || sel {
                Color32::from_rgb(198, 59, 43)
            } else {
                ink(Role::Outer)
            };
            let fill = if highlight {
                Color32::from_rgb(164, 232, 238)
            } else if bad {
                swatch.lerp_to_gamma(Color32::from_rgb(255, 228, 212), 0.64)
            } else if sel {
                Color32::from_rgb(255, 183, 155)
            } else {
                swatch.lerp_to_gamma(Color32::WHITE, 0.52)
            };
            let drawing = self.ws.outlines.entry(p.id.clone()).or_default();
            drawing.prepare(p);
            let project = |v| {
                let q = a.project(p.size.truncate(), v);
                r.left_bottom() + vec2(q.x as f32, -q.y as f32) * k
            };
            if !p.operations.iter().any(|op| op.role == Role::Outer) {
                painter.rect(
                    part,
                    0,
                    fill,
                    Stroke::new(if highlight { 2.5 } else { 1. }, line),
                    StrokeKind::Inside,
                );
            }
            for (j, op) in p.operations.iter().enumerate() {
                let outer = op.role == Role::Outer;
                let focus = self
                    .hovered
                    .as_ref()
                    .is_some_and(|(part, range)| *part == index && range.contains(&j));
                if !outer && !display.cnc_operations && !focus {
                    continue;
                }
                let color = if focus {
                    pal.accent
                } else if outer {
                    line
                } else {
                    ink(op.role)
                };
                let face = match op.role {
                    Role::Outer => fill,
                    Role::DrillBlind | Role::DrillThrough => color,
                    Role::Groove | Role::Pocket => Color32::from_rgb(235, 179, 102),
                    Role::Inner => wood,
                };
                let stroke = Stroke::new(
                    if focus || (outer && highlight) {
                        3.
                    } else if outer && sel {
                        2.
                    } else {
                        1.
                    },
                    color,
                );
                if let Some((center, d)) = op.circle
                    && op.confirmed
                {
                    painter.circle(project(center), (d as f32 * k * 0.5).max(1.5), face, stroke);
                } else if op.ring.len() >= 3 {
                    let points: Vec<_> = op.ring.iter().copied().map(project).collect();
                    let mut mesh = egui::Mesh::default();
                    if outer {
                        mesh.texture_id = self.ws.textures.as_ref().unwrap().grain.id();
                        for &pos in &points {
                            let uv = ((pos - r.min) / 128.).to_pos2();
                            mesh.vertices.push(egui::epaint::Vertex {
                                pos,
                                uv,
                                color: face,
                            });
                        }
                    } else {
                        for &pt in &points {
                            mesh.colored_vertex(pt, face);
                        }
                    }
                    mesh.indices.clone_from(&drawing.triangles[j]);
                    if !mesh.indices.is_empty() {
                        painter.add(egui::Shape::mesh(mesh));
                    }
                    painter.add(egui::Shape::closed_line(points, stroke));
                }
            }
            if bad {
                hatch(
                    painter,
                    part,
                    Color32::from_rgba_unmultiplied(199, 55, 32, 78),
                );
            }
            if sel {
                for pt in [
                    part.left_top(),
                    part.left_bottom(),
                    part.right_top(),
                    part.right_bottom(),
                ] {
                    painter.rect(
                        Rect::from_center_size(pt, Vec2::splat(5.)),
                        0,
                        Color32::WHITE,
                        Stroke::new(1., line),
                        StrokeKind::Middle,
                    );
                }
            }
            if part.width() > 26. && part.height() > 26. && a.locked {
                icons::sized_line_icon(
                    painter,
                    part.right_top() + vec2(-12., 12.),
                    "lock",
                    line,
                    20.,
                );
            }
            if display.cnc_grain && a.grain && part.width() > 25. && part.height() > 62. {
                let start = pos2(part.center().x, part.top() + 9.);
                let dir = vec2(0., 15.);
                painter.arrow(start, dir, Stroke::new(1., line));
                painter.arrow(start + dir, -dir, Stroke::new(1., line));
            }
            if display.cnc_labels || display.cnc_dimensions {
                let vertical = part.height() > 1.45 * part.width();
                let width = part.width().max(part.height());
                let cross = part.size().min_elem();
                let dim = display.cnc_dimensions && cross > 43. && width > 92.;
                let name = if !p.name.is_empty() && width < 220. {
                    p.name.clone()
                } else if !p.name.is_empty() {
                    format!("{} · {}", p.id, p.name)
                } else {
                    p.id.clone()
                };
                let bounds = painter.with_clip_rect(part.intersect(painter.clip_rect()));
                let label = |text: String, offset: f32, font: FontId, is_name: bool| {
                    let c = part.center()
                        + if vertical {
                            vec2(offset, 0.)
                        } else {
                            vec2(0., offset)
                        };
                    let color = if sel {
                        Color32::from_rgb(123, 35, 24)
                    } else {
                        Color32::from_rgb(63, 45, 26)
                    };
                    let mut galley = bounds.layout_no_wrap(text, font, color);
                    let limit = if vertical {
                        part.height()
                    } else {
                        part.width()
                    };
                    if is_name && galley.size().x + 8. > limit && !p.name.is_empty() {
                        galley = bounds.layout_no_wrap(p.name.clone(), semibold(12.), color);
                    }
                    if is_name && galley.size().x + 8. > limit {
                        galley = bounds.layout_no_wrap(p.id.clone(), medium(10.), color);
                    }
                    if galley.size().x + 5. > limit || cross < 17. {
                        return;
                    }
                    let size = galley.size();
                    let pos = if vertical {
                        c + vec2(-size.y, size.x) * 0.5
                    } else {
                        c - size * 0.5
                    };
                    let mut shape = egui::epaint::TextShape::new(pos, galley, color);
                    if vertical {
                        shape.angle = -std::f32::consts::FRAC_PI_2;
                    }
                    bounds.add(shape);
                };
                if display.cnc_labels {
                    label(name, if dim { -8. } else { 0. }, semibold(12.), true);
                }
                if dim {
                    let size = a.size(p.size.truncate());
                    label(
                        format!(
                            "{} × {}",
                            units.format_workshop_length(size.x / 1000.),
                            units.format_workshop_length(size.y / 1000.)
                        ),
                        if display.cnc_labels { 8. } else { 0. },
                        medium(10.),
                        false,
                    );
                }
            }
        }
        let o = r.left_bottom();
        painter.arrow(
            o,
            vec2(21., 0.),
            Stroke::new(1.5, Color32::from_rgb(188, 59, 43)),
        );
        painter.arrow(
            o,
            vec2(0., -21.),
            Stroke::new(1.5, Color32::from_rgb(58, 131, 86)),
        );
        painter.circle(o, 3., Color32::WHITE, Stroke::new(1., edge));
    }
}

fn ink(role: Role) -> Color32 {
    match role {
        Role::Outer => Color32::from_rgb(111, 81, 49),
        Role::Groove | Role::Pocket => Color32::from_rgb(176, 99, 19),
        Role::Inner => Color32::from_rgb(111, 79, 146),
        Role::DrillBlind | Role::DrillThrough => Color32::from_rgb(23, 111, 128),
    }
}
fn hatch(p: &egui::Painter, r: Rect, c: Color32) {
    let r = r.intersect(p.clip_rect());
    if !r.is_positive() {
        return;
    }
    let mut d = 0.;
    while d < r.width() + r.height() {
        p.line_segment(
            [
                r.left_top() + vec2(d.min(r.width()), (d - r.width()).max(0.)),
                r.left_top() + vec2((d - r.height()).max(0.), d.min(r.height())),
            ],
            Stroke::new(0.8, c),
        );
        d += 7.;
    }
}
