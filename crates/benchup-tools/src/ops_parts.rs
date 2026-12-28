//! check_parts: overlaps, contact and gaps between chosen parts, without
//! changing the model. set_hidden: hide and show objects like the app does.
use super::*;
use benchup_core::part_contact::{PartSolid, box_distance};
use crate::scene::{mm, point_mm};

const MAX_LISTED: usize = 200;
/// The app cannot respond while a check runs.
#[cfg(not(target_arch = "wasm32"))]
const TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![
        def("check_parts", "Measure how chosen parts meet, without changing anything: which overlap (with the shared volume, its average thickness and bounds), which touch, and how wide the gaps are. a and b are object ids; a group stands for every part inside it. With b, every part of a is compared with every part of b; without b, the parts of a with each other. Works across groups and at any level, includes hidden parts (marked hidden) and takes joints as cut. Overlaps thinner than tolerance_mm (default 0.05) count as touching, so rounding errors are no overlaps. gap_mm also lists pairs closer than that which do not touch. alone lists parts of a that meet nothing. passed is true only when nothing overlaps and everything could be checked: skipped lists pictures and open solids close to a compared part, unchecked the pairs left out by the 10 second limit (then check fewer parts per call). Unlike check_model, which looks at the whole model without hidden parts and does not measure how parts meet.",
            json!({"a": ids(), "b": ids(), "tolerance_mm": {"type": "number", "minimum": 0}, "gap_mm": {"type": "number", "minimum": 0}}), &["a"]),
        def("set_hidden", "Hide or show objects, like Hide and Unhide in BenchUp, at any level of the model. Hidden objects cannot be moved or edited, so show them first and hide them again afterwards. Give ids and hidden, or all: true with hidden: false to show everything that is hidden. modified lists the objects that changed; still_hidden those that stay invisible because a group around them or their tag is hidden. Tell the designer when you show something they had hidden.",
            json!({"ids": ids(), "all": {"type": "boolean"}, "hidden": {"type": "boolean"}}), &["hidden"]),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CheckPartsArgs {
    a: Vec<u64>,
    b: Option<Vec<u64>>,
    tolerance_mm: Option<f64>,
    gap_mm: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HiddenArgs {
    ids: Option<Vec<u64>>,
    all: Option<bool>,
    hidden: bool,
}

/// Ids of existing objects; unlike `objects`, hidden ones and any level are fine.
fn any_objects(model: &Model, ids: &[u64]) -> Result<BTreeSet<u64>, Fail> {
    if ids.is_empty() || ids.len() > MAX_IDS {
        return Err(fail(format!("give 1 to {MAX_IDS} ids"), "A group stands for every part inside it."));
    }
    if let Some(id) = ids.iter().find(|id| !model.objects.contains_key(id)) {
        return Err(fail(format!("{id} is not a group or component"), "Call get_scene or find_objects to see valid ids."));
    }
    Ok(ids.iter().copied().collect())
}

/// The objects in and under `ids` that hold faces or edges themselves.
fn parts(model: &Model, ids: &BTreeSet<u64>) -> BTreeSet<u64> {
    model.expand_entities(ids).into_iter()
        .filter(|id| model.objects.get(id).is_some_and(|o| o.entities.iter().any(|e| model.faces.contains_key(e) || model.edges.contains_key(e))))
        .collect()
}

fn capped(list: Vec<Value>) -> Value {
    Value::Array(list.into_iter().take(MAX_LISTED).collect())
}

/// Applies `work` to every item, on several cores where there are threads. Results keep the order of the items.
pub(crate) fn map_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Leave some cores to the rest of the computer.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)).min(12);
        if threads > 1 && items.len() > 1 {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let worker = || {
                let mut done = Vec::new();
                while let Some((i, item)) = {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    items.get(i).map(|item| (i, item))
                } {
                    done.push((i, work(item)));
                }
                done
            };
            let mut all: Vec<(usize, R)> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..threads.min(items.len())).map(|_| scope.spawn(worker)).collect();
                handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
            });
            all.sort_by_key(|(i, _)| *i);
            return all.into_iter().map(|(_, result)| result).collect();
        }
    }
    items.iter().map(work).collect()
}

