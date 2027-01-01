use benchup_core::{UnitSettings, tr};
use super::*;
use crate::inspector_table::inspector_field;
use crate::theme::{JOINERY_PART_COLORS, warning_colors};
use benchup_core::connections::{Connection, ConnectionOperation};
use benchup_core::joinery::{GeometryEvaluation, JoineryExtension, JointKind, JointSettings, KeepEnd, TrimBoard};
use std::collections::BTreeMap;

#[path = "joinery_preview.rs"]
mod saved_preview;
#[path = "joinery_actions.rs"]
mod actions;
#[path = "joinery_contacts.rs"]
mod contacts;
pub(super) use contacts::adjoining_boards;
#[path = "joinery_inspection.rs"]
mod inspection;
#[path = "joinery_palette.rs"]
mod palette;
pub(super) use palette::move_arrows;
#[path = "joinery_stage_editor.rs"]
mod stage_editor;
#[path = "joinery_location.rs"]
mod location;
#[path = "joint_highlight.rs"]
mod highlight;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub settings: JointSettings,
    pub reverse: bool,
    pub search: String,
    pub contacts_search: String,
    pub selected_joints_search: String,
    pub apply_matching: bool,
    pub create_overlap: bool,
    pub orbit: bool,
}
impl Preferences {
    pub fn sanitize(&mut self) {
        if !self.settings.valid() {
            self.settings = Default::default();
        }
    }
}
#[derive(Default)]
pub(super) struct Dialog {
    contacts: Option<contacts::ContactList>,
    initial_creation: Option<(JointSettings, bool)>,
    // Base order before applying the user's Swap checkbox, local to this pair.
    pocket_order: Option<[u64; 2]>,
    peer_count: usize,
    saved_edit: Option<SavedEdit>,
    matching: Vec<Peer>,
    inspection: Option<inspection::Inspection>,
    framed_members: Option<[u64; 2]>,
    pub(super) separation: f64,
    orientations: OrientationCache,
    diagnostics: EditorDiagnostics,
    pub members: Option<[u64; 2]>,
    preview: Option<Preview>,
    pending: Option<saved_preview::Pending>,
}
struct SavedEdit {
    id: u64,
    original: Connection,
    members: [u64; 2],
    settings: JointSettings,
}

impl SavedEdit {
    fn from_connection(id: u64, joint: &Connection) -> Option<Self> {
        let ConnectionOperation::Joinery(settings) = &joint.operation else { return None; };
        Some(Self {
            id,
            original: joint.clone(),
            members: joint.members,
            settings: settings.clone(),
        })
    }
}

#[derive(Clone)]
pub(super) struct JointDetail {
    pub model: std::sync::Arc<Model>,
    members: [u64; 2],
    vertices: [std::sync::Arc<[u64]>; 2],
    travel: DVec3,
    pub(super) connectors: std::sync::Arc<BTreeSet<u64>>,
    pub(super) stock: benchup_core::joinery::JoineryOptions,
}

fn joint_travel(stock: benchup_core::joinery::JoineryOptions, axis: usize) -> DVec3 {
    let overlap = stock.overlap();
    let mut local = DVec3::ZERO;
    let direction = if stock.forward(axis) { -1. } else { 1. };
    local[axis] = direction * (overlap.bounds.1 - overlap.bounds.0).length() * 0.8;
    overlap.frame.world(local)
}

impl JointDetail {
    pub fn pose(&self, amount: f64) -> renderer::JointPose {
        renderer::JointPose { members: self.members, first_offset: self.travel * (0.5 * amount) }
    }

    // Translucency and section clipping need the posed surfaces in model space.
    // Move only the two clipped copies, reusing the cached machining.
    pub fn posed(&self, ctx: &egui::Context, amount: f64) -> std::sync::Arc<Model> {
        if amount == 0. { return self.model.clone(); }
        type Pose = (std::sync::Arc<Model>, f64, std::sync::Arc<Model>);
        let id = egui::Id::unique("joinery_detail_pose");
        if let Some((_, _, posed)) = ctx.data(|d| d.get_temp::<Pose>(id))
            .filter(|(base, t, _)| std::sync::Arc::ptr_eq(base, &self.model) && *t == amount) {
            return posed;
        }
        let mut copy = (*self.model).clone();
        for ((member, vertices), offset) in self.members.into_iter().zip(&self.vertices).zip(self.pose(amount).offsets()) {
            // Precision rendering samples grain in the board's local frame.
            if let Some(board) = copy.objects.get_mut(&member) {
                board.transform.get_or_insert_with(Default::default).translation += offset;
            }
            for id in vertices.iter() {
                copy.vertices.get_mut(id).unwrap().position += offset;
            }
        }
        let posed = std::sync::Arc::new(copy);
        ctx.data_mut(|d| d.insert_temp(id, (self.model.clone(), amount, posed.clone())));
        posed
    }
}

pub(super) fn detail_view(ctx: &egui::Context, evaluated: &Model, stock: &Model, members: [u64;2], axis: usize,
    revision: u64, preview: Option<&Preview>, connector_settings: Option<&JointSettings>) -> Option<JointDetail> {
    type Cached = ((u64, [u64;2], usize, Option<Vec<Peer>>, Option<JointSettings>), JointDetail);
    let key = (revision, members, axis, preview.map(|p| p.matching.clone()), connector_settings.cloned());
    let id = egui::Id::unique("joinery_exploded_snapshot");
    if let Some((_,detail)) = ctx.data(|d| d.get_temp::<Cached>(id)).filter(|(k,_)| *k == key) {
        return Some(detail);
    }
    let options = stock.prepare_joinery(members).ok()?;
    // Isolate the same joint members in both assembled and exploded views.
    let ids: BTreeSet<_> = members.into_iter().collect();
    let mut model = preview.and_then(|p| p.prepared.as_ref()?.crop.clone())
        .unwrap_or_else(|| evaluated.joint_detail(&ids, options.overlap())
            .unwrap_or_else(|_| evaluated.copy_entities(&ids)));
    // Isolated copies lose their parent chain, including inherited stock.
    for member in members {
        if let Some(board) = model.objects.get_mut(&member)
            && board.stock_material_id.is_none() && board.stock_material.is_none()
        {
            let (id, legacy) = materials_sidebar::inherited_material(stock, member);
            board.stock_material_id = id;
            if id.is_none() { board.stock_material = legacy.cloned(); }
        }
    }
    let vertices = members.map(|member| model.selection_vertices(&BTreeSet::from([member])).into_iter().collect());
    let mut travel = joint_travel(options, axis);
    let mut connectors = BTreeSet::new();
    if let Some(settings) = connector_settings
        && let Ok(parts) = options.connecting_parts(&model, settings)
        && !parts.objects.is_empty()
    {
        // Leave enough room for the longest insert to clear both openings.
        let overlap = options.overlap();
        let seam = (overlap.bounds.0[axis] + overlap.bounds.1[axis]) * 0.5;
        let reach = parts.vertices.values()
            .map(|vertex| (overlap.frame.local(vertex.position)[axis] - seam).abs())
            .fold(0., f64::max);
        travel = travel.normalize_or_zero() * travel.length().max(reach * 2.25);
        let roots = model.paste_entities(&parts, DVec3::ZERO);
        connectors = model.expand_entities(&roots);
    }
    model.finish_joint_detail(stock, members, options.overlap(), &connectors);
    let detail = JointDetail { model: model.into(), members, vertices, stock: options, travel, connectors: connectors.into() };
    ctx.data_mut(|d| d.insert_temp(id,(key,detail.clone())));
    Some(detail)
}

impl Dialog {
    pub(super) fn preview_stock(&self) -> Option<&Model> {
        let preview = self.preview.as_ref()?;
        preview.extension?;
        let (_, geometry) = preview.result.as_ref().ok()?;
        geometry.source.as_ref()
    }

    /// The caller checks the active preview key before replacing viewport stock.
    pub(super) fn preview_model(&self) -> Option<&Model> {
        let (_, geometry) = self.preview.as_ref()?.result.as_ref().ok()?;
        Some(&geometry.result.as_ref()?.model)
    }
}
/// Keep committed-document diagnostics independent from a transient/history
/// viewport model. Sharing one source snapshot would invalidate both each frame.
#[derive(Default)]
struct EditorDiagnostics {
    source: crate::renderer::ModelSnapshot,
    revision: u64,
    source_stamp: Option<(u64, Option<u64>)>,
    errors: Vec<(u64, String)>,
    #[cfg(test)]
    evaluations: usize,
}
impl EditorDiagnostics {
    fn update_for_revision(&mut self, source: &Model, geometry: Option<&mut GeometryCache>, revision: u64) {
        let stamp = (revision, source.edit_context);
        if self.source_stamp == Some(stamp) { return; }
        self.update(source, geometry);
        self.source_stamp = Some(stamp);
    }
    fn update(&mut self, source: &Model, geometry: Option<&mut GeometryCache>) {
        self.source_stamp = None;
        let revision = self.source.update(source);
        if revision == self.revision { return; }
        self.revision = revision;
        self.errors = if let Some(geometry) = geometry {
            geometry.source_errors(source).to_vec()
        } else {
            #[cfg(test)] { self.evaluations += 1; }
            source.evaluate_joinery().errors
        };
    }
}

/// Stock intersection is independent of profile settings. Retain it across
/// dimension edits, and only re-import boards when their geometry changes.
#[derive(Default)]
struct OrientationCache {
    revision: Option<u64>,
    entries: std::collections::BTreeMap<[u64; 2], OrientationEntry>,
    #[cfg(test)]
    builds: usize,
}
struct OrientationEntry {
    source: benchup_core::joinery::BoardSnapshot,
    stock: Option<benchup_core::joinery::JoineryOptions>,
    extension: Option<JoineryExtension>,
    settings: JointSettings,
    supported: Vec<(usize, usize)>,
    extended_supported: Vec<(usize, usize)>,
}

impl OrientationEntry {
    fn extension_for(&self, kind: JointKind) -> Option<JoineryExtension> {
        if kind.supports_face_contact() && self.stock.is_some_and(|stock| stock.has_face_contact()) {
            return None;
        }
        self.extension
    }

    fn update_supported(&mut self, settings: &JointSettings) {
        self.supported = self.stock.map_or_else(Vec::new, |stock| stock.supported_axes(settings));
        self.extended_supported = self.extension.map_or_else(Vec::new, |extension| {
            let mut axes = extension.options().supported_axes(settings);
            if let Some(index) = axes.iter().position(|&axes| axes == extension.preferred_orientation) {
                axes[..=index].rotate_right(1);
            }
            axes
        });
    }
}

impl OrientationCache {
    fn supported(&mut self, model: &Model, revision: u64, members: [u64; 2], settings: &JointSettings) -> &[(usize, usize)] {
        if self.revision != Some(revision) {
            self.entries.retain(|members, entry| entry.source.same_geometry(
                &benchup_core::joinery::BoardSnapshot::new(model, *members)));
            self.revision = Some(revision);
        }
        // Retaining stock across relation edits must not accumulate board
        // snapshots indefinitely as the user browses different assemblies.
        if self.entries.len() >= 8 && !self.entries.contains_key(&members) {
            self.entries.clear();
        }
        let entry = self.entries.entry(members).or_insert_with(|| {
            let stock = model.prepare_joinery(members).ok();
            #[cfg(test)] { self.builds += 1; }
            let mut entry = OrientationEntry {
                source: benchup_core::joinery::BoardSnapshot::new(model, members),
                stock,
                extension: stock.is_none_or(|stock| stock.has_face_contact())
                    .then(|| model.touching_joinery_extension(members)).flatten(),
                settings: settings.clone(),
                supported: Vec::new(),
                extended_supported: Vec::new(),
            };
            entry.update_supported(settings);
            entry
        });
        if entry.settings != *settings {
            entry.update_supported(settings);
            entry.settings = settings.clone();
        }
        &entry.supported
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Peer {
    Edit(u64),
    Create([u64; 2]),
}

impl Peer {
    fn editable(self, app: &BenchUpApp, ctx: &egui::Context) -> bool {
        let model = &app.doc.model;
        let members = match self {
            Self::Edit(id) => {
                let Some(c) = model.connections.get(&id) else { return false; };
                c.members
            }
            Self::Create(pair) => pair,
        };
        let pair = BTreeSet::from(members);
        members
            .iter()
            .all(|&id| model.connection_member_in_context(id) && !model.is_hidden(id))
            && !model.selection_protected(&pair)
            && app.shared_fastener_edit_allowed(ctx, &pair)
    }
}

pub(super) struct Preview {
    prepared: Option<saved_preview::Prepared>,
    extension: Option<JoineryExtension>,
    matching: Vec<Peer>,
    source: Model,
    members: [u64; 2],
    settings: JointSettings,
    result: Result<(u64, GeometryCache), String>,
}
/// Cache by source geometry, including transient Move previews. Camera changes
/// do not repeat boolean operations; every actual board move invalidates it.
#[derive(Default)]
pub(super) struct GeometryCache {
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<std::thread::JoinHandle<GeometryCache>>,
    pub prepared_shadows: Option<(benchup_core::DisplaySettings, crate::shadows::ShadowCache)>,
    evaluation: benchup_core::joinery::EvaluationCache,
    region_cache: std::collections::BTreeMap<u64, CachedRegion>,
    // Also invalidate the picking mesh when a pull modifies the result in place.
    revision: u64,
    source_errors: Option<Vec<(u64, String)>>,
    #[cfg(test)]
    diagnostic_evaluations: usize,
    source: Option<Model>,
    scope: JoineryScope,
    render_source_stamp: Option<(u64, Option<u64>, JoineryScope)>,
    regions: Vec<(u64, highlight::Region)>,
    pub result: Option<GeometryEvaluation>,
    faces: crate::renderer::FaceCache,
    entities: crate::renderer::EntityCache,
    picking: crate::picking::PickingCache,
}

struct CachedRegion {
    source: benchup_core::joinery::BoardSnapshot,
    evaluated: benchup_core::joinery::BoardSnapshot,
    settings: JointSettings,
    region: highlight::Region,
}

fn stage_board_name(model: &Model, id: u64) -> String {
    match model.objects.get(&id).map(|part| part.name.trim()) {
        Some(name) if !name.is_empty() => tr!("joinery.named_board", name = name, id = id),
        _ => tr!("outliner.entity_number", id = id),
    }
}

/// Joint controls follow the current assembly. Stock editing uses the same
/// scope to suspend assembly cuts while an individual board is open.
pub(super) fn joint_in_view(model: &Model, connection: &Connection) -> bool {
    model.edit_context.is_none()
        || connection.members.iter().all(|member| model.entity_in_context(*member) == Some(*member))
}

pub(super) fn scope_joints_for_view(source: &mut Model) {
    if source.edit_context.is_none() {
        return;
    }
    let excluded: Vec<_> = source.connections.iter()
        .filter(|(_, connection)| matches!(connection.operation, ConnectionOperation::Joinery(_))
            && !joint_in_view(source, connection))
        .map(|(&id, _)| id)
        .collect();
    for id in excluded {
        source.connections.remove(&id);
    }
}

impl GeometryCache {
    pub(super) fn clear_removed_connections(&mut self) {
        if self.source.as_ref().is_some_and(|source| !source.connections.is_empty() || !source.routes.is_empty()) {
            *self = Self::default();
        }
    }
    /// Keep hover and drawing on the same machined mesh. A pointer move on
    /// an independent part needs neither a worker nor new joint highlights.
    pub(super) fn pull_preview(&mut self, source: &Model, group: Option<u64>) -> Option<&Model> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.pending.is_some() { return None; }
        if self.scope != JoineryScope::EditContext { return None; }
        let previous = self.source.as_mut()?;
        let result = self.result.as_mut()?;
        if previous != source {
            if !result.update_pull_preview(previous, source, group) { return None; }
            previous.clone_from(source);
            self.revision = self.revision.wrapping_add(1);
            self.render_source_stamp = None;
            self.prepared_shadows = None;
        }
        Some(&result.model)
    }

    /// Keep one in-flight machining job during a gesture. Completed previews
    /// are adopted in order; the next job uses the newest pointer position,
    /// rather than queuing every intermediate position. Exact picking and the
    /// end of a gesture synchronize through update().
    pub fn update_render(&mut self, source: &Model, scope: JoineryScope, transient: bool, ctx: &egui::Context,
        display: &benchup_core::DisplaySettings, shadows: &crate::shadows::ShadowCache,
        committed_revision: Option<u64>) {
        let stamp = committed_revision.map(|revision| (revision, source.edit_context, scope));
        // A document revision already tracks the geometry and routing inputs.
        // Include scope because opening stock does not change that revision.
        if stamp.is_some() && self.render_source_stamp == stamp {
            return;
        }
        self.render_source_stamp = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.pending.as_ref().is_some_and(|job| job.is_finished()) {
                self.finish_pending();
            }
            if transient && self.result.is_some() && self.scope == scope {
                if self.pending.is_none() && self.source.as_ref() != Some(source) {
                    let source = source.clone();
                    let display = display.clone();
                    let mut shadows = shadows.clone();
                    let mut worker = Self {
                        evaluation: std::mem::take(&mut self.evaluation),
                        region_cache: std::mem::take(&mut self.region_cache),
                        faces: std::mem::take(&mut self.faces),
                        entities: std::mem::take(&mut self.entities),
                        revision: self.revision,
                        ..Default::default()
                    };
                    self.pending = Some(benchup_core::i18n::spawn_localized(move || {
                        worker.update_in_scope(&source, scope);
                        let model = &worker.result.as_ref().unwrap().model;
                        worker.faces.update_for_revision(model, worker.revision);
                        worker.entities.update_for_revision(model, worker.revision);
                        shadows.update(&worker.faces, &worker.entities, &display);
                        worker.prepared_shadows = Some((display, shadows));
                        worker
                    }));
                }
                if self.pending.is_some() { ctx.request_repaint(); }
                return;
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (transient, ctx, display, shadows);
        self.update_in_scope(source, scope);
        self.render_source_stamp = stamp;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_pending(&mut self) {
        if let Some(job) = self.pending.take() {
            if let Ok(worker) = job.join() {
                self.evaluation = worker.evaluation;
                self.region_cache = worker.region_cache;
                self.source = worker.source;
                self.scope = worker.scope;
                self.source_errors = worker.source_errors;
                self.result = worker.result;
                self.regions = worker.regions;
                self.faces = worker.faces;
                self.entities = worker.entities;
                self.prepared_shadows = worker.prepared_shadows;
                self.revision = worker.revision;
            }
        }
    }

    pub fn pick(
        &mut self,
        source: &Model,
        scope: JoineryScope,
        camera: &benchup_core::Camera,
        display: &benchup_core::DisplaySettings,
        size: benchup_core::DVec2,
        pixel: benchup_core::DVec2,
        include_faces: bool,
        annotations: bool,
    ) -> Option<crate::picking::PickHit> {
        let (model, faces, entities, picking) = self.evaluated_picking(source, scope, display);
        let mut hit = picking.pick_hit(model, faces, entities, camera, size, pixel, 8., include_faces, annotations)?;
        let sources = &model.routing_appearance.sources;
        hit.primitive = sources.get(&hit.primitive).copied().unwrap_or(hit.primitive);
        let target = if source.contains_entity(&hit.target) {
            hit.target
        } else {
            *sources.get(&hit.target)?
        };
        hit.target = source.entity_in_context(target)?;
        Some(hit)
    }

    pub(super) fn evaluated_picking(
        &mut self,
        source: &Model,
        scope: JoineryScope,
        display: &benchup_core::DisplaySettings,
    ) -> (&Model, &renderer::FaceCache, &renderer::EntityCache, &mut crate::picking::PickingCache) {
        self.update_in_scope(source, scope);
        let model = &self.result.as_ref().unwrap().model;
        self.faces.update_for_revision(model, self.revision);
        self.entities.update_for_revision(model, self.revision);
        self.picking.set_display(display);
        self.picking.update(&self.faces);
        (model, &self.faces, &self.entities, &mut self.picking)
    }
    fn source_errors(&mut self, source: &Model) -> &[(u64, String)] {
        self.update(source);
        self.source_errors.get_or_insert_with(|| {
            // Viewport evaluation may suspend relations while opening stock.
            // The editor must still validate the saved relations in that case.
            #[cfg(test)] { self.diagnostic_evaluations += 1; }
            source.evaluate_joinery().errors
        })
    }

    pub fn update(&mut self, source: &Model) {
        self.update_in_scope(source, JoineryScope::EditContext);
    }

    fn scoped_source(source: &Model, scope: JoineryScope) -> Option<Model> {
        (scope == JoineryScope::EditContext && source.edit_context.is_some()).then(|| {
            let mut model = source.clone();
            scope_joints_for_view(&mut model);
            model
        })
    }

    // Validate against the same joint cache, suspended connections and derived
    // ID ranges as the viewport. Keep the displayed model intact until commit.
    pub(super) fn evaluate_route_draft(&mut self, source: &Model, scope: JoineryScope) -> GeometryEvaluation {
        #[cfg(not(target_arch = "wasm32"))]
        self.finish_pending();
        let scoped = Self::scoped_source(source, scope);
        self.evaluation.evaluate_view(source, scoped.as_ref().unwrap_or(source))
    }

    pub(super) fn update_in_scope(&mut self, source: &Model, scope: JoineryScope) {
        self.update_geometry(source, scope, None);
    }

    pub(super) fn update_geometry(
        &mut self,
        source: &Model,
        scope: JoineryScope,
        validated: Option<GeometryEvaluation>,
    ) {
        #[cfg(not(target_arch = "wasm32"))]
        self.finish_pending();
        if self.source.as_ref() != Some(source) || self.scope != scope {
            self.render_source_stamp = None;
            self.prepared_shadows = None;
            let scoped = Self::scoped_source(source, scope);
            let viewport_source = scoped.as_ref().unwrap_or(source);
            let evaluation = validated.unwrap_or_else(|| {
                #[cfg(not(target_arch = "wasm32"))]
                let _profile = super::viewport_benchmark::scope("joinery_evaluate");
                self.evaluation.evaluate_view(source, viewport_source)
            });
            self.source_errors = (viewport_source.connections == source.connections
                && viewport_source.routes == source.routes)
                .then(|| evaluation.errors.clone());
            self.revision = self.revision.wrapping_add(1);
            let mut boards = highlight::BoardGeometryCache::default();
            #[cfg(not(target_arch = "wasm32"))]
            let _regions_profile = super::viewport_benchmark::scope("joinery_regions");
            self.region_cache.retain(|id, _| source.connections.contains_key(id));
            self.regions.clear();
            for (&id, connection) in &viewport_source.connections {
                let ConnectionOperation::Joinery(settings) = &connection.operation else { continue };
                if evaluation.errors.iter().any(|(invalid, _)| *invalid == id) { continue; }
                let stock = benchup_core::joinery::BoardSnapshot::new(source, connection.members);
                let machined = benchup_core::joinery::BoardSnapshot::new(&evaluation.model, connection.members);
                let reusable = self.region_cache.get(&id).is_some_and(|entry|
                    entry.settings == *settings && entry.source.same_geometry(&stock)
                        && entry.evaluated.same_geometry(&machined));
                if !reusable {
                    self.region_cache.insert(id, CachedRegion {
                        source: stock, evaluated: machined, settings: settings.clone(),
                        region: highlight::Region::build_cached(source, &evaluation.model,
                            connection.members, settings, &mut boards),
                    });
                }
                self.regions.push((id, self.region_cache[&id].region.clone()));
            }
            self.result=Some(evaluation);
            self.source = Some(source.clone());
            self.scope = scope;
        }
    }
}
fn fraction(ui: &mut egui::Ui, id: &str, label: &str, value: &mut f64) {
    let mut percentage = *value * 100.;
    if inspector_field(ui, id, label, |ui| {
        ui.add(
            egui::DragValue::new(&mut percentage)
                .range(10. ..=90.)
                .suffix(" %"),
        )
    })
    .changed()
    {
        *value = percentage / 100.;
    }
}
fn pocket_dimension(ui: &mut egui::Ui, units: UnitSettings, id: &str, label: &str, value: &mut f64) {
    inspector_field(ui, id, label, |ui| {
        ui.add(precision::length_drag(value, units).range(0.0001..=10.))
    });
}
fn orientation_depth_choices(
    supported: &[(usize, usize)],
    current_width: usize,
) -> [Option<(usize, usize)>; 3] {
    std::array::from_fn(|axis| {
        supported
            .iter()
            .copied()
            .filter(|&(depth, _)| depth == axis)
            .min_by_key(|&(_, width)| width != current_width)
    })
}

fn orientation_axis(
    ui: &mut egui::Ui,
    key: &str,
    label: &str,
    tooltip: &str,
    selected: usize,
    available: [bool; 3],
) -> usize {
    let mut choice = selected;
    inspector_field(ui, key, label, |ui| {
        ui.scope(|ui| {
            crate::theme::segment_group_sized(ui, 2, 22., egui::vec2(6., 2.), |ui| {
                let width = ((ui.available_width() - ui.spacing().item_spacing.x * 2.) / 3.)
                    .floor()
                    .max(0.);
                for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                    let button = egui::Button::new(name)
                        .selected(axis == selected)
                        .min_size(egui::vec2(width, 22.));
                    let response = ui
                        .add_enabled(available[axis], button)
                        .on_hover_text(tooltip)
                        .on_disabled_hover_text(tr!("joinery.orientation_axis_unavailable"));
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::RadioButton,
                            response.enabled(),
                            axis == selected,
                            format!("{label} {name}"),
                        )
                    });
                    if response.clicked() {
                        choice = axis;
                    }
                }
            });
        }).response
    });
    choice
}

