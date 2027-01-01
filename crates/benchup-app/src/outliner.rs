use super::*;
use crate::theme::PartsTextColors;
use benchup_core::{MaterialId, StockMaterial, tr};
#[cfg(test)]
use benchup_core::FaceStyle;
use egui::{AtomExt as _, collapsing_header::CollapsingState};
use std::collections::BTreeMap;

const MATERIAL_SWATCH_SIZE: f32 = 12.;
// Rows in the parts tree repeat every 29 points, one of which separates highlights.
const PART_ROW_HEIGHT: f32 = 28.;
const PART_ROW_GAP: f32 = 1.;
const ROOT_GEOMETRY_SECTION: &str = "outliner_geometry/None";

#[derive(Clone, Copy)]
enum OutlinerRow<'a> {
    Entity(u64),
    RootGeometry(&'a [u64]),
}

#[derive(Clone, Copy)]
struct OutlinerRowAction {
    id: u64,
    additive: bool,
    range: bool,
}

enum OutlinerAction {
    Row(OutlinerRowAction),
    RootGeometry(Vec<u64>),
}

#[derive(Clone, Copy)]
enum OutlinerMenuTarget {
    Entity(u64),
    RootGeometry,
}

struct OutlinerDrag {
    ids: BTreeSet<u64>,
}

struct OutlinerDrop {
    ids: BTreeSet<u64>,
    target: OutlinerDropTarget,
}

enum OutlinerDropTarget {
    Hierarchy {
        parent: Option<u64>,
        before: Option<u64>,
    },
    Material(Option<(Option<MaterialId>, StockMaterial)>),
    Tag(Option<u64>),
}

#[derive(Clone, Copy)]
struct OutlinerDragHover {
    id: u64,
    since: f64,
    frame: u64,
}

struct Outliner<'a> {
    model: &'a Model,
    stock: &'a stock_settings::Settings,
    paint: &'a std::collections::BTreeMap<u64, OutlinerPaint>,
    materials: &'a BTreeMap<u64, PartMaterial>,
    part_counts: &'a BTreeMap<u64, usize>,
    measurements: &'a mut BTreeMap<u64, Option<PartSize>>,
    units: benchup_core::UnitSettings,
    grouping: PartsGrouping,
    assign_on_drop: bool,
    show_geometry: bool,
    filtered_objects: Option<&'a BTreeSet<u64>>,
    selected: &'a BTreeSet<u64>,
    constraints: Option<&'a mut parametric::Relationships>,
    reveal: Option<u64>,
    entities: &'a renderer::EntityCache,
    action: Option<OutlinerAction>,
    hover: Option<u64>,
    context_menu: Option<(OutlinerMenuTarget, egui::Response)>,
    drop: Option<OutlinerDrop>,
    drop_hover: Option<u64>,
    drag_hover: Option<OutlinerDragHover>,
}

// Hierarchy summaries depend on the document, not selection, camera, scroll
// position or disclosure state. Reuse them while interacting with the scene.
#[derive(Default)]
pub(in crate::app) struct OutlinerCache {
    source: Option<std::sync::Arc<Model>>,
    pub(in crate::app) entities: renderer::EntityCache,
    revision: Option<u64>,
    roots: BTreeSet<u64>,
    paint: std::collections::BTreeMap<u64, OutlinerPaint>,
    materials: BTreeMap<u64, PartMaterial>,
    part_counts: BTreeMap<u64, usize>,
    total_parts: std::cell::Cell<Option<(u64, usize)>>,
    measurements_revision: Option<u64>,
    measurements: BTreeMap<u64, Option<PartSize>>,
    matching_parts_revision: Option<u64>,
    matching_parts: BTreeMap<u64, std::sync::Arc<[u64]>>,
    query: String,
    filtered_objects: Option<BTreeSet<u64>>,
    #[cfg(test)]
    summary_builds: usize,
}

// Empty tree nodes stay compact; whole empty panels use EmptyState.
fn empty_outliner_label(ui: &mut egui::Ui, icon: &str, label: &str) {
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(18., 18.), Sense::hover());
                let muted = PartsTextColors::for_ui(ui).muted;
                icons::line_icon(ui.painter(), rect.center(), icon, muted);
                ui.text_label(RichText::new(label).color(muted));
            });
        });
}