pub(super) fn check_parts(model: &Model, a: &CheckPartsArgs) -> Res {
    #[cfg(not(target_arch = "wasm32"))]
    let expired = {
        let start = std::time::Instant::now();
        move || start.elapsed() > TIME_LIMIT
    };
    // No clock in the web version.
    #[cfg(target_arch = "wasm32")]
    let expired = || false;
    check(model, a, &expired)
}

/// `expired` says when to stop; the pairs that are left are reported.
pub(super) fn check(model: &Model, args: &CheckPartsArgs, expired: &(dyn Fn() -> bool + Sync)) -> Res {
    let length = |value: Option<f64>, default: f64, name: &str| {
        let value = value.unwrap_or(default);
        if (0. ..=1000.).contains(&value) { Ok(from_mm(value)) } else { Err(fail(format!("{name} must be 0 to 1000"), "Lengths are millimetres.")) }
    };
    let tolerance = length(args.tolerance_mm, 0.05, "tolerance_mm")?;
    let gap = length(args.gap_mm, 0., "gap_mm")?;
    let reach = tolerance.max(gap);
    let side_a = parts(model, &any_objects(model, &args.a)?);
    let side_b = match &args.b {
        Some(ids) => parts(model, &any_objects(model, ids)?),
        None => side_a.clone(),
    };
    if side_a.is_empty() || side_b.is_empty() || side_a.union(&side_b).count() < 2 {
        return Err(fail("there are not two parts to compare", "Pass a group with several parts in a, or other parts in b."));
    }
    // Joints and router profiles are stored as settings; compare the cut boards.
    let cut = (!model.connections.is_empty() || !model.routes.is_empty()).then(|| model.evaluate_joinery().model);
    let geometry = |id: u64| cut.as_ref().filter(|m| m.objects.contains_key(&id)).unwrap_or(model);
    let hidden = model.hidden_entities();
    let bounds: BTreeMap<u64, (DVec3, DVec3)> = side_a.union(&side_b).filter_map(|&id| {
        let m = geometry(id);
        let mut points = m.objects[&id].entities.iter().flat_map(|e| {
            m.faces.get(e).into_iter().flat_map(|f| f.vertices.iter().copied())
                .chain(m.edges.get(e).into_iter().flat_map(|e| [e.a, e.b]))
        }).filter_map(|v| m.vertices.get(&v)).map(|v| v.position);
        let first = points.next()?;
        Some((id, points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)))))
    }).collect();

    // Only parts whose boxes come close enough can meet; the rest need no solid.
    let mut near = Vec::new();
    for (&x, box_x) in bounds.iter().filter(|(id, _)| side_a.contains(id)) {
        for (&y, box_y) in bounds.iter().filter(|(id, _)| side_b.contains(id)) {
            // Each pair once, also when both sides name the same parts.
            if x == y || (y < x && side_a.contains(&y) && side_b.contains(&x)) {
                continue;
            }
            if box_distance(*box_x, *box_y) <= reach {
                near.push((x, y));
            }
        }
    }
    let needed: Vec<u64> = near.iter().flat_map(|(x, y)| [*x, *y]).collect::<BTreeSet<_>>().into_iter().collect();
    let built = map_parallel(&needed, |&id| {
        if model.objects[&id].entities.iter().any(|e| model.reference_images.contains_key(e)) {
            Err("a picture, not a solid")
        } else {
            PartSolid::new(geometry(id), id)
        }
    });
    let mut solids: BTreeMap<u64, PartSolid> = BTreeMap::new();
    let mut skipped = Vec::new();
    let mut open = BTreeSet::new();
    for (id, solid) in needed.into_iter().zip(built) {
        match solid {
            Ok(solid) => {
                solids.insert(id, solid);
            }
            Err(reason) => {
                open.insert(id);
                skipped.push(json!({"id": id, "name": model.objects[&id].name, "reason": reason}));
            }
        }
    }
    near.retain(|(x, y)| solids.contains_key(x) && solids.contains_key(y));

    let pair = |x: u64, y: u64| {
        let mut entry = json!({"a": x, "a_name": model.objects[&x].name, "b": y, "b_name": model.objects[&y].name});
        if hidden.contains(&x) || hidden.contains(&y) {
            entry["hidden"] = json!(true);
        }
        entry
    };
    let (mut overlaps, mut touching, mut gaps, mut unchecked) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut met = BTreeSet::new();
    let measured = map_parallel(&near, |(x, y)| {
        if expired() {
            return Err("time limit");
        }
        let (solid_x, solid_y) = (&solids[x], &solids[y]);
        let shared = solid_x.shared_with(solid_y)?;
        let distance = if shared.is_some() { 0. } else { solid_x.distance_to(solid_y, tolerance, reach) };
        Ok((shared, distance))
    });
    for (&(x, y), result) in near.iter().zip(measured) {
        let mut entry = pair(x, y);
        match result {
            Err(reason) => {
                entry["reason"] = json!(reason);
                unchecked.push(entry);
                continue;
            }
            Ok((Some(s), _)) if s.thickness > tolerance => {
                entry["volume_mm3"] = json!((s.volume * 1e12).round() / 1e3);
                entry["thickness_mm"] = json!((s.thickness * 1e6).round() / 1e3);
                entry["bounds_mm"] = json!({"min": point_mm(s.lo), "max": point_mm(s.hi)});
                overlaps.push((s.volume, entry));
            }
            Ok((_, distance)) if distance <= tolerance => touching.push(entry),
            Ok((_, distance)) => {
                if distance <= gap {
                    entry["distance_mm"] = json!(mm(distance));
                    gaps.push((distance, entry));
                }
                continue;
            }
        }
        met.extend([x, y]);
    }
    overlaps.sort_by(|p, q| q.0.total_cmp(&p.0));
    gaps.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out = Map::new();
    out.insert("passed".into(), json!(overlaps.is_empty() && skipped.is_empty() && unchecked.is_empty()));
    out.insert("parts".into(), json!({"a": side_a.len(), "b": side_b.len()}));
    out.insert("counts".into(), json!({"compared_pairs": near.len() - unchecked.len(), "overlaps": overlaps.len(), "touching": touching.len(),
        "gaps": gaps.len(), "skipped": skipped.len(), "unchecked_pairs": unchecked.len()}));
    if unchecked.is_empty() {
        let alone: Vec<Value> = side_a.iter().filter(|id| !met.contains(id) && !open.contains(id))
            .map(|id| json!({"id": id, "name": model.objects[id].name})).collect();
        out.insert("alone".into(), capped(alone));
    }
    out.insert("overlaps".into(), capped(overlaps.into_iter().map(|p| p.1).collect()));
    out.insert("gaps".into(), capped(gaps.into_iter().map(|p| p.1).collect()));
    out.insert("skipped".into(), capped(skipped));
    out.insert("unchecked".into(), capped(unchecked));
    out.insert("touching".into(), capped(touching));
    Ok(Done { extra: out, ..Default::default() })
}

