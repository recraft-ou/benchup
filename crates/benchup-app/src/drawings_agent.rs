//! Live access to the Drawings stage: its sheet set, title block and paper
//! options. Sheets are numbered as the stage's Sheets list shows them, and the
//! rules for adding one are the rules of the stage's Add menu.
use super::*;
use benchup_core::{LengthFormat, LengthUnit, Object};
use serde::Deserialize;
use serde_json::{Value, json};

/// Projection names in `DrawingSheet` field order (views, then additional_views), like `VIEWS`.
const VIEW_NAMES: [&str; 7] = ["top", "front", "right", "isometric", "back", "left", "bottom"];
/// The scales the stage offers, as the N of 1:N.
const SCALES: [u16; 7] = [1, 2, 5, 10, 20, 50, 100];
const PAPERS: [(Paper, &str); 6] = [
    (Paper::A5, "a5"),
    (Paper::A4, "a4"),
    (Paper::A3, "a3"),
    (Paper::Letter, "letter"),
    (Paper::Legal, "legal"),
    (Paper::Tabloid, "tabloid"),
];
const READ_ONLY: &str = "This project is read-only for the designer, so the drawing sheets and title block saved in it cannot change";

/// Everything the Drawings tools can change. A batch edits a copy, which
/// replaces the app's values only when every call succeeds.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct AgentSet {
    /// The sheets and the title block, saved in the project.
    pub(in crate::app) set: DrawingSet,
    /// Paper, orientation, units and the sheet on screen, saved in device settings.
    pub(in crate::app) prefs: Preferences,
    /// The display option that numbers the parts of assembly and exploded sheets.
    pub(in crate::app) part_indicators: bool,
}

/// The part groups and cut-list marks behind the sheet list. They are worked
/// out once and stay valid until the model changes.
pub(in crate::app) fn geometry(model: Model) -> SheetGeometry {
    SheetGeometry::new(Arc::new(model))
}

/// Answers one Drawings tool on `set`. A refused call leaves `set` as it was.
pub(in crate::app) fn call(
    name: &str,
    set: &mut AgentSet,
    geometry: &Arc<SheetGeometry>,
    cut_layout: crate::cutting_layout::Settings,
    arguments: Value,
    read_only: bool,
) -> Result<Value, String> {
    let mut next = set.clone();
    next.normalize(geometry);
    let sheets = Sheets { geometry, cut_layout };
    let answer = match name {
        "get_drawings" if arguments.as_object().is_some_and(|args| args.is_empty()) => next.report(&sheets),
        "get_drawings" => return Err("get_drawings takes no arguments".into()),
        "set_drawing_options" => next.set_options(arguments, read_only)?,
        "add_drawing_sheet" => next.add(&sheets, arguments, read_only)?,
        "set_drawing_sheet" => next.set_sheet(&sheets, arguments, read_only)?,
        _ => next.remove(&sheets, arguments, read_only)?,
    };
    *set = next;
    Ok(answer)
}

/// What a sheet's description needs besides the sheet: the model, its part
/// groups and the marks of the cut list.
struct Sheets<'a> {
    geometry: &'a Arc<SheetGeometry>,
    cut_layout: crate::cutting_layout::Settings,
}

impl Sheets<'_> {
    fn model(&self) -> &Model {
        &self.geometry.stock
    }

    fn mark(&self, representative: u64) -> Option<&String> {
        self.geometry.cut_list_marks(self.cut_layout).get(&representative)
    }

    /// The sheet the Add menu makes for a part, titled with its cut-list mark.
    fn part_sheet(&self, object: &Object, representative: u64) -> DrawingSheet {
        let title = self.mark(representative).map(|mark| marked_part_name(mark, &object.name));
        part_sheet(self.model(), object.id, title)
    }
}

/// The sheets the Add menu still offers.
struct Missing {
    assembly: bool,
    exploded: bool,
    /// The first visible object of each group of identical parts, with the group's representative.
    parts: Vec<(u64, u64)>,
}

fn kind(sheet: &DrawingSheet) -> &'static str {
    if sheet.joint.is_some() {
        "joint"
    } else if sheet.exploded {
        "exploded"
    } else if sheet.object.is_some() {
        "part"
    } else {
        "assembly"
    }
}