impl OutlinerCache {
    fn update_shared(&mut self, model: std::sync::Arc<Model>, revision: u64, query: &str) {
        if self.revision == Some(revision) || self.source.is_none() {
            self.update(&model, revision, query);
            self.source = Some(model);
            return;
        }
        let before = self.source.as_ref().unwrap();
        let mut changed = renderer::changed_ids(
            before.edges.iter().map(|(&id, v)| (id, v)),
            model.edges.iter().map(|(&id, v)| (id, v)),
        );
        changed.extend(renderer::changed_ids(
            before.faces.iter().map(|(&id, v)| (id, v)),
            model.faces.iter().map(|(&id, v)| (id, v)),
        ));
        changed.extend(renderer::changed_ids(
            before.objects.iter().map(|(&id, v)| (id, v)),
            model.objects.iter().map(|(&id, v)| (id, v)),
        ));
        changed.extend(renderer::changed_ids(
            before.dimensions.iter().map(|(&id, v)| (id, v)),
            model.dimensions.iter().map(|(&id, v)| (id, v)),
        ));
        changed.extend(renderer::changed_ids(
            before.texts.iter().map(|(&id, v)| (id, v)),
            model.texts.iter().map(|(&id, v)| (id, v)),
        ));
        changed.extend(renderer::changed_ids(
            before.guides.iter().map(|(&id, v)| (id, v)),
            model.guides.iter().map(|(&id, v)| (id, v)),
        ));
        for (&id, old) in &before.objects {
            if let Some(new) = model.objects.get(&id) {
                changed.extend(old.entities.symmetric_difference(&new.entities));
            } else {
                changed.extend(&old.entities);
            }
        }
        for object in model
            .objects
            .values()
            .filter(|object| !before.objects.contains_key(&object.id))
        {
            changed.extend(&object.entities);
        }
        self.roots
            .retain(|id| model.contains_entity(id) && self.entities.parent(*id).is_none());
        self.roots.extend(
            changed
                .iter()
                .filter(|id| model.contains_entity(id) && self.entities.parent(**id).is_none()),
        );
        self.materials = outliner_materials(&model, &self.roots);
        self.part_counts = nested_part_counts(&model, &self.roots);
        changed.extend(renderer::changed_ids(
            before.face_colors.iter().map(|(&id, v)| (id, v)),
            model.face_colors.iter().map(|(&id, v)| (id, v)),
        ));
        let mut dirty = BTreeSet::new();
        for id in changed {
            if model.objects.contains_key(&id) {
                dirty.insert(id);
            }
            let mut parent = self.entities.parent(id);
            while let Some(id) = parent {
                dirty.insert(id);
                parent = self.entities.parent(id);
            }
            let mut parent = before.parent(id);
            while let Some(id) = parent {
                dirty.insert(id);
                parent = before.parent(id);
            }
        }
        self.paint.retain(|id, _| model.objects.contains_key(id));
        fn visit(
            model: &Model,
            id: u64,
            dirty: &mut BTreeSet<u64>,
            paint: &mut std::collections::BTreeMap<u64, OutlinerPaint>,
        ) -> OutlinerPaint {
            if let Some(object) = model.objects.get(&id) {
                if !dirty.remove(&id) {
                    return paint.get(&id).copied().unwrap_or(OutlinerPaint::Empty);
                }
                let value = object
                    .entities
                    .iter()
                    .fold(OutlinerPaint::Empty, |value, id| {
                        value.merge(visit(model, *id, dirty, paint))
                    });
                paint.insert(id, value);
                value
            } else if model.faces.contains_key(&id) {
                model
                    .face_colors
                    .get(&id)
                    .copied()
                    .map(OutlinerPaint::Color)
                    .unwrap_or(OutlinerPaint::Unpainted)
            } else {
                OutlinerPaint::Empty
            }
        }
        for id in &self.roots {
            visit(&model, *id, &mut dirty, &mut self.paint);
        }
        self.revision = Some(revision);
        self.query = query.to_owned();
        self.filtered_objects = matching_outliner_objects(&model, query);
        self.source = Some(model);
        #[cfg(test)]
        {
            self.summary_builds += 1;
        }
    }
    fn update(&mut self, model: &Model, revision: u64, query: &str) {
        let changed = self.revision != Some(revision);
        if changed {
            self.roots = model.root_entities();
            self.materials = outliner_materials(model, &self.roots);
            self.part_counts = nested_part_counts(model, &self.roots);
            self.paint = outliner_paint(model, &self.roots);
            self.revision = Some(revision);
            #[cfg(test)]
            {
                self.summary_builds += 1;
            }
        }
        if changed || self.query != query {
            self.query = query.to_owned();
            self.filtered_objects = matching_outliner_objects(model, query);
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::app) struct PartSize {
    pub bounds: (DVec3, DVec3),
    pub basis: glam::DMat3,
    pub order: [usize; 3],
}

impl PartSize {
    pub(in crate::app) fn measure(model: &Model, id: u64) -> Option<Self> {
        let basis = part_basis(&model.objects[&id]);
        let bounds = model.selection_bounds_in_basis(&BTreeSet::from([id]), basis)?;
        let size = bounds.1 - bounds.0;
        let mut order = [0, 1, 2];
        order.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
        Some(Self {
            bounds,
            basis,
            order,
        })
    }

    pub fn lengths(self) -> [f64; 3] {
        let extents = self.bounds.1 - self.bounds.0;
        self.order.map(|axis| extents[axis])
    }
}

fn part_basis(object: &benchup_core::Object) -> glam::DMat3 {
    let frame = object.transform.unwrap_or_default().basis;
    let basis = glam::DMat3::from_cols(
        frame.x_axis.normalize(),
        frame.y_axis.normalize(),
        frame.z_axis.normalize(),
    );
    if basis.inverse().is_finite() {
        basis
    } else {
        glam::DMat3::IDENTITY
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct PartGeometry {
    vertices: Vec<[i64; 3]>,
    edges: Vec<[u64; 2]>,
    faces: Vec<(Vec<u64>, Vec<Vec<u64>>)>,
}

impl PartGeometry {
    fn of(model: &Model, object: &benchup_core::Object) -> Option<Self> {
        let edges: Vec<_> = object
            .entities
            .iter()
            .filter_map(|id| model.edges.get(id))
            .collect();
        let faces: Vec<_> = object
            .entities
            .iter()
            .filter_map(|id| model.faces.get(id))
            .collect();
        let ids: BTreeSet<_> = edges
            .iter()
            .flat_map(|edge| [edge.a, edge.b])
            .chain(faces.iter().flat_map(|face| {
                face.vertices
                    .iter()
                    .chain(face.holes.iter().flatten())
                    .copied()
            }))
            .collect();
        let inverse = part_basis(object).inverse();
        let anchor = model.vertices[ids.first()?].position;
        let points: Vec<_> = ids
            .iter()
            .map(|id| inverse * (model.vertices[id].position - anchor))
            .collect();
        let origin = points
            .iter()
            .copied()
            .fold(DVec3::splat(f64::INFINITY), DVec3::min);

        // Quantize at the model's geometric tolerance (10⁻⁷ m) so rotating a
        // part and transforming it back into its own frame preserves its key.
        let mut points: Vec<_> = ids
            .into_iter()
            .zip(points)
            .map(|(id, point)| {
                (
                    (point - origin)
                        .to_array()
                        .map(|axis| (axis * 1e7).round() as i64),
                    id,
                )
            })
            .collect();
        points.sort_unstable();
        let index: BTreeMap<_, _> = points
            .iter()
            .enumerate()
            .map(|(index, &(_, id))| (id, index as u64))
            .collect();
        let vertices = points.into_iter().map(|(point, _)| point).collect();
        let mut edges: Vec<_> = edges
            .into_iter()
            .map(|edge| {
                let mut pair = [index[&edge.a], index[&edge.b]];
                pair.sort_unstable();
                pair
            })
            .collect();
        edges.sort_unstable();
        let ring = |ids: &[u64]| {
            benchup_core::faces::canonical_ring(&ids.iter().map(|id| index[id]).collect::<Vec<_>>())
        };
        let mut faces: Vec<_> = faces
            .into_iter()
            .map(|face| {
                let mut holes: Vec<_> = face.holes.iter().map(|hole| ring(hole)).collect();
                holes.sort_unstable();
                (ring(&face.vertices), holes)
            })
            .collect();
        faces.sort_unstable();
        Some(Self {
            vertices,
            edges,
            faces,
        })
    }
}

impl OutlinerCache {
    pub(in crate::app) fn identical_part_count(
        &mut self,
        model: &Model,
        revision: u64,
        id: u64,
    ) -> usize {
        self.identical_parts(model, revision, id).len()
    }

    pub(in crate::app) fn identical_parts(
        &mut self,
        model: &Model,
        revision: u64,
        id: u64,
    ) -> &[u64] {
        if self.matching_parts_revision != Some(revision) {
            let mut matches = BTreeMap::<_, Vec<_>>::new();
            for object in model
                .objects
                .values()
                .filter(|object| !has_nested_parts(model, object))
            {
                if let Some(geometry) = PartGeometry::of(model, object) {
                    matches.entry(geometry).or_default().push(object.id);
                }
            }
            self.matching_parts = matches
                .into_values()
                .filter(|ids| ids.len() > 1)
                .flat_map(|ids| {
                    let group: std::sync::Arc<[u64]> = ids.as_slice().into();
                    ids.into_iter().map(move |id| (id, group.clone()))
                })
                .collect();
            self.matching_parts_revision = Some(revision);
        }
        self.matching_parts.get(&id).map_or(&[], |group| group.as_ref())
    }

    fn measurements_for_revision(&mut self, revision: u64) -> &mut BTreeMap<u64, Option<PartSize>> {
        if self.measurements_revision != Some(revision) {
            self.measurements.clear();
            self.measurements_revision = Some(revision);
        }
        &mut self.measurements
    }

    pub(in crate::app) fn part_size(
        &mut self,
        model: &Model,
        revision: u64,
        id: u64,
    ) -> Option<PartSize> {
        *self
            .measurements_for_revision(revision)
            .entry(id)
            .or_insert_with(|| PartSize::measure(model, id))
    }
}

pub(in crate::app) fn format_part_size(
    lengths: [f64; 3],
    units: benchup_core::UnitSettings,
) -> String {
    lengths
        .map(|length| units.format_length(length))
        .join(" × ")
}

fn format_compact_length(length: f64, mut units: benchup_core::UnitSettings) -> String {
    // Keep each value compact and unambiguous without unit markers.
    units.length_format = benchup_core::LengthFormat::Decimal;
    let precision = units.precision.length.unwrap_or(1).min(1);
    let magnitude = length.abs() / units.length.factor();
    // Preserve compact rows unless rounding would turn actual stock into
    // zero thickness. Use extra places only for the affected dimension.
    units.precision.length = Some(if magnitude > 0. && magnitude <= 0.5 * 0.1_f64.powi(precision.into()) {
        if magnitude < 0.0005 { 6 } else { 3 }
    } else {
        precision
    });
    let formatted = units.format_length(length);
    let value = formatted
        .strip_suffix(units.length.symbol())
        .unwrap_or(&formatted)
        .trim_end();
    if value.contains('.') {
        value.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        value.to_owned()
    }
}

pub(in crate::app) fn format_row_size(lengths: [f64; 3], units: benchup_core::UnitSettings) -> String {
    lengths
        .map(|length| format_compact_length(length, units))
        .join(" × ")
}

fn geometry_length(model: &Model, id: u64) -> Option<(f64, &'static str)> {
    let (length, label) = if let Some(edge) = model.edges.get(&id) {
        (model.edge_length(edge), tr!("app.length"))
    } else if let Some(face) = model.faces.get(&id) {
        let perimeter = std::iter::once(&face.vertices)
            .chain(&face.holes)
            .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
            .map(|(a, b)| {
                model.vertices[a]
                    .position
                    .distance(model.vertices[b].position)
            })
            .sum();
        (perimeter, tr!("app.perimeter"))
    } else {
        let dimension = model.dimensions.get(&id)?;
        if dimension.vertex.is_some() {
            return None;
        }
        (dimension.length(model), tr!("app.length"))
    };
    length.is_finite().then_some((length, label))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PartMaterial {
    None,
    Mixed,
    Assigned(
        Option<benchup_core::MaterialId>,
        benchup_core::StockMaterial,
    ),
}

impl PartMaterial {
    fn label(&self) -> &str {
        match self {
            Self::None => tr!("app.unassigned"),
            Self::Mixed => tr!("app.mixed"),
            Self::Assigned(_, material) => &material.name,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PartShape {
    Assembly,
    Panel,
    Board,
    Post,
    Other,
}

impl PartShape {
    fn label(self) -> &'static str {
        match self {
            Self::Assembly => tr!("design.parts_assemblies"),
            Self::Panel => tr!("design.parts_panels"),
            Self::Board => tr!("design.parts_boards"),
            Self::Post => tr!("design.parts_posts"),
            Self::Other => tr!("design.parts_other_shapes"),
        }
    }

    fn classify(size: Option<PartSize>) -> Self {
        let Some([length, width, thickness]) = size.map(PartSize::lengths) else {
            return Self::Other;
        };
        if width <= 1e-7 {
            Self::Other
        } else if thickness <= 1e-7 || width * 4. >= length && thickness * 3. <= width {
            Self::Panel
        } else if length >= width * 2. {
            if thickness >= width * 0.8 {
                Self::Post
            } else {
                Self::Board
            }
        } else {
            Self::Other
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::app) enum PartsGrouping {
    #[default]
    Shape,
    Materials,
    Tags,
}

impl PartsGrouping {
    pub(super) const ALL: [Self; 3] = [Self::Shape, Self::Materials, Self::Tags];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Shape => tr!("design.shape"),
            Self::Materials => tr!("sidebar.materials"),
            Self::Tags => tr!("sidebar.tags"),
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum PartGroup {
    Shape(PartShape),
    Material(StockMaterial, Option<MaterialId>),
    Tag(String, u64),
    Untagged,
    Mixed,
    Unassigned,
}

impl PartGroup {
    fn count(&self, ids: &[u64], part_counts: &BTreeMap<u64, usize>) -> usize {
        match self {
            Self::Shape(PartShape::Assembly) => ids.len(),
            _ => ids.iter().map(|id| part_counts[id]).sum(),
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::Shape(shape) => shape.label(),
            Self::Material(stock, _) => &stock.name,
            Self::Tag(name, _) => name,
            Self::Untagged => tr!("outliner.untagged"),
            Self::Mixed => tr!("design.parts_mixed_materials"),
            Self::Unassigned => tr!("app.unassigned"),
        }
    }

    fn geometry_key(&self, parent: Option<u64>, ids: &[u64]) -> String {
        format!("{}/geometry", self.section_key(parent, ids))
    }

    fn section_key(&self, parent: Option<u64>, parts: &[u64]) -> String {
        let parent = parent.map_or_else(|| "root".to_owned(), |id| id.to_string());
        let category = match self {
            Self::Shape(PartShape::Assembly) => "shape/assembly",
            Self::Shape(PartShape::Panel) => "shape/panel",
            Self::Shape(PartShape::Board) => "shape/board",
            Self::Shape(PartShape::Post) => "shape/post",
            Self::Shape(PartShape::Other) => "shape/other",
            Self::Tag(_, id) => return format!("outliner_group/{parent}/tag/{id}"),
            Self::Untagged => "tag/untagged",
            Self::Mixed => "material/mixed",
            Self::Unassigned => "material/unassigned",
            Self::Material(_, material) => {
                return if let Some(id) = material {
                    format!("outliner_group/{parent}/material/{id}")
                } else {
                    // Inline stock from older documents has no material ID.
                    let first = parts.iter().min().unwrap();
                    format!("outliner_group/{parent}/inline_material/{first}")
                };
            }
        };
        format!("outliner_group/{parent}/{category}")
    }
}

fn show_group_headings(grouping: PartsGrouping, parent: Option<u64>, group_count: usize) -> bool {
    grouping != PartsGrouping::Shape || parent.is_none() || group_count > 1
}

/// All rows here are siblings. Resolve their common inherited tag once.
fn tag_groups(
    model: &Model,
    parent: Option<u64>,
    ids: impl IntoIterator<Item = u64>,
) -> BTreeMap<PartGroup, Vec<u64>> {
    if model.entity_tags.is_empty() {
        let ids: Vec<_> = ids.into_iter().collect();
        return if ids.is_empty() {
            BTreeMap::new()
        } else {
            BTreeMap::from([(PartGroup::Untagged, ids)])
        };
    }
    let inherited = parent
        .and_then(|id| model.inherited_tag(id))
        .map(|tag| tag.id);
    let mut by_id = BTreeMap::<_, Vec<_>>::new();
    for id in ids {
        let tag = model.entity_tags.get(&id).copied().or(inherited);
        by_id.entry(tag).or_default().push(id);
    }
    by_id
        .into_iter()
        .map(|(tag, ids)| {
            let group = tag
                .and_then(|id| model.tags.get(&id))
                .map_or(PartGroup::Untagged, |tag| {
                    PartGroup::Tag(tag.name.clone(), tag.id)
                });
            (group, ids)
        })
        .collect()
}

fn part_groups(
    model: &Model,
    ids: &BTreeSet<u64>,
    parent: Option<u64>,
    grouping: PartsGrouping,
    materials: &BTreeMap<u64, PartMaterial>,
    measurements: &mut BTreeMap<u64, Option<PartSize>>,
    visible: Option<&BTreeSet<u64>>,
) -> BTreeMap<PartGroup, Vec<u64>> {
    let objects = model
        .ordered_objects(ids)
        .into_iter()
        .filter(|id| visible.is_none_or(|visible| visible.contains(id)));
    if grouping == PartsGrouping::Tags {
        return tag_groups(model, parent, objects);
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for id in objects {
        let group = if grouping == PartsGrouping::Materials {
            match materials.get(&id) {
                Some(PartMaterial::Assigned(id, stock)) => PartGroup::Material(stock.clone(), *id),
                Some(PartMaterial::Mixed) => PartGroup::Mixed,
                _ => PartGroup::Unassigned,
            }
        } else {
            let shape = if has_nested_parts(model, &model.objects[&id]) {
                PartShape::Assembly
            } else {
                let size = *measurements
                    .entry(id)
                    .or_insert_with(|| PartSize::measure(model, id));
                PartShape::classify(size)
            };
            PartGroup::Shape(shape)
        };
        groups.entry(group).or_default().push(id);
    }
    groups
}

// An assembly contributes its leaf parts once, regardless of nesting depth.
fn nested_part_counts(model: &Model, roots: &BTreeSet<u64>) -> BTreeMap<u64, usize> {
    fn visit(model: &Model, id: u64, counts: &mut BTreeMap<u64, usize>) -> usize {
        let Some(part) = model.objects.get(&id) else {
            return 0;
        };
        let count = part
            .entities
            .iter()
            .map(|&child| visit(model, child, counts))
            .sum::<usize>()
            .max(1);
        counts.insert(id, count);
        count
    }

    let mut counts = BTreeMap::new();
    for &root in roots {
        visit(model, root, &mut counts);
    }
    counts
}

fn has_nested_parts(model: &Model, object: &benchup_core::Object) -> bool {
    object
        .entities
        .iter()
        .any(|id| model.objects.contains_key(id))
}

pub(in crate::app) fn part_shape_label(
    model: &Model,
    object: &benchup_core::Object,
    size: Option<PartSize>,
) -> &'static str {
    if has_nested_parts(model, object) {
        PartShape::Assembly.label()
    } else {
        PartShape::classify(size).label()
    }
}

// A child inherits the nearest stock assignment. An assembly summarizes the
// materials in its geometry and children, including hidden descendants.
fn outliner_materials(model: &Model, roots: &BTreeSet<u64>) -> BTreeMap<u64, PartMaterial> {
    type Assignment<'a> = (
        Option<benchup_core::MaterialId>,
        &'a benchup_core::StockMaterial,
    );

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Material<'a> {
        Uniform(Option<Assignment<'a>>),
        Mixed,
    }

    fn visit<'a>(
        model: &'a Model,
        id: u64,
        inherited: Option<Assignment<'a>>,
        summaries: &mut BTreeMap<u64, PartMaterial>,
    ) -> Material<'a> {
        let object = &model.objects[&id];
        let assigned = model
            .object_stock_material(object)
            .map(|material| (object.stock_material_id, material))
            .or(inherited);
        let own = Material::Uniform(assigned);
        let children = object
            .entities
            .iter()
            .filter(|&id| model.objects.contains_key(id));
        let own_geometry = object
            .entities
            .iter()
            .any(|id| model.edges.contains_key(id) || model.faces.contains_key(id));
        let summary = own_geometry
            .then_some(own)
            .into_iter()
            .chain(children.map(|&id| visit(model, id, assigned, summaries)))
            .reduce(|a, b| if a == b { a } else { Material::Mixed })
            .unwrap_or(own);
        summaries.insert(
            id,
            match summary {
                Material::Uniform(Some((id, material))) => {
                    PartMaterial::Assigned(id, material.clone())
                }
                Material::Uniform(None) => PartMaterial::None,
                Material::Mixed => PartMaterial::Mixed,
            },
        );
        summary
    }

    if model
        .objects
        .values()
        .all(|object| model.object_stock_material(object).is_none())
    {
        return model
            .objects
            .keys()
            .map(|&id| (id, PartMaterial::None))
            .collect();
    }
    let mut summaries = BTreeMap::new();
    for &id in roots.iter().filter(|&id| model.objects.contains_key(id)) {
        visit(model, id, None, &mut summaries);
    }
    summaries
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutlinerPaint {
    Empty,
    Unpainted,
    Color([u8; 3]),
    Mixed,
}

impl OutlinerPaint {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, paint) | (paint, Self::Empty) => paint,
            (a, b) if a == b => a,
            _ => Self::Mixed,
        }
    }
}

// Aggregate the hierarchy once, including collapsed and hidden descendants.
// Derive colors from document materials so face edits and undo cannot leave a
// stale group color, and avoid rescanning every descendant for each visible row.
fn outliner_paint(
    model: &Model,
    roots: &BTreeSet<u64>,
) -> std::collections::BTreeMap<u64, OutlinerPaint> {
    fn visit(
        model: &Model,
        id: u64,
        colors: &mut std::collections::BTreeMap<u64, OutlinerPaint>,
    ) -> OutlinerPaint {
        if let Some(object) = model.objects.get(&id) {
            let paint = object
                .entities
                .iter()
                .fold(OutlinerPaint::Empty, |paint, id| {
                    paint.merge(visit(model, *id, colors))
                });
            colors.insert(id, paint);
            paint
        } else if model.faces.contains_key(&id) {
            model
                .face_colors
                .get(&id)
                .copied()
                .map(OutlinerPaint::Color)
                .unwrap_or(OutlinerPaint::Unpainted)
        } else {
            OutlinerPaint::Empty
        }
    }
    let mut colors = std::collections::BTreeMap::new();
    for id in model.objects.keys().filter(|id| roots.contains(id)) {
        visit(model, *id, &mut colors);
    }
    colors
}

// Include ancestors so a match remains reachable even inside collapsed objects.
// Filtering never changes the remembered disclosure states.
fn matching_outliner_objects(model: &Model, query: &str) -> Option<BTreeSet<u64>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let mut visible = BTreeSet::new();
    for object in model.objects.values() {
        if !super::matches_part(&object.name, Some(object.id), &query) {
            continue;
        }
        let mut current = Some(object.id);
        while let Some(id) = current {
            if !visible.insert(id) {
                break;
            }
            current = model.parent(id);
        }
    }
    Some(visible)
}

fn has_outliner_children(model: &Model, id: u64, show_geometry: bool) -> bool {
    model.objects.get(&id).is_some_and(|object| {
        if show_geometry {
            !object.entities.is_empty()
        } else {
            object.entities.iter().any(|id| model.objects.contains_key(id))
        }
    })
}

impl Outliner<'_> {
    fn geometry_selected(&self, ids: &[u64]) -> bool {
        // Both iterators are in ID order, so a selected mesh needs only one pass.
        let mut selection = self.selected.iter();
        ids.len() <= self.selected.len()
            && ids
                .iter()
                .all(|id| selection.find(|&selected| selected >= id) == Some(id))
    }

    fn row(&mut self, ui: &mut egui::Ui, row: OutlinerRow<'_>, right_edge: f32) -> egui::Response {
        let (id, geometry_count, selected) = match row {
            OutlinerRow::Entity(id) => (Some(id), None, self.selected.contains(&id)),
            OutlinerRow::RootGeometry(ids) => (None, Some(ids.len()), self.geometry_selected(ids)),
        };
        let state = id.map(|id| self.entities.get(id));
        let hidden = state.is_some_and(|state| state.hidden);
        let locked = state.is_some_and(|state| state.locked);
        let object = id.and_then(|id| self.model.objects.get(&id));
        let paint = id
            .and_then(|id| {
                self.paint.get(&id).copied().or_else(|| {
                    self.model
                        .face_colors
                        .get(&id)
                        .copied()
                        .map(OutlinerPaint::Color)
                })
            })
            .unwrap_or(OutlinerPaint::Empty);
        let (kind, icon, mut label) = if let Some(id) = id {
            let (kind, icon) = if let Some(object) = object {
                match object.kind {
                    ObjectKind::Group => (tr!("outliner.group"), "group"),
                    ObjectKind::Component { .. } => (tr!("outliner.component"), "component"),
                }
            } else if self.model.edges.contains_key(&id) {
                (tr!("outliner.edge"), "edge")
            } else if self.model.faces.contains_key(&id) {
                (tr!("outliner.face"), "face")
            } else if self.model.texts.contains_key(&id) {
                (tr!("outliner.text"), "text")
            } else if self
                .model
                .dimensions
                .get(&id)
                .is_some_and(|d| d.vertex.is_some())
            {
                (tr!("outliner.angle_dimension"), "dimension")
            } else {
                (tr!("outliner.dimension"), "dimension")
            };
            let label = object
                .map(|object| object.name.trim())
                .or_else(|| {
                    self.model
                        .texts
                        .get(&id)
                        .map(|text| text.text.lines().next().unwrap_or(tr!("outliner.text")))
                })
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| tr!("outliner.entity_number", id = id));
            (kind, icon, label)
        } else {
            (
                tr!("outliner.group"),
                "geometry",
                tr!("project_files.geometry").to_owned(),
            )
        };
        if locked {
            label.push_str(tr!("outliner.locked"));
        }
        if id.is_some() && self.model.edit_context == id {
            label.push_str(tr!("outliner.editing"));
        }
        let colors = Palette::for_ui(ui);
        let text_colors = PartsTextColors::for_ui(ui);
        let hidden_color = text_colors.muted.gamma_multiply(0.5);
        let text = RichText::new(&label).color(if hidden { hidden_color } else { colors.ink });
        let paint_color = match paint {
            OutlinerPaint::Color([r, g, b]) if self.grouping != PartsGrouping::Tags => Some(Color32::from_rgb(r, g, b)),
            _ => None,
        };
        let material = id
            .and_then(|id| self.materials.get(&id))
            .unwrap_or(&PartMaterial::None);
        let stock = match material {
            PartMaterial::Assigned(id, stock) => Some((*id, stock)),
            PartMaterial::Mixed => object.and_then(|object| {
                Some((
                    object.stock_material_id,
                    self.model.object_stock_material(object)?,
                ))
            }),
            PartMaterial::None => None,
        };
        let swatch = stock.map(|(id, stock)| self.stock.wood_color(id, stock));
        let is_component = icon == "component";
        let icon = if icon == "group" && paint_color.is_some() {
            "group_filled"
        } else {
            icon
        };
        let icon_size = egui::vec2(14., 18.);
        let icon = egui::Atom::paint(icon_size, move |ui, args| {
            if let Some(color) = swatch {
                let left = egui::pos2(args.rect.left(), args.rect.center().y - 6.);
                let rect = Rect::from_min_size(left, Vec2::splat(12.));
                let (color, edge) = if hidden {
                    (color.gamma_multiply(0.5), hidden_color)
                } else {
                    let edge = if ui.visuals().dark_mode {
                        Color32::from_white_alpha(40)
                    } else {
                        Color32::from_black_alpha(32)
                    };
                    (color, edge)
                };
                ui.painter().rect(
                    rect,
                    3,
                    color,
                    Stroke::new(1., edge),
                    egui::StrokeKind::Inside,
                );
                return;
            }
            let outline = if hidden {
                hidden_color
            } else {
                args.fallback_text_color
            };
            let color = paint_color
                .map(|color| {
                    if hidden {
                        color.gamma_multiply(0.5)
                    } else {
                        color
                    }
                })
                .unwrap_or(outline);
            if icon == "face" && paint_color.is_some() {
                icons::face_icon(ui.painter(), args.rect.center(), color, outline);
            } else {
                icons::line_icon(ui.painter(), args.rect.center(), icon, color);
                if icon == "group_filled" {
                    icons::line_icon(ui.painter(), args.rect.center(), "group", outline);
                }
            }
        });
        let details = id.filter(|_| object.is_some()).map(|id| {
            let size = self
                .measurements
                .entry(id)
                .or_insert_with(|| PartSize::measure(self.model, id));
            // Keep transient measurements out of the committed stock cache.
            let preview = self.constraints.as_deref_mut().and_then(|v| v.variable_size(id));
            (preview.or(*size).map(|size| size.lengths()), material.label().to_owned())
        });
        let geometry_measurement = if object.is_none() {
            id.and_then(|id| geometry_length(self.model, id))
        } else {
            None
        };
        let measurement = if let Some(count) = geometry_count {
            Some(count.to_string())
        } else if let Some((size, _)) = &details {
            size.map(|lengths| format_row_size(lengths, self.units))
        } else {
            geometry_measurement.map(|(length, _)| format_compact_length(length, self.units))
        };
        let sense = if object.is_some() && !locked {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        // Keep the drag source ID stable while the hierarchy changes.
        let row_id = match row {
            OutlinerRow::Entity(id) => ui.make_persistent_id(("outliner_entity_row", id)),
            OutlinerRow::RootGeometry(_) => ui.make_persistent_id("outliner_root_geometry_row"),
        };
        let is_group = object.is_some() || geometry_count.is_some();
        let response = ui
            .scope_builder(egui::UiBuilder::new().scope_id(row_id), |ui| {
                let padding = egui::vec2(8., 3.);
                // Inset the contents to the group's edges while the highlight fills the gutter.
                let row_right = (right_edge + padding.x).min(ui.clip_rect().right());
                let row_left = (ui.cursor().left() - padding.x).min(row_right - 32.);
                let width = row_right - row_left;
                let minimum_height = ui.spacing().interact_size.y.max(24.);
                ui.spacing_mut().button_padding = padding;
                let column_gap = 10.;
                let contents = if is_group || measurement.is_some() {
                    let align_with_heading = self.grouping != PartsGrouping::Shape && is_group;
                    // Material swatches and headings can replace the leading type icon.
                    let show_component_marker =
                        is_component && (swatch.is_some() || align_with_heading);
                    let marker_width = if show_component_marker { 18. } else { 0. };
                    let icon_width = if align_with_heading {
                        0.
                    } else {
                        icon_size.x + column_gap
                    };
                    let text_width = (width - icon_width - 2. * padding.x).max(0.);
                    let dim_color = if hidden {
                        hidden_color
                    } else {
                        text_colors.muted
                    };
                    // Give long measurements a compact column without pushing the name off
                    // the row or changing the alignment when an assembly is expanded.
                    let dimension_width = (text_width - marker_width).max(0.);
                    let dimension_budget = (dimension_width - 56.).max(dimension_width * 0.6);
                    let dimensions = measurement.map(|value| {
                        egui::WidgetText::from(
                            RichText::new(value)
                                .size(text_size::SECONDARY)
                                .color(dim_color),
                        )
                        .into_galley(
                            ui,
                            Some(egui::TextWrapMode::Truncate),
                            dimension_budget,
                            egui::TextStyle::Small,
                        )
                    });
                    let dimension_slot = dimensions
                        .as_ref()
                        .map_or(0., |galley| galley.size().x + column_gap);
                    let name_indent = if align_with_heading {
                        MATERIAL_SWATCH_SIZE + ui.spacing().item_spacing.x
                    } else {
                        0.
                    };
                    let name_width = (dimension_width - dimension_slot - name_indent).max(0.);
                    let body = egui::Atom::paint(
                        egui::vec2(text_width, ui.text_style_height(&egui::TextStyle::Button)),
                        move |ui, args| {
                            let name = egui::WidgetText::from(text.clone()).into_galley(
                                ui,
                                Some(egui::TextWrapMode::Truncate),
                                name_width,
                                egui::TextStyle::Button,
                            );
                            let center_y = args.rect.center().y;
                            let left = egui::pos2(args.rect.left() + name_indent, center_y);
                            let name_size = name.size();
                            ui.painter().galley(
                                Align2::LEFT_CENTER.anchor_size(left, name_size).min,
                                name,
                                args.fallback_text_color,
                            );
                            if show_component_marker {
                                let center =
                                    left + egui::vec2(name_size.x.min(name_width) + 11., 0.);
                                icons::sized_line_icon(
                                    ui.painter(),
                                    center,
                                    "component",
                                    dim_color,
                                    24.,
                                );
                            }
                            if let Some(dimensions) = &dimensions {
                                let right = egui::pos2(args.rect.right(), center_y);
                                ui.painter().galley(
                                    Align2::RIGHT_CENTER
                                        .anchor_size(right, dimensions.size())
                                        .min,
                                    dimensions.clone(),
                                    dim_color,
                                );
                            }
                        },
                    );
                    let mut contents = egui::Atoms::new(body);
                    if !align_with_heading {
                        contents.push_left(icon);
                    }
                    contents
                } else {
                    egui::Atoms::new((icon, text, egui::Atom::grow()))
                };
                let (_, row) = ui.allocate_space(egui::vec2(
                    (right_edge - ui.cursor().left()).max(0.),
                    minimum_height,
                ));
                let row = Rect::from_x_y_ranges(row_left..=row_right, row.y_range());
                let mut button = egui::Button::selectable(selected, contents)
                    .min_size(row.size())
                    .gap(column_gap)
                    .stroke(Stroke::NONE)
                    .corner_radius(8)
                    .truncate()
                    .sense(sense);
                if id.is_some_and(|id| self.constraints.as_deref().and_then(|v| v.variable_users()).is_some_and(|parts| parts.contains(&id))) {
                    let accent = Palette::for_ui(ui).accent;
                    button = button.fill(ControlPalette::for_ui(ui).selected)
                        .stroke(Stroke::new(1., accent.gamma_multiply(0.42)));
                } else if selected {
                    button = button.fill(crate::theme::ControlPalette::for_ui(ui).selected);
                }
                let response = ui.place(row, button);
                // The button already has the focus ring. Rows only lack the border.
                if response.has_focus() || response.is_pointer_button_down_on() {
                    let focus = crate::theme::ControlPalette::for_ui(ui).focus;
                    ui.painter().rect_stroke(
                        response.rect,
                        8,
                        Stroke::new(1., focus),
                        egui::StrokeKind::Inside,
                    );
                }
                response
            })
            .inner;
        if response.secondary_clicked()
            || self.context_menu.is_none() && response.context_menu_opened()
        {
            // Draw the shared menu after releasing the tree's model borrow.
            let target = id.map_or(OutlinerMenuTarget::RootGeometry, OutlinerMenuTarget::Entity);
            self.context_menu = Some((target, response.clone()));
        }
        let Some(id) = id else {
            let name = tr!(
                "outliner.geometry",
                count = geometry_count.unwrap_or_default()
            );
            return response.accessible_name(name);
        };
        if self.reveal == Some(id) && !ui.clip_rect().contains_rect(response.rect) {
            response.scroll_to_me(None);
        }
        let response = response
            .accessible_name(tr!(
                "outliner.entity_accessibility",
                kind = kind,
                label = label
            ))
            .on_hover_text(tr!(
                "outliner.entity",
                match paint {
                    OutlinerPaint::Color([r, g, b]) => tr!("outliner.paint", r = r, g = g, b = b),
                    OutlinerPaint::Mixed => tr!("outliner.paint_mixed_face_colors").to_owned(),
                    _ => String::new(),
                },
                if hidden {
                    tr!("outliner.click_to_select_shift_click_to_select_a")
                } else {
                    tr!("outliner.click_to_select_shift_click_to_select_a_2")
                },
                kind = kind,
                label = label,
                id = id,
            ));
        let response = if let Some((dimensions, material)) = details {
            response.on_hover_text(dimensions.map_or_else(
                || material.clone(),
                |size| format!("{} · {material}", format_part_size(size, self.units)),
            ))
        } else if let Some((length, label)) = geometry_measurement {
            response.on_hover_text(format!("{label} · {}", self.units.format_length(length)))
        } else {
            response
        };
        if object.is_some() && response.drag_started_by(egui::PointerButton::Primary) {
            let ids = if self.selected.contains(&id) {
                self.selected
                    .iter()
                    .filter(|id| self.model.objects.contains_key(id))
                    .copied()
                    .collect()
            } else {
                BTreeSet::from([id])
            };
            response.dnd_set_drag_payload(OutlinerDrag { ids });
        }
        if object.is_some() {
            self.object_drop_target(ui, &response, id);
        } else if response.dnd_hover_payload::<OutlinerDrag>().is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
        }
        if response.hovered() {
            self.hover = Some(id);
        }
        if response.clicked() || response.double_clicked() {
            let (additive, range) =
                ui.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
            self.action = Some(OutlinerAction::Row(OutlinerRowAction {
                id,
                additive,
                range,
            }));
        }
        response
    }

    fn object_drop_target(&mut self, ui: &egui::Ui, response: &egui::Response, id: u64) {
        if response.dnd_hover_payload::<OutlinerDrag>().is_none() {
            return;
        }
        let Some(pointer) = ui.ctx().pointer_interact_pos() else {
            return;
        };
        let margin = response.rect.height() * 0.25;
        let above = pointer.y < response.rect.top() + margin;
        let below = pointer.y > response.rect.bottom() - margin;
        if above || below {
            let parent = self.model.parent(id);
            let siblings = parent
                .map(|id| self.model.objects[&id].entities.clone())
                .unwrap_or_else(|| self.model.root_entities());
            let siblings = self.model.ordered_objects(&siblings);
            let before = if above {
                Some(id)
            } else {
                siblings
                    .iter()
                    .position(|other| *other == id)
                    .and_then(|index| siblings.get(index + 1))
                    .copied()
            };
            let y = if above {
                response.rect.top()
            } else {
                response.rect.bottom()
            };
            self.drop_target(ui, response, parent, before, Some(y));
        } else {
            self.drop_target(ui, response, Some(id), None, None);
        }
    }

    fn drop_target(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        parent: Option<u64>,
        before: Option<u64>,
        insertion_y: Option<f32>,
    ) {
        let Some(payload) = response.dnd_hover_payload::<OutlinerDrag>() else {
            return;
        };
        let valid = self
            .model
            .check_move_objects_before(&payload.ids, parent, before)
            .is_ok();
        let colors = Palette::for_ui(ui);
        let stroke = Stroke::new(2., if valid { colors.green } else { colors.accent });
        if let Some(y) = insertion_y {
            ui.painter().line_segment(
                [
                    Pos2::new(response.rect.left(), y),
                    Pos2::new(ui.max_rect().right(), y),
                ],
                stroke,
            );
        } else {
            ui.painter().rect_stroke(
                response.rect.expand(2.),
                3,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        ui.ctx().set_cursor_icon(if valid {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::NotAllowed
        });
        if valid && insertion_y.is_none() {
            self.drop_hover = parent;
        }
        if let Some(payload) = response.dnd_release_payload::<OutlinerDrag>() {
            self.drop = Some(OutlinerDrop {
                ids: payload.ids.clone(),
                target: OutlinerDropTarget::Hierarchy { parent, before },
            });
        }
    }

    fn root_drop_target(&mut self, ui: &mut egui::Ui) {
        if egui::DragAndDrop::has_payload_of_type::<OutlinerDrag>(ui.ctx()) {
            let response = ui.allocate_response(
                egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
                Sense::hover(),
            );
            self.drop_target(ui, &response, None, None, Some(response.rect.top()));
        }
    }

    fn should_expand_drop_target(&mut self, ctx: &egui::Context, id: u64) -> bool {
        if self.drop_hover != Some(id) || !ctx.input(|i| i.pointer.primary_down()) {
            return false;
        }
        let now = ctx.input(|i| i.time);
        let frame = ctx.cumulative_frame_nr();
        let hover = self.drag_hover.get_or_insert(OutlinerDragHover {
            id,
            since: now,
            frame,
        });
        if hover.id != id || hover.frame.saturating_add(1) < frame {
            *hover = OutlinerDragHover {
                id,
                since: now,
                frame,
            };
        }
        hover.frame = frame;
        let remaining = 0.5 - (now - hover.since);
        if remaining <= 0. {
            true
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64(remaining));
            false
        }
    }

    fn assignment_drop_target(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        group: &PartGroup,
    ) {
        if !self.assign_on_drop {
            return;
        }
        let Some(payload) = response.dnd_hover_payload::<OutlinerDrag>() else {
            return;
        };
        let available = !self.model.selection_protected(&payload.ids);
        let target = match group {
            PartGroup::Material(stock, id) => {
                Some(OutlinerDropTarget::Material(Some((*id, stock.clone()))))
            }
            PartGroup::Tag(_, id) => Some(OutlinerDropTarget::Tag(Some(*id))),
            // Clearing a direct assignment cannot override an inherited one.
            PartGroup::Unassigned => payload
                .ids
                .iter()
                .all(|&id| {
                    std::iter::successors(self.model.parent(id), |id| self.model.parent(*id))
                        .all(|id| self.model.object_stock_material(&self.model.objects[&id]).is_none())
                })
                .then_some(OutlinerDropTarget::Material(None)),
            PartGroup::Untagged => payload
                .ids
                .iter()
                .all(|&id| {
                    self.model
                        .parent(id)
                        .and_then(|parent| self.model.inherited_tag(parent))
                        .is_none()
                })
                .then_some(OutlinerDropTarget::Tag(None)),
            PartGroup::Mixed => None,
            PartGroup::Shape(_) => return,
        }
        .filter(|_| available);
        let colors = Palette::for_ui(ui);
        let valid = target.is_some();
        ui.painter().rect_stroke(
            response.rect.expand(2.),
            3,
            Stroke::new(2., if valid { colors.green } else { colors.accent }),
            egui::StrokeKind::Inside,
        );
        ui.ctx().set_cursor_icon(if valid {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::NotAllowed
        });
        if let Some(payload) = response.dnd_release_payload::<OutlinerDrag>()
            && let Some(target) = target
        {
            self.drop = Some(OutlinerDrop {
                ids: payload.ids.clone(),
                target,
            });
        }
    }

    fn group_heading(
        &mut self,
        ui: &mut egui::Ui,
        group: &PartGroup,
        ids: &[u64],
        count: usize,
        key: String,
        right_edge: f32,
    ) -> bool {
        let label = group.label();
        ui.add_space(6.);
        let heading = ui.horizontal(|ui| {
            if self.grouping != PartsGrouping::Shape {
                let swatch = match group {
                    PartGroup::Tag(_, tag) => {
                        let [r, g, b] = self.model.tags[tag].color;
                        Color32::from_rgb(r, g, b)
                    }
                    PartGroup::Untagged => Color32::TRANSPARENT,
                    _ => match self.materials.get(&ids[0]) {
                        Some(PartMaterial::Assigned(id, stock)) => self.stock.wood_color(*id, stock),
                        _ => Color32::TRANSPARENT,
                    },
                };
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::splat(MATERIAL_SWATCH_SIZE), Sense::hover());
                ui.painter().rect(
                    rect,
                    3,
                    swatch,
                    Stroke::new(1., Palette::for_ui(ui).border),
                    egui::StrokeKind::Inside,
                );
            }
            let faint = PartsTextColors::for_ui(ui).faint;
            let heading = if self.grouping != PartsGrouping::Shape {
                RichText::new(label)
                    .semibold()
                    .color(crate::theme::ControlPalette::for_ui(ui).muted)
            } else {
                section_label(ui, label)
            };
            ui.add(egui::Label::new(heading).truncate());
            ui.label(
                RichText::new(count.to_string())
                    .size(text_size::SMALL)
                    .medium()
                    .color(faint),
            );
        });
        let id = ui.make_persistent_id(&key);
        let header = heading.response.rect;
        let rect = Rect::from_min_max(
            header.min,
            egui::pos2(right_edge.max(header.right()), header.bottom()),
        );
        // A search always reveals its matching rows without changing disclosures.
        let searching = self.filtered_objects.is_some();
        let sense = if searching { Sense::hover() } else { Sense::click() };
        let response = ui.interact(rect, id, sense);
        self.assignment_drop_target(ui, &response, group);
        if searching {
            response.on_hover_text(label);
            return true;
        }
        restore_section(ui.ctx(), id, &key, true);
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
        if response.double_clicked()
            || (response.clicked() && !response.clicked_by(egui::PointerButton::Primary))
        {
            state.toggle(ui);
        }
        let open = state.is_open();
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, ui.is_enabled(), label)
        });
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_expanded(open));
        let action = if open {
            tr!("outliner.collapse_children")
        } else {
            tr!("outliner.expand_children")
        };
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{label}\n{action}"));
        state.store(ui.ctx());
        remember_section(ui.ctx(), id, &key);
        open
    }

    fn level(
        &mut self,
        ui: &mut egui::Ui,
        ids: &BTreeSet<u64>,
        parent: Option<u64>,
        right_edge: f32,
    ) {
        let model = self.model;
        let groups = part_groups(
            model,
            ids,
            parent,
            self.grouping,
            self.materials,
            self.measurements,
            self.filtered_objects,
        );
        let show_headings = show_group_headings(self.grouping, parent, groups.len());
        for (group, ids) in groups {
            if show_headings {
                let count = group.count(&ids, self.part_counts);
                let key = group.section_key(parent, &ids);
                if !self.group_heading(ui, &group, &ids, count, key, right_edge) {
                    continue;
                }
            }
            for id in ids {
                self.group_row(ui, OutlinerRow::Entity(id), right_edge);
            }
        }
        if !self.show_geometry || self.filtered_objects.is_some() {
            return;
        }
        let geometry: Vec<_> = ids
            .iter()
            .filter(|id| !model.objects.contains_key(id))
            .copied()
            .collect();
        if geometry.is_empty() {
            return;
        }
        if parent.is_some() {
            self.geometry_rows(ui, &geometry, parent, right_edge);
            return;
        }

        let response = self.group_row(ui, OutlinerRow::RootGeometry(&geometry), right_edge);
        if response.clicked() && !response.double_clicked()
            || response.secondary_clicked()
                && (model.edit_context.is_some() || !self.geometry_selected(&geometry))
        {
            self.action = Some(OutlinerAction::RootGeometry(geometry));
        }
    }

    fn geometry_rows(
        &mut self,
        ui: &mut egui::Ui,
        geometry: &[u64],
        parent: Option<u64>,
        right_edge: f32,
    ) {
        if self.grouping == PartsGrouping::Tags {
            for (group, ids) in tag_groups(self.model, parent, geometry.iter().copied()) {
                let key = group.geometry_key(parent, &ids);
                if self.group_heading(ui, &group, &ids, ids.len(), key.clone(), right_edge) {
                    self.geometry_row_list(ui, &ids, &key, right_edge);
                }
            }
        } else {
            self.geometry_row_list(
                ui,
                geometry,
                &format!("outliner_geometry_rows/{parent:?}"),
                right_edge,
            );
        }
    }

    fn geometry_row_list(
        &mut self,
        ui: &mut egui::Ui,
        geometry: &[u64],
        scroll_key: &str,
        right_edge: f32,
    ) {
        let mut draw_rows = |ui: &mut egui::Ui, range: std::ops::Range<usize>| {
            let right_edge = right_edge.min(ui.clip_rect().right());
            for &id in &geometry[range] {
                ui.push_id(id, |ui| {
                    self.row(ui, OutlinerRow::Entity(id), right_edge);
                });
            }
        };
        if geometry.len() <= 24 {
            draw_rows(ui, 0..geometry.len());
        } else {
            // Imported meshes can contain millions of loose entities.
            let height = ui.spacing().interact_size.y.max(24.);
            let scroll = restored_scroll_area(
                ui,
                scroll_key,
                egui::ScrollArea::vertical()
                    .id_salt(scroll_key)
                    .max_height(180.)
                    .auto_shrink([false, true]),
            )
            .show_rows(ui, height, geometry.len(), draw_rows);
            remember_scroll(ui.ctx(), scroll_key, scroll.state.clamped_offset());
        }
    }

    fn group_row(
        &mut self,
        ui: &mut egui::Ui,
        row: OutlinerRow<'_>,
        right_edge: f32,
    ) -> egui::Response {
        let model = self.model;
        if let OutlinerRow::Entity(id) = row
            && self.filtered_objects.is_some()
        {
            let response = self.row(ui, row, right_edge.min(ui.clip_rect().right()));
            ui.indent(("outliner_search_children", id), |ui| {
                self.level(ui, &model.objects[&id].entities, Some(id), right_edge);
            });
            return response;
        }
        if !self.show_geometry
            && let OutlinerRow::Entity(id) = row
            && !has_outliner_children(model, id, false)
        {
            return self.row(ui, row, right_edge);
        }
        let (state_id, key) = match row {
            OutlinerRow::Entity(id) => (
                ui.make_persistent_id(("outliner_object", id)),
                format!("outliner_object/{id}"),
            ),
            OutlinerRow::RootGeometry(_) => (
                ui.make_persistent_id(ROOT_GEOMETRY_SECTION),
                ROOT_GEOMETRY_SECTION.to_owned(),
            ),
        };
        restore_section(ui.ctx(), state_id, &key, false);
        let mut disclosure = CollapsingState::load_with_default_open(ui.ctx(), state_id, false);
        let response = self.row(ui, row, right_edge);
        let (has_children, expand_for_drag) = match row {
            OutlinerRow::Entity(id) => (
                !model.objects[&id].entities.is_empty(),
                self.should_expand_drop_target(ui.ctx(), id),
            ),
            OutlinerRow::RootGeometry(ids) => (!ids.is_empty(), false),
        };
        let geometry_keyboard_activation = matches!(row, OutlinerRow::RootGeometry(_))
            && response.clicked()
            && !response.clicked_by(egui::PointerButton::Primary);
        if expand_for_drag {
            disclosure.set_open(true);
        } else if (has_children || disclosure.is_open())
            && (response.double_clicked() || geometry_keyboard_activation)
            && ui.input(|input| {
                let modifiers = input.modifiers;
                !(modifiers.shift || modifiers.ctrl || modifiers.command)
            })
        {
            disclosure.toggle(ui);
        }
        if has_children || disclosure.is_open() {
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_expanded(disclosure.is_open()));
        }
        disclosure.show_body_indented(&response, ui, |ui| match row {
            OutlinerRow::Entity(id) => {
                let object = &model.objects[&id];
                if object.entities.is_empty() {
                    let icon = match object.kind {
                        ObjectKind::Group => "group",
                        ObjectKind::Component { .. } => "component",
                    };
                    empty_outliner_label(ui, icon, tr!("outliner.empty_object"));
                } else {
                    self.level(ui, &object.entities, Some(id), right_edge);
                }
            }
            OutlinerRow::RootGeometry(ids) => self.geometry_rows(ui, ids, None, right_edge),
        });
        remember_section(ui.ctx(), state_id, &key);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_grouping_tags_use_nearest_assignment_and_stable_disclosures() {
        let (mut app, cabinet, handle, edge) = nested_model();
        let model = &mut app.doc.model;
        let loose = model.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
        let case_tag = model.add_tag("Case").unwrap();
        let pull_tag = model.add_tag("Pulls").unwrap();
        model
            .assign_tag(&BTreeSet::from([cabinet]), Some(case_tag))
            .unwrap();
        let groups = tag_groups(model, None, [cabinet, loose]);
        assert_eq!(groups[&PartGroup::Untagged], [loose]);
        assert_eq!(groups[&PartGroup::Tag("Case".into(), case_tag)], [cabinet]);
        assert_eq!(
            tag_groups(model, Some(cabinet), [handle])
                .keys()
                .next()
                .unwrap()
                .label(),
            "Case"
        );
        model
            .assign_tag(&BTreeSet::from([handle]), Some(pull_tag))
            .unwrap();
        model.tags.get_mut(&case_tag).unwrap().visible = false;
        let key = |model: &Model| {
            let groups = tag_groups(model, Some(handle), [edge]);
            let (group, ids) = groups.first_key_value().unwrap();
            assert_eq!(group.label(), model.tags[&pull_tag].name);
            group.section_key(Some(handle), ids)
        };
        let before = key(model);
        model.rename_tag(pull_tag, "Hardware").unwrap();
        assert_eq!(key(model), before);
        assert!(model.is_tag_hidden(edge));
        model.remove_tag(pull_tag);
        assert_eq!(
            tag_groups(model, Some(handle), [edge])
                .keys()
                .next()
                .unwrap()
                .label(),
            "Case"
        );
    }

    #[test]
    fn group_totals_include_nested_parts_and_exclude_raw_geometry() {
        let (app, group, component, edge) = nested_model();
        let model = &app.doc.model;
        let counts = nested_part_counts(model, &model.root_entities());
        assert_eq!(app.outliner_part_count(), 1);
        assert_eq!(counts[&group], 1);
        assert_eq!(counts[&component], 1);
        assert!(!counts.contains_key(&edge));
    }

    #[test]
    fn armchair_counts_boards_and_assemblies_separately() {
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/armchair.bup"))
                .unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        assert_eq!(app.outliner_part_count(), 19);
        let revision = app.document_revision(&egui::Context::default());
        app.outliner_cache.update(&app.doc.model, revision, "Seat");
        assert_eq!(app.outliner_part_count(), 19);
        let ids: Vec<_> = app.doc.model.root_entities().into_iter().collect();
        let counts = &app.outliner_cache.part_counts;
        assert_eq!(PartGroup::Shape(PartShape::Assembly).count(&ids, counts), 5);
        assert_eq!(PartGroup::Untagged.count(&ids, counts), 19);
        app.selected = ids.into_iter().collect();
        assert_eq!(app.selected_joint_ids().len(), 16);
        let ctx = egui::Context::default();
        app.doc.model.erase(&app.selected);
        app.changed(&ctx);
        assert_eq!(app.outliner_part_count(), 0);
        app.document_revision(&ctx);
        assert_eq!(app.outliner_part_count(), 0);
    }

    #[test]
    fn unassigned_imports_store_material_names_for_object_rows_only() {
        let mut model = crate::picking::tests::triangle_grid(4096);
        let group = model
            .make_object(&model.selectable_entities(), false, "Import")
            .unwrap();
        let states = outliner_materials(&model, &model.root_entities());
        assert_eq!(states.len(), model.objects.len());
        assert_eq!(states[&group], PartMaterial::None);
        for edge in model.edges.keys().take(4) {
            assert_eq!(
                states.get(edge).cloned().unwrap_or(PartMaterial::None),
                PartMaterial::None
            );
        }
    }

    #[test]
    fn part_dimensions_follow_a_rotated_object_and_refresh_on_revision_changes() {
        let mut model = Model::default();
        let length = model.add_edge(DVec3::ZERO, DVec3::X * 2.).unwrap();
        let width = model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
        let part = model
            .make_object(&BTreeSet::from([length, width]), false, "Board")
            .unwrap();
        let mut cache = OutlinerCache::default();
        let before = cache.part_size(&model, 1, part).unwrap();
        assert_eq!(before.lengths(), [2., 1., 0.]);
        let selected = BTreeSet::from([part]);
        model
            .rotate_selection(&selected, DVec3::ZERO, DVec3::Z, 35.)
            .unwrap();
        let rotated = cache.part_size(&model, 2, part).unwrap();
        assert!((rotated.lengths()[0] - 2.).abs() < 1e-8);
        assert!((rotated.lengths()[1] - 1.).abs() < 1e-8);
        assert!(rotated.basis.col(rotated.order[0]).y.abs() > 0.3);
    }

    #[test]
    fn identical_parts_match_rotated_copies_and_exclude_other_shapes_with_the_same_bounds() {
        let mut model = Model::default();
        let length = model.add_edge(DVec3::ZERO, DVec3::X * 2.).unwrap();
        let width = model.add_edge(DVec3::ZERO, DVec3::Y).unwrap();
        let part = model
            .make_object(&BTreeSet::from([length, width]), false, "Bracket")
            .unwrap();
        let source = model.copy_entities(&BTreeSet::from([part]));
        let copy = model.paste_entities(&source, DVec3::Z);
        model
            .rotate_selection(&copy, DVec3::ZERO, DVec3::Z, 35.)
            .unwrap();
        let a = model
            .add_edge(DVec3::Z * 2., DVec3::new(2., 0., 2.))
            .unwrap();
        let b = model
            .add_edge(DVec3::new(2., 0., 2.), DVec3::new(2., 1., 2.))
            .unwrap();
        let different = model
            .make_object(&BTreeSet::from([a, b]), false, "Bracket")
            .unwrap();
        let mut cache = OutlinerCache::default();
        assert_eq!(cache.identical_part_count(&model, 1, part), 2);
        assert_eq!(cache.identical_part_count(&model, 1, different), 0);
        model.erase(&copy);
        assert_eq!(cache.identical_part_count(&model, 2, part), 0);
    }

    #[test]
    fn cached_summaries_survive_navigation_and_refresh_after_document_edits() {
        let (mut model, _, _) = paintable_model();
        let face = *model.faces.keys().next().unwrap();
        model.face_colors.insert(face, [10, 20, 30]);
        let mut snapshot = renderer::ModelSnapshot::default();
        let mut cache = OutlinerCache::default();
        let original = model.clone();
        for query in ["", "Painted", "missing", ""] {
            cache.update(&model, snapshot.update(&model), query);
            assert_eq!(cache.roots, model.root_entities());
            assert_eq!(cache.materials, outliner_materials(&model, &cache.roots));
            assert_eq!(cache.paint, outliner_paint(&model, &cache.roots));
            assert_eq!(
                cache.filtered_objects,
                matching_outliner_objects(&model, query)
            );
        }
        assert_eq!(cache.summary_builds, 1);
        let face = *model.faces.keys().next().unwrap();
        model.face_colors.insert(face, [150, 70, 30]);
        cache.update(&model, snapshot.update(&model), "");
        assert_eq!(cache.paint, outliner_paint(&model, &cache.roots));
        assert_eq!(cache.summary_builds, 2);
        model = original;
        cache.update(&model, snapshot.update(&model), "");
        assert_eq!(cache.paint, outliner_paint(&model, &cache.roots));
        assert_eq!(cache.summary_builds, 3);
    }

    #[test]
    fn incremental_summaries_match_full_traversal_after_drawing_erasing_and_undo() {
        let (mut model, _, _) = paintable_model();
        let original = model.clone();
        let mut cache = OutlinerCache::default();
        for step in 0..5 {
            match step {
                1 => {
                    let face = *model.faces.keys().next().unwrap();
                    model.face_colors.insert(face, [44, 55, 66]);
                }
                2 => {
                    model.edit_context = model.faces.keys().next().and_then(|id| model.parent(*id));
                    let p = DVec3::splat(20.);
                    model
                        .draw_polyline(&[p, p + DVec3::X, p + DVec3::Y, p], true)
                        .unwrap();
                }
                3 => {
                    let face = *model.faces.keys().next_back().unwrap();
                    model.erase(&BTreeSet::from([face]));
                }
                4 => model = original.clone(),
                _ => {}
            }
            cache.entities.update_for_revision(&model, step + 1);
            cache.update_shared(std::sync::Arc::new(model.clone()), step + 1, "");
            assert_eq!(cache.roots, model.root_entities());
            assert_eq!(cache.paint, outliner_paint(&model, &cache.roots));
            assert_eq!(cache.materials, outliner_materials(&model, &cache.roots));
        }
    }

    fn nested_model() -> (BenchUpApp, u64, u64, u64) {
        let mut model = Model::default();
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let component = model
            .make_object(&BTreeSet::from([edge]), true, "Handle")
            .unwrap();
        let group = model
            .make_object(&BTreeSet::from([component]), false, "Cabinet")
            .unwrap();
        // Grouping copies the contents into a new scope and assigns fresh IDs.
        let component = *model.objects[&group].entities.first().unwrap();
        let edge = *model.objects[&component].entities.first().unwrap();
        let doc = Document {
            model,
            ..Default::default()
        };
        (
            BenchUpApp::with_document(doc, None, true),
            group,
            component,
            edge,
        )
    }

    fn select(id: u64) -> OutlinerRowAction {
        OutlinerRowAction {
            id,
            additive: false,
            range: false,
        }
    }

    fn paintable_model() -> (Model, u64, u64) {
        let mut model = Model::default();
        let points = [
            DVec3::ZERO,
            DVec3::X * 2.,
            DVec3::new(2., 2., 0.),
            DVec3::Y * 2.,
        ];
        for i in 0..4 {
            model.add_edge(points[i], points[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        model.push_pull(face, 2.).unwrap();
        model
            .make_object(&model.selectable_entities(), true, "Painted component")
            .unwrap();
        let group = model
            .make_object(&model.selectable_entities(), false, "Painted group")
            .unwrap();
        let component = *model.objects[&group].entities.first().unwrap();
        (model, group, component)
    }

    #[test]
    fn material_summary_tracks_partial_full_inherited_and_restored_assignments() {
        let (app, group, component, _) = nested_model();
        let mut model = app.doc.model;
        let roots = model.root_entities();
        let loose_edge = model.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
        model
            .objects
            .get_mut(&group)
            .unwrap()
            .entities
            .insert(loose_edge);
        let stock = benchup_core::StockMaterial {
            name: "Pine".into(),
            dimensions: [190, 890, 24000],
            species: None,
        };
        let material_id = benchup_core::MaterialId::new_v4();
        model.stock_materials.insert(material_id, stock.clone());
        let before = model.clone();
        assert_eq!(
            outliner_materials(&model, &roots)[&group],
            PartMaterial::None
        );
        model.objects.get_mut(&component).unwrap().stock_material_id = Some(material_id);
        model.hidden.insert(component);
        let partial = outliner_materials(&model, &roots);
        assert_eq!(partial[&group], PartMaterial::Mixed);
        assert_eq!(
            partial[&component],
            PartMaterial::Assigned(Some(material_id), stock.clone()),
        );

        // An assembly assignment covers its own geometry and unassigned children.
        model.objects.get_mut(&group).unwrap().stock_material = Some(stock.clone());
        model.objects.get_mut(&component).unwrap().stock_material_id = None;
        let full = outliner_materials(&model, &roots);
        for id in [group, component] {
            assert_eq!(full[&id], PartMaterial::Assigned(None, stock.clone()));
        }
        let restored = Document::from_json(
            &serde_json::to_string(&Document {
                model: model.clone(),
                ..Default::default()
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(outliner_materials(&restored.model, &roots), full);
        let mut history = History::default();
        history.record("Assign material", before, &model);
        assert!(history.undo(&mut model));
        assert_eq!(
            outliner_materials(&model, &roots)[&group],
            PartMaterial::None
        );
        assert!(history.redo(&mut model));
        assert_eq!(outliner_materials(&model, &roots), full);
    }

    #[test]
    fn group_paint_tracks_nested_faces_mixed_colors_and_undo() {
        let (mut model, group, component) = paintable_model();
        let roots = model.root_entities();
        let before = model.clone();
        let unpainted = outliner_paint(&model, &roots);
        for id in [group, component] {
            assert_eq!(unpainted[&id], OutlinerPaint::Unpainted);
        }
        let rgb = [31, 82, 149];
        model.paint_object(group, rgb).unwrap();
        let mut history = History::default();
        history.record("Paint group", before, &model);
        // Hidden descendants still belong to the object's material summary.
        model.hidden.insert(component);
        let painted = outliner_paint(&model, &roots);
        for id in [group, component] {
            assert_eq!(painted[&id], OutlinerPaint::Color(rgb));
        }
        assert!(history.undo(&mut model));
        assert_eq!(outliner_paint(&model, &roots), unpainted);
        assert!(history.redo(&mut model));
        assert_eq!(outliner_paint(&model, &roots), painted);
        let face = *model.faces.keys().next().unwrap();
        model.paint_face(face, [201, 91, 67]).unwrap();
        for id in [group, component] {
            assert_eq!(outliner_paint(&model, &roots)[&id], OutlinerPaint::Mixed);
        }
        model.face_colors.remove(&face);
        assert_eq!(outliner_paint(&model, &roots)[&group], OutlinerPaint::Mixed);
        let (app, edge_group, edge_component, _) = nested_model();
        let colors = outliner_paint(&app.doc.model, &app.doc.model.root_entities());
        assert_eq!(colors[&edge_group], OutlinerPaint::Empty);
        assert_eq!(colors[&edge_component], OutlinerPaint::Empty);
    }

    #[test]
    fn painted_outliner_icons_fill_folders_keep_selection_color_and_dim_when_hidden() {
        fn has_icon_color(shape: &egui::Shape, color: Color32, filled: bool) -> bool {
            match shape {
                egui::Shape::Rect(rect) => filled && rect.fill == color,
                egui::Shape::Mesh(mesh) => mesh.vertices.iter().any(|vertex| vertex.color == color),
                egui::Shape::Path(path) => {
                    !filled && path.stroke.color == egui::epaint::ColorMode::Solid(color)
                }
                egui::Shape::Vec(shapes) => shapes
                    .iter()
                    .any(|shape| has_icon_color(shape, color, filled)),
                _ => false,
            }
        }
        let (mut model, group, component) = paintable_model();
        let rgb = [31, 82, 149];
        model.paint_object(group, rgb).unwrap();
        let mut app = BenchUpApp::with_document(
            Document {
                model,
                ..Default::default()
            },
            None,
            true,
        );
        let ctx = egui::Context::default();
        ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
        for id in [group, component] {
            app.outliner_filter = app.doc.model.objects[&id].name.clone();
            app.selected = BTreeSet::from([id]);
            for hidden in [false, true] {
                if hidden {
                    app.doc.model.hidden.insert(group);
                } else {
                    app.doc.model.hidden.remove(&group);
                }
                let mut output = None;
                for _ in 0..2 {
                    output = Some(ctx.run_test_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                egui::vec2(600., 900.),
                            )),
                            ..Default::default()
                        },
                        |ui| app.outliner_contents(ui, false),
                    ));
                }
                let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let expected = if hidden {
                    color.gamma_multiply(0.5)
                } else {
                    color
                };
                assert!(output.unwrap().shapes.iter().any(|shape| has_icon_color(
                    &shape.shape,
                    expected,
                    id == group
                )));
            }
        }
    }

    #[test]
    fn search_finds_nested_objects_and_keeps_only_matches_and_ancestors() {
        let (mut app, group, component, _) = nested_model();
        let model = &mut app.doc.model;
        let edge = model.add_edge(DVec3::Y, DVec3::Y + DVec3::X).unwrap();
        model
            .make_object(&BTreeSet::from([edge]), false, "Unrelated")
            .unwrap();
        assert_eq!(
            matching_outliner_objects(model, "  hAnDlE  "),
            Some(BTreeSet::from([group, component]))
        );
        assert_eq!(
            matching_outliner_objects(model, &format!("#{component}")),
            Some(BTreeSet::from([group, component]))
        );
        assert_eq!(
            matching_outliner_objects(model, "Cabinet"),
            Some(BTreeSet::from([group]))
        );
        assert_eq!(
            matching_outliner_objects(model, "missing"),
            Some(BTreeSet::new())
        );
        assert_eq!(matching_outliner_objects(model, "  "), None);
    }

    #[test]
    fn search_reveals_collapsed_matches_without_changing_disclosure_preferences() {
        fn labels(app: &mut BenchUpApp, ctx: &egui::Context) -> Vec<String> {
            fn collect(shape: &egui::Shape, labels: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(text) => labels.push(text.galley.job.text.clone()),
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes {
                            collect(shape, labels);
                        }
                    }
                    _ => {}
                }
            }
            let output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 900.))),
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            );
            let mut labels = Vec::new();
            for shape in &output.shapes {
                collect(&shape.shape, &mut labels);
            }
            labels
        }

        let (mut app, group, component, _) = nested_model();
        app.doc.model.add_edge(DVec3::Y, DVec3::Z).unwrap();
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        set_section_open(&ctx, &format!("outliner_object/{group}"), false);
        set_section_open(&ctx, &format!("outliner_object/{component}"), true);
        let before = ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
                .0
                .clone()
        });
        app.outliner_filter = "handle".into();
        let rendered = labels(&mut app, &ctx);
        assert!(rendered.contains(&"Cabinet".into()));
        assert!(rendered.contains(&"Handle".into()));
        assert!(!rendered.contains(&"Geometry".into()));
        let after = ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
                .0
                .clone()
        });
        assert_eq!(before, after);

        app.outliner_filter = "missing".into();
        let rendered = labels(&mut app, &ctx);
        assert!(rendered.contains(&"No matching objects".into()));
        assert!(!rendered.contains(&"Cabinet".into()));

        app.outliner_filter.clear();
        let rendered = labels(&mut app, &ctx);
        assert!(rendered.contains(&"Cabinet".into()));
        assert!(!rendered.contains(&"Handle".into()));
        assert!(rendered.contains(&"Geometry".into()));
    }

    #[test]
    fn viewport_style_changes_group_headings_and_range_selection_order() {
        let mut model = Model::default();
        let mut add_part = |name: &str, material: &str, size: DVec3, y: f64| {
            let origin = DVec3::Y * y;
            let edges = [DVec3::X * size.x, DVec3::Y * size.y, DVec3::Z * size.z]
                .map(|extent| model.add_edge(origin, origin + extent).unwrap());
            let id = model
                .make_object(&BTreeSet::from(edges), false, name)
                .unwrap();
            model.objects.get_mut(&id).unwrap().stock_material =
                Some(benchup_core::StockMaterial {
                    name: material.into(),
                    dimensions: [200, 900, 24000],
                    species: None,
                });
            id
        };
        let post = add_part("Leg", "Walnut", DVec3::new(0.05, 0.05, 0.5), 0.);
        let panel = add_part("Shelf", "Oak", DVec3::new(1., 0.4, 0.02), 1.);
        let board = add_part("Rail", "Walnut", DVec3::new(1., 0.1, 0.02), 2.);
        model
            .add_edge(DVec3::Y * 3., DVec3::Y * 3. + DVec3::X)
            .unwrap();
        let mut app = BenchUpApp::with_document(
            Document {
                model,
                ..Default::default()
            },
            None,
            true,
        );
        let ctx = egui::Context::default();
        for (mode, headings, expected) in [
            (
                FaceStyle::Materials,
                ["Oak", "Walnut", "Geometry"].as_slice(),
                BTreeSet::from([panel, post]),
            ),
            (
                FaceStyle::Shaded,
                ["PANELS", "BOARDS", "POSTS", "Geometry"].as_slice(),
                BTreeSet::from([panel, board, post]),
            ),
        ] {
            app.doc.display.face_style = mode;
                app.parts_grouping = if mode == FaceStyle::Materials { PartsGrouping::Materials } else { PartsGrouping::Shape };
            let output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(292., 650.))),
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            );
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text)
                        if headings.contains(&text.galley.job.text.as_str()) =>
                    {
                        Some(text.galley.job.text.as_str())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(labels, headings);
            assert_eq!(app.outliner_range(panel, post, &ctx), expected);
        }
    }

    #[test]
    fn search_ranges_skip_filtered_out_siblings() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let ids: Vec<_> = ["Part A", "Other", "Part B"]
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let start = DVec3::Y * index as f64;
                let edge = app.doc.model.add_edge(start, start + DVec3::X).unwrap();
                app.doc
                    .model
                    .make_object(&BTreeSet::from([edge]), false, name)
                    .unwrap()
            })
            .collect();
        app.outliner_filter = "part".into();
        assert_eq!(
            app.outliner_range(ids[0], ids[2], &egui::Context::default()),
            BTreeSet::from([ids[0], ids[2]])
        );
    }

    #[test]
    fn child_expansion_updates_unrendered_descendants_without_touching_other_sections() {
        let (mut app, group, component, _) = nested_model();
        let ctx = egui::Context::default();
        app.selected = BTreeSet::from([group, component]);
        set_section_open(&ctx, ROOT_GEOMETRY_SECTION, false);
        set_section_open(&ctx, "outliner_object/9999", true);
        for open in [true, false] {
            app.set_outliner_children_open(&ctx, open);
            let sections = ctx.data_mut(|data| {
                data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
                    .0
                    .clone()
            });
            for id in [group, component] {
                assert_eq!(sections[&format!("outliner_object/{id}")], open);
            }
            assert!(!sections[ROOT_GEOMETRY_SECTION]);
            assert!(sections["outliner_object/9999"]);
        }
    }

    #[test]
    fn tree_selection_navigates_to_the_entity_parent() {
        let (mut app, group, component, edge) = nested_model();
        let ctx = egui::Context::default();
        let original = app.doc.model.clone();
        app.apply_outliner_action(select(edge), &ctx);
        assert_eq!(app.doc.model.edit_context, Some(component));
        assert_eq!(app.selected, BTreeSet::from([edge]));

        app.apply_outliner_action(select(group), &ctx);
        assert_eq!(app.doc.model.edit_context, None);
        assert_eq!(app.selected, BTreeSet::from([group]));
        app.apply_outliner_action(select(component), &ctx);
        assert_eq!(app.doc.model.edit_context, Some(group));
        assert_eq!(app.selected, BTreeSet::from([component]));
        app.doc.model.edit_context = None;
        assert_eq!(app.doc.model, original);
        assert!(app.doc.history.undo_label().is_none());
    }

    #[test]
    fn tree_selection_respects_hidden_entities_tags_and_locked_ancestors() {
        let (mut app, group, component, edge) = nested_model();
        let ctx = egui::Context::default();
        app.selected.insert(group);
        app.doc.model.hidden.insert(component);
        app.apply_outliner_action(select(edge), &ctx);
        assert_eq!(app.selected, BTreeSet::from([group]));
        assert_eq!(app.doc.model.edit_context, None);

        app.doc.model.hidden.clear();
        let tag = app.doc.model.add_tag("Hidden parts").unwrap();
        app.doc
            .model
            .assign_tag(&BTreeSet::from([group]), Some(tag))
            .unwrap();
        app.doc.model.tags.get_mut(&tag).unwrap().visible = false;
        app.apply_outliner_action(select(edge), &ctx);
        assert_eq!(app.selected, BTreeSet::from([group]));
        assert_eq!(app.doc.model.edit_context, None);

        app.doc.model.tags.get_mut(&tag).unwrap().visible = true;
        app.doc.model.locked.insert(group);
        app.apply_outliner_action(select(edge), &ctx);
        assert_eq!(app.selected, BTreeSet::from([group]));
        assert_eq!(app.doc.model.edit_context, None);
    }

    #[test]
    fn additive_tree_selection_stays_in_one_edit_context() {
        let (mut app, group, component, edge) = nested_model();
        let ctx = egui::Context::default();
        app.selected.insert(group);
        let action = OutlinerRowAction {
            additive: true,
            ..select(edge)
        };
        app.apply_outliner_action(action, &ctx);
        assert_eq!(app.doc.model.edit_context, Some(component));
        assert_eq!(app.selected, BTreeSet::from([edge]));
        app.apply_outliner_action(action, &ctx);
        assert!(app.selected.is_empty());
    }

    #[test]
    fn tree_ranges_include_offscreen_geometry_in_object_first_order() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let ctx = egui::Context::default();
        set_section_open(&ctx, ROOT_GEOMETRY_SECTION, true);
        let edges: Vec<_> = (0..100)
            .map(|index| {
                let start = DVec3::Y * index as f64;
                app.doc.model.add_edge(start, start + DVec3::X).unwrap()
            })
            .collect();
        let group = app
            .doc
            .model
            .make_object(&BTreeSet::from([edges[0]]), false, "First row")
            .unwrap();
        let child = *app.doc.model.objects[&group].entities.first().unwrap();
        app.apply_outliner_action(select(group), &ctx);
        app.apply_outliner_action(
            OutlinerRowAction {
                range: true,
                ..select(*edges.last().unwrap())
            },
            &ctx,
        );
        let expected: BTreeSet<_> = std::iter::once(group)
            .chain(edges.iter().skip(1).copied())
            .collect();
        assert_eq!(app.selected, expected);
        assert!(!app.selected.contains(&child));
        assert_eq!(app.outliner_anchor, Some(group));

        // Deleting the anchor falls back to the clicked row.
        app.doc.model.erase(&BTreeSet::from([group]));
        app.apply_outliner_action(
            OutlinerRowAction {
                range: true,
                ..select(edges[50])
            },
            &ctx,
        );
        assert_eq!(app.selected, BTreeSet::from([edges[50]]));
        assert_eq!(app.outliner_anchor, Some(edges[50]));
    }

    #[test]
    fn lone_outliner_uses_remaining_pane_height() {
        for fill_pane in [false, true] {
            let (mut app, ..) = nested_model();
            let ctx = egui::Context::default();
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 900.))),
                    ..Default::default()
                },
                |ui| {
                    let bottom = ui.available_rect_before_wrap().bottom();
                    let body = ui.scope(|ui| app.outliner_contents(ui, fill_pane));
                    if fill_pane {
                        assert!((bottom - body.response.rect.bottom()).abs() <= 1.);
                    } else {
                        assert!(body.response.rect.bottom() < bottom);
                    }
                },
            );
        }
    }

    #[test]
    fn expanded_geometry_renders_selected_text() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let id = app
            .doc
            .model
            .add_text(DVec3::ZERO, DVec3::Y, "Beam label")
            .unwrap();
        app.selected.insert(id);
        let ctx = egui::Context::default();
        set_section_open(&ctx, ROOT_GEOMETRY_SECTION, true);
        let output = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 900.))),
                ..Default::default()
            },
            |ui| app.outliner_contents(ui, false),
        );
        assert!(!output.shapes.is_empty());
        assert_eq!(app.selected, BTreeSet::from([id]));
    }

    #[test]
    fn part_row_dimensions_use_at_most_one_decimal_without_unit_markers() {
        let mut units = benchup_core::UnitSettings::default();
        units.length = benchup_core::LengthUnit::Centimeters;
        units.precision.length = Some(3);
        assert_eq!(format_row_size([1.23456, 0.25, 0.], units), "123.5 × 25 × 0");

        units.length = benchup_core::LengthUnit::Inches;
        units.length_format = benchup_core::LengthFormat::Fractional;
        let inch = units.length.factor();
        assert_eq!(format_row_size([2.26 * inch, inch, 0.], units), "2.3 × 1 × 0");
    }

    #[test]
    fn geometry_rows_display_edge_lengths_face_perimeters_and_projected_dimensions() {
        let mut doc = Document::default();
        let corner = [
            DVec3::ZERO,
            DVec3::new(2., 0., 0.),
            DVec3::new(2., 1., 0.),
            DVec3::Y,
        ];
        for i in 0..corner.len() {
            doc.model
                .add_edge(corner[i], corner[(i + 1) % corner.len()])
                .unwrap();
        }
        doc.model
            .add_edge(DVec3::new(10., 0., 0.), DVec3::new(13., 4., 0.))
            .unwrap();
        doc.model
            .add_dimension_with_axis(
                DVec3::new(20., 0., 0.),
                DVec3::new(23., 4., 0.),
                DVec3::Y,
                Some(Axis::X),
            )
            .unwrap();
        doc.display.units.length = benchup_core::LengthUnit::Meters;
        let mut app = BenchUpApp::with_document(doc, None, true);

        for mode in [FaceStyle::Shaded, FaceStyle::Materials] {
            app.doc.display.face_style = mode;
                app.parts_grouping = if mode == FaceStyle::Materials { PartsGrouping::Materials } else { PartsGrouping::Shape };
            let ctx = egui::Context::default();
            set_section_open(&ctx, ROOT_GEOMETRY_SECTION, true);
            let output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 600.))),
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            );
            let right_edges = ["5", "6", "3"].map(|value| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.job.text == value => {
                            Some(text.pos.x + text.galley.rect.right())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing geometry measurement {value}"))
            });
            assert!(
                right_edges
                    .iter()
                    .all(|edge| (edge - right_edges[0]).abs() <= 1.)
            );
        }
    }

    #[test]
    fn part_rows_render_names_dimensions_and_material_swatches_at_sidebar_width() {
        let (mut app, group, component, _) = nested_model();
        let rgb = [192, 150, 105];
        let stock = stock_settings::Stock {
            name: "White oak".into(),
            appearance_color: Some(rgb),
            ..Default::default()
        };
        app.doc
            .model
            .objects
            .get_mut(&group)
            .unwrap()
            .stock_material_id = Some(stock.id);
        app.doc
            .model
            .stock_materials
            .insert(stock.id, stock.definition());
        app.general_settings.stock.wood.push(stock);
        let tag = app.doc.model.add_tag("Hardware").unwrap();
        app.doc.model.assign_tag(&BTreeSet::from([component]), Some(tag)).unwrap();
        let [r, g, b] = app.doc.model.tags[&tag].color;
        let tag_color = Color32::from_rgb(r, g, b);
        app.selected.insert(component);
        let size = format_row_size([1., 0., 0.], app.doc.display.units);
        assert_eq!(size, "1 × 0 × 0");
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            ctx.set_theme(theme);
            ctx.style_mut_of(theme, |style| style.animation_time = 0.);
            set_section_open(&ctx, &format!("outliner_object/{group}"), true);
            let mut material_columns = Vec::new();
            for grouping in [PartsGrouping::Materials, PartsGrouping::Tags, PartsGrouping::Shape] {
                app.parts_grouping = grouping;
                let output = ctx.run_test_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(292., 600.))),
                        ..Default::default()
                    },
                    |ui| app.outliner_contents(ui, false),
                );
                let text_bounds = |label: &str| {
                    output
                        .shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.job.text == label => {
                                let rect = text.galley.rect.translate(text.pos.to_vec2());
                                assert!(!text.galley.elided && shape.clip_rect.contains_rect(rect));
                                Some(rect)
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                };
                assert_eq!(
                    text_bounds("White oak").len(),
                    if grouping == PartsGrouping::Materials { 2 } else { 0 }
                );
                let dimensions = text_bounds(&size);
                assert_eq!(dimensions.len(), 2);
                assert!((dimensions[0].right() - dimensions[1].right()).abs() <= 1.);
                for (name, lengths) in ["Cabinet", "Handle"].into_iter().zip(dimensions) {
                    let is_component = name == "Handle";
                    let name = text_bounds(name);
                    assert_eq!(name.len(), 1);
                    assert!((name[0].center().y - lengths.center().y).abs() <= 1.);
                    let has_component_marker = output.shapes.iter().any(|shape| {
                        let egui::Shape::Mesh(mesh) = &shape.shape else {
                            return false;
                        };
                        let bounds = mesh.calc_bounds();
                        bounds.left() > name[0].right()
                            && bounds.right() < lengths.left()
                            && (bounds.center().y - name[0].center().y).abs() <= 1.
                            && shape.clip_rect.contains_rect(bounds)
                    });
                    assert_eq!(has_component_marker, is_component);
                    let columns = (name[0].left(), lengths.left(), lengths.right());
                    match grouping {
                        PartsGrouping::Materials => material_columns.push(columns),
                        PartsGrouping::Tags => assert_eq!(columns, material_columns[usize::from(is_component)]),
                        PartsGrouping::Shape => {}
                    }
                }

                let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let swatches: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(rect)
                            if rect.fill == color && rect.rect.size() == Vec2::splat(12.) =>
                        {
                            Some(rect.rect)
                        }
                        _ => None,
                    })
                    .collect();
                let expected = if grouping == PartsGrouping::Materials {
                    text_bounds("White oak")
                } else if grouping == PartsGrouping::Shape {
                    [text_bounds("Cabinet"), text_bounds("Handle")].concat()
                } else {
                    Vec::new()
                };
                assert_eq!(swatches.len(), expected.len());
                for (swatch, label) in swatches.iter().zip(expected) {
                    assert!((swatch.center().y - label.center().y).abs() <= 1.);
                }
                if grouping == PartsGrouping::Materials {
                    let headings = text_bounds("White oak");
                    for (name, heading) in ["Cabinet", "Handle"].into_iter().zip(headings) {
                        assert!((text_bounds(name)[0].left() - heading.left()).abs() <= 1.);
                    }
                } else if grouping == PartsGrouping::Tags {
                    let tags = text_bounds("Hardware");
                    assert_eq!(tags.len(), 1);
                    let tag_swatches: Vec<_> = output.shapes.iter().filter_map(|s| match &s.shape {
                        egui::Shape::Rect(r) if r.fill == tag_color => Some(r.rect),
                        _ => None,
                    }).collect();
                    assert_eq!(tag_swatches.len(), 1);
                    assert!((tag_swatches[0].center().y - tags[0].center().y).abs() <= 1.);
                } else {
                    assert!((swatches[0].left() - text_bounds("ASSEMBLIES")[0].left()).abs() <= 1.);
                }
            }
        }
    }

    #[test]
    fn tree_wraps_only_root_geometry_and_preserves_inherited_row_state() {
        let (mut app, group, component, edge) = nested_model();
        let loose_edge = app.doc.model.add_edge(DVec3::Y, DVec3::Z).unwrap();
        app.doc.model.hidden.insert(group);
        app.doc.model.locked.insert(group);
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        for id in [group, component] {
            set_section_open(&ctx, &format!("outliner_object/{id}"), true);
        }
        fn texts(shape: &egui::Shape, labels: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => labels.push(text.galley.job.text.clone()),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        texts(shape, labels);
                    }
                }
                _ => {}
            }
        }
        let render = |app: &mut BenchUpApp| {
            let output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 900.))),
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            );
            let mut labels = Vec::new();
            for shape in &output.shapes {
                texts(&shape.shape, &mut labels);
            }
            labels
        };
        let labels = render(&mut app);
        assert!(labels.contains(&"Cabinet · Locked".into()));
        assert!(labels.contains(&"Handle · Locked".into()));
        assert_eq!(
            labels.iter().filter(|label| *label == "Geometry").count(),
            1
        );
        assert!(!labels.contains(&format!("#{loose_edge}")));
        assert!(labels.contains(&format!("#{edge} · Locked")));
        assert!(labels.iter().all(|label| !label.contains(" · Hidden")));

        set_section_open(&ctx, ROOT_GEOMETRY_SECTION, true);
        assert!(render(&mut app).contains(&format!("#{loose_edge}")));

        for section in [MainSection::CutList, MainSection::Estimate] {
            app.main_section = section;
            let labels = render(&mut app);
            assert!(labels.contains(&"Cabinet · Locked".into()));
            assert!(labels.contains(&"Handle · Locked".into()));
            assert!(!labels.contains(&"Geometry".into()));
            assert!(!labels.contains(&format!("#{edge} · Locked")));
            assert!(!labels.contains(&format!("#{loose_edge}")));

            app.selected = BTreeSet::from([component]);
            app.set_outliner_children_open(&ctx, false);
            assert_eq!(
                remembered_section_open(&ctx, &format!("outliner_object/{component}")),
                Some(true)
            );
        }

        app.main_section = MainSection::Design;
        let labels = render(&mut app);
        assert!(labels.contains(&format!("#{edge} · Locked")));
        assert!(labels.contains(&format!("#{loose_edge}")));
    }

    #[test]
    fn geometry_row_highlights_selected_children_and_double_click_animates_disclosure() {
        let (mut app, _, component, edge) = nested_model();
        let geometry: BTreeSet<_> = (1..=30)
            .map(|index| {
                let start = DVec3::Y * index as f64;
                app.doc.model.add_edge(start, start + DVec3::X).unwrap()
            })
            .collect();
        app.doc.model.edit_context = Some(component);
        app.selected.insert(edge);
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.2);
        let frame = |app: &mut BenchUpApp, time, events| {
            let mut height = 0.;
            let output = ctx.run_test_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 900.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    height = ui
                        .scope(|ui| app.outliner_contents(ui, false))
                        .response
                        .rect
                        .height();
                },
            );
            (output, height)
        };
        let text_position = |output: &egui::FullOutput, label: &str| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
        };
        let (output, mut previous_height) = frame(&mut app, 0., vec![]);
        let pos = text_position(&output, "Geometry").unwrap();
        let selected_fill =
            crate::theme::ControlPalette::new(ctx.global_style().visuals.dark_mode).selected;
        let row_highlighted = |output: &egui::FullOutput| {
            output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect)
                    if rect.rect.contains(pos) && rect.fill == selected_fill)
            })
        };
        assert!(!row_highlighted(&output));
        let first_row = format!("#{}", geometry.first().unwrap());
        let click = |app: &mut BenchUpApp, time| {
            for (offset, pressed) in [(0., true), (0.02, false)] {
                frame(
                    app,
                    time + offset,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };

        click(&mut app, 1.);
        assert_eq!(app.selected, geometry);
        assert_eq!(app.doc.model.edit_context, None);
        let (output, _) = frame(&mut app, 1.1, vec![egui::Event::PointerGone]);
        assert!(row_highlighted(&output));
        assert_eq!(
            remembered_section_open(&ctx, ROOT_GEOMETRY_SECTION),
            Some(false)
        );
        for (time, open) in [(2., true), (3., false)] {
            click(&mut app, time);
            click(&mut app, time + 0.1);
            let (_, transition_height) = frame(&mut app, time + 0.15, vec![]);
            for tick in 1..=18 {
                frame(&mut app, time + 0.15 + f64::from(tick) / 60., vec![]);
            }
            let (output, height) = frame(&mut app, time + 0.5, vec![]);
            assert!(transition_height > previous_height.min(height));
            assert!(transition_height < previous_height.max(height));
            previous_height = height;
            assert_eq!(text_position(&output, &first_row).is_some(), open);
            assert_eq!(
                remembered_section_open(&ctx, ROOT_GEOMETRY_SECTION),
                Some(open)
            );
            assert_eq!(app.selected, geometry);
        }
        assert!(app.doc.history.undo_label().is_none());
        app.selected.pop_first();
        let (output, _) = frame(&mut app, 3.6, vec![egui::Event::PointerGone]);
        assert!(!row_highlighted(&output));
    }

    #[test]
    fn double_click_toggles_disclosure_without_entering_the_object() {
        let (mut app, group, _, _) = nested_model();
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let frame = |app: &mut BenchUpApp, time, events| {
            ctx.run_test_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 900.))),
                    events,
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            )
        };
        let text_position = |output: &egui::FullOutput, label: &str| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
        };
        let key = format!("outliner_object/{group}");
        let output = frame(&mut app, 0., vec![]);
        let pos = text_position(&output, "Cabinet").unwrap();
        assert!(text_position(&output, "Handle").is_none());

        for (start, open) in [(1., true), (2., false)] {
            for (offset, pressed) in [(0., true), (0.02, false), (0.1, true), (0.12, false)] {
                frame(
                    &mut app,
                    start + offset,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            let output = frame(&mut app, start + 0.2, vec![]);
            assert_eq!(text_position(&output, "Handle").is_some(), open);
            assert_eq!(app.selected, BTreeSet::from([group]));
            assert_eq!(app.doc.model.edit_context, None);
            assert!(app.doc.history.undo_label().is_none());

            app.persist_inspector_changes(&ctx, None, false);
            let preferences = serde_json::to_value(&app.inspector_preferences).unwrap();
            assert_eq!(preferences["sections"][key.as_str()], serde_json::json!(open));
        }
    }

    #[test]
    fn tree_scroll_keeps_search_stationary_and_restores_its_own_offset() {
        let mut doc = Document::default();
        for index in 0..40 {
            let start = DVec3::X * index as f64 * 2.;
            let edge = doc.model.add_edge(start, start + DVec3::Y).unwrap();
            doc.model
                .make_object(
                    &BTreeSet::from([edge]),
                    false,
                    &format!("Object {index:02}"),
                )
                .unwrap();
        }
        let mut search_rect = None;
        for offset in [0., 200.] {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(doc.clone(), None, true);
            remember_scroll(&ctx, "outliner_tree", egui::vec2(0., offset));
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400., 650.))),
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            );
            let rect = ctx
                .read_response(egui::Id::unique(OUTLINER_SEARCH_ID))
                .unwrap()
                .rect;
            if let Some(previous) = search_rect {
                assert_eq!(rect, previous);
            }
            search_rect = Some(rect);
            let saved = ctx.data(|data| {
                data.get_temp::<ScrollMemory>(scroll_memory_id())
                    .unwrap()
                    .positions["outliner_tree"]
            });
            assert!((saved[1] - offset).abs() < 1.);
        }
    }
}

