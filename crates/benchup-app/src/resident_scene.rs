//! Retain world geometry, project and shade on the GPU when ordinary opaque
//! geometry needs no CPU clipping. The precision/annotation renderer remains
//! available for every other display mode and transient editing preview.
use super::*;

use crate::theme::{FacePalette, JOINERY_PART_COLORS, JOINERY_PART_TINT, Palette};
use crate::app::surface_appearance::{Materials, appearance_changed};
#[path = "resident_appearance.rs"]
mod appearance;
#[path = "resident_bounds.rs"]
mod bounds;
#[path = "resident_shadows.rs"]
mod shadows;
#[path = "resident_markers.rs"]
mod markers;

// Match fragment_visibility: face ID followed by the unmodified f32 depth bits.
#[cfg(target_arch = "wasm32")]
#[path = "resident_regression.rs"]
mod regression;
const VISIBILITY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;
const PAPER_VISIBILITY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FaceVertex {
    position: [f32; 3],
    normal: [f32; 3],
    anchor: [f32; 3],
    color: [u8; 4],
    face_id: u32,
    interaction: [u32; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct SurfaceVertex {
    grain: [f32; 3],
    finish: [u8; 4],
    direction: [f32; 3],
}
impl SurfaceVertex {
    pub(super) fn at(p: DVec3, surface: Option<FaceMaterial>, direction: Option<(DVec3,DVec3,DVec3,bool)>) -> Self {
        Self {
            grain: surface.map_or([0.; 3], |material| material.coordinates(p)),
            finish: surface.map_or([0; 4], |material| material.params),
            direction: direction.map_or([0.; 3], |(anchor, along, across, end)| {
                let delta = (p - anchor) * 10.;
                [delta.dot(along) as f32, delta.dot(across) as f32, if end { 1. } else { -1. }]
            }),
        }
    }
}

impl CachedFace {
    pub(super) fn grain_direction(&self, model: &Model, entities: &EntityCache, face: u64) -> Option<(DVec3,DVec3,DVec3,bool)> {
        if model.routing_appearance.faces.contains(&face) {return None;}
        std::iter::successors(entities.parent(face), |id| entities.parent(*id))
            .find_map(|id| model.objects.get(&id)?.world_grain_axis())
            .and_then(|axis| self.grain_frame(axis))
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct EdgeInstance {
    a: [f32; 3],
    b: [f32; 3],
    normal0: [f32; 3],
    inward0: [f32; 3],
    normal1: [f32; 3],
    inward1: [f32; 3],
    normal2: [f32; 3],
    inward2: [f32; 3],
    normal3: [f32; 3],
    inward3: [f32; 3],
    color: [u8; 4],
    width: f32,
    faces: [u32; 4],
    interaction: [u32; 2],
    silhouette_only: u32,
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MarkerInstance {
    position: [f32; 3],
    edges: [u32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    matrix: [[f32; 4]; 4],
    shadow_matrix: [[f32; 4]; 4],
    shadow_params: [f32; 4],
    plane_matrix: [[f32; 4]; 4],
    eye: [f32; 4],
    light: [f32; 4],
    direction: [f32; 4],
    viewport: [f32; 4],
    flags: [f32; 4],
    interaction: [u32; 4],
    face_selected: [f32; 4],
    face_hovered: [f32; 4],
    face_inactive: [f32; 4],
    edge_selected: [f32; 4],
    edge_hovered: [f32; 4],
    edge_inactive: [f32; 4],
    edge_muted: [f32; 4],
    edge_normal: [f32; 4],
    marker_fill: [f32; 4],
    scale_pivot: [f32; 4],
    scale_factors: [f32; 3],
    joint_first: u32,
    joint_offset: [f32; 3],
    joint_second: u32,
    agent_effect: [f32; 4],
    volume_low: [f32; 4],
    volume_high: [f32; 4],
    joint_colors: [[f32; 4]; 2],
    explosion: [f32; 4],
    assembly_pose: [[f32; 4]; 4],
}
#[derive(Default)]
pub(super) struct Cache {
    key: Option<SceneKey>,
    geometry: Option<Arc<Geometry>>,
    builds: usize,
    appearance: appearance::Cache,
    source: Option<Model>,
    source_catalog: Option<Arc<Catalog>>,
    removed: std::collections::BTreeSet<u64>,
    bounds_index: bounds::Index,
    hierarchy: Option<Arc<appearance::Hierarchy>>,
    overlay: Option<Arc<Geometry>>,
    bounds: Option<(DVec3, DVec3)>,
    states: Arc<OnceLock<appearance::StateTexture>>,
    state_capacity: usize,
    explosion_states: Option<appearance::ExplosionStates>,
    overlay_builds: usize,
    shadows: Option<Arc<shadows::Map>>,
    shadow_builds: usize,
}
struct Geometry {
    faces: Vec<FaceVertex>,
    materials: Vec<SurfaceVertex>,
    edges: Vec<EdgeInstance>,
    visible_edge_count: u32,
    hidden_edge_ranges: BTreeMap<u64, std::ops::Range<u32>>,
    markers: Vec<MarkerInstance>,
    origin: DVec3,
    bounds: (DVec3, DVec3),
    gpu: OnceLock<GeometryBuffers>,
}
struct GeometryBuffers {
    faces: wgpu::Buffer,
    materials: Option<wgpu::Buffer>,
    edges: wgpu::Buffer,
    markers: wgpu::Buffer,
    visibility: Mutex<Option<Arc<Visibility>>>,
}
struct Visibility {
    size: [u32; 2],
    depth: wgpu::TextureView,
    faces: wgpu::TextureView,
}
struct LayerBuffers {
    _uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}
struct DrawBuffers {
    layers: Vec<LayerBuffers>,
    visibility_bind: wgpu::BindGroup,
    visibility: Arc<Visibility>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
}
#[derive(Clone, Copy, PartialEq)]
enum FaceMode {
    Opaque,
    XRay,
    Wireframe,
}
struct Draw {
    face_mode: FaceMode,
    geometry: Arc<Geometry>,
    overlay: Option<Arc<Geometry>>,
    states: Arc<OnceLock<appearance::StateTexture>>,
    uniform: Uniform,
    shadows: Option<Arc<shadows::Map>>,
    markers: bool,
    hidden_wireframes: std::collections::BTreeSet<u64>,
    appearance: Arc<Vec<u32>>,
    references: Vec<Vertex>,
    reference_indices: Vec<u32>,
    gpu: OnceLock<DrawBuffers>,
}
struct Pipelines {
    x_ray: wgpu::RenderPipeline,
    face: wgpu::RenderPipeline,
    material: wgpu::RenderPipeline,
    marker: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    unshadowed: wgpu::TextureView,
    visibility: wgpu::RenderPipeline,
    paper_visibility: wgpu::RenderPipeline,
    edge_depth: wgpu::RenderPipeline,
    edge: wgpu::RenderPipeline,
    paper_edge: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    visibility_layout: wgpu::BindGroupLayout,
    srgb: bool,
}

fn geometry_key(key: &SceneKey) -> SceneKey {
    let mut key = SceneKey {
        stage_joint: key.stage_joint, joinery_members: key.joinery_members,
        joint_preview: key.joint_preview.clone(),
        model_revision: key.model_revision,
        edit_context: None, camera: Camera::default(), size: DVec2::ZERO,
        pixels_per_point: 1., display: key.display.clone(), surface_catalog: key.surface_catalog.clone(), appearance: key.appearance.for_model(),
        tool: benchup_core::Tool::Orbit, selected: Default::default(), hover: None,
        hidden_wireframes: Default::default(),
        outliner_hover: Default::default(), constraint_focus: None, solid_sidebar_hover: false, design_checks: false, review_hover: Default::default(), erasing: Default::default(), reference_bounds: None,
    };
    key.display.group_emphasis = false;
    // Reference overlays are submitted separately from the retained geometry.
    key.display.axes = false;
    key.display.grid = false;
    key.display.guides = false;
    key.display.wood_joinery = false;
    key.display.show_relationships = false;
    key.display.edges = true;
    key.display.ground_shadow = false;
    // Light, intensity and filtering affect the cached shadow map/uniform,
    // never the retained world geometry.
    key.display.shadows = false;
    key.display.shadow_darkness = 0.;
    key.display.sun_angle = 0.;
    key.display.sun_elevation = 0.;
    key.display.shadow_antialiasing = false;
    key
}

/// A deletion (and undo back to the original geometry) can use the same GPU
/// buffers. Compare ordered collections once, then mask just the removed IDs.
#[cfg(test)]
fn removed_geometry(source: &Model, model: &Model) -> Option<std::collections::BTreeSet<u64>> {
    use std::collections::BTreeSet;
    fn removed<T>(
        before: &BTreeMap<u64, T>,
        after: &BTreeMap<u64, T>,
        same: impl Fn(&T, &T) -> bool,
    ) -> Option<BTreeSet<u64>> {
        let mut next = after.iter().peekable();
        let mut removed = BTreeSet::new();
        for (id, value) in before {
            match next.peek() {
                Some((key, other)) if *key == id => {
                    if !same(value, other) {
                        return None;
                    }
                    next.next();
                }
                Some((key, _)) if *key < id => return None,
                _ => {
                    removed.insert(*id);
                }
            }
        }
        next.next().is_none().then_some(removed)
    }
    if source.hidden != model.hidden
        || source.locked != model.locked
        || source.tags != model.tags
        || source.entity_tags != model.entity_tags
    {
        return None;
    }
    removed(&source.vertices, &model.vertices, PartialEq::eq)?;
    let mut ids = removed(&source.edges, &model.edges, PartialEq::eq)?;
    let faces = removed(&source.faces, &model.faces, PartialEq::eq)?;
    let colors = removed(&source.face_colors, &model.face_colors, PartialEq::eq)?;
    let glue = removed(&source.wood_glue, &model.wood_glue, PartialEq::eq)?;
    if !colors.is_subset(&faces) || !glue.is_subset(&faces) {
        return None;
    }
    ids.extend(faces);
    let objects = removed(&source.objects, &model.objects, |before, after| {
        if before == after {
            return true;
        }
        if !after.entities.is_subset(&before.entities) {
            return false;
        }
        let mut before = before.clone();
        before.entities.clone_from(&after.entities);
        before == *after
    })?;
    ids.extend(&objects);
    // A removed ownership relation must describe removed geometry, not a move
    // or dissolution that leaves the same entity under a different parent.
    for (id, before) in &source.objects {
        let safe = if let Some(after) = model.objects.get(id) {
            before
                .entities
                .difference(&after.entities)
                .all(|child| ids.contains(child))
        } else {
            before.entities.iter().all(|child| ids.contains(child))
        };
        if !safe {
            return None;
        }
    }
    Some(ids)
}

pub(crate) fn edited_geometry(
    source: &Model,
    model: &Model,
) -> Option<std::collections::BTreeSet<u64>> {
    if source.routing_appearance.edge_controls != model.routing_appearance.edge_controls
        || source.routing_appearance.stock_edge_controls != model.routing_appearance.stock_edge_controls
    { return None; }

    use std::collections::{BTreeSet, HashSet};
    fn changed<T: PartialEq>(before: &BTreeMap<u64, T>, after: &BTreeMap<u64, T>) -> BTreeSet<u64> {
        let mut old = before.iter().peekable();
        let mut new = after.iter().peekable();
        let mut ids = BTreeSet::new();
        loop {
            match (old.peek(), new.peek()) {
                (Some((a, _)), Some((b, _))) if a == b => {
                    let (id, a) = old.next().unwrap();
                    let (_, b) = new.next().unwrap();
                    if a != b {
                        ids.insert(*id);
                    }
                }
                (Some((a, _)), Some((b, _))) if a < b => {
                    ids.insert(*old.next().unwrap().0);
                }
                (_, Some(_)) => {
                    ids.insert(*new.next().unwrap().0);
                }
                (Some(_), None) => {
                    ids.insert(*old.next().unwrap().0);
                }
                (None, None) => break,
            }
        }
        ids
    }
    // Removing a hidden/tagged entity (or undoing its removal) does not change
    // the appearance of surviving primitives. Keep those deletions incremental.
    let survives = |id: &u64| source.contains_entity(id) && model.contains_entity(id);
    if source
        .hidden
        .symmetric_difference(&model.hidden)
        .any(survives)
        || source
            .locked
            .symmetric_difference(&model.locked)
            .any(survives)
        || source.tags != model.tags
        || source
            .entity_tags
            .keys()
            .chain(model.entity_tags.keys())
            .any(|id| source.entity_tags.get(id) != model.entity_tags.get(id) && survives(id))
    {
        return None;
    }
    let vertices: HashSet<_> = changed(&source.vertices, &model.vertices)
        .into_iter()
        .collect();
    let mut faces = changed(&source.faces, &model.faces);
    faces.extend(changed(&source.face_colors, &model.face_colors));
    faces.extend(changed(&source.reference_images, &model.reference_images));
    if !vertices.is_empty() {
        faces.extend(
            model
                .faces
                .values()
                .filter(|face| {
                    face.vertices
                        .iter()
                        .chain(face.holes.iter().flatten())
                        .any(|id| vertices.contains(id))
                })
                .map(|face| face.id),
        );
    }
    let mut edges = changed(&source.edges, &model.edges);
    edges.extend(changed(&source.constraints, &model.constraints).into_iter()
        .filter(|id| source.edges.contains_key(id) || model.edges.contains_key(id)));
    if source.relations != model.relations {
        edges.extend(source.related_edges().symmetric_difference(&model.related_edges()));
    }
    let before = &source.routing_appearance;
    let after = &model.routing_appearance;
    edges.extend(before.edges.symmetric_difference(&after.edges));
    edges.extend(before.sharp_edges.symmetric_difference(&after.sharp_edges));
    edges.extend(before.smooth_edges.symmetric_difference(&after.smooth_edges));
    edges.extend(changed(&source.dimensions, &model.dimensions));
    if !vertices.is_empty() {
        edges.extend(model.dimensions.values().filter(|d| {
            d.anchors().any(|anchor| anchor.weights.iter().any(|(id, _)| vertices.contains(id)))
        }).map(|d| d.id));
    }
    if !vertices.is_empty() {
        edges.extend(
            model
                .edges
                .values()
                .filter(|edge| vertices.contains(&edge.a) || vertices.contains(&edge.b))
                .map(|edge| edge.id),
        );
    }
    // Any changed incident plane must update its edge depth allowances too.
    let pairs: HashSet<_> = faces
        .iter()
        .flat_map(|id| [source.faces.get(id), model.faces.get(id)])
        .flatten()
        .flat_map(|face| std::iter::once(&face.vertices).chain(face.holes.iter()))
        .flat_map(|ring| {
            (0..ring.len()).map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                (a.min(b), a.max(b))
            })
        })
        .collect();
    if !pairs.is_empty() {
        edges.extend(
            model
                .edges
                .values()
                .filter(|edge| pairs.contains(&(edge.a.min(edge.b), edge.a.max(edge.b))))
                .map(|edge| edge.id),
        );
    }
    // Membership changes require new owner slots in the affected primitives.
    for (&id, object) in &source.objects {
        if let Some(after) = model.objects.get(&id) {
            if object.transform != after.transform {
                faces.extend(object.entities.iter().chain(&after.entities)
                    .filter(|id| source.wood_glue.contains_key(id) || model.wood_glue.contains_key(id))
                    .copied());
            }
            edges.extend(
                object
                    .entities
                    .symmetric_difference(&after.entities)
                    .copied(),
            );
        } else {
            edges.insert(id);
            edges.extend(&object.entities);
        }
    }
    for object in model
        .objects
        .values()
        .filter(|object| !source.objects.contains_key(&object.id))
    {
        edges.extend(&object.entities);
    }
    // Coverage partitions the existing plane, so its boundary edges keep
    // their original visibility and depth allowances.
    faces.extend(changed(&source.wood_glue, &model.wood_glue));
    if edges.len() + faces.len() >= 4096 {
        return None;
    }
    for id in &edges {
        if source.contains_entity(id)
            && model.contains_entity(id)
            && source.parent(*id) != model.parent(*id)
        {
            return None;
        }
    }
    edges.extend(faces);
    Some(edges)
}

// Holes and routed profiles can have thousands of visible edges on a
// relatively small number of faces. On software adapters the additional
// visibility pass costs more than clipping those edges on the CPU, so keep
// the original face threshold there.
pub(crate) fn dense_scene(model: &Model, software_adapter: bool) -> bool {
    model.faces.len() >= 1024 || (!software_adapter && model.edges.len() >= 2048)
}

#[cfg(test)]
fn supported(key: &SceneKey, model: &Model, faces: &FaceCache) -> bool {
    supported_capture(key, model, faces, false, false)
}

pub(crate) fn supported_capture(
    key: &SceneKey, model: &Model, faces: &FaceCache, paper: bool, software_adapter: bool,
) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        thread_local! {
            static LEGACY: bool = web_sys::window().and_then(|window|
                js_sys::Reflect::get(&window, &"benchupViewportBenchmarkLegacy".into()).ok())
                .and_then(|value| value.as_bool()).unwrap_or(false);
        }
        if LEGACY.with(|value| *value) {
            return false;
        }
    }
    let d = &key.display;
    // A pull changes the model on every pointer move. Even medium-sized
    // assemblies benefit from retaining the stationary geometry in this case.
    let pulling = key.tool == benchup_core::Tool::PushPull && !paper;
    (dense_scene(model, software_adapter) || (pulling && model.faces.len() >= 128))
        && faces.max_edge_faces <= 4
        && (matches!(d.face_style, benchup_core::FaceStyle::Materials | benchup_core::FaceStyle::Shaded)
            || (paper && d.face_style == benchup_core::FaceStyle::HiddenLine && !d.shadows))
        && key.joinery_members.is_none()
        && key.joint_preview.is_none()
        && !(d.x_ray
            || d.fog
            || d.depth_cue
            || d.profiles
            || d.back_edges
            || d.endpoints
            || d.extensions
            || (d.grain_direction && !pulling)
            || ((d.hidden_geometry || d.hidden_objects) && !model.hidden.is_empty())
            || d.section_planes
            || d.section_cuts)
        // Paper output and interactive dimension previews need precise label clipping.
        && (!(paper || matches!(key.tool, benchup_core::Tool::Dimensions | benchup_core::Tool::Scale))
            || model.dimensions.values().all(|d| d.vertex.is_some()))
        && model.texts.is_empty()
        && model.connections.is_empty()
        && key.tool != benchup_core::Tool::Paint
        && !(key.tool == benchup_core::Tool::Move && d.move_wireframe)
}

/// An immutable geometry snapshot with its own interaction state. Offscreen
/// rendering shares GPU buffers and sunlight without changing viewport selection.
pub(crate) struct CaptureScene {
    cache: SceneCache,
    key: SceneKey,
    model: Arc<Model>,
}
impl CaptureScene {
    pub(crate) fn paint(&mut self, ui: &egui::Ui, rect: Rect, camera: &Camera) {
        self.key.camera = camera.clone();
        self.key.size = DVec2::new(f64::from(rect.width()), f64::from(rect.height()));
        self.key.pixels_per_point = ui.ctx().pixels_per_point();
        let references = self.cache.resident_reference_mesh(&self.key, &self.model);
        self.cache.paint_prepared_resident(&self.key, &self.model, ui, rect, references);
    }
}

impl SceneCache {
    pub(crate) fn capture_resident(
        &self, display: &benchup_core::DisplaySettings, model: Arc<Model>, revision: u64,
    ) -> Option<CaptureScene> {
        let previous = self.resident.key.as_ref()?;
        let mut key = previous.clone();
        key.display = display.clone();
        // Match the scene's authoritative revision and baked appearance before
        // sharing anything; unsupported styles continue through the full renderer.
        key.model_revision = revision;
        if geometry_key(&key) != *previous || self.scale_transform.is_some()
            || (display.dimensions && model.dimensions.values().any(|d| d.vertex.is_none()))
        {
            return None;
        }
        let mut cache = SceneCache::default();
        cache.resident.key = Some(previous.clone());
        cache.resident.geometry = self.resident.geometry.clone();
        cache.resident.overlay = self.resident.overlay.clone();
        cache.resident.removed = self.resident.removed.clone();
        cache.resident.hierarchy = self.resident.hierarchy.clone();
        cache.resident.bounds = self.resident.bounds;
        cache.resident.shadows = self.resident.shadows.clone();
        Some(CaptureScene { cache, key, model })
    }

    pub(crate) fn resident_context_bounds(
        &mut self,
        context: u64,
        model: &Model,
        entities: &EntityCache,
    ) -> Option<(DVec3, DVec3)> {
        let _ = (model, entities);
        self.resident.bounds_index.bounds(Some(context))
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn resident_builds(&self) -> usize {
        self.resident.builds
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn resident_shadow_builds(&self) -> usize {
        self.resident.shadow_builds
    }
    pub(crate) fn prepare_resident(
        &mut self,
        key: &SceneKey,
        model: &Model,
        faces: &FaceCache,
        entities: &EntityCache,
        ui: &egui::Ui,
    ) {
        let geometry_key = geometry_key(key);
        if self.resident.key.as_ref() != Some(&geometry_key) {
            let same_style = self.resident.key.as_ref().is_some_and(|previous| {
                let mut previous = previous.clone();
                previous.model_revision = geometry_key.model_revision;
                // Catalog edits can replace only the stock faces, like other
                // retained edits. Display-mode changes still rebuild normally.
                previous.surface_catalog.clone_from(&geometry_key.surface_catalog);
                previous == geometry_key
            });
            let dirty = same_style
                .then(|| {
                    self.resident
                        .source
                        .as_ref()
                        .and_then(|source| edited_geometry(source, model))
                })
                .flatten();
            let dirty = dirty.and_then(|mut dirty| {
                let catalog_changed = self.resident.source_catalog != key.surface_catalog;
                // A change to the original board paint can affect routed faces.
                if catalog_changed {
                    dirty.extend(&model.routing_appearance.faces);
                }
                if key.display.grain_direction || key.surface_catalog.is_some() || self.resident.source_catalog.is_some() {
                    let source = self.resident.source.as_ref().unwrap();
                    // Only treatments and the part's grain direction change
                    // baked attributes independently of the affected vertices.
                    let mut touched = std::collections::BTreeSet::new();
                    for (&id, object) in &model.objects {
                        if (catalog_changed && (object.stock_material_id.is_some() || object.stock_material.is_some()))
                            || source.objects.get(&id).is_some_and(|before| appearance_changed(before, object)
                                || (key.display.grain_direction && (before.world_grain_axis() != object.world_grain_axis()
                                    || before.entities != object.entities)))
                        {
                            touched.insert(id);
                        }
                    }
                    if !touched.is_empty() {
                        dirty.extend(model.expand_entities(&touched).into_iter().filter(|id| model.faces.contains_key(id)));
                    }
                }
                if key.display.smooth_curves {
                    // A changed facet bends the shading of its neighbours too.
                    let source = self.resident.source.as_ref().unwrap();
                    let corners: std::collections::BTreeSet<u64> = dirty.iter()
                        .flat_map(|id| [source.faces.get(id), model.faces.get(id)])
                        .flatten()
                        .flat_map(|face| face.vertices.iter().copied())
                        .collect();
                    dirty.extend(corners.iter().flat_map(|id| faces.faces_at(*id)));
                }
                (dirty.len() < 4096).then_some(dirty)
            });
            if let Some(dirty) = dirty {
                let source = self.resident.source.as_ref().unwrap();
                let hierarchy = Arc::make_mut(self.resident.hierarchy.as_mut().unwrap());
                let touched = self.resident.removed.union(&dirty).copied().collect();
                hierarchy.synchronize(source, model, entities, &touched);
                self.resident
                    .bounds_index
                    .update(model, entities, &key.display, &touched);
                self.resident.removed = dirty;
                let live = self
                    .resident
                    .removed
                    .iter()
                    .any(|id| model.faces.contains_key(id) || model.edges.contains_key(id) || model.dimensions.contains_key(id));
                self.resident.overlay = live.then(|| {
                    Arc::new(Geometry::subset(
                        key,
                        model,
                        faces,
                        entities,
                        ui,
                        hierarchy,
                        Some(&self.resident.removed),
                        Some(self.resident.geometry.as_ref().unwrap().origin),
                    ))
                });
                self.resident.overlay_builds += usize::from(live);
                self.resident.appearance = appearance::Cache::default();
            } else {
                let hierarchy = appearance::Hierarchy::new(model, entities, faces);
                self.resident.geometry = Some(Arc::new(Geometry::subset(
                    key, model, faces, entities, ui, &hierarchy, None, None,
                )));
                self.resident.hierarchy = Some(Arc::new(hierarchy));
                self.resident.bounds_index = bounds::Index::new(model, entities, &key.display);
                self.resident.source = Some(model.clone());
                self.resident.source_catalog.clone_from(&key.surface_catalog);
                self.resident.overlay = None;
                self.resident.removed.clear();
                self.resident.builds += 1;
                self.resident.appearance = appearance::Cache::default();
            }
            self.resident.bounds = self.resident.bounds_index.bounds(None);
            self.resident.key = Some(geometry_key);
        }
    }
    pub(crate) fn paint_resident(
        &mut self,
        key: &SceneKey,
        model: &Model,
        faces: &FaceCache,
        entities: &EntityCache,
        ui: &egui::Ui,
        rect: Rect,
        references: Mesh,
    ) {
        self.prepare_resident(key, model, faces, entities, ui);
        self.paint_prepared_resident(key, model, ui, rect, references);
    }
    fn paint_prepared_resident(
        &mut self, key: &SceneKey, model: &Model, ui: &egui::Ui, rect: Rect, references: Mesh,
    ) {
        let geometry = Arc::clone(self.resident.geometry.as_ref().unwrap());
        let source_bounds = self.resident.bounds.unwrap_or(geometry.bounds);
        let bounds = self.posed_bounds(source_bounds);
        let bounds = self.joint_pose.map_or(bounds, |pose| {
            let padding = pose.first_offset.abs();
            (bounds.0 - padding, bounds.1 + padding)
        });
        // Design constraints and Joinery never run simultaneously. Share
        // their pair of owner uniforms to tint faces without remeshing.
        let members = self.joint_pose.map(|pose| pose.members).or(key.constraint_focus);
        let [joint_first, joint_second] = members.map_or([0; 2], |members| {
            let hierarchy = self.resident.hierarchy.as_ref().unwrap();
            members.map(|member| hierarchy.slot(member))
        });
        let clip_bounds = include_reference_bounds(Some(bounds), key.reference_bounds).unwrap();
        let (near, far) = clip_planes(&key.camera, clip_bounds);
        let matrix = key.camera.matrix_with_clip_planes(key.size, near, far)
            * glam::DMat4::from_translation(geometry.origin);
        self.image_matrix = Some(key.camera.matrix_with_clip_planes(key.size, near, far));
        self.image_depth = None;
        let eye = key.camera.eye();
        let toward_eye = (eye - key.camera.target).normalize();
        let light = crate::app::display_scene::FaceLighting::key_direction(&key.camera);
        let appearance = self.resident.hierarchy.as_ref().unwrap().update_with_effects(
            &mut self.resident.appearance,
            key,
            &self.resident.removed,
            &self.agent_effects.starts,
            self.assembly_pose.map(|pose| pose.part),
        );
        // The state texture already maps primitives to their owning part. Append
        // translations once per pose, changing only a uniform during animation.
        let mut explosion = [0.; 4];
        let appearance = if let Some((offsets, amount)) = &self.explosion {
            explosion[0] = *amount;
            explosion[1] = appearance.len() as f32;
            let hierarchy = self.resident.hierarchy.as_ref().unwrap();
            let states = &mut self.resident.explosion_states;
            if states.as_ref().is_none_or(|s| !s.matches(&appearance, offsets)) {
                *states = Some(appearance::ExplosionStates::new(hierarchy, appearance, offsets));
            }
            states.as_ref().unwrap().packed.clone()
        } else {
            self.resident.explosion_states = None;
            appearance
        };
        if self.resident.state_capacity != appearance.len() {
            self.resident.states = Arc::new(OnceLock::new());
            self.resident.state_capacity = appearance.len();
        }
        let palette = Palette::for_model(ui);
        let face_palette = FacePalette::for_ui(ui);
        let rgba = |color: Color32| color.to_array().map(|v| v as f32 / 255.);
        let previous_shadow = self.resident.shadows.clone();
        let shadows = shadows::Map::for_scene_scaled(
            &mut self.resident.shadows, key, bounds, geometry.origin, self.scale_transform, self.assembly_pose,
        );
        if shadows.as_ref().is_some_and(|map| previous_shadow.as_ref().is_none_or(|old| !Arc::ptr_eq(old, map))) {
            self.resident.shadow_builds += 1;
        }
        let face_mode = if key.display.face_style == benchup_core::FaceStyle::Wireframe {
            FaceMode::Wireframe
        } else if key.display.x_ray && self.assembly_pose.is_some() {
            FaceMode::XRay
        } else {
            FaceMode::Opaque
        };
        let callback = Draw {
            face_mode,
            shadows: shadows.clone(),
            hidden_wireframes: key.hidden_wireframes.clone(),
            markers: key.selected.iter().any(|id| model.edges.contains_key(id)
                || model.routing_appearance.endpoint_control(*id).is_some()),
            appearance,
            geometry: Arc::clone(&geometry),
            overlay: self.resident.overlay.clone(),
            states: Arc::clone(&self.resident.states),
            uniform: Uniform {
                matrix: matrix.as_mat4().to_cols_array_2d(),
                shadow_matrix: shadows.as_ref().map_or(glam::Mat4::IDENTITY.to_cols_array_2d(),
                    |map| map.matrix.as_mat4().to_cols_array_2d()),
                shadow_params: [
                    if shadows.is_some() { key.display.shadow_darkness as f32 } else { 0. },
                    if key.display.shadow_antialiasing { 1. } else { 0. }, 0.000002, 0.,
                ],
                plane_matrix: matrix.inverse().transpose().as_mat4().to_cols_array_2d(),
                eye: (eye - self.resident.geometry.as_ref().unwrap().origin)
                    .extend(0.)
                    .as_vec4()
                    .to_array(),
                light: light.extend(0.).as_vec4().to_array(),
                direction: toward_eye.extend(key.camera.distance).as_vec4().to_array(),
                viewport: [
                    key.size.x as f32,
                    key.size.y as f32,
                    key.pixels_per_point,
                    if key.display.profiles { key.display.profile_width as f32 } else { 0. },
                ],
                interaction: [
                    self.resident
                        .hierarchy
                        .as_ref()
                        .unwrap()
                        .slot(key.hover.unwrap_or(0)),
                    u32::from(key.edit_context.is_some() && key.display.group_emphasis),
                    u32::from(key.display.edges || face_mode == FaceMode::Wireframe),
                    u32::from(key.tool == benchup_core::Tool::Erase)
                        | (u32::from(!self.resident.removed.is_empty()) << 1)
                        | (u32::from(key.solid_sidebar_hover) << 3)
                        | (u32::from(key.design_checks) << 4)
                        | (u32::from(key.constraint_focus.is_some()) << 5)
                        | (u32::from(self.assembly_pose.is_some()) << 6)
                        | (u32::from(self.assembly_pose.is_some_and(|p| p.hidden)) << 7),
                ],
                face_selected: rgba(if key.design_checks { crate::theme::CHECK_TINT } else { face_palette.selected }),
                face_hovered: rgba(face_palette.hovered),
                face_inactive: rgba(face_palette.inactive),
                edge_selected: rgba(if key.design_checks { crate::theme::CHECK_FOCUS } else { crate::theme::ACCENT }),
                edge_hovered: rgba(if key.design_checks {
                    crate::theme::ACCENT
                } else if matches!(key.tool, benchup_core::Tool::Router | benchup_core::Tool::Clean) && !key.solid_sidebar_hover {
                    palette.accent
                } else {
                    palette.green
                }),
                edge_inactive: rgba(if key.appearance.dark {
                    palette.border
                } else {
                    Color32::from_rgb(184, 193, 181)
                }),
                edge_muted: rgba(palette.muted.gamma_multiply(0.55)),
                edge_normal: rgba(palette.ink),
                marker_fill: rgba(palette.paper),
                scale_pivot: self.scale_transform.map_or([0.; 4], |scale|
                    (scale.pivot - geometry.origin).extend(1.).as_vec4().to_array()),
                scale_factors: self.scale_transform.map_or([1.; 3], |scale| scale.factors.as_vec3().to_array()),
                explosion,
                assembly_pose: self.assembly_pose.map_or(glam::DMat4::IDENTITY, |pose|
                    pose.relative_to(geometry.origin)).as_mat4().to_cols_array_2d(),
                joint_first,
                joint_offset: self.joint_pose.map_or([0.; 3], |pose| pose.first_offset.as_vec3().to_array()),
                joint_second,
                agent_effect: self.agent_effects.parameters(&key.camera, rect),
                volume_low: key.reference_bounds.map_or([0.; 4], |(low, _)|
                    (low - geometry.origin).extend(1.).as_vec4().to_array()),
                volume_high: key.reference_bounds.map_or([0.; 4], |(_, high)|
                    (high - geometry.origin).extend(0.).as_vec4().to_array()),
                joint_colors: if key.constraint_focus.is_some() {
                    Palette::new(key.appearance).constraint_tints().map(|(color, tint)| {
                        let [r, g, b, _] = rgba(color);
                        [r, g, b, tint]
                    })
                } else {
                    JOINERY_PART_COLORS.map(|color| {
                        let [r, g, b, _] = rgba(color);
                        [r, g, b, JOINERY_PART_TINT]
                    })
                },
                flags: [
                    0.,
                    key.camera.projection_blend.map_or_else(
                        || f32::from(u8::from(key.camera.projection == benchup_core::Projection::Parallel)),
                        |weight| (1. - weight) as f32,
                    ),
                    f32::from(u8::from(key.display.face_style == benchup_core::FaceStyle::HiddenLine)),
                    0.,
                ],
            },
            references: references.vertices,
            reference_indices: references.indices,
            gpu: OnceLock::new(),
        };
        ui.painter()
            .with_clip_rect(rect)
            .add(egui_wgpu::Callback::new_paint_callback(rect, callback));
    }
}

/// A conservative camera-space bounds test increases depth precision without
/// clipping any model geometry. Close/inside views retain the original near
/// plane; parallel views use finite scene bounds instead of a 100,000 km slab.
pub(super) fn clip_planes(camera: &Camera, bounds: (DVec3, DVec3)) -> (f64, f64) {
    let center = (bounds.0 + bounds.1) * 0.5;
    let half = (bounds.1 - bounds.0) * 0.5;
    let forward = (camera.target - camera.eye()).normalize();
    let depth = (center - camera.eye()).dot(forward);
    let radius = half.dot(forward.abs());
    let near = ((depth - radius) * 0.5).max(0.005);
    let far = if camera.projection == benchup_core::Projection::Parallel || camera.projection_blend.is_some() {
        (depth + radius + camera.distance * 2.).max(near + 1.)
    } else {
        1e8_f64.max((depth + radius) * 2.).max(near * 2.)
    };
    (near, far)
}

fn scaled_scene_bounds(bounds: (DVec3, DVec3), scale: Option<ScaleTransform>) -> (DVec3, DVec3) {
    scale.map_or(bounds, |scale| {
        let a = scale.pivot + (bounds.0 - scale.pivot) * scale.factors;
        let b = scale.pivot + (bounds.1 - scale.pivot) * scale.factors;
        (bounds.0.min(a).min(b), bounds.1.max(a).max(b))
    })
}

impl Geometry {
    #[cfg(test)]
    fn new(
        key: &SceneKey,
        model: &Model,
        faces: &FaceCache,
        entities: &EntityCache,
        ui: &egui::Ui,
    ) -> Self {
        let hierarchy = appearance::Hierarchy::new(model, entities, faces);
        Self::subset(key, model, faces, entities, ui, &hierarchy, None, None)
    }
    fn subset(
        key: &SceneKey,
        model: &Model,
        faces: &FaceCache,
        entities: &EntityCache,
        ui: &egui::Ui,
        hierarchy: &appearance::Hierarchy,
        dirty: Option<&std::collections::BTreeSet<u64>>,
        origin: Option<DVec3>,
    ) -> Self {
        let palette = Palette::for_model(ui);
        let face_palette = FacePalette::for_ui(ui);
        let bounds = model.vertices.values().map(|v| v.position).fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p), hi.max(p)),
        );
        let origin = origin.unwrap_or((bounds.0 + bounds.1) * 0.5);
        let point = |p: DVec3| (p - origin).as_vec3().to_array();
        let mut vertices = Vec::new();
        let mut material_vertices = Vec::new();
        let mut surfaces: BTreeMap<(u64, u64), Vec<(DVec3, DVec3, u32)>> = BTreeMap::new();
        let mut materials = Materials::new(model, entities, key.surface_catalog.as_deref());
        for face in model.faces.values().filter(|f| {
            !model.reference_images.contains_key(&f.id) && dirty.is_none_or(|dirty| dirty.contains(&f.id))
                && entities.get(f.id).displayed(&key.display)
        }) {
            // Visibility IDs also address interaction states. Retained edges
            // can then ignore depth allowances from an erased incident face.
            let face_id = hierarchy.slot(face.id);
            let cached = faces.get(face.id);
            let (finish, rgb) = materials.appearance(face.id, &key.display, true);
            let paper = key.display.face_style == benchup_core::FaceStyle::HiddenLine;
            // In the isolated joinery detail, other owners are loose connectors.
            let connector_color = key.joinery_members.filter(|_| key.stage_joint)
                .filter(|members| entities.parent(face.id).is_some_and(|owner| !members.contains(&owner)))
                .and_then(|_| model.face_colors.get(&face.id)).copied();
            let surface_color = connector_color.or(if paper { Some(key.display.background) } else { rgb });
            let color = surface_color
                .map_or(face_palette.front, |[r, g, b]| Color32::from_rgb(r, g, b));
            let anchor = model.vertices[&face.vertices[0]].position;
            let (bare, coated, glue) = cached.glue.as_ref().map_or(
                (cached.triangles.as_slice(), &[][..], None),
                |glue| (glue.bare.as_slice(), glue.coated.as_slice(), Some(glue.material)),
            );
            let direction = if key.display.grain_direction {
                cached.grain_direction(model, entities, face.id)
            } else { None };
            for (triangle, finish) in bare.iter().map(|triangle| (triangle, finish))
                .chain(coated.iter().map(|triangle| (triangle, glue)))
            {
                for &p in triangle {
                    let surface = finish.filter(|_| !paper);
                    if surface.is_some() || direction.is_some() {
                        material_vertices.resize(vertices.len(), SurfaceVertex::default());
                        material_vertices.push(SurfaceVertex::at(p, surface, direction));
                    }
                    vertices.push(FaceVertex {
                        position: point(p),
                        normal: if key.display.smooth_curves {
                            super::shading_normal(model, face.id, cached, p)
                        } else {
                            model.routing_appearance.normal_at(model, face.id, p, cached.normal)
                        }.as_vec3().to_array(),
                        anchor: point(anchor),
                        color: color.to_array(),
                        face_id,
                        interaction: hierarchy.pair(face.id),
                    });
                }
            }
        }
        let surface_faces: std::collections::BTreeSet<u64> = if let Some(dirty) = dirty {
            dirty
                .iter()
                .filter_map(|id| model.edges.get(id))
                .flat_map(|edge| faces.adjacent_faces(edge.a, edge.b).iter().copied())
                .collect()
        } else {
            model.faces.keys().copied().collect()
        };
        for id in surface_faces {
            let face = &model.faces[&id];
            if !entities.get(id).displayed(&key.display) {
                continue;
            }
            let cached = faces.get(id);
            let face_id = hierarchy.slot(id);
            // Reuse the actual ring winding, including holes. Each half of a
            // stroke follows only the incident face on that side of its edge.
            for (ring_index, ring) in std::iter::once(&face.vertices)
                .chain(&face.holes)
                .enumerate()
            {
                let base = model.vertices[&ring[0]].position;
                let area_normal: DVec3 = (0..ring.len())
                    .map(|i| {
                        (model.vertices[&ring[i]].position - base)
                            .cross(model.vertices[&ring[(i + 1) % ring.len()]].position - base)
                    })
                    .sum();
                let sign = area_normal.dot(cached.normal).signum()
                    * if ring_index == 0 { 1. } else { -1. };
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    let inward = cached
                        .normal
                        .cross(model.vertices[&b].position - model.vertices[&a].position)
                        .normalize_or_zero()
                        * sign;
                    surfaces.entry((a.min(b), a.max(b))).or_default().push((
                        cached.winding_normal,
                        inward,
                        face_id,
                    ));
                }
            }
        }
        let mut edges = Vec::new();
        let mut hidden_edges: BTreeMap<u64, Vec<EdgeInstance>> = BTreeMap::new();
        let mut endpoints: std::collections::BTreeMap<u64, Vec<u32>> = Default::default();
        let related = model.related_edges();
        for edge in stroke_edges(model).filter(|e| dirty.is_none_or(|dirty| dirty.contains(&e.id))) {
            let state = entities.get(edge.id);
            let routed = model.routing_appearance.smooth_edges.contains(&edge.id);
            let curve = !routed && key.display.smooth_curves && faces.is_smooth(edge.a, edge.b);
            let silhouette_only = routed || curve;
            if !state.displayed(&key.display) {
                if !silhouette_only && let Some(owner) = state.hidden_wireframe_owner() {
                    let (a, b) = model.points(edge);
                    hidden_edges.entry(owner).or_default().push(EdgeInstance {
                        a: point(a), b: point(b), width: -3.,
                        interaction: hierarchy.pair(edge.id),
                        ..bytemuck::Zeroable::zeroed()
                    });
                }
                continue;
            }
            // Evaluated machining vertices describe tessellation, not editable
            // drawing endpoints. Their controls are retained from the stock.
            if !model.routing_appearance.sources.contains_key(&edge.id) {
                for vertex in [edge.a, edge.b] {
                    endpoints.entry(vertex).or_default().push(hierarchy.slot(edge.id));
                }
            }
            let color = if key.display.color_by_tag {
                state
                    .tag_color
                    .map_or(palette.ink, |rgb| Color32::from_rgb(rgb[0], rgb[1], rgb[2]))
            } else {
                palette.ink
            };
            let neighbors = surfaces.get(&(edge.a.min(edge.b), edge.a.max(edge.b)));
            let surface = |i| {
                neighbors
                    .and_then(|v| v.get(i))
                    .copied()
                    .unwrap_or_default()
            };
            let (n0, i0, f0) = surface(0);
            let (mut n1, i1, f1) = surface(1);
            // Drawn faces may wind either way; the outline test needs one side.
            if curve && n0.dot(n1) < 0. { n1 = -n1; }
            let (n2, i2, f2) = surface(2);
            let (n3, i3, f3) = surface(3);
            let (a, b) = model.points(edge);
            let width = if model.constraints.contains_key(&edge.id) || related.contains(&edge.id) { 3.25 } else { 1.8 };
            edges.push(EdgeInstance {
                a: point(a),
                b: point(b),
                normal0: n0.as_vec3().to_array(),
                inward0: i0.as_vec3().to_array(),
                normal1: n1.as_vec3().to_array(),
                inward1: i1.as_vec3().to_array(),
                normal2: n2.as_vec3().to_array(),
                inward2: i2.as_vec3().to_array(),
                normal3: n3.as_vec3().to_array(),
                inward3: i3.as_vec3().to_array(),
                color: color.to_array(),
                width,
                faces: [f0, f1, f2, f3],
                interaction: hierarchy.pair(edge.id),
                silhouette_only: if curve { 2 } else { u32::from(silhouette_only) },
            });
        }
        // Original routed paths are interaction-only instances. The shader
        // reveals them for explicit edge selection/hover, never group selection.
        let mut route_markers = Vec::new();
        for (&id, control) in &model.routing_appearance.edge_controls {
            if dirty.is_some_and(|dirty| !dirty.contains(&id)) || control.hidden
                || control.parent.is_some_and(|parent| !entities.get(parent).displayed(&key.display))
            { continue; }
            edges.push(EdgeInstance {
                a: point(control.points[0]), b: point(control.points[1]),
                color: palette.ink.to_array(), width: -2., interaction: hierarchy.pair(id),
                ..bytemuck::Zeroable::zeroed()
            });
        }
        for (&id, control) in model.routing_appearance.endpoint_controls() {
            if dirty.is_some_and(|dirty| !dirty.contains(&id)) || control.hidden
                || control.parent.is_some_and(|parent| !entities.get(parent).displayed(&key.display))
            { continue; }
            for p in control.points {
                route_markers.push(MarkerInstance { position: point(p), edges: [hierarchy.slot(id), 0, 0, 0] });
            }
        }
        // Dimension strokes share the retained edge buffers, camera uniforms,
        // interaction texture and fragment depth clipping. Tessellate only
        // when their geometry changes, never during camera movement.
        for dimension in model.dimensions.values().filter(|d| {
            key.display.dimensions
                && dirty.is_none_or(|dirty| dirty.contains(&d.id))
                && entities.get(d.id).displayed(&key.display)
        }) {
            let stroke = |a, b, width| EdgeInstance {
                a: point(a), b: point(b), color: palette.ink.to_array(), width,
                interaction: hierarchy.pair(dimension.id),
                ..bytemuck::Zeroable::zeroed()
            };
            for (a, b) in dimension.segments(model) {
                edges.push(stroke(a, b, -1.));
            }
            if dimension.vertex.is_none() {
                // Each tick starts at its anchor and points to the opposite end.
                let [_, _, a, b] = dimension.layout(model);
                edges.extend([stroke(a, b, -1.5), stroke(b, a, -1.5)]);
            }
        }
        let mut markers: Vec<_> = endpoints.into_iter().flat_map(|(id, edges)| {
            let position = point(model.vertices[&id].position);
            edges.chunks(4).map(|chunk| {
                let mut edges = [0; 4];
                edges[..chunk.len()].copy_from_slice(chunk);
                MarkerInstance { position, edges }
            }).collect::<Vec<_>>()
        }).collect();
        markers.extend(route_markers);
        if !material_vertices.is_empty() {
            material_vertices.resize(vertices.len(), SurfaceVertex::default());
        }
        let visible_edge_count = edges.len() as u32;
        // Keep all strokes in one retained instance buffer. Only draw the
        // slices for the selected hidden objects, even in large scenes.
        let hidden_edge_ranges = hidden_edges.into_iter().map(|(owner, strokes)| {
            let start = edges.len() as u32;
            edges.extend(strokes);
            (owner, start..edges.len() as u32)
        }).collect();
        Self {
            materials: material_vertices,
            faces: vertices,
            edges,
            visible_edge_count,
            hidden_edge_ranges,
            markers,
            origin,
            bounds,
            gpu: OnceLock::new(),
        }
    }
}

