//! One transient navigation stack for project and selection. A candidate is
//! solved against the committed model and enters history only on Apply.
use super::*;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Page {
    Overview,
    Variables,
    Variable,
    Pick,
    Link,
    Add,
    Reference,
    Scope(usize),
    Choose,
    Edit,
    Local,
}
pub(super) enum Action {
    Close,
    Back,
    Home,
    Tab(bool),
    ToggleVisibility,
    Edit(usize),
    Add,
    Pick,
    Target(u64),
    Source,
    SourceMode(PickMode),
    Reference,
    ReferenceMode(PickMode),
    Scope(usize),
    Local,
    Choose,
    Kind(RelationKind),
    Trial,
    Variable(Option<String>),
    Delete,
    Apply,
    Remove,
    Refresh,
}

pub(super) struct VariableEdit {
    pub old: Option<String>,
    pub name: String,
    pub text: String,
    pub error: Option<&'static str>,
    pub preview: Option<Arc<Model>>,
    pub users: Vec<u64>,
    pub edges: Vec<u64>,
    pub sizes: BTreeMap<u64, Option<sidebar::PartSize>>,
}

impl VariableEdit {
    pub fn refresh(&mut self, m: &Model, unit: LengthUnit) {
        self.preview = None;
        self.sizes.clear();
        self.error = (|| {
            let mut next = m.clone();
            next.define_length(
                self.old.as_deref(),
                &self.name,
                precision::positive_length(&self.text, unit)?,
            )?;
            next.resolve_relations(m)?;
            next.validate_constraints()?;
            if next != *m {
                self.preview = Some(Arc::new(next));
            }
            Ok::<_, &'static str>(())
        })()
        .err();
    }
}

fn project_rows(m: &Model, entities: &renderer::EntityCache) -> Vec<Row> {
    m.relations
        .iter()
        .map(|(&a, r)| Row {
            rule: Rule::Mate(a),
            a,
            b: Some(r.reference),
            other: r.reference,
        })
        .chain(m.constraints.keys().map(|&a| Row {
            rule: Rule::Local(a),
            a,
            b: None,
            other: Rule::Local(a).subject(m, entities, a),
        }))
        .collect()
}

impl Relationships {
    pub(super) fn push(&mut self, page: Page) {
        if self.page != page {
            self.from.push(self.page);
        }
        self.page = page;
        self.trial = None;
        self.links.clear();
        self.hover = None;
        self.connector_hover = None;
    }

    fn reset(&mut self, m: &Model, entities: &renderer::EntityCache, variables: bool) {
        self.page = if self.project && variables {
            Page::Variables
        } else {
            Page::Overview
        };
        self.root = self.origin;
        self.scroll_to = None;
        self.from.clear();
        self.pick_root = self.origin;
        self.users.clear();
        self.draft = None;
        self.trial = None;
        self.variable = None;
        self.scope_choices.clear();
        self.rows = if self.project {
            project_rows(m, entities)
        } else {
            rows(m, self.root, entities)
        };
        if self.page == Page::Variables {
            // Cache distinct part owners on entry, including parts moved by
            // an overall dimension. Both the tab and the detail use this set.
            for row in &self.rows {
                let Some(name) = row.rule.variable(m) else {
                    continue;
                };
                let users = self.users.entry(name.to_owned()).or_default();
                if let Rule::Local(id) = row.rule
                    && matches!(m.constraints[&id], Constraint::Overall { .. })
                {
                    users.insert(row.other);
                    for witness in rows(m, id, entities) {
                        if witness.rule == row.rule {
                            users.insert(witness.other);
                        }
                    }
                } else {
                    users.insert(entities.parent(row.a).unwrap_or(row.a));
                }
            }
        }
        self.focus(m, entities);
    }

    fn target(&mut self, id: u64, m: &Model, entities: &renderer::EntityCache) {
        if !self.project && self.root != id {
            self.rows = rows(m, id, entities);
        }
        self.root = id;
        if m.edges.contains_key(&id) || m.objects.contains_key(&id) {
            self.push(Page::Add);
        } else {
            self.local(m, entities);
        }
    }

    fn local(&mut self, m: &Model, entities: &renderer::EntityCache) {
        let id = self.root;
        if let Some(index) = self.rows.iter().position(|r| r.rule == Rule::Local(id)) {
            self.draft = Some(Draft::new(index, Rule::Local(id), m, self.unit));
        } else {
            let kind = Kind::choices(m, id)[0];
            let mut draft = Draft::fresh(self.rows.len(), Type::Local(kind), None);
            if let Some(e) = m.edges.get(&id) {
                draft.text = length_text(m.edge_length(e) / self.unit.factor());
            }
            self.rows.push(Row {
                rule: Rule::Local(id),
                a: id,
                b: None,
                other: id,
            });
            draft.refresh(Rule::Local(id), m, self.unit);
            self.draft = Some(draft);
        }
        self.push(Page::Local);
        self.focus(m, entities);
    }

