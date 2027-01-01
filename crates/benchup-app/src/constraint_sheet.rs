//! The viewport owns a single floating sheet. Keep the heading, visibility
//! control and action button outside the independently scrolling relationship list.
use super::*;
use egui::{Button, Response, RichText, Ui};

fn grip_id() -> egui::Id {
    selection_toolbar::layer_id()
        .id
        .with("constraint-sheet-grip")
}

enum Mark {
    Number(usize),
    Kind(Type),
    Icon(&'static str),
    Variable,
}

fn strong(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(semibold(size))
}
fn sub(ui: &mut Ui, text: impl Into<String>) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .size(12.)
                .color(Palette::for_ui(ui).muted),
        )
        .wrap(),
    );
}
fn title(ui: &mut Ui, text: &str) {
    ui.label(strong(text, 17.));
}

// Set widget states instead of overriding Button::fill, which also replaces
// the hover and pressed colors. Keep the stroke width stable across states.
fn sheet_button(
    ui: &mut Ui,
    size: Option<Vec2>,
    button: Button<'_>,
    fill: Color32,
    border: Color32,
    hover: Color32,
) -> Response {
    ui.scope(|ui| {
        let controls = ControlPalette::for_ui(ui);
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, background, edge) in [
            (&mut widgets.inactive, fill, border),
            (&mut widgets.hovered, hover, controls.hover_border),
            (&mut widgets.active, hover, controls.focus),
        ] {
            state.weak_bg_fill = background;
            state.bg_stroke = Stroke::new(1., edge);
        }
        match size {
            Some(size) => ui.add_sized(size, button),
            None => ui.add(button),
        }
    })
    .inner
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn owner(m: &Model, entities: &renderer::EntityCache, id: u64) -> String {
    m.objects
        .get(&part_id(m, entities, id))
        .map_or_else(|| target_name(m, id), |o| o.name.clone())
}

fn object_detail(object: &benchup_core::Object) -> String {
    let label = match object.kind {
        benchup_core::ObjectKind::Group => tr!("outliner.group"),
        benchup_core::ObjectKind::Component { .. } => tr!("outliner.component"),
    };
    format!("{label} #{}", object.id)
}

fn verb(kind: Type) -> &'static str {
    match kind {
        Type::Mate(k) => match k {
            Distance => tr!("sheet.distance"),
            Parallel => tr!("sheet.parallel"),
            Perpendicular => tr!("sheet.perp"),
            Coincident => tr!("sheet.same"),
            Rigid => tr!("sheet.rigid"),
        },
        Type::Local(k) => match k {
            Kind::Length => tr!("sheet.length"),
            Kind::Direction => tr!("sheet.direction"),
            Kind::Fixed => tr!("sheet.fixed"),
            Kind::Plane => tr!("sheet.plane"),
            _ => k.label(),
        },
    }
}
fn action_label(kind: Type, row: Row, m: &Model) -> &'static str {
    if kind == Type::Mate(Coincident) && !two_edges(m, row) {
        tr!("sheet.coincide")
    } else {
        verb(kind)
    }
}
fn two_edges(m: &Model, row: Row) -> bool {
    m.edges.contains_key(&row.a) && row.b.is_some_and(|b| m.edges.contains_key(&b))
}
fn scope_label(m: &Model, id: u64) -> String {
    format!("{} · #{id}", m.objects[&id].name)
}

fn scope_controls(
    ui: &mut Ui,
    c: Card,
    m: &Model,
    row: Row,
    draft: &Draft,
    editable: bool,
) -> Option<Action> {
    let choices = [row.a, row.b.unwrap()].map(|id| m.relation_scopes(id));
    if !choices.iter().any(|set| set.len() > 1) {
        return None;
    }
    let mut action = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        ui.label(strong(tr!("sheet.move_scope"), 13.));
        for (side, levels) in choices.iter().enumerate() {
            if levels.len() < 2 {
                continue;
            }
            let selected = draft.scopes[side].unwrap_or(levels[0]);
            let name = scope_label(m, selected);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(20.), Sense::hover());
                c.mark(ui.painter(), r.center(), side == 1);
                let width = (ui.available_width() * 0.54).min(150.);
                let left = ui.available_width() - width - ui.spacing().item_spacing.x;
                ui.add_sized(
                    [left, 31.],
                    egui::Label::new(strong(&m.objects[&selected].name, 12.)).truncate(),
                )
                .on_hover_text(&name);
                let label = tr!("sheet.select_element");
                ui.add_enabled_ui(editable, |ui| {
                    if sheet_button(
                        ui,
                        Some(egui::vec2(width, 31.)),
                        Button::new((
                            icons::origin_atom(c.accent),
                            strong(label, 12.).color(c.accent),
                        ))
                        .corner_radius(7)
                        .truncate(),
                        c.controls.selected,
                        c.outline().color,
                        c.controls.hover,
                    )
                    .accessible_name(format!("{label} · {name}"))
                    .on_hover_text(tr!("sheet.scope_hint"))
                    .clicked()
                    {
                        action = Some(Action::Scope(side));
                    }
                });
            });
        }
    });
    action
}

fn effect(k: RelationKind) -> &'static str {
    match k {
        Distance => tr!("sheet.distance_effect"),
        Parallel => tr!("sheet.parallel_effect"),
        Perpendicular => tr!("sheet.perp_effect"),
        Coincident => tr!("sheet.same_effect"),
        Rigid => tr!("sheet.rigid_effect"),
    }
}