pub(super) fn install(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    renderer: &mut egui_wgpu::Renderer,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("BenchUp resident world geometry"),
        source: wgpu::ShaderSource::Wgsl(concat!(include_str!("surface_appearance.wgsl"), "\n", include_str!("agent_effects.wgsl"), "\n", include_str!("resident_scene.wgsl")).into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Resident camera"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Uint,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Resident viewport"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let visibility_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Resident visibility and shadows"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Uint,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }, wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Uint,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    });
    let edge_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Resident edges with centerline visibility"),
        bind_group_layouts: &[Some(&layout), Some(&visibility_layout)],
        immediate_size: 0,
    });
    let material_attributes = wgpu::vertex_attr_array![6=>Float32x3,7=>Unorm8x4,8=>Float32x3];
    use Pass::*;
    #[derive(Clone, Copy)]
    enum Pass {
        XRay,
        Face,
        Material,
        Visibility,
        PaperVisibility,
        EdgeDepth,
        Edge,
        PaperEdge,
    }
    let create = |pass: Pass| {
        let edge = matches!(pass, Edge | EdgeDepth | PaperEdge);
        let depth = matches!(pass, EdgeDepth);
        let visibility = matches!(pass, Visibility | PaperVisibility);
        let material = matches!(pass, Material);
        let attributes = if edge {
            wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x3,4=>Float32x3,5=>Float32x3,6=>Float32x3,7=>Float32x3,8=>Float32x3,9=>Float32x3,10=>Unorm8x4,11=>Float32,12=>Uint32x4,13=>Uint32x2,14=>Uint32].to_vec()
        } else {
            wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Unorm8x4,4=>Uint32,5=>Uint32x2]
                .to_vec()
        };
        let mut buffers = vec![Some(wgpu::VertexBufferLayout {
            array_stride: if edge { std::mem::size_of::<EdgeInstance>() }
                else { std::mem::size_of::<FaceVertex>() } as u64,
            step_mode: if edge { wgpu::VertexStepMode::Instance } else { wgpu::VertexStepMode::Vertex },
            attributes: &attributes,
        })];
        if material {
            buffers.push(Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<SurfaceVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &material_attributes,
            }));
        }
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Resident viewport geometry"),
            layout: Some(if visibility { &pipeline_layout } else { &edge_layout }),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(if edge { "edge_vertex" }
                    else if material { "material_vertex" }
                    else { "face_vertex" }),
                buffers: &buffers,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(match pass {
                    Visibility => "fragment_visibility_effect",
                    PaperVisibility => "paper_visibility",
                    EdgeDepth => "edge_depth",
                    Edge | PaperEdge => "edge_color",
                    Material => "material_color",
                    Face => "face_color",
                    XRay => "x_ray_color",
                }),
                targets: &[Some(wgpu::ColorTargetState {
                    format: match pass {
                        Visibility => VISIBILITY_FORMAT,
                        PaperVisibility => PAPER_VISIBILITY_FORMAT,
                        _ => format,
                    },
                    blend: if visibility {
                        None
                    } else {
                        Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)
                    },
                    write_mask: if depth {
                        wgpu::ColorWrites::empty()
                    } else {
                        wgpu::ColorWrites::ALL
                    },
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some((!edge || depth) && !matches!(pass, XRay)),
                depth_compare: Some(if matches!(pass, PaperEdge) {
                    // The color pass masks the centerline in the shader.
                    wgpu::CompareFunction::Always
                } else {
                    wgpu::CompareFunction::LessEqual
                }),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    renderer.callback_resources.insert(Pipelines {
        face: create(Face),
        x_ray: create(XRay),
        material: create(Material),
        marker: markers::pipeline(device, &shader, &pipeline_layout, format),
        shadow: shadows::pipeline(device, &shader, &pipeline_layout),
        unshadowed: shadows::target(device, 1).faces,
        visibility: create(Visibility),
        paper_visibility: create(PaperVisibility),
        edge_depth: create(EdgeDepth),
        edge: create(Edge),
        paper_edge: create(PaperEdge),
        layout,
        visibility_layout,
        srgb: format.is_srgb(),
    });
}
impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(pipelines) = resources.get::<Pipelines>() else {
            return Vec::new();
        };
        let geometries: Vec<_> = std::iter::once(&self.geometry)
            .chain(self.overlay.iter())
            .collect();
        for geometry in &geometries {
            geometry.gpu.get_or_init(|| GeometryBuffers {
                visibility: Mutex::new(None),
                materials: (!geometry.materials.is_empty()).then(|| upload(
                    device, queue, &wgpu::util::BufferInitDescriptor {
                        label: Some("Resident procedural face attributes"),
                        contents: bytemuck::cast_slice(&geometry.materials),
                        usage: wgpu::BufferUsages::VERTEX,
                    },
                )),
                markers: upload(device, queue, &wgpu::util::BufferInitDescriptor {
                    label: Some("Resident endpoint handles"),
                    contents: bytemuck::cast_slice(&geometry.markers),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                faces: upload(
                    device,
                    queue,
                    &wgpu::util::BufferInitDescriptor {
                        label: Some("Resident face vertices"),
                        contents: bytemuck::cast_slice(&geometry.faces),
                        usage: wgpu::BufferUsages::VERTEX,
                    },
                ),
                edges: upload(
                    device,
                    queue,
                    &wgpu::util::BufferInitDescriptor {
                        label: Some("Resident edge instances"),
                        contents: bytemuck::cast_slice(&geometry.edges),
                        usage: wgpu::BufferUsages::VERTEX,
                    },
                ),
            });
        }
        let geometry = self.geometry.gpu.get().unwrap();
        let states = self
            .states
            .get_or_init(|| appearance::StateTexture::new(device, self.appearance.len()));
        states.update(queue, &self.appearance);
        let size = [
            (self.uniform.viewport[0] * self.uniform.viewport[2])
                .round()
                .max(1.) as u32,
            (self.uniform.viewport[1] * self.uniform.viewport[2])
                .round()
                .max(1.) as u32,
        ];
        let visibility = {
            let mut saved = geometry.visibility.lock().unwrap();
            if saved.as_ref().is_none_or(|target| target.size != size) {
                let texture = |format, usage| {
                    device
                        .create_texture(&wgpu::TextureDescriptor {
                            label: Some("Resident face visibility"),
                            size: wgpu::Extent3d {
                                width: size[0],
                                height: size[1],
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format,
                            usage,
                            view_formats: &[],
                        })
                        .create_view(&Default::default())
                };
                *saved = Some(Arc::new(Visibility {
                    size,
                    depth: texture(
                        wgpu::TextureFormat::Depth32Float,
                        wgpu::TextureUsages::RENDER_ATTACHMENT,
                    ),
                    faces: texture(
                        if self.uniform.flags[2] != 0. {
                            PAPER_VISIBILITY_FORMAT
                        } else {
                            VISIBILITY_FORMAT
                        },
                        wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                    ),
                }));
            }
            Arc::clone(saved.as_ref().unwrap())
        };
        let new_shadow = self.shadows.as_ref().is_some_and(|map| map.prepared.get().is_none());
        let shadow = self.shadows.as_ref().map(|map|
            map.gpu.get_or_init(|| shadows::target(device, 4096.min(device.limits().max_texture_dimension_2d))));
        let draw = self.gpu.get_or_init(|| {
            let layers = geometries
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    let mut uniform = self.uniform;
                    uniform.flags[0] = if pipelines.srgb { 1. } else { 0. };
                    if index != 0 {
                        uniform.interaction[3] |= 4;
                    }
                    let buffer = upload(
                        device,
                        queue,
                        &wgpu::util::BufferInitDescriptor {
                            label: Some("Resident camera uniform"),
                            contents: bytemuck::bytes_of(&uniform),
                            usage: wgpu::BufferUsages::UNIFORM,
                        },
                    );
                    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("Resident camera"),
                        layout: &pipelines.layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: buffer.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(&states.view),
                            },
                        ],
                    });
                    LayerBuffers {
                        _uniform: buffer,
                        bind,
                    }
                })
                .collect();
            let visibility_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Resident centerline visibility"),
                layout: &pipelines.visibility_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&visibility.faces),
                }, wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        shadow.map_or(&pipelines.unshadowed, |target| &target.faces)),
                }],
            });
            DrawBuffers {
                layers,
                visibility_bind,
                visibility: Arc::clone(&visibility),
                vertices: upload(
                    device,
                    queue,
                    &wgpu::util::BufferInitDescriptor {
                        label: Some("Reference vertices"),
                        contents: bytemuck::cast_slice(&self.references),
                        usage: wgpu::BufferUsages::VERTEX,
                    },
                ),
                indices: upload(
                    device,
                    queue,
                    &wgpu::util::BufferInitDescriptor {
                        label: Some("Reference indices"),
                        contents: bytemuck::cast_slice(&self.reference_indices),
                        usage: wgpu::BufferUsages::INDEX,
                    },
                ),
            }
        });
        if new_shadow {
            let target = shadow.unwrap();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Cached resident sunlight"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.faces, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&pipelines.shadow);
            for (geometry, layer) in geometries.iter().zip(&draw.layers) {
                pass.set_bind_group(0, &layer.bind, &[]);
                pass.set_vertex_buffer(0, geometry.gpu.get().unwrap().faces.slice(..));
                pass.draw(0..geometry.faces.len() as u32, 0..1);
            }
        }
        if new_shadow {
            self.shadows.as_ref().unwrap().prepared.get_or_init(|| ());
        }
        if geometries.iter().any(|geometry| geometry.visible_edge_count != 0
            || self.hidden_wireframes.iter().any(|id| geometry.hidden_edge_ranges.contains_key(id)))
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Resident edge centerline visibility"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &draw.visibility.faces,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &draw.visibility.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            // Transparent and wireframe views see all edges. Leave the
            // centerline visibility target clear, including after a mode change.
            if self.face_mode != FaceMode::Opaque {
                return Vec::new();
            }
            pass.set_pipeline(if self.uniform.flags[2] != 0. {
                &pipelines.paper_visibility
            } else {
                &pipelines.visibility
            });
            for (geometry, layer) in geometries.iter().zip(&draw.layers) {
                pass.set_bind_group(0, &layer.bind, &[]);
                pass.set_vertex_buffer(0, geometry.gpu.get().unwrap().faces.slice(..));
                pass.draw(0..geometry.faces.len() as u32, 0..1);
            }
        }
        Vec::new()
    }
    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let (Some(pipelines), Some(references), Some(draw)) = (
            resources.get::<Pipelines>(),
            resources.get::<Resources>(),
            self.gpu.get(),
        ) else {
            return;
        };
        let geometries: Vec<_> = std::iter::once(&self.geometry)
            .chain(self.overlay.iter())
            .collect();
        pass.set_bind_group(1, &draw.visibility_bind, &[]);
        for (geometry, layer) in geometries.iter().zip(&draw.layers) {
            let buffers = geometry.gpu.get().unwrap();
            if self.face_mode == FaceMode::Wireframe {
                break;
            } else if self.face_mode == FaceMode::XRay {
                pass.set_pipeline(&pipelines.x_ray);
            } else if let Some(materials) = &buffers.materials {
                pass.set_pipeline(&pipelines.material);
                pass.set_vertex_buffer(1, materials.slice(..));
            } else {
                pass.set_pipeline(&pipelines.face);
            }
            pass.set_bind_group(0, &layer.bind, &[]);
            pass.set_vertex_buffer(0, buffers.faces.slice(..));
            pass.draw(0..geometry.faces.len() as u32, 0..1);
        }
        let edge_pipeline = if self.uniform.flags[2] != 0. {
            &pipelines.paper_edge
        } else {
            &pipelines.edge
        };
        for (pipeline, reference_pipeline) in [
            (&pipelines.edge_depth, &references.edge_depth_pipeline),
            (edge_pipeline, &references.edge_pipeline),
        ] {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &draw.visibility_bind, &[]);
            for (geometry, layer) in geometries.iter().zip(&draw.layers) {
                pass.set_bind_group(0, &layer.bind, &[]);
                pass.set_vertex_buffer(0, geometry.gpu.get().unwrap().edges.slice(..));
                if geometry.visible_edge_count > 0 {
                    pass.draw(0..12, 0..geometry.visible_edge_count);
                }
                for range in self.hidden_wireframes.iter().filter_map(|id| geometry.hidden_edge_ranges.get(id)) {
                    pass.draw(0..12, range.clone());
                }
            }
            if !self.reference_indices.is_empty() {
                pass.set_pipeline(reference_pipeline);
                pass.set_vertex_buffer(0, draw.vertices.slice(..));
                pass.set_index_buffer(draw.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.reference_indices.len() as u32, 0, 0..1);
            }
        }
        if self.markers {
            pass.set_pipeline(&pipelines.marker);
            for (geometry, layer) in geometries.iter().zip(&draw.layers) {
                pass.set_bind_group(0, &layer.bind, &[]);
                pass.set_vertex_buffer(0, geometry.gpu.get().unwrap().markers.slice(..));
                pass.draw(0..6, 0..geometry.markers.len() as u32);
            }
        }
    }
}

