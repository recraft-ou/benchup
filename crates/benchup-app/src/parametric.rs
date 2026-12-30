//! Geometry constraints share editing actions between the viewport, FX menu,
//! and Design sidebar. Only applied values enter the document and history.
use super::workshop_controls as controls;
use super::*;
use benchup_core::{Constraint, tr};

#[path = "constraint_badges.rs"]
mod badges;
pub(super) use badges::Badges;
#[path = "constraint_relationships.rs"]
mod relationships;
pub(super) use relationships::Relationships;

const SCROLL: &str = "toolbar_variables/results";
const BLUE: Color32 = Color32::from_rgb(32, 115, 240);

// Avoid displaying floating-point noise from projected lengths or unit
// conversions. The draft is only applied on an explicit edit.
fn length_text(value: f64) -> String {
    format!("{value:.10}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Overall,
    EqualSpacing,
    Length,
    Direction,
    Plane,
    Fixed,
    Axis(usize),
}

impl Kind {
    fn of(c: &Constraint) -> Self {
        match c {
            Constraint::Overall { .. } => Self::Overall,
            Constraint::EqualSpacing(_) => Self::EqualSpacing,
            Constraint::Length(_) | Constraint::Variable(_) => Self::Length,
            Constraint::Direction(_) => Self::Direction,
            Constraint::Plane { .. } => Self::Plane,
            Constraint::Fixed(_) => Self::Fixed,
            Constraint::Coordinate { axis, .. } => Self::Axis(*axis),
        }
    }
    fn choices(model: &Model, id: u64) -> &'static [Self] {
        use Kind::*;
        if model.edges.contains_key(&id) {
            &[Length, Direction, Fixed]
        } else if model.faces.contains_key(&id) {
            &[Plane, Fixed]
        } else {
            &[Fixed, Axis(0), Axis(1), Axis(2)]
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Overall => tr!("pv.overall"),
            Self::EqualSpacing => tr!("pv.equal_spacing"),
            Self::Length => tr!("app.length"),
            Self::Direction => tr!("sidebar.direction"),
            Self::Plane => tr!("pv.plane"),
            Self::Fixed => tr!("grid_menu.fixed"),
            Self::Axis(i) => [tr!("pv.x"), tr!("pv.y"), tr!("pv.z")][i],
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::Overall => tr!("pv.overall_hint"),
            Self::EqualSpacing => tr!("pv.equal_hint"),
            Self::Length => tr!("pv.length_hint"),
            Self::Direction => tr!("pv.direction_hint"),
            Self::Plane => tr!("pv.plane_hint"),
            Self::Fixed => tr!("pv.fixed_hint"),
            Self::Axis(_) => tr!("pv.coordinate_hint"),
        }
    }
    fn icon(self, ui: &egui::Ui, rect: Rect, ink: Color32) {
        let icon = match self {
            Self::Length | Self::Overall | Self::EqualSpacing => "dimension",
            Self::Direction => "edge",
            Self::Plane => "face",
            Self::Fixed => "lock",
            Self::Axis(i) => {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    ["X", "Y", "Z"][i],
                    FontId::proportional(17.),
                    ink,
                );
                return;
            }
        };
        icons::line_icon(ui.painter(), rect.center(), icon, ink);
    }
    fn capture(self, model: &Model, id: u64) -> Option<Constraint> {
        Some(match self {
            Self::Overall | Self::EqualSpacing => return None,
            Self::Length => Constraint::Length(model.edge_length(model.edges.get(&id)?)),
            Self::Direction => {
                let (a, b) = model.points(model.edges.get(&id)?);
                Constraint::Direction((b - a).try_normalize()?)
            }
            Self::Plane => {
                let p = benchup_core::faces::plane(model, &model.faces.get(&id)?.vertices)?;
                Constraint::Plane {
                    origin: p.origin,
                    normal: p.normal,
                }
            }
            Self::Fixed => model.fixed_constraint(id)?,
            Self::Axis(axis) => Constraint::Coordinate {
                axis,
                value: model.vertices.get(&id)?.position[axis],
            },
        })
    }
}

fn target_name(model: &Model, id: u64) -> String {
    let label = if model.edges.contains_key(&id) {
        tr!("outliner.edge")
    } else if model.faces.contains_key(&id) {
        tr!("outliner.face")
    } else {
        tr!("pv.point")
    };
    format!("{label} #{id}")
}

fn icon_button(
    ui: &mut egui::Ui,
    icon: &'static str,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let atom = egui::Atom::paint(Vec2::splat(18.), move |ui, args| {
        icons::line_icon(
            ui.painter(),
            args.rect.center(),
            icon,
            args.fallback_text_color,
        );
    });
    ui.add_enabled(enabled, egui::Button::new(atom).frame_when_inactive(false))
        .accessible_name(label)
        .on_hover_text(label)
}