fn component_library_row(
    ui: &mut egui::Ui,
    definition: uuid::Uuid,
    name: &str,
    count: usize,
) -> egui::Response {
    let colors = crate::theme::ControlPalette::for_ui(ui);
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), 48.));
    let id = ui.make_persistent_id(("component_placement", definition));
    let response = ui.interact(rect, id, Sense::click());
    let instances = tr!("sidebar.component_instances", count = count);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            response.enabled(),
            tr!("outliner.place_named_component", name = name),
        )
    });
    ui.ctx().accesskit_node_builder(id, |node| node.set_description(instances.clone()));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 8, colors.hover);
    }
    if response.has_focus() {
        colors.paint_focus_at(painter, rect, 8);
    }

    let center = egui::pos2(rect.left() + 23., rect.center().y);
    painter.rect_filled(Rect::from_center_size(center, Vec2::splat(30.)), 7, colors.subtle);
    icons::sized_line_icon(painter, center, "component", colors.muted, 30.);

    let text = |label, style, width| {
        egui::WidgetText::from(label).into_galley(ui, Some(egui::TextWrapMode::Truncate), width, style)
    };
    let action = text(
        RichText::new(tr!("sidebar.place_instance")).semibold(),
        egui::TextStyle::Small,
        rect.width() * 0.3,
    );
    let action_rect = Align2::RIGHT_CENTER.anchor_size(
        egui::pos2(rect.right() - 10., center.y),
        action.size() + egui::vec2(16., 10.),
    );
    let x = rect.left() + 46.;
    let name_width = (action_rect.left() - x - 8.).max(0.);
    let title = text(
        RichText::new(name).semibold(),
        egui::TextStyle::Body,
        name_width,
    );
    let truncated = title.elided;
    let detail = text(RichText::new(instances), egui::TextStyle::Small, name_width);
    let y = center.y - (title.size().y + detail.size().y + 2.) * 0.5;
    let detail_y = y + title.size().y + 2.;
    painter.galley(egui::pos2(x, y), title, colors.ink);
    painter.galley(egui::pos2(x, detail_y), detail, colors.muted);
    painter.rect_filled(action_rect, 6, colors.subtle);
    painter.galley(action_rect.center() - action.size() * 0.5, action, colors.ink);

    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if truncated {
        response.on_hover_text(name)
    } else {
        response
    }
}