impl SceneCache {
    fn posed_bounds(&self, bounds: (DVec3, DVec3)) -> (DVec3, DVec3) {
        let bounds = scaled_scene_bounds(bounds, self.scale_transform);
        include_reference_bounds(Some(bounds), self.assembly_pose.and_then(|p| p.travel_bounds)).unwrap()
    }

    pub(crate) fn resident_reference_mesh(&self, key: &SceneKey, model: &Model) -> Mesh {
        let bounds = self
            .resident
            .geometry
            .as_ref()
            .filter(|_| self.resident.key.as_ref() == Some(&geometry_key(key)))
            .map(|geometry| self.resident.bounds.unwrap_or(geometry.bounds))
            .unwrap_or_else(|| {
                model.vertices.values().map(|v| v.position).fold(
                    (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                    |(lo, hi), p| (lo.min(p), hi.max(p)),
                )
            });
        let bounds = self.posed_bounds(bounds);
        let clip_bounds = include_reference_bounds(Some(bounds), key.reference_bounds).unwrap();
        let (near, far) = clip_planes(&key.camera, clip_bounds);
        let mut mesh = Mesh::new(&key.camera, key.size);
        mesh.view = key.camera.view_with_clip_planes(key.size, near, far);
        mesh.set_pixels_per_point(key.pixels_per_point);
        mesh
    }
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    descriptor: &wgpu::util::BufferInitDescriptor<'_>,
) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: descriptor.label,
        size: (descriptor.contents.len() as u64).max(4),
        usage: descriptor.usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    if !descriptor.contents.is_empty() {
        queue.write_buffer(&buffer, 0, descriptor.contents);
    }
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;
    use benchup_core::{Edge, Vertex as ModelVertex};