impl Card {
    fn outline(self) -> Stroke {
        Stroke::new(1., self.controls.border.lerp_to_gamma(self.accent, 0.48))
    }
    fn tabs<T: Copy + PartialEq>(
        self,
        ui: &mut Ui,
        active: T,
        options: [(T, &str); 2],
    ) -> Option<T> {
        let mut tab = None;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
            for (value, label) in options {
                let selected = active == value;
                if sheet_button(
                    ui,
                    Some(egui::vec2(w, 32.)),
                    Button::new(strong(label, 13.).color(if selected {
                        self.accent
                    } else {
                        self.controls.muted
                    }))
                    .corner_radius(7),
                    if selected {
                        self.controls.selected
                    } else {
                        self.controls.surface
                    },
                    if selected {
                        self.outline().color
                    } else {
                        self.controls.border
                    },
                    self.controls.hover,
                )
                .accessible_name(label)
                .clicked()
                {
                    tab = Some(value);
                }
            }
        });
        tab
    }
    fn pick_modes(self, ui: &mut Ui, mode: PickMode, geometry: bool) -> Option<PickMode> {
        let primary = self.tabs(
            ui,
            mode,
            [
                (PickMode::Object, tr!("sheet.reference_object")),
                (PickMode::Edge, tr!("outliner.edge")),
            ],
        );
        if !geometry {
            return primary;
        }
        let detail = self.tabs(
            ui,
            mode,
            [
                (PickMode::Face, tr!("outliner.face")),
                (PickMode::Point, tr!("pv.point")),
            ],
        );
        primary.or(detail)
    }
    fn wide(self, ui: &mut Ui, text: &str, icon: &'static str) -> bool {
        let col = self.accent;
        let atom = egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
            let p = ui.painter();
            let center = args.rect.center();

            match icon {
                "add" => {
                    for v in [Vec2::X, Vec2::Y] {
                        p.line_segment([center - v * 6., center + v * 6.], Stroke::new(1.5, col));
                    }
                }
                _ => icons::line_icon(p, center, icon, col),
            }
        });
        sheet_button(
            ui,
            Some(egui::vec2(ui.available_width(), 37.)),
            Button::new((atom, strong(text, 13.).color(self.accent))).corner_radius(8),
            self.controls.selected,
            self.outline().color,
            self.controls.hover,
        )
        .accessible_name(text)
        .clicked()
    }
    fn trial_button(ui: &mut Ui, returning: bool) -> bool {
        let text = if returning {
            tr!("sheet.return")
        } else {
            tr!("sheet.try")
        };
        let icon = egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
            let p = ui.painter();
            let center = args.rect.center();
            let stroke = Stroke::new(1.5, args.fallback_text_color);
            if returning {
                let tip = center - Vec2::X * 6.;
                p.line_segment([tip, center + Vec2::X * 6.], stroke);
                p.line(
                    vec![tip + egui::vec2(5., -5.), tip, tip + egui::vec2(5., 5.)],
                    stroke,
                );
            } else {
                p.add(egui::Shape::closed_line(
                    vec![
                        center + egui::vec2(-4., -6.),
                        center + egui::vec2(6., 0.),
                        center + egui::vec2(-4., 6.),
                    ],
                    stroke,
                ));
            }
        });
        ui.add_sized(
            [ui.available_width(), 37.],
            Button::new((icon, strong(text, 13.))).corner_radius(8),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .accessible_name(text)
        .clicked()
    }
    fn link(self, ui: &mut Ui, text: &str) -> bool {
        ui.add(Button::new(strong(text, 12.).color(self.accent)).frame_when_inactive(false))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .accessible_name(text)
            .clicked()
    }
    fn visibility(self, ui: &mut Ui, shown: bool) -> bool {
        let atom = egui::Atom::paint(Vec2::splat(15.), move |ui, args| {
            let center = args.rect.center();
            let ink = if shown {
                self.accent
            } else {
                self.controls.muted
            };
            icons::sized_line_icon(ui.painter(), center, "eye", ink, 22.);
            if !shown {
                let d = Vec2::splat(6.);
                ui.painter()
                    .line_segment([center - d, center + d], Stroke::new(1.5, ink));
            }
        });
        let (label, name) = if shown {
            (tr!("rel.hide_links"), tr!("rel.hide_on_model"))
        } else {
            (tr!("rel.show_links"), tr!("rel.show_on_model"))
        };
        sheet_button(
            ui,
            None,
            Button::new((
                atom,
                strong(label, 12.).color(if shown {
                    self.accent
                } else {
                    self.controls.muted
                }),
            ))
            .gap(4.)
            .corner_radius(7),
            if shown {
                self.controls.selected
            } else {
                self.paper
            },
            if shown {
                self.outline().color
            } else {
                self.controls.border
            },
            self.controls.hover,
        )
        .accessible_name(name)
        .on_hover_text(name)
        .clicked()
    }
    pub(super) fn mark(self, p: &egui::Painter, center: Pos2, b: bool) {
        let color = if b { self.reference } else { self.accent };
        p.circle(
            center,
            10.,
            if b { self.paper } else { color },
            Stroke::new(1., color),
        );
        p.text(
            center,
            Align2::CENTER_CENTER,
            if b { "B" } else { "A" },
            semibold(12.),
            if b { color } else { self.paper },
        );
    }
    fn row(
        self,
        ui: &mut Ui,
        mark: Mark,
        name: &str,
        detail: &str,
        tail: &str,
        selected: bool,
        wrap: bool,
    ) -> Response {
        let width = ui.available_width();
        let tail_g = ui
            .painter()
            .layout_no_wrap(tail.into(), semibold(13.), self.accent);
        let prefix = if matches!(mark, Mark::Kind(Type::Mate(_)) | Mark::Number(_)) {
            51.
        } else {
            42.
        };
        let space = (width - prefix - 34. - tail_g.size().x).max(22.);
        let text = |s: &str, font: FontId, color| {
            ui.painter().layout(
                s.to_owned(),
                font,
                color,
                if wrap { space } else { f32::INFINITY },
            )
        };
        let main = text(name, semibold(13.), self.controls.ink);
        let small = text(detail, FontId::proportional(12.), self.controls.muted);
        let block = main.size().y
            + if detail.is_empty() {
                0.
            } else {
                small.size().y + 3.
            };
        let h = if wrap { (block + 16.).max(58.) } else { 58. };
        let (bounds, resp) = ui.allocate_exact_size(egui::vec2(width, h), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = resp.hovered() || resp.has_focus();
        let p = ui.painter();
        p.rect(
            bounds,
            9,
            if resp.is_pointer_button_down_on() {
                self.controls.selected
            } else if hot {
                self.controls.hover
            } else if selected {
                self.controls.selected
            } else {
                self.controls.surface
            },
            if hot {
                Stroke::new(1., self.accent)
            } else if selected {
                self.outline()
            } else {
                Stroke::new(1., self.controls.border)
            },
            egui::StrokeKind::Inside,
        );
        let center = bounds.left_center() + egui::vec2(prefix * 0.54, 0.);
        match mark {
            Mark::Kind(Type::Mate(k)) => trial::symbol(p, center, k, self),
            Mark::Kind(Type::Local(k)) => k.icon(
                ui,
                Rect::from_center_size(center, Vec2::splat(20.)),
                self.accent,
            ),
            Mark::Icon("link") => {
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    "↔",
                    semibold(20.),
                    self.accent,
                );
            }
            Mark::Icon(icon) => icons::line_icon(p, center, icon, self.accent),
            Mark::Variable => {
                p.rect_filled(
                    Rect::from_center_size(center, Vec2::splat(28.)),
                    7,
                    self.controls.selected,
                );
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    "ƒx",
                    semibold(14.),
                    self.accent,
                );
            }
            Mark::Number(n) => Card {
                origin: center,
                scale: 1.,
                ..self
            }
            .number(p, 0., 0., n, 10.),
        }
        let x = bounds.left() + prefix;
        let clip = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
            egui::pos2(x, bounds.top()),
            egui::pos2(x + space, bounds.bottom()),
        )));
        let pos = egui::pos2(x, center.y - block / 2.);
        let clipped = main.size().x > space + 0.5 || small.size().x > space + 0.5;
        let y = pos.y + main.size().y + 3.;
        clip.galley(pos, main, self.controls.ink);
        if !detail.is_empty() {
            clip.galley(egui::pos2(x, y), small, self.controls.muted);
        }
        let right = bounds.right_center();
        p.galley(
            right - egui::vec2(tail_g.size().x + 30., tail_g.size().y / 2.),
            tail_g,
            self.accent,
        );
        let arrow = right - egui::vec2(16., 0.);
        p.line(
            vec![
                arrow + egui::vec2(-2., -4.),
                arrow + egui::vec2(2., 0.),
                arrow + egui::vec2(-2., 4.),
            ],
            Stroke::new(1.3, self.controls.muted),
        );
        if clipped {
            resp.on_hover_text(format!("{name}\n{detail}"))
        } else {
            resp
        }
    }
    fn heading(self, ui: &mut Ui, name: &str, detail: &str, project: bool) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            let (icon, _) = ui.allocate_exact_size(Vec2::splat(38.), Sense::hover());
            ui.painter().rect(
                icon,
                10,
                self.controls.selected,
                self.outline(),
                egui::StrokeKind::Inside,
            );
            if project {
                ui.painter().text(
                    icon.center(),
                    Align2::CENTER_CENTER,
                    "ƒx",
                    semibold(17.),
                    self.accent,
                );
            } else {
                trial::cube(ui.painter(), icon.center(), self.accent);
            }
            ui.add_space(5.);
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width() - 36., 38.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.add(
                        egui::Label::new(strong(name, 17.))
                            .selectable(false)
                            .truncate(),
                    )
                    .on_hover_text(name);
                    ui.add(
                        egui::Label::new(
                            RichText::new(detail).size(12.).color(self.controls.muted),
                        )
                        .selectable(false)
                        .truncate(),
                    )
                    .on_hover_text(detail);
                },
            );
            close = ui
                .add(
                    Button::new(RichText::new("×").size(19.).color(self.controls.muted))
                        .frame_when_inactive(false),
                )
                .accessible_name(tr!("common.close"))
                .clicked();
        });
        close
    }
    fn footer(
        self,
        ui: &mut Ui,
        enabled: bool,
        apply: &str,
        cancel: Action,
        remove: Option<Action>,
        confirm: bool,
    ) -> Option<Action> {
        let mut action = None;
        ui.add_space(7.);
        ui.separator();
        ui.add_space(6.);
        // Reserve a single row first. The trailing actions stay in the same
        // place when the leading action or the translated captions change.
        let width = ui.available_width();
        let measure = |label: &str| {
            ui.painter()
                .layout_no_wrap(label.into(), semibold(13.), self.controls.ink)
                .size()
                .x
        };
        let remove = remove.map(|a| {
            if matches!(a, Action::Delete) {
                (a, tr!("common.delete"), tr!("pv.delete"))
            } else {
                (a, tr!("rel.unlink"), tr!("pv.unlink"))
            }
        });
        let gap = 8.;
        let trailing = measure(tr!("common.cancel")) + 24.;
        let primary = measure(apply) + 24.;
        let leading = (width - trailing - primary - 2. * gap).max(0.);
        let label_width = remove
            .as_ref()
            .map_or(0., |(_, label, _)| (measure(label) + 16.).min(leading));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.spacing_mut().button_padding.x = 4.;
            if let Some((remove, label, accessible)) = remove {
                if ui
                    .add_sized(
                        [label_width, 34.],
                        Button::new(strong(label, 13.).color(self.danger))
                            .truncate()
                            .frame_when_inactive(false),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .accessible_name(accessible)
                    .on_hover_text(accessible)
                    .clicked()
                {
                    action = Some(remove);
                }
                ui.add_space(leading - label_width);
            } else {
                ui.allocate_space(egui::vec2(leading, 34.));
            }
            let fill = if confirm {
                self.danger
            } else {
                self.controls.ink
            };
            let available = ui.available_width();
            let primary = primary.min((available - trailing - gap).max(48.));
            if ui
                .add_enabled_ui(enabled, |ui| {
                    sheet_button(
                        ui,
                        Some(egui::vec2(primary, 34.)),
                        Button::new(strong(apply, 13.).color(self.controls.surface))
                            .corner_radius(8)
                            .truncate(),
                        fill,
                        fill,
                        if confirm {
                            self.danger.lerp_to_gamma(self.controls.ink, 0.2)
                        } else {
                            self.controls.primary_hover
                        },
                    )
                })
                .inner
                .clicked()
            {
                action = Some(if confirm {
                    Action::Remove
                } else {
                    Action::Apply
                });
            }
            if ui
                .add_sized(
                    [ui.available_width().max(40.), 34.],
                    Button::new(strong(tr!("common.cancel"), 13.))
                        .corner_radius(8)
                        .truncate(),
                )
                .clicked()
            {
                action = Some(cancel);
            }
        });
        action
    }
}