impl AgentSet {
    /// What the stage does to a saved set before showing it: one sheet for
    /// identical parts, and a current sheet that exists.
    fn normalize(&mut self, geometry: &SheetGeometry) {
        self.prefs.current = self.prefs.current.min(self.set.sheets.len().saturating_sub(1));
        if self.set.sheets.iter().filter(|sheet| !sheet.exploded && sheet.object.is_some()).nth(1).is_some() {
            consolidate_part_sheets(&mut self.set, geometry.part_groups(), &mut self.prefs.current);
        }
    }

    fn index(&self, sheet: usize) -> Result<usize, String> {
        match self.set.sheets.len() {
            0 => Err("The set has no sheets; add one with add_drawing_sheet".into()),
            count if (1..=count).contains(&sheet) => Ok(sheet - 1),
            count => Err(format!("Sheet {sheet} does not exist; the set has sheets 1 to {count}")),
        }
    }

    fn missing(&self, sheets: &Sheets) -> Missing {
        let model = sheets.model();
        let groups = sheets.geometry.part_groups();
        let existing = part_sheet_representatives(&self.set, groups);
        let mut listed = BTreeSet::new();
        let parts = model
            .objects
            .values()
            .filter(|object| !model.is_hidden(object.id))
            .map(|object| (object.id, groups.representative(object.id)))
            .filter(|(_, representative)| !existing.contains(representative) && listed.insert(*representative))
            .collect();
        Missing {
            assembly: !self.set.sheets.iter().any(|sheet| !sheet.exploded && sheet.object.is_none()),
            exploded: model.objects.len() >= 2 && !self.set.sheets.iter().any(|sheet| sheet.exploded && sheet.joint.is_none()),
            parts,
        }
    }

    fn sheet_json(&self, index: usize, sheets: &Sheets) -> Value {
        let sheet = &self.set.sheets[index];
        let model = sheets.model();
        let views: Vec<&str> = VIEW_NAMES
            .into_iter()
            .zip(sheet.views.into_iter().chain(sheet.additional_views))
            .filter_map(|(name, drawn)| drawn.then_some(name))
            .collect();
        let page = sheet.included.then(|| self.set.sheets[..=index].iter().filter(|sheet| sheet.included).count());
        let mut out = json!({
            "sheet": index + 1,
            "kind": kind(sheet),
            "title": title(sheet, model),
            "included": sheet.included,
            "page": page,
            "views": views,
            "scale": sheet.scale.map_or(json!("fit"), |denominator| json!(denominator)),
            "back_edges": sheet.back_edges,
        });
        if sheet.exploded {
            out["assembly_sequence"] = json!(sheet.assembly_sequence);
        } else {
            out["dimensions"] = json!(sheet.dimensions);
        }
        if let (Some(id), Some(joint)) = (sheet.object, &sheet.joint) {
            out["id"] = json!(id);
            match model.objects.get(&id) {
                Some(object) => {
                    out["name"] = json!(object.name);
                    out["parts"] = sheets.geometry.model_for(sheet).0.joint_neighbours(id, joint).iter()
                        .map(|part| json!({"id": part.id, "name": model.objects[&part.id].name, "shown": part.shown})).collect();
                }
                None => out["missing_part"] = json!(true),
            }
        }
        if let Some(id) = sheet.object.filter(|_| !sheet.exploded) {
            out["id"] = json!(id);
            out["joinery"] = json!(sheet.machining.joinery);
            out["shaping"] = json!(sheet.machining.shaping);
            out["timber"] = json!(sheet.timber);
            if sheet.timber {
                out["running_dimensions"] = json!(sheet.annotations.iter().filter(|a| a.running).count());
            }
            match model.objects.get(&id) {
                Some(object) => {
                    let groups = sheets.geometry.part_groups();
                    out["name"] = json!(object.name);
                    out["mark"] = json!(sheets.mark(groups.representative(id)));
                    out["quantity"] = json!(groups.quantity(id));
                    out["material"] = json!(model.object_stock_material(object).map(|material| &material.name));
                }
                // The stage titles such a sheet "Missing part" and blocks the export.
                None => out["missing_part"] = json!(true),
            }
        }
        out
    }