    // The Linux GLES backend enables Naga's GLSL writer. Exercise the WebGL2
    // translation path without requiring a browser or GPU adapter.
    #[cfg(target_os = "linux")]
    #[test]
    fn viewport_shaders_translate_to_webgl2() {
        use wgpu::naga::{back::glsl, front::wgsl, valid};

        let options = glsl::Options {
            version: glsl::Version::Embedded {
                version: 300,
                is_webgl: true,
            },
            ..Default::default()
        };
        let shared = include_str!("surface_appearance.wgsl");
        for shader in [include_str!("resident_scene.wgsl"), include_str!("edges.wgsl"), include_str!("agent_robot.wgsl"), include_str!("cnc_view.wgsl")] {
            let effects = include_str!("agent_effects.wgsl");
            let source = format!("{shared}\n{effects}\n{shader}");
            let module = wgsl::parse_str(&source).unwrap();
            let info = valid::Validator::new(Default::default(), Default::default())
                .validate(&module)
                .unwrap();
            for entry in &module.entry_points {
                let pipeline = glsl::PipelineOptions {
                    shader_stage: entry.stage,
                    entry_point: entry.name.clone(),
                    multiview: None,
                };
                let mut source = String::new();
                glsl::Writer::new(
                    &mut source,
                    &module,
                    &info,
                    &options,
                    &pipeline,
                    Default::default(),
                )
                .and_then(|mut writer| writer.write())
                .unwrap_or_else(|error| panic!("WebGL2 entry point {}: {error}", entry.name));
            }
        }
    }

