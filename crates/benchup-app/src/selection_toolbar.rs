//! Controls anchored to the current selection's projected bounds.
use super::*;
use benchup_core::wood_species::WoodSpecies;
use benchup_core::{CameraView, DisplaySettings, MaterialId, StockMaterial, tr};
use glam::DMat3;

const WIDTH: f32 = 300.;
const HEIGHT: f32 = 128.;
const INSET: f32 = 11.;
const GAP: f32 = 6.;
const ANCHOR_GAP: f32 = 9.;
const POINTER_SIZE: f32 = 6.;
const BUTTON_SIZE: f32 = 24.;
const DIMENSION_DRAFT: &str = "selection-toolbar-dimension-draft";
const MIN_EXTENT: f64 = 1e-7;

pub(super) fn layer_id() -> egui::LayerId {
    egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("viewport-selection-toolbar"),
    )
}

#[derive(Default)]
pub(super) struct SelectionToolbar {
    constraint_height: Option<f32>,
    revision: Option<u64>,
    context: Option<u64>,
    language: Option<benchup_core::i18n::Language>,
    selected: BTreeSet<u64>,
    summary: Option<Summary>,
    materials: Vec<MaterialId>,
    part_bounds: Vec<(u64, Bounds)>,
    bounds_key: Option<(u64, bool, bool)>,
    placement: Option<(PlacementFrame, Option<Placement>)>,
}

type Bounds = (DVec3, DVec3);

struct Summary {
    name: String,
    details: String,
    bounds: (DVec3, DVec3),
    basis: DMat3,
    axes: [usize; 3],
    material: Option<MaterialId>,
    unassigned: bool,
    has_parts: bool,
    hidden: bool,
    protected: bool,
    locked: bool,
    input_id: egui::Id,
}

pub(super) enum Action {
    Command(ContextAction),
    Resize { axis: usize, value: String },
    AssignMaterial(Option<MaterialId>),
    AssignSpecies(&'static WoodSpecies),
}

#[derive(Clone)]
struct DimensionDraft {
    id: egui::Id,
    value: String,
}

pub(super) fn cancel_dimension_input(ctx: &egui::Context) -> bool {
    let draft_id = egui::Id::unique(DIMENSION_DRAFT);
    let draft = ctx.data(|data| data.get_temp::<DimensionDraft>(draft_id));
    let Some(draft) = draft.filter(|draft| ctx.memory(|memory| memory.has_focus(draft.id))) else {
        return false;
    };
    if !ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        return false;
    }
    ctx.memory_mut(|memory| memory.surrender_focus(draft.id));
    ctx.data_mut(|data| data.remove::<DimensionDraft>(draft_id));
    true
}

/// Every material of the project, the ones assigned to parts first.
fn offered_materials(model: &Model) -> Vec<MaterialId> {
    let used: BTreeSet<_> = model
        .objects
        .values()
        .filter_map(|object| object.stock_material_id)
        .collect();
    let mut materials: Vec<_> = model.stock_materials.keys().copied().collect();
    materials.sort_unstable_by_key(|id| (!used.contains(id), &model.stock_materials[id], *id));
    materials
}

fn entity_name(model: &Model, id: u64) -> &str {
    if let Some(object) = model.objects.get(&id) {
        &object.name
    } else if let Some(image) = model.reference_images.get(&id) {
        &image.name
    } else if model.faces.contains_key(&id) {
        tr!("outliner.face")
    } else if model.edges.contains_key(&id) {
        tr!("outliner.edge")
    } else if model.dimensions.contains_key(&id) {
        tr!("outliner.dimension")
    } else if model.texts.contains_key(&id) {
        tr!("outliner.text")
    } else {
        tr!("selection_toolbar.selection")
    }
}

fn material_name(model: &Model, id: u64) -> Option<&str> {
    let object = model.objects.get(&id)?;
    object
        .stock_material_id
        .and_then(|id| model.stock_materials.get(&id))
        .or(object.stock_material.as_ref())
        .map(|material| material.name.as_str())
}

impl Summary {
    fn new(model: &Model, selected: &BTreeSet<u64>, revision: u64) -> Option<Self> {
        let first = *selected.first()?;
        let object = model.objects.get(&first);
        let frame = object
            .and_then(|object| object.transform)
            .unwrap_or_default();
        let basis = if selected.len() == 1 {
            frame.basis
        } else {
            DMat3::IDENTITY
        };
        let basis = DMat3::from_cols(
            basis.x_axis.normalize_or_zero(),
            basis.y_axis.normalize_or_zero(),
            basis.z_axis.normalize_or_zero(),
        );
        let basis = if basis.inverse().is_finite() {
            basis
        } else {
            DMat3::IDENTITY
        };
        let bounds = model
            .selection_bounds_in_basis(selected, basis)
            .or_else(|| {
                object.map(|_| {
                    let origin = basis.inverse() * frame.translation;
                    (origin, origin)
                })
            })?;
        let size = bounds.1 - bounds.0;
        let mut axes = [0, 1, 2];
        axes.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
        let first_name = entity_name(model, first);
        let name = if selected
            .iter()
            .all(|&id| entity_name(model, id) == first_name)
        {
            first_name
        } else {
            tr!("selection_toolbar.selection")
        };
        let material = material_name(model, first).filter(|material| {
            selected
                .iter()
                .all(|&id| material_name(model, id) == Some(*material))
        });
        let details = match (selected.len(), material) {
            (1, material) => material.unwrap_or_default().to_owned(),
            (count, Some(material)) => format!("×{count} · {material}"),
            (count, None) => format!("×{count}"),
        };

        let mut parts = selected.iter().filter_map(|id| model.objects.get(id));
        let first_part = parts.next();
        let material = first_part
            .and_then(|part| part.stock_material_id)
            .filter(|&id| parts.clone().all(|part| part.stock_material_id == Some(id)));
        let unassigned = first_part.is_some_and(|part| {
            std::iter::once(part)
                .chain(parts)
                .all(|part| part.stock_material_id.is_none() && part.stock_material.is_none())
        });
        Some(Self {
            name: name.to_owned(),
            details,
            bounds,
            basis,
            axes,
            material,
            unassigned,
            has_parts: first_part.is_some(),
            hidden: selected.iter().any(|id| model.hidden.contains(id)),
            protected: model.selection_protected(selected),
            locked: model.selection_locked(selected),
            input_id: egui::Id::unique((
                "selection-toolbar-input",
                revision,
                model.edit_context,
                selected,
            )),
        })
    }
}