fn field(ui: &mut Ui, label: &str, text: &mut String, unit: Option<LengthUnit>) -> bool {
    sub(ui, label);
    let accessible = unit.map_or_else(|| label.to_owned(), |u| format!("{label} ({})", u.symbol()));
    let mut changed = false;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - if unit.is_some() { 36. } else { 0. }).max(40.);
        changed = ui
            .add_sized(
                [width, 35.],
                egui::TextEdit::singleline(text)
                    .font(medium(14.))
                    .margin(egui::Margin::symmetric(9, 8)),
            )
            .accessible_name(accessible)
            .changed();
        if let Some(unit) = unit {
            ui.weak(unit.symbol());
        }
    });
    changed
}
fn error(ui: &mut Ui, c: Card, message: Option<&str>) {
    if let Some(msg) = message {
        egui::Frame::new()
            .fill(c.paper.lerp_to_gamma(c.danger, 0.09))
            .corner_radius(7)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.label(RichText::new(msg).color(c.danger).size(12.));
            });
    }
}
fn reference_name(m: &Model, entities: &renderer::EntityCache, row: Row, project: bool) -> String {
    if let Rule::Mate(id) = row.rule
        && let Some(link) = m.relations.get(&id)
    {
        let a = link.scopes[0].unwrap_or(id);
        let b = link.scopes[1].unwrap_or(link.reference);
        let n = link.members().count();
        if n > 0 {
            return format!(
                "{} ↔ {}  +{n}",
                owner(m, entities, a),
                owner(m, entities, b)
            );
        }
        if project || link.scopes != [None; 2] {
            return format!("{} ↔ {}", owner(m, entities, a), owner(m, entities, b));
        }
    }
    if project && let Some(b) = row.b {
        format!("{} ↔ {}", owner(m, entities, row.a), owner(m, entities, b))
    } else {
        owner(m, entities, row.other)
    }
}
impl Relationships {
    // Follow the pointer before laying out the Area. Keeping the original
    // grab offset prevents drift when the pointer crosses a viewport edge.
    fn drag_position(&mut self, ctx: &egui::Context, dragging: bool) -> Option<Pos2> {
        ctx.input(|i| {
            let pointer = &i.pointer;
            if dragging
                && self.panel.is_positive()
                && pointer.is_decidedly_dragging()
                && let Some(origin) = pointer.press_origin()
                && pointer.interact_pos() != Some(origin)
            {
                self.drag_offset.get_or_insert(origin - self.panel.min);
            }
            self.drag_offset.map(|offset| {
                pointer
                    .interact_pos()
                    .map_or(self.panel.min, |pos| pos - offset)
            })
        })
    }