    fn model(count: usize) -> Model {
        let mut model = Model::default();
        for i in 0..count {
            let base = 1 + i as u64 * 7;
            let offset = DVec3::new((i % 32) as f64 * 2., (i / 32) as f64 * 2., 0.);
            for (j, p) in [DVec3::ZERO, DVec3::X, DVec3::Y].into_iter().enumerate() {
                let id = base + j as u64;
                model.vertices.insert(
                    id,
                    ModelVertex {
                        id,
                        position: p + offset,
                    },
                );
                let id = base + 3 + j as u64;
                model.edges.insert(
                    id,
                    Edge {
                        id,
                        a: base + j as u64,
                        b: base + ((j + 1) % 3) as u64,
                    },
                );
            }
            let id = base + 6;
            model.faces.insert(
                id,
                Face {
                    id,
                    vertices: vec![base, base + 1, base + 2],
                    holes: Vec::new(),
                },
            );
        }
        let next_id = model.faces.keys().next_back().copied().unwrap_or(0);
        let mut value = serde_json::to_value(model).unwrap();
        value["next_id"] = serde_json::json!(next_id);
        serde_json::from_value(value).unwrap()
    }
    fn key() -> SceneKey {
        SceneKey {
            stage_joint: false, joinery_members: None,
            joint_preview: None,
            model_revision: 1,
            edit_context: None,
            camera: Camera::default(),
            size: DVec2::new(800., 600.),
            pixels_per_point: 1.,
            display: benchup_core::DisplaySettings {
                // Production resolves the empty grain overlay before rendering.
                grain_direction: false,
                ..Default::default()
            },
            surface_catalog: None,
            appearance: false.into(),
            tool: benchup_core::Tool::Orbit,
            selected: Default::default(),
            hidden_wireframes: Default::default(),
            hover: None,
            outliner_hover: Default::default(),
            constraint_focus: None,
            solid_sidebar_hover: false, design_checks: false, review_hover: Default::default(),
            erasing: Default::default(),
            reference_bounds: None,
        }
    }

    #[test]
    fn inspector_hide_wireframes_reuse_resident_edges_and_respect_independent_visibility() {
        use std::collections::BTreeSet;
        let mut model = model(1026);
        let child = model.make_object(&BTreeSet::from([7]), false, "Nested").unwrap();
        let first = model.make_object(&BTreeSet::from([14, child]), false, "Assembly").unwrap();
        let second = model.make_object(&BTreeSet::from([21]), false, "Part").unwrap();
        let child = *model.objects[&first].entities.iter().find(|id| model.objects.contains_key(id)).unwrap();
        let mut second_edges = model.objects[&second].entities.iter().copied()
            .filter(|id| model.edges.contains_key(id));
        let hidden_edge = second_edges.next().unwrap();
        let tagged_edge = second_edges.next().unwrap();
        let tag = model.add_tag("Hidden edge tag").unwrap();
        model.tags.get_mut(&tag).unwrap().visible = false;
        model.entity_tags.insert(tagged_edge, tag);
        model.hidden.extend([first, second, child, hidden_edge]);

        let mut faces = FaceCache::default();
        faces.update(&model);
        let mut entities = EntityCache::default();
        entities.update(&model);
        let ctx = egui::Context::default();
        let mut cache = SceneCache::default();
        let mut key = key();
        let _ = ctx.run_test_ui(Default::default(), |ui| {
            cache.prepare_resident(&key, &model, &faces, &entities, ui);
            let geometry = cache.resident.geometry.as_ref().unwrap().clone();
            let hierarchy = cache.resident.hierarchy.as_ref().unwrap().clone();
            for (selection, expected) in [
                (BTreeSet::new(), 0),
                (BTreeSet::from([first, second]), 4),
                (BTreeSet::from([second]), 1),
                (BTreeSet::new(), 0),
            ] {
                key.selected = selection.clone();
                key.hidden_wireframes = selection;
                cache.prepare_resident(&key, &model, &faces, &entities, ui);
                assert!(Arc::ptr_eq(cache.resident.geometry.as_ref().unwrap(), &geometry));
                let wireframes = key.hidden_wireframes.iter().filter_map(|id| geometry.hidden_edge_ranges.get(id));
                assert_eq!(wireframes.map(|range| range.len()).sum::<usize>(), expected);
                assert!(geometry_key(&key).hidden_wireframes.is_empty(), "capture must omit selection strokes");
            }
            assert!(geometry.edges[..geometry.visible_edge_count as usize].iter().all(|edge| edge.width != -3.));
            assert!(geometry.edges[geometry.visible_edge_count as usize..].iter().all(|edge| edge.width == -3.));
            for id in model.expand_entities(&BTreeSet::from([first, second])) {
                assert!(geometry.faces.iter().all(|face| face.face_id != hierarchy.slot(id)));
            }
        });
    }

