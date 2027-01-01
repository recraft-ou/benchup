//! add_lath, set_lath and measure_lath: a bent lath as a guide to fair curves.
use super::*;
use crate::scene::{guide_json, mm, point_mm};
use benchup_core::{ConstructionGuide, LathShape, lath::upright};

pub(super) fn definitions() -> Vec<ToolDefinition> {
    let direction = || json!({"anyOf": [vec3(), {"type": "string", "enum": ["free"]}]});
    let fields = || json!({
        "start_mm": vec3(), "end_mm": vec3(), "height_mm": number(),
        "points_mm": {"type": "array", "items": vec3(), "minItems": 2, "maxItems": benchup_core::lath::MAX_PINS},
        "start_direction": direction(), "end_direction": direction(), "plane_normal": vec3(), "show_bend": {"type": "boolean"},
    });
    let mut change = fields();
    change["id"] = id();
    vec![
        def("add_lath", "Add a lath guide: the fair curve of a thin bent lath, equally thick all along and in one plane. Either a bow or pins. Bow: start_mm, end_mm and height_mm, bent by a string between its ends, most bent in the middle and straight at the ends; height_mm is measured square to the line between the ends, at most half the width, and a negative one bows the other way. Pins: points_mm, the points the lath runs through in order, to follow a crooked timber, a ridge or an outline; start_direction and end_direction hold an end in the direction in which the lath runs there, free (the default) lets it go. Without plane_normal the lath lies in the plane of its points, or upright when they lie in a line; a positive height_mm then goes up. show_bend draws lines square to the curve that grow with the bend. Returns tightest_radius_mm. A guide, not a part.",
            fields(), &[]),
        def("set_lath", "Change a lath guide; what you leave out stays as it is. Same fields as add_lath. points_mm makes a bow into a lath around pins, height_mm makes a lath around pins into a bow between its ends.",
            change, &["id"]),
        def("measure_lath", "Tell how a lath guide bends, without changing anything: tightest_radius_mm (null when straight) and where, and for each pin moves_without_mm, how far the lath would move there with that pin pulled out (null for the ends and for a bow). Near 0: the pin is not needed. Large: it shapes the curve or makes a bump, which is for the designer to judge. With parts also how it runs through them, seen square to its plane: inside_percent, furthest_mm and furthest_at_mm.",
            json!({"id": id(), "parts": ids()}), &["id"]),
    ]
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Way {
    Held(V3),
    Free(Free),
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Free {
    Free,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LathArgs {
    id: Option<u64>,
    start_mm: Option<V3>,
    end_mm: Option<V3>,
    height_mm: Option<f64>,
    points_mm: Option<Vec<V3>>,
    start_direction: Option<Way>,
    end_direction: Option<Way>,
    plane_normal: Option<V3>,
    show_bend: Option<bool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MeasureArgs {
    id: u64,
    parts: Option<Vec<u64>>,
}

/// The plane through the points, or the upright one when they lie in a line.
fn plane_of(points: &[DVec3]) -> Result<DVec3, Fail> {
    let start = points[0];
    let far = points.iter().copied().max_by(|a, b| a.distance(start).total_cmp(&b.distance(start))).unwrap();
    let along = (far - start).normalize_or_zero();
    let side = points.iter().map(|p| along.cross(*p - start)).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap();
    if side.length() < 1e-6 {
        return Ok(upright(start, far, DVec3::Y));
    }
    let normal = side.normalize();
    let off = points.iter().map(|p| (*p - start).dot(normal).abs()).fold(0., f64::max);
    if off > 1e-3 {
        return Err(fail(format!("the points do not lie in one plane: {} mm off", mm(off)),
            "A lath is flat. Move the points into one plane, or give plane_normal to have them put square onto the plane through the first."));
    }
    Ok(normal)
}

fn bow(start: DVec3, end: DVec3, height: f64, normal: Option<DVec3>) -> Result<ConstructionGuide, Fail> {
    let normal = normal.unwrap_or_else(|| upright(start, end, DVec3::Y));
    let up = normal.cross(end - start).normalize_or_zero();
    // Up where there is one; in a level plane to the left of the way from start to end.
    let up = if up.z < -1e-9 || (up.z.abs() <= 1e-9 && normal.z < 0.) { -up } else { up };
    Ok(ConstructionGuide::bow_between(start, end, (start + end) * 0.5 + up * height, normal)?)
}

fn described(model: &Model, id: u64, mut done: Done) -> Done {
    if let Some(Value::Object(entry)) = guide_json(model, id) {
        done.extra.extend(entry.into_iter().filter(|(key, _)| key != "id"));
    }
    done.extra.insert("tightest_radius_mm".into(), json!(model.guides[&id].tightest().map(|(radius, _)| mm(radius))));
    done
}

fn lath(model: &Model, id: u64) -> Result<&ConstructionGuide, Fail> {
    model.guides.get(&id).filter(|g| g.lath.is_some())
        .ok_or_else(|| fail(format!("{id} is not a lath"), "get_scene lists laths under guides; add_lath makes one."))
}

fn direction(way: V3) -> Result<DVec3, Fail> {
    let d = DVec3::from_array(way);
    d.try_normalize().ok_or_else(|| fail("a direction must not be zero", "Give a vector such as [0, 0, 1] for straight up."))
}

/// The lath that `a` asks for, filled in from `old`.
fn build(a: LathArgs, old: Option<&ConstructionGuide>) -> Result<ConstructionGuide, Fail> {
    let both = || fail("give either a bow or pins", "A bow has start_mm, end_mm and height_mm; pins are points_mm, with start_direction and end_direction if needed.");
    let shape = old.and_then(|g| g.lath.as_ref());
    let normal = match a.plane_normal {
        Some(n) => Some(direction(n)?),
        None => None,
    };
    let held = a.start_direction.is_some() || a.end_direction.is_some();
    let ends = a.start_mm.is_some() || a.end_mm.is_some();
    let was_bow = matches!(shape.map(|l| &l.shape), Some(LathShape::Bow { .. }));
    let pins = a.points_mm.is_some() || (held && !was_bow) || (old.is_some() && !was_bow && a.height_mm.is_none() && !ends);
    if (pins && (a.height_mm.is_some() || ends)) || (!pins && held) {
        return Err(both());
    }
    let mut guide = if pins {
        let points = match &a.points_mm {
            Some(points) => points.iter().map(|p| point(*p)).collect::<Result<Vec<_>, _>>()?,
            None => old.map(|g| g.lath_pins()).ok_or_else(both)?,
        };
        if points.len() < 2 {
            return Err(fail("a lath needs two points or more", "Give points_mm in order along the curve."));
        }
        let mut kept = match shape.map(|l| &l.shape) { Some(LathShape::Pins { ends, .. }) => *ends, _ => [None; 2] };
        for (kept, way) in kept.iter_mut().zip([a.start_direction, a.end_direction]) {
            match way {
                Some(Way::Held(d)) => *kept = Some(direction(d)?),
                Some(Way::Free(_)) => *kept = None,
                None => {}
            }
        }
        let normal = match (normal, &a.points_mm) {
            (Some(n), _) => n,
            (None, None) => shape.unwrap().normal,
            (None, Some(_)) => {
                // Points in a line do not tell the plane; a held end may.
                let mut reach = points.clone();
                reach.extend(kept[0].map(|d| points[0] + d));
                reach.extend(kept[1].map(|d| points[points.len() - 1] + d));
                plane_of(&reach)?
            }
        };
        ConstructionGuide::lath_around(&points, normal, kept)?
    } else {
        let pins = old.map(|g| g.lath_pins());
        let given = |p: Option<V3>, old: Option<DVec3>| match (p, old) {
            (Some(p), _) => point(p),
            (None, Some(p)) => Ok(p),
            _ => Err(both()),
        };
        let start = given(a.start_mm, pins.as_ref().map(|p| p[0]))?;
        let end = given(a.end_mm, pins.as_ref().map(|p| p[p.len() - 1]))?;
        let plane = normal.or_else(|| shape.filter(|l| a.start_mm.is_none() && a.end_mm.is_none() || (end - start).normalize_or_zero().dot(l.normal).abs() < 1e-6).map(|l| l.normal));
        match a.height_mm {
            Some(height) => bow(start, end, from_mm(finite(height, "height_mm")?), plane)?,
            None => {
                // As high as before, to the same side.
                let p = pins.filter(|_| was_bow).ok_or_else(both)?;
                let rise = p[1] - (p[0] + p[2]) * 0.5;
                ConstructionGuide::bow_between(start, end, (start + end) * 0.5 + rise, plane.unwrap_or_else(|| upright(start, end, DVec3::Y)))?
            }
        }
    };
    let bend = shape.is_some_and(|l| l.show_bend);
    guide.lath.as_mut().unwrap().show_bend = a.show_bend.unwrap_or(bend);
    Ok(guide)
}

pub(super) fn add_lath(model: &mut Model, a: LathArgs) -> Res {
    if a.id.is_some() {
        return Err(fail("add_lath takes no id", "Use set_lath to change a lath."));
    }
    let id = model.add_lath(build(a, None)?)?;
    Ok(described(model, id, Done { created: vec![id], ..Default::default() }))
}

pub(super) fn set_lath(model: &mut Model, a: LathArgs) -> Res {
    let id = a.id.ok_or_else(|| fail("set_lath needs an id", "get_scene lists laths under guides."))?;
    let guide = build(a, Some(lath(model, id)?))?;
    model.set_lath(id, guide)?;
    Ok(described(model, id, modified(&BTreeSet::from([id]))))
}

pub(super) fn measure_lath(model: &Model, a: MeasureArgs) -> Res {
    let guide = lath(model, a.id)?;
    let mut done = Done::default();
    let tightest = guide.tightest();
    done.extra.insert("tightest_radius_mm".into(), json!(tightest.map(|(radius, _)| mm(radius))));
    done.extra.insert("tightest_at_mm".into(), json!(tightest.map(|(_, at)| point_mm(at))));
    let pins: Vec<Value> = guide.lath_pins().into_iter().zip(guide.pin_moves())
        .map(|(at, moves)| json!({"at_mm": point_mm(at), "moves_without_mm": moves.map(mm)})).collect();
    done.extra.insert("pins".into(), json!(pins));
    if let Some(parts) = a.parts {
        let parts = parts::any_objects(model, &parts)?;
        let fit = model.chain_fit(guide, &parts)
            .ok_or_else(|| fail("the parts have no faces to measure", "Give boards or groups that hold boards."))?;
        done.extra.insert("inside_percent".into(), json!((fit.inside * 1000.).round() / 10.));
        done.extra.insert("furthest_mm".into(), json!(mm(fit.furthest)));
        done.extra.insert("furthest_at_mm".into(), point_mm(fit.at));
    }
    Ok(done)
}
