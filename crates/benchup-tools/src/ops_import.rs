//! import_model: merge geometry built outside BenchUp (e.g. a CAD kernel's solids) into the open project.
//! Planar polygons are grouped into objects, run through the same normalisation and validation as a
//! SketchUp import, and pasted at the current editing level as one undo step.
use super::*;
use benchup_core::SolidOperation;
use crate::scene::from_mm;

/// Faces accepted in one call; the document itself allows a million entities.
const MAX_FACES: usize = 200_000;
/// Vertices that agree after rounding to a nanometre (1e-9 m = 1e-6 mm) are one vertex.
const SNAP: f64 = 1.0e9;
/// Largest file `path` will read (same limit as a SketchUp import).
#[cfg(not(target_arch = "wasm32"))]
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

pub(super) fn definitions() -> Vec<ToolDefinition> {
    let ring = json!({"type": "array", "items": vec3(), "minItems": 3});
    let face = json!({
        "type": "object",
        "properties": {"outer": ring.clone(), "holes": {"type": "array", "items": ring}},
        "required": ["outer"],
        "additionalProperties": false,
    });
    let group = json!({
        "type": "object",
        "properties": {
            "name": text(),
            "color": {"type": "array", "items": {"type": "integer", "minimum": 0, "maximum": 255}, "minItems": 3, "maxItems": 3},
            "material": text(),
            "grain": axis_enum(),
            "tag": tag_name(false),
            "faces": {"type": "array", "items": face, "minItems": 4},
        },
        "required": ["name", "faces"],
        "additionalProperties": false,
    });
    vec![def(
        "import_model",
        "Merge geometry built elsewhere (a CAD kernel, a generator script) into the open project at the current editing level, as one undo step; nothing changes when it fails. Give groups: [{name, color?, material?, grain?, tag?, faces: [{outer: [[x,y,z],...], holes?: [[[x,y,z],...],...]}]}] with points in millimetres at their final world coordinates. Each group becomes one object, a solid when its faces close up. Rings may start anywhere and run either way, without repeating the first point; faces that meet along an edge must use the same coordinates (points closer than a nanometre merge). Faces must be flat within 0.001 mm (round coordinates to at least 6 decimals); warped faces are split into triangles like a SketchUp import. Alternatively give model: a BenchUp document fragment (metres, ids local to it), or path: the absolute path of a JSON file on this machine holding {groups: [...]} or {model: {...}} in those same formats (best for big parts: a generator writes the file and only the path travels; not available in the web version). material is a short name from materials, {name: material_id} in the call itself (so \"$N.material_id\" works even when the parts come from a file); grain is x, y or z, by default the longest side of a part with a material, also when it is slanted (so leave grain out for braces and rafters); tag is created when it is new. into is the id of the group that receives the parts, without opening it for the designer. offset_mm moves everything on import; replace lists objects at that level that are erased in the same step (swap a part for its regenerated version); name wraps all groups in one extra group. Returns created (the top-level objects), groups with closed_solid and bounds, and tessellated (faces that had to be split).",
        json!({"groups": {"type": "array", "items": group, "minItems": 1}, "model": {"type": "object"}, "path": text(), "offset_mm": vec3(), "replace": ids(), "name": text(),
            "into": id(), "materials": {"type": "object", "additionalProperties": text()}}),
        &[],
    )]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportArgs {
    groups: Option<Vec<GroupArg>>,
    model: Option<Value>,
    path: Option<String>,
    offset_mm: Option<[f64; 3]>,
    replace: Option<Vec<u64>>,
    name: Option<String>,
    into: Option<u64>,
    materials: Option<BTreeMap<String, MaterialId>>,
}
/// The content of a `path` file: the same `groups` or `model` that could be sent inline.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileContent {
    groups: Option<Vec<GroupArg>>,
    model: Option<Value>,
}

