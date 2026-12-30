//! Drill down from a badge without changing the editing context. Rows keep
//! solver IDs, even if a part is nested, occluded or used by several mates.
use super::*;
use benchup_core::{LengthUnit, UnitSettings};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Mate(u64),
    Local(u64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Type {
    Mate(RelationKind),
    Local(Kind),
}

impl Type {
    fn label(self) -> &'static str {
        match self {
            Self::Mate(k) => relation_label(k),
            Self::Local(k) => k.label(),
        }
    }
    fn symbol(self) -> badges::Symbol {
        match self {
            Self::Mate(k) => badges::Symbol::Link(k),
            Self::Local(k) => badges::Symbol::Local(k),
        }
    }
    fn dimensional(self) -> bool {
        matches!(
            self,
            Self::Mate(Distance) | Self::Local(Kind::Length | Kind::Overall)
        )
    }
}

impl Rule {
    fn id(self) -> u64 {
        match self {
            Self::Mate(id) | Self::Local(id) => id,
        }
    }
    fn kind(self, model: &Model) -> Type {
        match self {
            Self::Mate(id) => Type::Mate(model.relations[&id].kind),
            Self::Local(id) => Type::Local(Kind::of(&model.constraints[&id])),
        }
    }
    fn variable(self, model: &Model) -> Option<&str> {
        match self {
            Self::Mate(id) => model.relations[&id].variable.as_deref(),
            Self::Local(id) => model.constraints[&id].variable(),
        }
    }
    fn length(self, model: &Model) -> Option<f64> {
        match self {
            Self::Mate(id) => {
                let r = &model.relations[&id];
                (r.kind == Distance).then(|| r.gap(model))
            }
            Self::Local(id) => match &model.constraints[&id] {
                Constraint::EqualSpacing(edges) => model.shelf_gap(edges),
                Constraint::Length(n) => Some(*n),
                c => c
                    .variable()
                    .and_then(|key| model.length_variables.get(key).copied()),
            },
        }
    }
}

struct Row {
    rule: Rule,
    a: u64,
    b: Option<u64>,
    other: u64,
}

fn rows(model: &Model, root: u64, entities: &renderer::EntityCache) -> Vec<Row> {
    let mut out = Vec::new();
    let owner = |id| entities.parent(id).unwrap_or(id);
    let part = owner(root);
    for (&a, link) in &model.relations {
        let b = link.reference;
        if owner(a) == part || owner(b) == part {
            out.push(Row {
                rule: Rule::Mate(a),
                a,
                b: Some(b),
                other: if owner(a) == part { b } else { a },
            });
        }
    }
    out.sort_by_key(|row| (row.a != root && row.b != Some(root), row.a != root));
    let Some(c) = model.constraints.get(&root) else {
        return out;
    };
    let rule = Rule::Local(root);
    let mut targets = Vec::new();
    match c {
        Constraint::EqualSpacing(edges) => {
            // The solver measures vertical thickness edges in the side
            // dados. Show the long edges bordering each actual opening.
            let axis = model.shelf_axis(edges).unwrap_or(DVec3::Z);
            let rim = |edge: u64, top: bool| {
                let witness = &model.edges[&edge];
                let (a, b) = model.points(witness);
                let end = if ((a - b).dot(axis) > 0.) == top {
                    witness.a
                } else {
                    witness.b
                };
                model
                    .objects
                    .get(&owner(edge))
                    .and_then(|part| {
                        part.entities
                            .iter()
                            .filter_map(|id| model.edges.get(id))
                            .filter(|e| e.id != edge && (e.a == end || e.b == end))
                            .max_by(|a, b| model.edge_length(a).total_cmp(&model.edge_length(b)))
                    })
                    .map_or(edge, |e| e.id)
            };
            for pair in edges.windows(2) {
                targets.push((rim(pair[0], true), rim(pair[1], false)));
            }
        }
        Constraint::Overall { moves, .. } => {
            // One witness per affected part. Use an edge that actually moves,
            // preferring one whose length changes over a translated edge.
            let moved: BTreeSet<_> = moves
                .iter()
                .flat_map(|(_, ids)| ids.iter().copied())
                .collect();
            let mut parts = BTreeMap::new();
            for e in model.edges.values() {
                let (a, b) = (moved.contains(&e.a), moved.contains(&e.b));
                if !a && !b {
                    continue;
                }
                let Some(id) = entities.parent(e.id).filter(|id| *id != part) else {
                    continue;
                };
                let best = parts.entry(id).or_insert((false, 0., e.id));
                let score = (a != b, model.edge_length(e), e.id);
                if score > *best {
                    *best = score;
                }
            }
            targets.extend(parts.values().map(|&(_, _, edge)| (edge, root)));
        }
        Constraint::Variable(key) => {
            for (&edge, other) in &model.constraints {
                if edge != root && other.variable() == Some(key) {
                    targets.push((edge, root));
                }
            }
            for (&edge, link) in &model.relations {
                if link.variable.as_ref() == Some(key) {
                    targets.push((edge, root));
                }
            }
        }
        _ => {}
    }
    let mut local = Vec::new();
    if targets.is_empty() {
        local.push(Row {
            rule,
            a: root,
            b: None,
            other: root,
        });
    }
    for (a, b) in targets {
        local.push(Row {
            rule,
            a,
            b: Some(b),
            other: if a == root { b } else { a },
        });
    }
    local.extend(out);
    local
}

struct Draft {
    index: usize,
    kind: Type,
    variable: Option<String>,
    text: String,
    reverse: bool,
    confirm: bool,
    error: Option<&'static str>,
    preview: Option<Arc<Model>>,
    ghost: Vec<(u64, (DVec3, DVec3))>,
}

impl Draft {
    fn new(index: usize, rule: Rule, m: &Model, unit: LengthUnit) -> Self {
        Self {
            index,
            kind: rule.kind(m),
            variable: rule.variable(m).map(str::to_owned),
            text: rule
                .length(m)
                .map(|v| length_text(v / unit.factor()))
                .unwrap_or_default(),
            reverse: false,
            confirm: false,
            error: None,
            preview: None,
            ghost: Vec::new(),
        }
    }

    // Solve from committed geometry every time. No cumulative rounding,
    // history records or writes to autosave while typing.
    fn solve(&self, rule: Rule, m: &Model, unit: LengthUnit) -> Result<Model, &'static str> {
        let mut next = m.clone();
        let id = rule.id();
        let value = || precision::positive_length(&self.text, unit);
        match self.kind {
            Type::Mate(kind) => {
                if self.kind != rule.kind(m) {
                    next.relate_edges(id, m.relations[&id].reference, kind)?;
                }
                if self.reverse {
                    next.reverse_relation(id)?;
                }
                if kind == Distance {
                    let gap = value()?;
                    if let Some(name) = &self.variable
                        && next.length_variables[name] != gap
                    {
                        next.define_length(Some(name), name, gap)?;
                    }
                    next.set_gap(id, gap, self.variable.clone())?;
                }
            }
            Type::Local(Kind::Length | Kind::Overall) => {
                let length = value()?;
                if let Some(key) = &self.variable {
                    if next.length_variables[key] != length {
                        next.define_length(Some(key), key, length)?;
                    }
                    if self.kind == Type::Local(Kind::Length) && rule.variable(m) != Some(key) {
                        next.constrain(id, Constraint::Variable(key.clone()))?;
                    }
                } else {
                    next.constrain(id, Constraint::Length(length))?;
                }
            }
            Type::Local(kind) => {
                if self.kind != rule.kind(m) {
                    next.constrain(id, kind.capture(m, id).ok_or(tr!("pv.conflict"))?)?;
                }
            }
        }
        next.resolve_relations(m)?;
        next.validate_constraints()?;
        Ok(next)
    }

    fn refresh(&mut self, rule: Rule, m: &Model, unit: LengthUnit) {
        self.error = None;
        self.preview = None;
        self.ghost.clear();
        match self.solve(rule, m, unit) {
            Err(message) => self.error = Some(message),
            Ok(next) if next != *m => {
                // Only the affected outlines enter the small dashed overlay.
                // The complete candidate uses the regular retained renderer.
                self.ghost.extend(
                    m.edges
                        .values()
                        .filter_map(|edge| {
                            let original = m.points(edge);
                            (original != next.points(edge)).then_some((edge.id, original))
                        })
                        .take(256),
                );
                self.preview = Some(Arc::new(next));
            }
            _ => {}
        }
    }
}

pub(in crate::app) struct Relationships {
    pub(super) root: u64,
    revision: u64,
    history_position: usize,
    context: Option<u64>,
    unit: LengthUnit,
    rows: Vec<Row>,
    pub(in crate::app) parts: BTreeSet<u64>,
    draft: Option<Draft>,
    hover: Option<usize>,
    connector_hover: Option<usize>,
    links: Vec<Connector>,
    left: bool,
    panel: Rect,
    undo: Option<(&'static str, usize)>,
    overlay: RelationOverlay,
}

impl Relationships {
    fn visible(&self) -> impl Iterator<Item = (usize, &Row)> {
        let (start, count) = self.draft.as_ref().map_or((0, 16), |d| (d.index, 1));
        self.rows.iter().enumerate().skip(start).take(count)
    }

