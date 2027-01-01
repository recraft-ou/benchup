//! add_compass, set_compass and guide_crossings: circles and arcs as guides, and where guides cross.
use super::*;
use crate::scene::{guide_json, mm, point_mm};
use benchup_core::{ConstructionGuide, crossings::{Path, crossings}};

/// More crossings than this are not listed.
const MAX_CROSSINGS: usize = 200;

pub(super) fn definitions() -> Vec<ToolDefinition> {
    let fields = || json!({"centre_mm": vec3(), "radius_mm": {"type": "number", "exclusiveMinimum": 0}, "plane_normal": vec3(), "towards_mm": vec3(),
        "sweep_degrees": {"type": "number", "minimum": -360, "maximum": 360}});
    let mut change = fields();
    change["id"] = id();
    vec![
        def("add_compass", "Strike a circle or an arc around a centre, as a guide: for points at a known distance, equal divisions, round layout lines. It lies level, or in the plane with plane_normal. With sweep_degrees it is an arc that begins in the direction of towards_mm and runs counter-clockwise seen from the tip of plane_normal; negative runs clockwise. Two arcs of known radius cross at the point at those distances from both centres: ask guide_crossings for it. A guide, not a part.",
            fields(), &["centre_mm", "radius_mm"]),
        def("set_compass", "Change a circle or arc guide; what you leave out stays as it is. Same fields as add_compass. sweep_degrees 360 makes an arc a full circle.",
            change, &["id"]),
        def("guide_crossings", "Tell where guides cross or touch each other, without changing anything: straight guides, circles, arcs, chains and laths. With parts also where the guides cross the edges of those parts. Each crossing has at_mm and between, the ids of the two guides or of a guide and a part. Where two chains or laths, or one of them and a circle, cross is not worked out.",
            json!({"ids": ids(), "parts": ids()}), &["ids"]),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CompassArgs {
    id: Option<u64>,
    centre_mm: Option<V3>,
    radius_mm: Option<f64>,
    plane_normal: Option<V3>,
    towards_mm: Option<V3>,
    sweep_degrees: Option<f64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CrossingArgs {
    ids: Vec<u64>,
    parts: Option<Vec<u64>>,
}

/// The circle or arc that `a` asks for, filled in from `old`.
fn build(a: CompassArgs, old: Option<&ConstructionGuide>) -> Result<ConstructionGuide, Fail> {
    let was = old.and_then(|g| Some((g.origin, g.radius()?, g.circle.as_ref()?)));
    let centre = match a.centre_mm {
        Some(p) => point(p)?,
        None => was.map(|w| w.0).ok_or_else(|| fail("centre_mm is missing", "Give the point the compass stands on."))?,
    };
    let radius = match a.radius_mm {
        Some(r) => from_mm(finite(r, "radius_mm")?),
        None => was.map(|w| w.1).ok_or_else(|| fail("radius_mm is missing", "Give the distance from the centre."))?,
    };
    if radius <= 0. {
        return Err(fail("radius_mm must be above zero", "It is the distance from the centre to the circle."));
    }
    let normal = match a.plane_normal {
        Some(n) => DVec3::from_array(n).try_normalize()
            .ok_or_else(|| fail("plane_normal must not be zero", "Give the normal of the plane, such as [0, 0, 1] for a level one."))?,
        None => was.map_or(DVec3::Z, |w| w.2.normal),
    };
    let sweep = match a.sweep_degrees {
        Some(degrees) => finite(degrees, "sweep_degrees")?.to_radians(),
        None => was.map_or(std::f64::consts::TAU, |w| w.2.sweep),
    };
    let full = sweep.abs() >= std::f64::consts::TAU - 1e-9;
    let towards = match a.towards_mm {
        Some(p) => point(p)? - centre,
        None => was.map_or(DVec3::ZERO, |w| w.2.begin - w.0),
    };
    let arm = match (towards - normal * towards.dot(normal)).try_normalize().filter(|_| towards.length() > 1e-6) {
        Some(arm) => arm,
        None if full && a.towards_mm.is_none() => normal.cross(DVec3::Y).try_normalize().filter(|_| normal.cross(DVec3::Y).length() > 1e-3)
            .unwrap_or(DVec3::X),
        None if a.towards_mm.is_none() => return Err(fail("an arc needs towards_mm", "Give a point in the direction in which the arc begins, seen from the centre.")),
        None => return Err(fail("towards_mm does not show a direction", "Give a point beside the centre in the plane of the circle, not at the centre or straight above it.")),
    };
    // Exactly in the plane, also where the normal is slanted.
    let arm = (arm - normal * arm.dot(normal)).normalize();
    Ok(ConstructionGuide::arc_around(centre, centre + arm * radius, normal, sweep)?)
}

fn described(model: &Model, id: u64, mut done: Done) -> Done {
    if let Some(Value::Object(entry)) = guide_json(model, id) {
        done.extra.extend(entry.into_iter().filter(|(key, _)| key != "id"));
    }
    done
}

pub(super) fn add_compass(model: &mut Model, a: CompassArgs) -> Res {
    if a.id.is_some() {
        return Err(fail("add_compass takes no id", "Use set_compass to change a circle or arc."));
    }
    let id = model.add_circle(build(a, None)?)?;
    Ok(described(model, id, Done { created: vec![id], ..Default::default() }))
}

pub(super) fn set_compass(model: &mut Model, a: CompassArgs) -> Res {
    let id = a.id.ok_or_else(|| fail("set_compass needs an id", "get_scene lists circles and arcs under guides."))?;
    let old = model.guides.get(&id).filter(|g| g.circle.is_some())
        .ok_or_else(|| fail(format!("{id} is not a circle or arc"), "get_scene lists them under guides; add_compass makes one."))?;
    let guide = build(a, Some(old))?;
    model.set_circle(id, guide)?;
    Ok(described(model, id, modified(&BTreeSet::from([id]))))
}

pub(super) fn guide_crossings(model: &Model, a: CrossingArgs) -> Res {
    let guides = a.ids.iter().collect::<BTreeSet<_>>().into_iter().map(|id| {
        let guide = model.guides.get(id).ok_or_else(|| fail(format!("{id} is not a guide"), "get_scene lists guides; parts go in parts."))?;
        let path = Path::of(guide).ok_or_else(|| fail(format!("{id} is a guide point"), "Only lines, circles, arcs, chains and laths can cross."))?;
        Ok((*id, path))
    }).collect::<Result<Vec<_>, Fail>>()?;
    let edges: Vec<_> = match a.parts {
        None => vec![],
        Some(parts) => model.expand_entities(&parts::any_objects(model, &parts)?).into_iter()
            .filter_map(|id| {
                let (a, b) = model.points(model.edges.get(&id)?);
                Some((model.parent(id).unwrap_or(id), Path::Segment(a, b)))
            }).collect(),
    };
    let mut found: Vec<(DVec3, u64, u64)> = vec![];
    'all: for (i, (first, path)) in guides.iter().enumerate() {
        for (second, other) in guides[i + 1..].iter().chain(&edges) {
            for at in crossings(path, other) {
                // Two edges of a part share their corner.
                if found.iter().any(|(p, a, b)| (a, b) == (first, second) && p.distance(at) < 1e-6) { continue; }
                if found.len() == MAX_CROSSINGS {
                    found.push((at, *first, *second));
                    break 'all;
                }
                found.push((at, *first, *second));
            }
        }
    }
    let mut done = Done::default();
    if found.len() > MAX_CROSSINGS {
        found.truncate(MAX_CROSSINGS);
        done.extra.insert("more".into(), json!(true));
    }
    let listed: Vec<Value> = found.iter().map(|(at, a, b)| json!({"at_mm": point_mm(*at), "between": [a, b]})).collect();
    done.extra.insert("crossings".into(), json!(listed));
    Ok(done)
}

/// What get_scene tells about a circle or arc.
pub(crate) fn circle_json(id: u64, guide: &ConstructionGuide) -> Option<Value> {
    let circle = guide.circle.as_ref()?;
    let n = circle.normal;
    let mut entry = json!({"id": id, "kind": "circle", "centre_mm": point_mm(guide.origin), "radius_mm": mm(guide.radius()?), "plane_normal": [n.x, n.y, n.z]});
    if !guide.is_full_circle() {
        let [start, end] = guide.circle_ends();
        entry["kind"] = json!("arc");
        entry["start_mm"] = point_mm(start);
        entry["end_mm"] = point_mm(end);
        entry["sweep_degrees"] = json!((circle.sweep.to_degrees() * 1000.).round() / 1000.);
    }
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(model: &mut Model, name: &str, args: Value) -> ToolOutcome {
        execute(model, &Call::new("t", name, args), &mut ToolEnv::default())
    }
    fn made(model: &mut Model, args: Value) -> u64 {
        let r = run(model, "add_compass", args);
        assert!(r.ok, "{}", r.result);
        r.result["created"][0].as_u64().unwrap()
    }

    #[test]
    fn circles_and_arcs_are_added_listed_and_changed() {
        let mut m = Model::default();
        let circle = made(&mut m, json!({"centre_mm": [100, 0, 0], "radius_mm": 300}));
        let arc = made(&mut m, json!({"centre_mm": [0, 0, 0], "radius_mm": 200, "plane_normal": [0, -1, 0], "towards_mm": [50, 70, 0], "sweep_degrees": 90}));
        let scene = run(&mut m, "get_scene", json!({"sections": ["guides"]})).result;
        let listed = |id: u64| scene["guides"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap().clone();
        assert_eq!(listed(circle), json!({"id": circle, "kind": "circle", "centre_mm": [100., 0., 0.], "radius_mm": 300., "plane_normal": [0., 0., 1.]}));
        let a = listed(arc);
        // Counter-clockwise seen from the front: from the right up.
        assert_eq!((&a["kind"], &a["start_mm"], &a["end_mm"], &a["sweep_degrees"]), (&json!("arc"), &json!([200., 0., 0.]), &json!([0., 0., 200.]), &json!(90.)));
        let r = run(&mut m, "set_compass", json!({"id": arc, "sweep_degrees": -90}));
        assert_eq!(r.result["end_mm"], json!([0., 0., -200.]), "{}", r.result);
        let r = run(&mut m, "set_compass", json!({"id": arc, "radius_mm": 100}));
        assert_eq!((&r.result["start_mm"], &r.result["end_mm"]), (&json!([100., 0., 0.]), &json!([0., 0., -100.])));
        // Moved as a whole.
        let r = run(&mut m, "set_compass", json!({"id": arc, "centre_mm": [0, 500, 0]}));
        assert_eq!((&r.result["start_mm"], &r.result["end_mm"]), (&json!([100., 500., 0.]), &json!([0., 500., -100.])));
        let r = run(&mut m, "set_compass", json!({"id": arc, "sweep_degrees": 360}));
        assert_eq!(r.result["kind"], "circle");
    }

    #[test]
    fn crossings_are_told() {
        let mut m = Model::default();
        let a = made(&mut m, json!({"centre_mm": [0, 0, 0], "radius_mm": 3000, "towards_mm": [1, 0, 0], "sweep_degrees": 180}));
        let b = made(&mut m, json!({"centre_mm": [4000, 0, 0], "radius_mm": 5000}));
        let r = run(&mut m, "guide_crossings", json!({"ids": [a, b]}));
        assert_eq!(r.result["crossings"], json!([{"at_mm": [0., 3000., 0.], "between": [a, b]}]), "{}", r.result);
        let board = run(&mut m, "create_board", json!({"name": "Sill", "origin_mm": [0, -50, 0], "size_mm": [6000, 100, 100]})).result["created"][0].as_u64().unwrap();
        let r = run(&mut m, "guide_crossings", json!({"ids": [a], "parts": [board]}));
        let found = r.result["crossings"].as_array().unwrap();
        // The half circle only meets the long edge on its own side.
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0], json!({"at_mm": [2999.6, 50., 0.], "between": [a, board]}));
    }

    #[test]
    fn bad_compasses_are_refused_with_a_reason() {
        let mut m = Model::default();
        for (args, reason) in [
            (json!({"radius_mm": 100}), "centre_mm"),
            (json!({"centre_mm": [0, 0, 0]}), "radius_mm"),
            (json!({"centre_mm": [0, 0, 0], "radius_mm": 0}), "above zero"),
            (json!({"centre_mm": [0, 0, 0], "radius_mm": 100, "sweep_degrees": 90}), "towards_mm"),
            (json!({"centre_mm": [0, 0, 0], "radius_mm": 100, "sweep_degrees": 90, "towards_mm": [0, 0, 0]}), "direction"),
            (json!({"centre_mm": [0, 0, 0], "radius_mm": 100, "sweep_degrees": 90, "towards_mm": [0, 0, 5]}), "direction"),
            (json!({"centre_mm": [0, 0, 0], "radius_mm": 100, "sweep_degrees": 0, "towards_mm": [1, 0, 0]}), "360"),
            (json!({"centre_mm": [0, 0, 0], "radius_mm": 100, "plane_normal": [0, 0, 0]}), "must not be zero"),
        ] {
            let r = run(&mut m, "add_compass", args);
            assert!(!r.ok && r.result.to_string().contains(reason), "{reason}: {}", r.result);
        }
        assert!(m.guides.is_empty());
        let line = m.add_guide(DVec3::ZERO, Some(DVec3::X)).unwrap();
        let r = run(&mut m, "set_compass", json!({"id": line, "radius_mm": 5}));
        assert!(!r.ok && r.result.to_string().contains("not a circle"));
        let r = run(&mut m, "guide_crossings", json!({"ids": [line, 9999]}));
        assert!(!r.ok && r.result.to_string().contains("not a guide"));
        let circle = made(&mut m, json!({"centre_mm": [0, 0, 0], "radius_mm": 100}));
        m.locked.insert(circle);
        let before = m.clone();
        assert!(!run(&mut m, "set_compass", json!({"id": circle, "radius_mm": 5})).ok);
        assert_eq!(m, before);
    }

    #[test]
    fn a_circle_inside_a_group_is_changed_there() {
        let mut m = Model::default();
        let board = run(&mut m, "create_board", json!({"name": "Post", "origin_mm": [0, 0, 0], "size_mm": [100, 100, 900]})).result["created"][0].as_u64().unwrap();
        m.edit_context = Some(board);
        let id = made(&mut m, json!({"centre_mm": [50, 50, 900], "radius_mm": 30}));
        assert_eq!(m.parent(id), Some(board));
        m.edit_context = None;
        let r = run(&mut m, "set_compass", json!({"id": id, "radius_mm": 40}));
        assert!(r.ok, "{}", r.result);
        assert_eq!(m.guides[&id].radius(), Some(0.04));
        assert_eq!(m.edit_context, None);
    }
}
