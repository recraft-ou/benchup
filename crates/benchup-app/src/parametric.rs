//! Geometry targets and picking for the shared constraint sheet.
use super::workshop_controls as controls;
use super::*;
use benchup_core::{Constraint, tr};

#[path = "constraint_badges.rs"]
mod badges;
pub(super) use badges::Badges;
#[path = "constraint_relationships.rs"]
mod relationships;
pub(super) use relationships::{Relationships, marker as point_marker};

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
        } else if model.objects.contains_key(&id) {
            &[Fixed]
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
    if let Some(obj) = model.objects.get(&id) {
        return obj.name.clone();
    }
    let label = if model.edges.contains_key(&id) {
        tr!("outliner.edge")
    } else if model.faces.contains_key(&id) {
        tr!("outliner.face")
    } else {
        tr!("pv.point")
    };
    format!("{label} #{id}")
}

impl BenchUpApp {
    // A point is a subtarget of the picked edge or face. Keeping the owner in
    // the normal selection preserves grouping, multi-click and tool semantics.
    pub(super) fn constraint_target(&self) -> Option<u64> {
        let owner = *self.selected.first()?;
        let m = &self.doc.model;
        if self.selected.len() != 1 {
            return None;
        }
        if let Some((hit, id)) = self.constraint_point
            && hit == owner
            && m.vertices.contains_key(&id)
        {
            return Some(id);
        }
        let id = self
            .picked_part_primitive
            .filter(|&(part, _)| part == owner)
            .map_or(owner, |(_, primitive)| primitive);
        (m.edges.contains_key(&id)
            || m.faces.contains_key(&id)
            || m.objects.contains_key(&id)
            || m.vertices.contains_key(&id))
        .then_some(id)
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

fn edge_label(m: &Model, id: u64) -> String {
    if !m.objects.contains_key(&id)
        && let Some(part) = m.relation_owner(id).and_then(|owner| m.objects.get(&owner))
    {
        if m.edges.contains_key(&id) {
            format!("{} · #{id}", part.name)
        } else {
            format!("{} · {}", part.name, target_name(m, id))
        }
    } else {
        target_name(m, id)
    }
}

/// The first click is independent of the reference type chosen for the second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PickMode {
    #[default]
    Object,
    Edge,
    Face,
    Point,
}

impl PickMode {
    fn prompt(self) -> &'static str {
        match self {
            Self::Object => tr!("sheet.source_object"),
            Self::Edge => tr!("sheet.source_edge"),
            Self::Face => tr!("sheet.source_face"),
            Self::Point => tr!("sheet.source_point"),
        }
    }

    fn reference_prompt(self) -> &'static str {
        match self {
            Self::Object => tr!("sheet.pick_object"),
            Self::Edge => tr!("sheet.pick_edge"),
            Self::Face => tr!("sheet.pick_face"),
            Self::Point => tr!("sheet.pick_point"),
        }
    }

    fn for_target(model: &Model, id: u64) -> Self {
        if model.objects.contains_key(&id) {
            Self::Object
        } else if model.faces.contains_key(&id) {
            Self::Face
        } else if model.vertices.contains_key(&id) {
            Self::Point
        } else {
            Self::Edge
        }
    }
}

