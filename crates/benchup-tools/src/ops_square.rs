//! add_square: a guide at a distance along a line, square to it or at a bevel.
use super::*;
use crate::scene::{mm, point_mm};
use benchup_core::ConstructionGuide;

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![def("add_square", "Lay out a line as with a carpenter's square or bevel gauge: a straight guide at distance_mm from start_mm along the edge that runs towards toward_mm, square to that edge in the face with plane_normal. angle_degrees makes a bevel: the angle to the edge, above 0 and below 180; the line then leans away from the start, with back towards it. distance_mm may run past toward_mm. Returns at_mm, where the line meets the edge, and its direction. A guide, not a part.",
        json!({"start_mm": vec3(), "toward_mm": vec3(), "distance_mm": {"type": "number", "minimum": 0}, "plane_normal": vec3(),
            "angle_degrees": {"type": "number", "exclusiveMinimum": 0, "exclusiveMaximum": 180}, "back": {"type": "boolean"}}),
        &["start_mm", "toward_mm", "distance_mm", "plane_normal"])]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SquareArgs {
    start_mm: V3,
    toward_mm: V3,
    distance_mm: f64,
    plane_normal: V3,
    angle_degrees: Option<f64>,
    #[serde(default)]
    back: bool,
}

pub(super) fn add_square(model: &mut Model, a: SquareArgs) -> Res {
    let (start, toward) = (point(a.start_mm)?, point(a.toward_mm)?);
    let normal = DVec3::from_array(a.plane_normal).try_normalize()
        .ok_or_else(|| fail("plane_normal must not be zero", "Give the normal of the face, such as [0, 0, 1] for a level one."))?;
    let off = (toward - start).dot(normal).abs();
    if off > 1e-3 {
        return Err(fail(format!("the edge does not lie in that plane: toward_mm is {} mm off", mm(off)),
            "plane_normal is the normal of a face that holds both start_mm and toward_mm."));
    }
    let along = toward - start;
    let guide = ConstructionGuide::square_to(start, along, normal.cross(along), from_mm(finite(a.distance_mm, "distance_mm")?), a.angle_degrees.unwrap_or(90.), a.back)?;
    let (at, direction) = (guide.origin, guide.direction.unwrap_or_default());
    let id = model.insert_guide(guide)?;
    let mut done = Done { created: vec![id], ..Default::default() };
    done.extra.insert("at_mm".into(), point_mm(at));
    done.extra.insert("direction".into(), json!([direction.x, direction.y, direction.z]));
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(model: &mut Model, name: &str, args: Value) -> ToolOutcome {
        execute(model, &Call::new("t", name, args), &mut ToolEnv::default())
    }
    fn square(extra: Value) -> Value {
        let mut args = json!({"start_mm": [0, 0, 0], "toward_mm": [1000, 0, 0], "distance_mm": 300, "plane_normal": [0, 0, 1]});
        args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        args
    }

    #[test]
    fn a_square_is_added_for_the_agent() {
        let mut m = Model::default();
        let r = run(&mut m, "add_square", square(json!({})));
        assert!(r.ok, "{}", r.result);
        assert_eq!((&r.result["at_mm"], &r.result["direction"]), (&json!([300., 0., 0.]), &json!([0., 1., 0.])));
        let scene = run(&mut m, "get_scene", json!({"sections": ["guides"]})).result;
        assert_eq!((&scene["guides"][0]["kind"], &scene["guides"][0]["origin_mm"]), (&json!("line"), &json!([300., 0., 0.])));
        let r = run(&mut m, "add_square", square(json!({"angle_degrees": 45, "back": true})));
        let d = &r.result["direction"];
        assert!(d[0].as_f64().unwrap() < -0.7 && d[1].as_f64().unwrap() > 0.7, "{d}");
    }

    #[test]
    fn a_square_needs_a_line_in_its_plane() {
        let mut m = Model::default();
        for (extra, reason) in [
            (json!({"toward_mm": [1000, 0, 40]}), "40 mm off"),
            (json!({"plane_normal": [0, 0, 0]}), "must not be zero"),
            (json!({"toward_mm": [0, 0, 0]}), "edge"),
            (json!({"angle_degrees": 180}), "180"),
            (json!({"distance_mm": -5}), "zero or more"),
            (json!({"nonsense": 1}), "nonsense"),
        ] {
            let r = run(&mut m, "add_square", square(extra));
            assert!(!r.ok && r.result.to_string().contains(reason), "{reason}: {}", r.result);
        }
        assert!(m.guides.is_empty());
    }

    #[test]
    fn a_square_lands_in_the_open_group() {
        let mut m = Model::default();
        let board = run(&mut m, "create_board", json!({"name": "Post", "origin_mm": [0, 0, 0], "size_mm": [100, 100, 900]})).result["created"][0].as_u64().unwrap();
        m.edit_context = Some(board);
        let id = run(&mut m, "add_square", square(json!({}))).result["created"][0].as_u64().unwrap();
        assert_eq!(m.parent(id), Some(board));
    }
}