    fn options_json(&self) -> Value {
        let paper = PAPERS.iter().find(|(paper, _)| *paper == self.prefs.paper).map(|(_, name)| *name);
        json!({
            "paper": paper,
            "orientation": if self.prefs.landscape { "landscape" } else { "portrait" },
            "units": self.prefs.units.map_or(json!("project"), |unit| json!(unit)),
            "length_format": self.prefs.fraction,
            "part_indicators": self.part_indicators,
        })
    }

    fn title_block_json(&self) -> Value {
        json!({"designer": self.set.designer, "client": self.set.client, "revision": self.set.revision})
    }

    fn current_sheet(&self) -> Option<usize> {
        (!self.set.sheets.is_empty()).then_some(self.prefs.current + 1)
    }

    fn report(&self, sheets: &Sheets) -> Value {
        let model = sheets.model();
        let groups = sheets.geometry.part_groups();
        let missing = self.missing(sheets);
        let parts: Vec<Value> = missing
            .parts
            .iter()
            .map(|(id, representative)| {
                json!({
                    "id": id,
                    "name": model.objects[id].name,
                    "mark": sheets.mark(*representative),
                    "quantity": groups.quantity(*id),
                })
            })
            .collect();
        // The conditions under which the stage enables its Export PDF button.
        let mut issues = Vec::new();
        let mut pages = 0;
        for (index, sheet) in self.set.sheets.iter().enumerate().filter(|(_, sheet)| sheet.included) {
            pages += 1;
            if !sheet.has_views() {
                issues.push(format!("Sheet {} has no views", index + 1));
            }
            if sheet.object.is_some_and(|id| !model.objects.contains_key(&id)) {
                issues.push(format!("Sheet {} draws a part that no longer exists", index + 1));
            }
        }
        if pages == 0 {
            issues.push("No sheet is included in the PDF".to_owned());
        }
        json!({
            "ok": true,
            "sheets": (0..self.set.sheets.len()).map(|index| self.sheet_json(index, sheets)).collect::<Vec<_>>(),
            "pages": pages,
            "current_sheet": self.current_sheet(),
            "title_block": self.title_block_json(),
            "options": self.options_json(),
            "missing": {"assembly": missing.assembly, "exploded": missing.exploded, "parts": parts},
            "ready_to_export": issues.is_empty(),
            "issues": issues,
        })
    }

    fn set_options(&mut self, arguments: Value, read_only: bool) -> Result<Value, String> {
        let args: OptionArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
        if args.is_empty() {
            return Err("Pass at least one option to change; get_drawings returns the options in use".into());
        }
        if let Some(name) = &args.paper {
            let paper = PAPERS.iter().find(|(_, known)| known == name);
            self.prefs.paper = paper.ok_or("paper must be a5, a4, a3, letter, legal or tabloid")?.0;
        }
        if let Some(orientation) = args.orientation {
            self.prefs.landscape = matches!(orientation, Orientation::Landscape);
        }
        if let Some(name) = &args.units {
            self.prefs.units = match name.as_str() {
                "project" => None,
                name => Some(
                    serde_json::from_value::<LengthUnit>(json!(name))
                        .ok()
                        .filter(|unit| *unit != LengthUnit::Kilometers)
                        .ok_or("units must be project, millimeters, centimeters, meters, inches, feet or yards")?,
                ),
            };
        }
        if let Some(format) = args.length_format {
            if !matches!(self.prefs.units, Some(LengthUnit::Inches | LengthUnit::Feet)) {
                return Err("length_format applies when units is inches or feet".into());
            }
            self.prefs.fraction = format;
        }
        if let Some(indicators) = args.part_indicators {
            self.part_indicators = indicators;
        }
        if let Some(sheet) = args.current_sheet {
            self.prefs.current = self.index(sheet)?;
        }
        let texts = [
            ("designer", args.designer, &mut self.set.designer),
            ("client", args.client, &mut self.set.client),
            ("revision", args.revision, &mut self.set.revision),
        ];
        for (field, value, target) in texts {
            let Some(value) = value else { continue };
            let value = line(field, &value, benchup_tools::MAX_QUOTE_TEXT)?;
            if read_only && value != *target {
                return Err(READ_ONLY.into());
            }
            *target = value;
        }
        Ok(json!({
            "ok": true,
            "options": self.options_json(),
            "title_block": self.title_block_json(),
            "current_sheet": self.current_sheet(),
        }))
    }