/// Transient two-click command. The normal selection and open editing path
/// stay intact until both references have been accepted by the solver.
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
    pub(super) fn has_constraint(&self, id: u64) -> bool {
        self.doc.model.constraints.contains_key(&id)
            || self.doc.model.relations.contains_key(&id)
            || self.doc.model.relations.values().any(|r| r.contains(id))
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
        if self.relationships.is_some() {
            // Back can start a new pick when returning to the first element.
            self.back_from_relationship(ctx);
        }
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
        let size = dv(self.viewport.size());
        let pixel = dv(pos - self.viewport.min);
        let view = self.doc.camera.view(size);
        let direct = pick
            .source
            .is_some_and(|id| model.objects.contains_key(&id));
        let mode = self.relationships.as_ref().and_then(|v| v.pick_mode());
        let scopes = self.relationships.as_ref().and_then(|v| v.scope_choices());
        let kind = if self.relationships.is_some() {
            Rigid
        } else {
            pick.kind
        };
        let owner = pick.source.and_then(|id| model.relation_owner(id));
        let assembly = pick.source.filter(|_| direct).map(|id| [id].into());
        let valid = |id: u64| {
            Some(id) != pick.source
                && !assembly
                    .as_ref()
                    .is_some_and(|ids| entities.selected(model, id, ids))
                && (owner.is_none() || entities.parent(id) != owner)
                && (pick.source.is_some() || scopes.is_some() || !entities.get(id).locked)
                && !model.routes.contains_key(&id)
                && !self.shaping_lists.owns_drill_geometry(id)
        };
        let mut features = Vec::new();
        let mut points = Vec::new();
        if mode != Some(PickMode::Face) {
            for (id, _) in self
                .picking_cache
                .visible_edges_near(
                    model,
                    &self.face_cache,
                    entities,
                    &self.doc.camera,
                    size,
                    pixel,
                    12.,
                    false,
                )
                .filter(|&(id, _)| valid(id))
                .take(24)
            {
                if mode != Some(PickMode::Point) {
                    features.push(id);
                }
                if !matches!(mode, None | Some(PickMode::Point)) {
                    continue;
                }
                let edge = &model.edges[&id];
                for v in [edge.a, edge.b] {
                    let point = model.vertices[&v].position;
                    if model.supports_relation(v, kind)
                        && Some(v) != pick.source
                        && view.project(point).is_some_and(|p| p.distance(pixel) < 6.)
                        && !points.contains(&v)
                    {
                        points.push(v);
                    }
                }
            }
        }
        if matches!(mode, None | Some(PickMode::Object | PickMode::Face)) {
            features.extend(
                self.picking_cache
                    .nearest_unscoped(&self.face_cache, entities, view.ray(pixel))
                    .map(|(id, _, _)| id)
                    .filter(|&id| valid(id)),
            );
        }
        let mut objects = Vec::new();
        if kind == Rigid && matches!(mode, None | Some(PickMode::Object)) {
            for feature in &features {
                let mut parent = entities.parent(*feature);
                while let Some(id) = parent {
                    if !objects.contains(&id)
                        && scopes.is_none_or(|choices| choices.contains(&id))
                        && (pick.source.is_some() || scopes.is_some() || !entities.get(id).locked)
                        && Some(id) != owner
                        && !owner.is_some_and(|o| {
                            entities.selected(model, id, &[o].into())
                                || entities.selected(model, o, &[id].into())
                        })
                    {
                        objects.push(id);
                    }
                    parent = entities.parent(id);
                }
            }
        }
        if mode == Some(PickMode::Object) || (direct && mode.is_none()) {
            // Prefer the closed group selected by a normal click. Keep Tab
            // inside the chosen mode, including over endpoints and nested parts.
            if scopes.is_none()
                && let Some(index) = features.iter().find_map(|&id| {
                    let target = entities.get(id).context?;
                    objects.iter().position(|&part| part == target)
                })
            {
                objects[..=index].rotate_right(1);
            }
            if mode.is_none() {
                objects.extend(points);
                objects.extend(features);
            }
            features = objects;
        } else {
            points.extend(features);
            points.extend(objects);
            features = points;
        }
        let mut candidates = features.into_iter();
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
            self.relation_source_picked(edge, pick.kind, ctx);
            return;
        };
        self.pending_relation = None;
        self.reference_picked(source, edge, pick.kind, ctx);
        ctx.request_repaint();
    }

    pub(super) fn relation_prompt(&self) -> Option<String> {
        let pick = self.pending_relation?;
        let sheet = self.relationships.as_ref();
        let mode = sheet.and_then(|v| v.pick_mode());
        let scope = sheet.and_then(|v| v.scope_choices()).is_some();
        let (step, action) = if scope {
            (1, tr!("sheet.scope_hint"))
        } else if pick.source.is_some() {
            (2, mode.map_or(tr!("rel.pick"), PickMode::reference_prompt))
        } else {
            (1, mode.map_or(tr!("rel.pick_source"), PickMode::prompt))
        };
        let mut prompt = if self.relationships.is_some() {
            action.to_owned()
        } else {
            format!("{step}/2 · {} · {action}", relation_label(pick.kind))
        };
        let label = |id| edge_label(&self.doc.model, id);
        if let Some(source) = pick.source {
            prompt.push_str(&format!("\n{}", label(source)));
        }
        if let Some(edge) = self.hover {
            prompt.push_str(if pick.source.is_some() { " → " } else { "\n" });
            prompt.push_str(&label(edge));
            if scope {
                prompt.push_str(&format!(" · #{edge}"));
            }
        }
        let keys = if scope {
            tr!("sheet.scope_keys")
        } else {
            tr!("rel.pick_keys")
        };
        prompt.push_str(&format!("\n{keys}"));
        Some(prompt)
    }

    pub(super) fn relation_context_menu(&mut self, ui: &mut egui::Ui) {
        if self.main_section != MainSection::Design || !self.shared_edit_allowed(ui.ctx()) {
            return;
        }
        let Some(edge) = self
            .constraint_target()
            .filter(|&id| !self.doc.model.is_locked(id))
        else {
            return;
        };
        ui.separator();
        Self::menu_submenu(ui, tr!("rel.title"), Some("fx"), |ui| {
            ui.weak(edge_label(&self.doc.model, edge));
            for kind in RELATIONS {
                if !self.doc.model.supports_relation(edge, kind) {
                    continue;
                }
                if ui
                    .button(relation_label(kind))
                    .on_hover_text(relation_hint(kind))
                    .clicked()
                {
                    self.relationships = None;
                    self.variables_menu_open = false;
                    self.begin_relation(Some(edge), kind, ui.ctx());
                    ui.close();
                }
            }
        });
    }
}