fn projected_bounds((lo, hi): Bounds, basis: DMat3, view: &CameraView, viewport: Rect) -> Rect {
    // Project only cached bounds corners for egui layout. Scene geometry and
    // the selection highlight stay on the GPU.
    let mut bounds = Rect::NOTHING;
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                if let Some(point) = view.project(basis * DVec3::new(x, y, z)) {
                    bounds.extend_with(viewport.min + pv(point));
                }
            }
        }
    }
    bounds.intersect(viewport)
}

fn visible_part_bounds(
    model: &Model,
    entities: &renderer::EntityCache,
    display: &DisplaySettings,
) -> Vec<(u64, Bounds)> {
    model
        .objects
        .values()
        .filter_map(|object| {
            // Bound each object's own geometry so a sparse assembly does not fill
            // the empty space between its children.
            let mut points = object
                .entities
                .iter()
                .filter(|&&id| entities.get(id).displayed(display))
                .flat_map(|id| {
                    let edge = model
                        .edges
                        .get(id)
                        .into_iter()
                        .flat_map(|edge| [edge.a, edge.b]);
                    let face = model
                        .faces
                        .get(id)
                        .into_iter()
                        .flat_map(|face| face.vertices.iter().copied());
                    edge.chain(face)
                })
                .map(|id| model.vertices[&id].position);
            let first = points.next()?;
            let bounds = points.fold((first, first), |(lo, hi), point| {
                (lo.min(point), hi.max(point))
            });
            Some((object.id, bounds))
        })
        .collect()
}

#[derive(PartialEq)]
struct PlacementFrame {
    camera: Camera,
    viewport: Rect,
    available: Rect,
    compass: Option<Rect>,
    section_limits: [Option<f64>; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Copy)]
struct Placement {
    position: Pos2,
    side: Side,
    selection: Rect,
}

fn overlap(a: Rect, b: Rect) -> f32 {
    let intersection = a.intersect(b);
    intersection.width().max(0.) * intersection.height().max(0.)
}

fn card_position(
    selection: Rect,
    available: Rect,
    size: Vec2,
    compass: Option<Rect>,
    obstacles: &[Rect],
) -> Option<Placement> {
    if selection.is_negative() || !selection.is_finite() || available.height() < size.y {
        return None;
    }
    let mut best = None;
    let mut blocked_depths = Vec::new();
    for side in [Side::Bottom, Side::Top, Side::Left, Side::Right] {
        let (tangent, outward) = match side {
            Side::Top => (Vec2::X, Vec2::Y),
            Side::Right => (Vec2::Y, -Vec2::X),
            Side::Bottom => (Vec2::X, -Vec2::Y),
            Side::Left => (Vec2::Y, Vec2::X),
        };
        let orient = |rect: Rect| {
            let point = |p: Pos2| egui::pos2(p.to_vec2().dot(tangent), p.to_vec2().dot(outward));
            Rect::from_two_pos(point(rect.min), point(rect.max))
        };
        let half_size = orient(Rect::from_min_size(Pos2::ZERO, size)).size() * 0.5;
        let limits = orient(available).shrink2(half_size);
        let target = orient(selection);
        let aligned = target.center().x;
        let along = aligned.clamp(limits.left(), limits.right().max(limits.left()));
        let ideal_depth = target.bottom() + ANCHOR_GAP + half_size.y;
        let max_depth = limits.bottom().max(limits.top());
        let near_depth = ideal_depth.clamp(limits.top(), max_depth);
        let card_at = |depth| {
            let center = tangent * along + outward * depth;
            Rect::from_min_size(center.to_pos2() - size * 0.5, size)
        };
        let near_card = card_at(near_depth);
        let covers_part = obstacles.iter().any(|&part| overlap(near_card, part) > 0.);
        let covers_compass = compass.is_some_and(|compass| overlap(near_card, compass) > 0.);

        // Keep the pointer aligned and move only outward. Each obstacle
        // that crosses this path blocks an interval of card-center depths.
        let mut farther_depth = None;
        if (covers_part || covers_compass) && near_depth < max_depth {
            blocked_depths.clear();
            blocked_depths.extend(obstacles.iter().copied().chain(compass).filter_map(|part| {
                let part = orient(part).expand2(half_size);
                (part.left() < along
                    && along < part.right()
                    && part.bottom() > near_depth
                    && part.top() < max_depth)
                    .then_some((part.top(), part.bottom()))
            }));
            blocked_depths.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut depth = near_depth;
            for &(start, end) in &blocked_depths {
                if start >= depth {
                    break;
                }
                depth = depth.max(end);
            }
            if depth <= max_depth {
                farther_depth = Some(depth);
            }
        }

        // If the path never clears, the nearby aligned position remains
        // available even when it covers another part.
        for (depth, covers_part) in [(near_depth, covers_part)]
            .into_iter()
            .chain(farther_depth.map(|depth| (depth, false)))
        {
            let card = card_at(depth);
            let score = [
                compass.map_or(0., |compass| overlap(card, compass)),
                overlap(card, selection),
                (along - aligned).abs(),
                if covers_part { 1. } else { 0. },
                (depth - ideal_depth).abs(),
            ];
            let placement = Placement {
                position: card.min,
                side,
                selection,
            };
            if score == [0.; 5] {
                return Some(placement);
            }
            if best.is_none_or(|(previous, _)| score < previous) {
                best = Some((score, placement));
            }
        }
    }
    best.map(|(_, placement)| placement)
}