enum Edit {
    Relate(u64, u64, RelationKind),
    Unlink(u64),
    Reverse(u64),
    Gap(u64, String),
    GapSource(u64, f64, Option<String>),
    Define(Option<String>, String, String),
    Delete(String),
    Set(u64, Constraint),
    Length(u64, String),
    Remove(u64),
}

impl BenchUpApp {
    // A point is a subtarget of the picked edge or face. Keeping the owner in
    // the normal selection preserves grouping, multi-click and tool semantics.
    pub(super) fn constraint_target(&self) -> Option<u64> {
        let owner = *self.selected.first()?;
        let m = &self.doc.model;
        if let Some((part, edge)) = self.picked_part_edge
            && owner == part
            && self.selected.len() == 1
            && m.edges.contains_key(&edge)
            && (self.has_relation(edge) || m.constraints.contains_key(&edge))
        {
            return Some(edge);
        }
        if self.selected.len() != 1
            || !(m.edges.contains_key(&owner) || m.faces.contains_key(&owner))
        {
            return None;
        }
        Some(
            self.constraint_point
                .filter(|&(hit, v)| hit == owner && m.vertices.contains_key(&v))
                .map_or(owner, |(_, v)| v),
        )
    }

    fn edit_constraint(&mut self, ctx: &egui::Context, edit: Edit) -> bool {
        let before = self.doc.model.clone();
        let m = &mut self.doc.model;
        let parse = |text: &str| precision::positive_length(text, self.doc.display.units.length);
        let (label, result) = match edit {
            Edit::Relate(source, reference, kind) => {
                (tr!("pv.assign"), m.relate_edges(source, reference, kind))
            }
            Edit::Unlink(id) => {
                m.relations.remove(&id);
                (tr!("pv.unlink"), Ok(()))
            }
            Edit::Reverse(id) => (tr!("pv.assign"), m.reverse_relation(id)),
            Edit::GapSource(id, gap, name) => (tr!("pv.assign"), m.set_gap(id, gap, name)),
            Edit::Gap(id, text) => (
                tr!("pv.assign"),
                parse(&text).and_then(|length| match m.relations[&id].variable.clone() {
                    Some(name) => m.define_length(Some(&name), &name, length),
                    None => m.set_gap(id, length, None),
                }),
            ),
            Edit::Define(old, name, text) => (
                if old.is_some() {
                    tr!("pv.edit")
                } else {
                    tr!("pv.add")
                },
                parse(&text).and_then(|length| m.define_length(old.as_deref(), &name, length)),
            ),
            Edit::Delete(name) => {
                if m.relations
                    .values()
                    .any(|r| r.variable.as_ref() == Some(&name))
                    || m.constraints
                        .values()
                        .any(|c| c.variable() == Some(name.as_str()))
                {
                    return false;
                }
                m.length_variables.remove(&name);
                (tr!("pv.delete"), Ok(()))
            }
            Edit::Set(id, c) => (tr!("pv.assign"), m.constrain(id, c)),
            Edit::Length(id, text) => (
                tr!("pv.assign"),
                parse(&text).and_then(|length| {
                    match m
                        .constraints
                        .get(&id)
                        .and_then(Constraint::variable)
                        .map(str::to_owned)
                    {
                        Some(name) => m.define_length(Some(&name), &name, length),
                        _ => m.constrain(id, Constraint::Length(length)),
                    }
                }),
            ),
            Edit::Remove(id) => {
                m.constraints.remove(&id);
                (tr!("pv.unlink"), Ok(()))
            }
        };
        if let Err(message) = result {
            self.say(ctx, message);
            return false;
        }
        self.doc.model == before || self.commit_changed_edit(label, before, ctx)
    }

    fn choose_constraint(&mut self, ctx: &egui::Context, id: u64, kind: Kind) {
        if let Some(c) = kind.capture(&self.doc.model, id) {
            self.edit_constraint(ctx, Edit::Set(id, c));
        }
    }

