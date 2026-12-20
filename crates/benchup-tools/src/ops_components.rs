//! Tools for working with components as repeated parts: find objects that are the same part, turn
//! one into an independent copy (make unique), and swap identical objects for linked instances of
//! one component (replace with instance).
//!
//! Parts are compared face by face with a tolerance (about 1 mm in position, 1% in area), never by
//! rounded keys, so a part that was moved or turned still matches itself.
use super::*;
use benchup_core::{Axis, DVec3, ObjectKind};

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![
        def("find_identical_objects", "Find objects (groups or components) that are the same part. mode moved (default): same faces, sizes and hole positions, only moved. rotated: also turned by multiples of 90 degrees about any axis (a log and the same log turned end for end); mirror images are listed apart, because a mirror image is a different physical part. scaled: also stretched along the axes (compares shapes in a unit cube and reports the scale per axis with a volume check); skewed or twisted parts do not match. Without ids it looks at the objects in the current scope (enter_object a group to compare its members). Returns groups of two or more matching objects, how each member relates to the first (rotate steps, mirrored, scale), and how many are one of a kind.",
            json!({"ids": ids(), "mode": {"type": "string", "enum": ["moved", "rotated", "scaled"]}}), &[]),
        def("make_unique", "Give component instances a definition of their own, so editing one (cutting an opening in it, say) no longer changes the instances it was linked to. The geometry stays as it is. Instances that were already alone are reported in already_unique. Plain groups are skipped.",
            json!({"ids": ids()}), &["ids"]),
        def("replace_with_instance", "Replace objects with linked instances of one component: for each id in ids that is the same part as source_id, the object is erased and a linked instance of source_id is created at its position (turned if need be) with its name. mode moved (default) matches parts that were only moved; rotated also matches parts turned by multiples of 90 degrees, and turns the instance to fit. Mirror images and scaled parts are never replaced. Objects that differ are left alone and listed in skipped with the reason. source_id must be a component at the same group level; make one with group {component: true}.",
            json!({"ids": ids(), "source_id": id(), "mode": {"type": "string", "enum": ["moved", "rotated"]}}), &["ids", "source_id"]),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FindArgs {
    ids: Option<Vec<u64>>,
    mode: Option<MatchMode>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReplaceArgs {
    ids: Vec<u64>,
    source_id: u64,
    mode: Option<MatchMode>,
}
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum MatchMode {
    Moved,
    Rotated,
    Scaled,
}

/// A signed permutation matrix: the 24 turns of a cube (and, with a flip, the 24 mirror turns).
type Turn = [[i8; 3]; 3];
const IDENTITY: Turn = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
const FLIP_X: Turn = [[-1, 0, 0], [0, 1, 0], [0, 0, 1]];

fn times(a: &Turn, b: &Turn) -> Turn {
    let mut out = [[0i8; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}
fn transposed(a: &Turn) -> Turn {
    let mut out = [[0i8; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[j][i];
        }
    }
    out
}
fn apply(t: &Turn, v: DVec3) -> DVec3 {
    let row = |r: &[i8; 3]| r[0] as f64 * v.x + r[1] as f64 * v.y + r[2] as f64 * v.z;
    DVec3::new(row(&t[0]), row(&t[1]), row(&t[2]))
}
fn apply_abs(t: &Turn, v: DVec3) -> DVec3 {
    let row = |r: &[i8; 3]| (r[0] as f64).abs() * v.x + (r[1] as f64).abs() * v.y + (r[2] as f64).abs() * v.z;
    DVec3::new(row(&t[0]), row(&t[1]), row(&t[2]))
}

/// The 24 turns of a cube, each with the quarter turns (axis index, applied in order) that make it.
fn turns() -> &'static [(Turn, Vec<usize>)] {
    static TURNS: std::sync::OnceLock<Vec<(Turn, Vec<usize>)>> = std::sync::OnceLock::new();
    TURNS.get_or_init(build_turns)
}
fn build_turns() -> Vec<(Turn, Vec<usize>)> {
    // A quarter turn about x, y, z (right-handed, 90 degrees).
    let quarter: [Turn; 3] = [[[1, 0, 0], [0, 0, -1], [0, 1, 0]], [[0, 0, 1], [0, 1, 0], [-1, 0, 0]], [[0, -1, 0], [1, 0, 0], [0, 0, 1]]];
    let mut found: Vec<(Turn, Vec<usize>)> = vec![(IDENTITY, Vec::new())];
    let mut next = 0;
    while next < found.len() {
        let (matrix, word) = found[next].clone();
        for (axis, q) in quarter.iter().enumerate() {
            let m = times(q, &matrix);
            if !found.iter().any(|(f, _)| *f == m) {
                let mut w = word.clone();
                w.push(axis);
                found.push((m, w));
            }
        }
        next += 1;
    }
    found
}

/// A part reduced to what can be compared: its faces about the centre of its bounds.
struct Shape {
    centre: DVec3,
    extent: DVec3,
    faces: Vec<FaceData>,
    area: f64,
}
struct FaceData {
    normal: DVec3,
    at: DVec3,
    area: f64,
    vertices: usize,
}

fn shape(model: &Model, id: u64) -> Option<Shape> {
    let set = BTreeSet::from([id]);
    let (low, high) = model.selection_bounds(&set)?;
    let centre = (low + high) * 0.5;
    let faces: Vec<FaceData> = model
        .expand_entities(&set)
        .into_iter()
        .filter(|f| model.faces.contains_key(f))
        .filter_map(|f| scene::face_geometry(model, f))
        .map(|(normal, at, area, vertices)| FaceData { normal, at: at - centre, area, vertices })
        .collect();
    let area = faces.iter().map(|f| f.area).sum();
    (!faces.is_empty()).then_some(Shape { centre, extent: high - low, faces, area })
}

const POSITION_TOLERANCE: f64 = 1.0e-3; // metres: 1 mm
const NORMALISED_TOLERANCE: f64 = 1.5e-3; // of the part's size, for scaled matches

/// Does `b`, turned by `turn`, coincide with `a`? Some(per-axis scale a/b) if it does.
fn matches(a: &Shape, b: &Shape, turn: &Turn, scaled: bool) -> Option<DVec3> {
    if a.faces.len() != b.faces.len() {
        return None;
    }
    let turned_extent = apply_abs(turn, b.extent);
    let scale = a.extent / turned_extent;
    if !scaled && (a.extent - turned_extent).abs().max_element() > POSITION_TOLERANCE {
        return None;
    }
    if !scaled && (a.area - b.area).abs() > 0.005 * a.area {
        return None;
    }
    let mut used = vec![false; a.faces.len()];
    'faces: for face in &b.faces {
        let n = apply(turn, face.normal);
        let at = apply(turn, face.at);
        for (i, candidate) in a.faces.iter().enumerate() {
            if used[i] || candidate.vertices != face.vertices {
                continue;
            }
            let close = if scaled {
                ((candidate.at / a.extent) - (at / turned_extent)).abs().max_element() <= NORMALISED_TOLERANCE
            } else {
                (candidate.at - at).abs().max_element() <= POSITION_TOLERANCE
                    && candidate.normal.dot(n) > 0.9995
                    && (candidate.area - face.area).abs() <= 0.01 * candidate.area + 1.0e-6
            };
            if close {
                used[i] = true;
                continue 'faces;
            }
        }
        return None;
    }
    Some(scale)
}

/// How `b` was found to relate to `a`: turn it by `turn` (a proper turn, or a mirror turn when
/// `mirrored`) to make it coincide.
struct Relation {
    turn: Turn,
    mirrored: bool,
    scale: DVec3,
}

fn relate(a: &Shape, b: &Shape, mode: MatchMode) -> Option<Relation> {
    let scaled = mode == MatchMode::Scaled;
    if mode == MatchMode::Moved {
        return matches(a, b, &IDENTITY, false).map(|scale| Relation { turn: IDENTITY, mirrored: false, scale });
    }
    let all = turns();
    for (turn, _) in all {
        if let Some(scale) = matches(a, b, turn, scaled) {
            return Some(Relation { turn: *turn, mirrored: false, scale });
        }
    }
    for (turn, _) in all {
        let mirror = times(turn, &FLIP_X);
        if let Some(scale) = matches(a, b, &mirror, scaled) {
            return Some(Relation { turn: mirror, mirrored: true, scale });
        }
    }
    None
}

fn axis_name(axis: usize) -> &'static str {
    ["x", "y", "z"][axis]
}
/// Steps (axis, degrees) that turn an object by `turn`, found among the cube turns.
fn steps_for(turn: &Turn) -> Option<Vec<usize>> {
    turns().iter().find(|(m, _)| m == turn).map(|(_, word)| word.clone())
}

fn describe_relation(relation: &Relation) -> Value {
    // Turning the member by relation.turn matches the first; the steps below turn the member to match.
    let (proper, flipped) = if relation.mirrored { (times(&relation.turn, &FLIP_X), true) } else { (relation.turn, false) };
    let steps: Vec<Value> = steps_for(&proper)
        .unwrap_or_default()
        .iter()
        .map(|axis| json!({"axis": axis_name(*axis), "degrees": 90}))
        .collect();
    let scale: Vec<f64> = [relation.scale.x, relation.scale.y, relation.scale.z].iter().map(|v| (v * 10000.).round() / 10000.).collect();
    json!({
        "mirrored": relation.mirrored,
        "turn_to_match_first": steps,
        "mirror_x_first": flipped,
        "scale_to_match_first": scale,
    })
}

fn label(model: &Model, id: u64) -> Value {
    let object = &model.objects[&id];
    let mut entry = json!({"id": id, "name": object.name});
    if let ObjectKind::Component { definition } = object.kind {
        entry["definition"] = json!(definition.to_string().chars().take(8).collect::<String>());
    }
    entry
}

pub(super) fn find_identical(model: &Model, a: FindArgs) -> Result<Value, Fail> {
    let mode = a.mode.unwrap_or(MatchMode::Moved);
    let candidates: Vec<u64> = match a.ids {
        Some(ids) => objects(model, &ids, false)?.into_iter().collect(),
        None => {
            // The members of the group the designer (or an enter_object) is in, else the top level.
            let pool = match model.edit_path().last().and_then(|group| model.objects.get(group)) {
                Some(group) => group.entities.clone(),
                None => model.root_entities(),
            };
            pool.into_iter().filter(|id| model.objects.contains_key(id) && !model.is_hidden(*id)).collect()
        }
    };
    if candidates.len() > 1500 {
        return Err(fail("too many objects to compare", "Pass at most 1500 ids, or enter_object a group first."));
    }
    struct Group {
        first: u64,
        shape: Shape,
        members: Vec<(u64, Relation)>,
        mirror_images: Vec<(u64, Relation)>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut open = Vec::new();
    for id in candidates {
        let Some(shape) = shape(model, id) else {
            open.push(id);
            continue;
        };
        let mut placed = false;
        for group in &mut groups {
            if let Some(relation) = relate(&group.shape, &shape, mode) {
                if relation.mirrored {
                    group.mirror_images.push((id, relation));
                } else {
                    group.members.push((id, relation));
                }
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push(Group { first: id, shape, members: Vec::new(), mirror_images: Vec::new() });
        }
    }
    let one_of_a_kind: Vec<u64> = groups.iter().filter(|g| g.members.is_empty() && g.mirror_images.is_empty()).map(|g| g.first).collect();
    let mut repeated: Vec<&Group> = groups.iter().filter(|g| !g.members.is_empty() || !g.mirror_images.is_empty()).collect();
    repeated.sort_by_key(|g| std::cmp::Reverse(g.members.len()));
    let listed: Vec<Value> = repeated
        .iter()
        .map(|group| {
            let mut all_ids = vec![group.first];
            all_ids.extend(group.members.iter().map(|(id, _)| *id));
            let names: BTreeSet<&str> = all_ids.iter().map(|id| model.objects[id].name.as_str()).collect();
            let relate_json = |list: &Vec<(u64, Relation)>| -> Vec<Value> {
                list.iter()
                    .take(200)
                    .map(|(id, relation)| {
                        let mut entry = label(model, *id);
                        if mode != MatchMode::Moved {
                            entry["relation"] = describe_relation(relation);
                        }
                        entry
                    })
                    .collect()
            };
            let mut entry = json!({
                "count": all_ids.len(),
                "first": label(model, group.first),
                "ids": all_ids,
                "names": names,
                "members": relate_json(&group.members),
            });
            if !group.mirror_images.is_empty() {
                entry["mirror_images"] = json!(relate_json(&group.mirror_images));
            }
            if mode == MatchMode::Scaled {
                // A stretched copy must have the volume of the first times the three scale factors.
                let first_volume = model.solid_volume(group.first).ok();
                let checks: Vec<Value> = group
                    .members
                    .iter()
                    .take(50)
                    .map(|(id, relation)| {
                        let expected = first_volume.map(|v| v / (relation.scale.x * relation.scale.y * relation.scale.z));
                        let actual = model.solid_volume(*id).ok();
                        json!({"id": id, "volume_mm3": actual.map(|v| (v * 1.0e9).round()), "expected_mm3": expected.map(|v| (v * 1.0e9).round()),
                            "consistent": match (expected, actual) { (Some(e), Some(v)) => (e - v).abs() <= 0.02 * e.abs().max(1.0e-12), _ => false }})
                    })
                    .collect();
                entry["volume_check"] = json!(checks);
            }
            entry
        })
        .collect();
    let mut result = json!({
        "ok": true,
        "different_parts": groups.len(),
        "identical_groups": listed,
        "one_of_a_kind": one_of_a_kind.iter().take(100).collect::<Vec<_>>(),
        "without_faces": open,
    });
    result["note"] = json!(match mode {
        MatchMode::Moved => "Matched: same faces, sizes and hole positions, only moved (tolerance about 1 mm). Use mode rotated to find turned copies, scaled for stretched ones.",
        MatchMode::Rotated => "Matched up to a move and turns of 90 degrees. Mirror images are listed apart (mirror_images): they are different physical parts. relation.turn_to_match_first lists the quarter turns (applied in order, about the object's centre) that make a member coincide with the first.",
        MatchMode::Scaled => "Matched in a unit cube up to turns of 90 degrees and stretching along the axes (tolerance about 0.15% of the part's size); skewed and twisted parts do not match. relation.scale_to_match_first is the first's size over the member's, per axis; volume_check compares the volumes.",
    });
    Ok(result)
}

pub(super) fn make_unique(model: &mut Model, a: IdsArg) -> Res {
    let set = objects(model, &a.ids, true)?;
    let mut changed = Vec::new();
    let mut already = Vec::new();
    let mut skipped = Vec::new();
    for id in &set {
        let linked = model.linked_instances(*id);
        if linked == 0 {
            skipped.push(*id);
        } else if linked == 1 {
            already.push(*id);
        } else if model.make_unique(*id).is_some() {
            changed.push(*id);
        }
    }
    if changed.is_empty() && already.is_empty() {
        return Err(fail("none of the objects is a component instance", "Use ids of components (kind component in get_scene); plain groups have nothing to unlink."));
    }
    let mut done = modified(&changed.iter().copied().collect());
    done.extra.insert("made_unique".into(), json!(changed));
    done.extra.insert("already_unique".into(), json!(already));
    done.extra.insert("skipped_not_components".into(), json!(skipped));
    Ok(done)
}

pub(super) fn replace_with_instance(model: &mut Model, a: ReplaceArgs) -> Res {
    let mode = a.mode.unwrap_or(MatchMode::Moved);
    if mode == MatchMode::Scaled {
        return Err(fail("scaled parts are not replaced", "Use mode moved or rotated; scaled matches are for counting parts (find_identical_objects)."));
    }
    let source = a.source_id;
    entities(model, &[source], false)?;
    if model.linked_instances(source) == 0 {
        return Err(fail(format!("{source} is not a component"), "Make the source a component first: group {ids: [source], name, component: true}."));
    }
    let targets = objects(model, &a.ids, true)?;
    let source_shape = shape(model, source).ok_or_else(|| fail("the source has no faces", "Pick a solid component."))?;
    let mut created = Vec::new();
    let mut erased = Vec::new();
    let mut replaced = Vec::new();
    let mut skipped = Vec::new();
    for target in targets {
        if target == source {
            continue;
        }
        if model.is_locked(target) {
            skipped.push(json!({"id": target, "reason": "locked"}));
            continue;
        }
        let Some(target_shape) = shape(model, target) else {
            skipped.push(json!({"id": target, "reason": "no faces"}));
            continue;
        };
        let Some(relation) = relate(&source_shape, &target_shape, mode) else {
            skipped.push(json!({"id": target, "reason": "not the same part as the source (shape, size or hole positions differ, or it is scaled, skewed or turned: try mode rotated)"}));
            continue;
        };
        if relation.mirrored {
            skipped.push(json!({"id": target, "reason": "a mirror image of the source: a different physical part"}));
            continue;
        }
        // relation.turn turns the target into the source's attitude; the instance needs the opposite turn.
        let Some(word) = steps_for(&transposed(&relation.turn)) else {
            skipped.push(json!({"id": target, "reason": "no turn found"}));
            continue;
        };
        let name = model.objects[&target].name.clone();
        let copy = model.copy_entities(&BTreeSet::from([source]));
        let before = model.root_entities();
        let pasted = model.paste_entities(&copy, target_shape.centre - source_shape.centre);
        let new: Vec<u64> = pasted.difference(&before).copied().collect();
        let Some(&instance) = new.iter().find(|id| model.objects.contains_key(id)) else {
            skipped.push(json!({"id": target, "reason": "the copy could not be made"}));
            continue;
        };
        let set = BTreeSet::from([instance]);
        for axis in &word {
            let vector = [Axis::X, Axis::Y, Axis::Z][*axis].vector();
            model.rotate_selection(&set, target_shape.centre, vector, 90.)?;
        }
        if let Some(object) = model.objects.get_mut(&instance) {
            object.name = name;
        }
        model.erase(&BTreeSet::from([target]));
        created.push(instance);
        erased.push(target);
        replaced.push(json!({"replaced": target, "instance": instance, "turned_quarter_turns": word.len()}));
    }
    if created.is_empty() {
        return Err(fail("nothing was replaced", format!("None of the objects is the same part as {source}: {}", json!(skipped))));
    }
    let mut done = Done { created, erased, ..Default::default() };
    done.extra.insert("replaced".into(), json!(replaced));
    done.extra.insert("skipped".into(), json!(skipped));
    Ok(done)
}