impl BenchUpApp {
    pub(super) fn show_selection_toolbar(
        &mut self,
        ui: &egui::Ui,
        viewport: Rect,
        view_bar: Rect,
        rail: Option<Rect>,
    ) -> Option<Action> {
        if self.tool != Tool::Select
            || self.pending_relation.is_some()
            || self.selected.is_empty()
            || self.gesture.is_some()
            || self.section_drag.is_some()
            || self.paste_preview.is_some()
            || self.history_preview.is_some()
            || self.project.blocked()
            || self.screenshot.open
            || self.settings_open
            || self.help
            || self.about
            || self.release_notes.open
            || self.object_creation.is_some()
            || self.object_rename.is_some()
            || self.text_editor.is_some()
            || !ui.is_enabled()
        {
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.updates.open {
            return None;
        }

        let mut available = viewport.shrink(8.);
        available.min.y = available.top().max(view_bar.bottom() + GAP);
        if let Some(rail) = rail {
            available.max.y = available.bottom().min(rail.top() - GAP);
        }
        let width = available.width().min(WIDTH);
        if width < 216. || available.height() < HEIGHT {
            return None;
        }
        let compass = self
            .compass_center()
            .map(|center| Rect::from_center_size(center, Vec2::splat(2. * (COMPASS_RADIUS + GAP))));

        let ctx = ui.ctx();
        if let Some(id) = self.constraint_target() {
            let model = &self.doc.model;
            let view = self.doc.camera.view(dv(viewport.size()));
            let selection = if let Some(vertex) = model.vertices.get(&id) {
                let p = viewport.min + pv(view.project(vertex.position)?);
                if !viewport.contains(p) { return None; }
                // A single selection handle identifies the active endpoint.
                ui.painter().circle(p, 5., Color32::from_rgb(32, 115, 240), Stroke::new(1.5, Color32::WHITE));
                Rect::from_center_size(p, Vec2::splat(10.))
            } else {
                if !model.constraints.contains_key(&id) && !self.has_relation(id) {
                    return None;
                }
                let bounds = model.selection_bounds(&self.selected)?;
                projected_bounds(bounds, DMat3::IDENTITY, &view, viewport)
            };
            if self.viewport_menu_open(ctx) {
                return None;
            }
            // The constraint editor has one to three rows, with localized
            // hints that can wrap. Keep the pointer aligned as its height changes.
            let height = self.selection_toolbar.constraint_height.unwrap_or(HEIGHT);
            let size = egui::vec2(width, height.min(available.height()));
            let placement = card_position(selection, available, size, compass, &[])?;
            let layer = layer_id();
            egui::Area::new(layer.id)
                .order(layer.order)
                .fixed_pos(placement.position)
                .default_size(size)
                .movable(false)
                .fade_in(false)
                .show(ctx, |ui| {
                    let (card, _) = ui.allocate_exact_size(size, Sense::hover());
                    paint_card(ui, card, placement, Palette::for_ui(ui), ui.visuals().dark_mode);
                    let editor = ui.scope_builder(
                        egui::UiBuilder::new().max_rect(card.shrink(INSET)),
                        |ui| self.constraint_card(ui, id),
                    );
                    let measured = editor.response.rect.height().ceil() + 2. * INSET;
                    if (height - measured).abs() >= 1. {
                        self.selection_toolbar.constraint_height = Some(measured);
                        ctx.request_discard("Fit constraint card to its controls");
                    }
                });
            return None;
        }
        if !self.selected.iter().all(|id| self.doc.model.objects.contains_key(id)) {
            return None;
        }
        let revision = self.document_revision(ctx);
        let model = &self.doc.model;
        let display = &self.doc.display;
        let language = Some(benchup_core::i18n::current_language());
        let toolbar = &mut self.selection_toolbar;
        if toolbar.revision != Some(revision) {
            toolbar.materials = offered_materials(model);
        }
        if toolbar.revision != Some(revision)
            || toolbar.context != model.edit_context
            || toolbar.language != language
            || toolbar.selected != self.selected
        {
            toolbar.summary = Summary::new(model, &self.selected, revision);
            toolbar.revision = Some(revision);
            toolbar.context = model.edit_context;
            toolbar.language = language;
            toolbar.selected.clone_from(&self.selected);
            toolbar.placement = None;
        }
        let summary = toolbar.summary.as_ref()?;
        let bounds_key = (revision, display.hidden_objects, display.hidden_geometry);
        if toolbar.bounds_key != Some(bounds_key) {
            toolbar.part_bounds = visible_part_bounds(model, &self.entity_cache, display);
            toolbar.bounds_key = Some(bounds_key);
            toolbar.placement = None;
        }
        let frame = PlacementFrame {
            camera: self.doc.camera.clone(),
            viewport,
            available,
            compass,
            section_limits: display.section_limits(),
        };
        if toolbar
            .placement
            .as_ref()
            .is_none_or(|(previous, _)| *previous != frame)
        {
            let view = frame.camera.view(dv(viewport.size()));
            let selection = projected_bounds(summary.bounds, summary.basis, &view, viewport);
            let obstacles: Vec<_> = toolbar
                .part_bounds
                .iter()
                .filter(|(id, _)| !self.entity_cache.in_set(*id, &self.selected))
                .filter_map(|&(_, (lo, mut hi))| {
                    for (axis, limit) in frame.section_limits.into_iter().enumerate() {
                        if let Some(limit) = limit {
                            hi[axis] = hi[axis].min(limit);
                        }
                    }
                    if lo.cmpgt(hi).any() {
                        return None;
                    }
                    let rect = projected_bounds((lo, hi), DMat3::IDENTITY, &view, viewport);
                    (!rect.is_negative() && rect.is_finite()).then(|| rect.expand(3.))
                })
                .collect();
            let placement = card_position(selection, available, egui::vec2(width, HEIGHT), compass, &obstacles);
            toolbar.placement = Some((frame, placement));
        }
        let placement = toolbar.placement.as_ref()?.1?;
        let summary = self.selection_toolbar.summary.as_ref()?;
        let writable = self.shared_edit_allowed(ctx);
        let units = self.doc.display.units;
        let colors = Palette::for_ui(ui);
        let dark = ui.visuals().dark_mode;

        let layer = layer_id();
        egui::Area::new(layer.id)
            .order(layer.order)
            .fixed_pos(placement.position)
            .default_size(egui::vec2(width, HEIGHT))
            .constrain(false)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
                let (card, _) = ui.allocate_exact_size(egui::vec2(width, HEIGHT), Sense::hover());
                paint_card(ui, card, placement, colors, dark);
                let content = card.shrink(INSET);
                header(ui, content, summary, colors);
                let mut action = None;
                let cell_width = (content.width() - 2. * GAP) / 3.;
                for (index, (short, label)) in [
                    (
                        tr!("selection_toolbar.length_short"),
                        tr!("stock_settings.length"),
                    ),
                    (
                        tr!("selection_toolbar.width_short"),
                        tr!("stock_settings.width"),
                    ),
                    (
                        tr!("selection_toolbar.thickness_short"),
                        tr!("stock_settings.thickness"),
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let axis = summary.axes[index];
                    let extent = (summary.bounds.1 - summary.bounds.0)[axis];
                    let cell = Rect::from_min_size(
                        content.min + egui::vec2(index as f32 * (cell_width + GAP), 24.),
                        egui::vec2(cell_width, 44.),
                    );
                    let editable =
                        writable && !summary.protected && !summary.hidden && extent > MIN_EXTENT;
                    let formatted = units.format_length(extent);
                    let display = formatted
                        .strip_suffix(units.length.symbol())
                        .unwrap_or(&formatted)
                        .trim_end();
                    if let Some(value) = dimension_input(
                        ui,
                        cell,
                        summary.input_id.with(index),
                        short,
                        &format!(
                            "{label} · {}\n{}",
                            units.length.symbol(),
                            tr!("selection_toolbar.enter_to_apply")
                        ),
                        display,
                        editable,
                    ) {
                        action = Some(Action::Resize { axis, value });
                    }
                }
                footer(ui, content, summary, self, writable, colors).or(action)
            })
            .inner
    }