    fn add(&mut self, sheets: &Sheets, arguments: Value, read_only: bool) -> Result<Value, String> {
        let args: AddArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
        if read_only {
            return Err(READ_ONLY.into());
        }
        if args.id.is_some() && !matches!(args.kind, AddKind::Part | AddKind::Joint) {
            return Err("id applies to kind part and joint only".into());
        }
        let model = sheets.model();
        let missing = self.missing(sheets);
        let first = self.set.sheets.len();
        let position = |found: &dyn Fn(&DrawingSheet) -> bool| self.set.sheets.iter().position(found).map(|index| index + 1);
        let added: Vec<DrawingSheet> = match args.kind {
            AddKind::Assembly => {
                if let Some(sheet) = position(&|sheet| !sheet.exploded && sheet.object.is_none()) {
                    return Err(format!("Sheet {sheet} is already the assembly sheet; a set has one"));
                }
                vec![DrawingSheet::default()]
            }
            AddKind::Exploded => {
                if let Some(sheet) = position(&|sheet| sheet.exploded && sheet.joint.is_none()) {
                    return Err(format!("Sheet {sheet} is already the exploded view; a set has one"));
                }
                if !missing.exploded {
                    return Err("An exploded view needs at least two parts".into());
                }
                vec![exploded_sheet()]
            }
            AddKind::Part => {
                let id = args.id.ok_or("kind part needs the id of the object to draw")?;
                let object = model.objects.get(&id).ok_or_else(|| {
                    if model.contains_entity(&id) {
                        format!("entity {id} is not an object; pass a board, group or component")
                    } else {
                        format!("entity {id} does not exist")
                    }
                })?;
                if model.is_hidden(id) {
                    return Err(format!("object {id} is hidden, and the Drawings stage draws visible parts only"));
                }
                let groups = sheets.geometry.part_groups();
                let representative = groups.representative(id);
                let drawn = |sheet: &DrawingSheet| {
                    !sheet.exploded && sheet.object.is_some_and(|object| groups.representative(object) == representative)
                };
                if let Some(sheet) = position(&drawn) {
                    return Err(format!("Sheet {sheet} already draws this part; identical parts share one sheet"));
                }
                vec![sheets.part_sheet(object, representative)]
            }
            AddKind::Joint => {
                let id = args.id.ok_or("kind joint needs the id of the timber whose joints to draw")?;
                let object = model.objects.get(&id).filter(|_| model.is_board_object(id) && !model.is_hidden(id))
                    .ok_or_else(|| format!("{id} is not a visible part; pass one timber or board, not a group"))?;
                let sheet = joints::sheet(id, &object.name);
                sheets.geometry.model_for(&sheet).0.joint_drawing(id, &Default::default())?;
                vec![sheet]
            }
            AddKind::AllMissing => {
                let views = [
                    missing.assembly.then(DrawingSheet::default),
                    missing.exploded.then(exploded_sheet),
                ];
                let parts = missing
                    .parts
                    .iter()
                    .map(|(id, representative)| sheets.part_sheet(&model.objects[id], *representative));
                views.into_iter().flatten().chain(parts).collect()
            }
        };
        self.set.sheets.extend(added);
        let count = self.set.sheets.len();
        let added: Vec<Value> = (first..count).map(|index| self.sheet_json(index, sheets)).collect();
        let mut out = json!({"ok": true, "sheets": count});
        if added.is_empty() {
            out["note"] = json!("The set already has every sheet");
        } else {
            // Like the Add menu, the app shows the sheet that was added last.
            self.prefs.current = count - 1;
            out["sheet"] = json!(first + 1);
        }
        out["added"] = json!(added);
        Ok(out)
    }