    fn pair(&mut self, a: u64, b: u64, m: &Model, entities: &renderer::EntityCache) {
        self.root = a;
        if let Some(index) = self.rows.iter().position(|r| {
            matches!(r.rule, Rule::Mate(_))
                && m.relations.get(&r.a).is_some_and(|link| {
                    (r.a == a || link.contains(a)) && (r.a == b || link.contains(b))
                })
        }) {
            self.draft = Some(Draft::new(index, self.rows[index].rule, m, self.unit));
            self.push(Page::Edit);
        } else {
            self.draft = Some(Draft::fresh(self.rows.len(), Type::Mate(Parallel), Some(b)));
            self.rows.push(Row {
                rule: Rule::Mate(a),
                a,
                b: Some(b),
                other: b,
            });
            if m.objects.contains_key(&a) || m.objects.contains_key(&b) {
                self.select_kind(Rigid, m);
            } else {
                self.push(Page::Choose);
            }
        }
        self.focus(m, entities);
    }

    fn select_kind(&mut self, kind: RelationKind, m: &Model) {
        let d = self.draft.as_mut().unwrap();
        let row = self.rows[d.index];
        if d.kind != Type::Mate(kind) {
            d.kind = Type::Mate(kind);
            d.reverse = false;
        }
        if kind == Distance && d.text.is_empty() {
            let gap = m.relation_gap(row.a, row.b.unwrap()).unwrap_or(0.01);
            d.text = length_text(gap / self.unit.factor());
        }
        d.refresh(row.rule, m, self.unit);
        if self.from.last() == Some(&Page::Edit) {
            self.from.pop();
            self.page = Page::Edit;
        } else {
            self.push(Page::Edit);
        }
        self.trial = (m.edges.contains_key(&row.a) && m.edges.contains_key(&row.b.unwrap()))
            .then(trial::Trial::default);
        self.overlay = Default::default();
    }

    fn variable(&mut self, old: Option<String>, m: &Model) {
        let name = old.clone().unwrap_or_default();
        let text = m
            .length_variables
            .get(&name)
            .map(|n| length_text(*n / self.unit.factor()))
            .unwrap_or_default();
        let edges = self
            .rows
            .iter()
            .filter(|r| r.rule.variable(m) == Some(name.as_str()))
            .map(|r| r.a)
            .collect();
        self.rows.clear();
        self.parts = self.users.get(&name).cloned().unwrap_or_default();
        self.push(Page::Variable);
        self.variable = Some(VariableEdit {
            old,
            name,
            text,
            users: self.parts.iter().copied().collect(),
            edges,
            sizes: Default::default(),
            error: None,
            preview: None,
        });
        self.overlay = Default::default();
    }
}
impl Draft {
    fn fresh(index: usize, kind: Type, reference: Option<u64>) -> Self {
        Self {
            index,
            kind,
            reference,
            scopes: [None; 2],
            members: Vec::new(),
            creating: true,
            variable: None,
            new_name: None,
            text: String::new(),
            reverse: false,
            confirm: false,
            error: None,
            preview: None,
            ghost: Vec::new(),
        }
    }
}

impl BenchUpApp {
    pub(in crate::app) fn relationship_preview(&self) -> Option<&Arc<Model>> {
        let view = self.relationships.as_ref()?;
        if view.page == Page::Variable {
            return view.variable.as_ref()?.preview.as_ref();
        }
        // Reopening the type chooser keeps the pending dimension, its
        // witness and the previewed geometry in the same coordinate frame.
        view.draft
            .as_ref()
            .filter(|d| !d.confirm && matches!(view.page, Page::Local | Page::Edit | Page::Choose))?
            .preview
            .as_ref()
    }

    fn open_sheet(&mut self, root: u64, project: bool, ctx: &egui::Context) {
        let revision = self.document_revision(ctx);
        let m = &self.doc.model;
        self.entity_cache.update_for_revision(m, revision);
        let left = !project
            && self
                .constraint_badges
                .anchors
                .get(&root)
                .is_some_and(|p| p.x > self.viewport.center().x + self.viewport.width() * 0.13);
        let mut v = Box::new(Relationships {
            root,
            origin: root,
            project,
            users: Default::default(),
            source_mode: self.constraint_source_mode,
            pick_root: root,
            page: Page::Overview,
            from: vec![],
            variable: None,
            trial: None,
            scope_choices: vec![],
            reference_mode: self.constraint_reference_mode,
            scroll_to: None,
            context: m.edit_context,
            revision,
            history_position: self.doc.history.position(),
            unit: self.doc.display.units.length,
            rows: vec![],
            parts: Default::default(),
            draft: None,
            hover: None,
            connector_hover: None,
            links: vec![],
            panel: Rect::NOTHING,
            drag_offset: None,
            left,
            overlay: Default::default(),
        });
        v.reset(m, &self.entity_cache, self.constraint_variables_tab);
        self.relationships = Some(v);
        self.variables_menu_open = project;
        self.constraint_badges = Default::default();
        ctx.request_repaint();
    }

