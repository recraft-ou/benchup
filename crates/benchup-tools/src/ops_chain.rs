//! add_chain, set_chain and measure_chain: a hanging chain turned upside down,
//! as a guide to placing curved timbers and braces.
use super::*;
use crate::scene::{chain_load, guide_json, mm, point_mm};
use benchup_core::{BraceProposal, BraceSlope, ChainSettings, KnektSettings};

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
        def("add_chain", "Add a chain guide: the curve of a loaded hanging chain turned upside down, the line a load wants to follow down to two feet. Use it to place curved timbers and braces in a truss, A-frame or cruck. start_mm and end_mm are the feet (they may stand at different heights), height_mm goes from the middle of the line between them straight up to the crown. load is even (evenly across the span, the default) or own_weight (evenly along the chain, a catenary). ridge_percent is the share of the whole load that rests on the crown: 0 is round, 100 gives two straight lines. one_side_lighter also shows the curve with half the load on either side. marks (on by default) are points to snap to at 1/2, the golden section and 2/3 of the height and of each half span. For an upright chain the answer and get_scene give outward_push_percent, the push outwards at each foot as a share of the whole load, which a tie beam or the walls must hold, and foot_angles_degrees, the way it points from level. A guide to placing timbers, not a strength calculation.",
            fields(), &["start_mm", "end_mm", "height_mm"]),
        def("set_chain", "Change a chain guide; what you leave out stays as it is. Same fields as add_chain. A chain that was turned keeps the way it points, and height_mm is measured that way.",
            change, &["id"]),
        def("measure_chain", "Measure how a chain guide runs through chosen parts, without changing anything: inside_percent is the share of its length inside them, furthest_mm the largest distance from the chain to the nearest part and furthest_at_mm where that is. Seen square to the chain's plane, so a chain drawn on the face of a frame counts too; give only the parts of that frame. A group stands for every part inside it. A guide to placing timbers, not a strength calculation.",
            json!({"id": id(), "parts": ids()}), &["id", "parts"]),
        def("add_chain_brace", "Place a straight brace beside a chain guide, cut to fit against the two timbers it runs free between. at_mm is a point on or near the chain in that free stretch. slope is rise:run:slope from level: 5:12:13, 3-5-3, 3:4:5, 1:1, 4:3:5, 12:5:13, or best for the closest angle in half degrees; without it the closest fitting traditional slope is used. width_mm is through the frame, depth_mm across the brace. parts are the timbers to look at (by default all visible ones near the chain's plane). mirror (default true) makes the same brace on the other side when the chain and the timbers there are the same. Returns slope, degrees, off_mm (the largest distance from the chain) and others, the other slopes that fit. The ends are plain cuts without joints.",
            json!({"id": id(), "at_mm": vec3(), "slope": {"type": "string", "enum": slopes()}, "width_mm": {"type": "number", "exclusiveMinimum": 0}, "depth_mm": {"type": "number", "exclusiveMinimum": 0}, "parts": ids(), "mirror": {"type": "boolean"}}),
            &["id", "at_mm", "width_mm", "depth_mm"]),
        def("add_chain_timber", "Make one curved timber with a chain guide along its middle, between the places on the chain nearest to from_mm and to_mm: a cruck blade, an arched collar or a curved brace. depth_mm is across the timber in the chain's plane, width_mm through the frame, half on either side of the chain's plane. An end at the crown is cut plumb. mirror (default true) makes the same timber on the other side when the feet are level and the timber stays on one side of the crown.",
            json!({"id": id(), "from_mm": vec3(), "to_mm": vec3(), "depth_mm": {"type": "number", "exclusiveMinimum": 0}, "width_mm": {"type": "number", "exclusiveMinimum": 0}, "mirror": {"type": "boolean"}}),
            &["id", "from_mm", "to_mm", "depth_mm", "width_mm"]),
        def("add_knekts", "Give every rafter in a barn roof a knekt (Swedish knekt or knäbock, close to an ashlar piece): a strut from the tie beam up to the rafter, for walls whose plate is raised above the tie beams. parts are the rafters, the wall plate and the tie beams of one or both sides of the roof, each a timber of its own at the current level; they are told apart by how they lie. Makes a knekt and a tass (a short level piece on the plate, notched over it, that the rafter stands on) for each rafter, one rail along each side and the pegs, all with their joints cut: stub tenons, half dovetail between tass and knekt, stepped foot on rail and tie beam. The rafters are cut off level where they stand on the tass, so an eaves overhang below that is lost, and must reach down to the plate. Rafters and tie beams are replaced (new ids, same name, material and tag). Sizes are [through the frame, height or depth] in millimetres; what you leave out starts from knekt, rail and tass 150 x 150, along_percent 33.3 (of the rafter's length from the wall plate up), inside_mm 1200 (from the middle of the plate in to the rail's inner face), past_mm 200, out_mm 80, hang_mm 60, sink_mm 25, notch_mm 25, peg_mm 25. Collars, knees and wall posts are not part of it.",
            json!({"parts": ids(), "along_percent": number(), "inside_mm": number(), "knekt_mm": pair(), "rail_mm": pair(), "tass_mm": pair(),
                "past_mm": number(), "out_mm": number(), "hang_mm": number(), "sink_mm": number(), "notch_mm": number(), "peg_mm": number()}), &["parts"]),
    ]
}