fn fields(ui: &mut egui::Ui, units: UnitSettings, settings: &mut JointSettings, model: &Model, members: [u64; 2],
    orientations: &mut OrientationCache, revision: u64, new_joint: bool, extension: Option<JoineryExtension>) {
    #[cfg(not(target_arch = "wasm32"))]
    let _profile = super::viewport_benchmark::scope("joinery_fields");
    orientations.supported(model, revision, members, settings);
    let entry = &orientations.entries[&members];
    let (stock, supported) = if let Some(extension) = extension {
        (Some(extension.options()), &entry.extended_supported)
    } else {
        let stock = entry.stock.filter(|stock| !stock.has_face_contact() || settings.kind.supports_face_contact());
        (stock, &entry.supported)
    };
    // A length retained from another joint can exceed this stock's depth.
    // Keep its orientation selectable so the editor measures the right span
    // and the preview can report the length error.
    let length_agnostic_axes;
    let supported = if supported.is_empty()
        && settings.kind == JointKind::Dovetail
        && settings.dovetail_length.is_some()
        && let Some(stock) = stock
    {
        length_agnostic_axes = stock.supported_axes(&JointSettings {
            dovetail_length: None,
            ..settings.clone()
        });
        &length_agnostic_axes
    } else {
        supported
    };
    let mut selected = (settings.depth_axis, settings.width_axis);
    let contact_error = stock.and_then(|stock| stock.validate_contact(settings).err());
    if (new_joint || contact_error.is_none()) && !supported.contains(&selected) {
        if let Some(pair) = supported.first() { selected = *pair; }
    }
    let axis_frame = stock.map(|stock| {
        if stock.overlap().frame.is_project_aligned() {
            tr!("joinery.orientation_project_axes")
        } else {
            tr!("joinery.orientation_first_board_axes")
        }
    });
    palette::group_separator(ui);
    palette::group_heading(ui, tr!("joinery.orientation"), axis_frame);
    let depth_choices = orientation_depth_choices(supported, selected.1);
    let depth = orientation_axis(
        ui, "joint_orientation_depth", tr!("joinery.orientation_depth_axis"),
        tr!("joinery.orientation_depth_help"), selected.0, depth_choices.map(|pair| pair.is_some()),
    );
    if depth != selected.0 && let Some(pair) = depth_choices[depth] {
        selected = pair;
    }
    selected.1 = orientation_axis(
        ui, "joint_orientation_width", tr!("joinery.orientation_width_axis"),
        tr!("joinery.orientation_width_help"), selected.1,
        std::array::from_fn(|axis| supported.contains(&(selected.0, axis))),
    );
    if supported.is_empty() {
        let screw_error = stock.and_then(|stock| stock.screw_error(settings));
        ui.text_weak(contact_error.or(screw_error).unwrap_or(if stock.is_some() {
            tr!("joinery.no_supported_orientation")
        } else {
            tr!("joinery.no_overlap")
        }));
    } else if !supported.contains(&selected) && let Some(error) = contact_error {
        ui.text_weak(error);
    }
    (settings.depth_axis, settings.width_axis) = selected;
    if !new_joint {
        ui.add_space(4.);
        palette::group_heading(ui, palette::short_label(settings.kind, false), Some(units.length.symbol()));
    }
    let valid_axes = selected.0 < 3 && selected.1 < 3 && selected.0 != selected.1;
    if let Some(stock) = stock.filter(|_| valid_axes && settings.kind == JointKind::MortiseTenon) {
        let (lo, hi) = stock.overlap().bounds;
        let size = hi - lo;
        let [_,b] = stock.board_bounds();
        let d = selected.0;
        let available = if stock.forward(d) { b.1[d]-lo[d] } else { hi[d]-b.0[d] };
        palette::tenon_fields(ui, units, settings, size, available);
    } else {
        if matches!(
            settings.kind,
            JointKind::MortiseTenon | JointKind::TongueGroove | JointKind::Rabbet
        ) {
            fraction(
                ui,
                "joint_width",
                tr!("joinery.profile_width_of_overlap"),
                &mut settings.width_ratio,
            );
        }
        if settings.kind == JointKind::MortiseTenon {
            fraction(
                ui,
                "joint_height",
                tr!("joinery.tenon_height_of_overlap"),
                &mut settings.height_ratio,
            );
        }
    }
    if settings.kind == JointKind::Screw {
        let spacing = stock.filter(|_| valid_axes).and_then(|stock| stock.screw_spacing(settings));
        ui.add_space(3.);
        ui.text_weak(tr!("joinery.screws_note"));
        inspector_field(ui, "joint_screw_count", tr!("joinery.screw_count"), |ui| {
            ui.add(egui::DragValue::new(&mut settings.pocket_count).range(1..=16))
        });
        pocket_dimension(ui, units, "joint_screw_diameter", tr!("joinery.diameter"), &mut settings.pocket_thickness);
        pocket_dimension(ui, units, "joint_screw_length", tr!("joinery.screw_length"), &mut settings.screw_length);
        pocket_dimension(ui, units, "joint_screw_head", tr!("joinery.screw_head"), &mut settings.screw_head);
        if settings.pocket_count > 1 {
            pocket_dimension(ui, units, "joint_screw_end_distance", tr!("joinery.screw_end_distance"), &mut settings.screw_end_distance);
        }
        if let Some(spacing) = spacing {
            inspector_field(ui, "joint_screw_spacing", tr!("joinery.screw_spacing"), |ui| {
                ui.label(units.format_workshop_length(spacing))
            });
        }
    } else if settings.kind.uses_pockets() {
        ui.add_space(3.);
        ui.text_weak(if settings.kind == JointKind::PocketScrew { tr!("joinery.screw_note") } else {tr!("joinery.pocket_layout_note")});
        if matches!(settings.kind, JointKind::Biscuit | JointKind::Domino | JointKind::Dowel | JointKind::PocketScrew) {
            inspector_field(ui, "joint_pocket_count", tr!("joinery.insert_count"), |ui| {
                ui.add(egui::DragValue::new(&mut settings.pocket_count).range(1..=16))
            });
            if !matches!(settings.kind, JointKind::Dowel | JointKind::PocketScrew) { pocket_dimension(ui, units, "joint_pocket_width", tr!("joinery.insert_width"), &mut settings.pocket_width); }
        }
        pocket_dimension(ui, units, "joint_pocket_thickness", if matches!(settings.kind, JointKind::Dowel | JointKind::PocketScrew) { tr!("joinery.diameter") } else { tr!("joinery.slot_thickness") }, &mut settings.pocket_thickness);
        pocket_dimension(ui, units, "joint_pocket_depth", tr!("joinery.depth_per_board"), &mut settings.pocket_depth);
    }
    if settings.kind == JointKind::Finger {
        inspector_field(ui, "joint_fingers", tr!("joinery.fingers_on_first_part"), |ui| {
            ui.add(egui::DragValue::new(&mut settings.fingers).range(2..=16))
        });
    }
    if settings.kind == JointKind::Dovetail {
        let size = stock.filter(|_| valid_axes).map_or(DVec3::ZERO, |stock| {
            let (lo, hi) = stock.overlap().bounds;
            hi - lo
        });
        let span = if valid_axes { size[selected.1] } else { 0. };
        let mut width = settings.dovetail_width.unwrap_or_else(||
            settings.dovetail_layout(span).map_or(0.025, |(_, width)| width));
        // New joints use the same fixed-width mode shown by the editor.
        // Leave saved count-based joints intact until the user edits spacing.
        if new_joint && settings.dovetail_width.is_none() {
            settings.dovetail_width = Some(width);
        }
        if inspector_field(ui, "joint_dovetail_width", tr!("joinery.tail_width"), |ui| {
            ui.add(precision::length_drag(&mut width, units).range(0.0001..=10.).speed(0.0005))
        }).changed() {
            settings.dovetail_width = Some(width);
        }
        if valid_axes && size[selected.0] > 0. {
            let depth = size[selected.0];
            let mut length = settings.dovetail_length.unwrap_or(depth);
            if inspector_field(ui, "joint_dovetail_length", tr!("joinery.tail_length"), |ui| {
                ui.add(precision::length_drag(&mut length, units).range(0.000001..=depth).speed(0.0005))
            }).changed() {
                settings.dovetail_length = (length < depth).then_some(length);
            }
        }
        if inspector_field(ui, "joint_dovetail_pin_width", tr!("joinery.minimum_pin_width"), |ui| {
            ui.add(precision::length_drag(&mut settings.dovetail_pin_width, units).range(0.0001..=10.).speed(0.0005))
                .on_hover_text(tr!("joinery.minimum_wood_left_between_receiving_sockets_after_clearance"))
        }).changed() {
            settings.dovetail_width = Some(width);
        }
        if settings.dovetail_width.is_none() && ui.button(tr!("joinery.fit_maximum_tails"))
            .on_hover_text(tr!("joinery.keep_the_tail_width_and_fit_as_many")).clicked() {
            settings.dovetail_width = Some(width);
        }
        if let Some((count, _)) = settings.dovetail_layout(span) {
            ui.text_weak(if settings.dovetail_width.is_some() {
                tr!("joinery.tails_fit_across_this_joint", count = count)
            } else { tr!("joinery.tails_in_the_saved_layout", count = count) });
        } else if span > 0. {
            ui.text_weak(tr!("joinery.tail_and_pin_widths_must_fit_the_joint"));
        }
        inspector_field(ui, "joint_taper", tr!("joinery.dovetail_angle"), |ui| {
            ui.add(
                precision::angle_drag(&mut settings.taper_degrees, units).range(1. ..=30.),
            )
        });
    }
    clearance_and_trim(ui, settings, units);
}

fn clearance_and_trim(ui: &mut egui::Ui, settings: &mut JointSettings, units: UnitSettings) {
    palette::group_separator(ui);
    palette::group_heading(ui, tr!("joinery.clearance_and_trim"), None);
    inspector_field(ui, "joint_clearance", tr!("joinery.receiver_clearance_per_side"), |ui| {
        ui.add(precision::length_drag(&mut settings.clearance, units).range(0. ..=0.01).speed(0.00001))
    });
    inspector_field(ui, "joint_trim_board", tr!("joinery.trim_excess"), |ui| {
        crate::theme::select_box("joint_trim_board").selected_text(settings.trim.label())
            .show_ui(ui, |ui| {
                for choice in [TrimBoard::None, TrimBoard::First, TrimBoard::Second] {
                    ui.selectable_value(&mut settings.trim, choice, choice.label());
                }
            }).response
            .on_hover_text(tr!("joinery.shorten_the_selected_board_past_the_joint_following"))
    });
    if settings.trim != TrimBoard::None {
        inspector_field(ui, "joint_trim_axis", tr!("joinery.trim_direction"), |ui| {
            let label = |axis: Option<usize>| axis.map_or(tr!("joinery.automatic_longest_axis"), |axis| [tr!("joinery.board_x"), tr!("joinery.board_y"), tr!("joinery.board_z")][axis]);
            crate::theme::select_box("joint_trim_axis").selected_text(label(settings.trim_axis))
                .show_ui(ui, |ui| {
                    for choice in [None, Some(0), Some(1), Some(2)] {
                        ui.selectable_value(&mut settings.trim_axis, choice, label(choice));
                    }
                }).response.on_hover_text(tr!("joinery.direction_in_the_selected_board_s_local_axes"))
        });
        inspector_field(ui, "joint_trim_keep_end", tr!("joinery.keep_end"), |ui| {
            crate::theme::select_box("joint_trim_keep_end").selected_text(settings.keep_end.label())
                .show_ui(ui, |ui| {
                    for choice in [KeepEnd::Lower, KeepEnd::Upper] {
                        ui.selectable_value(&mut settings.keep_end, choice, choice.label());
                    }
                }).response
                .on_hover_text(tr!("joinery.keep_the_lower_or_upper_end_along_the"))
        });
    }
}
pub(super) fn warning(ui: &mut egui::Ui, message: impl Into<String>) {
    let (text, background) = warning_colors(ui.visuals().dark_mode);
    egui::Frame::new().fill(background).corner_radius(4).inner_margin(8).show(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(message.into()).color(text)).wrap());
    });
}
impl BenchUpApp {
    pub(super) fn selected_joint_ids(&self) -> Vec<u64> {
        let model = &self.doc.model;
        if model.connections.is_empty()
            || !self.selected.iter().any(|id| model.objects.contains_key(id))
        {
            return Vec::new();
        }
        let included = model.expand_entities(&self.selected);
        model.connections
            .iter()
            .filter(|(_, connection)| connection.members.iter().any(|id| included.contains(id)))
            .map(|(&id, _)| id)
            .collect()
    }