    fn set_sheet(&mut self, sheets: &Sheets, arguments: Value, read_only: bool) -> Result<Value, String> {
        let args: SheetArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
        if read_only {
            return Err(READ_ONLY.into());
        }
        let index = self.index(args.sheet)?;
        if args.is_empty() {
            return Err("Pass at least one value to change; get_drawings lists every sheet's values".into());
        }
        let sheet = &mut self.set.sheets[index];
        if let Some(title) = &args.title {
            sheet.title = line("title", title, benchup_tools::MAX_SHEET_TITLE)?;
        }
        if let Some(included) = args.included {
            sheet.included = included;
        }
        if let Some(views) = &args.views {
            if views.is_empty() {
                return Err("views needs at least one view; set included to false to leave the sheet out of the PDF".into());
            }
            let mut drawn = [false; 7];
            for view in views {
                let position = VIEW_NAMES.iter().position(|name| name == view);
                drawn[position.ok_or_else(|| format!("unknown view {view}; the views are {}", VIEW_NAMES.join(", ")))?] = true;
            }
            sheet.views.copy_from_slice(&drawn[..4]);
            sheet.additional_views.copy_from_slice(&drawn[4..]);
        }
        if let Some(scale) = &args.scale {
            sheet.scale = scale_of(scale)?;
        }
        if let Some(dimensions) = args.dimensions {
            if sheet.exploded {
                return Err("dimensions does not apply to the exploded sheet".into());
            }
            sheet.dimensions = dimensions;
        }
        if let Some(back_edges) = args.back_edges {
            sheet.back_edges = back_edges;
        }
        if args.joinery.is_some() || args.shaping.is_some() {
            if sheet.exploded || sheet.object.is_none() {
                return Err("joinery and shaping apply to part sheets only".into());
            }
            sheet.machining.joinery = args.joinery.unwrap_or(sheet.machining.joinery);
            sheet.machining.shaping = args.shaping.unwrap_or(sheet.machining.shaping);
        }
        if let Some(timber) = args.timber {
            if sheet.exploded || sheet.object.is_none() {
                return Err("timber applies to part sheets only".into());
            }
            sheet.set_timber(timber);
        }
        if let Some(sequence) = &args.assembly_sequence {
            if !sheet.exploded {
                return Err("assembly_sequence applies to the exploded sheet only".into());
            }
            sheet.assembly_sequence = steps_text(sequence)?;
        }
        if let Some(shown) = &args.joint_parts {
            let (Some(joint), Some(id)) = (&mut sheet.joint, sheet.object) else {
                return Err("joint_parts applies to a joint sheet only".into());
            };
            // A part beyond one that is added now can be named in the same call.
            let geometry = sheets.geometry.model_for(&joints::sheet(id, "")).0;
            *joint = Default::default();
            loop {
                let before = joint.clone();
                for part in geometry.joint_neighbours(id, joint) {
                    joint.show(&part, shown.contains(&part.id));
                }
                if *joint == before {
                    break;
                }
            }
            let drawn = geometry.joint_neighbours(id, joint);
            if let Some(id) = shown.iter().find(|id| !drawn.iter().any(|part| part.shown && part.id == **id)) {
                return Err(format!("{id} touches neither the timber nor a shown part; get_drawings lists the parts that can be shown"));
            }
        }
        if args.dimension_from_zero == Some(true) {
            self.dimension_from_zero(sheets, index)?;
        }
        let mut out = self.sheet_json(index, sheets);
        out["ok"] = json!(true);
        Ok(out)
    }

    /// What the button of that name does: the page works out the dimensions.
    fn dimension_from_zero(&mut self, sheets: &Sheets, index: usize) -> Result<(), String> {
        if !self.set.sheets[index].timber {
            return Err("dimension_from_zero needs a timber sheet; pass timber: true as well".into());
        }
        let scene = Scene {
            name: String::new(),
            display: Default::default(),
            geometry: sheets.geometry.clone(),
            cut_layout: sheets.cut_layout,
        };
        let settings = settings(&self.set.sheets[index], &self.prefs);
        let mut source = None;
        page::Source::update(&mut source, &scene, &self.set, index, Default::default(), 0, false)?;
        let page = page::Page::build(source.as_mut().unwrap(), &scene, &self.set, index, &settings, false);
        running::apply(&mut self.set.sheets[index], &page);
        Ok(())
    }