    #[test]
    fn finish_preview_updates_only_stock_faces_and_stays_resident_during_selection() {
        let ctx = egui::Context::default();
        let mut model = model(1025);
        let face = *model.faces.keys().next().unwrap();
        let part = model.make_object(&[face].into_iter().collect(), false, "Board").unwrap();
        model.objects.get_mut(&part).unwrap().stock_material_id =
            Some(benchup_core::MaterialId::new_v4());
        let face = model.objects[&part].entities.iter().copied()
            .find(|id| model.faces.contains_key(id)).unwrap();
        let mut faces = FaceCache::default();
        faces.update(&model);
        let mut entities = EntityCache::default();
        entities.update(&model);
        let mut cache = SceneCache::default();
        let mut key = key();
        let mut recipe = benchup_core::surface_treatment::Settings::default();
        key.surface_catalog = Some(Arc::new(Catalog::from_defaults_for_test(&recipe)));
        let render = |key: &SceneKey, cache: &mut SceneCache| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                cache.prepare_resident(key, &model, &faces, &entities, ui);
            });
        };
        render(&key, &mut cache);
        assert!(!cache.resident.geometry.as_ref().unwrap().materials.is_empty());
        recipe.stain.enabled = true;
        key.surface_catalog = Some(Arc::new(Catalog::from_defaults_for_test(&recipe)));
        render(&key, &mut cache);
        let overlay = Arc::clone(cache.resident.overlay.as_ref().unwrap());
        assert_eq!(cache.resident.removed, std::collections::BTreeSet::from([face]));
        assert_eq!(overlay.faces.len(), 3);
        assert_eq!(overlay.materials.len(), 3);
        key.selected.insert(part);
        key.camera.yaw += 0.5;
        render(&key, &mut cache);
        assert_eq!(cache.resident.builds, 1);
        assert!(Arc::ptr_eq(cache.resident.overlay.as_ref().unwrap(), &overlay));

        let finished_color = overlay.faces[0].color;
        key.display.face_style = benchup_core::FaceStyle::Shaded;
        render(&key, &mut cache);
        let geometry = cache.resident.geometry.as_ref().unwrap();
        let slot = cache.resident.hierarchy.as_ref().unwrap().slot(face);
        let board_vertices: Vec<_> = geometry.faces.iter().filter(|v| v.face_id == slot).collect();
        assert_eq!(board_vertices.len(), 3);
        assert!(board_vertices.iter().all(|vertex| vertex.color == finished_color));
        assert!(geometry.materials.is_empty());
    }

    #[test]
    fn parametric_binding_updates_one_retained_edge_without_resizing() {
        let ctx = egui::Context::default();
        let mut model = model(1024);
        let mut snapshot = ModelSnapshot::default();
        let mut faces = FaceCache::default();
        let mut entities = EntityCache::default();
        let mut cache = SceneCache::default();
        let mut key = key();
        let mut render = |model: &Model, key: &mut SceneKey, cache: &mut SceneCache| {
            key.model_revision = snapshot.update_scene(model);
            faces.update_for_revision(model, key.model_revision);
            entities.update_for_revision(model, key.model_revision);
            assert!(supported(key, model, &faces));
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                cache.prepare_resident(key, model, &faces, &entities, ui);
            });
        };
        render(&model, &mut key, &mut cache);
        let geometry = cache.resident.geometry.as_ref().unwrap().clone();
        model.define_length(None, "Width", 1.).unwrap();
        model.constrain(4, benchup_core::Constraint::Variable("Width".into())).unwrap();
        key.selected.insert(4);
        render(&model, &mut key, &mut cache);
        assert!(Arc::ptr_eq(&geometry, cache.resident.geometry.as_ref().unwrap()));
        let overlay = cache.resident.overlay.as_ref().unwrap();
        assert_eq!(overlay.edges.len(), 1);
        assert!(overlay.edges[0].width > 3.);

        // Rigid preserves positions. Both edges must still get the thicker
        // shader style, without uploading the other 3,069 edge instances.
        model.relate_edges(11, 18, benchup_core::RelationKind::Rigid).unwrap();
        render(&model, &mut key, &mut cache);
        assert!(Arc::ptr_eq(&geometry, cache.resident.geometry.as_ref().unwrap()));
        let overlay = cache.resident.overlay.as_ref().unwrap();
        assert_eq!(overlay.edges.len(), 3);
        assert!(overlay.edges.iter().all(|edge| edge.width == 3.25));
    }

    #[test]
    fn edge_dense_scene_keeps_linear_dimensions_resident_during_inspection() {
        let mut model = model(700);
        let id = model.add_dimension(DVec3::Z, DVec3::new(4., 0., 1.), DVec3::Y).unwrap();
        let mut faces = FaceCache::default();
        faces.update(&model);
        let mut entities = EntityCache::default();
        entities.update(&model);
        let ctx = egui::Context::default();
        let mut cache = SceneCache::default();
        let mut key = key();
        key.display.hidden_geometry = true;
        key.display.hidden_objects = true;
        assert!(!supported_capture(&key, &model, &faces, true, false));
        assert!(!supported_capture(&key, &model, &faces, false, true));
        let paint = |key: &SceneKey, cache: &mut SceneCache| {
            assert!(supported(key, &model, &faces));
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                cache.prepare_resident(key, &model, &faces, &entities, ui);
            });
        };
        paint(&key, &mut cache);
        let geometry = cache.resident.geometry.as_ref().unwrap().clone();
        assert_eq!(geometry.edges.iter().filter(|e| e.width == -1.).count(), 3);
        let ticks: Vec<_> = geometry.edges.iter().filter(|e| e.width == -1.5).collect();
        assert_eq!(ticks.len(), 2);
        assert_eq!(ticks[0].a, ticks[1].b);
        assert_eq!(ticks[1].a, ticks[0].b);
        key.camera.yaw += 0.5;
        key.tool = benchup_core::Tool::Select;
        key.selected.insert(id);
        key.display.edges = false;
        paint(&key, &mut cache);
        assert!(Arc::ptr_eq(&geometry, cache.resident.geometry.as_ref().unwrap()));
        assert_eq!(cache.resident.builds, 1);
        for tool in [benchup_core::Tool::Dimensions, benchup_core::Tool::Scale] {
            key.tool = tool;
            assert!(!supported(&key, &model, &faces));
        }
    }

    #[test]
    fn angular_dimensions_keep_world_geometry_resident_and_update_only_their_strokes() {
        let ctx = egui::Context::default();
        let mut model = model(1024);
        let mut snapshot = ModelSnapshot::default();
        let mut faces = FaceCache::default();
        let mut entities = EntityCache::default();
        let mut cache = SceneCache::default();
        let mut key = key();
        let mut render = |model: &Model, key: &mut SceneKey, cache: &mut SceneCache| {
            key.model_revision = snapshot.update_scene(model);
            faces.update_for_revision(model, key.model_revision);
            entities.update_for_revision(model, key.model_revision);
            assert!(supported(key, model, &faces));
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                cache.prepare_resident(key, model, &faces, &entities, ui);
            });
        };
        render(&model, &mut key, &mut cache);
        let geometry = cache.resident.geometry.as_ref().unwrap().clone();
        let id = model.add_angular_dimension(DVec3::Z, DVec3::new(4., 0., 1.), DVec3::new(0., 4., 1.)).unwrap();
        render(&model, &mut key, &mut cache);
        assert!(Arc::ptr_eq(&geometry, cache.resident.geometry.as_ref().unwrap()));
        assert_eq!(cache.resident.overlay.as_ref().unwrap().edges.iter().filter(|e| e.width < 0.).count(), 34);
        key.camera.yaw += 0.5;
        key.selected.insert(id);
        key.display.edges = false;
        render(&model, &mut key, &mut cache);
        assert!(Arc::ptr_eq(&geometry, cache.resident.geometry.as_ref().unwrap()));
        model.move_selection(&std::collections::BTreeSet::from([id]), DVec3::Z).unwrap();
        render(&model, &mut key, &mut cache);
        assert!(Arc::ptr_eq(&geometry, cache.resident.geometry.as_ref().unwrap()));
        assert_eq!(cache.resident.builds, 1);
        assert_eq!(cache.resident.removed, std::collections::BTreeSet::from([id]));
        assert_eq!(cache.resident.overlay.as_ref().unwrap().edges.len(), 34);
        key.display.dimensions = false;
        render(&model, &mut key, &mut cache);
        assert!(cache.resident.geometry.as_ref().unwrap().edges.iter().all(|e| e.width >= 0.));
        key.display.dimensions = true;
        render(&model, &mut key, &mut cache);
        assert_eq!(cache.resident.geometry.as_ref().unwrap().edges.iter().filter(|e| e.width < 0.).count(), 34);
    }

    #[test]
    fn scaling_one_part_keeps_the_large_scene_geometry_resident() {
        let ctx = egui::Context::default();
        let source = model(1024);
        let selected = std::collections::BTreeSet::from([7]);
        let plan = benchup_core::modeling::ScalePreview::new(&source, &selected).unwrap();
        let mut preview = source.clone();
        let mut snapshot = ModelSnapshot::default();
        let mut faces = FaceCache::default();
        let mut entities = EntityCache::default();
        let mut cache = SceneCache::default();
        let mut key = key();
        key.tool = benchup_core::Tool::Scale;
        key.selected = selected;
        let mut geometry = None;
        for factor in [1., 1.5, 0.75, 2., 1.] {
            plan.update(&mut preview, DVec3::ZERO, factor, None).unwrap();
            key.model_revision = snapshot.update_scene(&preview);
            faces.update_for_revision(&preview, key.model_revision);
            entities.update_for_revision(&preview, key.model_revision);
            assert!(supported(&key, &preview, &faces));
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                cache.prepare_resident(&key, &preview, &faces, &entities, ui);
            });
            let current = cache.resident.geometry.as_ref().unwrap();
            if let Some(original) = &geometry {
                assert!(Arc::ptr_eq(original, current));
            } else { geometry = Some(Arc::clone(current)); }
            assert_eq!(cache.resident.builds, 1);
            assert!(cache.resident.removed.len() <= 4);
        }
        assert_eq!(preview, source);
    }

    #[test]
    fn geometry_survives_camera_and_dpi_changes_but_tracks_edits_and_replacement_projects() {
        let ctx = egui::Context::default();
        let mut model = model(1024);
        let mut snapshot = ModelSnapshot::default();
        let mut faces = FaceCache::default();
        let mut entities = EntityCache::default();
        let mut cache = SceneCache::default();
        let mut key = key();
        let mut render = |model: &Model, key: &mut SceneKey, cache: &mut SceneCache| {
            key.model_revision = snapshot.update_scene(model);
            faces.update_for_revision(model, key.model_revision);
            entities.update_for_revision(model, key.model_revision);
            assert!(supported(key, model, &faces));
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                let references = cache.resident_reference_mesh(key, model);
                cache.paint_resident(
                    key,
                    model,
                    &faces,
                    &entities,
                    ui,
                    Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.)),
                    references,
                );
            });
        };
        render(&model, &mut key, &mut cache);
        let geometry = cache.resident.geometry.as_ref().unwrap().clone();
        key.camera.yaw += 0.5;
        key.camera.distance *= 0.7;
        key.size *= 1.2;
        key.pixels_per_point = 2.;
        render(&model, &mut key, &mut cache);
        assert!(Arc::ptr_eq(
            &geometry,
            cache.resident.geometry.as_ref().unwrap()
        ));
        assert_eq!(cache.resident.builds, 1);
        key.selected.insert(7);
        render(&model, &mut key, &mut cache);
        assert_eq!(cache.resident.builds, 1);
        let hierarchy = cache.resident.hierarchy.as_ref().unwrap();
        assert_ne!(
            cache.resident.appearance.values[hierarchy.slot(7) as usize] & appearance::SELECTED,
            0
        );
        key.constraint_focus = Some([7, 21]);
        key.outliner_hover.insert(21);
        render(&model, &mut key, &mut cache);
        assert_eq!(cache.resident.builds, 1);
        assert!(Arc::ptr_eq(&geometry, cache.resident.geometry.as_ref().unwrap()));
        key.constraint_focus = None;
        key.display.show_relationships = false;
        key.hover = Some(14);
        key.edit_context = Some(900_000);
        model.edit_context = key.edit_context;
        key.display.edges = false;
        key.display.group_emphasis = true;
        render(&model, &mut key, &mut cache);
        assert_eq!(cache.resident.builds, 1);
        assert!(Arc::ptr_eq(
            &geometry,
            cache.resident.geometry.as_ref().unwrap()
        ));
        model.face_colors.insert(7, [210, 45, 30]);
        render(&model, &mut key, &mut cache);
        assert_eq!(cache.resident.builds, 1);
        assert!(cache.resident.overlay.is_some());
        assert!(Arc::ptr_eq(
            &geometry,
            cache.resident.geometry.as_ref().unwrap()
        ));
        model.vertices.get_mut(&1).unwrap().position.z = 0.01;
        render(&model, &mut key, &mut cache);
        assert_eq!(cache.resident.builds, 1);
        assert!(cache.resident.overlay.as_ref().unwrap().edges.len() < model.edges.len());
        let previous_origin = cache.resident.geometry.as_ref().unwrap().origin;
        for vertex in model.vertices.values_mut() {
            vertex.position.x += 1000.;
        }
        render(&model, &mut key, &mut cache);
        assert_eq!(cache.resident.builds, 2);
        assert!(
            (cache.resident.geometry.as_ref().unwrap().origin.x - previous_origin.x - 1000.).abs()
                < 1e-9
        );
    }

    #[test]
    fn routed_selection_retains_original_gpu_line_and_exactly_two_original_handles() {
        use std::collections::BTreeSet;
        let mut stock = Model::default();
        let points = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
        for i in 0..4 { stock.add_edge(points[i], points[(i + 1) % 4]).unwrap(); }
        let face = *stock.faces.keys().next().unwrap();
        stock.push_pull(face, 0.1).unwrap();
        let board = stock.make_object(&stock.root_entities(), false, "Board").unwrap();
        let edge = *stock.edges.keys().next().unwrap();
        stock.routes.insert(edge, benchup_core::router::Settings {
            profile: benchup_core::router::Profile::Roundover, ..Default::default()
        });
        stock.paste_entities(&model(1024), DVec3::splat(10.));
        let evaluated = stock.evaluate_joinery();
        assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
        let model = evaluated.model;
        let mut faces = FaceCache::default(); faces.update(&model);
        let mut entities = EntityCache::default(); entities.update(&model);
        let mut key = key();
        key.selected = model.routing_appearance.selection_entities(&BTreeSet::from([edge]));
        let ctx = egui::Context::default();
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            assert!(supported(&key, &model, &faces));
            let mut cache = SceneCache::default();
            cache.prepare_resident(&key, &model, &faces, &entities, ui);
            let geometry = cache.resident.geometry.as_ref().unwrap();
            let hierarchy = cache.resident.hierarchy.as_ref().unwrap();
            let control_slot = hierarchy.slot(edge);
            assert_ne!(control_slot, 0);
            let strokes: BTreeMap<_, _> = geometry.edges.iter().filter(|e| e.width > 0.)
                .map(|e| (e.interaction[1], e.silhouette_only)).collect();
            assert!(!strokes.is_empty());
            let cuts = &model.routing_appearance;
            assert!(!cuts.sharp_edges.is_empty() && !cuts.smooth_edges.is_empty());
            for &id in &cuts.edges {
                let expected = if cuts.sharp_edges.contains(&id) {
                    Some(0)
                } else if cuts.smooth_edges.contains(&id) {
                    Some(1)
                } else {
                    None
                };
                assert_eq!(strokes.get(&hierarchy.slot(id)).copied(), expected);
            }
            assert!(model.routing_appearance.faces.iter().all(|&id|
                geometry.faces.iter().any(|vertex| vertex.face_id == hierarchy.slot(id))));
            let mut appearance = appearance::Cache::default();
            let state = hierarchy.update(&mut appearance, &key, &BTreeSet::new());
            let controls: Vec<_> = geometry.edges.iter().filter(|e| e.width == -2.).collect();
            assert_eq!(controls.len(), 1);
            assert_eq!(controls[0].interaction[1], control_slot);
            let markers: Vec<_> = geometry.markers.iter().filter(|marker| marker.edges.iter().any(|&slot|
                slot != 0 && state[slot as usize] & appearance::SELECTED != 0)).collect();
            assert_eq!(markers.len(), 2, "generated profile endpoints must not become handles");
            for (marker, point) in markers.iter().zip(model.routing_appearance.edge_controls[&edge].points) {
                let world = DVec3::from_array(marker.position.map(f64::from)) + geometry.origin;
                assert!(world.distance(point) < 1e-5);
            }
            let builds = cache.resident.builds;
            let cut_face = *cuts.faces.iter().next().unwrap();
            let cut_slot = hierarchy.slot(cut_face) as usize;
            let stock_face = *model.objects[&board].entities.iter()
                .find(|&&id| model.faces.contains_key(&id) && !cuts.faces.contains(&id)).unwrap();
            let stock_slot = hierarchy.slot(stock_face) as usize;
            let board_slot = hierarchy.slot(board) as usize;
            let vertex = geometry.faces.iter().find(|v| v.face_id as usize == cut_slot).unwrap();
            assert_ne!(vertex.color[..3], benchup_core::router::CUT_COLOR);

            key.outliner_hover = cuts.render_entities(&BTreeSet::from([edge]));
            key.solid_sidebar_hover = true;
            cache.prepare_resident(&key, &model, &faces, &entities, ui);
            assert_eq!(cache.resident.builds, builds, "profile hover must reuse the GPU buffers");
            assert!(cache.resident.overlay.is_none());
            let hierarchy = cache.resident.hierarchy.as_ref().unwrap();
            let state = hierarchy.update(&mut appearance, &key, &BTreeSet::new());
            assert_ne!(state[cut_slot] & appearance::OUTLINER, 0);
            assert_eq!(state[stock_slot] & appearance::OUTLINER, 0);
            assert_eq!(state[board_slot] & appearance::OUTLINER, 0);
            key.outliner_hover.clear();
            key.solid_sidebar_hover = false;
            let state = hierarchy.update(&mut appearance, &key, &BTreeSet::new());
            assert_eq!(state[cut_slot] & appearance::OUTLINER, 0);

            key.selected.clear();
            cache.prepare_resident(&key, &model, &faces, &entities, ui);
            key.selected.insert(board);
            cache.prepare_resident(&key, &model, &faces, &entities, ui);
            assert_eq!(cache.resident.builds, builds, "selection must reuse the GPU buffers");
            let state = cache.resident.hierarchy.as_ref().unwrap()
                .update(&mut appearance, &key, &BTreeSet::new());
            assert_eq!(state[control_slot as usize] & appearance::SELECTED, 0,
                "selecting the board must not reveal the source edge controls");
            assert!(!cache.resident.geometry.as_ref().unwrap().markers.iter().any(|marker|
                marker.edges.iter().any(|&slot| slot != 0 && state[slot as usize] & appearance::SELECTED != 0)));
        });
    }

    #[test]
    fn routed_loose_and_grouped_stock_show_only_editable_gpu_endpoints() {
        use std::collections::BTreeSet;
        for grouped in [false, true] {
            let mut stock: Model = serde_json::from_str(include_str!(
                "../../benchup-core/tests/fixtures/cove-split-box.json"
            ))
            .unwrap();
            if grouped {
                let group = stock
                    .make_object(&stock.root_entities(), false, "Routed box")
                    .unwrap();
                stock.edit_context = Some(group);
            }
            let selected = stock.selectable_entities();
            let evaluated = stock.evaluate_joinery();
            assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
            let filler = model(1024);
            let mut model = evaluated.model;
            model.edit_context = None;
            model.paste_entities(&filler, DVec3::splat(30.));
            model.edit_context = stock.edit_context;
            let mut faces = FaceCache::default();
            faces.update(&model);
            let mut entities = EntityCache::default();
            entities.update(&model);
            let mut key = key();
            key.edit_context = stock.edit_context;
            key.selected = model.routing_appearance.selection_entities(&selected);
            let ctx = egui::Context::default();
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                assert!(supported(&key, &model, &faces));
                let mut cache = SceneCache::default();
                cache.prepare_resident(&key, &model, &faces, &entities, ui);
                let geometry = cache.resident.geometry.as_ref().unwrap();
                let hierarchy = cache.resident.hierarchy.as_ref().unwrap();
                let mut appearance = appearance::Cache::default();
                let state = hierarchy.update(&mut appearance, &key, &BTreeSet::new());
                let visible = |marker: &&MarkerInstance, state: &[u32]| {
                    marker
                        .edges
                        .iter()
                        .any(|&slot| slot != 0 && state[slot as usize] & appearance::SELECTED != 0)
                };
                let handles: Vec<_> = geometry
                    .markers
                    .iter()
                    .filter(|m| visible(m, &state))
                    .collect();
                assert_eq!(handles.len(), stock.edges.len() * 2);
                for marker in handles {
                    let world = DVec3::from_array(marker.position.map(f64::from)) + geometry.origin;
                    assert!(
                        stock
                            .vertices
                            .values()
                            .any(|v| v.position.distance(world) < 1e-5),
                        "a generated cutter vertex must not become an editable handle: {world:?}"
                    );
                }
                let edge = *model
                    .routing_appearance
                    .stock_edge_controls
                    .keys()
                    .next()
                    .unwrap();
                key.selected = model
                    .routing_appearance
                    .selection_entities(&BTreeSet::from([edge]));
                let builds = cache.resident.builds;
                cache.prepare_resident(&key, &model, &faces, &entities, ui);
                assert_eq!(
                    cache.resident.builds, builds,
                    "selection must reuse GPU buffers"
                );
                let hierarchy = cache.resident.hierarchy.as_ref().unwrap();
                let state = hierarchy.update(&mut appearance, &key, &BTreeSet::new());
                let geometry = cache.resident.geometry.as_ref().unwrap();
                assert_eq!(
                    geometry
                        .markers
                        .iter()
                        .filter(|m| visible(m, &state))
                        .count(),
                    2
                );
            });
        }
    }

    #[test]
    fn assembly_stage_retains_design_edges_and_moves_only_nested_part_owners() {
        let mut model = model(2);
        let board = model.make_object(&[4, 5, 6, 7].into(), false, "Board").unwrap();
        let group = model.make_object(&[board].into(), false, "Group").unwrap();
        let mut faces = FaceCache::default();
        faces.update(&model);
        let mut entities = EntityCache::default();
        entities.update(&model);
        let mut cache = SceneCache::default();
        let key = key();
        let _ = egui::Context::default().run_test_ui(Default::default(), |ui| {
            cache.prepare_resident(&key, &model, &faces, &entities, ui);
            let geometry = cache.resident.geometry.clone().unwrap();
            assert_eq!(geometry.visible_edge_count, 6);
            let hierarchy = cache.resident.hierarchy.clone().unwrap();
            for angle in [0., 0.75] {
                let pose = AssemblyPose {
                    part: group,
                    transform: glam::DMat4::from_rotation_x(angle),
                    travel_bounds: model.bounds(),
                    hidden: false,
                };
                cache.assembly_pose = Some(pose);
                let references = cache.resident_reference_mesh(&key, &model);
                cache.paint_resident(&key, &model, &faces, &entities, ui, ui.max_rect(), references);
                assert_eq!(cache.resident_builds(), 1);
                let states = &cache.resident.appearance.values;
                let moving = |pair: [u32; 2]| states[pair[0] as usize] & appearance::MOVING != 0;
                assert_eq!(geometry.faces.iter().filter(|v| moving(v.interaction)).count(), 3);
                assert_eq!(geometry.edges.iter().filter(|e| moving(e.interaction)).count(), 3);
                let edge = geometry.edges.iter().find(|e| moving(e.interaction)).unwrap();
                let start = DVec3::from_array(edge.a.map(f64::from));
                let posed = pose.relative_to(geometry.origin).transform_point3(start) + geometry.origin;
                assert!(posed.distance(pose.transform.transform_point3(start + geometry.origin)) < 1e-9);
                assert_eq!(states[hierarchy.slot(group) as usize] & appearance::SELECTED, 0);
            }
        });
    }

    #[test]
    fn appearance_inherits_selection_hover_locks_and_nested_scopes() {
        use appearance::{ACTIVE, ERASING, HOVERED, LOCKED, OUTLINER, REMOVED, SELECTED};
        use std::collections::BTreeSet;
        let mut model = model(1024);
        let child = model
            .make_object(&BTreeSet::from([7]), false, "Child")
            .unwrap();
        let root = model
            .make_object(&BTreeSet::from([child]), false, "Root")
            .unwrap();
        // Grouping copies descendants and assigns their current entity IDs.
        let child = *model.objects[&root].entities.iter()
            .find(|id| model.objects.contains_key(id)).unwrap();
        model.locked.insert(child);
        let face = *model
            .faces
            .keys()
            .find(|id| model.entity_in_context(**id) == Some(root))
            .unwrap();
        let loose = *model
            .faces
            .keys()
            .find(|id| model.entity_in_context(**id) != Some(root))
            .unwrap();
        let mut entities = EntityCache::default();
        let mut faces = FaceCache::default();
        entities.update(&model);
        faces.update(&model);
        let hierarchy = appearance::Hierarchy::new(&model, &entities, &faces);
        let mut cache = appearance::Cache::default();
        let mut key = key();
        key.selected.insert(root);
        let flags = |values: &[u32], id| {
            let [owner, own] = hierarchy.pair(id);
            values[owner as usize] | values[own as usize]
        };
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(
            flags(&values, face) & (SELECTED | LOCKED | ACTIVE),
            SELECTED | LOCKED | ACTIVE
        );
        assert_eq!(flags(&values, loose) & SELECTED, 0);
        assert!(Arc::ptr_eq(
            &values,
            &hierarchy.update(&mut cache, &key, &Default::default())
        ));
        key.selected.clear();
        key.edit_context = Some(root);
        key.hover = Some(child);
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(flags(&values, face) & SELECTED, 0);
        assert_ne!(flags(&values, face) & HOVERED, 0);
        assert_eq!(flags(&values, loose) & ACTIVE, 0);
        key.hover = None;
        key.edit_context = Some(child);
        let base = geometry_key(&key);
        key.outliner_hover.insert(root);
        key.solid_sidebar_hover = true;
        assert!(geometry_key(&key) == base);
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(
            flags(&values, face) & (ACTIVE | OUTLINER),
            ACTIVE | OUTLINER
        );
        assert_eq!(flags(&values, face) & HOVERED, 0);
        key.edit_context = None;
        key.outliner_hover.clear();
        key.solid_sidebar_hover = false;
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(flags(&values, face) & (SELECTED | HOVERED | OUTLINER), 0);
        assert_ne!(flags(&values, loose) & ACTIVE, 0);
        // Checks targets a nested part without entering its parent's edit scope.
        key.review_hover.insert(child);
        key.outliner_hover.insert(child);
        key.design_checks = true;
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(flags(&values, face) & (SELECTED | HOVERED | OUTLINER), HOVERED | OUTLINER);
        assert_eq!(flags(&values, loose) & HOVERED, 0);
        key.design_checks = false;
        key.review_hover.clear();
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(flags(&values, face) & HOVERED, 0);
        key.hover = None;
        key.outliner_hover.clear();
        key.erasing.insert(root);
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_ne!(flags(&values, face) & ERASING, 0);
        assert_eq!(flags(&values, loose) & ERASING, 0);
        key.erasing.clear();
        let values = hierarchy.update(&mut cache, &key, &BTreeSet::from([face]));
        assert_eq!(flags(&values, face) & ERASING, 0);
        assert_ne!(flags(&values, face) & REMOVED, 0);
        let values = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(flags(&values, face) & (ERASING | REMOVED), 0);
    }

    #[test]
    fn agent_animation_and_selection_retain_large_scene_geometry() {
        let model = model(4096);
        let mut entities = EntityCache::default();
        let mut faces = FaceCache::default();
        entities.update(&model);
        faces.update(&model);
        let mut cache = SceneCache::default();
        let mut key = key();
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let mut geometry = None;
        let mut animation = agent_effects::State::default();
        for (now, mode) in [(5., Some(agent_effects::Mode::Looking)),
            (5.3, Some(agent_effects::Mode::Looking)),
            (5.6, Some(agent_effects::Mode::Preparing)), (6.1, None)] {
            key.selected = model.faces.keys().take(if now > 5. { 10 } else { 0 }).copied().collect();
            cache.agent_effects = animation.frame(now, mode.map(|mode| (mode, 5.)), model.bounds());
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let references = cache.resident_reference_mesh(&key, &model);
                cache.paint_resident(&key, &model, &faces, &entities, ui, rect, references);
            });
            output.textures_delta.clear();
            let current = cache.resident.geometry.as_ref().unwrap();
            if let Some(previous) = &geometry { assert!(Arc::ptr_eq(previous, current)); }
            geometry = Some(current.clone());
            assert_eq!(cache.resident_builds(), 1);
        }
    }

    #[test]
    fn agent_timestamps_update_appearance_without_rebuilding_geometry_and_restore_cleanly() {
        let model = model(1);
        let mut entities = EntityCache::default();
        let mut faces = FaceCache::default();
        entities.update(&model);
        faces.update(&model);
        let hierarchy = appearance::Hierarchy::new(&model, &entities, &faces);
        let mut cache = appearance::Cache::default();
        let key = key();
        let id = *model.faces.keys().next().unwrap();
        let slot = hierarchy.slot(id) as usize;
        let starts = Arc::new(BTreeMap::from([(id, 4095.5)]));
        let values = hierarchy.update_with_effects(&mut cache, &key, &Default::default(), &starts, None);
        assert_eq!(values[slot] & 128, 128);
        assert_eq!(values[slot] >> 8, 4_095_500);
        assert!(Arc::ptr_eq(&values,
            &hierarchy.update_with_effects(&mut cache, &key, &Default::default(), &starts, None)));
        let restored = hierarchy.update(&mut cache, &key, &Default::default());
        assert_eq!(restored[slot] & 128, 0);
        assert_eq!(restored[slot] >> 8, 0);
    }

    #[test]
    fn visibility_face_ids_address_interaction_states_even_with_hidden_faces() {
        let mut model = model(1024);
        model.hidden.insert(*model.faces.keys().next().unwrap());
        let mut faces = FaceCache::default();
        let mut entities = EntityCache::default();
        faces.update(&model);
        entities.update(&model);
        let ctx = egui::Context::default();
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            let geometry = Geometry::new(&key(), &model, &faces, &entities, ui);
            assert!(!geometry.faces.is_empty());
            assert!(
                geometry
                    .faces
                    .iter()
                    .all(|face| face.face_id == face.interaction[1])
            );
        });
    }

    #[test]
    fn glue_frame_edits_refresh_cached_and_retained_coordinates_without_retriangulating() {
        let mut source = model(1);
        let owner = source.make_object(&source.root_entities(), false, "Part").unwrap();
        let id = *source.faces.keys().next().unwrap();
        assert!(source.glue_face(id));
        let mut faces = FaceCache::default();
        faces.update(&source);
        let point = source.vertices[&source.faces[&id].vertices[1]].position;
        let initial = faces.get(id).glue.as_ref().unwrap().material.coordinates(point);
        let triangles = faces.get(id).triangles.as_ptr();
        let mut rotated = source.clone();
        rotated.objects.get_mut(&owner).unwrap().transform = Some(benchup_core::InstanceTransform {
            basis: glam::DMat3::from_rotation_z(std::f64::consts::FRAC_PI_2),
            ..Default::default()
        });
        assert_eq!(edited_geometry(&source, &rotated).unwrap(), std::collections::BTreeSet::from([id]));
        faces.update(&rotated);
        assert_eq!(faces.get(id).triangles.as_ptr(), triangles);
        assert_ne!(faces.get(id).glue.as_ref().unwrap().material.coordinates(point), initial);
        faces.update(&source);
        assert_eq!(faces.get(id).glue.as_ref().unwrap().material.coordinates(point), initial);
    }

    #[test]
    fn wood_glue_updates_only_the_coated_face_in_a_retained_scene() {
        let source = model(1024);
        let mut coated = source.clone();
        let id = *coated.faces.keys().next().unwrap();
        assert!(coated.glue_face(id));
        let dirty = edited_geometry(&source, &coated).unwrap();
        assert_eq!(dirty, std::collections::BTreeSet::from([id]));
        let mut faces = FaceCache::default();
        faces.update(&source);
        faces.update(&coated);
        let mut entities = EntityCache::default();
        entities.update(&coated);
        let ctx = egui::Context::default();
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            let hierarchy = appearance::Hierarchy::new(&coated, &entities, &faces);
            let mesh = Geometry::subset(&key(), &coated, &faces, &entities, ui, &hierarchy, Some(&dirty), None);
            assert_eq!(mesh.faces.len(), 3);
            assert!(mesh.materials.iter().all(|vertex| vertex.finish == [255, 255, 255, 0]));
            assert_eq!(mesh.materials.len(), 3);
        });
        faces.update(&source);
        assert!(faces.get(id).glue.is_none());
    }

    #[test]
    fn deletion_masks_reject_moves_material_changes_and_reparenting() {
        use std::collections::BTreeSet;
        let mut source = model(1024);
        let group = source
            .make_object(&source.selectable_entities(), false, "Assembly")
            .unwrap();
        source.edit_context = Some(group);
        let edge = *source.edges.keys().next().unwrap();
        let mut erased = source.clone();
        erased.erase(&BTreeSet::from([edge]));
        let removed = removed_geometry(&source, &erased).unwrap();
        assert!(removed.contains(&edge));
        assert!(removed.len() >= 2);
        assert!(removed_geometry(&source, &source).unwrap().is_empty());
        let mut changed = erased.clone();
        changed.vertices.values_mut().next().unwrap().position.z += 0.1;
        assert!(removed_geometry(&source, &changed).is_none());
        changed = erased;
        changed
            .face_colors
            .insert(*changed.faces.keys().next().unwrap(), [12, 34, 56]);
        assert!(removed_geometry(&source, &changed).is_none());
        changed = source.clone();
        changed
            .objects
            .get_mut(&group)
            .unwrap()
            .entities
            .remove(&edge);
        assert!(removed_geometry(&source, &changed).is_none());
    }

    #[test]
    fn shadow_projection_and_cache_invalidation() {
        let mut scene = key();
        scene.display.shadows = true;
        assert_eq!(shadows::validate(&scene, (DVec3::splat(-100.), DVec3::splat(100.))).unwrap(), 27);
    }

    #[test]
    fn unsupported_visibility_modes_keep_the_precision_renderer() {
        let mut model = model(1024);
        model.hidden.insert(4);
        let mut faces = FaceCache::default();
        faces.update(&model);
        let key = key();
        assert!(supported(&key, &model, &faces));
        for modify in [
            (|k: &mut SceneKey| k.display.x_ray = true) as fn(&mut SceneKey),
            |k| k.display.section_cuts = true,
            |k| k.display.hidden_geometry = true,
            |k| k.display.hidden_objects = true,
            |k| k.display.back_edges = true,
            |k| k.display.profiles = true,
            |k| k.display.grain_direction = true,
        ] {
            let mut changed = key.clone();
            modify(&mut changed);
            assert!(!supported(&changed, &model, &faces));
        }
        faces.max_edge_faces = 5;
        assert!(!supported(&key, &model, &faces));
    }

    #[test]
    fn capture_shares_geometry_with_independent_selection_and_rejects_stale_scenes() {
        let model = Arc::new(model(1024));
        let mut faces = FaceCache::default();
        faces.update(&model);
        let mut entities = EntityCache::default();
        entities.update(&model);
        let ctx = egui::Context::default();
        let mut cache = SceneCache::default();
        let mut key = key();
        key.selected.insert(*model.faces.keys().next().unwrap());
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let references = cache.resident_reference_mesh(&key, &model);
            cache.paint_resident(&key, &model, &faces, &entities, ui,
                Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.)), references);
        });
        output.textures_delta.clear();
        let original_appearance = cache.resident.appearance.values.clone();
        let mut display = key.display.clone();
        display.axes = false;
        display.grid = false;
        display.guides = false;
        let mut capture = cache.capture_resident(&display, model.clone(), key.model_revision).unwrap();
        assert!(capture.key.selected.is_empty());
        assert!(capture.key.edit_context.is_none());
        assert!(Arc::ptr_eq(cache.resident.geometry.as_ref().unwrap(),
            capture.cache.resident.geometry.as_ref().unwrap()));
        assert!(Arc::ptr_eq(cache.resident.hierarchy.as_ref().unwrap(),
            capture.cache.resident.hierarchy.as_ref().unwrap()));
        assert!(!Arc::ptr_eq(&cache.resident.states, &capture.cache.resident.states));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            capture.paint(ui, Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.)), &key.camera);
        });
        output.textures_delta.clear();
        assert_eq!(capture.cache.resident.builds, 0);
        assert_eq!(cache.resident.appearance.values, original_appearance);
        assert!(cache.capture_resident(&display, model.clone(), key.model_revision + 1).is_none());
        display.color_by_tag = !display.color_by_tag;
        assert!(cache.capture_resident(&display, model, key.model_revision).is_none());
    }

    #[test]
    fn standard_screenshot_views_retain_geometry_and_shadows_on_the_gpu() {
        let model = model(1024);
        let mut faces = FaceCache::default();
        faces.update(&model);
        let mut entities = EntityCache::default();
        entities.update(&model);
        let mut cache = SceneCache::default();
        let ctx = egui::Context::default();
        let mut key = key();
        key.display.shadows = true;
        for view in 0..8 {
            key.camera = crate::screenshots::view_camera(
                &model, &Camera::default(), view, [800, 600],
            );
            assert!(supported(&key, &model, &faces), "view {view}");
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                cache.prepare_resident(&key, &model, &faces, &entities, ui);
                let references = cache.resident_reference_mesh(&key, &model);
                cache.paint_resident(&key, &model, &faces, &entities, ui,
                    Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.)), references);
            });
            output.textures_delta.clear();
            assert_eq!(cache.resident_builds(), 1, "geometry rebuilt for view {view}");
            assert_eq!(cache.resident_shadow_builds(), 1, "sunlight rebuilt for view {view}");
        }
    }

    #[test]
    fn depth_range_preserves_projection_and_does_not_clip_scene_bounds() {
        let size = DVec2::new(1400., 900.);
        let camera = Camera::default();
        let bounds = (DVec3::splat(-2.), DVec3::splat(2.));
        let (near, far) = clip_planes(&camera, bounds);
        assert!(near > 0.005);
        let view = camera.view_with_clip_planes(size, near, far);
        for x in [-2., 2.] {
            for y in [-2., 2.] {
                for z in [-2., 2.] {
                    let p = DVec3::new(x, y, z);
                    let projected = view.project_depth(p).unwrap();
                    assert!((0. ..=1.).contains(&projected.z));
                    assert!(
                        projected
                            .truncate()
                            .distance(camera.project(p, size).unwrap())
                            < 1e-8
                    );
                }
            }
        }
        let inside = (camera.eye() - DVec3::ONE, camera.eye() + DVec3::ONE);
        assert_eq!(clip_planes(&camera, inside).0, 0.005);
    }

    #[test]
    fn resident_reference_mesh_keeps_the_volume_when_geometry_moves_away() {
        let volume = (DVec3::new(-0.128, -0.128, 0.), DVec3::new(0.128, 0.128, 0.256));
        let cache = SceneCache::default();
        for projection in [benchup_core::Projection::Perspective, benchup_core::Projection::Parallel] {
            let mut key = key();
            key.reference_bounds = Some(volume);
            key.camera.projection = projection;
            key.camera.fit(Some(volume), key.size);
            let mut model = model(1024);
            let offset = (key.camera.target - key.camera.eye()).normalize() * 10000.;
            for vertex in model.vertices.values_mut() {
                vertex.position += offset;
            }
            let references = cache.resident_reference_mesh(&key, &model);
            for x in [volume.0.x, volume.1.x] {
                for y in [volume.0.y, volume.1.y] {
                    for z in [volume.0.z, volume.1.z] {
                        let p = references.view.project_depth(DVec3::new(x, y, z)).unwrap();
                        assert!((0. ..=1.).contains(&p.z), "reference corner clipped in {projection:?}");
                    }
                }
            }
        }
    }
}