#[cfg(not(target_arch = "wasm32"))]
fn read_file(path: &str) -> Result<FileContent, Fail> {
    let p = std::path::Path::new(path);
    if !p.is_absolute() {
        return Err(fail("path must be absolute", "Give the full path of a JSON file on the machine running BenchUp."));
    }
    let meta = std::fs::metadata(p).map_err(|e| fail(format!("cannot read {path}: {e}"), "Check the path; the file must exist where BenchUp runs."))?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err(fail(format!("{path} is not a regular file of at most 64 MiB"), "Split big models into several files."));
    }
    let bytes = std::fs::read(p).map_err(|e| fail(format!("cannot read {path}: {e}"), "Check the file permissions."))?;
    serde_json::from_slice(&bytes).map_err(|e| fail(format!("{path} is not a valid import file: {e}"), "Expected a JSON object with groups or model."))
}
#[cfg(target_arch = "wasm32")]
fn read_file(_path: &str) -> Result<FileContent, Fail> {
    Err(fail("path is not available in the web version", "Send groups or model inline."))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupArg {
    name: String,
    color: Option<[u8; 3]>,
    material: Option<String>,
    grain: Option<AxisArg>,
    tag: Option<String>,
    faces: Vec<FaceArg>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FaceArg {
    outer: Vec<[f64; 3]>,
    holes: Option<Vec<Vec<[f64; 3]>>>,
}

/// Build the document fragment for `groups`: one vertex/edge set per group, so objects never share geometry.
/// Also returns the object of each group and the wrapper.
fn fragment(groups: &[GroupArg], wrapper: Option<&str>) -> Result<(Model, Vec<u64>, Option<u64>), Fail> {
    let total: usize = groups.iter().map(|g| g.faces.len()).sum();
    if total == 0 || total > MAX_FACES {
        return Err(fail(format!("{total} faces"), format!("Send between 1 and {MAX_FACES} faces per call; split big models into several calls.")));
    }
    let (mut vertices, mut edges, mut faces, mut objects, mut colors) = (Map::new(), Map::new(), Map::new(), Map::new(), Map::new());
    let mut next = 0u64;
    let mut top = Vec::new();
    for group in groups {
        let mut known: BTreeMap<[i64; 3], u64> = BTreeMap::new();
        let mut joined: BTreeMap<(u64, u64), u64> = BTreeMap::new();
        let mut entities: Vec<u64> = Vec::new();
        for (index, face) in group.faces.iter().enumerate() {
            let at = || format!("face {index} of group '{}'", group.name);
            let mut rings: Vec<Vec<u64>> = Vec::new();
            for ring in std::iter::once(&face.outer).chain(face.holes.iter().flatten()) {
                let mut ids: Vec<u64> = Vec::new();
                for p in ring {
                    if p.iter().any(|c| !c.is_finite() || c.abs() > 1.0e7) {
                        return Err(fail(format!("{} has a point that is not a finite number or lies beyond 10 km", at()), "Points are [x, y, z] in millimetres."));
                    }
                    let key = p.map(|c| (from_mm(c) * SNAP).round() as i64);
                    let id = match known.get(&key) {
                        Some(id) => *id,
                        None => {
                            next += 1;
                            let position = key.map(|k| k as f64 / SNAP);
                            vertices.insert(next.to_string(), json!({"id": next, "position": position}));
                            known.insert(key, next);
                            next
                        }
                    };
                    if ids.last() != Some(&id) {
                        ids.push(id);
                    }
                }
                if ids.len() > 1 && ids.first() == ids.last() {
                    ids.pop();
                }
                if ids.len() < 3 {
                    return Err(fail(format!("{} has a ring with fewer than 3 distinct points", at()), "Every ring needs at least three corners."));
                }
                for i in 0..ids.len() {
                    let (a, b) = (ids[i], ids[(i + 1) % ids.len()]);
                    let key = (a.min(b), a.max(b));
                    if !joined.contains_key(&key) {
                        next += 1;
                        edges.insert(next.to_string(), json!({"id": next, "a": a, "b": b}));
                        joined.insert(key, next);
                        entities.push(next);
                    }
                }
                rings.push(ids);
            }
            next += 1;
            let holes: Vec<Vec<u64>> = rings.split_off(1);
            faces.insert(next.to_string(), json!({"id": next, "vertices": rings[0], "holes": holes}));
            entities.push(next);
            if let Some(color) = group.color {
                colors.insert(next.to_string(), json!(color));
            }
        }
        next += 1;
        objects.insert(next.to_string(), json!({"id": next, "name": group.name, "kind": "Group", "entities": entities}));
        top.push(next);
    }
    if let Some(name) = wrapper {
        next += 1;
        objects.insert(next.to_string(), json!({"id": next, "name": name, "kind": "Group", "entities": &top}));
    }
    let wrapper = wrapper.map(|_| next);
    let document = json!({"vertices": vertices, "edges": edges, "faces": faces, "face_colors": colors, "objects": objects, "next_id": next});
    let model = serde_json::from_value(document).map_err(|e| fail(format!("could not build the geometry: {e}"), "Check the points and rings."))?;
    Ok((model, top, wrapper))
}

/// Give the fragment's objects the material, grain and tag of their group, before they are pasted.
fn dress(incoming: &mut Model, groups: &[GroupArg], objects: &[u64], wrapper: Option<u64>, materials: &BTreeMap<String, StockMaterial>, ids: &BTreeMap<String, MaterialId>) -> Result<(), Fail> {
    for (group, &object) in groups.iter().zip(objects) {
        if let Some(axis) = &group.grain {
            incoming.edit_context = wrapper;
            incoming.set_grain_direction(object, Some(axis.axis().vector()))?;
            incoming.edit_context = None;
        }
        if let Some(key) = &group.material {
            let (Some(definition), Some(&id)) = (materials.get(key), ids.get(key)) else {
                let known: Vec<&str> = ids.keys().map(String::as_str).collect();
                return Err(fail(format!("group '{}' uses material '{key}', which materials does not define", group.name),
                    format!("Add it to materials as {{name: material_id}}. Defined: {}.", if known.is_empty() { "none".into() } else { known.join(", ") })));
            };
            incoming.stock_materials.insert(id, definition.clone());
            if let Some(target) = incoming.objects.get_mut(&object) {
                target.stock_material_id = Some(id);
            }
            incoming.default_grain_to_longest_axis(object);
        }
        if let Some(name) = group.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            let tag = tag_named(incoming, name)?;
            incoming.entity_tags.insert(object, tag);
        }
    }
    Ok(())
}

pub(super) fn import_model(model: &mut Model, env: &ToolEnv, a: ImportArgs) -> Res {
    let Some(into) = a.into else { return import_here(model, env, a) };
    if !model.objects.contains_key(&into) {
        return Err(fail(format!("into: {into} is not a group or component"), "Call find_objects for the id of the group that should receive the parts."));
    }
    if model.is_hidden(into) || model.is_locked(into) {
        let state = if model.is_hidden(into) { "hidden" } else { "locked" };
        return Err(fail(format!("into: {into} is {state}"), "Show it with set_hidden, or ask the designer to unlock it."));
    }
    // Open the group for this call only; an error restores the whole model.
    let open = model.edit_context.replace(into);
    let done = import_here(model, env, a)?;
    model.edit_context = open.filter(|id| model.objects.contains_key(id));
    Ok(done)
}

fn import_here(model: &mut Model, env: &ToolEnv, a: ImportArgs) -> Res {
    let file = match &a.path {
        Some(path) if a.groups.is_none() && a.model.is_none() => Some(read_file(path)?),
        Some(_) => return Err(fail("give exactly one of groups, model and path", "path replaces the inline groups or model.")),
        None => None,
    };
    let (groups, fragment_model) = match file {
        Some(f) => (f.groups, f.model),
        None => (a.groups, a.model),
    };
    let (mut incoming, parts, wrapper) = match (&groups, &fragment_model) {
        (Some(groups), None) => fragment(groups, a.name.as_deref().filter(|n| !n.is_empty()))?,
        (None, Some(_)) if a.materials.is_some() => return Err(fail("materials only works with groups", "A model fragment carries its own stock_materials.")),
        (None, Some(value)) => (serde_json::from_value::<Model>(value.clone())
            .map_err(|e| fail(format!("the model fragment cannot be read: {e}"), "Use the document format written by BenchUp or skp2bup.py (metres)."))?, Vec::new(), None),
        _ => return Err(fail("give exactly one of groups, model and path", "groups takes polygons in millimetres; model takes a BenchUp document fragment; path names a JSON file holding either.")),
    };
    let offset = match a.offset_mm {
        Some(o) => DVec3::new(from_mm(finite(o[0], "offset_mm")?), from_mm(finite(o[1], "offset_mm")?), from_mm(finite(o[2], "offset_mm")?)),
        None => DVec3::ZERO,
    };
    let replaced = match &a.replace {
        Some(ids) => Some(entities(model, ids, true)?),
        None => None,
    };
    let faces_before = incoming.faces.len();
    incoming.normalize_imported_faces().map_err(|e| fail(e.to_string(), "A face boundary is degenerate (collinear points, a repeated corner or a missing edge)."))?;
    incoming.validate().map_err(|e| fail(e.to_string(), "The fragment is not a valid model."))?;
    if let Some(groups) = &groups {
        let ids = a.materials.unwrap_or_default();
        let materials = ids.iter().map(|(key, id)| Ok((key.clone(), find_material(model, env, *id)?))).collect::<Result<_, Fail>>()?;
        dress(&mut incoming, groups, &parts, wrapper, &materials, &ids)?;
    }
    let tessellated = incoming.faces.len().saturating_sub(faces_before);
    let pasted = model.paste_entities(&incoming, offset);
    if pasted.is_empty() {
        return Err(fail("the geometry could not be inserted here", "The current editing scope may be locked; try exit_to_root."));
    }
    let created: Vec<u64> = pasted.iter().copied().filter(|id| model.objects.contains_key(id)).collect();
    let mut erased = Vec::new();
    if let Some(set) = replaced {
        erased = set.iter().copied().collect();
        model.erase(&set);
    }
    let groups: Vec<Value> = created
        .iter()
        .filter_map(|id| {
            let mut entry = scene::object_entry(model, *id)?;
            entry["closed_solid"] = json!(model.validate_solid_operand(*id, SolidOperation::Union).is_ok());
            Some(entry)
        })
        .collect();
    let mut done = Done { created, erased, ..Default::default() };
    done.extra.insert("groups".into(), Value::Array(groups));
    done.extra.insert("tessellated".into(), json!(tessellated));
    Ok(done)
}