    fn remove(&mut self, sheets: &Sheets, arguments: Value, read_only: bool) -> Result<Value, String> {
        let args: RemoveArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
        if read_only {
            return Err(READ_ONLY.into());
        }
        let index = self.index(args.sheet)?;
        let removed = self.sheet_json(index, sheets);
        self.set.sheets.remove(index);
        if index < self.prefs.current {
            self.prefs.current -= 1;
        }
        self.prefs.current = self.prefs.current.min(self.set.sheets.len().saturating_sub(1));
        Ok(json!({"ok": true, "removed": removed, "sheets": self.set.sheets.len()}))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Orientation {
    Landscape,
    Portrait,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionArgs {
    paper: Option<String>,
    orientation: Option<Orientation>,
    units: Option<String>,
    length_format: Option<LengthFormat>,
    part_indicators: Option<bool>,
    current_sheet: Option<usize>,
    designer: Option<String>,
    client: Option<String>,
    revision: Option<String>,
}

impl OptionArgs {
    fn is_empty(&self) -> bool {
        self.paper.is_none()
            && self.orientation.is_none()
            && self.units.is_none()
            && self.length_format.is_none()
            && self.part_indicators.is_none()
            && self.current_sheet.is_none()
            && self.designer.is_none()
            && self.client.is_none()
            && self.revision.is_none()
    }
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum AddKind {
    Assembly,
    Exploded,
    Part,
    Joint,
    AllMissing,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddArgs {
    kind: AddKind,
    id: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SheetArgs {
    sheet: usize,
    title: Option<String>,
    included: Option<bool>,
    views: Option<Vec<String>>,
    scale: Option<Value>,
    dimensions: Option<bool>,
    back_edges: Option<bool>,
    joinery: Option<bool>,
    shaping: Option<bool>,
    assembly_sequence: Option<String>,
    timber: Option<bool>,
    dimension_from_zero: Option<bool>,
    joint_parts: Option<BTreeSet<u64>>,
}

impl SheetArgs {
    fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.included.is_none()
            && self.views.is_none()
            && self.scale.is_none()
            && self.dimensions.is_none()
            && self.back_edges.is_none()
            && self.joinery.is_none()
            && self.shaping.is_none()
            && self.assembly_sequence.is_none()
            && self.timber.is_none()
            && self.joint_parts.is_none()
            && self.dimension_from_zero != Some(true)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveArgs {
    sheet: usize,
}

/// `fit` lets each view fill its tile; a number is the N of 1:N.
fn scale_of(value: &Value) -> Result<Option<u16>, String> {
    if value == "fit" {
        return Ok(None);
    }
    let denominator = value.as_u64().and_then(|denominator| u16::try_from(denominator).ok());
    denominator
        .filter(|denominator| SCALES.contains(denominator))
        .map(Some)
        .ok_or_else(|| "scale must be \"fit\" or 1, 2, 5, 10, 20, 50 or 100".into())
}

/// One line of text, as the stage's single-line fields keep it.
fn line(field: &str, value: &str, limit: usize) -> Result<String, String> {
    let value = value.trim();
    if value.chars().count() > limit {
        return Err(format!("{field} must be at most {limit} characters"));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{field} must be a single line of text"));
    }
    Ok(value.to_owned())
}

/// The assembly sequence: plain text with one step per line.
fn steps_text(value: &str) -> Result<String, String> {
    let value = value.replace("\r\n", "\n");
    let value = value.trim();
    if value.chars().count() > benchup_tools::MAX_QUOTE_TEXT {
        return Err(format!("assembly_sequence must be at most {} characters", benchup_tools::MAX_QUOTE_TEXT));
    }
    if value.chars().any(|character| character.is_control() && character != '\n') {
        return Err("assembly_sequence must be plain text with one step per line".into());
    }
    Ok(value.to_owned())
}