    pub(super) fn apply_selection_toolbar_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Command(command) => self.context_action(ctx, command),
            Action::AssignMaterial(material) => {
                let model = &self.doc.model;
                if self.selected_part_edit_allowed(ctx)
                    && material.is_none_or(|id| model.stock_materials.contains_key(&id))
                {
                    let parts: Vec<_> = self
                        .selected
                        .iter()
                        .copied()
                        .filter(|id| model.objects.contains_key(id))
                        .collect();
                    if !parts.is_empty()
                        && parts.iter().all(|&id| {
                            !model.is_hidden(id) && model.entity_in_context(id) == Some(id)
                        })
                    {
                        self.assign_design_material(&parts, material, ctx);
                    }
                }
            }
            Action::AssignSpecies(species) => {
                if self.selected_part_edit_allowed(ctx) {
                    self.assign_species(species, ctx);
                }
            }
            Action::Resize { axis, value } => {
                let Some(summary) = self.selection_toolbar.summary.as_ref() else {
                    return;
                };
                self.resize_selection_dimension(ctx, summary.bounds, summary.basis, axis, &value);
            }
        }
        ctx.request_repaint();
    }
    /// Makes the selected parts of this wood, whatever their size. A selected group passes it on
    /// to the parts inside, which would otherwise keep the materials they have.
    fn assign_species(&mut self, species: &'static WoodSpecies, ctx: &egui::Context) {
        let before = self.doc.model.clone();
        let mut parts = BTreeSet::new();
        for &id in self.selected.iter().filter(|id| before.objects.contains_key(id)) {
            if before.is_hidden(id) || before.entity_in_context(id) != Some(id) {
                return;
            }
            let inside = |&part: &u64| std::iter::successors(Some(part), |&at| before.parent(at)).any(|at| at == id);
            let boards: Vec<_> = before
                .objects
                .keys()
                .copied()
                .filter(|part| before.is_board_object(*part) && !before.is_hidden(*part) && !before.is_locked(*part) && inside(part))
                .collect();
            if boards.is_empty() {
                parts.insert(id);
            } else {
                parts.extend(boards);
            }
        }
        for part in parts {
            let Some(stock) = self.doc.model.species_stock(part, species) else {
                continue;
            };
            let object = self.doc.model.objects.get_mut(&part).unwrap();
            object.stock_material_id = Some(stock);
            object.stock_material = None;
            self.doc.model.default_grain_to_longest_axis(part);
        }
        if self.doc.model == before {
            return;
        }
        if self.doc.project_id.is_none() {
            self.doc.project_id = Some(MaterialId::new_v4());
        }
        self.finish_edit(tr!("app.assign_stock_material"), before, ctx);
    }

    pub(super) fn resize_selection_dimension(
        &mut self,
        ctx: &egui::Context,
        (lo, hi): (DVec3, DVec3),
        basis: DMat3,
        axis: usize,
        value: &str,
    ) {
        let extent = (hi - lo)[axis];
        if extent <= MIN_EXTENT || !self.shared_edit_allowed(ctx) {
            return;
        }
        let length = match precision::positive_length(value, self.doc.display.units.length) {
            Ok(length) => length,
            Err(message) => {
                self.say(ctx, message);
                return;
            }
        };
        let center = basis * ((lo + hi) * 0.5);
        let mut factors = DVec3::ONE;
        factors[axis] = length / extent;
        let before = self.doc.model.clone();
        match self
            .doc
            .model
            .scale_selection_in_basis(&self.selected, center, basis, factors)
        {
            Ok(()) => self.finish_edit(tr!("selection_toolbar.resize_selection"), before, ctx),
            Err(message) => self.say(ctx, message),
        }
    }
}

impl Placement {
    fn pointer(self, card: Rect, stroke_width: f32) -> Option<[Pos2; 3]> {
        let (base, outward, clearance) = match self.side {
            Side::Top => (
                card.center_top(),
                -Vec2::Y,
                card.top() - self.selection.bottom(),
            ),
            Side::Right => (
                card.right_center(),
                Vec2::X,
                self.selection.left() - card.right(),
            ),
            Side::Bottom => (
                card.center_bottom(),
                Vec2::Y,
                self.selection.top() - card.bottom(),
            ),
            Side::Left => (
                card.left_center(),
                -Vec2::X,
                card.left() - self.selection.right(),
            ),
        };
        let tangent = egui::vec2(-outward.y, outward.x) * POINTER_SIZE;
        let root = base - outward * (stroke_width * 0.5);
        (clearance >= POINTER_SIZE).then_some([
            root - tangent,
            base + outward * POINTER_SIZE,
            root + tangent,
        ])
    }
}