    pub(super) fn selected_joint_contents(&mut self, ui: &mut egui::Ui, joints: &[u64]) {
        if joints.is_empty() {
            let (title, description) = if self.selected.is_empty() {
                (
                    tr!("app.nothing_selected"),
                    tr!("sidebar.select_parts_to_see_joints"),
                )
            } else if self
                .selected
                .iter()
                .any(|id| self.doc.model.objects.contains_key(id))
            {
                (
                    tr!("sidebar.no_joints"),
                    tr!("sidebar.no_selected_part_joints"),
                )
            } else {
                (
                    tr!("sidebar.no_joints"),
                    tr!("sidebar.select_parts_to_see_joints"),
                )
            };
            crate::empty_state::EmptyState::new(title, description).show(ui);
            return;
        }

        let colors = crate::theme::ControlPalette::for_ui(ui);
        let secondary = crate::theme::PartsTextColors::for_ui(ui);
        let border = Stroke::new(1., Palette::for_ui(ui).border);
        ui.spacing_mut().item_spacing.y = 0.;
        ui.spacing_mut().button_padding.x = 8.;
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.hovered.weak_bg_fill = colors.hover;
        widgets.hovered.bg_stroke = Stroke::NONE;
        widgets.hovered.expansion = 0.;
        widgets.active.expansion = 0.;
        let mut edit = None;
        let query = self.joinery.selected_joints_search.trim().to_lowercase();
        let mut previous_row: Option<Rect> = None;
        for id in joints {
            let Some(connection) = self.doc.model.connections.get(id) else {
                continue;
            };
            let [first, second] = connection.members;
            let part_name = |id| {
                if self.main_section == MainSection::Joinery {
                    return stage_board_name(&self.doc.model, id);
                }
                self.doc
                    .model
                    .objects
                    .get(&id)
                    .map(|part| part.name.trim())
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| tr!("outliner.entity_number", id = id))
            };
            let show_relative = self.main_section != MainSection::Joinery;
            let names = match (
                show_relative && self.selected.contains(&first),
                show_relative && self.selected.contains(&second),
            ) {
                (true, false) => tr!("sidebar.joint_with_part", part = part_name(second)),
                (false, true) => tr!("sidebar.joint_with_part", part = part_name(first)),
                _ => [part_name(first), part_name(second)].join(tr!("app.selection_separator")),
            };
            let (title, icon, editable) = match &connection.operation {
                ConnectionOperation::Joinery(settings) => {
                    (settings.kind.label(), "connections/wood_joinery", true)
                }
                ConnectionOperation::Fasteners(settings) => {
                    (settings.kind.label(), "connections/fasteners", false)
                }
            };
            if !query.is_empty() && !format!("{title} {} {} #{id} #{first} #{second}",
                part_name(first), part_name(second)).to_lowercase().contains(&query) {
                continue;
            }
            if let Some(previous) = previous_row {
                ui.painter().hline(previous.x_range(), previous.bottom() + 2., border);
                ui.add_space(4.);
            }
            let mut text = egui::text::LayoutJob::default();
            text.append(
                title,
                0.,
                egui::TextFormat {
                    font_id: medium(text_size::BODY),
                    color: colors.ink,
                    ..Default::default()
                },
            );
            text.append(
                &format!("\n{names}"),
                0.,
                egui::TextFormat {
                    font_id: FontId::proportional(text_size::SMALL),
                    color: secondary.muted,
                    ..Default::default()
                },
            );
            let badge = egui::Atom::paint(Vec2::splat(28.), move |ui, args| {
                ui.painter().rect_filled(args.rect, 7, colors.subtle);
                icons::sized_line_icon(
                    ui.painter(),
                    args.rect.center(),
                    icon,
                    secondary.muted,
                    20.,
                );
            });
            let button = egui::Button::new((badge, egui::WidgetText::from(text)))
                .min_size(egui::vec2(ui.available_width(), 46.))
                .gap(10.)
                .wrap()
                .corner_radius(8)
                .frame(true)
                .frame_when_inactive(false);
            let button = button.selected(self.main_section == MainSection::Joinery
                && self.joinery_dialog.members.is_some_and(|pair| pair == [first, second] || pair == [second, first]));
            let button = if editable {
                button.right_text(egui::Atom::paint(Vec2::splat(12.), move |ui, args| {
                    let center = args.rect.center();
                    ui.painter().add(egui::Shape::line(
                        [(-1.5, -3.), (1.5, 0.), (-1.5, 3.)]
                            .map(|(x, y)| center + egui::vec2(x, y))
                            .to_vec(),
                        Stroke::new(1., colors.ink),
                    ));
                }))
            } else {
                button.sense(Sense::hover())
            };
            let row = ui.add(button);
            previous_row = Some(row.rect);
            if row.hovered() {
                self.outliner_hover.extend(connection.members);
            }
            if row.clicked() {
                edit = Some(*id);
            }
        }
        if previous_row.is_none() {
            ui.text_weak(tr!("outliner.no_matching_objects"));
        }
        if let Some(id) = edit {
            self.open_saved_joint(id, ui.ctx());
        }
    }

    pub(super) fn stage_joint_list(&mut self, ui: &mut egui::Ui) {
        let locations = self.joint_locations(ui.ctx());
        let model = &self.doc.model;
        let query = self.joinery.search.trim().to_lowercase();
        let mut groups = BTreeMap::<JointKind, Vec<_>>::new();
        for (&id, joint) in &model.connections {
            let ConnectionOperation::Joinery(settings) = &joint.operation else { continue; };
            if !joint_in_view(model, joint) || joint.members.iter().any(|id| model.is_hidden(*id)) { continue; }
            let names = joint.members.map(|id| model.objects.get(&id)
                .map(|part| part.name.trim()).filter(|name| !name.is_empty()).map(str::to_owned)
                .unwrap_or_else(|| tr!("outliner.entity_number", id = id))).join(" → ");
            if query.is_empty() || format!("{} {names} #{id} #{} #{}", settings.kind.label(), joint.members[0], joint.members[1]).to_lowercase().contains(&query) {
                groups.entry(settings.kind).or_default().push((id, names, joint.members));
            }
        }
        if groups.is_empty() {
            if !query.is_empty() {
                ui.text_weak(tr!("outliner.no_matching_objects"));
            } else if !self.model_has_list_geometry() {
                crate::empty_state::EmptyState::empty_parts().show(ui);
            } else {
                crate::empty_state::EmptyState::new(
                    tr!("sidebar.no_joints"),
                    tr!("joinery.select_exactly_two_boards_and_reopen_wood_joinery"),
                )
                .show(ui);
            }
            return;
        }
        let revision = self.document_revision(ui.ctx());
        let committed = self.history_preview.is_none() && self.modeling.as_ref().is_none_or(|m| m.preview.is_none());
        self.joinery_dialog.diagnostics.update_for_revision(&self.doc.model, committed.then_some(&mut self.joinery_geometry), revision);
        let active_fault = self.joinery_edit_members().and_then(|pair| self.active_defect(pair)).map(|d| d.fault.label());
        ui.spacing_mut().item_spacing.y = 0.;
        let mut picked = None;
        let mut deleted = None;
        ui.add_space(workshop_controls::LIST_HEADING_TOP_SPACING);
        for (kind, rows) in groups {
            palette::group_heading(ui,&format!("{}   {}",palette::short_label(kind,false),rows.len()),None);
            for (id, names, members) in rows {
                let selected = self.joinery_dialog.members.is_some_and(|pair| pair == members || pair == [members[1], members[0]]);
                let error = if selected && self.joinery_dialog.preview.is_some() {
                    active_fault
                } else {
                    self.joinery_dialog.diagnostics.errors.iter().find(|(key, _)| *key == id)
                        .map(|(_, msg)| msg.as_str()).or_else(|| selected.then_some(active_fault).flatten())
                };
                let location = locations.labels.get(&id).copied().map(contacts::location_label).unwrap_or_else(||format!("#{id}"));
                let (row,response) = ui.allocate_exact_size(egui::vec2(ui.available_width(),44.),Sense::click());
                if response.hovered() {
                    self.outliner_hover.extend(members);
                }
                let fill = if selected {
                    ControlPalette::for_ui(ui).selected
                } else if response.hovered() || response.has_focus() {
                    palette::quiet_fill(ui)
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(row, 8, fill);
                let center = egui::pos2(row.left() + 17., row.center().y);
                let ink = if error.is_some() {
                    Color32::from_rgb(183, 113, 19)
                } else {
                    Color32::from_rgb(61, 129, 82)
                };
                ui.painter()
                    .circle_filled(center, 9., ink.gamma_multiply(0.16));
                if error.is_some() {
                    ui.painter().text(
                        center,
                        Align2::CENTER_CENTER,
                        "!",
                        semibold(text_size::SECONDARY),
                        ink,
                    );
                } else {
                    palette::icon(
                        ui,
                        13,
                        Rect::from_center_size(center, Vec2::splat(13.)),
                        ink,
                    );
                }
                let p = ui
                    .painter()
                    .with_clip_rect(ui.clip_rect().intersect(row.shrink2(egui::vec2(8., 0.))));
                p.text(
                    row.left_top() + egui::vec2(36., 6.),
                    Align2::LEFT_TOP,
                    &names,
                    FontId::proportional(text_size::BODY),
                    ui.visuals().text_color(),
                );
                p.text(
                    row.left_top() + egui::vec2(36., 23.),
                    Align2::LEFT_TOP,
                    &location,
                    FontId::proportional(text_size::SMALL),
                    palette::muted(ui),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::RadioButton,
                        ui.is_enabled(),
                        selected,
                        format!("{names} · {location}"),
                    )
                });
                let status = error.unwrap_or(tr!("joinery.geometry_valid"));
                crate::menu::context(&response, |ui| {
                    Self::configure_entity_menu(ui);
                    if ui.add_enabled(
                        self.can_delete_saved_joint(id, ui.ctx()),
                        Self::menu_item_button(ui, tr!("joinery.delete_joint"), Some("delete")),
                    ).menu_activated() {
                        deleted = Some(id);
                        ui.close();
                    }
                });
                if response.on_hover_text(format!("{names} · {location}\n{status}")).clicked() {picked = Some(id);}
            }
        }
        if let Some(id) = deleted {
            self.delete_saved_joint(id, ui.ctx());
        } else if let Some(id) = picked {
            self.open_saved_joint(id, ui.ctx());
        }
    }

    pub(super) fn update_joint_separation(&mut self, ctx: &egui::Context) {
        let id = egui::Id::unique("joinery/explosion-motion");
        let t = f64::from(ctx.animate_bool_with_time(id, self.doc.display.joinery_exploded, 0.30));
        self.joinery_dialog.separation = t * t * (3. - 2. * t);
    }

    pub(super) fn resume_joinery_view(&mut self, ctx: &egui::Context) {
        // An exploded detail needs the orbit tool even when the project was
        // opened on a device whose last Joinery tool was Select.
        self.set_tool(if self.joinery.orbit || self.doc.display.joinery_exploded {
            Tool::Orbit
        } else {
            Tool::Select
        });
        self.connection_sidebar_selection(ctx);
        // Restoring a pair is not a new pick. Keep even a deliberately
        // zoomed-out or off-center view instead of framing the joint again.
        if self.saved_section_view(MainSection::Joinery).is_some() {
            self.joinery_dialog.framed_members = self.joinery_dialog.members;
            self.joinery_dialog.separation = f64::from(u8::from(self.doc.display.joinery_exploded));
        }
    }

    pub(super) fn stage_orbit_center(&self) -> Option<DVec3> {
        if self.main_section != MainSection::Joinery { return None; }
        let members = self.joinery_edit_members()?;
        let extended = self.draft_extension(members);
        let stock = extended.map(JoineryExtension::options)
            .or_else(|| self.joinery_dialog.orientations.entries.get(&members).and_then(|e| e.stock))
            .or_else(|| self.doc.model.prepare_joinery(members).ok())?;
        Some(Self::joint_center(stock))
    }

    fn joint_center(stock: benchup_core::joinery::JoineryOptions) -> DVec3 {
        let overlap = stock.overlap();
        overlap.frame.world((overlap.bounds.0 + overlap.bounds.1) * 0.5)
    }

    pub(super) fn focus_stage_joint(&mut self, ctx: &egui::Context) {
        let Some(members) = self.joinery_edit_members() else { return; };
        // A list click arrives before the inspector creates its saved draft.
        // Keep the saved member order for the machining frame.
        let members = if self.joinery_dialog.saved_edit.is_none() {
            self.doc.model.connections.values().find(|c| matches!(c.operation,ConnectionOperation::Joinery(_))
                && (c.members == members || c.members == [members[1],members[0]])).map_or(members,|c|c.members)
        } else {members};
        self.joinery_dialog.framed_members = self.joinery_dialog.members;
        self.set_tool(Tool::Orbit);
        let Ok(stock) = self.doc.model.prepare_joinery(members) else {
            self.view_transition = None;
            self.fit_viewport_bounds(self.doc.model.selection_bounds(&self.selected));
            ctx.request_repaint();
            return;
        };
        let overlap = stock.overlap();
        let (lo, hi) = overlap.bounds;
        let center = Self::joint_center(stock);
        let aspect = f64::from(self.viewport.width().max(1.) / self.viewport.height().max(1.));
        let half_fov = self.doc.camera.fov * 0.5;
        let angle = half_fov.min((half_fov.tan() * aspect).atan());
        let mut camera = self.doc.camera.clone();
        location::orient(&mut camera);
        camera.target = center;
        camera.distance = ((hi - lo).length() * 1.75 / angle.sin()).clamp(0.05, 1e6);
        self.transition_to_section_view(camera, ctx);
    }

    pub(super) fn joinery_depth_axis(&self) -> usize { self.draft_settings().depth_axis }

    pub(super) fn saved_connector_settings(&self, members: [u64; 2]) -> Option<&JointSettings> {
        let id = self.saved_joint_for_pair(members)?;
        let evaluation = self.joinery_geometry.result.as_ref()?;
        if evaluation.errors.iter().any(|(invalid, _)| *invalid == id) { return None; }
        let joint = &self.doc.model.connections[&id];
        if joint.members != members { return None; }
        match &joint.operation {
            ConnectionOperation::Joinery(settings) => Some(settings),
            _ => None,
        }
    }

    fn draft_settings(&self) -> &JointSettings {
        self.joinery_dialog.saved_edit.as_ref().map_or(&self.joinery.settings, |edit| &edit.settings)
    }

    fn joint_editor_active(&self) -> bool {
        self.main_section == MainSection::Joinery && self.joinery_dialog.members.is_some()
    }

    fn set_joinery_board_order(&mut self, [first, second]: [u64; 2]) {
        self.joinery.reverse = first > second;
        // The board pickers and ordered contacts already chose the roles.
        self.joinery_dialog.pocket_order = self.joinery_dialog.members;
    }

    pub(super) fn joinery_edit_members(&self) -> Option<[u64; 2]> {
        if !self.joint_editor_active() || self.history_preview.is_some() { return None; }
        if let Some(edit) = &self.joinery_dialog.saved_edit {
            return Some(edit.members);
        }
        let mut members = self.joinery_dialog.members?;
        if self.joinery.settings.kind == JointKind::PocketScrew {
            members = self.joinery_dialog.pocket_order.unwrap_or(members);
        }
        if self.joinery.reverse { members.swap(0, 1); }
        Some(members)
    }
    pub(super) fn joint_indicators_visible(&self) -> bool {
        matches!(self.main_section, MainSection::Joinery | MainSection::Shaping)
            && self.selected.is_empty()
            && self.doc.display.wood_joinery
            && self.history_preview.is_none()
    }

    fn joint_markers(&self, rect: Rect) -> Vec<(u64, Pos2)> {
        // Painting and pointer handling must agree, even before the editor
        // synchronizes its draft with a newly changed selection.
        if !self.joint_indicators_visible() || self.view_transition.is_some() {
            return Vec::new();
        }
        self.doc.model.connections.iter().filter_map(|(id, connection)| {
            if !matches!(connection.operation, ConnectionOperation::Joinery(_))
                || !joint_in_view(&self.doc.model, connection)
            {
                return None;
            }
            if connection.members.iter().any(|id| self.doc.model.is_hidden(*id)) {
                return None;
            }
            let frame = self.doc.model.joinery_frame(connection.members[0]).unwrap_or_default();
            let a = frame.bounds(&self.doc.model, connection.members[0])?;
            let b = frame.bounds(&self.doc.model, connection.members[1])?;
            let (lo, hi) = (a.0.max(b.0), a.1.min(b.1));
            // Separated boards still need an actionable warning marker.
            let center = if (hi - lo).min_element() < 0. {
                (a.0 + a.1 + b.0 + b.1) * 0.25
            } else { (lo + hi) * 0.5 };
            let center = frame.world(center);
            let model = self.joinery_geometry.result.as_ref()
                .map_or(&self.doc.model, |evaluation| &evaluation.model);
            let owners = model.expand_entities(&connection.members.into_iter().collect());
            if !self.render_picking_cache.marker_visible(
                &self.render_face_cache, &self.render_entity_cache, &self.doc.camera,
                dv(rect.size()), center, &owners,
            ) { return None; }
            let point = rect.min + pv(self.doc.camera.project(center, dv(rect.size()))?);
            rect.contains(point).then_some((*id, point))
        }).collect()
    }
    pub(super) fn joint_marker_under_pointer(&self, ctx: &egui::Context, rect: Rect) -> bool {
        ctx.input(|input| input.pointer.hover_pos()).is_some_and(|pos| {
            self.joint_markers(rect).iter().any(|(_, point)|
                Rect::from_center_size(*point, egui::vec2(28., 28.)).contains(pos))
        })
    }
    pub(super) fn joint_marker_handles(&mut self, ui: &mut egui::Ui, rect: Rect) {
        for (id, point) in self.joint_markers(rect) {
            let error = self.joinery_geometry.result.as_ref().and_then(|evaluation|
                evaluation.errors.iter().find(|(key, _)| *key == id).map(|(_, message)| message.clone()));
            let response = ui.put(
                Rect::from_center_size(point, egui::vec2(28., 28.)),
                egui::Button::new("").fill(ui.visuals().window_fill().to_opaque()),
            ).on_hover_cursor(egui::CursorIcon::Default)
                .on_hover_text(error.as_ref().map_or_else(|| tr!("joinery.edit_wood_joint", id = id),
                    |message| tr!("joinery.wood_joint_click_to_edit", id = id, message = message)));
            if error.is_some() {
                ui.painter().add(egui::Shape::convex_polygon(
                    vec![point + egui::vec2(0., -10.), point + egui::vec2(10., 9.), point + egui::vec2(-10., 9.)],
                    Color32::from_rgb(255, 199, 66), Stroke::new(1.5, Color32::from_rgb(94, 52, 0)),
                ));
                ui.painter().text(
                    point + egui::vec2(0., 2.),
                    Align2::CENTER_CENTER,
                    "!",
                    FontId::proportional(text_size::VALUE),
                    Color32::from_rgb(65, 36, 0),
                );
            } else {
                // Separate outlines keep both mating parts visible at icon size.
                for (index, path) in [
                    vec![(-9., -7.), (-2.5, -7.), (-2.5, -3.5), (2.5, -3.5),
                        (2.5, 2.5), (-2.5, 2.5), (-2.5, 7.), (-9., 7.), (-9., -7.)],
                    vec![(9., -7.), (-0.5, -7.), (-0.5, -5.5), (4.5, -5.5),
                        (4.5, 4.5), (-0.5, 4.5), (-0.5, 7.), (9., 7.), (9., -7.)],
                ].into_iter().enumerate() {
                    ui.painter().add(egui::Shape::line(
                        path.into_iter().map(|(x, y)| point + egui::vec2(x, y)).collect(),
                        Stroke::new(1.8, JOINERY_PART_COLORS[index]),
                    ));
                }
            }
            if response.clicked() {
                self.open_saved_joint(id, ui.ctx());
            }
            crate::menu::context(&response, |ui| {
                Self::configure_entity_menu(ui);
                self.joinery_edit_menu_item(ui, id, &tr!("joinery.edit_wood_joint", id = id));
                self.joinery_delete_menu_item(ui, id, tr!("joinery.delete_joint"));
            });
        }
    }
    pub(super) fn open_saved_joint(&mut self, id: u64, ctx: &egui::Context) -> bool {
        let Some(connection) = self.doc.model.connections.get(&id) else { return false; };
        if !matches!(connection.operation, ConnectionOperation::Joinery(_)) { return false; }
        let members = connection.members;
        let model = &self.doc.model;
        let [a, b] = members.map(|id| model.parent(id));
        let parent = if a == b {
            a
        } else if members.iter().all(|&id| model.is_independent_board(id)) {
            // Edit a joint spanning different groups in the project view.
            None
        } else {
            return false;
        };
        let pair = BTreeSet::from(members);
        if pair.len() != 2 || members.iter().any(|member| {
            !model.objects.contains_key(member) || model.is_hidden(*member)
        }) { return false; }
        if self.doc.model.selection_protected(&pair) {
            self.say(ctx, tr!("joinery.unlock_both_objects_before_editing_their_joint"));
            return false;
        }
        if self.project.blocked() || self.screenshot.open || self.history_preview.is_some() {
            return false;
        }
        // Save the source section before changing either its group or its selection.
        // A marker identifies the destination explicitly, even on a return visit.
        self.switch_section_selection(MainSection::Joinery, true, ctx);
        self.navigate_context(parent, ctx);
        self.selected = pair;
        self.show_joinery_editor(ctx, Some(id));
        true
    }

    pub(super) fn saved_joint_for_pair(&self, members: [u64; 2]) -> Option<u64> {
        self.doc.model.connections.iter().find_map(|(&id, joint)| {
            (matches!(joint.operation, ConnectionOperation::Joinery(_))
                && (joint.members == members || joint.members == [members[1], members[0]]))
                .then_some(id)
        })
    }

    pub(super) fn can_delete_saved_joint(&self, id: u64, ctx: &egui::Context) -> bool {
        self.doc.model.connections.get(&id).is_some_and(|joint| {
            matches!(joint.operation, ConnectionOperation::Joinery(_))
                && self.fastener_members_editable(joint.members)
                && self.shared_fastener_edit_allowed(ctx, &BTreeSet::from(joint.members))
        })
    }

    pub(super) fn delete_saved_joint(&mut self, id: u64, ctx: &egui::Context) {
        if !self.can_delete_saved_joint(id, ctx) {
            return;
        }
        let before = self.doc.model.clone();
        self.doc.model.connections.remove(&id);
        if self.commit_changed_edit(tr!("joinery.delete_joint"), before, ctx) {
            self.selected.clear();
            self.connection_sidebar_selection(ctx);
        }
    }

    fn wood_joints_with_part(&self, part: u64) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.doc.model.connections.iter().filter_map(move |(&id, joint)| {
            let [first, second] = joint.members;
            if !matches!(joint.operation, ConnectionOperation::Joinery(_)) {
                return None;
            }
            let other = if part == first { second } else if part == second { first } else { return None; };
            Some((id, other))
        })
    }

    fn joinery_edit_menu_item(&mut self, ui: &mut egui::Ui, id: u64, label: &str) {
        if ui.add(Self::menu_item_button(ui, label, Some("connections/wood_joinery"))).menu_activated() {
            self.open_saved_joint(id, ui.ctx());
            ui.close();
        }
    }

    fn joinery_delete_menu_item(&mut self, ui: &mut egui::Ui, id: u64, label: &str) {
        if ui.add_enabled(
            self.can_delete_saved_joint(id, ui.ctx()),
            Self::menu_item_button(ui, label, Some("delete")),
        ).menu_activated() {
            self.delete_saved_joint(id, ui.ctx());
            ui.close();
        }
    }

    pub(super) fn outliner_joint_delete_items(&mut self, ui: &mut egui::Ui, part: u64) {
        let delete = {
            let mut joints = self.wood_joints_with_part(part).peekable();
            if joints.peek().is_none() {
                return;
            }
            ui.separator();
            joints.find_map(|(id, other)| {
                let label = format!("{} · {}", tr!("joinery.delete_joint"), stage_board_name(&self.doc.model, other));
                ui.add_enabled(
                    self.can_delete_saved_joint(id, ui.ctx()),
                    Self::menu_item_button(ui, &label, Some("delete")),
                ).menu_activated().then_some(id)
            })
        };
        if let Some(id) = delete {
            self.delete_saved_joint(id, ui.ctx());
            ui.close();
        }
    }

    pub(super) fn joinery_viewport_menu(&mut self, ui: &mut egui::Ui) {
        Self::configure_entity_menu(ui);
        let ctx = ui.ctx().clone();
        if let Some(pair) = self.selected_fastener_pair(&ctx) {
            if self.joinery_edit_members().is_some() {
                Self::menu_checkbox(ui, &mut self.doc.display.x_ray, tr!("joinery.see_inside"));
                let mut exploded = self.doc.display.joinery_exploded;
                if Self::menu_checkbox(ui, &mut exploded, tr!("joinery.explode")).changed() {
                    self.toggle_joinery_explosion();
                }
                if let Some(id) = self.saved_joint_for_pair(pair) {
                    ui.separator();
                    self.joinery_delete_menu_item(ui, id, tr!("joinery.delete_joint"));
                }
            } else if let Some(id) = self.saved_joint_for_pair(pair) {
                self.joinery_edit_menu_item(ui, id, &tr!("joinery.edit_wood_joint", id = id));
                self.joinery_delete_menu_item(ui, id, tr!("joinery.delete_joint"));
            } else if ui.add(Self::menu_item_button(
                ui, tr!("joinery.create_joinery"), Some("connections/wood_joinery"),
            )).menu_activated() {
                self.open_joinery(&ctx);
                ui.close();
            }
            return;
        }
        if self.selected.len() == 1 && let Some(&part) = self.selected.first() {
            let joints: Vec<_> = self.wood_joints_with_part(part)
                .filter(|&(_, other)| !self.doc.model.is_hidden(other))
                .collect();
            if !joints.is_empty() {
                for &(id, other) in &joints {
                    let board = stage_board_name(&self.doc.model, other);
                    let label = format!("{} · {board}", tr!("joinery.edit_wood_joint", id = id));
                    self.joinery_edit_menu_item(ui, id, &label);
                }
                ui.separator();
                for (id, other) in joints {
                    let board = stage_board_name(&self.doc.model, other);
                    let label = format!("{} · {board}", tr!("joinery.delete_joint"));
                    self.joinery_delete_menu_item(ui, id, &label);
                }
                return;
            }
        }
        ui.text_weak(tr!("joinery.select_exactly_two_boards_and_reopen_wood_joinery"));
    }

    pub(super) fn open_joinery(&mut self, ctx: &egui::Context) {
        let Some(members) = self.selected_fastener_pair(ctx) else { return; };
        let saved = self.saved_joint_for_pair(members);
        self.switch_section_selection(MainSection::Joinery, true, ctx);
        self.show_joinery_editor(ctx, saved);
    }

    fn show_joinery_editor(&mut self, ctx: &egui::Context, saved: Option<u64>) {
        use sidebar::DockSection;
        self.fasteners.open = false;
        self.close_router();
        self.inspector = true;
        sidebar::set_section_open(ctx, joinery_stage::JoinerySection::Editor.key(), true);
        self.joinery_dialog = Dialog::default();
        self.connection_sidebar_selection(ctx);
        if let Some(id) = saved {
            // Use the saved machining order and axis from the first frame, even
            // before the editor has been laid out or the first animation runs.
            self.joinery_dialog.saved_edit = SavedEdit::from_connection(id, &self.doc.model.connections[&id]);
            self.joinery_dialog.separation = f64::from(u8::from(self.doc.display.joinery_exploded));
            self.focus_stage_joint(ctx);
        } else {
            self.set_tool(Tool::Select);
        }
        ctx.request_repaint();
    }

    fn draft_extension(&self, members: [u64; 2]) -> Option<JoineryExtension> {
        if self.joinery.create_overlap && self.joinery_dialog.saved_edit.is_none() {
            return self.joinery_dialog.orientations.entries.get(&members)?
                .extension_for(self.joinery.settings.kind);
        }
        None
    }

    fn refresh_joint_preview(&mut self) -> bool {
        let Some(members) = self.joinery_edit_members() else { return false; };
        let settings = self.draft_settings().clone();
        let editing = self.joinery_dialog.saved_edit.as_ref().map(|edit| edit.id);
        let matching = self.joinery_dialog.matching.clone();
        let extension = self.draft_extension(members);
        if self.joinery_dialog.preview.as_ref().is_some_and(|p| {
            p.source == self.doc.model
                && p.members == members
                && p.settings == settings && p.matching == matching && p.extension == extension
        }) {
            return false;
        }
        // Keep machining and guides on the same scoped viewport model, and
        // reuse unaffected cuts as the draft's trim/profile settings change.
        let mut geometry = self.joinery_dialog.preview.take()
            .and_then(|preview| preview.result.ok().map(|(_, geometry)| geometry))
            .unwrap_or_default();
        let mut model = self.doc.model.clone();
        let connection = Connection {
            members, entry_face: None, operation: ConnectionOperation::Joinery(settings.clone()),
        };
        let result = (|| {
            if let Some(extension) = extension {
                extension.options().validate_contact(&settings)?;
                model.extend_joinery_stock(extension)?;
            }
            let mut affected = BTreeSet::new();
            let id = if let Some(id) = editing {
                saved_preview::replace_joint(&mut model, id, connection, &matching, &mut affected);
                id
            } else {
                let id = model.add_connection(connection.clone())?;
                for peer in &matching {
                    if let Peer::Create(pair) = *peer {
                        affected.insert(model.add_connection(Connection { members: pair, ..connection.clone() })?);
                    }
                }
                id
            };
            affected.insert(id);
            geometry.update(&model);
            let errors = geometry.source_errors(&model);
            self.check_preview_errors(errors, &affected)?;
            Ok((id, geometry))
        })();
        self.joinery_dialog.preview = Some(Preview {
            prepared: None,
            extension,
            matching,
            source: self.doc.model.clone(),
            members,
            settings,
            result,
        });
        true
    }
    fn apply_joint_preview(&mut self, ctx: &egui::Context) -> bool {
        if self.joinery_dialog.pending.is_some() { return false; }
        let Some(preview) = self.joinery_dialog.preview.as_ref() else {
            return false;
        };
        if self.joinery_edit_members() != Some(preview.members)
            || !self.fastener_pair_eligible(ctx, preview.members)
            || preview.extension != self.draft_extension(preview.members)
            || preview.source != self.doc.model
            || &preview.settings != self.draft_settings()
        {
            self.say(ctx,tr!("joinery.the_boards_or_permissions_changed_review_the_updated"));
            return false;
        }
        if preview.matching != self.joinery_dialog.matching
            || (!self.joinery.apply_matching && !preview.matching.is_empty())
            || !preview.matching.iter().all(|peer| peer.editable(self, ctx))
        {
            return false;
        }
        // The cache retains the unmachined preview source, including newly allocated
        // connection IDs. Commit that exact transaction, never the cut viewport mesh.
        let Ok((id, geometry)) = &preview.result else { return false; };
        let Some(source) = &geometry.source else { return false; };
        let label = if let Some(edit) = &self.joinery_dialog.saved_edit {
            if *id != edit.id || self.doc.model.connections.get(id) != Some(&edit.original)
                || source.connections.get(id) == Some(&edit.original) { return false; }
            tr!("joinery.edit_dynamic_wood_joint")
        } else {
            if self.doc.model.has_joinery_between(preview.members) { return false; }
            tr!("joinery.create_dynamic_wood_joint")
        };
        let before = std::mem::replace(&mut self.doc.model, source.clone());
        self.finish_edit(label, before, ctx);
        self.joinery_dialog.saved_edit = None;
        self.joinery_dialog.initial_creation = None;
        self.joinery_dialog.matching.clear();
        self.joinery_dialog.preview = None;
        true
    }
    pub(super) fn joinery_board_header(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(members) = self.joinery_dialog.members else {
            if self.selected.is_empty() {
                crate::theme::warning_card(ui, tr!("joinery.select_connected_parts"), |_| {});
                ui.add_space(8.);
            }
            let first = self.selected.first().copied().filter(|id| self.selected.len() == 1
                && self.doc.model.objects.contains_key(id) && !self.doc.model.is_hidden(*id)
                && self.doc.model.connection_member_in_context(*id)
                && !self.doc.model.selection_protected(&self.selected));
            return self.stage_board_pickers(ui, [first, None]);
        };
        let saved = self.saved_joint_for_pair(members)
            .map(|id| &self.doc.model.connections[&id]);
        let ordered = saved.map_or_else(|| self.joinery_edit_members().unwrap_or(members),
            |joint| self.joinery_dialog.saved_edit.as_ref().filter(|edit| &edit.original == joint)
                .map_or(joint.members, |edit| edit.members));
        self.stage_board_pickers(ui, ordered.map(Some))
    }

    pub(super) fn wood_joinery_contents(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(target_arch = "wasm32"))]
        let _profile = super::viewport_benchmark::scope("joinery_editor");
        let ctx = ui.ctx().clone();
        let Some(members) = self.joinery_dialog.members else {
            if !self.selected.is_empty() {
                ui.text_weak(tr!("joinery.select_exactly_two_boards_and_reopen_wood_joinery"));
            }
            return;
        };
        let saved = self.saved_joint_for_pair(members)
            .map(|id| (id, self.doc.model.connections[&id].clone()));
        if let Some((id,joint)) = saved {
            self.stage_saved_joint(ui,id,joint);
            return;
        }
        if self.joinery_dialog.saved_edit.take().is_some() {
            self.joinery_dialog.pending = None;
            self.joinery_dialog.preview = None;
            self.joinery_dialog.matching.clear();
        }
        let eligible = self.fastener_pair_eligible(&ctx, members);
        if !eligible { warning(ui, self.fastener_pair_block_reason(&ctx, members)); }
        let revision = self.document_revision(&ctx);
        ui.add_enabled_ui(eligible, |ui| {
            ui.control_checkbox(&mut self.joinery.reverse, tr!("joinery.swap_first_and_second_boards"));
            palette::group_heading(ui, tr!("joinery.type_heading"), None);
            palette::selector(ui, &mut self.joinery.settings.kind);
            // Selection is sorted by object ID. A copied rail will sort after
            // its side, even when only the rail can take the stepped drill.
            if self.joinery.settings.kind == JointKind::PocketScrew && self.joinery_dialog.pocket_order.is_none() {
                let orientations = &mut self.joinery_dialog.orientations;
                orientations.supported(&self.doc.model, revision, members, &self.joinery.settings);
                let swap = orientations.entries[&members].stock
                    .is_some_and(|stock| stock.requires_swapped_boards(JointKind::PocketScrew));
                self.joinery_dialog.pocket_order = Some(if swap { [members[1], members[0]] } else { members });
            }
            let ordered = self.joinery_edit_members().unwrap_or(members);
            self.joinery_dialog.orientations.supported(&self.doc.model, revision, ordered, &self.joinery.settings);
            let extension = self.joinery_dialog.orientations.entries[&ordered]
                .extension_for(self.joinery.settings.kind);
            if let Some(extension) = extension {
                ui.control_checkbox(&mut self.joinery.create_overlap, tr!("joinery.create_overlap"));
                if self.joinery.create_overlap {
                    let board = stage_board_name(&self.doc.model, extension.member);
                    let distance = self.doc.display.units.format_workshop_length(extension.distance);
                    ui.text_weak(tr!("joinery.overlap_extension_length", board = board, distance = distance));
                }
            } else if self.joinery_dialog.orientations.entries[&ordered].stock.is_none() {
                ui.text_weak(tr!("joinery.overlap_extension_unavailable"));
            }
            let extension = extension.filter(|_| self.joinery.create_overlap);
            fields(ui, self.doc.display.units, &mut self.joinery.settings, &self.doc.model, ordered,
                &mut self.joinery_dialog.orientations, revision, true, extension);
        });
        self.joinery_dialog.initial_creation.get_or_insert_with(|| (self.joinery.settings.clone(), self.joinery.reverse));
        self.update_joint_scope(&ctx);
        if eligible && self.refresh_joint_preview() { ctx.request_repaint(); }
        let valid = self.joinery_dialog.preview.as_ref().is_some_and(|p| p.result.is_ok());
        if self.inspect_joint(revision).is_some() && valid {
            warning(ui, self.defect_message());
        }
        if let Some(Preview { result: Err(error), .. }) = &self.joinery_dialog.preview {
            warning(ui, error);
        }
    }
    pub(super) fn paint_joinery(&self, p: &egui::Painter, rect: Rect) {
        if let Some(evaluation) = &self.joinery_geometry.result {
            let (text, background) = warning_colors(p.ctx().global_style().visuals.dark_mode);
            let mut position = rect.left_top() + egui::vec2(16., 18.);
            let show_joints = self.joint_indicators_visible();
            for (id, error) in evaluation.errors.iter()
                .filter(|(id, _)| show_joints || self.doc.model.routes.contains_key(id))
                .take(4)
            {
                let message = if self.doc.model.routes.contains_key(id) {
                    tr!("router.suspended", id = id, error = error)
                } else {
                    tr!("joinery.wood_joint_suspended", id = id, error = error)
                };
                let galley = p.layout(
                    message,
                    FontId::proportional(text_size::SECONDARY),
                    text,
                    (rect.width() - 48.).max(1.),
                );
                let bounds = Rect::from_min_size(position, galley.size());
                p.rect_filled(bounds.expand(6.), 4, background);
                let height = bounds.height();
                p.galley(position, galley, text);
                position.y += height + 18.;
            }
        }
    }
    pub(super) fn active_joint_preview(&self) -> Option<&Preview> {
        if !self.joint_editor_active() || self.history_preview.is_some()
            || self.modeling.as_ref().is_some_and(|edit| edit.preview.is_some()) { return None; }
        let members = self.joinery_edit_members()?;
        let preview = self.joinery_dialog.preview.as_ref()?;
        (preview.source == self.doc.model
            && (&preview.settings == self.draft_settings() || self.joinery_dialog.pending.is_some())
            && preview.extension == self.draft_extension(members)
            && preview.members == members && self.selected == BTreeSet::from(members)
            && preview.result.is_ok()).then_some(preview)
    }
    pub(super) fn joint_highlight_preview_key(&self)->Option<([u64;2],JointSettings)> {
        self.active_joint_preview().map(|preview| (preview.members, preview.settings.clone()))
    }
    pub(super) fn paint_joinery_extension(&self, mesh: &mut renderer::Mesh) {
        // The caller has already validated the active preview against the document.
        let Some(extension) = self.joinery_dialog.preview.as_ref().and_then(|p| p.extension) else { return; };
        let offset = self.scene_cache.joint_pose
            .and_then(|pose| pose.members.iter().position(|&id| id == extension.member)
                .map(|i| pose.offsets()[i]))
            .unwrap_or(DVec3::ZERO);
        let corners = extension.corners().map(|p| p + offset);
        // Use the shared reference pass for this fixed-size outline. Only these
        // twelve segments need screen-space stroke preparation on either backend.
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6),
            (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)]
        {
            mesh.reference_line(corners[a], corners[b], 2., ACCENT, true);
        }
    }

    pub(super) fn paint_joint_highlights(&self,mesh:&mut renderer::Mesh,model:&Model,display:&benchup_core::DisplaySettings,dark:bool) {
        #[cfg(not(target_arch = "wasm32"))]
        let _profile = super::viewport_benchmark::scope("joint_guides");
        if !display.wood_joinery || display.joinery_exploded { return; }
        let mut surfaces = BTreeMap::new();
        for (_, region) in &self.joinery_geometry.regions {
            region.register_guides(mesh);
            region.surface_requests(&mut surfaces);
        }
        // Prepare each shared board once, then balance all strokes together.
        // Nested region/line workers duplicated masks and left uneven chunks.
        mesh.prepare_joint_surfaces(&surfaces.into_values().collect::<Vec<_>>());
        let mut guides = Vec::new();
        for (_, region) in &self.joinery_geometry.regions {
            region.prepare(mesh, model, display, dark, &mut guides);
        }
        mesh.paint_overlays(&guides, 64, |mesh, guide| guide.paint(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt;

    #[test]
    fn selected_assembly_lists_joints_in_nested_parts_once() {
        let (mut app, _, members) = fixture();
        let model = &mut app.doc.model;
        let joint = model
            .add_connection(Connection {
                members,
                entry_face: None,
                operation: ConnectionOperation::Joinery(JointSettings::default()),
            })
            .unwrap();
        let inner = model
            .make_object(&BTreeSet::from(members), false, "Inner assembly")
            .unwrap();
        let outer = model
            .make_object(&BTreeSet::from([inner]), false, "Outer assembly")
            .unwrap();
        app.selected = BTreeSet::from([outer]);
        assert_eq!(app.selected_joint_ids(), vec![joint]);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn background_gesture_previews_settle_to_the_latest_source_and_cancel_cleanly() {
        let (mut app, ctx, members) = fixture();
        app.doc.model.add_connection(Connection {
            members, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()),
        }).unwrap();
        let source = app.doc.model.clone();
        let mut cache = GeometryCache::default();
        cache.update(&source);
        let initial_revision = cache.revision;
        let mut latest = source.clone();
        for offset in [0.001, 0.003, 0.007] {
            latest = source.clone();
            latest.move_selection(&BTreeSet::from([members[0]]), DVec3::X * offset).unwrap();
            cache.update_render(&latest, JoineryScope::EditContext, true, &ctx, &app.doc.display, &app.shadow_cache, None);
            assert!(cache.pending.is_some());
            assert!(cache.result.is_some(), "the last complete preview stays drawable");
        }
        cache.update(&latest);
        assert!(cache.pending.is_none());
        assert_eq!(cache.source.as_ref(), Some(&latest));
        assert_eq!(cache.result.as_ref().unwrap().model, latest.evaluate_joinery().model);
        assert!(cache.revision > initial_revision);
        let revision = cache.revision;
        cache.update_render(&latest, JoineryScope::EditContext, true, &ctx, &app.doc.display, &app.shadow_cache, None);
        assert!(cache.pending.is_none());
        assert_eq!(cache.revision, revision);
        latest.move_selection(&BTreeSet::from([members[0]]), DVec3::X * 0.01).unwrap();
        cache.update_render(&latest, JoineryScope::EditContext, true, &ctx, &app.doc.display, &app.shadow_cache, None);
        cache.update(&source);
        assert!(cache.pending.is_none());
        assert_eq!(cache.source.as_ref(), Some(&source));
        assert_eq!(cache.result.as_ref().unwrap().model, source.evaluate_joinery().model);
    }

    pub(super) fn fixture() -> (BenchUpApp, egui::Context, [u64; 2]) {
        let mut model = Model::default();
        let mut members = [0; 2];
        for (i, member) in members.iter_mut().enumerate() {
            let x = i as f64 * 0.25;
            let mut body = Model::default();
            let corners = [
                DVec3::new(x, 0., 0.),
                DVec3::new(x + 0.3, 0., 0.),
                DVec3::new(x + 0.3, 0.1, 0.),
                DVec3::new(x, 0.1, 0.),
            ];
            for j in 0..4 {
                body.add_edge(corners[j], corners[(j + 1) % 4]).unwrap();
            }
            let face = *body.faces.keys().next().unwrap();
            let normal = benchup_core::faces::plane(&body, &body.faces[&face].vertices)
                .unwrap()
                .normal;
            body.push_pull(face, 0.04 / normal.z).unwrap();
            let ids = model.paste_entities(&body, DVec3::ZERO);
            *member = model.make_object(&ids, false, "Board").unwrap();
        }
        let mut app = BenchUpApp::with_document(
            Document {
                model,
                ..Default::default()
            },
            None,
            true,
        );
        app.project.modified = false;
        app.selected = BTreeSet::from(members);
        (app, egui::Context::default(), members)
    }

    #[test]
    fn joinery_stage_follows_selection_and_discards_the_previous_draft() {
        let (mut app, ctx, members) = fixture();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        assert_eq!(app.joinery_dialog.members, Some(members));
        assert!(app.refresh_joint_preview());
        app.selected.remove(&members[0]);
        app.connection_sidebar_selection(&ctx);
        assert!(app.joinery_dialog.members.is_none());
        assert!(app.joinery_dialog.preview.is_none());
        app.selected.insert(members[0]);
        app.connection_sidebar_selection(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        assert!(app.doc.model.has_joinery_between(members));
    }

    #[test]
    fn reversing_joint_separation_preserves_the_current_pose() {
        let (mut app, ctx, _) = fixture();
        let mut frame = |time, exploded| {
            app.doc.display.joinery_exploded = exploded;
            let mut frame = ctx.run_ui(egui::RawInput { time: Some(time), ..Default::default() }, |ui| {
                app.update_joint_separation(ui.ctx());
            });
            frame.textures_delta.clear();
            app.joinery_dialog.separation
        };
        assert_eq!(frame(0., false), 0.);
        let mut t = 0.;
        let mut amount = 0.;
        for _ in 0..9 { t += 0.016; amount = frame(t, true); }
        assert!((0.2..0.8).contains(&amount));
        t += 0.016;
        let reversed = frame(t, false);
        assert!(reversed < amount && amount - reversed < 0.12);
        t += 0.016;
        let resumed = frame(t, true);
        assert!(resumed > reversed && resumed - reversed < 0.12);
        for _ in 0..30 { t += 0.016; amount = frame(t, true); }
        assert_eq!(amount, 1.);
        for _ in 0..30 { t += 0.016; amount = frame(t, false); }
        assert_eq!(amount, 0.);
    }

    #[test]
    fn assembled_and_exploded_details_exclude_adjoining_joint_boards() {
        let (mut app, ctx, members) = fixture();
        let copy = app.doc.model.copy_entities(&BTreeSet::from([members[0]]));
        let other = *app.doc.model.paste_entities(&copy, DVec3::ZERO).iter().next().unwrap();
        app.doc.model.add_connection(Connection {
            members: [other, members[1]], entry_face: None,
            operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap();
        assert!(adjoining_boards(&app.doc.model, members).contains(&other));
        let original = app.doc.model.clone();
        let detail = detail_view(&ctx, &original, &original, members, 0, 1, None, None).unwrap();
        for t in [0., 0.5, 1., 0.] {
            let posed = detail.posed(&ctx, t);
            assert!(!posed.objects.contains_key(&other));
            for member in members { assert!(posed.objects.contains_key(&member)); }
        }
        assert_eq!(app.doc.model, original);
    }

    #[test]
    fn orbit_and_explosion_follow_the_active_joint_without_moving_stock() {
        let (mut app, ctx, first) = fixture();
        let copy = app.doc.model.copy_entities(&first.into_iter().collect());
        let ids = app.doc.model.paste_entities(&copy, DVec3::X * 25.);
        let second: [u64; 2] = ids.into_iter().collect::<Vec<_>>().try_into().unwrap();
        for members in [first, second] {
            app.doc.model.add_connection(Connection {
                members, entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
            }).unwrap();
        }
        let original = app.doc.model.clone();
        app.main_section = MainSection::Joinery;
        app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        for pair in [first, second] {
            app.selected = pair.into_iter().collect();
            app.connection_sidebar_selection(&ctx);
            app.focus_stage_joint(&ctx);
            let members = app.joinery_edit_members().unwrap();
            let stock = original.prepare_joinery(members).unwrap();
            let overlap = stock.overlap();
            let origin = overlap.frame.world((overlap.bounds.0 + overlap.bounds.1) * 0.5);
            let detail = detail_view(&ctx, &original, &original, members, app.joinery_depth_axis(), 1, None, None).unwrap();
            let vertices = detail.vertices.each_ref().map(|ids| ids[0]);
            let start = vertices.map(|id| detail.model.vertices[&id].position);
            let mut drag = Some(DVec3::splat(100.));
            for t in [0., 0.35, 0.2, 0.65, 1., 0.] {
                app.joinery_dialog.separation = t;
                assert!(app.orbit_center().distance(origin) < 1e-9);
                let posed = detail.posed(&ctx, t);
                let [a, b] = vertices.map(|id| posed.vertices[&id].position);
                assert!(((a - start[0]) + (b - start[1])).length() < 1e-9);
                assert!(((a - start[0]) - (b - start[1])).distance(detail.travel * t) < 1e-9);
                let before = app.doc.camera.eye().distance(origin);
                app.navigate(&ctx, DVec2::new(7., 1.), &mut drag, Some(egui::PointerButton::Middle));
                assert!((app.doc.camera.eye().distance(origin) - before).abs() < 1e-8);
            }
        }
        assert_eq!(app.doc.model, original);
        assert!(app.doc.history.undo_label().is_none());
    }

    #[test]
    fn nested_pair_inherits_stock_without_overriding_an_individually_painted_face() {
        let (mut app, ctx, members) = fixture();
        let model = &mut app.doc.model;
        let parent = model.make_object(&BTreeSet::from(members), false, "Assembly").unwrap();
        let id = benchup_core::MaterialId::new_v4();
        model.stock_materials.insert(id, benchup_core::StockMaterial { name: "Oak".into(), dimensions: [400,1000,3000], species: None });
        model.objects.get_mut(&parent).unwrap().stock_material_id = Some(id);
        let members: [u64; 2] = model.objects[&parent].entities.iter().copied().collect::<Vec<_>>().try_into().unwrap();
        model.edit_context = Some(parent);
        let face = model.objects[&members[0]].entities.iter().find(|f| model.faces.contains_key(f)).copied().unwrap();
        model.face_colors.insert(face, [23, 87, 213]);
        let catalog = surface_appearance::Catalog::for_viewport(&ctx, &app.general_settings.stock, &app.time_estimates, 1, model);
        let mut entities = renderer::EntityCache::default();
        entities.update(model);
        let mut materials = surface_appearance::Materials::new(model, &entities, Some(&catalog));
        assert!(materials.for_face(face).is_none(), "keep individual paint");
        let detail = detail_view(&ctx, model, model, members, 0, 1, None, None).unwrap();
        for id_part in members {
            assert_eq!(detail.model.objects[&id_part].stock_material_id, Some(id));
            assert!(model.objects[&id_part].stock_material_id.is_none());
        }
    }

    #[test]
    fn wood_coordinates_on_machined_members_survive_explosion_and_return() {
        use surface_appearance::{Catalog, Materials};
        let (mut app, ctx, members) = fixture();
        for (i, member) in members.into_iter().enumerate() {
            app.doc.model.objects.get_mut(&member).unwrap().stock_material_id = Some(benchup_core::MaterialId::new_v4());
            app.doc.model.set_grain_direction(member, Some([DVec3::Y, DVec3::X][i])).unwrap();
            for &id in &app.doc.model.objects[&member].entities {
                if app.doc.model.faces.contains_key(&id) {
                    app.doc.model.face_colors.insert(id, [[123,83,56],[207,167,113]][i]);
                }
            }
        }
        app.doc.model.add_connection(Connection {
            members, entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap();
        let stock = app.doc.model.clone();
        let catalog = Catalog::for_viewport(&ctx, &app.general_settings.stock, &app.time_estimates, 1, &stock);
        let result = stock.evaluate_joinery();
        let detail = detail_view(&ctx, &result.model, &stock, members, 0, 1, None, None).unwrap();
        let sample = |model: &Model, i: usize, p: DVec3| {
            let mut entities = renderer::EntityCache::default();
            entities.update(model);
            let mut materials = Materials::new(model, &entities, Some(&catalog));
            let mut faces = model.objects[&members[i]].entities.iter().filter(|id| model.faces.contains_key(id));
            let material = materials.for_face(*faces.next().unwrap()).unwrap();
            assert!(material.params[0] > 0);
            for face in faces {
                let other = materials.for_face(*face).unwrap();
                assert_eq!(other.color, material.color);
                assert_eq!(other.params, material.params);
            }
            (material.color, material.coordinates(p))
        };
        let p = DVec3::new(0.28, 0.06, 0.015);
        let original = [0,1].map(|i| sample(&stock, i, p));
        assert_ne!(original[0].0, original[1].0);
        for t in [0., 0.35, 0.2, 1., 0.5, 0.] {
            let posed = detail.posed(&ctx, t);
            for (i, offset) in detail.pose(t).offsets().into_iter().enumerate() {
                assert_eq!(sample(&posed, i, p + offset), original[i]);
            }
        }
        assert_eq!(app.doc.model, stock);
    }

    #[test]
    fn annotations_follow_both_boards_and_preserve_measurements_through_orbit_and_reversal() {
        let (mut app, ctx, members) = fixture();
        app.doc.display.units.length = benchup_core::LengthUnit::Inches;
        for (id, name) in members.into_iter().zip(["Rail", "Leg"]) {
            app.doc.model.objects.get_mut(&id).unwrap().name = name.into();
        }
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1024., 720.));
        app.viewport = rect;
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        app.focus_stage_joint(&ctx);
        app.view_transition = None;
        app.doc.camera.target = app.stage_orbit_center().unwrap();
        app.doc.camera.distance = 0.7;
        let stock = app.doc.model.clone();
        let mut assembled = None;
        for (t, yaw) in [(0., 1.), (0.52, 1.), (0.28, 1.), (1., 1.), (1., 1.6), (0., 1.)]
        {
            app.doc.camera.yaw = yaw;
            app.joinery_dialog.separation = t;
            let output = ctx.run_test_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() },
                |ui| { app.paint_scene(ui, rect); app.stage_joint_labels(ui, rect); });
            let mut labels = output.shapes.iter().filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((text.galley.job.text.clone(), text.pos)),
                _ => None,
            }).collect::<Vec<_>>();
            labels.sort_by(|a,b| a.0.cmp(&b.0));
            let names = labels.iter().map(|(s,_)| s.as_str()).collect::<Vec<_>>();
            assert_eq!(names, ["0.787 in", "1.969 in", "1.969 in", "Leg", "Rail"]);
            let positions = [labels[3].1, labels[4].1];
            let start = assembled.get_or_insert(positions);
            if t == 0. { assert_eq!(*start, positions); }
            else if yaw == 1. {
                assert!((positions[0] - start[0]).dot(positions[1] - start[1]) < 0.);
            }
        }
        assert_eq!(app.doc.model, stock);
    }

    #[test]
    fn loose_connectors_stay_between_the_boards_in_the_exploded_snapshot() {
        let (app, ctx, members) = fixture();
        let mut stock = app.doc.model;
        let settings = JointSettings { kind: JointKind::Domino, pocket_count: 2, ..Default::default() };
        stock.add_connection(Connection {
            members, entry_face: None, operation: ConnectionOperation::Joinery(settings.clone()),
        }).unwrap();
        let evaluated = stock.evaluate_joinery();
        assert!(evaluated.errors.is_empty());
        let detail = detail_view(&ctx, &evaluated.model, &stock, members, settings.depth_axis,
            1, None, Some(&settings)).unwrap();
        let uncut = detail_view(&ctx, &stock, &stock, members, settings.depth_axis,
            1, None, None).unwrap();
        assert_eq!(detail.model.objects.len(), 4);
        assert!(uncut.connectors.is_empty());
        assert_eq!(stock.objects.len(), 2);
        let appearance = &detail.model.routing_appearance;
        let visible_edges: BTreeSet<_> = renderer::stroke_edges(&detail.model).map(|edge| edge.id).collect();
        assert!(!visible_edges.is_empty());
        assert!(visible_edges.is_disjoint(&detail.connectors));
        assert!(appearance.faces.iter().any(|face| !detail.connectors.contains(face)));
        assert!(uncut.model.routing_appearance.faces.is_empty());
        assert!(appearance.normals.iter().any(|(&(face, _), normal)| {
            detail.connectors.contains(&face)
                && benchup_core::faces::plane(&detail.model, &detail.model.faces[&face].vertices)
                    .is_some_and(|plane| normal.dot(plane.normal) < 0.999)
        }));
        let posed = detail.posed(&ctx, 1.);
        let inserts = detail.model.selection_vertices(&detail.connectors);
        assert!(!inserts.is_empty());
        for id in inserts {
            assert_eq!(posed.vertices[&id].position, detail.model.vertices[&id].position);
        }
        let (lo, hi) = posed.selection_bounds(&detail.connectors).unwrap();
        assert!(posed.selection_bounds(&BTreeSet::from([members[0]])).unwrap().1.x < lo.x);
        assert!(posed.selection_bounds(&BTreeSet::from([members[1]])).unwrap().0.x > hi.x);
    }

    #[test]
    fn saved_and_preview_defects_highlight_the_fragment_and_clear_when_corrected() {
        use benchup_core::joinery::JointFault;
        for saved in [false, true] {
            let (mut app, ctx, members) = fixture();
            let invalid = JointSettings { depth_axis: 1, width_axis: 0, ..Default::default() };
            if saved {
                app.doc.model.add_connection(Connection {
                    members, entry_face: None, operation: ConnectionOperation::Joinery(invalid.clone()),
                }).unwrap();
            } else { app.joinery.settings = invalid; }
            let stock = app.doc.model.clone();
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
            app.viewport = rect;
            app.open_joinery(&ctx);
            if !saved { app.refresh_joint_preview(); }
            app.doc.camera.target = app.stage_orbit_center().unwrap();
            app.doc.camera.distance = 0.7;
            for (amount, x_ray, corrected) in [(0., false, false), (1., true, false), (0.4, false, true)] {
                if corrected {
                    if let Some(edit) = &mut app.joinery_dialog.saved_edit { edit.settings = Default::default(); }
                    else { app.joinery.settings = Default::default(); }
                    app.refresh_joint_preview();
                }
                app.doc.display.x_ray = x_ray;
                app.joinery_dialog.separation = amount;
                let output = ctx.run_test_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() },
                    |ui| { app.paint_scene(ui, rect); app.stage_joint_labels(ui, rect); });
                let badge = output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                    if t.galley.job.text == JointFault::Detached.label()));
                let highlight = output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Mesh(m)
                    if m.vertices.iter().any(|v| v.color == Color32::from_rgba_unmultiplied(237,45,27,108))));
                assert_eq!((badge,highlight), (!corrected,!corrected), "saved={saved} t={amount}");
                assert_eq!(app.selected, BTreeSet::from(members));
                assert_eq!(app.doc.model, stock);
            }
        }
    }

    #[test]
    fn exploded_joint_picking_matches_both_renderers_for_saved_joints_and_previews() {
        for saved in [false, true] {
            let (mut app, ctx, members) = fixture();
            if saved {
                app.doc.model.add_connection(Connection {
                    members, entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
                }).unwrap();
            }
            let stock = app.doc.model.clone();
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
            app.viewport = rect;
            app.open_joinery(&ctx);
            if !saved {
                assert!(app.refresh_joint_preview());
                assert!(app.active_joint_preview().is_some());
                app.focus_stage_joint(&ctx);
            }
            app.view_transition = None;
            app.doc.camera.pitch = std::f64::consts::FRAC_PI_2;
            app.doc.camera.yaw = -std::f64::consts::FRAC_PI_2;
            app.doc.camera.distance = 0.7;
            let pivot = app.stage_orbit_center().unwrap();
            let overlap = stock.prepare_joinery(members).unwrap().overlap();
            let travel = (overlap.bounds.1 - overlap.bounds.0).length() * 0.8;
            for x_ray in [false, true] {
                app.doc.display.x_ray = x_ray;
                let mut builds = None;
                for t in [0., 0.5, 0.35, 0.75, 1., 0.4, 0.] {
                    app.joinery_dialog.separation = t;
                    let _ = ctx.run_test_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() },
                        |ui| app.paint_scene(ui, rect));
                    let pose = app.rendered_joint_pose().unwrap();
                    assert_eq!(pose.members, members);
                    if !x_ray {
                        let count = app.scene_cache.resident_builds();
                        assert!(count > 0);
                        assert_eq!(count, *builds.get_or_insert(count), "GPU animation reuses its geometry");
                    }
                    assert!(app.stage_orbit_center().unwrap().distance(pivot) < 1e-10);
                    let size = dv(rect.size());
                    for (member, sign) in members.into_iter().zip([-1., 1.]) {
                        let point = pivot + DVec3::X * sign * (0.145 + travel * 0.5 * t) + DVec3::Z * 0.02;
                        let pixel = app.doc.camera.project(point, size).unwrap();
                        assert_eq!(app.pick_at(pixel, size, true), Some(member), "saved={saved}, x_ray={x_ray}, t={t}");
                        let (_, hit) = app.render_picking_cache.joint_hit(&app.render_face_cache,
                            &app.render_entity_cache, app.doc.camera.ray(pixel, size), pose).unwrap();
                        assert!(hit.distance(point) < 1e-8);
                    }
                    if t == 1. {
                        let pixel = app.doc.camera.project(pivot, size).unwrap();
                        assert_eq!(app.pick_at(pixel, size, true), None, "the gap must not hit the stock");
                    }
                }
            }
            assert_eq!(app.doc.model, stock);
            assert!(app.doc.history.undo_label().is_none());
        }
    }

    #[test]
    fn returning_to_joinery_reopens_the_pair_without_changing_design_selection() {
        let (mut app, ctx, members) = fixture();
        let id = app.doc.model.add_connection(Connection {
            members, entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap();
        app.selected = BTreeSet::from([members[0]]);
        app.switch_main_section(MainSection::Joinery, &ctx);
        app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        assert!(app.open_saved_joint(id, &ctx));
        app.doc.camera.target = DVec3::new(3., 4., 5.);
        app.doc.camera.distance = 24.;
        let custom = app.doc.camera.clone();
        app.switch_main_section(MainSection::Design, &ctx);
        assert_eq!(app.selected, BTreeSet::from([members[0]]));
        assert!(app.joinery_edit_members().is_none());
        app.switch_main_section(MainSection::Joinery, &ctx);
        assert_eq!(app.selected, BTreeSet::from(members));
        assert_eq!(app.joinery_dialog.members, Some(members));
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            app.stage_view_controls(ui, app.viewport, Rect::from_min_size(Pos2::ZERO, Vec2::splat(40.)));
        });
        assert_eq!(app.doc.camera, custom);
        assert!(app.open_saved_joint(id, &ctx));
        assert!(app.doc.camera.distance < custom.distance);
    }

    #[test]
    fn selecting_a_joint_restores_the_location_orientation_after_orbit() {
        let (mut app, ctx, members) = fixture();
        let id = app.doc.model.add_connection(Connection {
            members, entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
        }).unwrap();
        app.main_section = MainSection::Joinery;
        app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        for projection in [benchup_core::Projection::Perspective, benchup_core::Projection::Parallel] {
            app.doc.camera.projection = projection;
            app.doc.camera.orbit(DVec2::new(300., -150.));
            assert!(app.open_saved_joint(id, &ctx));
            let camera = &app.doc.camera;
            assert_eq!(camera.projection, projection);
            assert_eq!(app.tool, Tool::Orbit);
            let mut inset = Camera::default();
            location::orient(&mut inset);
            assert!(camera.right().distance(inset.right()) < 1e-9);
            assert!(camera.up().distance(inset.up()) < 1e-9);
            assert!(camera.target.distance(app.orbit_center()) < 1e-9);
            app.view_transition = None;
        }
    }

    #[test]
    fn joint_type_grid_exposes_every_profile_without_a_disclosure() {
        let ctx = egui::Context::default();
        let mut current = JointKind::LooseTongue;
        let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.set_width(280.);
            palette::selector(ui, &mut current);
        });
        let labels: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.job.text.as_str()),
            _ => None,
        }).collect();
        for kind in JointKind::ALL {
            let label = palette::short_label(kind, false);
            assert_eq!(labels.iter().filter(|&&s| s == label).count(), 1, "{kind:?}");
        }
    }

    #[test]
    fn focus_frames_the_machining_overlap_without_editing_the_boards() {
        let (mut app, ctx, members) = fixture();
        app.main_section = MainSection::Joinery;
        app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        app.connection_sidebar_selection(&ctx);
        let model = app.doc.model.clone();
        let overlap = model.prepare_joinery(members).unwrap().overlap();
        let target = overlap.frame.world((overlap.bounds.0 + overlap.bounds.1) * 0.5);
        app.focus_stage_joint(&ctx);
        assert!(app.doc.camera.target.distance(target) < app.doc.camera.distance * 0.15);
        assert_eq!(app.doc.model, model);
        assert!(app.doc.history.undo_label().is_none());
    }

    #[test]
    fn saved_stage_edit_previews_without_writing_then_reuses_the_joint_id_and_undo_step() {
        let (mut app, ctx, members) = fixture();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        let original = app.doc.model.clone();
        let id = *original.connections.keys().next().unwrap();
        let render_editor = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };
        render_editor(&mut app);
        let edit = app.joinery_dialog.saved_edit.as_mut().unwrap();
        edit.settings.clearance = 0.0007;
        edit.members.swap(0, 1);
        render_editor(&mut app);
        assert_eq!(app.doc.model, original);
        assert_eq!(app.joinery_edit_members(), Some([members[1], members[0]]));
        let preview = triangles(app.joinery_dialog.preview_model().unwrap());
        assert_eq!(rendered_triangles(&mut app, &ctx), preview);
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.doc.model.connections.len(), 1);
        assert_eq!(app.doc.model.connections[&id].members, [members[1], members[0]]);
        assert_eq!(rendered_triangles(&mut app, &ctx), preview);
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model, original);
    }

    #[test]
    fn copied_rail_defaults_to_pocket_entry_unless_the_order_is_explicit() {
        let (mut app, ctx, [rail, side]) = fixture();
        let model = &mut app.doc.model;
        let panel = BTreeSet::from([side]);
        model.rotate_selection(&panel, DVec3::new(0.25, 0., 0.), DVec3::Y, -90.).unwrap();
        model.move_selection(&panel, DVec3::X * 0.09).unwrap();
        model.move_selection(&BTreeSet::from([rail]), DVec3::Z * 0.25).unwrap();
        let source = model.copy_entities(&BTreeSet::from([rail]));
        let copy = *model.paste_entities(&source, -DVec3::Z * 0.25).first().unwrap();
        app.main_section = MainSection::Joinery;
        app.selected = BTreeSet::from([copy, side]);
        app.connection_sidebar_selection(&ctx);
        assert_eq!(app.joinery_dialog.members, Some([side, copy]));
        let render = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };
        render(&mut app);
        app.joinery.settings.kind = JointKind::PocketScrew;
        render(&mut app);
        let preview = app.active_joint_preview().unwrap();
        assert_eq!(preview.members, [copy, side]);
        assert!(preview.result.is_ok());
        assert!(!app.joinery.reverse);

        app.joinery.reverse = true;
        render(&mut app);
        assert_eq!(app.joinery_edit_members(), Some([side, copy]));
        assert_eq!(app.defect_message(), tr!("joinery.swap_first_and_second_boards"));

        app.set_joinery_board_order([side, copy]);
        render(&mut app);
        assert_eq!(app.joinery_edit_members(), Some([side, copy]));
        assert!(!app.apply_joint_preview(&ctx));
        app.set_joinery_board_order([copy, side]);
        render(&mut app);
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.doc.model.connections.values().next().unwrap().members, [copy, side]);
    }

    #[test]
    fn flush_corner_pocket_screws_preview_and_apply_without_extending_either_board() {
        use benchup_core::joinery::JointFault;

        let (mut app, ctx, members) = fixture();
        let side = BTreeSet::from([members[1]]);
        app.doc.model.rotate_selection(&side, DVec3::new(0.25, 0., 0.), DVec3::Y, -90.).unwrap();
        app.doc.model.move_selection(&side, DVec3::X * 0.09).unwrap();
        let original = app.doc.model.clone();
        assert!(original.touching_joinery_extension(members).is_some());
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.joinery.settings = JointSettings {
            kind: JointKind::PocketScrew, depth_axis: 1, width_axis: 0, ..Default::default()
        };
        let render_editor = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };

        // With the side first the drill would have to enter a narrow edge.
        app.joinery.reverse = true;
        render_editor(&mut app);
        assert_eq!(app.defect_message(), tr!("joinery.swap_first_and_second_boards"));
        assert!(!app.apply_joint_preview(&ctx));

        app.joinery.reverse = false;
        app.joinery.settings.pocket_depth = 0.05;
        render_editor(&mut app);
        assert_eq!(app.active_defect(members).unwrap().fault, JointFault::InvalidCut);
        assert!(!app.apply_joint_preview(&ctx));

        app.joinery.settings.pocket_depth = 0.01;
        for create_overlap in [false, true] {
            app.joinery.create_overlap = create_overlap;
            render_editor(&mut app);
            let preview = app.active_joint_preview().unwrap();
            assert!(preview.extension.is_none());
            assert_eq!((preview.settings.depth_axis, preview.settings.width_axis), (0, 1));
            assert!(app.active_defect(members).is_none());
            assert_eq!(app.doc.model, original);
        }
        let preview = app.joinery_dialog.preview_model().unwrap().clone();
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.doc.model.connections.len(), 1);
        assert_eq!(app.doc.model.vertices, original.vertices);
        let result = app.doc.model.evaluate_joinery();
        assert!(result.errors.is_empty());
        assert_eq!(result.model, preview);
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model, original);
    }

    #[test]
    fn touching_half_lap_previews_then_applies_stock_and_joint_in_one_edit() {
        let (mut app, ctx, members) = fixture();
        let stem = BTreeSet::from([members[1]]);
        app.doc.model.rotate_selection(&stem, DVec3::new(0.25, 0., 0.), DVec3::Z, 90.).unwrap();
        app.doc.model.move_selection(&stem, DVec3::Y * 0.1).unwrap();
        let original = app.doc.model.clone();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.joinery.settings.kind = JointKind::HalfLap;
        let render_editor = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };

        render_editor(&mut app);
        assert!(app.joinery_dialog.preview_model().is_none());
        app.joinery.create_overlap = true;
        render_editor(&mut app);
        assert_eq!(app.doc.model, original);
        assert!(app.doc.history.undo_label().is_none());
        assert!(app.joinery_dialog.preview_model().is_some());
        assert!(app.active_defect(members).is_none());

        app.revert_joint_draft(&ctx);
        assert_eq!(app.doc.model, original);
        assert!(app.joinery_dialog.preview_model().is_none());
        app.joinery.create_overlap = true;
        render_editor(&mut app);
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.doc.model.connections.len(), 1);
        let (lo, hi) = app.doc.model.selection_bounds(&stem).unwrap();
        assert!(lo.y.abs() < 1e-7);
        assert!((hi.y - 0.4).abs() < 1e-7);
        assert!(app.doc.model.evaluate_joinery().errors.is_empty());
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model, original);
        assert!(app.doc.history.undo_label().is_none());
    }

    #[test]
    fn rabbet_preview_flags_the_crossbar_when_clearance_severs_it() {
        let (mut app, ctx, [bar, stem]) = fixture();
        let stem_selection = BTreeSet::from([stem]);
        app.doc.model.rotate_selection(&stem_selection, DVec3::new(0.25, 0., 0.), DVec3::Z, 90.).unwrap();
        app.doc.model.move_selection(&stem_selection, DVec3::new(-0.08, 0.1, 0.)).unwrap();
        let original = app.doc.model.clone();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.joinery.create_overlap = true;
        app.joinery.reverse = true;
        app.joinery.settings = JointSettings {
            kind: JointKind::Rabbet, depth_axis: 1, width_axis: 0, clearance: 0.0002,
            ..Default::default()
        };
        let render_editor = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };

        let ordered = [stem, bar];
        render_editor(&mut app);
        assert!(app.joinery_dialog.preview_model().is_some());
        let defect = app.active_defect(ordered).unwrap();
        assert_eq!(defect.fault, benchup_core::joinery::JointFault::Detached);
        assert_eq!(defect.member, Some(1));

        app.joinery.settings.width_axis = 2;
        render_editor(&mut app);
        assert!(app.joinery_dialog.preview_model().is_some());
        assert!(app.active_defect(ordered).is_none());
        assert_eq!(app.doc.model, original);
    }

    #[test]
    fn reversed_tee_asks_to_swap_boards_until_the_stem_is_first() {
        use benchup_core::joinery::JointFault;

        let (mut app, ctx, members) = fixture();
        let stem = BTreeSet::from([members[1]]);
        app.doc.model.rotate_selection(&stem, DVec3::new(0.25, 0., 0.), DVec3::Z, 90.).unwrap();
        app.doc.model.move_selection(&stem, DVec3::Y * 0.1).unwrap();
        let original = app.doc.model.clone();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.joinery.reverse = false;
        let render_editor = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };

        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        app.doc.camera.target = DVec3::new(0.15, 0.19, 0.02);
        app.doc.camera.distance = 0.95;
        let warning_rows = |app: &mut BenchUpApp, rect, message: &str| {
            let output = ctx.run_test_ui(
                egui::RawInput { screen_rect: Some(rect), ..Default::default() },
                |ui| app.stage_joint_labels(ui, rect),
            );
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == message => Some(text.galley.rows.len()),
                _ => None,
            })
        };
        let swap = tr!("joinery.swap_first_and_second_boards");
        let overlap = tr!("joinery.create_overlap");
        let swap_and_overlap = tr!("joinery.swap_and_enable_create_overlap", swap = swap, overlap = overlap);
        for create_overlap in [false, true] {
            app.joinery.create_overlap = create_overlap;
            render_editor(&mut app);
            let defect = app.active_defect(members).unwrap();
            assert_eq!(defect.fault, JointFault::ReversedTee);
            assert_eq!(defect.member, None);
            assert_eq!(defect.triangles.len(), 2);
            let message = if create_overlap { swap } else { &swap_and_overlap };
            assert_eq!(warning_rows(&mut app, rect, message), Some(1));
            if !create_overlap {
                let narrow = Rect::from_min_size(rect.min, egui::vec2(160., rect.height()));
                assert!(warning_rows(&mut app, narrow, message).is_some_and(|rows| rows > 1));
            }
            assert!(!app.apply_joint_preview(&ctx));
            assert_eq!(app.doc.model, original);
        }
        let preview = app.joinery_dialog.preview.as_ref().unwrap();
        assert_eq!(preview.result.as_ref().err().map(String::as_str), Some(tr!("joinery.tee_swap_boards")));

        app.joinery.reverse = true;
        let ordered = [members[1], members[0]];
        app.joinery.create_overlap = false;
        render_editor(&mut app);
        assert_eq!(app.active_defect(ordered).map(|defect| defect.fault), Some(JointFault::NoOverlap));
        let enable_overlap = tr!("joinery.enable_create_overlap", overlap = overlap);
        assert_eq!(warning_rows(&mut app, rect, &enable_overlap), Some(1));

        app.joinery.create_overlap = true;
        render_editor(&mut app);
        assert!(app.joinery_dialog.preview_model().is_some());
        assert!(app.active_defect(ordered).is_none());
        assert!(app.defect_message().is_empty());
        assert!(app.apply_joint_preview(&ctx));

        // A saved joint with the same invalid order also shows the swap warning.
        let id = *app.doc.model.connections.keys().next().unwrap();
        app.doc.model.connections.get_mut(&id).unwrap().members.swap(0, 1);
        app.open_saved_joint(id, &ctx);
        render_editor(&mut app);
        assert!(app.joinery_dialog.preview.is_none());
        let revision = app.document_revision(&ctx);
        app.inspect_joint(revision);
        assert_eq!(app.active_defect(members).map(|defect| defect.fault),
            Some(JointFault::ReversedTee));
        assert_eq!(warning_rows(&mut app, rect, swap), Some(1));
        assert_eq!(app.doc.model.evaluate_joinery().errors,
            vec![(id, tr!("joinery.tee_swap_boards").to_owned())]);
    }

    #[test]
    fn touching_stock_extends_only_for_profiles_that_require_overlap() {
        let (mut app, ctx, members) = fixture();
        let stem = BTreeSet::from([members[1]]);
        app.doc.model.rotate_selection(&stem, DVec3::new(0.25, 0., 0.), DVec3::Z, 90.).unwrap();
        app.doc.model.move_selection(&stem, DVec3::Y * 0.1).unwrap();
        let original = app.doc.model.clone();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.joinery.reverse = true;
        let ordered = [members[1], members[0]];
        let extension = original.touching_joinery_extension(ordered).unwrap();
        let mut extended = original.clone();
        extended.extend_joinery_stock(extension).unwrap();
        app.joinery.create_overlap = true;

        for kind in JointKind::ALL {
            // Long enough to pass through the 300 mm stem, which comes first here.
            app.joinery.settings = JointSettings { kind, screw_length: 0.32, ..Default::default() };
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
            let preview = app.joinery_dialog.preview.as_ref().unwrap();
            let uses_contact = kind.supports_face_contact();
            assert_eq!(preview.extension, (!uses_contact).then_some(extension), "{kind:?}");
            assert_eq!(preview.members, ordered);
            assert_eq!(preview.settings.kind, kind);
            let (depth, width) = (preview.settings.depth_axis, preview.settings.width_axis);
            let mut expected = if uses_contact { original.clone() } else { extended.clone() };
            let stock = expected.prepare_joinery(ordered).unwrap();
            assert!(stock.supported_axes(&preview.settings).contains(&(depth, width)), "{kind:?}");

            expected.add_connection(Connection {
                members: ordered,
                entry_face: None,
                operation: ConnectionOperation::Joinery(preview.settings.clone()),
            }).unwrap();
            let evaluated = expected.evaluate_joinery();
            assert_eq!(preview.result.is_ok(), evaluated.errors.is_empty(), "{kind:?}");
            if let Ok((_, geometry)) = &preview.result {
                assert_eq!(geometry.source.as_ref(), Some(&expected));
            }
            assert_eq!(app.doc.model, original);
        }
    }

    #[test]
    fn matching_joint_creation_scopes_only_free_identical_contacts_and_undoes_as_one() {
        let (mut app, ctx, members) = fixture();
        let model = &mut app.doc.model;
        let copy = model.copy_entities(&BTreeSet::from(members));
        let mut duplicate = |y| -> [u64; 2] {
            model.paste_entities(&copy, DVec3::Y * y).into_iter().collect::<Vec<_>>().try_into().unwrap()
        };
        let matched = duplicate(1.);
        let locked = duplicate(2.);
        let other = duplicate(3.);
        let saved = duplicate(4.);
        model.locked.insert(locked[0]);
        model.move_selection(&BTreeSet::from([other[1]]), DVec3::X * 0.01).unwrap();
        model.add_connection(Connection { members: saved, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()) }).unwrap();
        let before = model.clone();
        app.open_joinery(&ctx);
        let render = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };
        render(&mut app);
        assert_eq!(app.joinery_dialog.peer_count, 1);
        assert!(app.joinery_dialog.preview.as_ref().unwrap().matching.is_empty());
        app.joinery.apply_matching = true;
        render(&mut app);
        let preview = app.joinery_dialog.preview.as_ref().unwrap();
        assert_eq!(preview.matching.len(), 1);
        let source = preview.result.as_ref().unwrap().1.source.as_ref().unwrap().clone();
        assert_eq!(source.connections.len(), 3);
        assert!(source.has_joinery_between(matched));
        assert!(!source.has_joinery_between(locked) && !source.has_joinery_between(other));
        assert_eq!(app.doc.model, before);
        app.joinery.apply_matching = false;
        assert!(!app.apply_joint_preview(&ctx), "a stale broader scope must not apply");
        render(&mut app);
        assert!(app.apply_joint_preview(&ctx));
        assert!(!app.doc.model.has_joinery_between(matched));
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model, before);
        app.joinery.apply_matching = true;
        render(&mut app);
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.doc.model, source);
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model, before);
    }

    #[test]
    fn matching_joint_revert_restores_both_orders_and_keeps_history_and_scope() {
        let (mut app, ctx, members) = fixture();
        app.open_joinery(&ctx);
        let render = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };
        render(&mut app);
        let initial = app.joinery.settings.clone();
        let stock = app.doc.model.clone();
        app.joinery.reverse = true;
        app.joinery.settings.clearance = 0.0005;
        render(&mut app);
        app.revert_joint_draft(&ctx);
        assert_eq!(app.joinery_edit_members(), Some(members));
        assert_eq!(app.joinery.settings, initial);
        assert_eq!(app.doc.history.position(), 0);
        assert_eq!(app.doc.model, stock);
        assert!(app.apply_joint_preview(&ctx));
        let copy = app.doc.model.copy_entities(&BTreeSet::from(members));
        app.doc.model.paste_entities(&copy, DVec3::Y);
        let original = app.doc.model.clone();
        let position = app.doc.history.position();
        app.joinery.apply_matching = true;
        render(&mut app);
        let edit = app.joinery_dialog.saved_edit.as_mut().unwrap();
        edit.settings.clearance = 0.0007;
        edit.members.swap(0, 1);
        render(&mut app);
        assert_eq!(app.joinery_dialog.preview.as_ref().unwrap().matching.len(), 1);
        app.revert_joint_draft(&ctx);
        assert!(app.joinery_dialog.preview.is_none());
        assert_eq!(app.joinery_edit_members(), Some(members));
        assert_eq!(app.draft_settings(), &initial);
        assert!(app.joinery.apply_matching);
        assert_eq!(app.doc.history.position(), position);
        assert_eq!(app.doc.model, original);
        app.joinery.apply_matching = false;
        app.joinery_dialog.saved_edit.as_mut().unwrap().settings.clearance = 0.0004;
        render(&mut app);
        assert!(app.apply_joint_preview(&ctx));
        let changed = original.connections.iter().filter(|(id, joint)| app.doc.model.connections[id] != **joint).count();
        assert_eq!(changed, 1);
    }

    #[test]
    fn matching_joint_edits_are_previewed_and_undone_together() {
        let (mut app, ctx, members) = fixture();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        let id = *app.doc.model.connections.keys().next().unwrap();
        let copy = app.doc.model.copy_entities(&members.into_iter().collect());
        app.doc.model.paste_entities(&copy, DVec3::Y);
        let before = app.doc.model.clone();
        let original = before.connections[&id].clone();
        let peers = app.matching_joints(&ctx,id,&original);
        assert_eq!(peers.len(),1);
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        app.joinery.apply_matching = true;
        app.joinery_dialog.saved_edit.as_mut().unwrap().settings.tenon_length = Some(0.025);
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        assert_eq!(app.joinery_dialog.preview.as_ref().unwrap().matching, [Peer::Edit(peers[0])]);
        assert_eq!(app.doc.model,before);
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.doc.model.connections[&id].operation,app.doc.model.connections[&peers[0]].operation);
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model,before);
    }

    #[test]
    fn pocket_joint_previews_apply_the_same_machining_and_reuse_unchanged_geometry() {
        for kind in [JointKind::Screw, JointKind::PocketScrew, JointKind::Dowel, JointKind::Biscuit, JointKind::Domino, JointKind::Groove, JointKind::LooseTongue] {
            let (mut app, ctx, members) = fixture();
            let stock = app.doc.model.clone();
            app.joinery.settings.kind = kind;
            // The screw enters the far end of the 300 mm first board.
            app.joinery.settings.screw_length = 0.3;
            app.open_joinery(&ctx);
            assert!(app.refresh_joint_preview());
            let preview = app.joinery_dialog.preview.as_ref().unwrap().result.as_ref()
                .unwrap_or_else(|error| panic!("{kind:?}: {error}"));
            let volumes = members.map(|id| preview.1.result.as_ref().unwrap().model.solid_volume(id).unwrap());
            assert!(!app.refresh_joint_preview(), "unchanged camera frames reuse the pocket geometry");
            assert_eq!(app.doc.model, stock, "preview must preserve source boards");
            assert!(app.apply_joint_preview(&ctx));
            assert_eq!(app.doc.model.vertices, stock.vertices);
            assert_eq!(app.doc.model.objects, stock.objects);
            let result = app.doc.model.evaluate_joinery();
            assert!(result.errors.is_empty());
            for (id, volume) in members.into_iter().zip(volumes) {
                assert!((result.model.solid_volume(id).unwrap() - volume).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn screw_settings_show_the_spacing_and_explain_reversed_boards() {
        let (mut app, ctx, members) = fixture();
        // Stand the second board up, so its end meets the edge of the first.
        let stem = BTreeSet::from([members[1]]);
        app.doc.model.rotate_selection(&stem, DVec3::new(0.25, 0., 0.), DVec3::Z, 90.).unwrap();
        app.doc.model.move_selection(&stem, DVec3::Y * 0.1).unwrap();
        app.main_section = MainSection::Joinery;
        app.connection_sidebar_selection(&ctx);
        app.joinery.settings = JointSettings {
            kind: JointKind::Screw, pocket_count: 2, screw_length: 0.15,
            screw_end_distance: 0.02, ..Default::default()
        };
        let texts = |app: &mut BenchUpApp| -> Vec<String> {
            let mut texts = Vec::new();
            for _ in 0..2 {
                let output = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
                texts = output.shapes.iter().filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                    _ => None,
                }).collect();
            }
            texts
        };
        let short = tr!("joinery.screw_too_short").to_owned();
        let shown = texts(&mut app);
        for label in ["joinery.screw_length", "joinery.screw_head", "joinery.screw_end_distance", "joinery.screw_spacing"] {
            let label = match label {
                "joinery.screw_length" => tr!("joinery.screw_length"),
                "joinery.screw_head" => tr!("joinery.screw_head"),
                "joinery.screw_end_distance" => tr!("joinery.screw_end_distance"),
                _ => tr!("joinery.screw_spacing"),
            };
            assert!(shown.iter().any(|text| text == label), "{label}: {shown:?}");
        }
        // The second board is 100 mm wide, less 20 mm at each end.
        assert!(shown.iter().any(|text| text.trim() == "0.060 m"), "{shown:?}");
        let before = app.joinery.settings.clone();
        app.doc.display.units.length = benchup_core::LengthUnit::Inches;
        app.doc.display.units.length_format = benchup_core::LengthFormat::Fractional;
        let imperial = texts(&mut app);
        for expected in ["2 3/8 in", "5 7/8 in", "13/16 in"] {
            assert!(imperial.iter().any(|text| text.trim() == expected), "{expected}: {imperial:?}");
        }
        assert_eq!(before, app.joinery.settings);
        assert!(!shown.contains(&short));
        assert!(app.joinery_dialog.preview.as_ref().unwrap().result.is_ok());

        app.joinery.reverse = true;
        let shown = texts(&mut app);
        assert!(shown.contains(&short), "{shown:?}");
        assert!(app.joinery_dialog.preview.as_ref().is_none_or(|preview| preview.result.is_err()));
    }

    #[test]
    fn joints_between_touching_boards_draw_with_highlights_on() {
        for kind in [JointKind::Biscuit, JointKind::Domino, JointKind::Dowel, JointKind::Groove, JointKind::LooseTongue, JointKind::Screw, JointKind::PocketScrew] {
            let (mut app, ctx, members) = fixture();
            app.doc.model.move_selection(&BTreeSet::from([members[1]]), DVec3::X * 0.05).unwrap();
            app.main_section = MainSection::Joinery;
            app.doc.display.wood_joinery = true;
            let settings = JointSettings { kind, screw_length: 0.33, screw_end_distance: 0.02, ..Default::default() };
            let id = app.doc.model.add_connection(Connection { members, entry_face: None,
                operation: ConnectionOperation::Joinery(settings) }).unwrap();
            // Change the number of screws or inserts in the open joint, then
            // click away: highlights return once nothing is selected.
            assert!(app.open_saved_joint(id, &ctx), "{kind:?}");
            app.joinery_dialog.saved_edit.as_mut().unwrap().settings.pocket_count = 2;
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
            assert!(!rendered_triangles(&mut app, &ctx).is_empty(), "{kind:?}");
            assert!(app.apply_joint_preview(&ctx), "{kind:?}");
            app.selected.clear();
            app.connection_sidebar_selection(&ctx);
            assert!(app.joint_indicators_visible(), "{kind:?}");
            assert!(!rendered_triangles(&mut app, &ctx).is_empty(), "{kind:?}");
            assert_eq!(app.joinery_geometry.regions.len(), 1, "{kind:?}");
        }
    }

    fn trim_preview_fixture() -> (BenchUpApp, egui::Context, [u64; 2]) {
        let (mut app, ctx, members) = fixture();
        app.doc.model.move_selection(&BTreeSet::from([members[1]]), -DVec3::X * 0.25).unwrap();
        for vertex in app.doc.model.vertices.values_mut() { vertex.position.x *= 2.; }
        app.doc.model.rotate_selection(&BTreeSet::from([members[1]]),
            DVec3::new(0.3, 0.05, 0.02), DVec3::Z, 35.).unwrap();
        app.open_joinery(&ctx);
        app.joinery.settings = JointSettings {
            kind: JointKind::HalfLap, trim: TrimBoard::First, trim_axis: Some(0),
            clearance: 0., ..Default::default()
        };
        app.doc.display.wood_joinery = true;
        (app, ctx, members)
    }

    fn triangles(model: &Model) -> Vec<[DVec3; 3]> {
        let mut faces = renderer::FaceCache::default();
        faces.update(model);
        faces.iter().flat_map(|(_, face)| face.triangles.iter().copied()).collect()
    }

    fn rendered_triangles(app: &mut BenchUpApp, ctx: &egui::Context) -> Vec<[DVec3; 3]> {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let _ = ctx.run_test_ui(egui::RawInput {
            screen_rect: Some(rect), ..Default::default()
        }, |ui| app.paint_scene(ui, rect));
        triangles(&app.render_model.shared())
    }

    #[test]
    fn trim_direction_and_kept_end_render_the_same_solids_before_and_after_apply() {
        let (mut app, ctx, _) = trim_preview_fixture();
        let source = app.doc.model.clone();
        let mut previous = triangles(&source);
        for (trim, trim_axis, keep_end) in [
            (TrimBoard::First, Some(0), KeepEnd::Lower),
            (TrimBoard::First, Some(0), KeepEnd::Upper),
            (TrimBoard::Second, Some(1), KeepEnd::Lower),
            (TrimBoard::Second, None, KeepEnd::Upper),
        ] {
            app.joinery.settings.trim = trim;
            app.joinery.settings.trim_axis = trim_axis;
            app.joinery.settings.keep_end = keep_end;
            assert!(app.refresh_joint_preview());
            assert!(app.joint_highlight_preview_key().is_some());
            let expected = triangles(app.joinery_dialog.preview_model().unwrap());
            let actual = rendered_triangles(&mut app, &ctx);
            assert_eq!(actual, expected, "the solid viewport must use the draft's trimmed geometry");
            assert_ne!(actual, previous, "changing the trim must visibly replace the previous solid");
            let (_, draft) = app.active_joint_preview().unwrap().result.as_ref().unwrap();
            assert_eq!(draft.regions.len(), 1, "guides must come from the same evaluated draft");
            let revision = draft.revision;
            let builds = app.scene_cache.mesh_builds;
            assert!(!app.refresh_joint_preview(), "unchanged settings must not schedule another repaint");
            assert_eq!(rendered_triangles(&mut app, &ctx), actual);
            assert_eq!(app.active_joint_preview().unwrap().result.as_ref().unwrap().1.revision, revision);
            assert_eq!(app.scene_cache.mesh_builds, builds, "unchanged previews must reuse the rendered mesh");
            assert_eq!(app.doc.model, source);
            assert!(app.doc.history.undo_label().is_none());
            assert!(!app.project.modified);
            previous = actual;
        }
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(rendered_triangles(&mut app, &ctx), previous,
            "Applying must preserve the solid geometry already shown in the preview");
    }

    #[test]
    fn stale_invalid_and_closed_drafts_restore_the_committed_viewport() {
        let (mut app, ctx, _) = trim_preview_fixture();
        let mut saved_display = serde_json::to_value(&app.doc.display).unwrap();
        saved_display["joinery_preview"] = serde_json::Value::Bool(false);
        app.doc.display = serde_json::from_value(saved_display).unwrap();
        let stock = triangles(&app.doc.model);
        app.refresh_joint_preview();
        let preview = rendered_triangles(&mut app, &ctx);
        assert_ne!(preview, stock);
        app.joinery.settings.keep_end = KeepEnd::Upper;
        assert!(app.joint_highlight_preview_key().is_none());
        assert_eq!(rendered_triangles(&mut app, &ctx), stock, "do not render an out-of-date trim");
        app.refresh_joint_preview();
        assert_ne!(rendered_triangles(&mut app, &ctx), stock);
        app.joinery.reverse = true;
        assert_eq!(rendered_triangles(&mut app, &ctx), stock, "part order belongs to the draft key");
        app.refresh_joint_preview();
        assert!(app.joint_highlight_preview_key().is_some());
        let mut history = app.doc.model.clone();
        history.move_selection(&app.selected, DVec3::Z).unwrap();
        let history_triangles = triangles(&history);
        app.history_preview = Some(history);
        assert_eq!(rendered_triangles(&mut app, &ctx), history_triangles, "history must take precedence over the draft");
        app.history_preview = None;
        app.joinery.settings.clearance = 0.01;
        app.refresh_joint_preview();
        assert!(app.joinery_dialog.preview.as_ref().unwrap().result.is_err());
        assert_eq!(rendered_triangles(&mut app, &ctx), stock);
        app.joinery.settings.clearance = 0.;
        app.refresh_joint_preview();
        assert_ne!(rendered_triangles(&mut app, &ctx), stock);
        app.switch_main_section(MainSection::Design, &ctx);
        assert_eq!(rendered_triangles(&mut app, &ctx), stock);
        assert!(app.doc.model.connections.is_empty());
        assert!(!app.project.modified);
    }

    #[test]
    fn nested_draft_preview_preserves_the_same_group_scope_as_an_applied_joint() {
        let (mut app, ctx, members) = trim_preview_fixture();
        let boards = app.doc.model.copy_entities(&BTreeSet::from(members));
        let group = app.doc.model.make_object(&BTreeSet::from(members), false, "Draft assembly").unwrap();
        let members: [u64; 2] = app.doc.model.objects[&group].entities.iter().copied()
            .collect::<Vec<_>>().try_into().unwrap();
        app.doc.model.edit_context = None;
        let outside: [u64; 2] = app.doc.model.paste_entities(&boards, DVec3::Y * 0.4).into_iter()
            .collect::<Vec<_>>().try_into().unwrap();
        let outside_joint = app.doc.model.add_connection(Connection {
            members: outside, entry_face: None,
            operation: ConnectionOperation::Joinery(app.joinery.settings.clone()),
        }).unwrap();
        app.doc.model.make_object(&BTreeSet::from(outside), false, "Other assembly").unwrap();
        let outside = app.doc.model.connections[&outside_joint].members;
        app.navigate_context(Some(group), &ctx);
        app.selected = BTreeSet::from(members);
        app.open_joinery(&ctx);
        let source = app.doc.model.clone();
        app.refresh_joint_preview();
        let model = app.joinery_dialog.preview_model().unwrap();
        let mut root_preview = model.clone();
        let mut root_source = source.clone();
        root_preview.edit_context = None;
        root_source.edit_context = None;
        for member in outside {
            assert!((root_preview.solid_volume(member).unwrap() - root_source.solid_volume(member).unwrap()).abs() < 1e-10,
                "joints outside the edited assembly must remain suspended during preview");
        }
        let preview = rendered_triangles(&mut app, &ctx);
        assert_eq!(app.doc.model, source);
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(rendered_triangles(&mut app, &ctx), preview);
    }

    #[test]
    fn picking_a_depth_axis_keeps_width_when_it_fits() {
        let supported = [(0, 1), (0, 2), (1, 2)];
        assert_eq!(orientation_depth_choices(&supported, 2), [Some((0, 2)), Some((1, 2)), None]);
        assert_eq!(orientation_depth_choices(&supported, 1), [Some((0, 1)), Some((1, 2)), None]);
    }

    #[test]
    fn new_dovetails_fit_the_displayed_width_while_saved_count_layouts_stay_intact() {
        let (app, ctx, members) = fixture();
        let legacy = JointSettings {
            kind: JointKind::Dovetail, dovetails: 3, clearance: 0., ..Default::default()
        };
        let mut saved = legacy.clone();
        let mut draft = legacy.clone();
        for (settings, new_joint) in [(&mut saved, false), (&mut draft, true)] {
            let mut orientations = OrientationCache::default();
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                fields(ui, app.doc.display.units, settings, &app.doc.model, members, &mut orientations, 1, new_joint, None);
            });
        }
        assert_eq!(saved.dovetail_width, None);
        assert_eq!(saved.dovetail_layout(0.1).unwrap().0, 3);
        let displayed_width = legacy.dovetail_layout(0.1).unwrap().1;
        assert!((draft.dovetail_width.unwrap() - displayed_width).abs() < 1e-12);
        assert_eq!(draft.dovetail_layout(0.1).unwrap().0, 4,
            "the fixed width shown by a new joint must determine its automatic count");
    }

    #[test]
    fn editor_redraws_share_viewport_evaluation_and_refresh_after_settings_change() {
        let (mut app, ctx, _) = fixture();
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        app.doc.display.wood_joinery = true;
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let render = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200., 900.))),
                ..Default::default()
            }, |ui| {
                app.wood_joinery_contents(ui);
                app.paint_scene(ui, rect);
            });
        };
        render(&mut app);
        render(&mut app);
        let source = app.doc.model.clone();
        let revision = app.joinery_geometry.revision;
        let builds = app.scene_cache.mesh_builds;
        let orientations = app.joinery_dialog.orientations.builds;
        assert_eq!(orientations, 1);
        for _ in 0..4 { render(&mut app); }
        assert_eq!(app.doc.model, source);
        assert_eq!(app.joinery_geometry.revision, revision, "orbit/redraw must not repeat CSG");
        assert_eq!(app.joinery_geometry.diagnostic_evaluations, 0, "diagnostics share the viewport result");
        assert_eq!(app.joinery_dialog.orientations.builds, orientations);
        assert_eq!(app.scene_cache.mesh_builds, builds);

        let connection = app.doc.model.connections.values_mut().next().unwrap();
        let ConnectionOperation::Joinery(settings) = &mut connection.operation else { panic!() };
        settings.clearance += 0.0001;
        let (members, edited) = (connection.members, settings.clone());
        render(&mut app);
        assert_eq!(app.joinery_geometry.revision, revision + 1);
        // Orientation choices refresh for the new settings while reusing the
        // prepared stock intersection of unchanged boards.
        assert_eq!(app.joinery_dialog.orientations.builds, orientations);
        assert_eq!(app.joinery_dialog.orientations.entries[&members].settings, edited);
        assert_eq!(app.joinery_geometry.result.as_ref().unwrap().model,
            app.doc.model.evaluate_joinery().model, "the preview must reflect edited settings");
        render(&mut app);
        assert_eq!(app.joinery_geometry.revision, revision + 1);
    }

    #[test]
    fn editor_diagnostics_do_not_replace_the_history_preview_geometry_cache() {
        let (mut app, ctx, _) = fixture();
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        app.joinery_dialog.diagnostics.update(&app.doc.model, Some(&mut app.joinery_geometry));
        let mut history = app.doc.model.clone();
        let point = history.vertices.values_mut().next().unwrap();
        point.position.x += 0.001;
        app.joinery_geometry.update(&history);
        let revision = app.joinery_geometry.revision;
        for _ in 0..4 {
            app.joinery_dialog.diagnostics.update(&app.doc.model, None);
            assert_eq!(app.joinery_geometry.revision, revision);
        }
        assert_eq!(app.joinery_dialog.diagnostics.evaluations, 0);
        let ConnectionOperation::Joinery(settings) = &mut app.doc.model.connections.values_mut().next().unwrap().operation else { panic!() };
        settings.clearance += 0.0001;
        app.joinery_dialog.diagnostics.update(&app.doc.model, None);
        assert_eq!(app.joinery_dialog.diagnostics.errors, app.doc.model.evaluate_joinery().errors);
        assert_eq!(app.joinery_dialog.diagnostics.evaluations, 1);
        assert_eq!(app.joinery_geometry.revision, revision, "validation must not replace a separate viewport source");
        app.joinery_dialog.diagnostics.update(&app.doc.model, None);
        assert_eq!(app.joinery_dialog.diagnostics.evaluations, 1);
    }

    #[test]
    fn cached_editor_diagnostics_validate_saved_joints_even_when_stock_editing_suspends_them() {
        let (mut app, ctx, members) = fixture();
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        let valid = app.doc.model.clone();
        for id in app.doc.model.selection_vertices(&BTreeSet::from([members[1]])) {
            app.doc.model.vertices.get_mut(&id).unwrap().position.x += 1.;
        }
        assert!(app.doc.model.enter_object(members[0]));
        let mut cache = GeometryCache::default();
        cache.update(&app.doc.model);
        assert!(cache.result.as_ref().unwrap().errors.is_empty(), "the viewport suspends this relation");
        let expected = app.doc.model.evaluate_joinery().errors;
        assert_eq!(expected.len(), 1);
        assert_eq!(cache.source_errors(&app.doc.model), expected);
        assert_eq!(cache.source_errors(&app.doc.model), expected);
        assert_eq!(cache.diagnostic_evaluations, 1);
        app.doc.model.edit_context = None;
        assert_eq!(cache.source_errors(&app.doc.model), expected);
        assert_eq!(cache.diagnostic_evaluations, 1, "normal editing reuses viewport diagnostics");
        app.doc.model = valid;
        assert!(cache.source_errors(&app.doc.model).is_empty(), "repairs clear stale errors");
    }

    #[test]
    fn editor_orientation_cache_tracks_settings_parts_and_source_geometry() {
        let (mut app, _, members) = fixture();
        let mut cache = OrientationCache::default();
        let mut settings = JointSettings::default();
        let supported = app.doc.model.supported_joinery_axes(members, &settings);
        assert!(!supported.is_empty());
        for _ in 0..4 { assert_eq!(cache.supported(&app.doc.model, 1, members, &settings), supported); }
        assert_eq!(cache.builds, 1);
        settings.kind = JointKind::Finger;
        assert_eq!(cache.supported(&app.doc.model, 1, members, &settings),
            app.doc.model.supported_joinery_axes(members, &settings));
        let reversed = [members[1], members[0]];
        assert_eq!(cache.supported(&app.doc.model, 1, reversed, &settings),
            app.doc.model.supported_joinery_axes(reversed, &settings));
        assert_eq!(cache.builds, 2, "profile changes reuse the stock intersection");
        for id in app.doc.model.selection_vertices(&BTreeSet::from([members[1]])) {
            app.doc.model.vertices.get_mut(&id).unwrap().position.x += 1.;
        }
        assert!(cache.supported(&app.doc.model, 2, members, &settings).is_empty());
        assert_eq!(cache.builds, 3);
        assert_eq!(cache.entries.len(), 1, "drop choices belonging to older geometry");
    }

    #[test]
    fn pocket_dimension_and_saved_relation_edits_reuse_stock_orientation_measurements() {
        let (mut app, _, members) = fixture();
        let mut cache = OrientationCache::default();
        let mut revision = 1;
        let id = app.doc.model.add_connection(Connection { members, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()) }).unwrap();
        for kind in [JointKind::Biscuit, JointKind::Domino, JointKind::Groove, JointKind::LooseTongue] {
            let settings = JointSettings { kind, ..Default::default() };
            for edited in [
                settings.clone(),
                JointSettings { pocket_width: 0.025, ..settings.clone() },
                JointSettings { pocket_thickness: 0.006, ..settings.clone() },
                JointSettings { pocket_depth: 0.012, ..settings.clone() },
                JointSettings { pocket_count: 4, ..settings.clone() },
            ] {
                app.doc.model.connections.get_mut(&id).unwrap().operation = ConnectionOperation::Joinery(edited.clone());
                assert_eq!(cache.supported(&app.doc.model, revision, members, &edited),
                    app.doc.model.supported_joinery_axes(members, &edited));
                assert_eq!(cache.builds, 1, "settings changes must not repeat the stock boolean");
                revision += 1;
            }
        }
        app.doc.model.move_selection(&BTreeSet::from([members[1]]), DVec3::X).unwrap();
        assert!(cache.supported(&app.doc.model, revision, members, &JointSettings::default()).is_empty());
        assert_eq!(cache.builds, 2);
    }

    #[test]
    fn stamped_diagnostics_reuse_orbit_frames_and_invalidate_edits_and_scope() {
        let (mut app, _, members) = fixture();
        let id = app.doc.model.add_connection(Connection { members, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings { kind: JointKind::Domino, ..Default::default() }) }).unwrap();
        let mut diagnostics = EditorDiagnostics::default();
        diagnostics.update_for_revision(&app.doc.model, None, 1);
        assert!(diagnostics.errors.is_empty());
        for _ in 0..60 { diagnostics.update_for_revision(&app.doc.model, None, 1); }
        assert_eq!(diagnostics.evaluations, 1);
        if let ConnectionOperation::Joinery(settings) = &mut app.doc.model.connections.get_mut(&id).unwrap().operation {
            settings.pocket_thickness = 1.;
        }
        diagnostics.update_for_revision(&app.doc.model, None, 2);
        assert_eq!(diagnostics.evaluations, 2);
        assert_eq!(diagnostics.errors.len(), 1);
        // Editing scope is deliberately excluded from the shared scene revision.
        assert!(app.doc.model.enter_object(members[0]));
        diagnostics.update_for_revision(&app.doc.model, None, 2);
        assert_eq!(diagnostics.evaluations, 3);
        assert_eq!(diagnostics.errors.len(), 1, "stock editing must keep saved-joint diagnostics");
    }

    fn click_marker_at(app: &mut BenchUpApp, ctx: &egui::Context, rect: Rect, point: Pos2, visible: bool) {
        for pressed in [None, Some(true), Some(false)] {
            let mut events = vec![egui::Event::PointerMoved(point)];
            if let Some(pressed) = pressed {
                events.push(egui::Event::PointerButton {
                    pos: point, button: egui::PointerButton::Primary, pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run_test_ui(egui::RawInput {
                screen_rect: Some(rect), events, ..Default::default()
            }, |ui| {
                assert_eq!(app.joint_marker_under_pointer(ui.ctx(), rect), visible);
                app.joint_marker_handles(ui, rect);
            });
        }
    }

    #[test]
    fn joint_markers_follow_joinery_and_shaping_overview_visibility() {
        let (mut app, ctx, members) = fixture();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        app.doc.display.wood_joinery = true;
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        assert!(app.joint_markers(rect).is_empty());
        assert!(app.apply_joint_preview(&ctx));
        assert!(app.joint_markers(rect).is_empty());
        app.selected.clear();
        app.connection_sidebar_selection(&ctx);
        let markers = app.joint_markers(rect);
        assert_eq!(markers.len(), 1);
        let (joint, point) = markers[0];
        assert_eq!(app.doc.model.connections[&joint].members, members);
        for section in [MainSection::Design, MainSection::Shaping, MainSection::Joinery] {
            app.switch_main_section(section, &ctx);
            for enabled in [false, true] {
                app.doc.display.wood_joinery = enabled;
                for selection in [BTreeSet::new(), BTreeSet::from([members[0]]), BTreeSet::from(members)] {
                    app.selected = selection.clone();
                    if matches!(section, MainSection::Joinery | MainSection::Shaping)
                        && enabled && selection.is_empty()
                    {
                        let visible = app.joint_markers(rect);
                        assert_eq!(visible.len(), 1);
                        assert_eq!(visible[0].0, joint);
                        continue;
                    }
                    assert!(app.joint_markers(rect).is_empty());
                    click_marker_at(&mut app, &ctx, rect, point, false);
                    assert_eq!(app.main_section, section);
                    assert_eq!(app.selected, selection);
                    assert!(app.joinery_dialog.saved_edit.is_none());
                }
            }
        }
        app.switch_main_section(MainSection::Shaping, &ctx);
        app.selected.clear();
        let shaping_point = app.joint_markers(rect)[0].1;
        click_marker_at(&mut app, &ctx, rect, shaping_point, true);
        assert_eq!(app.main_section, MainSection::Joinery);
        assert_eq!(app.joinery_dialog.saved_edit.as_ref().unwrap().id, joint);
        assert!(app.joint_markers(rect).is_empty());
        app.selected.clear();
        app.connection_sidebar_selection(&ctx);
        app.view_transition = None;
        assert_eq!(app.joint_markers(rect)[0].0, joint);
    }

    #[test]
    fn clicking_joint_icons_enters_the_containing_group_and_opens_the_editor() {
        for (depth, component) in [(0, false), (1, false), (1, true), (3, false)] {
            let (mut app, ctx, members) = fixture();
            let joint = app.doc.model.add_connection(Connection {
                members, entry_face: None,
                operation: ConnectionOperation::Joinery(JointSettings::default()),
            }).unwrap();
            let mut roots = BTreeSet::from(members);
            for _ in 0..depth {
                let group = app.doc.model.make_object(&roots, component, "Assembly").unwrap();
                roots = BTreeSet::from([group]);
            }
            let members = app.doc.model.connections[&joint].members;
            let parent = app.doc.model.parent(members[0]);
            assert_eq!(app.doc.model.edit_context, None);
            app.selected = roots.clone();
            let source_view = SectionView::capture(&app.doc, app.orbit_origin);
            app.switch_main_section(MainSection::Joinery, &ctx);
            assert!(app.selected.is_empty());
            app.inspector = false;
            app.fasteners.open = true;
            app.doc.display.wood_joinery = true;
            sidebar::set_section_open(&ctx, "joinery_stage/editor", false);
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
            app.viewport = rect;
            app.doc.camera.fit(app.doc.model.bounds(), dv(rect.size()));
            let source = app.doc.model.clone();
            let markers = app.joint_markers(rect);
            assert_eq!(markers.len(), 1);
            let (id, point) = markers[0];
            assert_eq!(id, joint);
            click_marker_at(&mut app, &ctx, rect, point, true);
            assert!(app.joint_markers(rect).is_empty());
            assert_eq!(app.doc.model.edit_context, parent, "depth={depth}, component={component}");
            assert_eq!(app.selected, BTreeSet::from(members));
            assert_eq!(app.main_section, MainSection::Joinery);
            assert!(app.inspector);
            assert!(!app.fasteners.open);
            assert_eq!(BTreeSet::from(app.joinery_dialog.members.unwrap()), BTreeSet::from(members));
            assert!(app.fastener_pair_eligible(&ctx, members));
            app.connection_sidebar_selection(&ctx);
            assert_eq!(app.joinery_edit_members(), Some(members));
            let disclosure = egui::Id::unique("joint_marker_open_section");
            sidebar::restore_section(&ctx, disclosure, "joinery_stage/editor", false);
            assert!(egui::collapsing_header::CollapsingState::load(&ctx, disclosure).unwrap().is_open());
            assert_eq!(app.tool, Tool::Orbit);
            assert_eq!(app.joinery_dialog.saved_edit.as_ref().unwrap().id, joint);
            assert!(app.doc.camera.target.distance(app.stage_orbit_center().unwrap()) < 1e-9);
            app.switch_main_section(MainSection::Design, &ctx);
            assert_eq!(app.selected, roots);
            assert_eq!(SectionView::capture(&app.doc, app.orbit_origin), source_view);
            assert_eq!(app.doc.model, source, "opening the editor must only navigate");
            assert!(app.doc.history.undo_label().is_none());
            assert!(!app.project.modified);
        }
    }

    #[test]
    fn explicit_joint_pick_replaces_the_remembered_pair_and_view_from_design_and_shaping() {
        for section in [MainSection::Design, MainSection::Shaping] {
            let (mut app, ctx, members) = fixture();
            app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
            let copy = app.doc.model.copy_entities(&BTreeSet::from(members));
            let other: [u64; 2] = app.doc.model.paste_entities(&copy, DVec3::Y * 3.)
                .into_iter().collect::<Vec<_>>().try_into().unwrap();
            let add = |app: &mut BenchUpApp, members| app.doc.model.add_connection(Connection {
                members, entry_face: None, operation: ConnectionOperation::Joinery(Default::default()),
            }).unwrap();
            let previous = add(&mut app, other);
            let target = add(&mut app, [members[1], members[0]]);
            let group = app.doc.model.make_object(&members.into_iter().collect(), false, "Assembly").unwrap();
            let target_pair = app.doc.model.connections[&target].members;
            app.selected = BTreeSet::from([group]);
            assert!(app.open_saved_joint(previous, &ctx));
            app.doc.display.joinery_exploded = true;
            app.doc.camera.target = DVec3::splat(20.);
            app.doc.camera.distance = 60.;
            app.switch_main_section(section, &ctx);
            app.selected = BTreeSet::from([other[0]]);
            app.doc.camera.orbit(DVec2::new(43., 21.));
            app.doc.orbit_focus = Some(DVec3::X);
            let view = SectionView::capture(&app.doc, app.orbit_origin);
            assert!(app.open_saved_joint(target, &ctx));
            assert_eq!(app.main_section, MainSection::Joinery);
            assert_eq!(app.doc.model.edit_context, Some(group));
            assert_eq!(app.joinery_edit_members(), Some(target_pair));
            assert_eq!(app.joinery_dialog.saved_edit.as_ref().unwrap().id, target);
            assert_eq!(app.joinery_dialog.separation, 1.);
            assert!(app.doc.camera.target.distance(app.stage_orbit_center().unwrap()) < 1e-9);
            assert!(app.doc.camera.distance < 1.);
            app.switch_main_section(section, &ctx);
            assert_eq!(app.selected, BTreeSet::from([other[0]]));
            assert_eq!(app.doc.model.edit_context, None);
            assert_eq!(SectionView::capture(&app.doc, app.orbit_origin), view);
            app.switch_main_section(MainSection::Joinery, &ctx);
            assert_eq!(app.selected, BTreeSet::from(target_pair));
            assert_eq!(app.doc.model.edit_context, Some(group));
            assert!(!app.project.modified);
        }
    }

    #[test]
    fn joint_across_groups_restores_both_boards_and_respects_ancestor_protection() {
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/armchair.bup"))
                .unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        let ctx = egui::Context::default();
        let (&key, joint) = app.doc.model.connections.first_key_value().unwrap();
        let members = joint.members;
        let [a, b] = members.map(|id| app.doc.model.parent(id).unwrap());
        assert_ne!(a, b);
        app.doc.model.hidden.insert(a);
        assert!(!app.open_saved_joint(key, &ctx));
        app.doc.model.hidden.clear();
        app.doc.model.locked.insert(b);
        assert!(!app.open_saved_joint(key, &ctx));
        app.doc.model.locked.clear();
        assert!(app.open_saved_joint(key, &ctx));
        assert!(app.fastener_pair_eligible(&ctx, members));
        app.switch_main_section(MainSection::Design, &ctx);
        app.switch_main_section(MainSection::Joinery, &ctx);
        assert_eq!(app.selected, BTreeSet::from(members));
        assert!(app.fastener_pair_eligible(&ctx, members));
        app.doc.model.edit_context = Some(a);
        assert!(!app.fastener_pair_eligible(&ctx, members));
    }

    #[test]
    fn blocked_joint_icons_leave_selection_and_context_unchanged() {
        for blocked in 0..5 {
            let (mut app, ctx, members) = fixture();
            let joint = app.doc.model.add_connection(Connection {
                members, entry_face: None,
                operation: ConnectionOperation::Joinery(JointSettings::default()),
            }).unwrap();
            let group = app.doc.model.make_object(&BTreeSet::from(members), false, "Assembly").unwrap();
            let outer = app.doc.model.make_object(&BTreeSet::from([group]), false, "Outer").unwrap();
            let members = app.doc.model.connections[&joint].members;
            match blocked {
                0 => { app.doc.model.locked.insert(outer); }
                1 => { app.doc.model.hidden.insert(outer); }
                2 => { app.doc.model.locked.insert(members[0]); }
                3 => { app.screenshot.open = true; }
                _ => { app.doc.model.connections.remove(&joint); }
            }
            app.selected = BTreeSet::from([outer]);
            let source = app.doc.model.clone();
            let selected = app.selected.clone();
            assert!(!app.open_saved_joint(joint, &ctx));
            assert_eq!(app.doc.model, source);
            assert_eq!(app.selected, selected);
            assert_eq!(app.main_section, MainSection::Design);
            assert!(app.joinery_dialog.members.is_none());
        }
    }

    #[test]
    fn failed_separated_joint_keeps_a_marker_and_clears_error_after_repair() {
        let (mut app, ctx, members) = fixture();
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        app.selected.clear();
        app.connection_sidebar_selection(&ctx);
        app.doc.display.wood_joinery = true;
        let original = app.doc.model.clone();
        for id in app.doc.model.selection_vertices(&BTreeSet::from([members[1]])) {
            app.doc.model.vertices.get_mut(&id).unwrap().position.x += 0.5;
        }
        app.joinery_geometry.update(&app.doc.model);
        assert_eq!(app.joinery_geometry.result.as_ref().unwrap().errors.len(), 1);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        assert_eq!(app.joint_markers(rect).len(), 1);
        app.selected = BTreeSet::from(members);
        app.open_joinery(&ctx);
        assert_eq!(app.inspect_joint(42), Some(benchup_core::joinery::JointFault::NoOverlap));
        assert!(!app.active_defect(members).unwrap().triangles.is_empty());
        app.selected.clear();
        app.connection_sidebar_selection(&ctx);
        app.doc.model = original;
        app.joinery_geometry.update(&app.doc.model);
        assert!(app.joinery_geometry.result.as_ref().unwrap().errors.is_empty());
        assert_eq!(app.joint_markers(rect).len(), 1);
    }

    #[test]
    fn joint_icons_cuts_and_guides_follow_the_current_group_and_restore_at_root() {
        let (mut app, ctx, members) = fixture();
        app.switch_main_section(MainSection::Joinery, &ctx);
        let joint = app.doc.model.add_connection(Connection {
            members, entry_face: None,
            operation: ConnectionOperation::Joinery(JointSettings::default()),
        }).unwrap();
        let boards = app.doc.model.copy_entities(&BTreeSet::from(members));
        let group = app.doc.model.make_object(&BTreeSet::from(members), false, "Assembly").unwrap();
        let assembly = app.doc.model.copy_entities(&BTreeSet::from([group]));
        let sibling = *app.doc.model.paste_entities(&assembly, DVec3::Y * 0.4).iter().next().unwrap();
        app.doc.model.paste_entities(&boards, DVec3::Y * 0.8);
        let outer = app.doc.model.make_object(&BTreeSet::from([group]), false, "Outer").unwrap();
        let group = app.doc.model.parent(app.doc.model.connections[&joint].members[0]).unwrap();
        let board = app.doc.model.connections[&joint].members[0];
        let sibling_joint = *app.doc.model.connections.iter().find(|(_, connection)|
            app.doc.model.parent(connection.members[0]) == Some(sibling)).unwrap().0;
        let root_joint = *app.doc.model.connections.iter().find(|(_, connection)|
            app.doc.model.parent(connection.members[0]).is_none()).unwrap().0;
        let saved = app.doc.model.clone();
        let all = BTreeSet::from([joint, sibling_joint, root_joint]);
        app.doc.display.wood_joinery = true;
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
        app.doc.camera.fit(app.doc.model.bounds(), dv(rect.size()));

        for (context, visible) in [
            (None, all.clone()),
            (Some(outer), BTreeSet::new()),
            (Some(group), BTreeSet::from([joint])),
            (Some(board), BTreeSet::new()),
            (Some(sibling), BTreeSet::from([sibling_joint])),
            (None, all),
        ] {
            app.doc.model.edit_context = context;
            app.joinery_geometry.update(&app.doc.model);
            let evaluated = &app.joinery_geometry.result.as_ref().unwrap();
            assert!(evaluated.errors.is_empty());
            assert_eq!(app.joinery_geometry.regions.len(), visible.len());
            for (&id, connection) in &saved.connections {
                let pair = BTreeSet::from(connection.members);
                let stock = saved.copy_entities(&pair);
                let machined = evaluated.model.copy_entities(&pair);
                let stock_volume: f64 = connection.members.iter().map(|member|
                    stock.solid_volume(*member).unwrap()).sum();
                let visible_volume: f64 = connection.members.iter().map(|member|
                    machined.solid_volume(*member).unwrap()).sum();
                if visible.contains(&id) {
                    assert!(visible_volume < stock_volume - 1e-9,
                        "joint #{id} must cut its boards in context {context:?}");
                } else {
                    assert!((visible_volume - stock_volume).abs() < 1e-9,
                        "joint #{id} must show stock in context {context:?}");
                }
            }
            let markers: BTreeSet<_> = app.joint_markers(rect).into_iter().map(|(id, _)| id).collect();
            assert_eq!(markers, visible, "icons must match machining in context {context:?}");
            assert_eq!(app.doc.model.connections, saved.connections);
        }
        assert_eq!(app.doc.model, saved, "scoping must leave the saved model intact");
    }

    #[test]
    fn object_editing_restores_stock_topology_and_suspends_its_guides() {
        let (mut app, ctx, members) = fixture();
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        let connections = app.doc.model.connections.clone();
        let mut cache = GeometryCache::default();
        cache.update(&app.doc.model);
        let cut_vertices = cache.result.as_ref().unwrap().model.vertices.clone();
        assert_ne!(cut_vertices, app.doc.model.vertices);
        for member in members {
            assert!(app.doc.model.enter_object(member));
            cache.update(&app.doc.model);
            let visible = &cache.result.as_ref().unwrap().model;
            assert_eq!(visible.vertices, app.doc.model.vertices);
            assert_eq!(visible.edges, app.doc.model.edges);
            assert_eq!(visible.faces, app.doc.model.faces);
            assert!(cache.regions.is_empty());
            assert_eq!(app.doc.model.connections, connections);
            app.doc.model.edit_context = None;
            cache.update(&app.doc.model);
            assert_eq!(cache.result.as_ref().unwrap().model.vertices, cut_vertices);
            assert!(!cache.regions.is_empty());
        }
    }

    #[test]
    fn returning_from_create_joinery_restores_the_source_group_and_selection() {
        let (mut app, ctx, members) = fixture();
        let group = app.doc.model.make_object(&BTreeSet::from(members), true, "Assembly").unwrap();
        assert!(app.doc.model.enter_object(group));
        let members: [u64; 2] = app.doc.model.objects[&group].entities.iter()
            .copied().collect::<Vec<_>>().try_into().unwrap();
        app.selected = BTreeSet::from(members);
        app.context_action(&ctx, ContextAction::WoodJoinery);
        assert_eq!(app.main_section, MainSection::Joinery);
        assert_eq!(app.joinery_edit_members(), Some(members));
        let model = app.doc.model.clone();
        app.switch_main_section(MainSection::Design, &ctx);
        assert_eq!(app.main_section, MainSection::Design);
        assert!(app.joinery_dialog.members.is_none());
        assert!(app.joinery_dialog.preview.is_none());
        assert_eq!(app.joinery_edit_members(), None);
        assert_eq!(app.selected, BTreeSet::from(members));
        assert_eq!(app.doc.model, model);
    }

    #[test]
    fn editing_colors_follow_part_order_and_end_when_leaving_joinery() {
        let (mut app, ctx, members) = fixture();
        assert_eq!(app.joinery_edit_members(), None);
        app.open_joinery(&ctx);
        assert_eq!(app.joinery_edit_members(), Some(members));
        app.joinery.reverse = true;
        assert_eq!(app.joinery_edit_members(), Some([members[1], members[0]]));
        app.switch_main_section(MainSection::Design, &ctx);
        assert_eq!(app.joinery_edit_members(), None);
    }

    #[test]
    fn creating_joint_saves_a_relation_and_leaves_source_boards_intact() {
        let (mut app, ctx, members) = fixture();
        let source = app.doc.model.clone();
        app.open_joinery(&ctx);
        app.refresh_joint_preview();
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.main_section, MainSection::Joinery);
        assert_eq!(app.doc.model.vertices, source.vertices);
        assert_eq!(app.doc.model.faces, source.faces);
        assert_eq!(app.doc.model.objects, source.objects);
        assert_eq!(app.doc.model.connections.len(), 1);
        let connection = app.doc.model.connections.values().next().unwrap();
        assert_eq!(connection.members, members);
        assert!(matches!(
            connection.operation,
            ConnectionOperation::Joinery(_)
        ));
        assert!(app.doc.model.evaluate_joinery().errors.is_empty());
        assert_eq!(
            app.doc.history.undo_label(),
            Some("Create dynamic wood joint")
        );
    }
    #[test]
    fn stale_selection_permissions_and_source_changes_cannot_apply_preview() {
        for variant in 0..3 {
            let (mut app, ctx, members) = fixture();
            app.open_joinery(&ctx);
            app.refresh_joint_preview();
            match variant {
                0 => {
                    app.doc.model.locked.insert(members[1]);
                }
                1 => {
                    app.selected.remove(&members[1]);
                }
                _ => {
                    let vertex = *app.doc.model.vertices.keys().next().unwrap();
                    app.doc.model.vertices.get_mut(&vertex).unwrap().position.x += 0.001;
                }
            }
            let source = app.doc.model.clone();
            assert!(!app.apply_joint_preview(&ctx));
            assert_eq!(app.doc.model, source);
        }
    }
    #[test]
    fn invalid_saved_settings_are_sanitized_without_restoring_project_members() {
        let mut preferences: Preferences =
            serde_json::from_str(r#"{"settings":{"depth_axis":99},"open":true}"#).unwrap();
        preferences.sanitize();
        assert_eq!(preferences.settings, JointSettings::default());
        assert!(serde_json::to_value(&preferences).unwrap().get("open").is_none());
        let dialog = Dialog::default();
        assert!(dialog.members.is_none());
    }
}
