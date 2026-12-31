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
                let r = model.relations.get(&id)?;
                (r.kind == Distance).then(|| r.gap(model))
            }
            Self::Local(id) => match model.constraints.get(&id)? {
                Constraint::EqualSpacing(edges) => model.shelf_gap(edges),
                Constraint::Length(n) => Some(*n),
                c => c
                    .variable()
                    .and_then(|key| model.length_variables.get(key).copied()),
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Row {
    rule: Rule,
    a: u64,
    b: Option<u64>,
    other: u64,
}

fn rows(model: &Model, root: u64, entities: &renderer::EntityCache) -> Vec<Row> {
    let mut out = Vec::new();
    let owner = |id| part_id(model, entities, id);
    let part = owner(root);
    for (&a, link) in &model.relations {
        let b = link.reference;
        if owner(a) == part
            || owner(b) == part
            || link.contains(part)
            || link.scopes.contains(&Some(part))
        {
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
    creating: bool,
    reference: Option<u64>,
    scopes: [Option<u64>; 2],
    members: Vec<u64>,
    new_name: Option<String>,
    error: Option<&'static str>,
    preview: Option<Arc<Model>>,
    ghost: Vec<(u64, (DVec3, DVec3))>,
}

impl Draft {
    fn new(index: usize, rule: Rule, m: &Model, unit: LengthUnit) -> Self {
        let link = match rule {
            Rule::Mate(id) => m.relations.get(&id),
            Rule::Local(_) => None,
        };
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
            creating: false,
            reference: None,
            scopes: link.map_or([None; 2], |r| r.scopes),
            members: link.into_iter().flat_map(|r| r.members()).collect(),
            new_name: None,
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
        let mut variable = self.variable.clone();
        if self.kind.dimensional()
            && let Some(name) = &self.new_name
        {
            next.define_length(None, name, value()?)?;
            variable = Some(name.trim().to_owned());
        }
        match self.kind {
            Type::Mate(kind) => {
                if self.creating || self.kind != rule.kind(m) {
                    let reference = self
                        .reference
                        .or_else(|| m.relations.get(&id).map(|r| r.reference))
                        .ok_or(tr!("rel.pick"))?;
                    if self.members.is_empty() {
                        next.relate(id, reference, kind, self.scopes)?;
                    } else {
                        let mut objects = vec![id, reference];
                        objects.extend(&self.members);
                        next.move_as_one(&objects)?;
                    }
                } else if m.relations[&id].scopes != self.scopes {
                    next.set_relation_scopes(id, self.scopes)?;
                }
                if self.reverse {
                    next.reverse_relation(id)?;
                }
                if kind == Distance {
                    let gap = value()?;
                    if let Some(name) = &variable
                        && next.length_variables[name] != gap
                    {
                        next.define_length(Some(name), name, gap)?;
                    }
                    next.set_gap(id, gap, variable)?;
                }
            }
            Type::Local(Kind::Length | Kind::Overall) => {
                let length = value()?;
                if let Some(key) = &variable {
                    if next.length_variables[key] != length {
                        next.define_length(Some(key), key, length)?;
                    }
                    if self.kind == Type::Local(Kind::Length)
                        && (self.creating || rule.variable(m) != Some(key))
                    {
                        next.constrain(id, Constraint::Variable(key.clone()))?;
                    }
                } else {
                    next.constrain(id, Constraint::Length(length))?;
                }
            }
            Type::Local(kind) => {
                if self.creating || self.kind != rule.kind(m) {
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
    project: bool,
    page: Page,
    from: Vec<Page>,
    variable: Option<VariableEdit>,
    users: BTreeMap<String, BTreeSet<u64>>,
    origin: u64,
    source_mode: PickMode,
    pick_root: u64,
    trial: Option<trial::Trial>,
    scope_choices: Vec<u64>,
    reference_mode: PickMode,
    scroll_to: Option<usize>,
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
    drag_offset: Option<Vec2>,
    undo: Option<(&'static str, usize)>,
    overlay: RelationOverlay,
}

impl Relationships {
    pub(in crate::app) fn trying(&self) -> bool {
        self.trial.is_some()
    }
    pub(super) fn scope_choices(&self) -> Option<&[u64]> {
        matches!(self.page, Page::Scope(_)).then_some(&self.scope_choices)
    }

    pub(super) fn pick_mode(&self) -> Option<PickMode> {
        match self.page {
            Page::Pick | Page::Link => Some(self.source_mode),
            Page::Reference => Some(self.reference_mode),
            Page::Scope(_) => Some(PickMode::Object),
            _ => None,
        }
    }
    pub(in crate::app) fn keeps_selection(&self) -> bool {
        self.project && matches!(self.page, Page::Overview | Page::Variables | Page::Pick)
    }
    pub(in crate::app) fn selection_target(&self) -> Option<u64> {
        if self.page == Page::Local {
            Some(self.rows[self.draft.as_ref()?.index].rule.id())
        } else if matches!(self.page, Page::Add | Page::Reference)
            || (!self.project && self.page == Page::Overview)
        {
            Some(self.root)
        } else {
            None
        }
    }

    pub(in crate::app) fn variable_size(&mut self, id: u64) -> Option<sidebar::PartSize> {
        let var = self.variable.as_mut()?;
        let preview = var.preview.as_ref()?;
        if !self.parts.contains(&id) {
            return None;
        }
        *var.sizes
            .entry(id)
            .or_insert_with(|| sidebar::PartSize::measure(preview, id))
    }

    pub(in crate::app) fn variable_users(&self) -> Option<&BTreeSet<u64>> {
        self.variable.as_ref().map(|_| &self.parts)
    }
    pub(in crate::app) fn focuses_parts(&self) -> bool {
        !self.parts.is_empty()
            && matches!(
                self.page,
                Page::Overview | Page::Variable | Page::Edit | Page::Local | Page::Choose
            )
    }
    pub(super) fn show_badge(&self) -> bool {
        self.page == Page::Overview && !self.project
    }
    fn visible(&self) -> impl Iterator<Item = (usize, &Row)> {
        let (start, count) = self
            .draft
            .as_ref()
            .map_or((0, if self.page == Page::Overview { 16 } else { 0 }), |d| {
                (d.index, 1)
            });
        self.rows.iter().enumerate().skip(start).take(count)
    }

    pub(super) fn endpoints<'a>(&'a self, m: &'a Model) -> impl Iterator<Item = u64> + 'a {
        self.visible()
            .flat_map(move |(_, r)| {
                [Some(r.a), r.b].into_iter().flatten().chain(
                    m.relations
                        .get(&r.a)
                        .into_iter()
                        .flat_map(|link| link.members())
                        .take(32),
                )
            })
            .chain(
                self.variable
                    .iter()
                    .flat_map(|v| v.edges.iter().copied().take(32)),
            )
    }

    pub(in crate::app) fn highlighted_parts(
        &self,
        model: &Model,
        entities: &renderer::EntityCache,
    ) -> [u64; 2] {
        let active = self
            .draft
            .as_ref()
            .map(|d| d.index)
            .or(self.connector_hover)
            .or(self.hover.filter(|_| self.page == Page::Overview));
        let owner = |id| part_id(model, entities, id);
        if let Some(row) = active.and_then(|i| self.rows.get(i)) {
            let scopes = self
                .draft
                .as_ref()
                .map(|d| d.scopes)
                .or_else(|| model.relations.get(&row.a).map(|r| r.scopes))
                .unwrap_or_default();
            [
                scopes[0].unwrap_or_else(|| owner(row.a)),
                scopes[1].or_else(|| row.b.map(owner)).unwrap_or(0),
            ]
        } else {
            [owner(self.root), 0]
        }
    }

    fn focus(&mut self, m: &Model, entities: &renderer::EntityCache) {
        let rows = self.draft.as_ref().map_or(self.rows.as_slice(), |d| {
            std::slice::from_ref(&self.rows[d.index])
        });
        self.parts = rows
            .iter()
            .flat_map(|r| [Some(r.a), r.b].into_iter().flatten())
            .map(|id| part_id(m, entities, id))
            .collect();
        if let Some(d) = &self.draft {
            self.parts.extend(d.scopes.iter().flatten());
            self.parts.extend(&d.members);
        } else {
            for row in rows {
                if let Rule::Mate(id) = row.rule
                    && let Some(link) = m.relations.get(&id)
                {
                    self.parts.extend(link.scopes.iter().flatten());
                    self.parts.extend(link.members());
                }
            }
        }
        if self.root != 0 {
            self.parts.insert(part_id(m, entities, self.root));
        }
        self.links.clear();
        self.hover = None;
        self.connector_hover = None;
        self.overlay = Default::default();
    }

    fn edit(&mut self, index: usize, m: &Model, entities: &renderer::EntityCache) {
        if self.page != Page::Overview {
            return;
        }
        let rule = self.rows[index].rule;
        self.draft = Some(Draft::new(index, rule, m, self.unit));
        self.push(if matches!(rule, Rule::Mate(_)) {
            Page::Edit
        } else {
            Page::Local
        });
        self.focus(m, entities);
    }
}

#[path = "constraint_flow.rs"]
mod flow;
#[path = "constraint_sheet.rs"]
mod sheet;
#[path = "constraint_trial.rs"]
mod trial;
use flow::{Action, Page, VariableEdit};

fn link_blue(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(136, 207, 255)
    } else {
        Color32::from_rgb(30, 92, 181)
    }
}

pub(in crate::app) fn marker(p: &egui::Painter, pos: Pos2, reference: bool, colors: &Palette) {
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

fn part_id(m: &Model, entities: &renderer::EntityCache, id: u64) -> u64 {
    if m.objects.contains_key(&id) {
        return id;
    }
    m.relation_entity(id)
        .and_then(|e| entities.parent(e))
        .unwrap_or(id)
}

fn part_name<'a>(m: &'a Model, entities: &renderer::EntityCache, id: u64) -> &'a str {
    m.objects.get(&part_id(m, entities, id)).map_or_else(
        || {
            if m.faces.contains_key(&id) {
                tr!("outliner.face")
            } else if m.vertices.contains_key(&id) {
                tr!("pv.point")
            } else {
                tr!("outliner.edge")
            }
        },
        |o| o.name.as_str(),
    )
}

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
    fn size(self, n: f32) -> f32 {
        (n * self.scale).max(11.5)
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

// A bounded set of screen-space labels needs CPU layout and exact pointer
// targets. Long lists and fully occluded endpoints remain in the popover.
struct Connector {
    index: usize,
    a: Pos2,
    b: Option<Pos2>,
    // Other visible members of one rigid set share the same label and hit target.
    members: Vec<Pos2>,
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
            .chain(self.members.iter().copied())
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
            let mut members: Vec<_> = match row.rule {
                Rule::Mate(id) => m
                    .relations
                    .get(&id)
                    .into_iter()
                    .flat_map(|link| link.members())
                    .take(32)
                    .filter_map(|id| badges.anchors.get(&id).copied())
                    .collect(),
                _ => Vec::new(),
            };
            let Some(mut a) = badges
                .anchors
                .get(&row.a)
                .copied()
                .or_else(|| members.pop())
            else {
                continue;
            };
            let mut b = row
                .b
                .and_then(|id| badges.anchors.get(&id).copied().or_else(|| members.pop()));
            if row.b.is_some() && b.is_none() {
                continue;
            }
            let kind = self
                .draft
                .as_ref()
                .map_or_else(|| row.rule.kind(m), |d| d.kind);
            if self
                .draft
                .as_ref()
                .is_some_and(|d| d.creating && d.preview.is_none())
            {
                continue;
            }
            let title = row.rule.length(m).map_or_else(
                || {
                    if kind == Type::Mate(Perpendicular) {
                        "90°".to_owned()
                    } else {
                        kind.label().to_owned()
                    }
                },
                |n| units.format_length(n),
            );
            let width = p
                .layout_no_wrap(title.clone(), medium(12.), Color32::WHITE)
                .size()
                .x
                + 65.;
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
                    let size = egui::vec2(width, 30.);
                    let limits = area.shrink2(size * 0.5);
                    if limits.is_negative() {
                        continue;
                    }
                    let r = Rect::from_center_size(limits.clamp(center + egui::vec2(x, y)), size);
                    let padded = r.expand(7.);
                    if padded.contains(a)
                        || b.is_some_and(|b| padded.contains(b))
                        || members.iter().any(|&pos| padded.contains(pos))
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
                    members,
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
        if let Some(var) = &self.variable {
            for id in var.edges.iter().take(32) {
                if badges.anchors.contains_key(id)
                    && let Some(e) = m.edges.get(id)
                {
                    let (a, b) = m.points(e);
                    if let Some((a, b)) = display.section_segment(a, b) {
                        mesh.overlay_line(a, b, 4., ink[0], false);
                    }
                }
            }
        }
        mesh.paint_cached(p, rect, &mut overlay.cache);
        overlay.key = Some(key);
    }
}

impl BenchUpApp {
    pub(super) fn paint_relationships(&mut self, ui: &egui::Ui, rect: Rect, moving: bool) {
        if let Some(v) = self.relationships.as_mut()
            && let Some(trial) = &mut v.trial
            && let Some(d) = &v.draft
            && let Type::Mate(kind) = d.kind
        {
            let value = precision::positive_length(&d.text, v.unit)
                .ok()
                .map(|n| self.doc.display.units.format_length(n));
            trial.show(ui, rect, v.left, kind, value.as_deref());
            return;
        }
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
            .or(view.hover.filter(|_| view.page == Page::Overview))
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
        if let Some(d) = &view.draft
            && let Some(row) = view.rows.get(d.index)
            && matches!(d.kind, Type::Mate(_))
            && self.doc.display.show_relationships
            && d.members.is_empty()
        {
            for (id, role, color) in [(Some(row.a), "A", blue), (row.b, "B", card.amber)] {
                if let Some(pos) = id.and_then(|id| badges.anchors.get(&id)) {
                    for offset in [-Vec2::Y, Vec2::Y, -Vec2::X, Vec2::X] {
                        let center = *pos + offset * 23.;
                        let label = Rect::from_center_size(center, Vec2::splat(23.));
                        if !area.contains_rect(label)
                            || view.panel.intersects(label)
                            || view
                                .links
                                .iter()
                                .any(|l| l.rect.intersects(label) || l.distance(center) < 13.)
                        {
                            continue;
                        }
                        p.circle(center, 11., card.paper, Stroke::new(1.3, color));
                        p.text(center, Align2::CENTER_CENTER, role, semibold(13.), color);
                        break;
                    }
                }
            }
        }
        if let Some(vertex) = view
            .selection_target()
            .filter(|id| badges.anchors.contains_key(id))
            .and_then(|id| m.vertices.get(&id))
            && let Some(pt) = self
                .doc
                .camera
                .view(dv(rect.size()))
                .project(vertex.position)
        {
            let anchor = rect.min + pv(pt);
            if area.contains(anchor) && !view.panel.contains(anchor) {
                marker(&p, anchor, false, &colors);
            }
        }
        if let Some(var) = &view.variable
            && self.doc.display.show_relationships
            && let Ok(value) = precision::positive_length(&var.text, view.unit)
            && let Some(anchor) = var
                .edges
                .iter()
                .filter_map(|id| badges.anchors.get(id))
                .filter(|pos| !view.panel.contains(**pos))
                .max_by(|a, b| a.y.total_cmp(&b.y))
        {
            let label = format!("ƒx  {}", self.doc.display.units.format_length(value));
            let text = p.layout_no_wrap(label, semibold(12.), card.ink);
            let center = *anchor
                + egui::vec2(
                    0.,
                    if anchor.y + 56. < area.bottom() {
                        36.
                    } else {
                        -36.
                    },
                );
            let bounds = Rect::from_center_size(center, text.size() + egui::vec2(18., 12.));
            if area.contains_rect(bounds) && !view.panel.intersects(bounds) {
                p.line_segment([*anchor, center], Stroke::new(1.4, blue));
                p.rect(
                    bounds,
                    8,
                    card.paper,
                    Stroke::new(1., blue),
                    egui::StrokeKind::Inside,
                );
                p.galley(center - text.size() * 0.5, text, card.ink);
            }
        }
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
            for &member in &l.members {
                marker(&p, member, false, &colors);
            }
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
            .number(&p, 15., 0., l.index, 10.);
            paint_symbol(&p, left + egui::vec2(37., 0.), l.kind.symbol(), blue);
            p.text(
                left + egui::vec2(52., 0.),
                Align2::LEFT_CENTER,
                &l.title,
                medium(12.),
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
            && !d.creating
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
                let (a, b) = if let Some(edge) = model.edges.get(&row.a) {
                    model.points(edge)
                } else {
                    let point = model.relation_position(row.a)?;
                    (point, point)
                };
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
        if view.page == Page::Overview
            && let (Some(&bounds), Some(anchor)) =
                (badges.obstacles().first(), badges.active_anchor())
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
            members: vec![egui::pos2(320., 120.)],
            rect: Rect::from_center_size(egui::pos2(160., 60.), egui::vec2(130., 38.)),
            elbow: Some(egui::pos2(160., 120.)),
            title: String::new(),
            kind: Type::Mate(Perpendicular),
        };
        assert!(link.distance(egui::pos2(161., 25.)) < 2.);
        assert!(link.distance(egui::pos2(45., 119.)) < 2.);
        assert!(link.distance(egui::pos2(260., 120.)) < 2.);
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