fn paint_card(ui: &egui::Ui, card: Rect, placement: Placement, colors: Palette, dark: bool) {
    let painter = ui.painter();
    painter.add(
        egui::epaint::Shadow {
            offset: [0, 5],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 92 } else { 40 }),
        }
        .as_shape(card, 14),
    );
    let border = Stroke::new(1., colors.border);
    let Some(pointer) = placement.pointer(card, border.width) else {
        painter.rect(card, 14, colors.surface, border, egui::StrokeKind::Inside);
        return;
    };

    painter.rect_filled(card, 14, colors.surface);
    let edge = card.shrink(border.width / 2.);
    painter.add(egui::Shape::convex_polygon(
        pointer.to_vec(),
        colors.surface,
        Stroke::NONE,
    ));

    // Stroke the rounded card and pointer as one closed outline.
    let radius = 14. - border.width / 2.;
    let mut outline = Vec::with_capacity(39);
    for (corner, (center, next_side)) in [
        (edge.right_top() + egui::vec2(-radius, radius), Side::Right),
        (
            edge.right_bottom() + egui::vec2(-radius, -radius),
            Side::Bottom,
        ),
        (edge.left_bottom() + egui::vec2(radius, -radius), Side::Left),
        (edge.left_top() + egui::vec2(radius, radius), Side::Top),
    ]
    .into_iter()
    .enumerate()
    {
        for step in 0..=8 {
            let angle = (corner as f32 - 1. + step as f32 / 8.) * std::f32::consts::FRAC_PI_2;
            outline.push(center + radius * egui::vec2(angle.cos(), angle.sin()));
        }
        if next_side == placement.side {
            outline.extend(pointer);
        }
    }
    painter.add(egui::Shape::closed_line(outline, border));
}

fn header(ui: &mut egui::Ui, content: Rect, summary: &Summary, colors: Palette) {
    let height = 18.;
    let details_width = if summary.details.is_empty() {
        0.
    } else {
        content.width() * 0.46
    };
    let name = Rect::from_min_size(
        content.min,
        egui::vec2(content.width() - details_width, height),
    );
    ui.put(
        name,
        egui::Label::new(
            RichText::new(&summary.name)
                .size(text_size::BODY)
                .semibold()
                .color(colors.ink),
        )
        .truncate()
        .halign(egui::Align::Min),
    )
    .on_hover_text(&summary.name);
    if details_width > 0. {
        let details =
            Rect::from_min_max(name.right_top(), egui::pos2(content.right(), name.bottom()));
        ui.put(
            details,
            egui::Label::new(
                RichText::new(&summary.details)
                    .size(text_size::SECONDARY)
                    .color(colors.muted),
            )
            .truncate()
            .halign(egui::Align::Max),
        )
        .on_hover_text(&summary.details);
    }
}

fn dimension_input(
    ui: &mut egui::Ui,
    cell: Rect,
    id: egui::Id,
    short: &str,
    label: &str,
    display: &str,
    editable: bool,
) -> Option<String> {
    let colors = crate::theme::ControlPalette::for_ui(ui);
    ui.painter().rect(
        cell,
        8,
        colors.surface,
        Stroke::new(1., colors.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        cell.min + egui::vec2(8., 5.),
        Align2::LEFT_TOP,
        short,
        FontId::proportional(text_size::SMALL),
        colors.muted,
    );
    let field = Rect::from_min_max(
        cell.min + egui::vec2(7., 15.),
        cell.max - egui::vec2(7., 4.),
    );
    dimension_field(ui, id, display, editable, |ui, field_edit| {
        let response = ui
            .put(
                field,
                field_edit
                    .font(FontId::proportional(text_size::SUBTITLE))
                    .text_color(if editable { colors.ink } else { colors.muted })
                    .desired_width(field.width())
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO),
            )
            .on_hover_text(label);
        if editable && (response.has_focus() || response.hovered()) {
            ui.painter().rect_stroke(
                cell,
                8,
                colors.outline(response.widget_state()),
                egui::StrokeKind::Inside,
            );
        }
        response
    })
}

pub(super) fn dimension_field(
    ui: &mut egui::Ui,
    id: egui::Id,
    display: &str,
    editable: bool,
    layout: impl FnOnce(&mut egui::Ui, egui::TextEdit<'_>) -> egui::Response,
) -> Option<String> {
    let draft_id = egui::Id::unique(DIMENSION_DRAFT);
    let event_filter = egui::EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        escape: true,
        ..Default::default()
    };
    let draft = ui
        .data(|data| data.get_temp::<DimensionDraft>(draft_id))
        .filter(|draft| draft.id == id);
    let was_focused = editable && ui.memory(|memory| memory.has_focus(id));
    let mut value = draft
        .as_ref()
        .map_or_else(|| display.to_owned(), |draft| draft.value.clone());
    let field = egui::TextEdit::singleline(&mut value)
        .id(id)
        .align(Align2::LEFT_CENTER)
        .interactive(editable)
        .event_filter(event_filter)
        .char_limit(precision::MAX_INPUT_LEN);
    let response = layout(ui, field);
    if response.gained_focus() {
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::select_all_str(&value)));
            state.store(ui.ctx(), id);
        }
    }
    if response.has_focus() {
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, event_filter));
        ui.data_mut(|data| {
            data.insert_temp(
                draft_id,
                DimensionDraft {
                    id,
                    value: value.clone(),
                },
            )
        });
    } else if draft.is_some() {
        ui.data_mut(|data| data.remove::<DimensionDraft>(draft_id));
    }
    (was_focused
        && value != display
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Enter)))
    .then_some(value)
}