    pub(super) fn endpoints(&self) -> impl Iterator<Item = u64> + '_ {
        self.visible()
            .flat_map(|(_, r)| [Some(r.a), r.b].into_iter().flatten())
    }

    pub(in crate::app) fn highlighted_parts(&self, entities: &renderer::EntityCache) -> [u64; 2] {
        let active = self
            .draft
            .as_ref()
            .map(|d| d.index)
            .or(self.connector_hover)
            .or(self.hover);
        let owner = |id| entities.parent(id).unwrap_or(id);
        if let Some(row) = active.and_then(|i| self.rows.get(i)) {
            [owner(row.a), row.b.map_or(0, owner)]
        } else {
            [owner(self.root), 0]
        }
    }

    fn focus(&mut self, entities: &renderer::EntityCache) {
        let rows = self.draft.as_ref().map_or(self.rows.as_slice(), |d| {
            std::slice::from_ref(&self.rows[d.index])
        });
        self.parts = rows
            .iter()
            .flat_map(|r| [Some(r.a), r.b].into_iter().flatten())
            .map(|id| entities.parent(id).unwrap_or(id))
            .collect();
        self.links.clear();
        self.hover = None;
        self.connector_hover = None;
        self.overlay = Default::default();
    }

    fn back(&mut self, entities: &renderer::EntityCache) -> bool {
        if let Some(d) = &mut self.draft {
            if d.confirm {
                d.confirm = false;
                self.overlay = Default::default();
            } else {
                self.draft = None;
                self.focus(entities);
            }
            true
        } else {
            false
        }
    }

    fn edit(&mut self, index: usize, m: &Model, entities: &renderer::EntityCache) {
        if self.draft.is_some() {
            return;
        }
        self.draft = Some(Draft::new(index, self.rows[index].rule, m, self.unit));
        self.focus(entities);
    }
}

impl BenchUpApp {
    pub(in crate::app) fn relationship_preview(&self) -> Option<&Arc<Model>> {
        self.relationships
            .as_ref()?
            .draft
            .as_ref()
            .filter(|d| !d.confirm)?
            .preview
            .as_ref()
    }

    pub(super) fn open_relationships(&mut self, id: u64, ctx: &egui::Context) {
        let Some(owner) = self.doc.model.entity_in_context(id) else {
            return;
        };
        let revision = self.document_revision(ctx);
        let root_pos = self.constraint_badges.anchors.get(&id).copied();
        let m = &self.doc.model;
        self.entity_cache.update_for_revision(m, revision);
        let mut view = Box::new(Relationships {
            root: id,
            context: m.edit_context,
            revision,
            history_position: self.doc.history.position(),
            unit: self.doc.display.units.length,
            rows: rows(m, id, &self.entity_cache),
            parts: Default::default(),
            draft: None,
            hover: None,
            connector_hover: None,
            links: Vec::new(),
            panel: Rect::NOTHING,
            left: root_pos
                .is_some_and(|p| p.x > self.viewport.center().x + self.viewport.width() * 0.13),
            undo: None,
            overlay: Default::default(),
        });
        if view.rows.is_empty() {
            return;
        }
        view.focus(&self.entity_cache);
        self.selection_click = None;
        self.constraint_point = None;
        self.selected = [owner].into();
        self.picked_part_edge = (id != owner).then_some((owner, id));
        self.relationships = Some(view);
        self.constraint_badges = Default::default();
        ctx.request_repaint();
    }

    fn close_relationships(&mut self) {
        self.relationships = None;
        self.constraint_badges = Default::default();
        self.selected.clear();
        self.picked_part_edge = None;
    }

    pub(in crate::app) fn back_from_relationship(&mut self, ctx: &egui::Context) {
        if !self
            .relationships
            .as_mut()
            .is_some_and(|v| v.back(&self.entity_cache))
        {
            self.close_relationships();
        }
        self.constraint_badges = Default::default();
        ctx.request_repaint();
    }

    pub(in crate::app) fn sync_relationships(&mut self, ctx: &egui::Context) {
        if self.relationships.is_none() {
            return;
        }
        let revision = self.document_revision(ctx);
        let view = self.relationships.as_ref().unwrap();
        if self.main_section != MainSection::Design
            || self.tool != Tool::Select
            || self.history_preview.is_some()
            || self.modeling.is_some()
            || self.paste_preview.is_some()
            || self.pending_relation.is_some()
            || self.screenshot.open
            || !self.doc.display.edges
            || self.project.blocked()
            || self.doc.model.edit_context != view.context
            || view.revision != revision
            || view.history_position != self.doc.history.position()
            || view.unit != self.doc.display.units.length
            || self.selected_relation_edge() != Some(view.root)
        {
            self.relationships = None;
            self.constraint_badges = Default::default();
        }
    }
}

enum Action {
    ToggleVisibility,
    Close,
    Back,
    Edit(usize),
    Apply,
    Remove,
    Undo,
    Refresh,
}

fn link_blue(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(136, 207, 255)
    } else {
        Color32::from_rgb(30, 92, 181)
    }
}

fn marker(p: &egui::Painter, pos: Pos2, reference: bool, colors: &Palette) {
    let ink = if reference {
        Color32::from_rgb(245, 194, 125)
    } else if p.ctx().theme() == egui::Theme::Dark {
        Color32::from_rgb(136, 207, 255)
    } else {
        BLUE
    };
    p.circle_filled(pos, 7., colors.paper);
    p.circle(
        pos,
        4.8,
        if reference { colors.paper } else { ink },
        Stroke::new(2., ink),
    );
}

fn part_name<'a>(m: &'a Model, entities: &renderer::EntityCache, id: u64) -> &'a str {
    entities
        .parent(id)
        .and_then(|p| m.objects.get(&p))
        .map_or(tr!("outliner.edge"), |o| o.name.as_str())
}

fn row_title(rule: Rule, m: &Model) -> String {
    match (rule.kind(m), rule.variable(m)) {
        (Type::Local(_), Some(key)) => key.to_owned(),
        (k, _) => k.label().to_owned(),
    }
}

fn target_name_edge(id: u64) -> String {
    format!("{} #{id}", tr!("outliner.edge"))
}

// The design uses a 414 pt card. Scale the layout together only when
// both inspectors leave a narrow canvas. Keep small type readable.
#[derive(Clone, Copy)]
struct Card {
    origin: Pos2,
    scale: f32,
    ink: Color32,
    secondary: Color32,
    blue: Color32,
    amber: Color32,
    paper: Color32,
    border: Color32,
    row: Color32,
    rule: Color32,
    field: Color32,
    stroke: Color32,
    danger: Color32,
}