pub(super) fn set_hidden(model: &mut Model, env: &mut ToolEnv, a: HiddenArgs) -> Res {
    let everything = a.all.unwrap_or(false);
    let ids = match &a.ids {
        Some(ids) if !everything => any_objects(model, ids)?,
        None if everything && !a.hidden => model.hidden.clone(),
        _ => return Err(fail("give ids, or all: true with hidden: false", "all only shows everything that is hidden; to hide, name the objects.")),
    };
    if a.hidden {
        // Hiding the open group would leave the designer editing something invisible.
        let mut open = model.edit_context;
        while let Some(id) = open {
            if ids.contains(&id) {
                return Err(fail(format!("{id} is open for editing"), "Call exit_to_root first."));
            }
            open = model.parent(id);
        }
    }
    let changed: BTreeSet<u64> = ids.iter().copied().filter(|id| model.hidden.contains(id) != a.hidden).collect();
    if a.hidden {
        model.hidden.extend(&changed);
        env.selection.retain(|id| !model.is_hidden(*id));
    } else {
        model.hidden.retain(|id| !changed.contains(id));
    }
    let mut done = modified(&changed);
    if !a.hidden {
        let still: Vec<u64> = ids.into_iter().filter(|id| model.is_hidden(*id)).collect();
        if !still.is_empty() {
            done.extra.insert("still_hidden".into(), json!(still));
        }
    }
    Ok(done)
}
