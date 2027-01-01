//! Object membership and geometry clipboard operations. Geometry uses independent
//! vertices inside each object, so drawing outside a group cannot alter its contents.
use crate::{DVec3, Model};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectKind {
    Group,
    /// Copies retain their definition identity. Exploding detaches an instance.
    Component {
        definition: uuid::Uuid,
    },
}

/// A purchasing material definition shared by ID within a document.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StockMaterial {
    pub name: String,
    /// Thickness, width and length in tenths of a millimetre.
    pub dimensions: [u64; 3],
    /// Wood species key (see `wood_species`), when the stock is a known wood. The app's
    /// purchasing catalog is authoritative for the stock it lists; this carries the
    /// species of stock that only the project knows, such as stock an agent created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub species: Option<String>,
}

/// The faces a timber is laid out from, as outward directions in the part's
/// own frame, so they follow it when it moves or is copied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceFaces {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary: Option<DVec3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary: Option<DVec3>,
    /// The end that lengths are measured from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_end: Option<DVec3>,
}

impl ReferenceFaces {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub surface_treatment: crate::surface_treatment::Settings,
    /// Distinguishes an explicit all-disabled override from an unconfigured object.
    #[serde(default)]
    pub surface_treatment_customized: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_material: Option<StockMaterial>,
    /// Stable purchasing-material reference. `stock_material` is legacy input
    /// migrated by the application when the reusable catalog becomes available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_material_id: Option<crate::MaterialId>,
    /// Extra blank length for workshop cuts, in tenths of a millimetre.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cut_allowance_tenths_mm: u32,
    /// Sibling display position in the Outliner; older models use entity IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outliner_order: Option<u64>,
    #[serde(default)]
    pub transform: Option<crate::InstanceTransform>,
    /// Unoriented axis in the object's local frame, shared by linked instances.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) grain_axis: Option<DVec3>,
    /// Local axes of existing cuts, captured when the board rotates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) joinery_axes: Option<glam::DMat3>,
    #[serde(default, skip_serializing_if = "ReferenceFaces::is_empty")]
    pub reference_faces: ReferenceFaces,
    pub kind: ObjectKind,
    pub entities: BTreeSet<u64>,
    /// Stable definition entity -> this instance's entity, retained by copies.
    #[serde(default)]
    #[serde(deserialize_with = "crate::document::deserialize_map_or_empty_sequence")]
    pub definition_entities: BTreeMap<u64, u64>,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

impl Object {
    pub fn cut_allowance_from_mm(mm: f64) -> Option<u32> {
        let tenths = (mm * 10.).round();
        (mm >= 0. && tenths <= f64::from(u32::MAX)).then_some(tenths as u32)
    }

    pub fn cut_allowance_mm(&self) -> f64 {
        f64::from(self.cut_allowance_tenths_mm) / 10.
    }

    pub fn grain_axis(&self) -> Option<DVec3> {
        self.grain_axis
    }

    pub fn world_grain_axis(&self) -> Option<DVec3> {
        (self.transform.unwrap_or_default().linear() * self.grain_axis?).try_normalize()
    }

    pub fn surface_treatment_override(&self) -> Option<&crate::surface_treatment::Settings> {
        // Preserve non-default configurations saved before the override flag existed.
        (self.surface_treatment_customized
            || self.surface_treatment != crate::surface_treatment::Settings::default())
        .then_some(&self.surface_treatment)
    }
}

impl Model {
    /// A board object contains its own faces and edges directly.
    pub fn is_board_object(&self, id: u64) -> bool {
        self.objects.get(&id).is_some_and(|object| {
            object.entities.iter().all(|e| self.faces.contains_key(e) || self.edges.contains_key(e))
                && object.entities.iter().any(|e| self.faces.contains_key(e))
        })
    }

    /// Assign an unoriented direction measured in world coordinates.
    pub fn set_grain_direction(
        &mut self,
        id: u64,
        direction: Option<DVec3>,
    ) -> Result<(), &'static str> {
        self.set_grain_at_depth(id, direction, false)
    }