    pub(in crate::app) fn toggle_constraints(&mut self, ctx: &egui::Context) {
        if self.variables_menu_open {
            self.close_constraint_sheet();
            return;
        }
        self.set_tool(Tool::Select);
        // A badge has an explicit reference to geometry inside its owner. The
        // toolbar always starts from the user's current selection instead.
        self.picked_part_primitive = None;
        self.open_sheet(0, true, ctx);
        // Keep the project tab as the Back destination, even when the
        // selection lets us enter the creation flow immediately.
        let m = &self.doc.model;
        if self.selected.len() >= 2
            && self.shared_edit_allowed(ctx)
            && self
                .selected
                .iter()
                .all(|id| m.objects.contains_key(id) && !self.entity_cache.get(*id).locked)
        {
            let v = self.relationships.as_mut().unwrap();
            if let Some(index) = v.rows.iter().position(|row| {
                matches!(row.rule, Rule::Mate(_))
                    && self.selected.contains(&row.a)
                    && m.relations.get(&row.a).is_some_and(|r| {
                        r.members().count() + 2 == self.selected.len()
                            && self
                                .selected
                                .iter()
                                .all(|&id| id == row.a || r.contains(id))
                    })
            }) {
                v.draft = Some(Draft::new(index, v.rows[index].rule, m, v.unit));
                v.push(Page::Edit);
                v.focus(m, &self.entity_cache);
                return;
            }
            // Keep one record for the entire selection, using a free key so
            // adding a link never silently overwrites a previous assembly.
            let mut ids: Vec<_> = self.selected.iter().copied().collect();
            ids.sort_by_key(|id| m.relations.contains_key(id));
            let (a, b) = (ids[0], ids[1]);
            let mut draft = Draft::fresh(v.rows.len(), Type::Mate(Rigid), Some(b));
            draft.members.extend_from_slice(&ids[2..]);
            draft.refresh(Rule::Mate(a), m, v.unit);
            v.rows.push(Row {
                rule: Rule::Mate(a),
                a,
                b: Some(b),
                other: b,
            });
            v.root = a;
            v.draft = Some(draft);
            v.push(Page::Edit);
            v.focus(m, &self.entity_cache);
            return;
        }
        if let Some(id) = self.constraint_target()
            && !self.has_constraint(id)
            && self.shared_edit_allowed(ctx)
            && !self.entity_cache.get(id).locked
            && !self
                .selected
                .iter()
                .any(|&owner| self.entity_cache.get(owner).locked)
            && !self.doc.model.routes.contains_key(&id)
            && !self.shaping_lists.owns_drill_geometry(id)
        {
            self.sheet_action(Action::Target(id), ctx);
        }
    }

    pub(in crate::app) fn open_relationships(&mut self, id: u64, ctx: &egui::Context) {
        let Some(owner) = self
            .doc
            .model
            .relation_entity(id)
            .and_then(|e| self.doc.model.entity_in_context(e))
        else {
            return;
        };
        self.selection_click = None;
        self.constraint_point = None;
        self.selected = [owner].into();
        self.picked_part_primitive = (id != owner).then_some((owner, id));
        self.open_sheet(id, false, ctx);
    }

    pub(in crate::app) fn constraint_selection_clicked(&mut self, ctx: &egui::Context) {
        let picking = self
            .relationships
            .as_ref()
            .is_some_and(|v| v.page == Page::Pick);
        if let Some(id) = self.constraint_target() {
            if picking {
                self.sheet_action(Action::Target(id), ctx);
                return;
            }
            if self.has_constraint(id) {
                self.open_sheet(id, false, ctx);
                return;
            }
        }
        if !picking {
            self.close_constraint_sheet();
        }
    }

    pub(in crate::app) fn close_constraint_sheet(&mut self) {
        if self.pending_relation.is_some() {
            self.hover = None;
        }
        self.picked_part_primitive = None;
        self.relationships = None;
        self.variables_menu_open = false;
        self.pending_relation = None;
        self.constraint_badges = Default::default();
    }

    pub(in crate::app) fn back_from_relationship(&mut self, ctx: &egui::Context) {
        self.pending_relation = None;
        self.hover = None;
        let Some(v) = self.relationships.as_mut() else {
            return;
        };
        let m = &self.doc.model;
        if v.draft.as_ref().is_some_and(|d| d.confirm) {
            v.draft.as_mut().unwrap().confirm = false;
        } else if v.trial.take().is_some() {
            // Return to the real assembly before leaving the editor.
        } else if let Some(prev) = v.from.pop() {
            if !matches!(prev, Page::Edit | Page::Choose)
                && let Some(d) = v.draft.take()
                && d.creating
            {
                v.rows.truncate(d.index);
            }
            if prev == Page::Overview || prev == Page::Variables {
                v.reset(m, &self.entity_cache, prev == Page::Variables);
            } else {
                if matches!(prev, Page::Pick | Page::Link) {
                    v.root = v.pick_root;
                }
                v.page = prev;
                v.focus(m, &self.entity_cache);
                match prev {
                    Page::Reference => {
                        let id = v.root;
                        self.begin_relation(Some(id), Parallel, ctx);
                    }
                    Page::Pick | Page::Link => self.begin_relation(None, Parallel, ctx),
                    _ => {}
                }
            }
        } else {
            self.close_constraint_sheet();
        }
        self.constraint_badges = Default::default();
        ctx.request_repaint();
    }