impl Card {
    fn new(ui: &egui::Ui, width: f32) -> Self {
        let p = Palette::for_ui(ui);
        let dark = ui.visuals().dark_mode;
        let workshop = dark && Appearance::for_ui(ui).theme == ColorTheme::Workshop;
        let shade = |[r, g, b]: [u8; 3], fallback| {
            if workshop {
                Color32::from_rgb(r, g, b)
            } else {
                fallback
            }
        };
        Self {
            origin: ui.next_widget_position(),
            scale: width / 414.,
            ink: shade([246, 242, 233], p.ink),
            secondary: shade([196, 192, 182], p.muted),
            blue: link_blue(ui),
            amber: if dark {
                Color32::from_rgb(245, 194, 125)
            } else {
                Color32::from_rgb(164, 85, 8)
            },
            paper: shade([47, 46, 42], p.paper),
            border: shade([98, 94, 85], ControlPalette::for_ui(ui).border),
            row: shade([54, 53, 48], p.surface),
            rule: shade([73, 71, 64], p.border),
            field: shade([36, 35, 32], p.canvas),
            stroke: shade([85, 82, 75], ControlPalette::for_ui(ui).hover_border),
            danger: if dark {
                Color32::from_rgb(240, 185, 165)
            } else {
                ui.visuals().error_fg_color
            },
        }
    }
    fn at(self, x: f32, y: f32) -> Pos2 {
        self.origin + egui::vec2(x, y) * self.scale
    }
    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), egui::vec2(w, h) * self.scale)
    }
    fn size(self, n: f32) -> f32 {
        (n * self.scale).max(11.5)
    }
    fn text(self, p: &egui::Painter, x: f32, y: f32, t: &str, z: f32, color: Color32) {
        p.text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            t,
            if color == self.secondary {
                FontId::proportional(self.size(z))
            } else {
                medium(self.size(z))
            },
            color,
        );
    }
    fn right(self, p: &egui::Painter, x: f32, y: f32, t: &str, z: f32, color: Color32) -> f32 {
        p.text(
            self.at(x, y),
            Align2::RIGHT_CENTER,
            t,
            if color == self.secondary {
                FontId::proportional(self.size(z))
            } else {
                medium(self.size(z))
            },
            color,
        )
        .left()
    }
    fn line(self, p: &egui::Painter, y: f32) {
        p.line_segment(
            [self.at(22., y), self.at(392., y)],
            Stroke::new(1., self.rule),
        );
    }
    fn number(self, p: &egui::Painter, x: f32, y: f32, index: usize, r: f32) {
        let center = self.at(x, y);
        p.circle_filled(center, (r * self.scale).max(9.), self.blue);
        p.text(
            center,
            Align2::CENTER_CENTER,
            (index + 1).to_string(),
            semibold(self.size(if index >= 99 { 10. } else { r + 2. })),
            self.paper,
        );
    }
    fn visibility(self, ui: &egui::Ui, shown: bool, heading_end: Option<f32>) -> bool {
        let label = if shown {
            tr!("rel.hide_on_model")
        } else {
            tr!("rel.show_on_model")
        };
        let icon = if shown { "eye" } else { "eye_closed" };
        let p = ui.painter();
        let ink = if shown { self.blue } else { self.secondary };
        let text = p.layout_no_wrap(tr!("rel.on_model").to_owned(), medium(self.size(14.)), ink);
        let right = if heading_end.is_some() {
            self.at(392., 114.)
        } else {
            self.at(358., 30.)
        };
        let height = (32. * self.scale).max(24.);
        let width = text.size().x + height * 1.45;
        let with_text = heading_end.is_some_and(|x| right.x - width > x + 6.);
        let bounds = Rect::from_min_max(
            right - egui::vec2(if with_text { width } else { height }, height * 0.5),
            right + egui::vec2(0., height * 0.5),
        );
        let res = ui
            .interact(
                bounds,
                ui.scope_id().with("relationship_visibility"),
                Sense::click(),
            )
            .accessible_name(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(label);
        let hot = res.hovered() || res.has_focus();
        let fill = if shown {
            self.paper.lerp_to_gamma(self.blue, 0.13)
        } else {
            self.row
        };
        let border = if hot {
            self.blue
        } else if shown {
            self.paper.lerp_to_gamma(self.blue, 0.42)
        } else {
            self.stroke
        };
        p.rect(
            bounds,
            7,
            fill,
            Stroke::new(1., border),
            egui::StrokeKind::Inside,
        );
        let center = bounds.left_center() + egui::vec2(height * 0.5, 0.);
        icons::sized_line_icon(p, center, icon, ink, height * 0.62);
        if with_text {
            p.galley(
                center + egui::vec2(height * 0.59, -text.size().y * 0.5),
                text,
                ink,
            );
        }
        res.clicked()
    }

    fn close(self, ui: &egui::Ui) -> bool {
        let bounds = self.rect(363., 9., 42., 42.);
        let button = ui
            .interact(bounds, ui.scope_id().with("close"), Sense::click())
            .accessible_name(tr!("common.close"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if button.hovered() {
            ui.painter().circle_filled(bounds.center(), 14., self.row);
        }
        let center = bounds.center();
        for sign in [-1., 1.] {
            let offset = egui::vec2(5., 5. * sign) * self.scale;
            ui.painter().line_segment(
                [center - offset, center + offset],
                Stroke::new(1.6, self.secondary),
            );
        }
        button.clicked()
    }
    fn part(self, ui: &egui::Ui, y: f32, name: &str, id: u64, role: &str, reference: bool) {
        let p = ui.painter();
        marker(p, self.at(34., y), reference, &Palette::for_ui(ui));
        let right = self.right(
            p,
            390.,
            y,
            role,
            14.,
            if reference { self.amber } else { self.blue },
        );
        let p = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
            self.at(60., y - 26.),
            egui::pos2(right - 5., self.at(0., y + 26.).y),
        )));
        self.text(&p, 60., y - 9., name, 16., self.ink);
        self.text(&p, 60., y + 13., &target_name_edge(id), 14., self.secondary);
    }
    fn button(
        self,
        ui: &egui::Ui,
        bounds: Rect,
        label: &str,
        fill: Color32,
        fg: Color32,
        enabled: bool,
    ) -> egui::Response {
        let r = ui
            .interact(
                bounds,
                ui.scope_id().with(label),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            )
            .accessible_name(label);
        let hot = enabled && (r.hovered() || r.has_focus());
        let p = ui.painter();
        if fill != Color32::TRANSPARENT || hot {
            let stroke = if fill == self.row {
                Stroke::new(1., self.stroke)
            } else {
                Stroke::NONE
            };
            let normal = if fill == Color32::TRANSPARENT {
                self.paper
            } else {
                fill
            };
            let color = if !enabled {
                normal.lerp_to_gamma(self.paper, 0.48)
            } else if hot {
                normal.lerp_to_gamma(self.ink, 0.1)
            } else {
                normal
            };
            p.rect(bounds, 7, color, stroke, egui::StrokeKind::Inside);
        }
        p.text(
            bounds.center(),
            Align2::CENTER_CENTER,
            label,
            medium(self.size(15.)),
            fg,
        );
        if enabled {
            r.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            r
        }
    }
    fn dropdown(
        self,
        ui: &egui::Ui,
        y: f32,
        label: &str,
        symbol: badges::Symbol,
        id: &str,
    ) -> egui::Response {
        let bounds = self.rect(22., y, 370., 43.);
        let r = ui
            .interact(bounds, ui.scope_id().with(id), Sense::click())
            .accessible_name(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter();
        p.rect(
            bounds,
            7,
            self.field,
            Stroke::new(
                1.,
                if r.hovered() || r.has_focus() {
                    self.blue
                } else {
                    self.stroke
                },
            ),
            egui::StrokeKind::Inside,
        );
        let center = self.at(369., y + 21.);
        let delta = egui::vec2(4., -2.) * self.scale;
        let low = center - egui::vec2(0., delta.y);
        for s in [-1., 1.] {
            p.line_segment(
                [low, center + egui::vec2(delta.x * s, delta.y)],
                Stroke::new(1.6, self.secondary),
            );
        }
        paint_symbol(p, self.at(45., y + 21.), symbol, self.blue);
        let p = p.with_clip_rect(p.clip_rect().intersect(self.rect(67., y, 285., 43.)));
        self.text(&p, 67., y + 21., label, 16., self.ink);
        r
    }
}

fn paint_symbol(p: &egui::Painter, center: Pos2, symbol: badges::Symbol, ink: Color32) {
    let pt = |x, y| center + egui::vec2(x, y);
    let line = |a, b| p.line_segment([a, b], Stroke::new(1.6, ink));
    match symbol {
        badges::Symbol::Link(Distance) => {
            for s in [-1., 1.] {
                line(pt(s * 8., -5.), pt(s * 8., 5.));
                for t in [-1., 1.] {
                    line(pt(s * 5., 0.), pt(s * 2.5, t * 2.5));
                }
            }
            line(pt(-5., 0.), pt(5., 0.));
        }
        badges::Symbol::Link(Parallel) => {
            for s in [-1., 1.] {
                line(
                    pt(-7. + s * 1.5, 3. + s * 3.5),
                    pt(7. + s * 1.5, -3. + s * 3.5),
                );
            }
        }
        badges::Symbol::Link(Perpendicular) => {
            line(pt(-8., 6.), pt(8., 6.));
            line(pt(0., -8.), pt(0., 6.));
            line(pt(0., 1.), pt(5., 1.));
            line(pt(5., 1.), pt(5., 6.));
        }
        _ => symbol.paint(p, center, ink),
    }
}

const VISIBLE_ROWS: usize = 3;

