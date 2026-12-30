//! add_chain, set_chain and measure_chain: a hanging chain turned upside down,
//! as a guide to placing curved timbers and braces.
use super::*;
use crate::scene::{chain_load, guide_json, mm, point_mm};
use benchup_core::ChainSettings;

pub(super) fn definitions() -> Vec<ToolDefinition> {
    let fields = || json!({
        "start_mm": vec3(), "end_mm": vec3(), "height_mm": {"type": "number", "exclusiveMinimum": 0},
        "load": {"type": "string", "enum": ["even", "own_weight"]},
        "ridge_percent": {"type": "number", "minimum": 0, "maximum": 100},
        "one_side_lighter": {"type": "boolean"}, "marks": {"type": "boolean"},
    });
    let mut change = fields();
    change["id"] = id();
    vec![
        def("add_chain", "Add a chain guide: the curve of a loaded hanging chain turned upside down, the line a load wants to follow down to two feet. Use it to place curved timbers and braces in a truss, A-frame or cruck. start_mm and end_mm are the feet (they may stand at different heights), height_mm goes from the middle of the line between them straight up to the crown. load is even (evenly across the span, the default) or own_weight (evenly along the chain, a catenary). ridge_percent is the share of the whole load that rests on the crown: 0 is round, 100 gives two straight lines. one_side_lighter also shows the curve with half the load on either side. marks (on by default) are points to snap to at 1/2, the golden section and 2/3 of the height and of each half span. A guide to placing timbers, not a strength calculation.",
            fields(), &["start_mm", "end_mm", "height_mm"]),
        def("set_chain", "Change a chain guide; what you leave out stays as it is. Same fields as add_chain. A chain that was turned keeps the way it points, and height_mm is measured that way.",
            change, &["id"]),
        def("measure_chain", "Measure how a chain guide runs through chosen parts, without changing anything: inside_percent is the share of its length inside them, furthest_mm the largest distance from the chain to the nearest part and furthest_at_mm where that is. Seen square to the chain's plane, so a chain drawn on the face of a frame counts too; give only the parts of that frame. A group stands for every part inside it. A guide to placing timbers, not a strength calculation.",
            json!({"id": id(), "parts": ids()}), &["id", "parts"]),
    ]
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Load {
    Even,
    OwnWeight,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddArgs {
    start_mm: V3,
    end_mm: V3,
    height_mm: f64,
    load: Option<Load>,
    ridge_percent: Option<f64>,
    one_side_lighter: Option<bool>,
    marks: Option<bool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetArgs {
    id: u64,
    start_mm: Option<V3>,
    end_mm: Option<V3>,
    height_mm: Option<f64>,
    load: Option<Load>,
    ridge_percent: Option<f64>,
    one_side_lighter: Option<bool>,
    marks: Option<bool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MeasureArgs {
    id: u64,
    parts: Vec<u64>,
}

fn settings(old: ChainSettings, load: Option<Load>, ridge: Option<f64>, lighter: Option<bool>, marks: Option<bool>) -> Result<ChainSettings, Fail> {
    if ridge.is_some_and(|r| !(0. ..=100.).contains(&r)) {
        return Err(fail("ridge_percent must be 0 to 100", "It is the share of the whole load that rests on the crown."));
    }
    Ok(ChainSettings {
        own_weight: load.map_or(old.own_weight, |l| matches!(l, Load::OwnWeight)),
        ridge: ridge.map_or(old.ridge, |r| r / 100.),
        one_side_lighter: lighter.unwrap_or(old.one_side_lighter),
        marks: marks.unwrap_or(old.marks),
    })
}

fn chain(model: &Model, id: u64) -> Result<&benchup_core::ConstructionGuide, Fail> {
    model.guides.get(&id).filter(|g| g.chain.is_some())
        .ok_or_else(|| fail(format!("{id} is not a chain"), "get_scene lists chains under guides; add_chain makes one."))
}

fn described(model: &Model, id: u64, mut done: Done) -> Done {
    if let Some(Value::Object(entry)) = guide_json(model, id) {
        done.extra.extend(entry.into_iter().filter(|(key, _)| key != "id"));
    }
    done
}

pub(super) fn add_chain(model: &mut Model, a: AddArgs) -> Res {
    let settings = settings(ChainSettings::default(), a.load, a.ridge_percent, a.one_side_lighter, a.marks)?;
    let height = finite(a.height_mm, "height_mm")?;
    let id = model.add_chain(point(a.start_mm)?, point(a.end_mm)?, from_mm(height), settings)?;
    Ok(described(model, id, Done { created: vec![id], ..Default::default() }))
}

pub(super) fn set_chain(model: &mut Model, a: SetArgs) -> Res {
    let old = chain(model, a.id)?;
    let shape = old.chain.as_ref().unwrap();
    let settings = settings(shape.settings, a.load, a.ridge_percent, a.one_side_lighter, a.marks)?;
    let start = a.start_mm.map_or(Ok(old.origin), point)?;
    let end = a.end_mm.map_or(Ok(shape.end), point)?;
    let height = match a.height_mm {
        Some(height) => from_mm(finite(height, "height_mm")?),
        None => old.chain_height().unwrap(),
    };
    model.set_chain(a.id, start, end, height, settings)?;
    Ok(described(model, a.id, modified(&BTreeSet::from([a.id]))))
}

pub(super) fn measure_chain(model: &Model, a: MeasureArgs) -> Res {
    let guide = chain(model, a.id)?;
    let parts = parts::any_objects(model, &a.parts)?;
    let fit = model.chain_fit(guide, &parts)
        .ok_or_else(|| fail("the parts have no faces to measure", "Give boards or groups that hold boards."))?;
    let mut done = Done::default();
    done.extra.insert("inside_percent".into(), json!((fit.inside * 1000.).round() / 10.));
    done.extra.insert("furthest_mm".into(), json!(mm(fit.furthest)));
    done.extra.insert("furthest_at_mm".into(), point_mm(fit.at));
    done.extra.insert("load".into(), json!(chain_load(guide.chain.as_ref().unwrap())));
    Ok(done)
}