    pub(in crate::app) fn sync_relationships(&mut self, ctx: &egui::Context) {
        if self.main_section != MainSection::Design
            || self.history_preview.is_some()
            || self.modeling.is_some()
            || self.paste_preview.is_some()
            || self.screenshot.open
            || self.project.blocked()
        {
            if self.relationships.is_some() {
                self.close_constraint_sheet();
            }
            return;
        }
        if self.relationships.is_none() {
            if self.variables_menu_open && self.tool == Tool::Select {
                self.open_sheet(0, true, ctx);
            }
            return;
        }
        let revision = self.document_revision(ctx);
        let v = self.relationships.as_ref().unwrap();
        if self.tool != Tool::Select
            || self.doc.model.edit_context != v.context
            || v.revision != revision
            || v.history_position != self.doc.history.position()
            || v.unit != self.doc.display.units.length
            || (!v.project
                && !v.from.contains(&Page::Pick)
                && self.constraint_target() != Some(v.root)
                && self.constraint_target() != Some(v.origin))
        {
            self.close_constraint_sheet();
        }
    }

    // Keep the usual selection in the active editing context. The sheet can
    // still constrain an exact edge or face inside that closed assembly.
    fn select_constraint_source(&mut self, id: u64) {
        if let Some(owner) = self
            .doc
            .model
            .relation_entity(id)
            .and_then(|e| self.doc.model.entity_in_context(e))
        {
            self.selected = [owner].into();
            self.constraint_point = None;
            self.picked_part_primitive = (id != owner).then_some((owner, id));
        }
    }

    pub(in crate::app::parametric) fn relation_source_picked(
        &mut self,
        id: u64,
        kind: RelationKind,
        ctx: &egui::Context,
    ) {
        let Some(v) = self.relationships.as_mut() else {
            self.begin_relation(Some(id), kind, ctx);
            return;
        };
        if let Page::Scope(side) = v.page {
            let Some(level) = v.scope_choices.iter().position(|&choice| choice == id) else {
                return;
            };
            let draft = v.draft.as_mut().unwrap();
            let scope = (level != 0).then_some(id);
            if draft.scopes[side] != scope {
                draft.scopes[side] = scope;
                draft.refresh(v.rows[draft.index].rule, &self.doc.model, v.unit);
            }
            self.back_from_relationship(ctx);
        } else if v.page == Page::Pick {
            self.select_constraint_source(id);
            self.sheet_action(Action::Target(id), ctx);
        } else {
            if !v.project {
                v.rows = rows(&self.doc.model, id, &self.entity_cache);
            }
            v.root = id;
            self.sheet_action(Action::Reference, ctx);
        }
    }

    pub(in crate::app) fn reference_picked(
        &mut self,
        a: u64,
        b: u64,
        kind: RelationKind,
        ctx: &egui::Context,
    ) {
        let quick = self.relationships.is_none();
        if quick || self.relationships.as_ref().is_some_and(|v| v.project) {
            self.select_constraint_source(a);
        }
        if quick {
            self.open_sheet(a, false, ctx);
        }
        let v = self.relationships.as_mut().unwrap();
        v.pair(a, b, &self.doc.model, &self.entity_cache);
        if quick && v.page == Page::Choose {
            v.select_kind(kind, &self.doc.model);
            v.trial = None;
        }
        self.constraint_badges = Default::default();
        ctx.request_repaint();
    }