    fn overview(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        entities: &renderer::EntityCache,
        c: Card,
        height: f32,
        allowed: bool,
    ) -> Option<Action> {
        let m = &doc.model;
        let v = self.page == Page::Variables;
        let (name, detail) = if self.project {
            (tr!("sheet.project").into(), doc.name.clone())
        } else {
            let mut detail = if let Some(object) = m.objects.get(&self.root) {
                object_detail(object)
            } else {
                target_name(m, self.root)
            };
            if let Some(e) = m.edges.get(&self.root) {
                detail.push_str(&format!(
                    " · {}",
                    doc.display.units.format_length(m.edge_length(e))
                ));
            }
            let subject = Rule::Local(self.root).subject(m, entities, self.root);
            (owner(m, entities, subject), detail)
        };
        if c.heading(ui, &name, &detail, self.project) {
            return Some(Action::Close);
        }
        ui.add_space(4.);
        if self.project {
            if let Some(vars) = c.tabs(
                ui,
                v,
                [
                    (false, tr!("pv.constraints")),
                    (true, tr!("sheet.variables")),
                ],
            ) {
                return Some(Action::Tab(vars));
            }
        } else {
            ui.separator();
        }
        ui.add_space(6.);
        ui.spacing_mut().item_spacing.y = 8.;
        let mut change = None;
        if v {
            sub(ui, tr!("pv.shared_hint"));
            let area = sidebar::restored_scroll_area(
                ui,
                "toolbar_variables/results",
                egui::ScrollArea::vertical()
                    .max_height((height - 238.).max(65.))
                    .auto_shrink([false, true]),
            );
            let list = area.show(ui, |ui| {
                for (key, &length) in &m.length_variables {
                    let n = self.users.get(key).map_or(0, BTreeSet::len);
                    let uses = format!("{} · {n}", tr!("sheet.uses"));
                    if c.row(
                        ui,
                        Mark::Variable,
                        key,
                        &uses,
                        &doc.display.units.format_length(length),
                        false,
                        false,
                    )
                    .accessible_name(key)
                    .clicked()
                    {
                        change = Some(Action::Variable(Some(key.clone())));
                    }
                }
            });
            sidebar::remember_scroll(
                ui.ctx(),
                "toolbar_variables/results",
                list.state.clamped_offset(),
            );
            ui.add_space(6.);
            if allowed && c.wide(ui, tr!("pv.add"), "add") {
                change = Some(Action::Variable(None));
            }
            return change;
        }
        let count = self.rows.len();
        ui.horizontal(|ui| {
            ui.label(strong(tr!("rel.relationships"), 14.));
            egui::Frame::new()
                .fill(c.paper.lerp_to_gamma(c.controls.ink, 0.09))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(7, 2))
                .show(ui, |ui| {
                    ui.label(strong(count.to_string(), 11.));
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if c.visibility(ui, doc.display.show_relationships) {
                    change = Some(Action::ToggleVisibility);
                }
            });
        });
        let mut hover = None;
        if count == 0 {
            sub(ui, tr!("pv.empty"));
        } else {
            let stride = 58. + ui.spacing().item_spacing.y;
            let budget =
                (height - if self.project { 283. } else { 246. }).clamp(58., 58. + 2. * stride);
            let mut area = egui::ScrollArea::vertical()
                .id_salt("relationships")
                .max_height(budget)
                .auto_shrink([false, true]);
            if let Some(index) = self.scroll_to.take() {
                area = area.vertical_scroll_offset((index as f32 * stride + 58. - budget).max(0.));
            }
            area.show_rows(ui, 58., count, |ui, range| {
                for i in range {
                    let row = self.rows[i];
                    let k = row.rule.kind(m);
                    let tail = row.rule.length(m).map_or_else(
                        || match k {
                            Type::Mate(Perpendicular) => "90°".into(),
                            Type::Mate(Parallel) => "∥".into(),
                            _ => String::new(),
                        },
                        |l| doc.display.units.format_length(l),
                    );
                    let primary = row
                        .rule
                        .variable(m)
                        .filter(|_| matches!(k, Type::Local(Kind::Overall)))
                        .unwrap_or_else(|| action_label(k, row, m));
                    let detail = reference_name(m, entities, row, self.project);
                    let label = format!(
                        "{} · {} · #{}",
                        k.label(),
                        part_name(m, entities, row.other),
                        row.other
                    );
                    let r = c
                        .row(
                            ui,
                            Mark::Number(i),
                            primary,
                            &detail,
                            &tail,
                            self.connector_hover == Some(i),
                            false,
                        )
                        .accessible_name(label);
                    if r.hovered() {
                        hover = Some(i);
                    }
                    if r.clicked() {
                        change = Some(Action::Edit(i));
                    }
                }
            });
        }
        if self.hover != hover {
            self.hover = hover;
            ui.ctx().request_repaint();
        }
        if count > 0 && doc.display.show_relationships && height > 295. {
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                for (label, b) in [
                    (tr!("rel.constrained_edge"), false),
                    (tr!("rel.reference_edge"), true),
                ] {
                    if b {
                        ui.add_space(10.);
                    }
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(11.), Sense::hover());
                    ui.painter().circle(
                        r.center(),
                        4.,
                        if b { c.paper } else { c.accent },
                        Stroke::new(1.5, if b { c.reference } else { c.accent }),
                    );
                    ui.label(RichText::new(label).size(11.5).color(c.controls.muted));
                }
            });
        }
        ui.add_space(6.);
        if allowed && c.wide(ui, tr!("sheet.add"), "add") {
            change = Some(Action::Add);
        }
        change
    }
    fn contents(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        entities: &renderer::EntityCache,
        c: Card,
        height: f32,
        allowed: bool,
    ) -> Option<Action> {
        let m = &doc.model;
        let unit = self.unit;
        let p = self.page;
        // Register before the buttons so a click still goes to Back. The close
        // button sits outside the drag target, and scrolling clips the heading.
        let heading_height = if matches!(p, Page::Overview | Page::Variables) {
            38.
        } else {
            27.
        };
        let heading = Rect::from_min_size(
            ui.next_widget_position(),
            egui::vec2(ui.available_width() - 36., heading_height),
        );
        ui.interact(heading, grip_id().with("heading"), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Default);
        if matches!(p, Page::Overview | Page::Variables) {
            return self.overview(ui, doc, entities, c, height, allowed);
        }
        let mut action = None;
        let back = if self.draft.as_ref().is_some_and(|d| d.confirm) {
            tr!("rel.edit").to_owned()
        } else {
            match self.from.last() {
                Some(Page::Variables) => tr!("sheet.variables").into(),
                Some(Page::Add) => target_name(m, self.root),
                Some(Page::Edit) if matches!(p, Page::Scope(_)) => {
                    if self.draft.as_ref().is_some_and(|d| d.creating) {
                        tr!("sheet.new_relation").into()
                    } else {
                        tr!("sheet.edit_relation").into()
                    }
                }
                Some(Page::Edit) => tr!("rel.edit").into(),
                Some(Page::Reference) => tr!("rel.reference").into(),
                Some(Page::Choose) => tr!("rel.type").into(),
                Some(Page::Pick) => tr!("sheet.pick").into(),
                Some(Page::Link) => tr!("rel.link").into(),
                _ if self.project => tr!("sheet.project").into(),
                _ => owner(m, entities, self.root),
            }
        };
        ui.horizontal(|ui| {
            let text = strong(format!("‹  {back}"), 13.).color(c.accent);
            if ui
                .add_sized(
                    [ui.available_width() - 36., 27.],
                    Button::new((text, egui::Atom::grow()))
                        .truncate()
                        .frame_when_inactive(false),
                )
                .on_hover_cursor(egui::CursorIcon::Default)
                .clicked()
            {
                self.trial = None;
                action = Some(Action::Back);
            }
            if ui
                .add(
                    Button::new(RichText::new("×").size(19.).color(c.controls.muted))
                        .frame_when_inactive(false),
                )
                .accessible_name(tr!("common.close"))
                .clicked()
            {
                action = Some(Action::Close);
            }
        });
        if action.is_some() {
            return action;
        }
        ui.add_space(6.);
        match p {
            Page::Variable => {
                let var = self.variable.as_mut().unwrap();
                title(ui, var.old.as_deref().unwrap_or(tr!("pv.add")));
                sub(ui, tr!("pv.lengths"));
                ui.add_space(3.);
                let mut changed = field(ui, tr!("common.name"), &mut var.name, None);
                changed |= field(ui, tr!("app.length"), &mut var.text, Some(unit));
                if changed {
                    var.refresh(m, unit);
                }
                error(ui, c, var.error);
                if !var.users.is_empty() {
                    ui.separator();
                    ui.label(strong(
                        format!("{}  ·  {}", tr!("sheet.uses"), var.users.len()),
                        13.,
                    ));
                    egui::ScrollArea::vertical()
                        .max_height(160.)
                        .auto_shrink([false, true])
                        .id_salt("uses")
                        .show_rows(ui, 26., var.users.len(), |ui, range| {
                            for i in range {
                                let id = var.users[i];
                                let name = m
                                    .objects
                                    .get(&id)
                                    .map_or_else(|| target_name(m, id), |o| o.name.clone());
                                ui.horizontal(|ui| {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
                                    trial::cube(ui.painter(), r.center(), c.controls.muted);
                                    ui.add_sized(
                                        [ui.available_width() - 102., 24.],
                                        egui::Label::new(name).truncate(),
                                    );
                                    if let Ok(v) = precision::positive_length(&var.text, unit) {
                                        ui.weak(doc.display.units.format_length(v));
                                    }
                                });
                            }
                        });
                    sub(ui, tr!("pv.shared_hint"));
                }
                let delete = (allowed && var.old.is_some() && var.users.is_empty())
                    .then_some(Action::Delete);
                let apply = if var.old.is_some() {
                    tr!("common.apply")
                } else {
                    tr!("common.create")
                };
                action = c.footer(
                    ui,
                    allowed && var.preview.is_some(),
                    apply,
                    Action::Back,
                    delete,
                    false,
                );
                if changed && action.is_none() {
                    action = Some(Action::Refresh);
                }
            }
            Page::Pick | Page::Link => {
                title(
                    ui,
                    if p == Page::Pick {
                        tr!("sheet.pick")
                    } else {
                        tr!("rel.link")
                    },
                );
                sub(
                    ui,
                    if p == Page::Pick {
                        self.source_mode.prompt()
                    } else {
                        tr!("rel.pick_source")
                    },
                );
                ui.add_space(4.);
                if let Some(mode) = c.pick_modes(ui, self.source_mode, true) {
                    action = Some(Action::SourceMode(mode));
                }
                ui.add_space(4.);
                sub(ui, tr!("rel.pick_keys"));
                if p == Page::Pick {
                    ui.separator();
                    if c.link(ui, tr!("rel.link")) {
                        action = Some(Action::Source);
                    }
                }
            }
            Page::Add => {
                title(ui, &target_name(m, self.root));
                let obj = m.objects.contains_key(&self.root);
                if let Some(e) = m.edges.get(&self.root) {
                    sub(
                        ui,
                        format!(
                            "{} · {}",
                            owner(m, entities, self.root),
                            doc.display.units.format_length(m.edge_length(e))
                        ),
                    );
                } else if !obj {
                    sub(ui, owner(m, entities, self.root));
                }
                ui.separator();
                ui.label(strong(tr!("sheet.intent"), 14.));
                let link = if obj {
                    tr!("sheet.rigid")
                } else {
                    tr!("sheet.relate")
                };
                let local = if obj {
                    tr!("sheet.fixed")
                } else if m.edges.contains_key(&self.root) {
                    tr!("sheet.local")
                } else {
                    tr!("sheet.keep")
                };
                if c.row(
                    ui,
                    Mark::Icon("link"),
                    link,
                    if obj {
                        tr!("rel.rigid_hint")
                    } else {
                        tr!("sheet.relate_hint")
                    },
                    "",
                    false,
                    true,
                )
                .accessible_name(link)
                .clicked()
                {
                    action = Some(Action::Reference);
                }
                if c.row(
                    ui,
                    Mark::Icon(if obj { "group" } else { "edge" }),
                    local,
                    if obj {
                        Kind::Fixed.hint()
                    } else if m.edges.contains_key(&self.root) {
                        tr!("sheet.local_hint")
                    } else {
                        tr!("sheet.fixed")
                    },
                    "",
                    false,
                    true,
                )
                .accessible_name(local)
                .clicked()
                {
                    action = Some(Action::Local);
                }
                if c.link(ui, tr!("sheet.another")) {
                    action = Some(Action::Pick);
                }
            }
            Page::Reference => {
                title(ui, tr!("rel.reference"));
                sub(ui, self.reference_mode.reference_prompt());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
                    c.mark(ui.painter(), r.center(), false);
                    ui.add(egui::Label::new(strong(owner(m, entities, self.root), 13.)).truncate())
                        .on_hover_text(edge_label(m, self.root));
                });
                ui.separator();
                if let Some(mode) =
                    c.pick_modes(ui, self.reference_mode, !m.objects.contains_key(&self.root))
                {
                    action = Some(Action::ReferenceMode(mode));
                }
                ui.add_space(4.);
                if m.relations.contains_key(&self.root) {
                    sub(ui, tr!("sheet.replace"));
                }
                sub(ui, tr!("rel.pick_keys"));
            }
            Page::Scope(side) => {
                title(ui, tr!("sheet.move_scope"));
                sub(ui, tr!("sheet.scope_hint"));
                let selected =
                    self.draft.as_ref().unwrap().scopes[side].unwrap_or(self.scope_choices[0]);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
                    c.mark(ui.painter(), r.center(), side == 1);
                    let name = scope_label(m, selected);
                    ui.add(egui::Label::new(strong(&name, 13.)).truncate())
                        .on_hover_text(name);
                });
                ui.separator();
                sub(ui, tr!("sheet.scope_keys"));
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 32.),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if ui
                            .add_sized(
                                [88., 32.],
                                Button::new(tr!("common.cancel")).corner_radius(7),
                            )
                            .clicked()
                        {
                            action = Some(Action::Back);
                        }
                    },
                );
            }
            Page::Choose | Page::Edit | Page::Local => {
                ui.spacing_mut().item_spacing.y = 10.;
                let draft = self.draft.as_mut().unwrap();
                let row = self.rows[draft.index];
                let local = matches!(draft.kind, Type::Local(_));
                let editable = allowed && !m.is_locked(row.a);
                let mut changed = false;
                if draft.confirm {
                    title(ui, tr!("rel.confirm"));
                    ui.label(strong(action_label(row.rule.kind(m), row, m), 14.));
                    sub(
                        ui,
                        if let Some(b) = row.b
                            && matches!(row.rule, Rule::Mate(_))
                        {
                            format!("{} ↔ {}", owner(m, entities, row.a), owner(m, entities, b))
                        } else {
                            target_name(m, row.rule.id())
                        },
                    );
                    sub(
                        ui,
                        if !draft.members.is_empty()
                            || matches!(draft.kind, Type::Local(Kind::Overall | Kind::EqualSpacing))
                        {
                            tr!("rel.remove_shared")
                        } else {
                            tr!("rel.remove_hint")
                        },
                    );
                    return c.footer(ui, editable, tr!("pv.unlink"), Action::Back, None, true);
                }
                if !local {
                    if p == Page::Choose {
                        title(ui, tr!("sheet.result"));
                        sub(ui, tr!("sheet.try_hint"));
                    } else {
                        let label = if draft.creating {
                            tr!("sheet.new_relation")
                        } else {
                            tr!("sheet.edit_relation")
                        };
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 28.),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if self.trial.is_none()
                                    && c.visibility(ui, doc.display.show_relationships)
                                {
                                    action = Some(Action::ToggleVisibility);
                                }
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        let size = if ui.available_width() < 144. {
                                            14.
                                        } else if ui.available_width() < 160. {
                                            15.
                                        } else {
                                            17.
                                        };
                                        ui.add(egui::Label::new(strong(label, size)).wrap());
                                    },
                                );
                            },
                        );
                    }
                    let b_id = row.b.unwrap();
                    let direct = m.objects.contains_key(&row.a) || m.objects.contains_key(&b_id);
                    let geometric = !two_edges(m, row);
                    if draft.members.is_empty() {
                        ui.horizontal(|ui| {
                            // Keep the arrow on the centerline even when the names differ.
                            let arrow_width = 20.;
                            let column = (ui.available_width() - arrow_width) * 0.5
                                - ui.spacing().item_spacing.x;
                            for (b, id) in [(false, row.a), (true, row.b.unwrap())] {
                                let badge = egui::Atom::paint(Vec2::splat(20.), move |ui, args| {
                                    c.mark(ui.painter(), args.rect.center(), b);
                                });
                                let name = owner(m, entities, id);
                                ui.add_sized(
                                    [column, 25.],
                                    egui::WidgetAtom::new((badge, strong(&name, 12.)))
                                        .align2(Align2::CENTER_CENTER)
                                        .gap(5.)
                                        .wrap_mode(egui::TextWrapMode::Truncate),
                                )
                                .accessible_name(name)
                                .on_hover_text(edge_label(m, id));
                                if !b {
                                    ui.add_sized(
                                        [arrow_width, 25.],
                                        egui::Label::new(RichText::new("↔").weak()),
                                    );
                                }
                            }
                        });
                        if geometric
                            && !(m.objects.contains_key(&row.a) && m.objects.contains_key(&b_id))
                        {
                            ui.columns(2, |cols| {
                                for (i, id) in [row.a, b_id].into_iter().enumerate() {
                                    let ui = &mut cols[i];
                                    ui.add_sized(
                                        [ui.available_width(), 18.],
                                        egui::Label::new(
                                            RichText::new(target_name(m, id)).weak().size(12.),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                        }
                        if p == Page::Edit
                            && let Some(next) = scope_controls(ui, c, m, row, draft, editable)
                        {
                            action = Some(next);
                        }
                    } else {
                        ui.label(strong(
                            format!("{} · {}", tr!("sheet.members"), draft.members.len() + 2),
                            13.,
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("rigid_members")
                            .max_height(136.)
                            .auto_shrink([false, true])
                            .show_rows(ui, 21., draft.members.len() + 2, |ui, range| {
                                for i in range {
                                    let id = match i {
                                        0 => row.a,
                                        1 => b_id,
                                        _ => draft.members[i - 2],
                                    };
                                    ui.add(
                                        egui::Label::new(format!(
                                            "{} · #{}",
                                            owner(m, entities, id),
                                            id
                                        ))
                                        .truncate(),
                                    );
                                }
                            });
                    }
                    if draft.creating && m.relations.contains_key(&row.a) {
                        sub(ui, tr!("sheet.replace"));
                    }
                    if p == Page::Choose {
                        for k in [Distance, Parallel, Perpendicular, Coincident, Rigid] {
                            if !m.can_relate(row.a, b_id, k) {
                                continue;
                            }
                            let t = Type::Mate(k);
                            if c.row(
                                ui,
                                Mark::Kind(t),
                                action_label(t, row, m),
                                relation_hint(k),
                                "",
                                !draft.creating && draft.kind == t,
                                true,
                            )
                            .accessible_name(action_label(t, row, m))
                            .clicked()
                            {
                                action = Some(Action::Kind(k));
                            }
                        }
                        return action;
                    }
                    let Type::Mate(k) = draft.kind else {
                        unreachable!()
                    };
                    if direct {
                        ui.separator();
                        ui.label(strong(tr!("sheet.rigid"), 15.));
                    } else if c
                        .row(
                            ui,
                            Mark::Kind(draft.kind),
                            action_label(draft.kind, row, m),
                            draft.kind.label(),
                            "",
                            true,
                            true,
                        )
                        .accessible_name(tr!("rel.type"))
                        .clicked()
                    {
                        action = Some(Action::Choose);
                    }
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = 5.;
                        ui.horizontal(|ui| {
                            ui.label(strong("✓", 14.).color(c.accent));
                            ui.add(egui::Label::new(strong(relation_hint(k), 12.5)).wrap());
                        });
                        ui.horizontal(|ui| {
                            ui.label(strong("↔", 14.).color(c.accent));
                            sub(
                                ui,
                                if !draft.members.is_empty() {
                                    tr!("sheet.all_follow")
                                } else if geometric && k == Coincident {
                                    tr!("sheet.contact_effect")
                                } else if geometric && k == Distance {
                                    tr!("sheet.gap_effect")
                                } else {
                                    effect(k)
                                },
                            );
                        });
                    });
                    let reversible = k == Distance
                        || matches!(k, Parallel | Coincident)
                            && (two_edges(m, row)
                                || (m.faces.contains_key(&row.a) && m.faces.contains_key(&b_id)));
                    if reversible || !geometric {
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 37.),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.;
                                if reversible
                                    && ui
                                        .add(
                                            Button::new(tr!("rel.reverse"))
                                                .selected(draft.reverse)
                                                .min_size(egui::vec2(0., 37.)),
                                        )
                                        .clicked()
                                {
                                    draft.reverse = !draft.reverse;
                                    changed = true;
                                }
                                if !geometric && Card::trial_button(ui, self.trial.is_some()) {
                                    action = Some(Action::Trial);
                                }
                            },
                        );
                    }
                } else {
                    title(ui, &target_name(m, row.a));
                    if !m.objects.contains_key(&row.a) {
                        sub(ui, owner(m, entities, row.rule.subject(m, entities, row.a)));
                    }
                    if draft.creating
                        && !m.edges.contains_key(&row.a)
                        && !m.objects.contains_key(&row.a)
                    {
                        if c.row(
                            ui,
                            Mark::Icon("link"),
                            tr!("sheet.relate"),
                            tr!("sheet.relate_hint"),
                            "",
                            false,
                            true,
                        )
                        .accessible_name(tr!("sheet.relate"))
                        .clicked()
                        {
                            action = Some(Action::Reference);
                        }
                    }
                    ui.separator();
                    ui.label(strong(tr!("sheet.keep"), 14.));
                    let special =
                        matches!(draft.kind, Type::Local(Kind::Overall | Kind::EqualSpacing));
                    let list = if let Type::Local(k) = draft.kind
                        && special
                    {
                        vec![k]
                    } else {
                        Kind::choices(m, row.a).to_vec()
                    };
                    for k in list {
                        let kind = Type::Local(k);
                        let selected = draft.kind == kind;
                        if c.row(
                            ui,
                            Mark::Kind(kind),
                            verb(kind),
                            k.hint(),
                            if selected { "✓" } else { "" },
                            selected,
                            true,
                        )
                        .accessible_name(verb(kind))
                        .clicked()
                            && !selected
                        {
                            draft.kind = kind;
                            changed = true;
                            if k == Kind::Length && draft.text.is_empty() {
                                draft.text =
                                    length_text(m.edge_length(&m.edges[&row.a]) / unit.factor());
                            }
                        }
                    }
                }
                if draft.kind.dimensional() {
                    ui.add_space(4.);
                    ui.spacing_mut().item_spacing.y = 6.;
                    if draft.kind != Type::Local(Kind::Overall) {
                        sub(ui, tr!("sheet.source"));
                        let old = (draft.variable.clone(), draft.new_name.clone());
                        let selected = if draft.new_name.is_some() {
                            tr!("pv.add")
                        } else {
                            old.0.as_deref().unwrap_or(tr!("pv.local"))
                        };
                        crate::theme::select_box("length_source")
                            .width(ui.available_width())
                            .truncate()
                            .selected_text(selected)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        draft.variable.is_none() && draft.new_name.is_none(),
                                        tr!("pv.local"),
                                    )
                                    .clicked()
                                {
                                    draft.variable = None;
                                    draft.new_name = None;
                                }
                                for (key, &value) in &m.length_variables {
                                    if ui
                                        .selectable_label(
                                            draft.variable.as_ref() == Some(key),
                                            format!(
                                                "ƒx  {key} · {}",
                                                doc.display.units.format_length(value)
                                            ),
                                        )
                                        .accessible_name(key)
                                        .clicked()
                                    {
                                        draft.variable = Some(key.clone());
                                        draft.new_name = None;
                                        draft.text = length_text(value / unit.factor());
                                    }
                                }
                                if ui
                                    .selectable_label(draft.new_name.is_some(), tr!("pv.add"))
                                    .clicked()
                                {
                                    draft.new_name = Some(String::new());
                                    draft.variable = None;
                                }
                            })
                            .response
                            .accessible_name(selected);
                        changed |= old != (draft.variable.clone(), draft.new_name.clone());
                        if let Some(name) = &mut draft.new_name {
                            ui.add_space(4.);
                            changed |= field(ui, tr!("common.name"), name, None);
                        }
                        ui.add_space(4.);
                    }
                    let label = if local {
                        tr!("app.length")
                    } else {
                        tr!("rel.distance")
                    };
                    changed |= field(ui, label, &mut draft.text, Some(unit));
                    if let Some(value) = row.rule.length(m)
                        && let Ok(updated) = precision::positive_length(&draft.text, unit)
                        && (value - updated).abs() > 1e-8
                        && !draft.creating
                    {
                        sub(
                            ui,
                            format!(
                                "{}   →   {}",
                                doc.display.units.format_length(value),
                                doc.display.units.format_length(updated)
                            ),
                        );
                    }
                    if let Some(key) = &draft.variable {
                        sub(
                            ui,
                            format!(
                                "ƒx  {key} · {}  ·  {}",
                                doc.display.units.format_length(m.length_variables[key]),
                                tr!("pv.shared_hint")
                            ),
                        );
                    }
                }
                if changed {
                    draft.refresh(row.rule, m, unit);
                    action = Some(Action::Refresh);
                }
                error(ui, c, draft.error);
                let remove = (!draft.creating && editable).then_some(Action::Remove);
                let apply = if draft.creating {
                    tr!("common.create")
                } else {
                    tr!("common.apply")
                };
                if let Some(clicked) = c.footer(
                    ui,
                    editable && draft.preview.is_some(),
                    apply,
                    Action::Home,
                    remove,
                    false,
                ) {
                    if matches!(clicked, Action::Remove) {
                        draft.confirm = true;
                        self.trial = None;
                        action = Some(Action::Refresh);
                    } else {
                        action = Some(clicked);
                    }
                }
            }
            _ => {}
        }
        action
    }
}