fn pair() -> Value {
    json!({"type": "array", "items": number(), "minItems": 2, "maxItems": 2})
}
fn slopes() -> Vec<&'static str> {
    benchup_core::chain_timbers::SLOPES.iter().map(|s| slope_name(*s)).collect()
}
fn slope_name(slope: BraceSlope) -> &'static str {
    slope.name().unwrap_or("best")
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BraceArgs {
    id: u64,
    at_mm: V3,
    slope: Option<String>,
    width_mm: f64,
    depth_mm: f64,
    parts: Option<Vec<u64>>,
    mirror: Option<bool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimberArgs {
    id: u64,
    from_mm: V3,
    to_mm: V3,
    depth_mm: f64,
    width_mm: f64,
    mirror: Option<bool>,
}

pub(super) fn add_chain_brace(model: &mut Model, a: BraceArgs) -> Res {
    chain(model, a.id)?;
    let parts = a.parts.as_ref().map(|p| parts::any_objects(model, p)).transpose()?;
    let (width, depth) = (from_mm(finite(a.width_mm, "width_mm")?), from_mm(finite(a.depth_mm, "depth_mm")?));
    let found = model.chain_braces(a.id, point(a.at_mm)?, parts.as_ref(), depth)?;
    let described = |p: &BraceProposal| json!({"slope": slope_name(p.slope), "degrees": (p.degrees * 10.).round() / 10., "off_mm": mm(p.off)});
    let chosen = match &a.slope {
        Some(name) if !slopes().contains(&name.as_str()) => return Err(fail(format!("unknown slope {name}"), format!("Use one of {}.", slopes().join(", ")))),
        Some(name) => found.iter().find(|p| slope_name(p.slope) == name).ok_or_else(|| fail(
            format!("a {name} brace does not fit here"),
            format!("These fit: {}.", found.iter().map(|p| slope_name(p.slope)).collect::<Vec<_>>().join(", ")),
        ))?,
        None => &found[0],
    };
    let created = model.add_chain_brace(a.id, chosen, parts.as_ref(), width, depth, a.mirror.unwrap_or(true))?;
    let mut done = Done { created, ..Default::default() };
    if let Value::Object(entry) = described(chosen) {
        done.extra.extend(entry);
    }
    done.extra.insert("between".into(), json!(chosen.between));
    done.extra.insert("others".into(), json!(found.iter().filter(|p| *p != chosen).map(described).collect::<Vec<_>>()));
    Ok(done)
}

pub(super) fn add_chain_timber(model: &mut Model, a: TimberArgs) -> Res {
    chain(model, a.id)?;
    let (depth, width) = (from_mm(finite(a.depth_mm, "depth_mm")?), from_mm(finite(a.width_mm, "width_mm")?));
    let created = model.add_chain_timber(a.id, point(a.from_mm)?, point(a.to_mm)?, depth, width, a.mirror.unwrap_or(true))?;
    Ok(Done { created, ..Default::default() })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KnektArgs {
    parts: Vec<u64>,
    along_percent: Option<f64>,
    inside_mm: Option<f64>,
    knekt_mm: Option<[f64; 2]>,
    rail_mm: Option<[f64; 2]>,
    tass_mm: Option<[f64; 2]>,
    past_mm: Option<f64>,
    out_mm: Option<f64>,
    hang_mm: Option<f64>,
    sink_mm: Option<f64>,
    notch_mm: Option<f64>,
    peg_mm: Option<f64>,
}

pub(super) fn add_knekts(model: &mut Model, a: KnektArgs) -> Res {
    let parts = entities(model, &a.parts, true)?;
    let mut settings = KnektSettings::default();
    if let Some(percent) = a.along_percent {
        settings.along = percent / 100.;
    }
    for (given, size) in [
        (a.inside_mm, &mut settings.inside), (a.past_mm, &mut settings.past), (a.out_mm, &mut settings.out), (a.hang_mm, &mut settings.hang),
        (a.sink_mm, &mut settings.sink), (a.notch_mm, &mut settings.cog), (a.peg_mm, &mut settings.peg),
    ] {
        if let Some(given) = given {
            *size = from_mm(given);
        }
    }
    for (given, size) in [(a.knekt_mm, &mut settings.knekt), (a.rail_mm, &mut settings.rail), (a.tass_mm, &mut settings.piece)] {
        if let Some(given) = given {
            *size = given.map(from_mm);
        }
    }
    let row = model.add_knekts(&parts, &settings)?;
    let mut done = Done {
        created: row.made().chain(row.rafters.iter().copied()).chain(row.tie_beams.iter().copied()).collect(),
        erased: parts.iter().copied().filter(|id| !model.objects.contains_key(id)).collect(),
        ..Default::default()
    };
    done.created.retain(|id| !parts.contains(id));
    for (key, ids) in [("knekts", &row.knekts), ("tassar", &row.tassar), ("rails", &row.rails), ("pegs", &row.pegs), ("rafters", &row.rafters), ("tie_beams", &row.tie_beams)] {
        done.extra.insert(key.into(), json!(ids));
    }
    Ok(done)
}