    pub(super) fn sheet_action(&mut self, action: Action, ctx: &egui::Context) {
        let selected = self.constraint_target();
        let editing = self.shared_edit_allowed(ctx);
        let Some(v) = self.relationships.as_mut() else {
            return;
        };
        let m = &self.doc.model;
        let root = v.root;
        let project = v.project;
        match action {
            Action::Close => self.close_constraint_sheet(),
            Action::Back => self.back_from_relationship(ctx),
            Action::Home => {
                self.pending_relation = None;

                v.reset(m, &self.entity_cache, self.constraint_variables_tab);
            }
            Action::Tab(vars) => {
                self.constraint_variables_tab = vars;
                v.reset(m, &self.entity_cache, vars);
            }
            Action::ToggleVisibility => {
                self.doc.display.show_relationships = !self.doc.display.show_relationships;
                v.links.clear();
                v.connector_hover = None;
                v.overlay = Default::default();
            }
            Action::Edit(i) => v.edit(i, m, &self.entity_cache),
            Action::Source => {
                v.push(Page::Link);
                self.begin_relation(None, Parallel, ctx);
            }
            Action::SourceMode(mode) => {
                if !matches!(v.page, Page::Pick | Page::Link) || v.source_mode == mode {
                    return;
                }
                v.source_mode = mode;
                self.constraint_source_mode = mode;
                self.begin_relation(None, Parallel, ctx);
            }
            Action::Add => {
                if let Some(id) = selected.or((root != 0).then_some(root)) {
                    v.target(id, m, &self.entity_cache);
                } else {
                    self.sheet_action(Action::Pick, ctx);
                }
            }
            Action::Pick => {
                if let Some(index) = v.from.iter().position(|p| *p == Page::Pick) {
                    v.from.truncate(index);
                    v.page = Page::Pick;
                } else {
                    v.pick_root = root;
                }
                v.push(Page::Pick);
                self.begin_relation(None, Parallel, ctx);
            }
            Action::Target(id) => {
                self.pending_relation = None;
                v.target(id, m, &self.entity_cache);
            }
            Action::Reference | Action::ReferenceMode(_) => {
                let direct = m.objects.contains_key(&root);
                if let Action::ReferenceMode(mode) = action {
                    if v.page != Page::Reference || v.reference_mode == mode {
                        return;
                    }
                    if direct {
                        self.constraint_reference_mode = mode;
                    } else {
                        self.constraint_geometry_reference_mode = Some(mode);
                    }
                }
                if v.page == Page::Local
                    && let Some(d) = v.draft.take()
                {
                    if d.creating {
                        v.rows.truncate(d.index);
                    }
                    v.page = Page::Add;
                }
                v.reference_mode = if direct {
                    self.constraint_reference_mode
                } else {
                    self.constraint_geometry_reference_mode
                        .unwrap_or_else(|| PickMode::for_target(m, root))
                };
                v.push(Page::Reference);
                self.begin_relation(Some(root), Parallel, ctx);
            }
            Action::Scope(side) => {
                if !editing || v.page != Page::Edit || side > 1 {
                    return;
                }
                let row = v.rows[v.draft.as_ref().unwrap().index];
                if m.is_locked(row.a) {
                    return;
                }
                // The solver only accepts the endpoint's own part and its
                // ancestors. Cache that short chain for hover and Tab cycling.
                let id = if side == 0 { row.a } else { row.b.unwrap() };
                v.scope_choices = m.relation_scopes(id);
                if v.scope_choices.len() > 1 {
                    v.push(Page::Scope(side));
                    self.begin_relation(None, Rigid, ctx);
                }
            }
            Action::Local => v.local(m, &self.entity_cache),
            Action::Choose => v.push(Page::Choose),
            Action::Kind(kind) => v.select_kind(kind, m),
            Action::Trial => {
                v.trial = if v.trial.is_some() {
                    None
                } else {
                    Some(Default::default())
                }
            }
            Action::Variable(old) => v.variable(old, m),
            Action::Refresh => {
                if v.draft.is_some() {
                    v.focus(m, &self.entity_cache);
                }
                v.overlay = Default::default();
            }
            Action::Apply | Action::Remove | Action::Delete => {
                if !editing {
                    return;
                }
                let (next, label) = match action {
                    Action::Apply => {
                        let preview = if let Some(var) = &mut v.variable {
                            var.preview.take()
                        } else {
                            v.draft.as_mut().and_then(|d| d.preview.take())
                        };
                        let Some(preview) = preview else { return };
                        (
                            Arc::unwrap_or_clone(preview),
                            if v.variable.is_some() {
                                tr!("pv.edit")
                            } else {
                                tr!("pv.assign")
                            },
                        )
                    }
                    Action::Delete => {
                        let Some(var) = &v.variable else { return };
                        let Some(name) = &var.old else { return };
                        if !var.users.is_empty() {
                            return;
                        }
                        let mut next = m.clone();
                        next.length_variables.remove(name);
                        (next, tr!("pv.delete"))
                    }
                    _ => {
                        let d = v.draft.as_ref().unwrap();
                        if !d.confirm || d.creating {
                            return;
                        }
                        let mut next = m.clone();
                        match v.rows[d.index].rule {
                            Rule::Mate(id) => {
                                next.relations.remove(&id);
                            }
                            Rule::Local(id) => {
                                next.constraints.remove(&id);
                            }
                        }
                        (next, tr!("pv.unlink"))
                    }
                };
                let created = v
                    .draft
                    .as_ref()
                    .filter(|d| d.creating)
                    .map(|d| v.rows[d.index].rule);
                let before = std::mem::replace(&mut self.doc.model, next);
                if self.commit_changed_edit(label, before, ctx) {
                    let home = if project {
                        0
                    } else {
                        self.constraint_target().unwrap_or(root)
                    };
                    self.open_sheet(home, project, ctx);
                    let v = self.relationships.as_mut().unwrap();
                    v.scroll_to =
                        created.and_then(|rule| v.rows.iter().position(|r| r.rule == rule));
                }
            }
        }
        self.constraint_badges = Default::default();
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraint_multi_selection_creates_one_link_and_edits_it_from_any_badge() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let m = &mut app.doc.model;
        let ids = [1., 2., 3.].map(|z| {
            let start = DVec3::Z * z;
            let e = m.add_edge(start, start + DVec3::X).unwrap();
            m.make_object(&[e].into(), false, "Rail").unwrap()
        });
        app.selected = ids.into();
        app.changed(&ctx);
        let original = app.doc.model.clone();
        let pos = app.doc.history.position();
        app.toggle_constraints(&ctx);
        let v = app.relationships.as_ref().unwrap();
        assert_eq!(v.page, Page::Edit);
        assert_eq!(v.draft.as_ref().unwrap().members, vec![ids[2]]);
        assert_eq!(app.relationship_preview().unwrap().relations.len(), 1);
        assert_eq!(app.doc.model, original);
        app.sheet_action(Action::Apply, &ctx);
        assert_eq!(app.doc.history.position(), pos + 1);
        for id in ids {
            assert!(app.has_constraint(id));
            app.open_relationships(id, &ctx);
            app.sync_relationships(&ctx);
            assert_eq!(app.relationships.as_ref().unwrap().rows.len(), 1);
        }
        app.sheet_action(Action::Edit(0), &ctx);
        app.relationships
            .as_mut()
            .unwrap()
            .draft
            .as_mut()
            .unwrap()
            .confirm = true;
        app.sheet_action(Action::Remove, &ctx);
        assert_eq!(app.doc.model, original);
        app.undo(&ctx, false);
        assert_eq!(app.doc.model.relations.len(), 1);
    }