// The outer option records a click. Clearing removes only direct assignments,
// so a nested part resumes inheriting its parent's tag or stock.
fn assignment_choices<T: Copy + Ord>(
    ui: &mut egui::Ui,
    key: &'static str,
    mut choices: Vec<(T, String, Color32)>,
    current: Option<T>,
    can_clear: bool,
) -> Option<Option<T>> {
    ui.set_min_width(230.);
    ui.set_max_width(360.);
    let mut action = None;
    if ui
        .add_enabled(can_clear, egui::Button::new(tr!("common.clear")))
        .menu_activated()
    {
        action = Some(None);
        ui.close();
    }
    ui.separator();
    choices.sort_unstable_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
    let height = (ui.ctx().content_rect().height() * 0.5).min(320.);
    let list = restored_scroll_area(
        ui,
        key,
        egui::ScrollArea::vertical().id_salt(key).max_height(height),
    )
    .show(ui, |ui| {
        for (id, label, color) in choices {
            let button = egui::Button::new((stock_settings::wood_swatch(color), label))
                .selected(current == Some(id))
                .wrap();
            if ui.add(button).menu_activated() {
                action = Some(Some(id));
                ui.close();
            }
        }
    });
    remember_scroll(ui.ctx(), key, list.state.clamped_offset());
    action
}