fn footer(
    ui: &mut egui::Ui,
    content: Rect,
    summary: &Summary,
    app: &BenchUpApp,
    writable: bool,
    colors: Palette,
) -> Option<Action> {
    let button_gap = 3.;
    let step = BUTTON_SIZE + button_gap;
    let button_rect = |x| {
        Rect::from_min_size(
            egui::pos2(x, content.bottom() - BUTTON_SIZE),
            Vec2::splat(BUTTON_SIZE),
        )
    };
    let mut action = None;
    let editable = writable && !summary.protected && !summary.hidden;
    let right = content.right() - 4. * step + button_gap;
    let materials = &app.selection_toolbar.materials;
    let model = &app.doc.model;
    let catalog = &app.general_settings.stock;
    let material_editable = editable && summary.has_parts;
    let choice_count = materials.len() + usize::from(summary.has_parts);
    let capacity = ((right - content.left()) / step).floor() as usize;
    // The last place is the menu with the wood species and every material by name.
    let inline_count = choice_count.min(capacity.saturating_sub(1));
    let choices = materials
        .iter()
        .copied()
        .map(Some)
        .chain(summary.has_parts.then_some(None));
    for (index, id) in choices.take(inline_count).enumerate() {
        let rect = button_rect(content.left() + index as f32 * step);
        let (label, color, selected) = if let Some(id) = id {
            let material = &model.stock_materials[&id];
            (
                format!(
                    "{} · {}",
                    tr!("app.assign_stock_material"),
                    typed_material_label(catalog, id, material)
                ),
                Some(catalog.wood_color(Some(id), material)),
                summary.material == Some(id),
            )
        } else {
            (
                tr!("stock_settings.unassigned").to_owned(),
                None,
                summary.unassigned,
            )
        };
        let response = compact_button(ui, rect, ("material", id), &label, material_editable);
        if let Some(color) = color {
            ui.painter().rect(
                rect.shrink(2.),
                6,
                color,
                Stroke::new(1., Color32::from_white_alpha(32)),
                egui::StrokeKind::Inside,
            );
        } else {
            let swatch = rect.shrink(4.);
            let stroke = Stroke::new(1.25, colors.muted);
            ui.painter()
                .rect_stroke(swatch, 4, stroke, egui::StrokeKind::Inside);
            ui.painter()
                .line_segment([swatch.left_bottom(), swatch.right_top()], stroke);
        }
        if response.hovered() || response.has_focus() || selected {
            ui.painter().rect_stroke(
                rect,
                8,
                Stroke::new(1.5, colors.ink),
                egui::StrokeKind::Inside,
            );
        }
        if response.clicked() && !selected {
            action = Some(Action::AssignMaterial(id));
        }
    }
    if summary.has_parts || choice_count > inline_count {
        let rect = button_rect(content.left() + inline_count as f32 * step);
        let label = tr!("design.project_materials");
        let response = compact_button(ui, rect, "more_materials", label, material_editable);
        for x in [-5., 0., 5.] {
            ui.painter()
                .circle_filled(rect.center() + egui::vec2(x, 0.), 1.5, colors.muted);
        }
        if material_editable {
            crate::menu::popup(&response)
                .accessible_name(label)
                .gap(5.)
                .show(|ui| {
                    let max_height = (ui.ctx().content_rect().height() * 0.5).min(360.);
                    ui.set_width(content.width());
                    egui::ScrollArea::vertical()
                        .max_height(max_height)
                        .show(ui, |ui| {
                            ui.text_weak(tr!("selection_toolbar.wood_species"));
                            for species in benchup_core::wood_species::ALL {
                                let Some(kind) = stock_settings::WoodType::from_species(species.shader_id) else {
                                    continue;
                                };
                                let [r, g, b] = kind.appearance().0;
                                let swatch = stock_settings::wood_swatch(Color32::from_rgb(r, g, b));
                                if ui.add(egui::Button::new((swatch, kind.label()))).clicked() {
                                    action = Some(Action::AssignSpecies(species));
                                }
                            }
                            ui.separator();
                            ui.text_weak(label);
                            for &id in materials {
                                let material = &model.stock_materials[&id];
                                let swatch = stock_settings::wood_swatch(
                                    catalog.wood_color(Some(id), material),
                                );
                                let selected = summary.material == Some(id);
                                if ui
                                    .add(
                                        egui::Button::new((swatch, typed_material_label(catalog, id, material)))
                                            .selected(selected)
                                            .wrap(),
                                    )
                                    .clicked()
                                    && !selected
                                {
                                    action = Some(Action::AssignMaterial(Some(id)));
                                }
                            }
                            if ui
                                .selectable_label(
                                    summary.unassigned,
                                    tr!("stock_settings.unassigned"),
                                )
                                .clicked()
                                && !summary.unassigned
                            {
                                action = Some(Action::AssignMaterial(None));
                            }
                        });
                });
        }
    }

    let visibility = if summary.hidden {
        (ContextAction::Unhide, "eye", tr!("outliner.show"), writable)
    } else {
        (
            ContextAction::Hide,
            "eye_closed",
            tr!("context_menu.hide"),
            editable,
        )
    };
    let lock = if summary.locked {
        (
            ContextAction::Unlock,
            "unlock",
            tr!("context_menu.unlock"),
            writable && !summary.hidden,
        )
    } else {
        (
            ContextAction::Lock,
            "lock",
            tr!("context_menu.lock"),
            writable && !summary.hidden,
        )
    };
    for (index, (command, icon, label, enabled)) in [
        visibility,
        (ContextAction::Copy, "copy", tr!("context_menu.copy"), true),
        (
            ContextAction::Duplicate,
            "duplicate",
            tr!("context_menu.duplicate"),
            editable,
        ),
        lock,
    ]
    .into_iter()
    .enumerate()
    {
        let rect = button_rect(right + index as f32 * step);
        let response = compact_button(ui, rect, ("action", index), label, enabled);
        let color = if response.hovered() || response.has_focus() {
            colors.ink
        } else {
            colors.muted
        };
        icons::line_icon(
            ui.painter(),
            rect.center(),
            icon,
            if enabled {
                color
            } else {
                color.gamma_multiply(0.45)
            },
        );
        if response.clicked() {
            action = Some(Action::Command(command));
        }
    }
    action
}

pub(super) fn material_label(material: &StockMaterial) -> String {
    let [thickness, width, length] = material.dimensions.map(|value| value as f64 / 10.);
    tr!("stock_settings.mm", material.name, thickness, width, length)
}

/// The label with the wood type, for stock whose name does not say what wood it is.
pub(super) fn typed_material_label(catalog: &stock_settings::Settings, id: MaterialId, material: &StockMaterial) -> String {
    let name = stock_settings::typed_name(&material.name, catalog.wood_kind(Some(id), material));
    material_label(&StockMaterial { name, ..material.clone() })
}