impl Relationships {
    fn overview(
        &mut self,
        ui: &mut egui::Ui,
        m: &Model,
        entities: &renderer::EntityCache,
        display: &benchup_core::DisplaySettings,
        card: Card,
        height: f32,
    ) -> Option<Action> {
        let mut action = None;
        let mut c = card;
        c.origin = ui.next_widget_position();
        let p = ui.painter().clone();
        let count = self.rows.len();
        // Only the list can scroll. Reserve room for the title, visibility
        // control and legend even when the undo banner takes up space.
        let available = height / c.scale;
        let compact = available < 280.;
        let top = if compact { 55. } else { 139. };
        let footer = if count == 0 || available < 144. {
            10.
        } else if compact {
            44.
        } else {
            79.
        };
        let list_height = (count.min(VISIBLE_ROWS) as f32 * 78. - 8.)
            .min(available - top - footer)
            .max(0.);
        let end = top + list_height;
        ui.allocate_space(egui::vec2(414., end + footer) * c.scale);
        if !compact {
            let tile = c.rect(22., 20., 44., 44.);
            p.rect(
                tile,
                10,
                if ui.visuals().dark_mode {
                    Color32::from_rgb(38, 57, 69)
                } else {
                    c.paper.lerp_to_gamma(c.blue, 0.12)
                },
                Stroke::new(1., c.border.lerp_to_gamma(c.blue, 0.25)),
                egui::StrokeKind::Inside,
            );
            let pt = |x, y| tile.center() + egui::vec2(x, y) * c.scale;
            let stroke = Stroke::new(1.6, c.blue);
            p.line(
                vec![
                    pt(0., -11.),
                    pt(10., -5.),
                    pt(10., 6.),
                    pt(0., 11.),
                    pt(-10., 6.),
                    pt(-10., -5.),
                    pt(0., -11.),
                ],
                stroke,
            );
            p.line(vec![pt(-10., -5.), pt(0., 0.), pt(10., -5.)], stroke);
            p.line_segment([pt(0., 0.), pt(0., 11.)], stroke);
            let name = part_name(m, entities, self.root);
            p.with_clip_rect(p.clip_rect().intersect(c.rect(80., 10., 280., 42.)))
                .text(
                    c.at(80., 30.),
                    Align2::LEFT_CENTER,
                    name,
                    semibold(c.size(21.)),
                    c.ink,
                );
            c.text(&p, 80., 54., &target_name_edge(self.root), 15., c.secondary);
            c.line(&p, 84.);
        }
        if c.close(ui) {
            action = Some(Action::Close);
        }
        let heading = if compact {
            Card {
                origin: c.at(0., -84.),
                ..c
            }
        } else {
            c
        };
        let title = p.text(
            heading.at(22., 114.),
            Align2::LEFT_CENTER,
            tr!("rel.relationships"),
            semibold(c.size(16.)),
            c.ink,
        );
        let pill = Rect::from_min_size(
            title.right_center() + egui::vec2(10., -11.) * c.scale,
            egui::vec2(
                if count > 99 {
                    39.
                } else if count > 9 {
                    31.
                } else {
                    25.
                },
                22.,
            ) * c.scale,
        );
        p.rect_filled(pill, 8, c.row.lerp_to_gamma(c.ink, 0.10));
        p.text(
            pill.center(),
            Align2::CENTER_CENTER,
            count.to_string(),
            medium(c.size(13.)),
            c.ink,
        );
        if c.visibility(
            ui,
            display.show_relationships,
            (!compact).then_some(pill.right()),
        ) {
            action = Some(Action::ToggleVisibility);
        }

        let old = self.hover.take();
        if list_height > 0. {
            let bounds = c.rect(0., top, 408., list_height);
            let mut list = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("relationship_rows")
                    .max_rect(bounds),
            );
            list.set_clip_rect(bounds.intersect(ui.clip_rect()));
            list.spacing_mut().item_spacing.y = 8. * c.scale;
            let scroll = &mut list.spacing_mut().scroll;
            scroll.content_margin = egui::Margin::ZERO;
            scroll.floating = true;
            scroll.bar_width = (8. * c.scale).max(6.);
            scroll.floating_width = (5. * c.scale).max(4.);
            scroll.dormant_handle_opacity = 0.70;
            scroll.dormant_background_opacity = 0.14;
            let area = egui::ScrollArea::vertical()
                .id_salt("relationships")
                .max_height(bounds.height())
                .min_scrolled_height(0.)
                .auto_shrink([false, false]);
            area.show_rows(&mut list, 70. * c.scale, count, |ui, visible| {
                let c = Card {
                    origin: ui.next_widget_position(),
                    ..c
                };
                let p = ui.painter().clone();
                for (slot, i) in visible.enumerate() {
                    let row = &self.rows[i];
                    let title = row_title(row.rule, m);
                    let name = part_name(m, entities, row.other);
                    let detail = format!("{} · #{}", name, row.other);
                    let label = format!("{title} · {detail}");
                    let y = slot as f32 * 78.;
                    let r = c.rect(19., y, 376., 70.);
                    let res = ui
                        .interact(
                            r,
                            ui.scope_id().with(("relationship_row", i)),
                            Sense::click(),
                        )
                        .accessible_name(&label)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if res.clicked() {
                        action = Some(Action::Edit(i));
                    }
                    if res.hovered() {
                        self.hover = Some(i);
                    }
                    let active =
                        res.hovered() || res.has_focus() || self.connector_hover == Some(i);
                    let fill = if active {
                        c.paper.lerp_to_gamma(c.blue, 0.12)
                    } else {
                        c.row
                    };
                    p.rect(
                        r,
                        9,
                        fill,
                        Stroke::new(1., if active { c.blue } else { c.rule }),
                        egui::StrokeKind::Inside,
                    );
                    c.number(&p, 44., y + 35., i, 12.);
                    let center = c.at(374., y + 35.);
                    for sign in [-1., 1.] {
                        p.line_segment(
                            [
                                center + egui::vec2(-2., sign * 4.5),
                                center + egui::vec2(2.5, 0.),
                            ],
                            Stroke::new(1.4, c.secondary),
                        );
                    }
                    let limit = if let Some(n) = row.rule.length(m) {
                        c.right(
                            &p,
                            353.,
                            y + 35.,
                            &display.units.format_length(n),
                            16.,
                            c.blue,
                        )
                    } else {
                        paint_symbol(&p, c.at(342., y + 35.), row.rule.kind(m).symbol(), c.blue);
                        c.at(330., y).x
                    };
                    let p = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
                        r.min,
                        egui::pos2(limit - 6., r.bottom()),
                    )));
                    c.text(&p, 70., y + 23., &title, 16., c.ink);
                    c.text(&p, 70., y + 46., name, 15., c.secondary);
                    res.on_hover_text(label);
                }
            });
        }
        if old != self.hover {
            ui.ctx().request_repaint();
        }
        if footer > 10. {
            let legend_y = end + if compact { 22. } else { 41. };
            let colors = Palette::for_ui(ui);
            let mate = self.rows.iter().any(|r| matches!(r.rule, Rule::Mate(_)));
            for (x, reference, label) in [
                (29., false, tr!("rel.constrained_edge")),
                (
                    233.,
                    true,
                    if mate {
                        tr!("rel.reference_edge")
                    } else {
                        tr!("rel.driver")
                    },
                ),
            ] {
                marker(&p, c.at(x, legend_y), reference, &colors);
                c.text(&p, x + 17., legend_y, label, 14., c.secondary);
            }
        }
        action
    }

    fn undo_banner(ui: &mut egui::Ui, width: f32, message: &str) -> bool {
        let mut c = Card::new(ui, width);
        let (r, _) = ui.allocate_exact_size(egui::vec2(width, 54. * c.scale), Sense::hover());
        c.origin = r.min;
        let p = ui.painter();
        let (fill, border, check) = if ui.visuals().dark_mode {
            (
                Color32::from_rgb(41, 57, 51),
                Color32::from_rgb(79, 114, 102),
                Color32::from_rgb(149, 225, 186),
            )
        } else {
            let green = Color32::from_rgb(28, 116, 76);
            (
                c.paper.lerp_to_gamma(green, 0.06),
                c.paper.lerp_to_gamma(green, 0.42),
                green,
            )
        };
        p.rect(
            r,
            9,
            fill,
            Stroke::new(1., border),
            egui::StrokeKind::Inside,
        );
        p.line(
            vec![c.at(22., 27.), c.at(27., 32.), c.at(36., 22.)],
            Stroke::new(2., check),
        );
        c.text(
            &p.with_clip_rect(p.clip_rect().intersect(c.rect(48., 0., 256., 54.))),
            49.,
            27.,
            message,
            15.,
            c.ink,
        );
        c.button(
            ui,
            c.rect(307., 6., 98., 42.),
            tr!("common.undo"),
            Color32::TRANSPARENT,
            c.blue,
            true,
        )
        .clicked()
    }

    fn editor(
        &mut self,
        ui: &mut egui::Ui,
        m: &Model,
        entities: &renderer::EntityCache,
        display: &benchup_core::DisplaySettings,
        allowed: bool,
        mut c: Card,
    ) -> Option<Action> {
        let units = display.units;
        c.origin = ui.next_widget_position();
        let p = ui.painter().clone();
        let d = self.draft.as_mut()?;
        let row = &self.rows[d.index];
        let rule = row.rule;
        let mut action = None;
        if c.close(ui) {
            action = Some(Action::Close);
        }
        if c.visibility(ui, display.show_relationships, None) {
            action = Some(Action::ToggleVisibility);
        }
        let back = ui
            .interact(
                c.rect(12., 9., 250., 43.),
                ui.scope_id().with("back"),
                Sense::click(),
            )
            .accessible_name(tr!("rel.relationships"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if back.clicked() {
            action = Some(Action::Back);
        }
        p.line(
            vec![c.at(30., 25.), c.at(25., 30.), c.at(30., 35.)],
            Stroke::new(1.6, c.blue),
        );
        c.text(&p, 42., 30., tr!("rel.relationships"), 15., c.blue);
        c.number(&p, 35., 80., d.index, 13.);
        p.text(
            c.at(61., 80.),
            Align2::LEFT_CENTER,
            if d.confirm {
                d.kind.label()
            } else {
                tr!("rel.edit")
            },
            semibold(c.size(23.)),
            c.ink,
        );
        if row.b.is_some() {
            for i in 0..7 {
                let y = 142. + 7. * i as f32;
                p.line_segment(
                    [c.at(34., y), c.at(34., y + 3.)],
                    Stroke::new(1.5, c.secondary.gamma_multiply(0.65)),
                );
            }
        }
        c.part(
            ui,
            133.,
            part_name(m, entities, row.a),
            row.a,
            tr!("rel.constrained"),
            false,
        );
        if let Some(b) = row.b {
            let role = match rule {
                Rule::Mate(_) => tr!("rel.anchor"),
                Rule::Local(_) => tr!("rel.driver"),
            };
            c.part(ui, 197., part_name(m, entities, b), b, role, true);
        }
        let mut shift = if row.b.is_some() { 0. } else { -64. };
        c.line(&p, 235. + shift);
        let mut changed = false;
        let mut enter = false;
        if d.confirm {
            p.text(
                c.at(22., 275. + shift),
                Align2::LEFT_CENTER,
                tr!("rel.confirm"),
                semibold(c.size(21.)),
                c.ink,
            );
            let hint = if matches!(rule, Rule::Local(_))
                && self.rows.iter().filter(|r| r.rule == rule).count() > 1
            {
                tr!("rel.remove_shared")
            } else {
                tr!("rel.remove_hint")
            };
            p.galley(
                c.at(22., 309. + shift),
                p.layout(
                    hint.into(),
                    FontId::proportional(c.size(16.)),
                    c.secondary,
                    370. * c.scale,
                ),
                c.secondary,
            );
        } else {
            let old = d.kind;
            let fixed = matches!(old, Type::Local(Kind::Overall | Kind::EqualSpacing));
            c.text(&p, 22., 264. + shift, tr!("rel.type"), 14., c.secondary);
            if fixed {
                paint_symbol(&p, c.at(35., 300. + shift), old.symbol(), c.blue);
                c.text(&p, 56., 300. + shift, old.label(), 16., c.ink);
            } else {
                let r = c.dropdown(ui, 280. + shift, old.label(), old.symbol(), "type");
                crate::menu::popup(&r).width(r.rect.width()).show(|ui| {
                    ui.add_enabled_ui(allowed, |ui| {
                        match rule {
                            Rule::Mate(_) => {
                                for k in RELATIONS {
                                    if ui
                                        .selectable_value(
                                            &mut d.kind,
                                            Type::Mate(k),
                                            relation_label(k),
                                        )
                                        .on_hover_text(relation_hint(k))
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            }
                            Rule::Local(id) => {
                                for &k in Kind::choices(m, id) {
                                    if ui
                                        .selectable_value(&mut d.kind, Type::Local(k), k.label())
                                        .on_hover_text(k.hint())
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            }
                        }
                        if matches!(old, Type::Mate(Coincident | Parallel | Distance)) {
                            ui.separator();
                            if ui.selectable_label(d.reverse, tr!("rel.reverse")).clicked() {
                                d.reverse = !d.reverse;
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                });
            }
            if old != d.kind {
                changed = true;
                d.reverse = false;
                d.variable = rule.variable(m).map(str::to_owned);
                let mut n = m.edge_length(&m.edges[&rule.id()]);
                if d.kind == rule.kind(m) {
                    n = rule.length(m).unwrap_or(n);
                } else if d.kind == Type::Mate(Distance) {
                    let center = |id| {
                        let (a, b) = m.points(&m.edges[&id]);
                        (a + b) * 0.5
                    };
                    let reference = m.relations[&rule.id()].reference;
                    let (a, b) = m.points(&m.edges[&reference]);
                    n = (center(rule.id()) - center(reference))
                        .cross((a - b).normalize())
                        .length();
                    if n < 1e-7 {
                        n = 0.01;
                    }
                }
                d.text = length_text(n / self.unit.factor());
            }
            if d.kind.dimensional() {
                if !fixed && !m.length_variables.is_empty() {
                    let old = d.variable.clone();
                    let r = c.dropdown(
                        ui,
                        337. + shift,
                        d.variable.as_deref().unwrap_or(tr!("pv.local")),
                        badges::Symbol::Variable,
                        "variable",
                    );
                    crate::menu::popup(&r).width(r.rect.width()).show(|ui| {
                        ui.add_enabled_ui(allowed, |ui| {
                            if ui
                                .selectable_value(&mut d.variable, None, tr!("pv.local"))
                                .clicked()
                            {
                                ui.close();
                            }
                            for name in m.length_variables.keys() {
                                if ui
                                    .selectable_value(&mut d.variable, Some(name.clone()), name)
                                    .clicked()
                                {
                                    ui.close();
                                }
                            }
                        });
                    });
                    shift += 57.;
                    if old != d.variable {
                        changed = true;
                        if let Some(name) = &d.variable {
                            d.text = length_text(m.length_variables[name] / self.unit.factor());
                        }
                    }
                }
                let label = d.variable.as_deref().unwrap_or(d.kind.label());
                let field = c.rect(22., 369. + shift, 370., 45.);
                p.rect_filled(field, 7, c.field);
                let input = c.rect(37., 369. + shift, 294., 45.);
                let r = ui
                    .place(
                        input,
                        egui::TextEdit::singleline(&mut d.text)
                            .interactive(allowed)
                            .font(medium(c.size(18.)))
                            .text_color(c.ink)
                            .align(Align2::LEFT_CENTER)
                            .frame(egui::Frame::NONE)
                            .margin(0)
                            .min_size(input.size())
                            .desired_width(input.width()),
                    )
                    .accessible_name(format!("{label} ({})", self.unit.symbol()));
                changed |= r.changed();
                enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if allowed
                    && ui
                        .interact(
                            c.rect(331., 369. + shift, 61., 45.),
                            ui.scope_id().with("unit"),
                            Sense::click(),
                        )
                        .clicked()
                {
                    r.request_focus();
                }
                p.rect_stroke(
                    field,
                    7,
                    if r.has_focus() {
                        Stroke::new(1.7, c.blue)
                    } else {
                        Stroke::new(1.1, c.stroke.lerp_to_gamma(c.ink, 0.18))
                    },
                    egui::StrokeKind::Inside,
                );
                c.right(&p, 375., 391. + shift, self.unit.symbol(), 15., c.secondary);
                let mut limit = field.right();
                if let Some(before) = rule.length(m)
                    && let Ok(n) = precision::positive_length(&d.text, self.unit)
                {
                    let diff = n - before;
                    if diff.abs() > 1e-8 {
                        limit = c.right(
                            &p,
                            392.,
                            352. + shift,
                            &format!(
                                "{}   {}{}",
                                tr!("rel.preview"),
                                if diff < 0. { "−" } else { "+" },
                                units.format_length(diff.abs())
                            ),
                            14.,
                            c.blue,
                        ) - 6.;
                    }
                }
                let title = c.rect(22., 337. + shift, 370., 30.);
                let mut clip = title;
                clip.max.x = limit;
                c.text(
                    &p.with_clip_rect(p.clip_rect().intersect(clip)),
                    22.,
                    352. + shift,
                    label,
                    14.,
                    c.secondary,
                );
                if d.variable.is_some() {
                    let hint = if fixed {
                        tr!("pv.overall_hint")
                    } else {
                        tr!("pv.shared_hint")
                    };
                    let g = p.layout(
                        hint.into(),
                        FontId::proportional(c.size(14.)),
                        c.secondary,
                        370. * c.scale,
                    );
                    let h = g.size().y;
                    p.galley(c.at(22., 427. + shift), g, c.secondary);
                    shift += 13. + h / c.scale;
                }
            } else {
                let hint = match d.kind {
                    Type::Local(k) => k.hint(),
                    Type::Mate(k) => relation_hint(k),
                };
                let g = p.layout(
                    hint.into(),
                    FontId::proportional(c.size(15.)),
                    c.secondary,
                    370. * c.scale,
                );
                let h = g.size().y;
                p.galley(c.at(22., 349. + shift), g, c.secondary);
                shift += (h / c.scale - 72.).max(0.);
            }
            if changed {
                d.refresh(rule, m, self.unit);
                action = Some(Action::Refresh);
            }
            if let Some(message) = d.error {
                let g = p.layout(
                    message.into(),
                    FontId::proportional(c.size(14.)),
                    c.danger,
                    370. * c.scale,
                );
                let h = g.size().y;
                p.galley(c.at(22., 427. + shift), g, c.danger);
                shift += 13. + h / c.scale;
            }
        }
        let mut y = 455. + shift;
        c.line(&p, 438. + shift);
        let width = |t: &str| {
            (p.layout_no_wrap(t.to_owned(), medium(c.size(15.)), c.ink)
                .size()
                .x
                / c.scale
                + 24.)
                .max(91.)
        };
        let confirm = d.confirm;
        let cancel = tr!("common.cancel");
        let apply = if d.confirm {
            tr!("rel.unlink")
        } else {
            tr!("common.apply")
        };
        let right = 392. - width(cancel);
        let left = right - 10. - width(apply);
        if !d.confirm {
            let unlink = tr!("rel.unlink");
            if c.button(
                ui,
                c.rect(12., y, width(unlink), 40.),
                unlink,
                Color32::TRANSPARENT,
                c.danger,
                allowed,
            )
            .accessible_name(tr!("pv.unlink"))
            .clicked()
                && allowed
            {
                d.confirm = true;
                action = Some(Action::Refresh);
            }
            if left < width(unlink) + 18. {
                y += 46.;
                shift += 46.;
            }
        }
        let enabled = allowed && (d.preview.is_some() || d.confirm);

        let button = c.button(
            ui,
            c.rect(left, y, width(apply), 40.),
            apply,
            if confirm { c.danger } else { c.blue },
            c.paper,
            enabled,
        );
        let button = if confirm {
            button.accessible_name(tr!("pv.unlink"))
        } else {
            button
        };
        if (button.clicked() || enter) && enabled {
            action = Some(if confirm {
                Action::Remove
            } else {
                Action::Apply
            });
        }
        if c.button(
            ui,
            c.rect(right, y, width(cancel), 40.),
            cancel,
            c.row,
            c.ink,
            true,
        )
        .clicked()
        {
            action = Some(Action::Back);
        }
        ui.allocate_space(egui::vec2(414., 512. + shift) * c.scale);
        action
    }
}
impl BenchUpApp {
    pub(in crate::app) fn relationship_card(&mut self, ui: &egui::Ui, mut area: Rect) {
        let ctx = ui.ctx();
        if area.width() < 190. || area.height() < 90. || self.viewport_menu_open(ctx) {
            return;
        }
        let allowed = self.shared_edit_allowed(ctx);
        let compass = self.compass_center();
        let view = self.relationships.as_mut().unwrap();
        let width = area.width().min((area.width() * 0.36).clamp(275., 414.));
        let card = Card::new(ui, width);
        let side_gap = ((area.width() - 1100.) * 0.22).clamp(0., 56.);
        if !view.left
            && let Some(c) = compass
        {
            area.max.y = area.max.y.min(c.y - COMPASS_RADIUS - 5.);
        }
        let layer = selection_toolbar::layer_id();
        let x = if view.left {
            area.left() + side_gap
        } else {
            area.right() - width - side_gap
        };
        let estimated = if view.draft.is_some() {
            512.
        } else {
            210. + 78. * (view.rows.len().min(VISIBLE_ROWS) as f32)
        };
        let y = area.top() + ((area.height() - estimated * card.scale) * 0.5).max(0.);
        let mut action = None;
        let result = egui::Area::new(layer.id)
            .order(layer.order)
            .fixed_pos(egui::pos2(x, y))
            .constrain_to(area)
            .default_width(width)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                let banner = view.undo.filter(|_| view.draft.is_none());
                let height = (area.height()
                    - 3.
                    - if banner.is_some() {
                        72. * card.scale
                    } else {
                        0.
                    })
                .max(60.);
                ui.spacing_mut().item_spacing.y = 18. * card.scale;
                egui::Frame::popup(ui.style())
                    .corner_radius((15. * card.scale) as u8)
                    .fill(card.paper)
                    .stroke(Stroke::new(1.2, card.border))
                    .inner_margin(0)
                    .show(ui, |ui| {
                        ui.set_width(width - 2.4);
                        let card = Card::new(ui, width - 2.4);
                        // Area remembers the shorter overview. Let the editor grow to
                        // the viewport before resorting to a scrollbar.
                        ui.set_max_height(height);
                        controls::controls(ui);
                        ui.push_id((view.root, view.draft.as_ref().map(|d| d.index)), |ui| {
                            action = if view.draft.is_some() {
                                // A short window can still need scrolling in the separate editor.
                                egui::ScrollArea::vertical()
                                    .id_salt("relationship_editor")
                                    .max_height(height)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        view.editor(
                                            ui,
                                            &self.doc.model,
                                            &self.entity_cache,
                                            &self.doc.display,
                                            allowed,
                                            card,
                                        )
                                    })
                                    .inner
                            } else {
                                view.overview(
                                    ui,
                                    &self.doc.model,
                                    &self.entity_cache,
                                    &self.doc.display,
                                    card,
                                    height,
                                )
                            };
                        });
                    });
                if let Some((msg, _)) = banner
                    && Relationships::undo_banner(ui, width, msg)
                {
                    action = Some(Action::Undo);
                }
            });
        if view.panel != result.response.rect {
            view.panel = result.response.rect;
            ctx.request_repaint();
        }
        let Some(action) = action else { return };
        let root = view.root;
        match action {
            Action::ToggleVisibility => {
                self.doc.display.show_relationships = !self.doc.display.show_relationships;
                view.links.clear();
                view.connector_hover = None;
                view.overlay = Default::default();
            }
            Action::Close => self.close_relationships(),
            Action::Back => self.back_from_relationship(ctx),
            Action::Edit(i) => view.edit(i, &self.doc.model, &self.entity_cache),
            Action::Refresh => {
                view.overlay = Default::default();
            }
            Action::Undo => {
                if view
                    .undo
                    .is_some_and(|(_, pos)| pos == self.doc.history.position())
                {
                    self.undo(ctx, false);
                    self.open_relationships(root, ctx);
                }
            }
            Action::Apply | Action::Remove => {
                let draft = view.draft.as_mut().unwrap();
                let row = &view.rows[draft.index];
                let rule = row.rule;
                let (label, message) = if matches!(action, Action::Apply) {
                    (tr!("pv.assign"), tr!("rel.updated"))
                } else {
                    (tr!("pv.unlink"), tr!("rel.removed"))
                };
                let candidate = if matches!(action, Action::Apply) {
                    Arc::unwrap_or_clone(draft.preview.take().unwrap())
                } else {
                    let mut next = self.doc.model.clone();
                    match rule {
                        Rule::Mate(id) => {
                            next.relations.remove(&id);
                        }
                        Rule::Local(id) => {
                            next.constraints.remove(&id);
                        }
                    }
                    next
                };
                let before = std::mem::replace(&mut self.doc.model, candidate);
                if self.commit_changed_edit(label, before, ctx) {
                    let revision = self.document_revision(ctx);
                    self.entity_cache
                        .update_for_revision(&self.doc.model, revision);
                    let view = self.relationships.as_mut().unwrap();
                    view.draft = None;
                    view.revision = revision;
                    view.history_position = self.doc.history.position();
                    view.rows = rows(&self.doc.model, root, &self.entity_cache);
                    view.undo = Some((message, self.doc.history.position()));
                    view.focus(&self.entity_cache);
                    if view.rows.is_empty() {
                        view.parts
                            .insert(self.entity_cache.parent(root).unwrap_or(root));
                    }
                }
            }
        }
        self.constraint_badges = Default::default();
        ctx.request_repaint();
    }
}

// A bounded set of screen-space labels needs CPU layout and exact pointer
// targets. Long lists and fully occluded endpoints remain in the popover.
struct Connector {
    index: usize,
    a: Pos2,
    b: Option<Pos2>,
    rect: Rect,
    elbow: Option<Pos2>,
    title: String,
    kind: Type,
}

impl Connector {
    fn segments(&self) -> impl Iterator<Item = (Pos2, Pos2)> {
        let joint = self.elbow.unwrap_or_else(|| self.rect.center());
        [Some(self.a), self.b]
            .into_iter()
            .flatten()
            .map(move |end| (end, joint))
    }

    fn distance(&self, pos: Pos2) -> f32 {
        if self.rect.contains(pos) {
            return 0.;
        }
        self.segments()
            .map(|(end, center)| {
                let v = end - center;
                let t = ((pos - center).dot(v) / v.length_sq().max(1.)).clamp(0., 1.);
                (center + v * t).distance(pos)
            })
            .fold(f32::INFINITY, f32::min)
    }
}

impl Relationships {
    pub(super) fn hit(&self, pos: Pos2) -> Option<usize> {
        if self.panel.contains(pos) {
            return None;
        }
        self.links
            .iter()
            .find(|l| l.rect.contains(pos))
            .or_else(|| {
                self.links
                    .iter()
                    .filter(|l| l.distance(pos) < 7.)
                    .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
            })
            .map(|l| l.index)
    }

    fn connectors(
        &self,
        p: &egui::Painter,
        area: Rect,
        badges: &Badges,
        m: &Model,
        units: UnitSettings,
        compass: Option<Pos2>,
    ) -> Vec<Connector> {
        let mut links: Vec<Connector> = Vec::new();
        for (i, row) in self.visible() {
            let Some(mut a) = badges.anchors.get(&row.a).copied() else {
                continue;
            };
            let mut b = row.b.and_then(|id| badges.anchors.get(&id).copied());
            if row.b.is_some() && b.is_none() {
                continue;
            }
            let kind = row.rule.kind(m);
            let title = row
                .rule
                .length(m)
                .map_or_else(|| kind.label().to_owned(), |n| units.format_length(n));
            let width = p
                .layout_no_wrap(title.clone(), medium(15.), Color32::WHITE)
                .size()
                .x
                + 80.;
            // Separate shared dimensions along the same run. Use a square
            // leader for an upright and shelf when their projections allow it.
            let mut elbow = None;
            if let (Some(id), Some(end)) = (row.b, b.as_mut())
                && let (Some(first), Some(second)) =
                    (badges.branches.get(&row.a), badges.branches.get(&id))
            {
                if kind == Type::Mate(Parallel) && self.rows.len() > 1 {
                    a = first[1];
                    *end = second[1];
                } else if kind == Type::Mate(Perpendicular) {
                    let horizontal = |pts: &[Pos2; 3]| {
                        let v = pts[2] - pts[0];
                        if v.x.abs() > 2. * v.y.abs() {
                            Some(true)
                        } else if v.y.abs() > 2. * v.x.abs() {
                            Some(false)
                        } else {
                            None
                        }
                    };
                    if let (Some(h1), Some(h2)) = (horizontal(first), horizontal(second))
                        && h1 != h2
                    {
                        let (shelf, upright) = if h1 { (first, second) } else { (second, first) };
                        let side = upright[1];
                        let near = if shelf[0].distance(side) < shelf[2].distance(side) {
                            shelf[0]
                        } else {
                            shelf[2]
                        };
                        if (near.y - side.y).abs() > 65. {
                            elbow = Some(egui::pos2(near.x, side.y));
                            (a, *end) = if h1 { (near, side) } else { (side, near) };
                        }
                    }
                }
            }
            let center = if let (Some(joint), Some(end)) = (elbow, b) {
                joint.lerp(if a.x == joint.x { a } else { end }, 0.5)
            } else {
                b.map_or(a, |b| a.lerp(b, 0.5))
            };
            let mut placed = None;
            // Prefer the line midpoint. Offset the label and bend the leader
            // for coincident edges and congested runs of shared dimensions.
            for y in [0., -32., 32., -72., 72., -112., 112.] {
                for x in [0., width * 0.75, -width * 0.75] {
                    let size = egui::vec2(width, 38.);
                    let limits = area.shrink2(size * 0.5);
                    if limits.is_negative() {
                        continue;
                    }
                    let r = Rect::from_center_size(limits.clamp(center + egui::vec2(x, y)), size);
                    let padded = r.expand(7.);
                    if padded.contains(a)
                        || b.is_some_and(|b| padded.contains(b))
                        || padded.intersects(self.panel)
                        || badges
                            .obstacles()
                            .iter()
                            .any(|other| padded.intersects(*other))
                        || links.iter().any(|l| padded.intersects(l.rect))
                        || compass.is_some_and(|pt| padded.distance_to_pos(pt) < COMPASS_RADIUS)
                    {
                        continue;
                    }
                    placed = Some(r);
                    break;
                }
                if placed.is_some() {
                    break;
                }
            }
            if let Some(rect) = placed {
                links.push(Connector {
                    index: i,
                    a,
                    b,
                    rect,
                    elbow: elbow.filter(|_| rect.contains(center)),
                    title,
                    kind,
                });
            }
        }
        links
    }

    fn paint_edges(
        &mut self,
        p: &egui::Painter,
        rect: Rect,
        camera: &Camera,
        m: &Model,
        display: &benchup_core::DisplaySettings,
        badges: &Badges,
        entities: &renderer::EntityCache,
        active: Option<usize>,
        dark: bool,
    ) {
        let row = active.and_then(|i| self.rows.get(i));
        let ids = row.map_or([Some(self.root), None], |r| [Some(r.a), r.b]);
        let segments = ids.map(|id| {
            let id = id?;
            badges.anchors.get(&id)?;
            let (a, b) = m.points(m.edges.get(&id)?);
            display.section_segment(a, b)
        });
        let scale = p.ctx().pixels_per_point();
        let size = dv(rect.size());
        let key = (camera.clone(), size, scale, segments);
        let overlay = &mut self.overlay;
        if overlay.key.as_ref() == Some(&key) && overlay.cache.repaint_overlay(p, rect, camera) {
            return;
        }
        let mut mesh = renderer::Mesh::cached(camera, size, &mut overlay.cache);
        mesh.set_pixels_per_point(scale);
        if let Some(d) = &self.draft
            && !d.confirm
        {
            for &(edge, (a, b)) in &d.ghost {
                if entities.get(edge).displayed(display)
                    && let Some((a, b)) = display.section_segment(a, b)
                {
                    mesh.overlay_line(
                        a,
                        b,
                        1.6,
                        if dark {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(49, 72, 105)
                        },
                        true,
                    );
                }
            }
        }
        let ink = if dark {
            [
                Color32::from_rgb(136, 207, 255),
                Color32::from_rgb(245, 194, 125),
            ]
        } else {
            [
                Color32::from_rgb(30, 92, 181),
                Color32::from_rgb(164, 85, 8),
            ]
        };
        for (segment, color) in segments.into_iter().zip(ink) {
            if let Some((a, b)) = segment {
                mesh.overlay_line(
                    a,
                    b,
                    6.,
                    if dark {
                        Color32::from_rgb(33, 33, 37)
                    } else {
                        Color32::WHITE
                    },
                    false,
                );
                mesh.overlay_line(a, b, 3.8, color, false);
            }
        }
        mesh.paint_cached(p, rect, &mut overlay.cache);
        overlay.key = Some(key);
    }
}

impl BenchUpApp {
    pub(super) fn paint_relationships(&mut self, ui: &egui::Ui, rect: Rect, moving: bool) {
        let interactive =
            !moving && !self.navigating() && self.gesture.is_none() && ui.is_enabled();
        let compass = self.compass_center();
        let preview = self.relationship_preview().cloned();
        let m = preview.as_deref().unwrap_or(&self.doc.model);
        let view = self.relationships.as_mut().unwrap();
        let badges = &self.constraint_badges;
        let p = ui.painter().with_clip_rect(rect);
        let colors = Palette::for_ui(ui);
        let dark = ui.visuals().dark_mode;
        let blue = link_blue(ui);
        let card = Card::new(ui, 414.);
        let Some(area) = badges.area() else {
            view.links.clear();
            return;
        };
        if self.doc.display.show_relationships {
            view.links = view.connectors(&p, area, badges, m, self.doc.display.units, compass);
        } else {
            view.links.clear();
        }
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|_| interactive && ui.rect_contains_pointer(rect));
        let hit = pointer.and_then(|pos| view.hit(pos));
        if view.connector_hover != hit {
            view.connector_hover = hit;
            ui.ctx().request_repaint();
        }
        let active = view
            .draft
            .as_ref()
            .map(|d| d.index)
            .or(hit)
            .or(view.hover)
            .filter(|_| self.doc.display.show_relationships);
        view.paint_edges(
            &p,
            rect,
            &self.doc.camera,
            m,
            &self.doc.display,
            badges,
            &self.entity_cache,
            active,
            dark,
        );
        let mut click = None;
        for l in &view.links {
            let width = if active == Some(l.index) { 2. } else { 1.8 };
            for (end, center) in l.segments() {
                p.line_segment(
                    [end, center],
                    Stroke::new(width + 1.7, colors.paper.gamma_multiply(0.85)),
                );
                if l.kind == Type::Mate(Distance) && center.distance(end) > 42. {
                    let dir = (center - end).normalized();
                    for k in [-1., 1.] {
                        p.line_segment(
                            [end + dir * 9., end + dir * 16. + dir.rot90() * k * 5.],
                            Stroke::new(2., blue),
                        );
                    }
                }
                p.line_segment(
                    [end, center],
                    Stroke::new(
                        width,
                        if dark {
                            Color32::from_rgb(148, 199, 236)
                        } else {
                            blue
                        },
                    ),
                );
            }
        }
        // Paint shared endpoints last so one branch never hides another.
        for l in &view.links {
            if let Some(b) = l.b {
                marker(&p, b, true, &colors);
            }
        }
        for l in &view.links {
            if view
                .links
                .iter()
                .any(|other| other.b.is_some_and(|b| b.distance(l.a) < 5.))
            {
                p.circle_filled(l.a, 2.8, blue);
            } else {
                marker(&p, l.a, false, &colors);
            }
        }
        for l in &view.links {
            let rect = l.rect;
            let hot = active == Some(l.index);
            p.rect_filled(
                rect.translate(egui::vec2(0., 3.)),
                10,
                Color32::from_black_alpha(45),
            );
            let fill = if dark {
                if hot {
                    Color32::from_rgb(35, 55, 69)
                } else {
                    Color32::from_rgb(41, 44, 45)
                }
            } else if hot {
                colors.paper.lerp_to_gamma(blue, 0.10)
            } else {
                colors.paper
            };
            let stroke = if hot {
                blue
            } else if dark {
                Color32::from_rgb(121, 145, 158)
            } else {
                colors.border.lerp_to_gamma(blue, 0.6)
            };
            p.rect(
                rect,
                10,
                fill,
                Stroke::new(1.35, stroke),
                egui::StrokeKind::Inside,
            );
            let left = rect.left_center();
            Card {
                origin: left,
                ..card
            }
            .number(&p, 18., 0., l.index, 11.);
            paint_symbol(&p, left + egui::vec2(45., 0.), l.kind.symbol(), blue);
            p.text(
                left + egui::vec2(62., 0.),
                Align2::LEFT_CENTER,
                &l.title,
                medium(15.),
                card.ink,
            );
            if interactive && view.draft.is_none() {
                let res = ui
                    .interact(
                        rect,
                        ui.scope_id().with(("constraint_link", view.root, l.index)),
                        Sense::click(),
                    )
                    .accessible_name(format!("{} · {}", l.index + 1, l.title));
                if res.clicked() {
                    click = Some(l.index);
                }
            }
        }
        if view.draft.is_none()
            && let Some(i) = hit
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if ui.input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .press_origin()
                        .is_none_or(|pos| view.hit(pos) == Some(i))
            }) {
                click = Some(i);
            }
        }
        // A single dimension delta belongs to the moving edge. Show it
        // between the ghost and the preview when there is room on screen.
        if let Some(d) = &view.draft
            && !d.confirm
            && d.kind == Type::Mate(Distance)
            && let Some(preview) = d.preview.as_deref()
            && let row = &view.rows[d.index]
            && let Some(before) = row.rule.length(&self.doc.model)
            && let Some(after) = row.rule.length(preview)
            && (after - before).abs() > 1e-8
            && badges.anchors.contains_key(&row.a)
        {
            let cam = self.doc.camera.view(dv(rect.size()));
            let project = |model: &Model| {
                let (a, b) = model.points(&model.edges[&row.a]);
                let (a, b) = self.doc.display.section_segment(a, b)?;
                let (a, b) = cam.segment(a, b)?;
                let (left, right) = if a.x < b.x { (a, b) } else { (b, a) };
                Some(rect.min + pv(left.lerp(right, 0.16)))
            };
            if let (Some(start), Some(end)) = (project(&self.doc.model), project(preview))
                && start.distance(end) > 12.
            {
                let text = format!(
                    "{}{}",
                    if after > before { "+" } else { "−" },
                    self.doc.display.units.format_length((after - before).abs())
                );
                let g = p.layout_no_wrap(text, medium(14.), blue);
                let size = g.size() + egui::vec2(22., 14.);
                let mid = start.lerp(end, 0.5);
                for sign in [1., -1.] {
                    let label = Rect::from_center_size(
                        mid + egui::vec2(sign * (size.x / 2. + 10.), 0.),
                        size,
                    );
                    if !area.contains_rect(label)
                        || view.panel.intersects(label)
                        || view.links.iter().any(|l| label.intersects(l.rect))
                        || badges.obstacles().iter().any(|r| r.intersects(label))
                    {
                        continue;
                    }
                    let dir = (end - start).normalized();
                    let tip = end - dir * 4.;
                    let stroke = Stroke::new(2., blue);
                    p.line_segment([start, tip], stroke);
                    for s in [-1., 1.] {
                        p.line_segment([tip, tip - dir * 6. + dir.rot90() * s * 5.], stroke);
                    }
                    p.rect_filled(
                        label,
                        7,
                        if dark {
                            Color32::from_rgb(33, 53, 66)
                        } else {
                            card.paper
                        },
                    );
                    p.galley(label.center() - g.size() / 2., g, blue);
                    break;
                }
            }
        }
        let mut back = false;
        if let (Some(&bounds), Some(anchor)) = (badges.obstacles().first(), badges.active_anchor())
        {
            p.line_segment([anchor, bounds.center()], Stroke::new(1.4, blue));
            p.rect_filled(
                bounds.translate(egui::vec2(0., 3.)),
                9,
                Color32::from_black_alpha(45),
            );
            p.rect_filled(bounds, 9, blue);
            p.text(
                bounds.center(),
                Align2::CENTER_CENTER,
                "fx",
                medium(18.),
                card.paper,
            );
            if interactive {
                back = ui
                    .interact(
                        bounds,
                        ui.scope_id().with(("active_badge", view.root)),
                        Sense::click(),
                    )
                    .accessible_name(tr!("rel.relationships"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked();
            }
        }
        if back {
            self.back_from_relationship(ui.ctx());
        } else if let Some(index) = click {
            view.edit(index, &self.doc.model, &self.entity_cache);
            self.constraint_badges = Default::default();
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bent_leader_hits_both_segments_but_not_the_diagonal() {
        let link = Connector {
            index: 0,
            a: egui::pos2(160., 0.),
            b: Some(egui::pos2(0., 120.)),
            rect: Rect::from_center_size(egui::pos2(160., 60.), egui::vec2(130., 38.)),
            elbow: Some(egui::pos2(160., 120.)),
            title: String::new(),
            kind: Type::Mate(Perpendicular),
        };
        assert!(link.distance(egui::pos2(161., 25.)) < 2.);
        assert!(link.distance(egui::pos2(45., 119.)) < 2.);
        assert!(link.distance(egui::pos2(80., 60.)) > 7.);
    }

    #[test]
    fn relationship_rows_show_shelf_intervals_and_overall_driver_preview() {
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup"))
                .unwrap();
        let m = &doc.model;
        let mut entities = renderer::EntityCache::default();
        entities.update(m);
        let spacing = m
            .constraints
            .iter()
            .find_map(|(&id, c)| matches!(c, Constraint::EqualSpacing(_)).then_some(id))
            .unwrap();
        let openings = rows(m, spacing, &entities);
        assert_eq!(openings.len(), 4);
        assert!(
            openings
                .windows(2)
                .all(|pair| m.parent(pair[0].b.unwrap()) == m.parent(pair[1].a))
        );
        let id = m
            .constraints
            .iter()
            .find_map(|(&id, c)| (c.variable() == Some("Height")).then_some(id))
            .unwrap();
        let parts = rows(m, id, &entities);
        assert!(parts.len() > 1);
        let mut d = Draft::new(0, parts[0].rule, m, LengthUnit::Millimeters);
        d.text = "1800".into();
        d.refresh(parts[0].rule, m, LengthUnit::Millimeters);
        assert!(!d.ghost.is_empty());
        let next = d.preview.as_ref().unwrap();
        assert_eq!(m.length_variables["Height"], 1.6);
        assert_eq!(next.length_variables["Height"], 1.8);
        assert!((openings[0].rule.length(next).unwrap() - 0.4175).abs() < 1e-8);
        d.text = "2".into();
        d.refresh(parts[0].rule, m, LengthUnit::Millimeters);
        assert!(d.error.is_some() && d.preview.is_none() && d.ghost.is_empty());
    }

    #[test]
    fn relationship_draft_switches_kind_and_drives_shared_gap_without_writing_source() {
        let mut m = Model::default();
        let [a, b, c] =
            [0., 2., 4.].map(|y| m.add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X).unwrap());
        m.relate_edges(a, b, Parallel).unwrap();
        m.define_length(None, "Pitch", 1.).unwrap();
        m.constrain(c, Constraint::Variable("Pitch".into()))
            .unwrap();
        let rule = Rule::Mate(a);
        let mut d = Draft::new(0, rule, &m, LengthUnit::Meters);
        d.kind = Type::Mate(Distance);
        d.variable = Some("Pitch".to_owned());
        d.text = "1.5".into();
        let changed = d.solve(rule, &m, LengthUnit::Meters).unwrap();
        assert_eq!(changed.relations[&a].gap(&changed), 1.5);
        assert_eq!(changed.edge_length(&changed.edges[&c]), 1.5);
        assert_eq!(m.relations[&a].kind, Parallel);
        assert_eq!(m.length_variables["Pitch"], 1.);
    }
}