    fn choose_reference(app: &mut BenchUpApp, target: u64, ctx: &egui::Context) {
        let pick = app.pending_relation.take().unwrap();
        app.reference_picked(pick.source.unwrap(), target, pick.kind, ctx);
    }

    #[test]
    fn constraint_scope_picking_preserves_the_draft_and_only_applies_once() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.display.units.length = LengthUnit::Meters;
        let m = &mut app.doc.model;
        let [(a, first, own), (b, second, edge)] = [0., 3.].map(|y| {
            let pt = DVec3::Y * y;
            let e = m.add_edge(pt, pt + DVec3::X).unwrap();
            let part = m.make_object(&[e].into(), false, "Rail").unwrap();
            let group = m.make_object(&[part].into(), false, "Frame").unwrap();
            let child = *m.objects[&group].entities.first().unwrap();
            let edge = *m.objects[&child].entities.first().unwrap();
            (group, child, edge)
        });
        m.relate_edges(own, edge, Distance).unwrap();
        app.changed(&ctx);
        let original = app.doc.model.clone();
        let position = app.doc.history.position();
        app.toggle_constraints(&ctx);
        app.sheet_action(Action::Edit(0), &ctx);
        let view = app.relationships.as_mut().unwrap();
        let d = view.draft.as_mut().unwrap();
        d.text = "2.25".into();
        d.refresh(view.rows[d.index].rule, &app.doc.model, view.unit);
        for (side, part, group, unrelated) in [(0, first, a, b), (1, second, b, a)] {
            app.sheet_action(Action::Scope(side), &ctx);
            let view = app.relationships.as_ref().unwrap();
            assert_eq!(view.scope_choices(), Some([part, group].as_slice()));
            app.relation_source_picked(unrelated, Rigid, &ctx);
            assert_eq!(app.relationships.as_ref().unwrap().page, Page::Scope(side));
            app.relation_source_picked(group, Rigid, &ctx);
            assert!(app.pending_relation.is_none());
            let view = app.relationships.as_ref().unwrap();
            assert_eq!(view.page, Page::Edit);
            assert_eq!(view.draft.as_ref().unwrap().text, "2.25");
            assert_eq!(
                app.relationship_preview().unwrap().relations[&own].scopes[side],
                Some(group)
            );
        }
        app.sheet_action(Action::Scope(1), &ctx);
        app.cancel_relation(&ctx);
        let preview = app.relationship_preview().unwrap();
        assert_eq!(preview.relations[&own].reference, edge);
        assert_eq!(preview.relations[&own].scopes, [Some(a), Some(b)]);
        assert_eq!(preview.relations[&own].gap(preview), 2.25);
        app.sheet_action(Action::Scope(0), &ctx);
        app.relation_source_picked(first, Rigid, &ctx);
        assert_eq!(
            app.relationship_preview().unwrap().relations[&own].scopes,
            [None, Some(b)]
        );
        assert_eq!(app.doc.model, original);
        assert_eq!(app.doc.history.position(), position);
        app.sheet_action(Action::Apply, &ctx);
        assert_eq!(app.doc.history.position(), position + 1);
        assert_eq!(app.doc.model.relations[&own].scopes, [None, Some(b)]);
        app.undo(&ctx, false);
        assert_eq!(app.doc.model, original);
    }

    #[test]
    fn constraint_faces_points_and_groups_take_only_compatible_paths() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let m = &mut app.doc.model;
        let [a, b] = [0., 3.].map(|z| {
            let pt = DVec3::Z * z;
            let e = m.add_edge(pt, pt + DVec3::X).unwrap();
            let f = m.add_edge(pt + DVec3::X, pt + DVec3::Y).unwrap();
            let g = m.add_edge(pt + DVec3::Y, pt).unwrap();
            let face = *m.faces.keys().next_back().unwrap();
            m.make_object(&[e, f, g, face].into(), false, "Panel")
                .unwrap()
        });
        let [fa, fb] = [a, b].map(|id| {
            *m.objects[&id]
                .entities
                .iter()
                .find(|id| m.faces.contains_key(id))
                .unwrap()
        });
        let point = m.faces[&fa].vertices[0];
        app.selected.insert(a);
        app.changed(&ctx);
        for id in [fa, point, a] {
            // A retained target from an earlier badge must not override
            // the selected panel. Geometry can still be chosen explicitly.
            app.picked_part_primitive = Some((a, fa));
            app.toggle_constraints(&ctx);
            assert_eq!(app.relationships.as_ref().unwrap().root, a);
            if id != a {
                app.sheet_action(Action::Pick, &ctx);
                app.sheet_action(Action::Target(id), &ctx);
            }
            app.sheet_action(Action::Reference, &ctx);
            let target = if id == a { b } else { fb };
            let mode = PickMode::for_target(&app.doc.model, target);
            app.sheet_action(Action::ReferenceMode(mode), &ctx);
            assert_eq!(app.relationships.as_ref().unwrap().pick_mode(), Some(mode));
            choose_reference(&mut app, target, &ctx);
            if id != a {
                assert_eq!(app.relationships.as_ref().unwrap().page, Page::Choose);
                app.sheet_action(Action::Kind(Coincident), &ctx);
            }
            let v = app.relationships.as_ref().unwrap();
            assert!(v.trial.is_none());
            assert_eq!(v.page, Page::Edit);
            let preview = app.relationship_preview().unwrap();
            assert_eq!(preview.relations[&id].reference, target);
            assert_eq!(
                preview.relations[&id].kind,
                if id == a { Rigid } else { Coincident }
            );
            app.sheet_action(Action::Apply, &ctx);
            app.open_relationships(id, &ctx);
            app.sync_relationships(&ctx);
            assert_eq!(app.constraint_target(), Some(id));
            assert_eq!(app.relationships.as_ref().unwrap().rows.len(), 1);
            app.close_constraint_sheet();
            app.undo(&ctx, false);
            app.selected = [a].into();
            assert!(app.doc.model.relations.is_empty());
        }
    }

    #[test]
    fn constraint_shortcut_only_starts_creation_for_one_free_target() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let m = &mut app.doc.model;
        let [free, fixed, follower, reference, locked] = [0., 1., 2., 3., 4.]
            .map(|y| m.add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X).unwrap());
        m.constrain(fixed, Constraint::Length(1.)).unwrap();
        m.relate_edges(follower, reference, Parallel).unwrap();
        m.locked.insert(locked);
        app.changed(&ctx);
        let original = app.doc.model.clone();
        let position = app.doc.history.position();
        for selection in [
            BTreeSet::new(),
            [free, fixed].into(),
            [fixed].into(),
            [follower].into(),
            [reference].into(),
            [locked].into(),
        ] {
            app.selected = selection;
            app.toggle_constraints(&ctx);
            let view = app.relationships.as_ref().unwrap();
            assert_eq!(view.page, Page::Overview);
            assert!(view.draft.is_none());
            app.toggle_constraints(&ctx);
        }
        app.constraint_variables_tab = true;
        app.selected = [free].into();
        app.toggle_constraints(&ctx);
        let view = app.relationships.as_ref().unwrap();
        assert_eq!(view.page, Page::Add);
        assert_eq!(view.root, free);
        app.back_from_relationship(&ctx);
        assert_eq!(app.relationships.as_ref().unwrap().page, Page::Variables);
        app.toggle_constraints(&ctx);
        assert!(app.relationships.is_none());
        assert_eq!(app.doc.model, original);
        assert_eq!(app.doc.history.position(), position);
    }

    #[test]
    fn creating_a_variable_and_a_mate_is_one_reversible_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.display.units.length = LengthUnit::Meters;
        let [a, b] = [0., 3.].map(|y| {
            app.doc
                .model
                .add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X)
                .unwrap()
        });
        app.selected.insert(a);
        app.changed(&ctx);
        let original = app.doc.model.clone();
        let pos = app.doc.history.position();
        app.toggle_constraints(&ctx);
        assert_eq!(app.relationships.as_ref().unwrap().page, Page::Add);
        app.sheet_action(Action::Reference, &ctx);
        choose_reference(&mut app, b, &ctx);
        app.sheet_action(Action::Kind(Distance), &ctx);
        let v = app.relationships.as_mut().unwrap();
        let d = v.draft.as_mut().unwrap();
        d.new_name = Some("Opening".into());
        d.text = "2.25".into();
        d.refresh(v.rows[d.index].rule, &app.doc.model, v.unit);
        assert_eq!(app.doc.model, original);
        let preview = app.relationship_preview().unwrap();
        assert_eq!(preview.length_variables["Opening"], 2.25);
        assert_eq!(preview.relations[&a].variable.as_deref(), Some("Opening"));
        let preview = Arc::clone(preview);
        app.sheet_action(Action::Choose, &ctx);
        assert!(Arc::ptr_eq(app.relationship_preview().unwrap(), &preview));
        app.sheet_action(Action::Back, &ctx);
        assert!(Arc::ptr_eq(app.relationship_preview().unwrap(), &preview));
        assert_eq!(app.doc.model, original);
        assert_eq!(app.doc.history.position(), pos);
        app.sheet_action(Action::Apply, &ctx);
        assert_eq!(app.doc.history.position(), pos + 1);
        assert_eq!(app.doc.model.relations[&a].gap(&app.doc.model), 2.25);
        app.undo(&ctx, false);
        assert_eq!(app.doc.model, original);
    }

    #[test]
    fn armchair_dimensions_use_one_row_per_group_and_keep_slat_spacing() {
        let ctx = egui::Context::default();
        let mut doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/armchair.bup"))
                .unwrap();
        let seat = doc
            .model
            .objects
            .values_mut()
            .find(|o| o.name == "Seat slats")
            .unwrap();
        seat.name = "My seat".into();
        let (seat, slats) = (seat.id, seat.entities.clone());
        assert_eq!(slats.len(), 6);
        let mut app = BenchUpApp::with_document(doc, None, true);
        app.constraint_variables_tab = true;
        app.toggle_constraints(&ctx);
        let m = &app.doc.model;
        let view = app.relationships.as_ref().unwrap();
        let groups = m.root_entities();
        assert_eq!(groups.len(), 5);
        for row in &view.rows {
            let name = row.rule.variable(m).unwrap();
            assert_eq!(view.users[name], groups);
            let witnesses = rows(m, row.a, &app.entity_cache);
            assert_eq!(witnesses.len(), 4);
            let mut seen = BTreeSet::from([row.other]);
            for w in witnesses {
                assert!(w.rule == row.rule && w.b == Some(row.a));
                assert!(m.edges.contains_key(&w.a));
                assert!(seen.insert(w.other));
            }
            assert_eq!(seen, groups);
            if name == "Width" {
                assert_eq!(row.other, seat);
            }
        }
        app.sheet_action(Action::Variable(Some("Depth".into())), &ctx);
        let v = app.relationships.as_mut().unwrap();
        let edit = v.variable.as_mut().unwrap();
        edit.text = length_text(0.635 / v.unit.factor());
        edit.refresh(&app.doc.model, v.unit);
        let preview = edit.preview.as_ref().unwrap();
        let mut spans: Vec<_> = slats
            .iter()
            .map(|&id| {
                let (lo, hi) = preview.selection_bounds(&[id].into()).unwrap();
                assert!((hi.y - lo.y - 0.079).abs() < 1e-7);
                (lo.y, hi.y)
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in spans.windows(2) {
            assert!((pair[1].0 - pair[0].1 - 0.008).abs() < 1e-7);
        }
    }

    #[test]
    fn project_length_preview_renames_all_users_and_recovers_from_invalid_input() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.display.units.length = LengthUnit::Meters;
        let m = &mut app.doc.model;
        m.define_length(None, "Width", 1.).unwrap();
        let edges = [0., 3.].map(|y| m.add_edge(DVec3::Y * y, DVec3::Y * y + DVec3::X).unwrap());
        for edge in edges {
            m.constrain(edge, Constraint::Variable("Width".into()))
                .unwrap();
        }
        app.changed(&ctx);
        let original = app.doc.model.clone();
        app.toggle_constraints(&ctx);
        app.sheet_action(Action::Tab(true), &ctx);
        app.sheet_action(Action::Variable(Some("Width".into())), &ctx);
        let view = app.relationships.as_mut().unwrap();
        let edit = view.variable.as_mut().unwrap();
        assert_eq!(edit.users.len(), 2);
        edit.name = "Span".into();
        for (text, valid) in [("1.5", true), ("-1", false), ("2", true)] {
            edit.text = text.into();
            edit.refresh(&app.doc.model, view.unit);
            assert_eq!(edit.preview.is_some(), valid);
            assert_eq!(edit.error.is_none(), valid);
        }
        assert_eq!(app.doc.model, original);
        app.sheet_action(Action::Apply, &ctx);
        for edge in edges {
            assert_eq!(app.doc.model.constraints[&edge].variable(), Some("Span"));
            assert_eq!(app.doc.model.edge_length(&app.doc.model.edges[&edge]), 2.);
        }
        app.undo(&ctx, false);
        assert_eq!(app.doc.model, original);
    }
}
