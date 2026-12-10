//! Solid operations for agents: the app's Union, Intersect, Trim and Split on
//! two closed solids (groups or components), and Mirror (the app's Flip about a
//! chosen plane, optionally on a copy). They call the same core routines as
//! the buttons in the solid tools panel, so a result is identical to one made
//! by hand, and a failed call leaves the model untouched.
use super::*;
use benchup_core::SolidOperation;
use crate::scene::mm;

pub(super) fn definitions() -> Vec<ToolDefinition> {
    let pair = json!({"a": id(), "b": id()});
    vec![
        def("union", "Fuse two closed solids (groups or components, e.g. two logs or a log and a pad) into one solid. a and b are object ids; both must be visible, unlocked and at the same group level. Both are replaced by the fused solid: it is created[0] and a and b are erased. Joints on a or b move to the fused solid.",
            pair.clone(), &["a", "b"]),
        def("intersect", "Keep only the volume two closed solids share. a and b are object ids; both are erased and the shared volume becomes one new solid (created[0]). Fails when they do not overlap. To see what an upper log would remove from a lower, uncut log, place the upper log where it will sit and intersect them (or use trim, which cuts the notch directly).",
            pair.clone(), &["a", "b"]),
        def("trim", "Cut b out of a: a loses the volume that overlaps b, and b is kept unchanged as the cutter. The classic notch: put the finished upper log b through the uncut lower log a, then trim a by b, so the notch has exactly b's shape and no gaps. a and b are object ids of closed solids at the same group level. a is replaced by the trimmed solid (created[0], a is erased). Fails when they do not overlap.",
            pair.clone(), &["a", "b"]),
        def("split", "Split two overlapping closed solids into their pieces: a without b, the shared volume, and b without a. Both a and b are erased and the pieces are created (created lists them, empty pieces skipped). a and b are object ids at the same group level. Fails when they do not overlap.",
            pair, &["a", "b"]),
        def("split_by_plane", "Cut closed solids (e.g. logs, beams, posts) in two at a plane. Give either axis and at_mm (a plane perpendicular to that axis) or points_mm, three points that are not in a line (any tilted plane, e.g. a cheek cut). The plane's normal is the right-hand normal of the points in order, (p2 - p1) x (p3 - p1); it is returned as plane.normal, and 'above' is the side it points to. Each solid in ids that the plane crosses is replaced by two solids, one on each side, that meet at the cut face; both keep its name. keep (below, above or both; default both) keeps only one side, so the waste is not created. The result lists pieces [{source, below, above}] (a side that was not kept is null); solids the plane does not cross are left alone and listed in skipped. To lengthen a frame: split its members at the plane, move everything above the plane along the axis, then push_pull the cut face of each stretched member by the same distance. Fails when no solid is crossed.",
            json!({"ids": ids(), "axis": axis_enum(), "at_mm": number(),
                "points_mm": {"type": "array", "items": vec3(), "minItems": 3, "maxItems": 3},
                "keep": {"type": "string", "enum": ["below", "above", "both"]}}), &["ids"]),
        def("mirror", "Mirror objects across an axis-aligned plane: the plane is perpendicular to axis and passes through at_mm (a coordinate along that axis); without at_mm it passes through the centre of the objects' bounds, as Flip does in BenchUp. By default the objects themselves are mirrored in place (modified); with copy true they stay and the mirrored copies are created. Component links are kept, and a mirrored board's grain and joints follow it.",
            json!({"ids": ids(), "axis": axis_enum(), "at_mm": number(), "copy": {"type": "boolean"}}),
            &["ids", "axis"]),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PairArgs {
    a: u64,
    b: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SplitPlaneArgs {
    ids: Vec<u64>,
    axis: Option<AxisArg>,
    at_mm: Option<f64>,
    points_mm: Option<[[f64; 3]; 3]>,
    keep: Option<Keep>,
}
#[derive(Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Keep {
    Below,
    Above,
    Both,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MirrorArgs {
    ids: Vec<u64>,
    axis: AxisArg,
    at_mm: Option<f64>,
    copy: Option<bool>,
}

/// `first` and `second` are the core's operands (for Trim, the cutter is first).
fn boolean(model: &mut Model, first: u64, second: u64, operation: SolidOperation) -> Res {
    let (first, second) = (one_object(model, first)?, one_object(model, second)?);
    if first == second {
        return Err(fail("a and b are the same object", "Pass two different solids."));
    }
    let before: BTreeSet<u64> = model.objects.keys().copied().collect();
    let result = model.boolean_solids(first, second, operation).map_err(|e| {
        fail(e.to_string(), "Both must be closed solids (check_model reports open ones), visible, unlocked and in the same group; trim, intersect and split also need them to overlap.")
    })?;
    let erased: Vec<u64> = before.iter().copied().filter(|id| !model.objects.contains_key(id)).collect();
    let created: Vec<u64> = result.into_iter().filter(|id| model.objects.contains_key(id)).collect();
    let mut done = Done { created, erased, ..Default::default() };
    done.extra.insert("members".into(), Value::Array(done.created.iter().filter_map(|id| scene::object_entry(model, *id)).collect()));
    Ok(done)
}

pub(super) fn union(model: &mut Model, a: PairArgs) -> Res {
    boolean(model, a.a, a.b, SolidOperation::Union)
}
pub(super) fn intersect(model: &mut Model, a: PairArgs) -> Res {
    boolean(model, a.a, a.b, SolidOperation::Intersect)
}
/// The core trims its second operand by its first: `a` (trimmed) is second, `b` (cutter) first.
pub(super) fn trim(model: &mut Model, a: PairArgs) -> Res {
    boolean(model, a.b, a.a, SolidOperation::Trim)
}
pub(super) fn split(model: &mut Model, a: PairArgs) -> Res {
    boolean(model, a.a, a.b, SolidOperation::Split)
}

pub(super) fn mirror(model: &mut Model, a: MirrorArgs) -> Res {
    let set = entities(model, &a.ids, true)?;
    let axis = a.axis.axis();
    let (lo, hi) = model
        .selection_bounds(&set)
        .ok_or_else(|| fail("nothing to mirror", "Pass ids of objects, faces or edges."))?;
    let normal = axis.vector();
    let centre = (lo + hi) * 0.5;
    let at = match a.at_mm {
        Some(mm) => from_mm(finite(mm, "at_mm")?),
        None => centre.dot(normal),
    };
    let copy = a.copy.unwrap_or(false);
    let targets = if copy {
        let before: BTreeSet<u64> = model.root_entities();
        let pasted = model.paste_entities(&model.copy_entities(&set), DVec3::ZERO);
        let created: BTreeSet<u64> = pasted.difference(&before).copied().collect();
        if created.is_empty() {
            return Err("nothing was copied".into());
        }
        created
    } else {
        set
    };
    // Flip mirrors about the selection's bounds centre; a plane elsewhere is that plus a shift along the axis.
    model.flip_selection(&targets, axis)?;
    let shift = 2. * (at - centre.dot(normal));
    if shift.abs() > 1.0e-12 {
        model.move_selection(&targets, normal * shift)?;
    }
    Ok(if copy { Done { created: targets.into_iter().collect(), ..Default::default() } } else { modified(&targets) })
}

/// A temporary solid made like create_board, used as a half-space cutter: a square of half-side `half` on the
/// plane through `centre` with normal `normal`, extruded `height` along `normal` (negative: against it).
fn cutter_slab(model: &mut Model, centre: DVec3, normal: DVec3, half: f64, height: f64) -> Result<u64, Fail> {
    let (u, v) = plane_frame(normal);
    let at = |a: f64, b: f64| centre + u * (a * half) + v * (b * half);
    let corners = [at(-1., -1.), at(1., -1.), at(1., 1.), at(-1., 1.), at(-1., -1.)];
    let mut drawing = Model::default();
    drawing.draw_polyline(&corners, false)?;
    let face = drawing.faces.keys().next().copied().ok_or("the cutter base did not form a face")?;
    drawing.push_pull_along(face, normal * height)?;
    let roots = model.paste_entities(&drawing, DVec3::ZERO);
    model
        .make_object(&roots, false, "split cutter")
        .ok_or_else(|| fail("the cutter could not be created", "The current editing scope may be locked; try exit_to_root."))
}
/// Two unit vectors that, with `normal`, form a right-handed frame; exact for axis-aligned normals.
fn plane_frame(normal: DVec3) -> (DVec3, DVec3) {
    let helper = if normal.x.abs() <= normal.y.abs() && normal.x.abs() <= normal.z.abs() {
        DVec3::X
    } else if normal.y.abs() <= normal.z.abs() {
        DVec3::Y
    } else {
        DVec3::Z
    };
    let u = normal.cross(helper).normalize();
    (u, normal.cross(u))
}

pub(super) fn split_by_plane(model: &mut Model, a: SplitPlaneArgs) -> Res {
    let (point, normal) = match (&a.axis, a.at_mm, &a.points_mm) {
        (Some(axis), Some(at), None) => {
            let axis = axis.axis().vector();
            (axis * from_mm(finite(at, "at_mm")?), axis)
        }
        (None, None, Some(points)) => {
            let mut p = [DVec3::ZERO; 3];
            for (i, q) in points.iter().enumerate() {
                p[i] = DVec3::new(
                    from_mm(finite(q[0], "points_mm")?),
                    from_mm(finite(q[1], "points_mm")?),
                    from_mm(finite(q[2], "points_mm")?),
                );
            }
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            if n.length() < 1.0e-9 * (p[1] - p[0]).length().max((p[2] - p[0]).length()).max(1.0e-9) {
                return Err(fail("the three points are in a line", "Give three points that span a plane."));
            }
            (p[0], n.normalize())
        }
        _ => return Err(fail("the plane is not defined", "Give either axis and at_mm, or points_mm (three points).")),
    };
    let keep = a.keep.unwrap_or(Keep::Both);
    let mut sources = vec![];
    for id in &a.ids {
        sources.push(one_object(model, *id)?);
    }
    let margin = from_mm(10.);
    let tolerance = from_mm(0.01);
    let (mut pieces, mut skipped) = (vec![], vec![]);
    let (mut created, mut erased) = (vec![], vec![]);
    for source in sources {
        let set = BTreeSet::from([source]);
        let name = model.objects.get(&source).map(|o| o.name.clone()).unwrap_or_default();
        let (lo, hi) = model.selection_bounds(&set).ok_or_else(|| fail("object has no geometry", "Pass closed solids."))?;
        let side = |x: f64, y: f64, z: f64| (DVec3::new(x, y, z) - point).dot(normal);
        let distances: Vec<f64> = [lo.x, hi.x]
            .iter()
            .flat_map(|&x| [lo.y, hi.y].into_iter().flat_map(move |y| [lo.z, hi.z].into_iter().map(move |z| (x, y, z))))
            .map(|(x, y, z)| side(x, y, z))
            .collect();
        let (nearest, farthest) = (distances.iter().cloned().fold(f64::MAX, f64::min), distances.iter().cloned().fold(f64::MIN, f64::max));
        if farthest <= tolerance || nearest >= -tolerance {
            skipped.push(json!({"id": source, "reason": "the plane does not cross it"}));
            continue;
        }
        // Half-space cutters on the plane, big enough to cover the part (bounds diagonal plus a margin).
        let centre = (lo + hi) / 2.;
        let on_plane = centre - normal * (centre - point).dot(normal);
        let half = (hi - lo).length() + 2. * margin;
        let above = cutter_slab(model, on_plane, normal, half, farthest + margin)?;
        let below = cutter_slab(model, on_plane, normal, half, nearest - margin)?;
        let copy = if keep == Keep::Both {
            let c = model.paste_entities(&model.copy_entities(&model.expand_entities(&set)), DVec3::ZERO);
            Some(model.make_object(&c, false, "split copy").ok_or_else(|| fail("could not copy the solid", "Pass closed solids."))?)
        } else {
            None
        };
        // Trim removes the cutter's volume: the above-cutter leaves the lower piece, and vice versa.
        let lower = if keep != Keep::Above {
            Some(one_created(model.boolean_solids(above, source, SolidOperation::Trim).map_err(solid_fail)?, model)?)
        } else {
            None
        };
        let upper = if keep != Keep::Below {
            let target = copy.unwrap_or(source);
            Some(one_created(model.boolean_solids(below, target, SolidOperation::Trim).map_err(solid_fail)?, model)?)
        } else {
            None
        };
        model.erase(&BTreeSet::from([above, below]));
        // Both pieces keep the source's name.
        for piece in [lower, upper].into_iter().flatten() {
            if let Some(object) = model.objects.get_mut(&piece) {
                object.name = name.clone();
            }
        }
        pieces.push(json!({"source": source, "below": lower, "above": upper}));
        created.extend([lower, upper].into_iter().flatten());
        erased.push(source);
    }
    if pieces.is_empty() {
        return Err(fail("the plane crosses none of the solids", "Choose a plane that passes through the objects."));
    }
    let mut done = Done { created, erased, ..Default::default() };
    done.extra.insert("pieces".into(), Value::Array(pieces));
    done.extra.insert("skipped".into(), Value::Array(skipped));
    let n = [normal.x, normal.y, normal.z].map(|c| (c * 1e6).round() / 1e6);
    done.extra.insert("plane".into(), json!({"point_mm": [mm(point.x), mm(point.y), mm(point.z)], "normal": n}));
    Ok(done)
}
fn solid_fail(e: &'static str) -> Fail {
    fail(e.to_string(), "Each solid must be a closed solid (check_model reports open ones), visible, unlocked and at the current group level.")
}
fn one_created(result: BTreeSet<u64>, model: &Model) -> Result<u64, Fail> {
    result.into_iter().find(|id| model.objects.contains_key(id)).ok_or_else(|| fail("the cut produced no solid", "The plane may lie outside the solid."))
}
