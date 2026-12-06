//! Solid operations for agents: the app's Union, Intersect, Trim and Split on
//! two closed solids (groups or components), and Mirror (the app's Flip about a
//! chosen plane, optionally on a copy). They call the same core routines as
//! the buttons in the solid tools panel, so a result is identical to one made
//! by hand, and a failed call leaves the model untouched.
use super::*;
use benchup_core::SolidOperation;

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