impl BenchUpApp {
    pub(in crate::app) fn outliner_part_count(&self) -> usize {
        // A collapsed panel still draws its header without laying out the tree.
        let cached = &self.outliner_cache.total_parts;
        let revision = self.document_model.revision();
        if !self.document_model_dirty
            && let Some((stamp, count)) = cached.get()
            && stamp == revision
        {
            return count;
        }
        let model = &self.doc.model;
        let count = model
            .objects
            .values()
            .filter(|o| !has_nested_parts(model, o))
            .count();
        if !self.document_model_dirty {
            cached.set(Some((revision, count)));
        }
        count
    }

    pub(super) fn parts_header_controls(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let mut toggle = Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 30.));
        if self.main_section == MainSection::Design {
            let add = Rect::from_min_max(egui::pos2(rect.right() - HEADER_ACTION_SIZE, rect.top()), rect.max);
            toggle.max.x = add.left() - 4.;
            self.parts_add_menu(ui, add);
        }
        let mut controls = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(toggle)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        controls.spacing_mut().interact_size.y = toggle.height();
        crate::theme::select_box("parts_grouping")
            .width(toggle.width())
            .selected_text(self.parts_grouping.label())
            .show_ui(&mut controls, |ui| {
                for grouping in PartsGrouping::ALL {
                    ui.selectable_value(&mut self.parts_grouping, grouping, grouping.label());
                }
            })
            .response
            .on_hover_cursor(egui::CursorIcon::Default);
    }

    pub(super) fn parts_add_menu(&mut self, ui: &mut egui::Ui, rect: Rect) {
        self.component_library_open = Self::add_library_menu(
            ui,
            rect,
            "parts_add",
            tr!("outliner.place_component"),
            self.component_library_open,
            |ui, height, focus| self.component_library(ui, height, focus),
        );
    }

    pub(in crate::app) fn add_library_menu(
        ui: &mut egui::Ui,
        rect: Rect,
        button_id: &'static str,
        label: &'static str,
        was_open: bool,
        contents: impl FnOnce(&mut egui::Ui, f32, bool),
    ) -> bool {
        let button = header_add_button(ui, rect, button_id, label, was_open);
        if !button.enabled() {
            return false;
        }
        let mut open = was_open ^ button.clicked();
        let focus_search = button.clicked() && open && !ui.input(|i| i.has_touch_screen());
        let screen = ui.ctx().content_rect();
        let width = (screen.width() - 36.).clamp(1., 336.);
        crate::menu::popup(&button)
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .gap(5.)
            .width(width + 24.)
            .frame(crate::menu::frame(ui, 12))
            .accessible_name(label)
            .show(|ui| {
                ui.set_width(width);
                contents(ui, (screen.height() * 0.48).min(320.), focus_search);
            });
        open
    }

    pub(in crate::app) fn library_search(
        ui: &mut egui::Ui,
        hint: &'static str,
        query: &mut String,
        focus_search: bool,
    ) -> egui::Response {
        let colors = crate::theme::ControlPalette::for_ui(ui);
        let clear_slot = egui::IdSalt::new("clear_component_search");
        let field = list_section::search_field(
            ui,
            hint,
            egui::TextEdit::singleline(&mut *query)
                .return_key(None)
                .suffix(
                    egui::Atom::custom(clear_slot, Vec2::splat(24.))
                        .atom_align(Align2::CENTER_CENTER),
                ),
        );
        let clear_rect = field.rect(clear_slot);
        let mut search = field.response.accessible_name(hint);
        if !query.is_empty()
            && let Some(rect) = clear_rect
        {
            let label = tr!("common.clear_search");
            let icon = egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
                icons::sized_line_icon(
                    ui.painter(),
                    args.rect.center(),
                    "close",
                    colors.muted,
                    20.,
                );
            });
            if ui
                .place(
                    rect,
                    egui::Button::new(icon)
                        .frame_when_inactive(false)
                        .corner_radius(6),
                )
                .accessible_name(label)
                .on_hover_text(label)
                .clicked()
            {
                query.clear();
                search.mark_changed();
                search.request_focus();
            }
        }
        if focus_search {
            search.request_focus();
        }
        search
    }

    fn component_library(&mut self, ui: &mut egui::Ui, list_height: f32, focus_search: bool) {
        const SCROLL_KEY: &str = "parts/component_library";
        let colors = crate::theme::ControlPalette::for_ui(ui);
        ui.text_label(
            RichText::new(tr!("outliner.place_component"))
                .size(text_size::TITLE)
                .semibold(),
        );

        let mut definitions = BTreeMap::new();
        for object in self.doc.model.objects.values() {
            if let ObjectKind::Component { definition } = object.kind {
                let entry = definitions.entry(definition).or_insert((object, 0));
                entry.1 += 1;
            }
        }
        if definitions.is_empty() {
            ui.add_space(4.);
            ui.text_strong(tr!("sidebar.no_components_yet"));
            ui.text_small(
                RichText::new(tr!("sidebar.select_geometry_and_choose_create_component_from_the"))
                    .color(colors.muted),
            );
            return;
        }

        ui.text_small(RichText::new(tr!("outliner.component_placement_help")).color(colors.muted));
        ui.add_space(8.);
        let search = Self::library_search(
            ui,
            tr!("sidebar.search_components"),
            &mut self.component_filter,
            focus_search,
        );
        ui.add_space(4.);
        ui.separator();

        let mut rows: Vec<_> = definitions
            .into_iter()
            .filter(|(_, (object, _))| {
                searchable_selector::matches_query(&object.name, &self.component_filter)
            })
            .collect();
        rows.sort_by_cached_key(|(_, (object, _))| (object.name.to_lowercase(), object.id));

        let mut results = restored_scroll_area(
            ui,
            SCROLL_KEY,
            egui::ScrollArea::vertical()
                .id_salt(SCROLL_KEY)
                .auto_shrink([false, true])
                .max_height(list_height),
        );
        if search.changed() {
            results = results.vertical_scroll_offset(0.);
        }
        let keyboard_place = rows.len() == 1
            && search.has_focus()
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let results = results.show(ui, |ui| {
            if rows.is_empty() {
                ui.add_space(6.);
                ui.text_strong(tr!("sidebar.no_matching_components"));
                ui.text_small(
                    RichText::new(tr!("sidebar.try_another_name_or_clear_the_search_to"))
                        .color(colors.muted),
                );
                ui.add_space(6.);
            }
            ui.spacing_mut().item_spacing.y = 2.;
            let mut selected = None;
            for (definition, (object, count)) in rows {
                if component_library_row(ui, definition, &object.name, count).clicked()
                    || keyboard_place
                {
                    selected = Some(object.id);
                }
            }
            selected
        });
        remember_scroll(ui.ctx(), SCROLL_KEY, results.state.clamped_offset());
        if let Some(id) = results.inner {
            self.begin_component_placement(id, ui.ctx());
            ui.close();
        }
    }

    pub(in crate::app) fn parts_search_input(&mut self) -> ListSearch<'_> {
        ListSearch::new(
            OUTLINER_SEARCH_ID,
            if self.main_section == MainSection::Assembly {
                tr!("assembly.search")
            } else {
                tr!("design.find_part")
            },
            &mut self.outliner_filter,
        )
        .with_focus(std::mem::take(&mut self.focus_outliner_search))
        .with_help(tr!("outliner.find_groups_and_components_at_any_depth_by"))
    }

    #[cfg(test)]
    pub(in crate::app) fn outliner_contents(&mut self, ui: &mut egui::Ui, fill_pane: bool) {
        self.parts_search_input().show(ui);
        self.outliner_rows(ui, fill_pane, None);
    }

    pub(in crate::app) fn outliner_rows(
        &mut self,
        ui: &mut egui::Ui,
        fill_pane: bool,
        reveal: Option<u64>,
    ) {
        let show_geometry = self.show_outliner_geometry();
        let colors = Palette::for_ui(ui);
        let text_colors = PartsTextColors::for_ui(ui);
        let revision = self.document_revision(ui.ctx());
        self.outliner_cache
            .entities
            .update_for_revision(&self.doc.model, revision);
        self.outliner_cache.update_shared(
            self.document_model.shared(),
            revision,
            &self.outliner_filter,
        );
        self.outliner_cache.measurements_for_revision(revision);
        let roots = &self.outliner_cache.roots;
        let siblings = self
            .doc
            .model
            .edit_context
            .and_then(|id| self.doc.model.objects.get(&id))
            .map_or(roots, |object| &object.entities);
        let names: BTreeSet<_> = self
            .selected
            .intersection(siblings)
            .filter_map(|id| self.doc.model.objects.get(id))
            .map(|object| object.name.as_str())
            .filter(|name| !name.trim().is_empty())
            .collect();
        let identical: Vec<_> = if names.is_empty() {
            Vec::new()
        } else {
            siblings
                .difference(&self.selected)
                .filter(|id| {
                    !self.outliner_cache.entities.get(**id).hidden
                        && self
                            .doc
                            .model
                            .objects
                            .get(*id)
                            .is_some_and(|object| names.contains(object.name.as_str()))
                })
                .copied()
                .collect()
        };
        let selected = self
            .selected
            .iter()
            .filter(|&id| self.doc.model.objects.contains_key(id))
            .count();
        ui.horizontal(|ui| {
            let summary = if selected == 0 {
                tr!("app.nothing_selected").to_owned()
            } else {
                tr!("design.parts_selected", count = selected)
            };
            let action = tr!("design.select_identical");
            let text_width = |ui: &egui::Ui, text: &str| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let galley = ui
                    .painter()
                    .layout_no_wrap(text.into(), font, Color32::WHITE);
                galley.size().x.ceil()
            };
            // Both texts share the row. The count gives way only beyond half of it,
            // and the action elides in whatever remains.
            let available = (ui.available_width() - ui.spacing().item_spacing.x).max(0.);
            let action_width = text_width(ui, action);
            let summary_width =
                text_width(ui, &summary).min((available - action_width).max(available * 0.5));
            ui.scope(|ui| {
                ui.set_max_width(summary_width);
                ui.add(
                    crate::natural_text::Label::new(
                        RichText::new(summary).color(text_colors.muted),
                    )
                    .truncate(),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let elided = ui.available_width() < action_width;
                let enabled = !identical.is_empty();
                ui.visuals_mut().hyperlink_color = if enabled {
                    colors.accent
                } else {
                    text_colors.muted
                };
                let mut response = ui.add_enabled(enabled, egui::Link::new(action));
                if elided {
                    response = response
                        .on_hover_text(action)
                        .on_disabled_hover_text(action);
                }
                if response.clicked() {
                    self.selected.extend(identical);
                    self.hover = None;
                }
            });
        });
        if roots.is_empty()
            || (!show_geometry && !roots.iter().any(|id| self.doc.model.objects.contains_key(id)))
        {
            crate::empty_state::EmptyState::empty_parts().show(ui);
            return;
        }
        let filtered_objects = &self.outliner_cache.filtered_objects;
        if filtered_objects.as_ref().is_some_and(BTreeSet::is_empty) {
            crate::empty_state::EmptyState::new(
                tr!("outliner.no_matching_objects"),
                tr!("outliner.try_another_name_or_clear_the_search_to"),
            )
            .show(ui);
            return;
        }
        let hover_id = ui.scope_id().with("outliner_drag_hover");
        let assign_on_drop = matches!(self.main_section, MainSection::Design | MainSection::CutList)
            && self.history_preview.is_none()
            && self.shared_edit_allowed(ui.ctx());
        let mut tree = Outliner {
            model: &self.doc.model,
            stock: &self.general_settings.stock,
            materials: &self.outliner_cache.materials,
            part_counts: &self.outliner_cache.part_counts,
            measurements: &mut self.outliner_cache.measurements,
            units: self.doc.display.units,
            grouping: self.parts_grouping,
            assign_on_drop,
            show_geometry,
            paint: &self.outliner_cache.paint,
            filtered_objects: filtered_objects.as_ref(),
            selected: &self.selected,
            constraints: self.relationships.as_deref_mut(),
            reveal,
            entities: &self.outliner_cache.entities,
            action: None,
            hover: None,
            context_menu: None,
            drop: None,
            drop_hover: None,
            drag_hover: ui
                .ctx()
                .data(|data| data.get_temp::<Option<OutlinerDragHover>>(hover_id))
                .flatten(),
        };
        // Keep search outside the bounded tree viewport so it stays visible while browsing objects.
        let tree_height = if fill_pane {
            ui.available_height()
        } else {
            (ui.clip_rect().bottom() - ui.cursor().min.y).clamp(60., 480.)
        };
        let scroll = restored_scroll_area(
            ui,
            "outliner_tree",
            egui::ScrollArea::vertical()
                .id_salt("outliner_tree")
                .max_height(tree_height)
                .auto_shrink([false, !fill_pane]),
        )
        .horizontal_scroll_offset(0.)
        .show(ui, |ui| {
            let spacing = ui.spacing_mut();
            spacing.indent = 20.;
            spacing.interact_size.y = PART_ROW_HEIGHT;
            spacing.item_spacing.y = PART_ROW_GAP;
            ui.visuals_mut().indent_has_left_vline = true;
            let right_edge = ui.max_rect().right().min(ui.clip_rect().right());
            tree.level(ui, roots, None, right_edge);
            tree.root_drop_target(ui);
            if egui::DragAndDrop::has_payload_of_type::<OutlinerDrag>(ui.ctx())
                && let Some(pointer) = ui.input(|input| input.pointer.hover_pos())
            {
                let clip = ui.clip_rect();
                if ui.input(|input| input.pointer.primary_down())
                    && clip.contains(pointer)
                    && ui.min_rect().contains(pointer)
                {
                    let edge = 28.;
                    let speed = ((clip.top() + edge - pointer.y).max(0.)
                        - (pointer.y - (clip.bottom() - edge)).max(0.))
                        * 12.;
                    if speed != 0. {
                        let dt = ui.input(|input| input.stable_dt.min(0.05));
                        ui.scroll_with_delta_animation(
                            egui::vec2(0., speed * dt),
                            egui::style::ScrollAnimation::none(),
                        );
                        ui.ctx().request_repaint();
                    }
                }
            }
        });
        remember_scroll(ui.ctx(), "outliner_tree", scroll.state.clamped_offset());
        let Outliner {
            action,
            hover,
            context_menu,
            drop,
            drop_hover,
            drag_hover,
            ..
        } = tree;
        let drag_hover = drag_hover.filter(|hover| {
            drop_hover == Some(hover.id)
                && ui.input(|i| i.pointer.primary_down())
                && egui::DragAndDrop::has_payload_of_type::<OutlinerDrag>(ui.ctx())
        });
        ui.ctx()
            .data_mut(|data| data.insert_temp(hover_id, drag_hover));
        self.outliner_hover.extend(hover);
        if let Some(payload) = egui::DragAndDrop::payload::<OutlinerDrag>(ui.ctx())
            && let Some(pointer) = ui.ctx().pointer_interact_pos()
        {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                ui.scope_id().with("outliner_drag_label"),
            ));
            let colors = Palette::for_ui(ui);
            let label = tr!("outliner.drag_move_objects", count = payload.ids.len());
            let text = painter.layout_no_wrap(
                label,
                FontId::proportional(text_size::SECONDARY),
                colors.ink,
            );
            let rect = Rect::from_min_size(
                pointer + egui::vec2(16., 16.),
                text.size() + egui::vec2(16., 10.),
            );
            painter.rect_filled(rect, 4, colors.paper);
            painter.galley(rect.min + egui::vec2(8., 5.), text, colors.ink);
        }
        if let Some(drop) = drop {
            self.apply_outliner_drop(drop, ui.ctx());
            return;
        }
        match action {
            Some(OutlinerAction::Row(action)) => self.apply_outliner_action(action, ui.ctx()),
            Some(OutlinerAction::RootGeometry(ids)) => {
                self.navigate_context(None, ui.ctx());
                self.selected = ids.into_iter().collect();
                self.prune_design_machining_selection(ui.ctx());
            }
            None => {}
        }
        if let Some((target, response)) = context_menu {
            if response.secondary_clicked() {
                match target {
                    OutlinerMenuTarget::Entity(id) => {
                        if !self.prepare_outliner_selection(id, ui.ctx()) {
                            return;
                        }
                        self.select_context_target(Some(id));
                    }
                    OutlinerMenuTarget::RootGeometry => self.set_tool(Tool::Select),
                }
                self.context_position = None;
            }
            self.context_menu_with(&response, |app, ui| {
                let cut_list = app.main_section == MainSection::CutList;
                if let OutlinerMenuTarget::Entity(id) = target {
                    if matches!(app.main_section, MainSection::Design | MainSection::CutList)
                        && app.doc.model.objects.contains_key(&id)
                        && app.selected.contains(&id)
                    {
                        app.part_assignment_menus(ui);
                    }
                    if !cut_list {
                        app.outliner_joint_delete_items(ui, id);
                    }
                }
                let geometry = matches!(target, OutlinerMenuTarget::RootGeometry);
                let has_children = geometry
                    || app.selected.iter().any(|&id| {
                        has_outliner_children(&app.doc.model, id, show_geometry)
                    });
                if cut_list && (!has_children || app.outliner_cache.filtered_objects.is_some()) {
                    return;
                }
                ui.separator();
                for (label, open) in [
                    (tr!("outliner.expand_children"), true),
                    (tr!("outliner.collapse_children"), false),
                ] {
                    if ui
                        .add_enabled(has_children, Self::menu_item_button(ui, label, None))
                        .clicked()
                    {
                        if geometry {
                            set_section_open(ui.ctx(), ROOT_GEOMETRY_SECTION, open);
                        }
                        app.set_outliner_children_open(ui.ctx(), open);
                        ui.close();
                    }
                }
            });
        }
    }

    fn assignment_submenu(
        ui: &mut egui::Ui,
        label: &str,
        icon: &'static str,
        editable: bool,
        empty_hint: Option<&str>,
        contents: impl FnOnce(&mut egui::Ui),
    ) {
        if editable && empty_hint.is_none() {
            Self::menu_submenu(ui, label, Some(icon), contents);
        } else {
            let button = Self::menu_item_button(ui, label, Some(icon))
                .right_text(crate::menu::submenu_arrow());
            let response = ui.add_enabled(false, button);
            if let Some(hint) = empty_hint {
                response.on_disabled_hover_text(hint);
            }
        }
    }

    pub(in crate::app) fn part_assignment_menus(&mut self, ui: &mut egui::Ui) {
        let model = &self.doc.model;
        let editable = self.selected_part_edit_allowed(ui.ctx())
            && self.selected.iter().all(|&id| {
                model.objects.contains_key(&id) && model.entity_in_context(id) == Some(id)
            });
        ui.separator();
        let mut tag = None;
        let mut material = None;
        let catalog = &self.general_settings.stock;
        Self::assignment_submenu(
            ui,
            tr!("sidebar.tags"),
            "tags",
            editable,
            model.tags.is_empty().then(|| tr!("tag_menu.no_tags_yet")),
            |ui| {
                let current = materials_sidebar::common(
                    self.selected
                        .iter()
                        .map(|&id| model.inherited_tag(id).map(|tag| tag.id)),
                )
                .flatten();
                let clear = self
                    .selected
                    .iter()
                    .any(|id| model.entity_tags.contains_key(id));
                let choices = model
                    .tags
                    .values()
                    .map(|tag| {
                        let [r, g, b] = tag.color;
                        (tag.id, tag.name.clone(), Color32::from_rgb(r, g, b))
                    })
                    .collect();
                tag = assignment_choices(ui, "outliner/assign_tag", choices, current, clear);
            },
        );
        let available = !model.stock_materials.is_empty() || !catalog.wood.is_empty();
        Self::assignment_submenu(
            ui,
            tr!("sidebar.materials"),
            "materials",
            editable,
            (!available).then(|| tr!("design.no_project_materials")),
            |ui| {
                let current = materials_sidebar::common(
                    self.selected
                        .iter()
                        .map(|&id| materials_sidebar::inherited_material(model, id).0),
                )
                .flatten();
                let clear = self.selected.iter().any(|id| {
                    let object = &model.objects[id];
                    object.stock_material_id.is_some() || object.stock_material.is_some()
                });
                let choices = self
                    .available_stock_materials()
                    .into_iter()
                    .map(|(id, stock)| {
                        (
                            id,
                            selection_toolbar::material_label(&stock, self.doc.display.units),
                            catalog.wood_color(Some(id), &stock),
                        )
                    })
                    .collect();
                material =
                    assignment_choices(ui, "outliner/assign_material", choices, current, clear);
            },
        );
        if let Some(tag) = tag {
            self.apply_outliner_drop(
                OutlinerDrop {
                    ids: self.selected.clone(),
                    target: OutlinerDropTarget::Tag(tag),
                },
                ui.ctx(),
            );
        } else if let Some(material) = material {
            let parts: Vec<_> = self.selected.iter().copied().collect();
            self.assign_design_material(&parts, material, ui.ctx());
        }
    }

    fn show_outliner_geometry(&self) -> bool {
        !matches!(self.main_section, MainSection::CutList | MainSection::Estimate)
    }

    fn set_outliner_children_open(&self, ctx: &egui::Context, open: bool) {
        let show_geometry = self.show_outliner_geometry();
        let objects = &self.doc.model.objects;
        let mut pending: Vec<_> = if self.selected.len() <= objects.len() {
            self.selected
                .iter()
                .filter(|id| objects.contains_key(*id))
                .copied()
                .collect()
        } else {
            objects
                .keys()
                .filter(|id| self.selected.contains(*id))
                .copied()
                .collect()
        };
        let mut visited = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !visited.insert(id) {
                continue;
            }
            if show_geometry || has_outliner_children(&self.doc.model, id, false) {
                set_section_open(ctx, &format!("outliner_object/{id}"), open);
            }
            // Walk objects only; large meshes need no per-entity expansion state.
            pending.extend(
                objects[&id]
                    .entities
                    .iter()
                    .filter(|id| objects.contains_key(*id))
                    .copied(),
            );
        }
        ctx.request_repaint();
    }

    fn apply_outliner_drop(&mut self, drop: OutlinerDrop, ctx: &egui::Context) {
        let before = self.doc.model.clone();
        let label = match drop.target {
            OutlinerDropTarget::Tag(tag) => {
                if let Err(message) = self.doc.model.assign_tag(&drop.ids, tag) {
                    self.say(ctx, message);
                    return;
                }
                if tag.is_some() {
                    tr!("tag_menu.assign_tag")
                } else {
                    tr!("tag_menu.unassign_tag")
                }
            }
            OutlinerDropTarget::Material(material) => {
                for id in &drop.ids {
                    let part = self.doc.model.objects.get_mut(id).unwrap();
                    part.stock_material_id = material.as_ref().and_then(|(id, _)| *id);
                    part.stock_material = material
                        .as_ref()
                        .and_then(|(id, stock)| id.is_none().then(|| stock.clone()));
                }
                tr!("app.assign_stock_material")
            }
            OutlinerDropTarget::Hierarchy { parent, before: insertion } => {
                match self.doc.model.move_objects_before(&drop.ids, parent, insertion) {
                    Ok(ids) => {
                        let changed = self.doc.model != before;
                        self.navigate_context(parent, ctx);
                        self.outliner_hover.clear();
                        if changed {
                            self.finish_edit(tr!("outliner.move_objects"), before, ctx);
                        }
                        self.selected = ids;
                    }
                    Err(message) => self.say(ctx, message),
                }
                return;
            }
        };
        if self.doc.model != before {
            self.finish_context_state_edit(label, before, ctx);
            self.outliner_hover.clear();
            ctx.request_repaint();
        }
    }

    fn apply_outliner_action(&mut self, action: OutlinerRowAction, ctx: &egui::Context) {
        let id = action.id;
        if !self.doc.model.contains_entity(&id) {
            return;
        }
        let anchor = self.outliner_anchor.filter(|anchor| {
            self.doc.model.contains_entity(anchor)
                && self.doc.model.parent(*anchor) == self.doc.model.parent(id)
        });
        if !self.prepare_outliner_selection(id, ctx) {
            return;
        }
        if action.range {
            let anchor = anchor.unwrap_or(id);
            let range = self.outliner_range(anchor, id, ctx);
            if !action.additive {
                self.selected.clear();
            }
            self.selected.extend(range);
            // Keep the anchor fixed while Shift-click adjusts the end of the range.
            self.outliner_anchor = Some(anchor);
        } else if !action.additive {
            self.selected = BTreeSet::from([id]);
            self.outliner_anchor = Some(id);
        } else {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.outliner_anchor = Some(id);
        }
        self.prune_design_machining_selection(ctx);
        self.hover = None;
        ctx.request_repaint();
    }

    fn outliner_range(&mut self, anchor: u64, target: u64, ctx: &egui::Context) -> BTreeSet<u64> {
        let show_geometry = self.show_outliner_geometry();
        let revision = self.document_revision(ctx);
        let model = &self.doc.model;
        let cache = &mut self.outliner_cache;
        cache.update(model, revision, &self.outliner_filter);
        cache.measurements_for_revision(revision);
        let siblings = model
            .edit_context
            .map(|id| model.objects[&id].entities.clone())
            .unwrap_or_else(|| model.root_entities());
        let visible = cache.filtered_objects.as_ref();
        let grouping = self.parts_grouping;
        let mut groups = part_groups(
            model,
            &siblings,
            model.edit_context,
            grouping,
            &cache.materials,
            &mut cache.measurements,
            visible,
        );
        if visible.is_none() && show_group_headings(grouping, model.edit_context, groups.len()) {
            ctx.data_mut(|data| {
                let sections = &data.get_temp_mut_or_default::<SectionMemory>(section_memory_id()).0;
                groups.retain(|group, ids| {
                    let key = group.section_key(model.edit_context, ids);
                    sections.get(&key).copied().unwrap_or(true)
                });
            });
        }
        let mut order: Vec<_> = groups.into_values().flatten().collect();
        if show_geometry
            && visible.is_none()
            && (model.edit_context.is_some()
                || remembered_section_open(ctx, ROOT_GEOMETRY_SECTION).unwrap_or(false))
        {
            // Include offscreen rows from the same virtualized geometry list.
            let geometry = siblings.into_iter().filter(|id| !model.objects.contains_key(id));
            if grouping == PartsGrouping::Tags {
                for (group, ids) in tag_groups(model, model.edit_context, geometry) {
                    let key = group.geometry_key(model.edit_context, &ids);
                    if remembered_section_open(ctx, &key).unwrap_or(true) {
                        order.extend(ids);
                    }
                }
            } else {
                order.extend(geometry);
            }
        }
        let start = order.iter().position(|id| *id == anchor);
        let end = order.iter().position(|id| *id == target);
        match (start, end) {
            (Some(a), Some(b)) => order[a.min(b)..=a.max(b)].iter().copied().collect(),
            _ => BTreeSet::from([target]),
        }
    }

    pub(crate) fn prepare_outliner_selection(&mut self, id: u64, ctx: &egui::Context) -> bool {
        if !self.doc.model.contains_entity(&id) {
            return false;
        }
        if self.main_section == MainSection::Design {
            let revision = self.document_revision(ctx);
            self.shaping_lists.update_drills(&self.doc.model, revision);
            if self.design_machining_geometry(id) {
                return false;
            }
        }
        let parent = self.doc.model.parent(id);
        // Joinery can scope the viewport to an assembly to select its parts.
        // Selecting raw geometry inside an object would open it for editing.
        if !self.part_edit_mode_available()
            && parent.is_some()
            && !self.doc.model.objects.contains_key(&id)
        {
            return false;
        }
        if parent.is_some_and(|parent| self.doc.model.is_locked(parent)) {
            self.say(
                ctx,
                tr!("outliner.unlock_the_parent_object_before_selecting_its_contents"),
            );
            return false;
        }
        if parent.is_some_and(|parent| self.doc.model.is_hidden(parent)) {
            self.say(
                ctx,
                tr!("outliner.unhide_the_parent_object_before_selecting_its_contents"),
            );
            return false;
        }
        if self.doc.model.edit_context != parent {
            self.navigate_context(parent, ctx);
        } else {
            self.set_tool(Tool::Select);
        }
        ctx.request_repaint();
        true
    }
}

#[cfg(test)]
#[test]
fn compact_units_keep_thin_parts_distinct_from_zero() {
    use benchup_core::{LengthUnit, UnitSettings};
    let mut units = UnitSettings::default();
    units.length = LengthUnit::Meters;
    assert_eq!(format_row_size([0.5, 0.36, 0.018], units), "0.5 × 0.4 × 0.018");
    assert_eq!(format_compact_length(0., units), "0");
    units.length = LengthUnit::Feet;
    assert_eq!(format_compact_length(0.01 * units.length.factor(), units), "0.01");
    units.length = LengthUnit::Inches;
    assert_eq!(format_compact_length(units.length.factor() / 32., units), "0.031");
    units.length = LengthUnit::Millimeters;
    assert_eq!(format_compact_length(0.018, units), "18");
}