    /// `any_depth` also accepts a part nested below the current editing level.
    fn set_grain_at_depth(
        &mut self,
        id: u64,
        direction: Option<DVec3>,
        any_depth: bool,
    ) -> Result<(), &'static str> {
        let object = self
            .objects
            .get(&id)
            .filter(|_| (any_depth || self.entity_in_context(id) == Some(id)) && !self.is_locked(id))
            .ok_or(tr!("core.objects.select_an_unlocked_part"))?;
        let axis = direction
            .map(|direction| -> Result<DVec3, &'static str> {
                let local = object.transform.unwrap_or_default().linear().inverse() * direction;
                let axis = local
                    .try_normalize()
                    .ok_or(tr!("core.objects.invalid_grain_direction"))?;
                let pivot = axis.abs().max_position();
                let axis = if axis[pivot] < 0. { -axis } else { axis };
                // Picking a parallel edge on a transformed copy is the same edit.
                Ok(object
                    .grain_axis
                    .filter(|previous| previous.dot(axis).abs() >= 1. - 1e-12)
                    .unwrap_or(axis))
            })
            .transpose()?;
        if object.grain_axis == axis {
            return Ok(());
        }
        if matches!(object.kind, ObjectKind::Component { .. }) {
            let kind = object.kind.clone();
            for peer in self.objects.values_mut().filter(|peer| peer.kind == kind) {
                peer.grain_axis = axis;
            }
        } else if self.edit_context.is_some() {
            self.edit_in_context(|contents| {
                contents.objects.get_mut(&id).unwrap().grain_axis = axis;
                Ok(())
            })?;
        } else {
            self.objects.get_mut(&id).unwrap().grain_axis = axis;
        }
        Ok(())
    }

    /// Give every part under `id` (and `id` itself) that has no grain direction
    /// the direction it is clearly longest along, slanted or not. Called when stock is
    /// assigned, so grain follows each part's length without a separate
    /// set_grain. Faces take the grain of the part that owns them, so an
    /// assembly's timbers and key each get their own direction rather than one
    /// for the wrapper. A direction that is already set, a near-cubic part (no
    /// axis 20% longer than the others) and a locked part are left alone.
    pub fn default_grain_to_longest_axis(&mut self, id: u64) {
        let parts: Vec<u64> = self
            .expand_entities(&BTreeSet::from([id]))
            .into_iter()
            .filter(|part| self.objects.contains_key(part))
            .collect();
        // Parts below the editing level cannot be reached while inside another object.
        let any_depth = self.edit_context.is_none();
        for part in parts {
            if self.objects[&part].grain_axis.is_some() {
                continue;
            }
            let world = [DVec3::X, DVec3::Y, DVec3::Z];
            let (mut axes, size) = if let Some(own) =
                crate::part_box::PartBox::smallest(self, &self.objects[&part].entities)
            {
                (own.axes, own.bounds.1 - own.bounds.0)
            } else if let Some((lo, hi)) = self.selection_bounds(&BTreeSet::from([part])) {
                (world, hi - lo)
            } else {
                continue;
            };
            let longest = size.abs().max_position();
            let others = (0..3)
                .filter(|&axis| axis != longest)
                .map(|axis| size[axis])
                .fold(0., f64::max);
            if size[longest] < others * 1.2 {
                continue;
            }
            // The smallest box of a tapered part may follow one tapered side.
            if let Some(near) = world.into_iter().find(|w| w.dot(axes[longest]).abs() > 0.999) {
                axes[longest] = near;
            }
            let axis = axes[longest];
            // Best effort: a part that cannot be edited here just keeps no grain.
            let _ = self.set_grain_at_depth(part, Some(axis), any_depth);
        }
    }

    pub fn object_stock_material<'a>(&'a self, object: &'a Object) -> Option<&'a StockMaterial> {
        if let Some(id) = object.stock_material_id {
            self.stock_materials.get(&id)
        } else {
            object.stock_material.as_ref()
        }
    }

    /// Upgrade old inline assignments once and refresh project stock definitions.
    /// A missing catalog item retains its project definition for portability.
    /// A stock of this species sized to the object (thickness <= width <= length): an existing one
    /// when its name, size and species match, otherwise a new one. `None` when the object has no size.
    pub fn species_stock(&mut self, object: u64, species: &crate::wood_species::WoodSpecies) -> Option<crate::MaterialId> {
        let (lo, hi) = self.selection_bounds(&BTreeSet::from([object]))?;
        let mut dimensions = (hi - lo).to_array().map(|v| (v * 10_000.).round() as u64); // metres -> tenths of a millimetre
        dimensions.sort_unstable();
        let stock = StockMaterial { name: species.label.into(), dimensions, species: Some(species.key.into()) };
        if let Some((&id, _)) = self.stock_materials.iter().find(|(_, existing)| **existing == stock) {
            return Some(id);
        }
        let id = crate::MaterialId::new_v4();
        self.stock_materials.insert(id, stock);
        Some(id)
    }

    pub fn sync_stock_materials(
        &mut self,
        catalog: &BTreeMap<crate::MaterialId, StockMaterial>,
    ) -> bool {
        let mut changed = false;
        for object in self.objects.values_mut() {
            if let Some(legacy) = object.stock_material.take() {
                if object.stock_material_id.is_none() {
                    let matches: Vec<_> = catalog
                        .iter()
                        .filter(|(_, value)| **value == legacy)
                        .map(|(id, _)| *id)
                        .collect();
                    let id = if matches.len() == 1 {
                        matches[0]
                    } else {
                        self.stock_materials
                            .iter()
                            .find(|(_, value)| **value == legacy)
                            .map(|(id, _)| *id)
                            .unwrap_or_else(crate::MaterialId::new_v4)
                    };
                    self.stock_materials.entry(id).or_insert(legacy);
                    object.stock_material_id = Some(id);
                }
                changed = true;
            }
            if let Some(id) = object.stock_material_id
                && let Some(material) = catalog.get(&id)
                && !self.stock_materials.contains_key(&id)
            {
                self.stock_materials.insert(id, material.clone());
                changed = true;
            }
        }
        for (id, definition) in &mut self.stock_materials {
            if let Some(material) = catalog.get(id)
                && definition != material
            {
                definition.clone_from(material);
                changed = true;
            }
        }
        changed
    }

    pub fn parent(&self, id: u64) -> Option<u64> {
        self.objects
            .values()
            .find(|o| o.entities.contains(&id))
            .map(|o| o.id)
    }
    pub fn root_entity(&self, mut id: u64) -> u64 {
        while let Some(parent) = self.parent(id) {
            id = parent;
        }
        id
    }
    fn inherited(&self, mut id: u64, state: &BTreeSet<u64>) -> bool {
        loop {
            if state.contains(&id) {
                return true;
            }
            let Some(parent) = self.parent(id) else {
                return false;
            };
            id = parent;
        }
    }
    pub fn is_hidden(&self, id: u64) -> bool {
        self.is_entity_hidden(id) || self.is_tag_hidden(id)
    }
    /// Every hidden entity, including contents of hidden or invisibly tagged
    /// objects. Resolve once before testing a whole model: `is_hidden` searches
    /// all objects for each ancestor of each queried entity.
    pub fn hidden_entities(&self) -> BTreeSet<u64> {
        let tagged = self
            .entity_tags
            .iter()
            .filter(|(_, tag)| self.tags.get(tag).is_some_and(|tag| !tag.visible))
            .map(|(id, _)| id);
        self.expand_entities(&self.hidden.iter().chain(tagged).copied().collect())
    }
    pub fn is_entity_hidden(&self, id: u64) -> bool {
        !self.hidden.is_empty() && self.inherited(id, &self.hidden)
    }
    pub fn is_locked(&self, id: u64) -> bool {
        !self.locked.is_empty() && self.inherited(id, &self.locked)
    }
    pub fn root_entities(&self) -> BTreeSet<u64> {
        let children: BTreeSet<_> = self
            .objects
            .values()
            .flat_map(|object| object.entities.iter().copied())
            .collect();
        self.edges
            .keys()
            .chain(self.faces.keys())
            .chain(self.objects.keys())
            .chain(self.dimensions.keys())
            .chain(self.texts.keys())
            .chain(self.guides.keys())
            .copied()
            .filter(|id| !children.contains(id))
            .collect()
    }
    pub fn selectable_entities(&self) -> BTreeSet<u64> {
        self.edit_context
            .and_then(|id| self.objects.get(&id))
            .map(|o| o.entities.clone())
            .unwrap_or_else(|| self.root_entities())
            .difference(&self.hidden_entities())
            .copied()
            .collect()
    }
    pub fn expand_entities(&self, roots: &BTreeSet<u64>) -> BTreeSet<u64> {
        let mut result = BTreeSet::new();
        let mut pending: Vec<_> = roots.iter().copied().collect();
        while let Some(id) = pending.pop() {
            if !self.contains_entity(&id) || !result.insert(id) {
                continue;
            }
            if let Some(object) = self.objects.get(&id) {
                pending.extend(&object.entities);
            }
        }
        result
    }
    pub(crate) fn boundary_edges(&self, faces: &BTreeSet<u64>) -> BTreeSet<u64> {
        self.boundary_edges_excluding(faces, &BTreeSet::new())
    }
    fn boundary_edges_excluding(
        &self,
        faces: &BTreeSet<u64>,
        selected: &BTreeSet<u64>,
    ) -> BTreeSet<u64> {
        let mut pairs: BTreeSet<_> = faces
            .iter()
            .filter_map(|id| self.faces.get(id))
            .flat_map(|face| std::iter::once(&face.vertices).chain(face.holes.iter()))
            .flat_map(|ring| {
                (0..ring.len()).map(|i| {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    (a.min(b), a.max(b))
                })
            })
            .collect();
        for edge in selected.iter().filter_map(|id| self.edges.get(id)) {
            pairs.remove(&(edge.a.min(edge.b), edge.a.max(edge.b)));
        }
        if pairs.is_empty() {
            return BTreeSet::new();
        }
        self.edges
            .values()
            .filter(|e| pairs.contains(&(e.a.min(e.b), e.a.max(e.b))))
            .map(|e| e.id)
            .collect()
    }
    pub fn drawing_edge(&self, id: u64) -> bool {
        self.parent(id).is_none()
            && !self.is_hidden(id)
            && !self.is_locked(id)
            && !self
                .faces
                .values()
                .filter(|f| self.is_locked(f.id) || self.is_hidden(f.id))
                .any(|f| self.boundary_edges(&BTreeSet::from([f.id])).contains(&id))
    }
    /// Snapshot drawing eligibility once before changing topology. Testing each
    /// edge separately repeatedly scans every protected face and all its edges
    /// on imports containing hidden groups.
    pub(crate) fn drawing_edges(&self) -> BTreeSet<u64> {
        let children: BTreeSet<_> = self
            .objects
            .values()
            .flat_map(|object| object.entities.iter().copied())
            .collect();
        let mut hidden_roots = self.hidden.clone();
        hidden_roots.extend(self.entity_tags.iter().filter_map(|(entity, tag)| {
            self.tags
                .get(tag)
                .is_some_and(|tag| !tag.visible)
                .then_some(*entity)
        }));
        let hidden = self.expand_entities(&hidden_roots);
        let locked = self.expand_entities(&self.locked);
        let protected_faces = self
            .faces
            .keys()
            .copied()
            .filter(|id| hidden.contains(id) || locked.contains(id))
            .collect();
        let protected_edges = self.boundary_edges(&protected_faces);
        self.edges
            .keys()
            .copied()
            .filter(|id| {
                !children.contains(id)
                    && !hidden.contains(id)
                    && !locked.contains(id)
                    && !protected_edges.contains(id)
            })
            .collect()
    }
    pub(crate) fn erasable_entities(&self, roots: &BTreeSet<u64>) -> BTreeSet<u64> {
        let locked = self.expand_entities(&self.locked);
        let roots = roots
            .iter()
            .copied()
            .filter_map(|id| {
                if self.edit_context.is_some() {
                    self.entity_in_context(id)
                } else {
                    Some(self.root_entity(id))
                }
            })
            .filter(|id| {
                !self
                    .expand_entities(&BTreeSet::from([*id]))
                    .iter()
                    .any(|id| locked.contains(id))
            })
            .collect();
        let mut ids = self.expand_entities(&roots);
        // A locked surface also protects its supporting boundary edges.
        let protected: BTreeSet<_> = self
            .faces
            .keys()
            .copied()
            .filter(|id| locked.contains(id))
            .collect();
        let protected_edges = self.boundary_edges(&protected);
        ids.retain(|id| !protected_edges.contains(id));
        ids
    }
    pub fn selection_locked(&self, ids: &BTreeSet<u64>) -> bool {
        if self.locked.is_empty() {
            return false;
        }
        !self
            .expand_entities(&self.locked)
            .is_disjoint(&self.expand_entities(ids))
    }
    pub fn selection_protected(&self, ids: &BTreeSet<u64>) -> bool {
        if self.locked.is_empty() {
            return false;
        }
        let expanded = self.expand_entities(ids);
        let locked = self.expand_entities(&self.locked);
        !locked.is_disjoint(&expanded)
            || self
                .faces
                .keys()
                .filter(|id| locked.contains(*id))
                .any(|id| {
                    !self
                        .boundary_edges(&BTreeSet::from([*id]))
                        .is_disjoint(&expanded)
                })
    }
    pub(crate) fn clean_entity_state(&mut self) {
        self.fittings.retain(|_, f| f.parts().all(|id| self.objects.contains_key(&id))
            && f.holes.iter().all(|id| self.faces.contains_key(id)));
        self.drill_patterns.retain(|_, p| p.members.iter().all(|id| self.faces.contains_key(id)));
        self.prune_constraints();
        self.routes.retain(|edge, _| self.edges.contains_key(edge));
        self.sync_dimensions();
        self.clean_wood_glue();
        self.face_colors.retain(|id, _| self.faces.contains_key(id));
        self.reference_images.retain(|id, _| self.faces.contains_key(id));
        let entities: BTreeSet<_> = self
            .edges
            .keys()
            .chain(self.faces.keys())
            .chain(self.objects.keys())
            .chain(self.dimensions.keys())
            .chain(self.texts.keys())
            .chain(self.guides.keys())
            .copied()
            .collect();
        self.entity_tags.retain(|id, _| entities.contains(id));
        self.hidden.retain(|id| entities.contains(id));
        self.locked.retain(|id| entities.contains(id));
        for object in self.objects.values_mut() {
            object.entities.retain(|id| entities.contains(id));
        }
    }
    /// Include face outlines without inventing fills that the user has erased.
    pub fn copy_entities(&self, roots: &BTreeSet<u64>) -> Self {
        let mut ids = self.expand_entities(roots);
        ids.extend(self.boundary_edges_excluding(&ids, &ids));
        fn subset<T: Clone>(source: &BTreeMap<u64, T>, ids: &BTreeSet<u64>) -> BTreeMap<u64, T> {
            ids.iter().filter_map(|id| source.get(id).map(|value| (*id, value.clone()))).collect()
        }
        // Machining, measurements and previews frequently copy just one board.
        // Clone the selected collections directly rather than cloning every
        // object and its settings before discarding most of the document.
        let mut copy = Self {
            connections: self.connections.iter()
                .filter(|(_, c)| c.members.iter().all(|id| ids.contains(id)))
                .map(|(id, c)| (*id, c.clone())).collect(),
            fittings: self.fittings.iter()
                .filter(|(_, f)| f.parts().all(|id| ids.contains(&id)) && f.holes.iter().all(|id| ids.contains(id)))
                .map(|(&id, f)| (id, f.clone())).collect(),
            drill_patterns: self.drill_patterns.iter()
                .filter(|(_, p)| p.members.iter().all(|id| ids.contains(id)))
                .map(|(&id, p)| (id, p.clone())).collect(),
            routes: self.routes.iter()
                .filter(|(edge, _)| ids.contains(edge) && self.route_board(**edge).is_none_or(|board| {
                    self.objects[&board].entities.is_subset(&ids)
                }))
                .map(|(&edge, settings)| (edge, settings.clone()))
                .collect(),
            routing_appearance: self.routing_appearance.subset(&ids),
            edges: subset(&self.edges, &ids),
            faces: subset(&self.faces, &ids),
            objects: subset(&self.objects, &ids),
            dimensions: subset(&self.dimensions, &ids),
            texts: subset(&self.texts, &ids),
            guides: subset(&self.guides, &ids),
            face_colors: subset(&self.face_colors, &ids),
            wood_glue: subset(&self.wood_glue, &ids),
            reference_images: subset(&self.reference_images, &ids),
            entity_tags: subset(&self.entity_tags, &ids),
            hidden: self.hidden.intersection(&ids).copied().collect(),
            locked: self.locked.intersection(&ids).copied().collect(),
            tags: self.tags.clone(),
            stock_materials: self.stock_materials.clone(),
            next_id: self.next_id,
            ..Default::default()
        };
        copy.image_assets = copy.reference_images.values().filter_map(|image|
            self.image_assets.get(&image.asset).map(|asset| (image.asset, asset.clone()))).collect();
        let used: BTreeSet<_> = copy.edges.values().flat_map(|e| [e.a, e.b]).collect();
        copy.vertices = subset(&self.vertices, &used);
        // Resolve attached positions against the complete source before the
        // second synchronization drops weights outside the copied selection.
        for dimension in copy.dimensions.values_mut() {
            let (a, b) = dimension.points(self);
            dimension.start.point = a;
            dimension.end.point = b;
            if let Some(vertex) = &mut dimension.vertex { vertex.point = vertex.position(self); }
        }
        for text in copy.texts.values_mut() { text.anchor.point = text.anchor.position(self); }
        copy.sync_dimensions();
        copy.face_colors.retain(|id, _| copy.faces.contains_key(id));
        copy.clean_entity_state();
        let used_tags: BTreeSet<_> = copy.entity_tags.values().copied().collect();
        copy.tags.retain(|id, _| used_tags.contains(id));
        let used_materials: BTreeSet<_> = copy
            .objects
            .values()
            .filter_map(|object| object.stock_material_id)
            .collect();
        copy.stock_materials
            .retain(|id, _| used_materials.contains(id));
        copy.edit_context = None;
        copy
    }
    /// Fresh IDs and vertices preserve overlapping pasted geometry and object isolation.
    pub fn paste_entities(&mut self, source: &Self, offset: DVec3) -> BTreeSet<u64> {
        if self.edit_context.is_some() {
            return self
                .edit_in_context(|model| Ok(model.paste_entities(source, offset)))
                .unwrap_or_default();
        }
        let Ok(source) = self.prepare_clipboard(source) else {
            return BTreeSet::new();
        };
        self.paste_mapped(&source, offset, true).0
    }
    pub(crate) fn paste_mapped(
        &mut self,
        source: &Self,
        offset: DVec3,
        existing_materials: bool,
    ) -> (BTreeSet<u64>, BTreeMap<u64, u64>) {
        if !offset.is_finite()
            || source
                .dimensions
                .values()
                .flat_map(|d| d.annotation_points(source))
                .chain(source.texts.values().flat_map(|t| t.layout(source)))
                .chain(source.guides.values().flat_map(|g| g.extent()))
                .any(|p| !(p + offset).is_finite() || (p + offset).abs().max_element() > 1e10)
            || source.vertices.values().any(|v| {
                !(v.position + offset).is_finite()
                    || (v.position + offset).abs().max_element() > 1e10
            })
        {
            return (BTreeSet::new(), BTreeMap::new());
        }
        self.next_id = self.next_id.max(source.next_id);
        let ids: BTreeMap<_, _> = source
            .vertices
            .keys()
            .chain(source.edges.keys())
            .chain(source.faces.keys())
            .chain(source.objects.keys())
            .chain(source.dimensions.keys())
            .chain(source.texts.keys())
            .chain(source.guides.keys())
            .map(|old| (*old, self.id()))
            .collect();
        let roots = source.root_entities().iter().map(|id| ids[id]).collect();
        for vertex in source.vertices.values() {
            let mut v = vertex.clone();
            v.id = ids[&v.id];
            v.position += offset;
            self.vertices.insert(v.id, v);
        }
        for edge in source.edges.values() {
            let mut e = edge.clone();
            e.id = ids[&e.id];
            e.a = ids[&e.a];
            e.b = ids[&e.b];
            self.edges.insert(e.id, e);
        }
        for face in source.faces.values() {
            let mut f = face.clone();
            f.id = ids[&f.id];
            for ring in std::iter::once(&mut f.vertices).chain(f.holes.iter_mut()) {
                for id in ring {
                    *id = ids[id];
                }
            }
            self.faces.insert(f.id, f);
        }
        for dimension in source.dimensions.values() {
            let mut dimension = dimension.clone();
            dimension.id = ids[&dimension.id];
            for anchor in dimension.anchors_mut() {
                anchor.point += offset;
                if anchor.weights.iter().all(|(id, _)| ids.contains_key(id)) {
                    for (id, _) in &mut anchor.weights {
                        *id = ids[id];
                    }
                } else {
                    anchor.weights.clear();
                }
            }
            self.dimensions.insert(dimension.id, dimension);
        }
        for text in source.texts.values() {
            let mut text = text.clone();
            text.id = ids[&text.id];
            text.anchor.point += offset;
            if text
                .anchor
                .weights
                .iter()
                .all(|(id, _)| ids.contains_key(id))
            {
                for (id, _) in &mut text.anchor.weights {
                    *id = ids[id];
                }
            } else {
                text.anchor.weights.clear();
            }
            self.texts.insert(text.id, text);
        }
        for (id, guide) in &source.guides {
            let mut guide = guide.clone();
            guide.shift(offset);
            self.guides.insert(ids[id], guide);
        }
        self.image_assets.extend(source.image_assets.clone());
        for (id, image) in &source.reference_images {
            let mut image = image.clone();
            image.vertices = image.vertices.map(|id| ids[&id]);
            self.reference_images.insert(ids[id], image);
        }
        for (id, color) in &source.face_colors {
            self.face_colors.insert(ids[id], *color);
        }
        for (id, coverage) in &source.wood_glue {
            if let Some(coverage) = coverage.remap(|id| ids.get(&id).copied()) {
                self.wood_glue.insert(ids[id], coverage);
            }
        }
        // When the definition already exists, its current materials take
        // precedence over an older clipboard snapshot of the same component.
        for object in source.objects.values().filter(|_| existing_materials) {
            let ObjectKind::Component { definition } = object.kind else {
                continue;
            };
            if let Some(existing) = self
                .objects
                .values()
                .find(|o| o.kind == (ObjectKind::Component { definition }))
            {
                for (key, source_id) in &object.definition_entities {
                    if !source.faces.contains_key(source_id) {
                        continue;
                    }
                    if let Some(existing_id) = existing.definition_entities.get(key) {
                        let target_id = ids[source_id];
                        if let Some(color) = self.face_colors.get(existing_id).copied() {
                            self.face_colors.insert(target_id, color);
                        } else {
                            self.face_colors.remove(&target_id);
                        }
                    }
                }
            }
        }
        for (id, material) in &source.stock_materials {
            self.stock_materials
                .entry(*id)
                .or_insert_with(|| material.clone());
        }
        for object in source.objects.values() {
            let mut o = object.clone();
            o.id = ids[&o.id];
            o.transform = Some(o.transform.unwrap_or_default().translated(offset));
            o.entities = o.entities.iter().map(|id| ids[id]).collect();
            o.definition_entities = o
                .definition_entities
                .iter()
                .map(|(key, id)| (*key, ids[id]))
                .collect();
            self.objects.insert(o.id, o);
        }
        for fitting in source.fittings.values() {
            if let Some(copy) = fitting.remap(&ids) {
                let key = self.id();
                self.fittings.insert(key, copy);
            }
        }
        for pattern in source.drill_patterns.values() {
            let Some(members) = pattern.members.iter().map(|id| ids.get(id).copied()).collect::<Option<Vec<_>>>() else { continue };
            if let Some(&leader) = members.first() {
                self.drill_patterns.insert(leader, crate::drill::Pattern { members, ..pattern.clone() });
            }
        }
        for (&edge, settings) in &source.routes {
            if let Some(&id) = ids.get(&edge) {
                self.routes.insert(id, settings.clone());
            }
        }
        for connection in source.connections.values() {
            if let (Some(a), Some(b)) = (
                ids.get(&connection.members[0]),
                ids.get(&connection.members[1]),
            ) {
                let mut connection = connection.clone();
                connection.members = [*a, *b];
                connection.entry_face = connection
                    .entry_face
                    .and_then(|face| ids.get(&face).copied());
                let id = self.id();
                self.connections.insert(id, connection);
            }
        }
        let mut tags = BTreeMap::new();
        for tag in source.tags.values() {
            let folded = tag.name.to_lowercase();
            let target = self
                .tags
                .values()
                .find(|t| t.name.to_lowercase() == folded)
                .map(|t| t.id)
                .unwrap_or_else(|| {
                    let id = self.id();
                    let mut tag = tag.clone();
                    tag.id = id;
                    self.tags.insert(id, tag);
                    id
                });
            tags.insert(tag.id, target);
        }
        self.entity_tags.extend(
            source
                .entity_tags
                .iter()
                .filter_map(|(entity, tag)| Some((*ids.get(entity)?, *tags.get(tag)?))),
        );
        self.hidden.extend(source.hidden.iter().map(|id| ids[id]));
        self.locked.extend(source.locked.iter().map(|id| ids[id]));
        (roots, ids)
    }
    pub fn make_object(
        &mut self,
        selected: &BTreeSet<u64>,
        component: bool,
        name: &str,
    ) -> Option<u64> {
        if self.edit_context.is_some() {
            return self
                .edit_in_context(|model| Ok(model.make_object(selected, component, name)))
                .ok()
                .flatten();
        }
        if selected.is_empty() || self.selection_protected(selected) {
            return None;
        }
        let ids = self.expand_entities(selected);
        let mut copy = self.copy_entities(selected);
        // Regrouping remaps existing relations rather than duplicating them.
        copy.connections.clear();
        copy.fittings.clear();
        if copy.edges.is_empty() && copy.dimensions.is_empty() && copy.texts.is_empty() && copy.guides.is_empty() {
            return None;
        }
        // Keep a duplicate of any boundary still needed by an unselected face.
        let outside_faces = self
            .faces
            .keys()
            .copied()
            .filter(|id| !ids.contains(id))
            .collect();
        let outside_edges = self.boundary_edges(&outside_faces);
        if ids
            .iter()
            .any(|id| outside_edges.contains(id) && self.is_locked(*id))
        {
            return None;
        }
        self.faces.retain(|id, _| !ids.contains(id));
        self.dimensions.retain(|id, _| !ids.contains(id));
        self.texts.retain(|id, _| !ids.contains(id));
        self.guides.retain(|id, _| !ids.contains(id));
        self.face_colors.retain(|id, _| self.faces.contains_key(id));
        self.reference_images.retain(|id, _| self.faces.contains_key(id));
        self.edges
            .retain(|id, _| !ids.contains(id) || outside_edges.contains(id));
        self.objects.retain(|id, _| !ids.contains(id));
        // The paste below allocates fresh primitive IDs. Preserve the
        // attachments before cleaning state for the old primitives.
        let constraints = self.constraints.clone();
        let relations = self.relations.clone();
        let fittings = std::mem::take(&mut self.fittings);
        self.clean_entity_state();
        let prepared = self.prepare_clipboard(&copy).ok()?;
        let (entities, remap) = self.paste_mapped(&prepared, DVec3::ZERO, true);
        // An assembly can span both the regrouped objects and the remaining scene.
        for (id, mut f) in fittings {
            let update = |k: &mut u64| *k = remap.get(k).copied().unwrap_or(*k);
            update(&mut f.part);
            f.support
                .iter_mut()
                .chain(&mut f.opposite)
                .chain(&mut f.holes)
                .for_each(update);
            self.fittings.insert(id, f);
        }
        for connection in self.connections.values_mut() {
            for member in &mut connection.members {
                if let Some(id) = remap.get(member) {
                    *member = *id;
                }
            }
            if let Some(face) = connection.entry_face.and_then(|id| remap.get(&id).copied()) {
                connection.entry_face = Some(face);
            }
        }
        let id = self.id();
        let definition_entities = if component {
            self.expand_entities(&entities)
                .into_iter()
                .filter(|id| !self.objects.contains_key(id))
                .map(|id| (id, id))
                .collect()
        } else {
            BTreeMap::new()
        };
        self.objects.insert(
            id,
            Object {
                id,
                surface_treatment: Default::default(),
                surface_treatment_customized: false,
                stock_material: None,
                stock_material_id: None,
                cut_allowance_tenths_mm: 0,
                outliner_order: None,
                transform: Some(crate::InstanceTransform::default()),
                grain_axis: None,
                joinery_axes: None,
                reference_faces: Default::default(),
                name: if name.trim().is_empty() {
                    if component { tr!("core.objects.component") } else { tr!("core.objects.group") }.into()
                } else {
                    name.trim().into()
                },
                kind: if component {
                    ObjectKind::Component {
                        definition: uuid::Uuid::new_v4(),
                    }
                } else {
                    ObjectKind::Group
                },
                entities,
                definition_entities,
            },
        );
        let used: BTreeSet<_> = self.edges.values().flat_map(|e| [e.a, e.b]).collect();
        self.vertices.retain(|id, _| used.contains(id));
        self.sync_dimensions();
        for (old, mut constraint) in constraints {
            constraint.remap_assembly(&remap);
            if let Some(&new) = remap.get(&old) {
                self.constraints.remove(&old);
                if matches!(constraint, crate::Constraint::Fixed(_)) {
                    if let Some(fixed) = self.fixed_constraint(new) {
                        self.constraints.insert(new, fixed);
                    }
                } else {
                    self.constraints.insert(new, constraint);
                }
            } else if matches!(constraint, crate::Constraint::Overall { .. } | crate::Constraint::EqualSpacing(_)) {
                self.constraints.insert(old, constraint);
            }
        }
        self.remap_relations(relations, &remap);
        Some(id)
    }
    /// Gives a component instance a definition of its own: edits to it stop reaching the
    /// instances it was linked to, and theirs stop reaching it. Returns the new definition,
    /// or `None` when `id` is not a component instance.
    pub fn make_unique(&mut self, id: u64) -> Option<uuid::Uuid> {
        if self.edit_context.is_some() {
            return self.edit_in_context(|model| Ok(model.make_unique(id))).unwrap_or(None);
        }
        let object = self.objects.get_mut(&id)?;
        if !matches!(object.kind, ObjectKind::Component { .. }) {
            return None;
        }
        let definition = uuid::Uuid::new_v4();
        object.kind = ObjectKind::Component { definition };
        Some(definition)
    }
    /// How many component instances (this one included) share `id`'s definition; 0 for anything else.
    pub fn linked_instances(&self, id: u64) -> usize {
        match self.objects.get(&id).map(|o| &o.kind) {
            Some(kind @ ObjectKind::Component { .. }) => self.objects.values().filter(|o| &o.kind == kind).count(),
            _ => 0,
        }
    }
    /// Release one level, preserving nested groups and component instances.
    /// Explodes objects into their contents. An exploded board is no longer a
    /// board, so its connections are removed with it.
    pub fn dissolve_objects(
        &mut self,
        selected: &BTreeSet<u64>,
        groups_only: bool,
    ) -> BTreeSet<u64> {
        let boards = self.connected_boards();
        let result = if self.edit_context.is_some() {
            self.edit_in_context(|model| Ok(model.dissolve_in_scope(selected, groups_only)))
                .unwrap_or_else(|_| selected.clone())
        } else {
            self.dissolve_in_scope(selected, groups_only)
        };
        self.drop_connections_of_removed_boards(&boards);
        result
    }
    fn dissolve_in_scope(&mut self, selected: &BTreeSet<u64>, groups_only: bool) -> BTreeSet<u64> {
        let mut result = BTreeSet::new();
        for id in selected {
            if self.is_locked(*id) {
                result.insert(*id);
                continue;
            }
            if self
                .objects
                .get(id)
                .is_some_and(|o| !groups_only || o.kind == ObjectKind::Group)
            {
                let object = self.objects.remove(id).unwrap();
                result.extend(&object.entities);
                for parent in self.objects.values_mut() {
                    if parent.entities.remove(id) {
                        parent.entities.extend(&object.entities);
                    }
                }
                self.entity_tags.remove(id);
                self.hidden.remove(id);
                self.locked.remove(id);
            } else {
                result.insert(*id);
            }
        }
        result
    }
    pub(crate) fn validate_objects(&self) -> Result<(), &'static str> {
        let mut all_ids = BTreeSet::new();
        if self
            .vertices
            .keys()
            .chain(self.edges.keys())
            .chain(self.faces.keys())
            .chain(self.objects.keys())
            .chain(self.dimensions.keys())
            .chain(self.texts.keys())
            .chain(self.guides.keys())
            .any(|id| !all_ids.insert(*id))
        {
            return Err(tr!("core.objects.duplicate_entity_id"));
        }
        let mut parents = BTreeMap::new();
        for (id, object) in &self.objects {
            if *id != object.id
                || object.name.len() > 1024
                || object.transform.is_some_and(|t| !t.valid())
                || object.grain_axis.is_some_and(|axis| !axis.is_normalized())
            {
                return Err(tr!("core.objects.invalid_object"));
            }
            if let ObjectKind::Component { definition } = object.kind {
                if definition.is_nil() {
                    return Err(tr!("core.objects.invalid_component_definition"));
                }
            }
            for child in &object.entities {
                if !self.contains_entity(child) || parents.insert(*child, *id).is_some() {
                    return Err(tr!("core.objects.invalid_object_membership"));
                }
            }
        }
        for id in self.objects.keys() {
            let mut seen = BTreeSet::new();
            let mut current = *id;
            while let Some(parent) = parents.get(&current) {
                if !seen.insert(current) {
                    return Err(tr!("core.objects.cyclic_object_membership"));
                }
                current = *parent;
            }
        }
        let mut definitions: BTreeMap<uuid::Uuid, BTreeMap<u64, bool>> = BTreeMap::new();
        for object in self.objects.values() {
            if object.kind == ObjectKind::Group {
                if !object.definition_entities.is_empty() {
                    return Err(tr!("core.objects.a_group_cannot_have_a_component_mapping"));
                }
                continue;
            }
            let contents = self.expand_entities(&object.entities);
            if object
                .definition_entities
                .values()
                .any(|id| !contents.contains(id) || self.objects.contains_key(id))
            {
                return Err(tr!("core.objects.invalid_component_instance_mapping"));
            }
            if let ObjectKind::Component { definition } = object.kind {
                let mapped: BTreeSet<_> = object.definition_entities.values().copied().collect();
                let geometry: BTreeSet<_> = contents
                    .into_iter()
                    .filter(|id| !self.objects.contains_key(id))
                    .collect();
                if mapped != geometry || mapped.len() != object.definition_entities.len() {
                    return Err(tr!("core.objects.incomplete_component_instance_mapping"));
                }
                let types: BTreeMap<_, _> = object
                    .definition_entities
                    .iter()
                    .map(|(key, id)| (*key, self.faces.contains_key(id)))
                    .collect();
                if definitions
                    .get(&definition)
                    .is_some_and(|previous| previous != &types)
                {
                    return Err(tr!("core.objects.mismatched_component_instances"));
                }
                definitions.insert(definition, types);
            } else if !object.definition_entities.is_empty() {
                return Err(tr!("core.objects.a_group_cannot_have_a_component_mapping"));
            }
        }
        self.validate_definition_nesting()?;
        if self
            .hidden
            .iter()
            .chain(self.locked.iter())
            .any(|id| !self.contains_entity(id))
        {
            return Err(tr!("core.objects.invalid_entity_state"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(model: &mut Model, end: DVec3) -> u64 {
        let edge = model.add_edge(DVec3::ZERO, end).unwrap();
        model
            .make_object(&BTreeSet::from([edge]), false, "Log")
            .unwrap()
    }

    #[test]
    fn stock_defaults_grain_to_the_clearly_longest_axis() {
        let mut model = Model::default();
        let log = part(&mut model, DVec3::new(0.2, 5., 0.1));
        model.default_grain_to_longest_axis(log);
        assert_eq!(model.objects[&log].grain_axis(), Some(DVec3::Y));
    }

    /// A 3 m long, 0.1 x 0.05 m timber along x.
    fn timber(model: &mut Model) -> u64 {
        let at = |x: f64, y: f64| DVec3::new(x, y, 0.);
        model.draw_polyline(&[at(0., 0.), at(3., 0.), at(3., 0.1), at(0., 0.1), at(0., 0.)], false).unwrap();
        let face = *model.faces.keys().next().unwrap();
        model.push_pull_along(face, DVec3::Z * 0.05).unwrap();
        let all = model.faces.keys().chain(model.edges.keys()).copied().collect();
        model.make_object(&all, false, "Timber").unwrap()
    }

    #[test]
    fn a_slanted_timber_gets_grain_along_its_length_and_keeps_it_when_turned_or_mirrored() {
        let mut model = Model::default();
        let brace = timber(&mut model);
        let set = BTreeSet::from([brace]);
        model.rotate_selection(&set, DVec3::ZERO, DVec3::Y, -50.).unwrap();
        model.rotate_selection(&set, DVec3::ZERO, DVec3::Z, 20.).unwrap();
        // Geometry made in place has no frame of its own that says how it was turned.
        model.objects.get_mut(&brace).unwrap().transform = None;
        model.default_grain_to_longest_axis(brace);
        let along = |model: &Model| {
            let length = (model.edges.values())
                .map(|e| model.vertices[&e.b].position - model.vertices[&e.a].position)
                .max_by(|a, b| a.length().total_cmp(&b.length())).unwrap().normalize();
            model.objects[&brace].world_grain_axis().unwrap().dot(length).abs()
        };
        assert!(along(&model) > 1. - 1e-9);
        model.rotate_selection(&set, DVec3::ZERO, DVec3::new(1., 2., 3.), 33.).unwrap();
        assert!(along(&model) > 1. - 1e-9, "turned");
        for axis in [crate::Axis::X, crate::Axis::Y, crate::Axis::Z] {
            model.flip_selection(&set, axis).unwrap();
            assert!(along(&model) > 1. - 1e-9, "mirrored");
        }
    }

    #[test]
    fn stock_on_an_assembly_gives_each_nested_part_its_own_grain() {
        let mut model = Model::default();
        let along_y = part(&mut model, DVec3::new(0.2, 5., 0.1));
        let edge = model.add_edge(DVec3::new(9., 0., 0.), DVec3::new(14., 0.2, 0.1)).unwrap();
        let along_x = model.make_object(&BTreeSet::from([edge]), false, "Beam").unwrap();
        let wrapper = model
            .make_object(&BTreeSet::from([along_y, along_x]), false, "Assembly")
            .unwrap();
        model.default_grain_to_longest_axis(wrapper);
        // Grouping may renumber the parts, so read them back through the wrapper.
        let mut grains: Vec<_> = model.objects[&wrapper]
            .entities
            .iter()
            .filter_map(|id| model.objects.get(id))
            .map(|part| part.grain_axis())
            .collect();
        grains.sort_by(|a, b| a.unwrap().to_array().partial_cmp(&b.unwrap().to_array()).unwrap());
        assert_eq!(grains, vec![Some(DVec3::Y), Some(DVec3::X)]);
    }

    #[test]
    fn default_grain_keeps_an_existing_direction_and_skips_cubes() {
        let mut model = Model::default();
        let log = part(&mut model, DVec3::new(0.2, 5., 0.1));
        model.set_grain_direction(log, Some(DVec3::X)).unwrap();
        model.default_grain_to_longest_axis(log);
        assert_eq!(model.objects[&log].grain_axis(), Some(DVec3::X));

        let cube = part(&mut model, DVec3::new(1., 1.1, 1.));
        model.default_grain_to_longest_axis(cube);
        assert_eq!(model.objects[&cube].grain_axis(), None);
    }
}