fn compact_button(
    ui: &mut egui::Ui,
    rect: Rect,
    key: impl egui::AsIdSalt,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.make_persistent_id(key),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && (response.hovered() || response.has_focus()) {
        let colors = ControlPalette::for_ui(ui);
        ui.painter().rect_filled(rect, 6, colors.hover);
        colors.paint_focus(ui, &response, 6);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    response.on_hover_text(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_toolbar_resizes_a_rotated_group_along_its_own_axes() {
        let mut model = Model::default();
        let corners = [
            DVec3::ZERO,
            DVec3::X * 4.,
            DVec3::new(4., 2., 0.),
            DVec3::Y * 2.,
        ];
        for index in 0..4 {
            model
                .add_edge(corners[index], corners[(index + 1) % 4])
                .unwrap();
        }
        let group = model
            .make_object(&model.selectable_entities(), false, "Apron")
            .unwrap();
        let selected = BTreeSet::from([group]);
        model
            .rotate_selection(&selected, DVec3::ZERO, DVec3::Z, 35.)
            .unwrap();

        let summary = Summary::new(&model, &selected, 0).unwrap();
        assert_eq!(summary.name, "Apron");
        assert_eq!(summary.axes, [0, 1, 2]);
        let (lo, hi) = summary.bounds;
        let center = summary.basis * ((lo + hi) * 0.5);
        model
            .scale_selection_in_basis(&selected, center, summary.basis, DVec3::new(1.5, 1., 1.))
            .unwrap();
        let (new_lo, new_hi) = model
            .selection_bounds_in_basis(&selected, summary.basis)
            .unwrap();
        assert!((new_hi - new_lo).abs_diff_eq(DVec3::new(6., 2., 0.), 1e-9));
        assert!((new_lo + new_hi).abs_diff_eq(lo + hi, 1e-9));
        model.validate().unwrap();
    }

    #[test]
    fn selection_toolbar_hide_clears_selection() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        app.selected = BTreeSet::from([edge]);

        app.apply_selection_toolbar_action(&ctx, Action::Command(ContextAction::Hide));
        assert!(app.doc.model.is_hidden(edge));
        assert!(app.selected.is_empty());

        // Hidden entities can be selected again in the Parts tree.
        app.selected.insert(edge);
        app.apply_selection_toolbar_action(&ctx, Action::Command(ContextAction::Unhide));
        assert!(!app.doc.model.is_hidden(edge));
        assert_eq!(app.selected, BTreeSet::from([edge]));
    }

    #[test]
    fn selection_toolbar_offers_every_project_material_with_the_assigned_ones_first() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = &mut app.doc.model;
        let oak = MaterialId::new_v4();
        let walnut = MaterialId::new_v4();
        let unused = MaterialId::new_v4();
        for (id, name) in [(oak, "Oak"), (walnut, "Walnut"), (unused, "Maple")] {
            model.stock_materials.insert(
                id,
                StockMaterial {
                    name: name.into(),
                    dimensions: [190, 900, 12000],
                    species: None,
                },
            );
        }
        assert_eq!(offered_materials(model), [unused, oak, walnut]);
        let mut parts = Vec::new();
        for (index, material) in [Some(walnut), Some(oak), Some(oak), None]
            .into_iter()
            .enumerate()
        {
            let start = DVec3::Y * index as f64;
            let edge = model.add_edge(start, start + DVec3::X).unwrap();
            let part = model
                .make_object(&BTreeSet::from([edge]), false, "Part")
                .unwrap();
            model.objects.get_mut(&part).unwrap().stock_material_id = material;
            parts.push(part);
        }
        assert_eq!(offered_materials(model), [oak, walnut, unused]);

        let target = parts[3];
        app.selected.insert(target);
        app.apply_selection_toolbar_action(&ctx, Action::AssignMaterial(Some(oak)));
        assert_eq!(app.doc.model.objects[&target].stock_material_id, Some(oak));
        assert!(app.doc.model.face_colors.is_empty());
        assert_eq!(app.doc.history.position(), 1);
        app.undo(&ctx, false);
        assert_eq!(app.doc.model.objects[&target].stock_material_id, None);

        app.doc.model.locked.insert(target);
        app.selected.insert(target);
        app.apply_selection_toolbar_action(&ctx, Action::AssignMaterial(Some(walnut)));
        assert_eq!(app.doc.model.objects[&target].stock_material_id, None);

        app.selected = BTreeSet::from([parts[0], parts[1]]);
        assert!(
            !Summary::new(&app.doc.model, &app.selected, 0)
                .unwrap()
                .unassigned
        );
        app.apply_selection_toolbar_action(&ctx, Action::AssignMaterial(None));
        assert!(
            Summary::new(&app.doc.model, &app.selected, 1)
                .unwrap()
                .unassigned
        );
        assert_eq!(offered_materials(&app.doc.model), [oak, unused, walnut]);
        app.undo(&ctx, false);
        assert_eq!(
            app.doc.model.objects[&parts[0]].stock_material_id,
            Some(walnut)
        );
        assert_eq!(
            app.doc.model.objects[&parts[1]].stock_material_id,
            Some(oak)
        );
    }

    #[test]
    fn choosing_a_species_reaches_the_parts_of_a_group_at_their_own_sizes() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = &mut app.doc.model;
        let walnut = MaterialId::new_v4();
        model.stock_materials.insert(walnut, StockMaterial { name: "Walnut".into(), dimensions: [330, 330, 20000], species: None });
        let mut parts = BTreeSet::new();
        for (index, length) in [0.5, 0.5, 0.75].into_iter().enumerate() {
            let before = model.root_entities();
            let y = index as f64;
            let corners = [(0., 0.), (length, 0.), (length, 0.033), (0., 0.033), (0., 0.)];
            model.draw_polyline(&corners.map(|(x, dy)| DVec3::new(x, y + dy, 0.)), false).unwrap();
            let face = *model.faces.keys().max().unwrap();
            model.push_pull(face, 0.033).unwrap();
            let created = model.root_entities().difference(&before).copied().collect();
            let part = model.make_object(&created, false, "Leg").unwrap();
            model.objects.get_mut(&part).unwrap().stock_material_id = Some(walnut);
            parts.insert(part);
        }
        let chair = model.make_object(&parts, false, "Chair").unwrap();
        // Grouping gives the parts new ids.
        let parts: Vec<_> = model.objects.keys().copied().filter(|&id| model.parent(id) == Some(chair)).collect();
        assert_eq!(parts.len(), 3);
        let spruce = benchup_core::wood_species::find("spruce").unwrap();
        app.selected = BTreeSet::from([chair]);
        app.apply_selection_toolbar_action(&ctx, Action::AssignSpecies(spruce));
        let stock = |app: &BenchUpApp, id: u64| app.doc.model.objects[&id].stock_material_id;
        let mut sizes = Vec::new();
        for &part in &parts {
            let material = &app.doc.model.stock_materials[&stock(&app, part).unwrap()];
            assert_eq!(material.species.as_deref(), Some("spruce"));
            sizes.push(material.dimensions);
        }
        sizes.sort_unstable();
        assert_eq!(sizes, [[330, 330, 5000], [330, 330, 5000], [330, 330, 7500]]);
        // Equal parts share a stock, the group itself has none, and it is one undo step.
        assert_eq!(app.doc.model.stock_materials.len(), 3);
        assert_eq!(stock(&app, chair), None);
        app.undo(&ctx, false);
        assert!(parts.iter().all(|&part| stock(&app, part) == Some(walnut)));
    }

    #[test]
    fn stock_labels_add_the_wood_type_only_when_the_name_lacks_it() {
        use stock_settings::{WoodType, typed_name};
        assert_eq!(typed_name("Wood stock", WoodType::Pine), "Wood stock · Scots pine");
        assert_eq!(typed_name("Norway spruce", WoodType::Spruce), "Norway spruce");
        assert_eq!(typed_name("Wood stock", WoodType::Unspecified), "Wood stock");
    }

    #[test]
    fn selection_toolbar_places_the_card_above_or_below_within_the_viewport() {
        let available = Rect::from_min_max(egui::pos2(8., 45.), egui::pos2(318., 435.));
        let bottom_right = Rect::from_min_size(egui::pos2(286., 300.), egui::vec2(30., 50.));
        let above = card_position(bottom_right, available, egui::vec2(WIDTH, HEIGHT), None, &[]).unwrap();
        assert_eq!(above.position.x + WIDTH, available.right());
        assert!(above.position.y + HEIGHT < bottom_right.top());
        assert_eq!(above.side, Side::Bottom);
        let card = Rect::from_min_size(above.position, egui::vec2(WIDTH, HEIGHT));
        assert_eq!(above.pointer(card, 1.).unwrap()[1].x, card.center().x);
        let top_left = Rect::from_min_size(egui::pos2(5., 60.), egui::vec2(30., 50.));
        let below = card_position(top_left, available, egui::vec2(WIDTH, HEIGHT), None, &[]).unwrap();
        assert_eq!(below.position.x, available.left());
        assert!(below.position.y > top_left.bottom());
        assert_eq!(below.side, Side::Top);
        let card = Rect::from_min_size(below.position, egui::vec2(WIDTH, HEIGHT));
        assert_eq!(below.pointer(card, 1.).unwrap()[1].x, card.center().x);
    }

    #[test]
    fn selection_toolbar_uses_either_side_when_parts_block_above_and_below() {
        let rect = |left, top, right, bottom| {
            Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom))
        };
        let available = rect(8., 45., 1092., 455.);
        let selection = rect(510., 210., 590., 290.);
        let above = rect(510., 45., 590., 205.);
        let below = rect(510., 295., 590., 455.);
        for (blocking_side, pointer_side, tip_x) in [
            (
                rect(8., 45., 500., 455.),
                Side::Left,
                selection.right() + 3.,
            ),
            (
                rect(600., 45., 1092., 455.),
                Side::Right,
                selection.left() - 3.,
            ),
        ] {
            let obstacles = [above, below, blocking_side];
            let placement = card_position(selection, available, egui::vec2(WIDTH, HEIGHT), None, &obstacles).unwrap();
            let card = Rect::from_min_size(placement.position, egui::vec2(WIDTH, HEIGHT));
            assert_eq!(placement.side, pointer_side);
            assert!(available.contains_rect(card));
            assert!(
                obstacles
                    .iter()
                    .all(|obstacle| overlap(card, *obstacle) == 0.)
            );
            assert_eq!(
                placement.pointer(card, 1.).unwrap()[1],
                egui::pos2(tip_x, card.center().y)
            );
        }
    }

    #[test]
    fn selection_toolbar_moves_straight_outward_past_overlapping_obstacles() {
        let available = Rect::from_min_size(Pos2::ZERO, egui::vec2(650., 440.));
        let selection = Rect::from_min_max(egui::pos2(280., 320.), egui::pos2(370., 410.));
        let obstacles = [
            Rect::from_min_max(egui::pos2(150., 170.), egui::pos2(205., 310.)),
            Rect::from_min_max(egui::pos2(300., 140.), egui::pos2(380., 180.)),
        ];
        let placement = card_position(selection, available, egui::vec2(WIDTH, HEIGHT), None, &obstacles).unwrap();
        let card = Rect::from_min_size(placement.position, egui::vec2(WIDTH, HEIGHT));
        assert_eq!(placement.side, Side::Bottom);
        assert_eq!(card.bottom(), obstacles[1].top());
        let tip_x = placement.pointer(card, 1.).unwrap()[1].x;
        assert_eq!(tip_x, card.center().x);
        assert_eq!(tip_x, selection.center().x);
    }

    #[test]
    fn selection_toolbar_stays_near_the_part_when_no_aligned_position_is_clear() {
        let available = Rect::from_min_size(Pos2::ZERO, egui::vec2(650., 440.));
        let selection = Rect::from_min_max(egui::pos2(280., 320.), egui::pos2(370., 410.));
        let obstacle = Rect::from_min_max(egui::pos2(150., 0.), egui::pos2(205., 310.));
        let placement = card_position(selection, available, egui::vec2(WIDTH, HEIGHT), None, &[obstacle]).unwrap();
        let card = Rect::from_min_size(placement.position, egui::vec2(WIDTH, HEIGHT));
        assert_eq!(placement.side, Side::Bottom);
        assert_eq!(card.bottom(), selection.top() - ANCHOR_GAP);
        assert_eq!(card.center().x, selection.center().x);
        assert!(overlap(card, obstacle) > 0.);
    }
}