impl BenchUpApp {
    pub(in crate::app) fn relationship_card(&mut self, ui: &Ui, mut area: Rect) {
        let ctx = ui.ctx();
        if area.width() < 190. || area.height() < 90. || self.viewport_menu_open(ctx) {
            return;
        }
        let allowed = self.shared_edit_allowed(ctx);
        let compass = self.compass_center();
        let view = self.relationships.as_mut().unwrap();
        let width = area
            .width()
            .min(if area.width() < 760. { 304. } else { 342. });
        let bounds = area;
        let grip = grip_id();
        let dragging = (ctx.is_being_dragged(grip) || ctx.is_being_dragged(grip.with("heading")))
            && ctx.input(|i| i.pointer.primary_down());
        let manual = view.drag_position(ctx, dragging).or_else(|| {
            self.constraint_sheet_position
                .map(|pos| bounds.lerp_inside(pos))
        });
        let x = match manual {
            Some(pos) => pos.x,
            None if view.left => area.left() + 8.,
            None => area.right() - width - 8.,
        }
        .clamp(area.left(), area.left() + (area.width() - width));
        if let Some(c) = compass
            && x + width > c.x - COMPASS_RADIUS - 5.
        {
            area.max.y = area
                .max
                .y
                .min(c.y - COMPASS_RADIUS - 5.)
                .max(area.top() + 90.);
        }
        let layer = selection_toolbar::layer_id();
        let estimate = if view.panel.is_positive() {
            view.panel.height()
        } else {
            410.
        };
        let y = manual.map_or_else(
            || area.top() + ((area.height() - estimate) * 0.5).max(0.),
            |pos| pos.y,
        );
        let mut action = None;
        let result = egui::Area::new(layer.id)
            .order(layer.order)
            .fixed_pos(egui::pos2(x, y))
            .constrain_to(area)
            .default_width(width)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                let c = Card::new(ui, width);
                egui::Frame::popup(ui.style())
                    .fill(c.paper)
                    .stroke(Stroke::new(1., c.controls.border))
                    .corner_radius(15)
                    .inner_margin(16)
                    .show(ui, |ui| {
                        // The grip remains reachable even in a scrolled editor.
                        let strip = Rect::from_min_size(c.origin, egui::vec2(width, 17.));
                        let handle = ui
                            .interact(strip, grip, Sense::drag())
                            .on_hover_cursor(egui::CursorIcon::Grab);
                        ui.painter().rect_filled(
                            Rect::from_center_size(strip.center(), egui::vec2(32., 3.)),
                            2,
                            if dragging || handle.hovered() {
                                c.controls.muted
                            } else {
                                c.controls.border
                            },
                        );
                        ui.set_width(width - 34.);
                        controls::controls(ui);
                        ui.visuals_mut().override_text_color = Some(c.controls.ink);
                        let height = (area.height() - 36.).max(48.);
                        ui.set_max_height(height);
                        ui.push_id(
                            (
                                "constraints",
                                view.page,
                                view.root,
                                view.draft.as_ref().map(|d| d.index),
                            ),
                            |ui| {
                                action = if matches!(view.page, Page::Overview | Page::Variables)
                                    && height >= 290.
                                {
                                    view.contents(
                                        ui,
                                        &self.doc,
                                        &self.entity_cache,
                                        c,
                                        height,
                                        allowed,
                                    )
                                } else {
                                    egui::ScrollArea::vertical()
                                        .id_salt("editor")
                                        .max_height(height)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            view.contents(
                                                ui,
                                                &self.doc,
                                                &self.entity_cache,
                                                c,
                                                height,
                                                allowed,
                                            )
                                        })
                                        .inner
                                };
                            },
                        );
                    });
            });
        if view.drag_offset.is_some() {
            if dragging {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                // Save the clamped position only on drop, relative to the viewport.
                let relative = (result.response.rect.min - bounds.min) / bounds.size();
                self.constraint_sheet_position =
                    Some(relative.clamp(Vec2::ZERO, Vec2::splat(1.)).into());
                view.drag_offset = None;
            }
        }
        if manual.is_some() {
            view.left = result.response.rect.center().x < bounds.center().x;
        }
        if view.panel != result.response.rect {
            view.panel = result.response.rect;
            ctx.request_repaint();
        }
        if let Some(action) = action {
            self.sheet_action(action, ctx);
        }
    }
}