    fn constraint_header(&mut self, ui: &mut egui::Ui, id: u64, compact: bool) {
        let m = &self.doc.model;
        let name = target_name(m, id);
        let current = m.constraints.get(&id).map(Kind::of);
        let choices = Kind::choices(m, id);
        let mut choice = None;
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.label(controls::section_title(name));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if current.is_some() {
                    remove = icon_button(ui, "delete", tr!("pv.unlink"), true).clicked();
                }
                if compact {
                    egui::ComboBox::from_id_salt(("constraint_kind", id))
                        .width(124.)
                        .selected_text(current.map_or(tr!("pv.assign"), Kind::label))
                        .show_ui(ui, |ui| {
                            for &kind in choices {
                                if ui
                                    .selectable_label(Some(kind) == current, kind.label())
                                    .on_hover_text(kind.hint())
                                    .clicked()
                                {
                                    choice = Some(kind);
                                }
                            }
                        });
                } else if let Some(edge) = m.edges.get(&id) {
                    ui.label(
                        RichText::new(self.doc.display.units.format_length(m.edge_length(edge)))
                            .color(controls::muted(ui)),
                    );
                }
            });
        });
        if !compact {
            controls::tile_grid(ui, choices, Kind::label, |ui, kind, label, size| {
                if controls::tile(ui, label, Some(kind) == current, size, |ui, r, c| {
                    kind.icon(ui, r, c)
                })
                .on_hover_text(kind.hint())
                .clicked()
                {
                    choice = Some(kind);
                }
            });
        }
        if remove {
            self.edit_constraint(ui.ctx(), Edit::Remove(id));
        } else if let Some(kind) = choice
            && Some(kind) != current
        {
            self.choose_constraint(ui.ctx(), id, kind);
        }
    }

    fn constraint_editor(&mut self, ui: &mut egui::Ui, id: u64, compact: bool) {
        // An assembly handle measures the entire span, which may be longer
        // than the edge carrying the badge. Don't offer a local edge length.
        if let Some(c @ (Constraint::Overall { .. } | Constraint::EqualSpacing(_))) =
            self.doc.model.constraints.get(&id)
        {
            let kind = Kind::of(c);
            let name = c.variable().map(str::to_owned);
            let mut remove = false;
            ui.horizontal(|ui| {
                ui.label(controls::section_title(
                    name.as_deref().unwrap_or(kind.label()),
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    remove = icon_button(ui, "delete", tr!("pv.unlink"), true).clicked();
                    if let Constraint::EqualSpacing(edges) = c
                        && let Some(gap) = self.doc.model.shelf_gap(edges)
                    {
                        ui.weak(self.doc.display.units.format_length(gap));
                    }
                });
            });
            if remove {
                self.edit_constraint(ui.ctx(), Edit::Remove(id));
            } else if let Some(key) = name {
                let length = self.doc.model.length_variables[&key];
                self.dimension_field(ui, id, Some(key), length, false);
            } else {
                ui.weak(kind.hint());
            }
            return;
        }
        self.constraint_header(ui, id, compact);
        if let Some(v) = self.doc.model.vertices.get(&id) {
            let units = self.doc.display.units;
            ui.horizontal_wrapped(|ui| {
                for (axis, value) in ["X", "Y", "Z"].into_iter().zip(v.position.to_array()) {
                    ui.label(
                        RichText::new(format!("{axis} {}", units.format_length(value)))
                            .size(text_size::SMALL)
                            .color(controls::muted(ui)),
                    );
                }
            });
        }
        let Some(c) = self.doc.model.constraints.get(&id) else {
            return;
        };
        let kind = Kind::of(c);
        if kind != Kind::Length {
            ui.label(RichText::new(kind.hint()).color(controls::muted(ui)));
            return;
        }
        let m = &self.doc.model;
        let (variable, length) = match c {
            Constraint::Variable(key) => (Some(key.clone()), m.length_variables[key]),
            Constraint::Length(value) => (None, *value),
            _ => return,
        };
        self.dimension_field(ui, id, variable, length, false);
    }

    fn dimension_field(
        &mut self,
        ui: &mut egui::Ui,
        id: u64,
        variable: Option<String>,
        length: f64,
        gap: bool,
    ) {
        let m = &self.doc.model;
        let unit = self.doc.display.units.length;
        let key = ui.scope_id().with((
            "constraint_length",
            gap,
            id,
            &variable,
            length.to_bits(),
            unit.symbol(),
        ));
        let mut draft = ui
            .data(|d| d.get_temp::<String>(key))
            .unwrap_or_else(|| length_text(length / unit.factor()));
        let overall = !gap && matches!(m.constraints.get(&id), Some(Constraint::Overall { .. }));
        let mut source = variable.clone();
        let mut apply = false;
        ui.horizontal(|ui| {
            if gap {
                ui.label(tr!("rel.gap"));
            }
            let width = ui.available_width();
            let choices = !overall && !m.length_variables.is_empty();
            if choices {
                egui::ComboBox::from_id_salt(("source", id))
                    .width(width * 0.43)
                    .truncate()
                    .selected_text(variable.as_deref().unwrap_or(tr!("pv.local")))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut source, None, tr!("pv.local"));
                        for name in m.length_variables.keys() {
                            ui.selectable_value(&mut source, Some(name.clone()), name);
                        }
                    });
            }
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut draft)
                        .desired_width((ui.available_width() - 80.).max(52.)),
                )
                .on_hover_text(tr!("app.length"));
            ui.weak(unit.symbol());
            apply = icon_button(ui, "apply", tr!("common.apply"), true).clicked()
                || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        });
        ui.label(
            RichText::new(if overall {
                tr!("pv.overall_hint")
            } else if variable.is_some() {
                tr!("pv.shared_hint")
            } else {
                if gap {
                    tr!("rel.distance_hint")
                } else {
                    Kind::Length.hint()
                }
            })
            .size(text_size::SMALL)
            .color(controls::muted(ui)),
        );
        if source != variable {
            self.edit_constraint(
                ui.ctx(),
                if gap {
                    Edit::GapSource(id, length, source)
                } else {
                    Edit::Set(
                        id,
                        source.map_or(Constraint::Length(length), Constraint::Variable),
                    )
                },
            );
        } else if apply
            && self.edit_constraint(
                ui.ctx(),
                if gap {
                    Edit::Gap(id, draft.clone())
                } else {
                    Edit::Length(id, draft.clone())
                },
            )
        {
            ui.data_mut(|d| d.remove::<String>(key));
        } else {
            ui.data_mut(|d| d.insert_temp(key, draft));
        }
    }

    pub(super) fn constraint_card(&mut self, ui: &mut egui::Ui, id: u64) {
        controls::controls(ui);
        ui.add_enabled_ui(self.shared_edit_allowed(ui.ctx()), |ui| {
            let related = self.has_relation(id);
            if !related || self.doc.model.constraints.contains_key(&id) {
                self.constraint_editor(ui, id, true);
                if related {
                    ui.separator();
                }
            }
            if related {
                self.relation_editor(ui, id);
            }
        });
    }

    pub(super) fn variables_contents(&mut self, ui: &mut egui::Ui, max_height: f32) {
        ui.set_max_height(max_height);
        controls::controls(ui);
        let target = self
            .constraint_target()
            .or_else(|| self.selected_relation_edge());
        let output = sidebar::restored_scroll_area(
            ui,
            SCROLL,
            egui::ScrollArea::vertical()
                .id_salt(SCROLL)
                .max_height(max_height)
                .min_scrolled_height(0.)
                .auto_shrink([false, true]),
        )
        .show(ui, |ui| {
            ui.add_enabled_ui(self.shared_edit_allowed(ui.ctx()), |ui| {
                controls::group_heading(ui, tr!("pv.constraints"), None);
                controls::report_card(ui, |ui| {
                    if let Some(id) = target {
                        self.constraint_editor(ui, id, false);
                    } else {
                        ui.label(RichText::new(tr!("pv.hint")).color(controls::muted(ui)));
                    }
                });
                let source = target.filter(|id| {
                    self.doc.model.edges.contains_key(id) && !self.doc.model.is_locked(*id)
                });
                if let Some(edge) = source.filter(|&id| self.has_relation(id)) {
                    controls::report_card(ui, |ui| self.relation_editor(ui, edge));
                }
                ui.add_space(4.);
                self.relation_choices(ui, source);
                ui.add_space(4.);
                let unit = self.doc.display.units.length;
                controls::group_heading(ui, tr!("pv.lengths"), Some(unit.symbol()));
                self.variable_row(ui, None, None, 0);
                let mut counts = std::collections::BTreeMap::new();
                let mut axes = std::collections::BTreeMap::new();
                for c in self.doc.model.constraints.values() {
                    if let Constraint::Overall { variable, axis, .. } = c {
                        axes.insert(variable, *axis);
                    }
                    if let Some(name) = c.variable() {
                        *counts.entry(name.to_owned()).or_insert(0usize) += 1;
                    }
                }
                for name in self
                    .doc
                    .model
                    .relations
                    .values()
                    .filter_map(|r| r.variable.as_ref())
                {
                    *counts.entry(name.clone()).or_insert(0usize) += 1;
                }
                let edge = target.filter(|id| {
                    self.doc.model.edges.contains_key(id)
                        && !matches!(
                            self.doc.model.constraints.get(id),
                            Some(Constraint::Overall { .. } | Constraint::EqualSpacing(_))
                        )
                });
                // Keep width, depth and height together in every language.
                let mut variables: Vec<_> = self
                    .doc
                    .model
                    .length_variables
                    .clone()
                    .into_iter()
                    .collect();
                variables.sort_by_key(|(name, _)| axes.get(name).copied().unwrap_or(3));
                for (name, length) in variables {
                    ui.separator();
                    ui.push_id(&name, |ui| {
                        self.variable_row(
                            ui,
                            Some((&name, length)),
                            edge,
                            counts.get(&name).copied().unwrap_or_default(),
                        );
                    });
                }
            })
        });
        sidebar::remember_scroll(ui.ctx(), SCROLL, output.state.clamped_offset());
    }

    fn variable_row(
        &mut self,
        ui: &mut egui::Ui,
        existing: Option<(&str, f64)>,
        edge: Option<u64>,
        uses: usize,
    ) {
        let unit = self.doc.display.units.length;
        let key = ui.scope_id().with((
            "length_definition",
            existing.map(|(s, l)| (s, l.to_bits())),
            unit.symbol(),
        ));
        let mut draft = ui
            .data(|d| d.get_temp::<(String, String)>(key))
            .unwrap_or_else(|| {
                existing
                    .map(|(name, l)| (name.to_owned(), length_text(l / unit.factor())))
                    .unwrap_or_default()
            });
        let mut save = false;
        ui.horizontal(|ui| {
            let w = ui.available_width();
            ui.add(
                egui::TextEdit::singleline(&mut draft.0)
                    .desired_width(w * 0.32)
                    .hint_text(tr!("common.name")),
            )
            .on_hover_text(tr!("common.name"));
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut draft.1)
                        .desired_width(w * 0.21)
                        .hint_text(tr!("app.length")),
                )
                .on_hover_text(tr!("app.length"));
            save = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if let Some((name, _)) = existing {
                save |= icon_button(ui, "apply", tr!("pv.edit"), true).clicked();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if uses == 0 {
                        if icon_button(ui, "delete", tr!("pv.delete"), true).clicked() {
                            self.edit_constraint(ui.ctx(), Edit::Delete(name.to_owned()));
                        }
                    } else {
                        ui.weak(format!("×{uses}"))
                            .on_hover_text(tr!("pv.shared_hint"));
                    }
                    if let Some(edge) = edge {
                        let current = self.doc.model.constraints.get(&edge);
                        let in_use =
                            matches!(current, Some(Constraint::Variable(key)) if key == name);
                        if !in_use && ui.button(tr!("pv.use")).clicked() {
                            let c = Constraint::Variable(name.to_owned());
                            self.edit_constraint(ui.ctx(), Edit::Set(edge, c));
                        }
                    }
                });
            } else {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let valid = !draft.0.trim().is_empty() && !draft.1.trim().is_empty();
                    save |= primary_button(ui, tr!("pv.add"), valid).clicked();
                });
            }
        });
        if save
            && self.edit_constraint(
                ui.ctx(),
                Edit::Define(
                    existing.map(|(name, _)| name.to_owned()),
                    draft.0.clone(),
                    draft.1.clone(),
                ),
            )
        {
            ui.data_mut(|d| d.remove::<(String, String)>(key));
        } else {
            ui.data_mut(|d| d.insert_temp(key, draft));
        }
    }

    fn select_constraint(&mut self, id: u64, ctx: &egui::Context) {
        let m = &self.doc.model;
        let point = m.vertices.contains_key(&id);
        let owner = if point {
            let Some(e) = m.edges.values().find(|e| e.a == id || e.b == id) else {
                return;
            };
            e.id
        } else {
            id
        };
        self.navigate_context(m.parent(owner), ctx);
        self.selected.insert(owner);
        self.constraint_point = point.then_some((owner, id));
    }

    pub(super) fn parametric_rows(&mut self, ui: &mut egui::Ui) {
        let m = &self.doc.model;
        if m.constraints.is_empty() && m.relations.is_empty() {
            ui.weak(tr!("pv.empty"));
            return;
        }
        let target = self.constraint_target();
        let units = self.doc.display.units;
        let mut select = None;
        let mut change = None;
        let mut remove = None;
        for (&id, c) in &m.constraints {
            let kind = Kind::of(c);
            let title = match c {
                Constraint::Overall { variable, .. } => variable.clone(),
                Constraint::EqualSpacing(_) => kind.label().to_owned(),
                _ => target_name(m, id),
            };
            let detail = match c {
                Constraint::Overall { variable, .. } => {
                    units.format_length(m.length_variables[variable])
                }
                Constraint::EqualSpacing(edges) => m
                    .shelf_gap(edges)
                    .map(|gap| units.format_length(gap))
                    .unwrap_or_default(),
                Constraint::Variable(name) => {
                    format!("{name} · {}", units.format_length(m.length_variables[name]))
                }
                Constraint::Length(l) => units.format_length(*l),
                Constraint::Coordinate { value, .. } => units.format_length(*value),
                _ => kind.label().to_owned(),
            };
            let mark = match c {
                Constraint::Length(_) | Constraint::Variable(_) | Constraint::Coordinate { .. } => {
                    kind.label()
                }
                _ => "",
            };
            let row = controls::status_row(
                ui,
                "fx",
                &title,
                &detail,
                mark,
                target == Some(id),
                Some(BLUE),
            );
            if row.clicked() {
                select = Some(id);
            }
            crate::menu::context(&row, |ui| {
                if ui
                    .add(Self::menu_item_button(ui, tr!("app.edit"), Some("rename")))
                    .clicked()
                {
                    select = Some(id);
                    ui.close();
                }
                ui.add_enabled_ui(self.shared_edit_allowed(ui.ctx()), |ui| {
                    ui.menu_button(tr!("pv.assign"), |ui| {
                        for &option in Kind::choices(m, id) {
                            if ui
                                .selectable_label(kind == option, option.label())
                                .clicked()
                            {
                                if option != kind {
                                    change = Some((id, option));
                                }
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui
                        .add(Self::menu_item_button(ui, tr!("pv.unlink"), Some("delete")))
                        .clicked()
                    {
                        remove = Some(id);
                        ui.close();
                    }
                });
            });
        }
        self.relation_rows(ui);
        if let Some(id) = select {
            if matches!(
                self.doc.model.constraints.get(&id),
                Some(Constraint::Overall { .. } | Constraint::EqualSpacing(_))
            ) {
                self.select_relation_edge(id, ui.ctx());
            } else {
                self.select_constraint(id, ui.ctx());
            }
        }
        if let Some((id, kind)) = change {
            self.choose_constraint(ui.ctx(), id, kind);
        }
        if let Some(id) = remove {
            self.edit_constraint(ui.ctx(), Edit::Remove(id));
        }
    }
}

use benchup_core::RelationKind::{self, *};

const RELATIONS: [RelationKind; 5] = [Coincident, Parallel, Perpendicular, Distance, Rigid];

pub(super) fn relation_label(kind: RelationKind) -> &'static str {
    match kind {
        Coincident => tr!("rel.coincident"),
        Parallel => tr!("rel.parallel"),
        Perpendicular => tr!("rel.perpendicular"),
        Distance => tr!("rel.distance"),
        Rigid => tr!("rel.rigid"),
    }
}

fn relation_hint(kind: RelationKind) -> &'static str {
    match kind {
        Coincident => tr!("rel.coincident_hint"),
        Parallel => tr!("rel.parallel_hint"),
        Perpendicular => tr!("rel.perpendicular_hint"),
        Distance => tr!("rel.distance_hint"),
        Rigid => tr!("rel.rigid_hint"),
    }
}

fn relation_icon(ui: &egui::Ui, rect: Rect, ink: Color32, kind: RelationKind) {
    if matches!(kind, Distance | Rigid) {
        icons::line_icon(
            ui.painter(),
            rect.center(),
            if kind == Rigid { "lock" } else { "dimension" },
            ink,
        );
        return;
    }
    let p = ui.painter();
    let center = rect.center();
    let pt = |x, y| center + egui::vec2(x, y);
    let line = |a, b| p.line_segment([a, b], Stroke::new(1.8, ink));
    match kind {
        Coincident => {
            line(pt(-9., 0.), pt(9., 0.));
            p.circle_filled(center, 3.2, ink);
        }
        Parallel => {
            for y in [-3.5, 3.5] {
                line(pt(-9., y), pt(9., y));
            }
        }
        _ => {
            line(pt(-9., 7.), pt(9., 7.));
            line(pt(0., -9.), pt(0., 7.));
            line(pt(0., 2.), pt(5., 2.));
            line(pt(5., 2.), pt(5., 7.));
        }
    }
}

fn edge_label(m: &Model, id: u64) -> String {
    if let Some(part) = m.parent(id).and_then(|owner| m.objects.get(&owner)) {
        format!("{} · #{id}", part.name)
    } else {
        target_name(m, id)
    }
}

/// Transient two-click command. The normal selection and open editing path
/// stay intact until both edges have been accepted by the solver.
#[derive(Clone, Copy)]
pub(super) struct RelationPick {
    pub source: Option<u64>,
    pub kind: RelationKind,
    // Tab selects a different visible candidate at the same pointer position.
    alternate: Option<(Pos2, u64)>,
}

type RelationSegments = [Option<(DVec3, DVec3)>; 2];

#[derive(Default)]
pub(super) struct RelationOverlay {
    pub cache: renderer::SceneCache,
    key: Option<(Camera, DVec2, f32, RelationSegments)>,
}

impl RelationOverlay {
    pub(super) fn paint(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        camera: &Camera,
        segments: RelationSegments,
    ) {
        if segments == [None, None] {
            return;
        }
        let scale = painter.ctx().pixels_per_point();
        let size = dv(rect.size());
        let key = (camera.clone(), size, scale, segments);
        if self.key.as_ref() == Some(&key) && self.cache.repaint_overlay(painter, rect, camera) {
            return;
        }
        let mut mesh = renderer::Mesh::cached(camera, size, &mut self.cache);
        mesh.set_pixels_per_point(scale);
        for (segment, color) in segments
            .into_iter()
            .zip([BLUE, Color32::from_rgb(255, 157, 38)])
        {
            if let Some((a, b)) = segment {
                mesh.overlay_line(a, b, 5., color, false);
            }
        }
        mesh.paint_cached(painter, rect, &mut self.cache);
        self.key = Some(key);
    }
}

impl BenchUpApp {
    pub(super) fn has_relation(&self, id: u64) -> bool {
        self.doc.model.relations.contains_key(&id)
            || self.doc.model.relations.values().any(|r| r.reference == id)
    }

    pub(super) fn select_relation_edge(&mut self, id: u64, ctx: &egui::Context) {
        self.navigate_context(None, ctx);
        self.constraint_point = None;
        self.selection_click = None;
        let owner = self.doc.model.root_entity(id);
        self.selected.insert(owner);
        self.picked_part_edge = (id != owner).then_some((owner, id));
    }

    fn selected_relation_edge(&self) -> Option<u64> {
        if self.selected.len() != 1 {
            return None;
        }
        let owner = *self.selected.first()?;
        let id = self
            .picked_part_edge
            .filter(|&(part, _)| part == owner)
            .map_or(owner, |(_, edge)| edge);
        self.doc.model.edges.contains_key(&id).then_some(id)
    }

    pub(super) fn begin_relation(
        &mut self,
        source: Option<u64>,
        kind: RelationKind,
        ctx: &egui::Context,
    ) {
        self.set_tool(Tool::Select);
        self.notice = None;
        self.pending_relation = Some(RelationPick {
            source,
            kind,
            alternate: None,
        });
        ctx.request_repaint();
    }

    pub(super) fn cancel_relation(&mut self, ctx: &egui::Context) {
        self.pending_relation = None;
        self.hover = None;
        self.notice = None;
        self.gesture = None;
        ctx.request_repaint();
    }

    pub(super) fn relation_edge_at(&mut self, pos: Pos2, cycle: bool) -> Option<u64> {
        let pick = self.pending_relation?;
        self.prepare_picking();
        let entities = &self.entity_cache;
        let model = &self.doc.model;
        let owner = pick.source.and_then(|id| entities.parent(id));
        let mut candidates = self
            .picking_cache
            .visible_edges_near(
                model,
                &self.face_cache,
                entities,
                &self.doc.camera,
                dv(self.viewport.size()),
                dv(pos - self.viewport.min),
                12.,
                false,
            )
            .filter_map(|(id, _)| {
                // Match the solver's immediate part boundary, even when two
                // sibling parts have the same outermost assembly.
                (Some(id) != pick.source
                    && (owner.is_none() || entities.parent(id) != owner)
                    && (pick.source.is_some() || !entities.get(id).locked)
                    && !model.routes.contains_key(&id)
                    && !self.shaping_lists.owns_drill_geometry(id))
                .then_some(id)
            });
        let first = candidates.next()?;
        let current = pick
            .alternate
            .filter(|(at, _)| at.distance(pos) <= 3.)
            .map_or(first, |(_, id)| id);
        let found = current == first || candidates.any(|id| id == current);
        let edge = if cycle && found {
            candidates.next().unwrap_or(first)
        } else if found {
            current
        } else {
            first
        };
        let active = self.pending_relation.as_mut()?;
        active.alternate = if cycle {
            Some((pos, edge))
        } else {
            pick.alternate
                .filter(|(at, id)| *id == edge && at.distance(pos) <= 3.)
        };
        Some(edge)
    }

    pub(super) fn pick_relation_edge(&mut self, ctx: &egui::Context, pos: Pos2) {
        let Some(pick) = self.pending_relation else {
            return;
        };
        let Some(edge) = self.relation_edge_at(pos, false) else {
            self.hover = None;
            return;
        };
        self.hover = None;
        self.notice = None;
        let Some(source) = pick.source else {
            self.begin_relation(Some(edge), pick.kind, ctx);
            return;
        };
        if self.edit_constraint(ctx, Edit::Relate(source, edge, pick.kind)) {
            self.pending_relation = None;
            // A reference may be outside the current group. Never close the
            // group just to show a selection card for an out-of-scope part.
            if let Some(owner) = self.doc.model.entity_in_context(source) {
                self.selected = [owner].into();
                self.constraint_point = None;
                self.picked_part_edge = (owner != source).then_some((owner, source));
            } else {
                self.say(
                    ctx,
                    format!(
                        "{} · {} ↔ {}",
                        relation_label(pick.kind),
                        edge_label(&self.doc.model, source),
                        edge_label(&self.doc.model, edge)
                    ),
                );
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn relation_prompt(&self) -> Option<String> {
        let pick = self.pending_relation?;
        let (step, action) = if pick.source.is_some() {
            (2, tr!("rel.pick"))
        } else {
            (1, tr!("rel.pick_source"))
        };
        let mut prompt = format!("{step}/2 · {} · {action}", relation_label(pick.kind));
        let label = |id| {
            self.entity_cache
                .parent(id)
                .and_then(|part| self.doc.model.objects.get(&part))
                .map_or_else(
                    || target_name(&self.doc.model, id),
                    |part| format!("{} · #{id}", part.name),
                )
        };
        if let Some(source) = pick.source {
            prompt.push_str(&format!("\n{}", label(source)));
        }
        if let Some(edge) = self.hover {
            prompt.push_str(if pick.source.is_some() { " → " } else { "\n" });
            prompt.push_str(&label(edge));
        }
        prompt.push_str(&format!("\n{}", tr!("rel.pick_keys")));
        Some(prompt)
    }

    pub(super) fn relation_context_menu(&mut self, ui: &mut egui::Ui) {
        if self.main_section != MainSection::Design || !self.shared_edit_allowed(ui.ctx()) {
            return;
        }
        let Some(edge) = self
            .selected_relation_edge()
            .filter(|&id| !self.doc.model.is_locked(id))
        else {
            return;
        };
        ui.separator();
        Self::menu_submenu(ui, tr!("rel.title"), Some("fx"), |ui| {
            ui.weak(edge_label(&self.doc.model, edge));
            for kind in RELATIONS {
                if ui
                    .button(relation_label(kind))
                    .on_hover_text(relation_hint(kind))
                    .clicked()
                {
                    self.begin_relation(Some(edge), kind, ui.ctx());
                    ui.close();
                }
            }
        });
    }

    fn relation_choices(&mut self, ui: &mut egui::Ui, source: Option<u64>) {
        controls::group_heading(
            ui,
            if source.is_some() {
                tr!("rel.title")
            } else {
                tr!("rel.link")
            },
            None,
        );
        // Give longer labels sufficient room in narrow or translated menus.
        for row in RELATIONS.chunks(3) {
            controls::tile_grid(ui, row, relation_label, |ui, kind, label, size| {
                if controls::tile(ui, label, false, size, |ui, r, c| {
                    relation_icon(ui, r, c, kind)
                })
                .on_hover_text(relation_hint(kind))
                .clicked()
                {
                    self.begin_relation(source, kind, ui.ctx());
                    ui.close();
                }
            });
        }
    }

    fn relation_editor(&mut self, ui: &mut egui::Ui, id: u64) {
        let m = &self.doc.model;
        let Some((&source, r)) = m
            .relations
            .get_key_value(&id)
            .or_else(|| m.relations.iter().find(|(_, r)| r.reference == id))
        else {
            return;
        };
        let (reference, kind, gap, variable) = (r.reference, r.kind, r.gap(m), r.variable.clone());
        let endpoints = format!("{} ↔ {}", edge_label(m, source), edge_label(m, reference));
        ui.push_id(("relation", source), |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(controls::section_title(&endpoints)).truncate())
                    .on_hover_text(&endpoints);
            });
            let mut action = None;
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("relation_type")
                    .width(140.)
                    .truncate()
                    .selected_text(relation_label(kind))
                    .show_ui(ui, |ui| {
                        for option in RELATIONS {
                            if ui
                                .selectable_label(option == kind, relation_label(option))
                                .on_hover_text(relation_hint(option))
                                .clicked()
                                && option != kind
                            {
                                action = Some(Edit::Relate(source, reference, option));
                            }
                        }
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, "delete", tr!("pv.unlink"), true).clicked() {
                        action = Some(Edit::Unlink(source));
                    }
                    if matches!(kind, Coincident | Parallel | Distance)
                        && ui.button(tr!("rel.reverse")).clicked()
                    {
                        action = Some(Edit::Reverse(source));
                    }
                });
            });
            if let Some(edit) = action {
                self.edit_constraint(ui.ctx(), edit);
            } else if kind == Distance {
                self.dimension_field(ui, source, variable, gap, true);
            } else {
                ui.weak(relation_hint(kind));
            }
        });
    }

    fn relation_rows(&mut self, ui: &mut egui::Ui) {
        let m = &self.doc.model;
        let mut select = None;
        let mut edit = None;
        let target = self.constraint_target();
        for (&source, r) in &m.relations {
            let title = format!("{} ↔ {}", edge_label(m, source), edge_label(m, r.reference));
            let detail = if r.kind == Distance {
                let length = self.doc.display.units.format_length(r.gap(m));
                if let Some(var) = &r.variable {
                    format!("{var} · {length}")
                } else {
                    length
                }
            } else {
                String::new()
            };
            let row = controls::status_row(
                ui,
                "fx",
                &title,
                relation_label(r.kind),
                &detail,
                target == Some(source) || target == Some(r.reference),
                Some(BLUE),
            )
            .on_hover_text(&title);
            if row.clicked() {
                select = Some(source);
            }
            crate::menu::context(&row, |ui| {
                for (id, label) in [
                    (source, tr!("app.edit")),
                    (r.reference, tr!("rel.reference")),
                ] {
                    if ui.button(label).clicked() {
                        select = Some(id);
                        ui.close();
                    }
                }
                ui.add_enabled_ui(self.shared_edit_allowed(ui.ctx()), |ui| {
                    if matches!(r.kind, Coincident | Parallel | Distance)
                        && ui.button(tr!("rel.reverse")).clicked()
                    {
                        edit = Some(Edit::Reverse(source));
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add(Self::menu_item_button(ui, tr!("pv.unlink"), Some("delete")))
                        .clicked()
                    {
                        edit = Some(Edit::Unlink(source));
                        ui.close();
                    }
                });
            });
        }
        if let Some(id) = select {
            self.select_relation_edge(id, ui.ctx());
        }
        if let Some(action) = edit {
            self.edit_constraint(ui.ctx(), action);
        }
    }
}
