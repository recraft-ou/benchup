//! Hardware placement, mounting operations and non-destructive travel preview.
use super::*;
use crate::inspector_table::{Column, InspectorTable, inspector_field};
use crate::renderer::cnc_view::{self, Geometry};
use benchup_core::assembly::{Bounds, Fitting, HandleAxis, Kind};
use glam::{DMat3, DMat4};
use sidebar::{DockSection, InspectorSide, SectionContents};
use std::sync::Arc;
#[path = "assembly_stage/controls.rs"]
mod controls;
#[path = "assembly_stage/viewport.rs"]
mod viewport;
use controls::{Dialog, Symbol, symbol};

pub(super) const NAVIGATION_TOOLS: [Tool; 3] = [Tool::Select, Tool::Orbit, Tool::Move];

pub(super) fn path_icon(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
        symbol(ui.painter(), args.rect.center(), 16., Symbol::Motion, color)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Section {
    Parts,
    List,
    Editor,
    Mounting,
    Motion,
    Placement,
    Check,
    Operations,
    Next,
    Clearance,
    Total,
    Guide,
    LidSetup,
}
impl DockSection for Section {
    type Visibility = (Mode, bool, bool, bool);
    fn visible(self, (mode, lid, summary, pull): Self::Visibility) -> bool {
        if pull && self == Self::Operations {
            return false;
        }
        if summary {
            return matches!(self, Self::Parts | Self::List | Self::Editor);
        }
        if lid {
            return matches!(
                self,
                Self::Parts | Self::Guide | Self::List | Self::LidSetup
            );
        }
        match self {
            Self::Guide | Self::LidSetup => false,
            Self::Parts | Self::List | Self::Editor => true,
            Self::Placement | Self::Check => mode == Mode::Hardware,
            Self::Mounting | Self::Operations | Self::Next => mode == Mode::Mounting,
            Self::Motion | Self::Clearance => mode == Mode::Motion,
            Self::Total => false,
        }
    }
    fn heading_size(self) -> Option<f32> {
        match self {
            Self::Editor | Self::LidSetup => Some(17.),
            Self::List | Self::Parts | Self::Guide => Some(13.),
            _ => None,
        }
    }
    fn compact(self) -> bool {
        true
    }
    fn fills_pane(self) -> bool {
        false
    }
    fn header_divider(self, _: Option<usize>) -> bool {
        !matches!(
            self,
            Self::Editor
                | Self::Parts
                | Self::Guide
                | Self::List
                | Self::LidSetup
                | Self::Placement
                | Self::Check
                | Self::Mounting
        )
    }
    fn header_action(self) -> sidebar::InspectorHeaderAction {
        if self == Self::Parts {
            sidebar::InspectorHeaderAction::BeforeChevron
        } else {
            sidebar::InspectorHeaderAction::None
        }
    }
    const SECTIONS: &'static [Self] = &[
        Self::Parts,
        Self::List,
        Self::Editor,
        Self::Mounting,
        Self::Motion,
        Self::Placement,
        Self::Check,
        Self::Operations,
        Self::Next,
        Self::Clearance,
        Self::Total,
        Self::Guide,
        Self::LidSetup,
    ];
    fn initial_before(self) -> Option<Self> {
        (self == Self::Guide).then_some(Self::List)
    }
    const ID_SALT: &'static str = "assembly_stage";
    fn index(self) -> usize {
        self as usize
    }
    fn key(self) -> &'static str {
        match self {
            Self::Parts => "assembly_parts",
            Self::List => "assembly_bill",
            Self::Editor => "assembly_editor",
            Self::Mounting => "assembly_mounting",
            Self::Motion => "assembly_motion",
            Self::Placement => "assembly_placement",
            Self::Check => "assembly_check",
            Self::Operations => "assembly_operations",
            Self::Next => "assembly_next",
            Self::Clearance => "assembly_clearance",
            Self::Total => "assembly_total",
            Self::Guide => "assembly_lid_guide",
            Self::LidSetup => "assembly_lid_setup",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Parts => tr!("assembly.assemblies"),
            Self::List => tr!("assembly.hardware"),
            Self::Editor => tr!("assembly.hardware"),
            Self::Mounting => tr!("assembly.ops"),
            Self::Motion => tr!("assembly.motion"),
            Self::Placement => tr!("assembly.placement"),
            Self::Check => tr!("assembly.fit"),
            Self::Operations => tr!("cnc.operations"),
            Self::Next => tr!("assembly.next"),
            Self::Clearance => tr!("assembly.clearance"),
            Self::Total => tr!("assembly.cost"),
            Self::Guide => tr!("assembly.lid_config"),
            Self::LidSetup => tr!("assembly.lid_open"),
        }
    }
    fn default_open(self) -> bool {
        true
    }
    fn default_side(self) -> InspectorSide {
        if matches!(self, Self::Parts | Self::List | Self::Guide) {
            InspectorSide::Left
        } else {
            InspectorSide::Right
        }
    }
    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "assembly/left",
            InspectorSide::Right => "assembly/right",
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Mode {
    #[default]
    Hardware,
    Mounting,
    Motion,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Options {
    pub(super) angles: Option<[f64; 2]>,
    pub(super) mode: Mode,
    zoom: f64,
    kind: Kind,
    front: u8,
    handle_face: Option<u8>,
    handle_alignment: [HandleAxis; 2],
    drill: bool,
    right: bool,
    vertical: bool,
    alternate: [bool; 4],
    pub(super) path: bool,
    orbit: bool,
    positioning: bool,
    face: usize,
    lid_step: u8,
    lid_edge: u8,
    lid_count: u8,
    lid_gap: f64,
    lid_steel: bool,
    lid_limit: f64,
    lid_drill: bool,
    lid_shelf: bool,
    lid_model: bool,
    lid_face: usize,
    #[serde(deserialize_with = "controls::catalog::restore")]
    catalog: controls::catalog::Catalog,
    library_open: bool,
    library_query: String,
    catalog_query: String,
    product_view: controls::preview::View,
    placement_view: controls::preview::View,
}
impl Options {
    fn remember_placement(&mut self, f: &Fitting) {
        self.drill = f.drill;
        if f.lid {
            self.lid_edge = f.front;
            self.lid_steel = f.alternate;
            self.lid_count = f.count;
            self.lid_gap = f.offset;
            self.lid_drill = f.drill;
            self.lid_limit = f.limit;
        } else {
            self.kind = f.kind;
            if f.kind != Kind::Pull {
                self.front = f.front;
            }
            self.right = f.right;
            self.alternate[f.kind as usize] = f.alternate;
        }
    }

    fn fitting(&self, part: u64, kind: Kind) -> Fitting {
        let mut f = Fitting {
            part,
            front: self.face_for(kind),
            right: self.right,
            vertical: self.vertical,
            handle_position: (kind == Kind::Pull).then_some(self.handle_alignment),
            drill: self.drill,
            ..Default::default()
        };
        f.set_product(kind, self.alternate[kind as usize]);
        f
    }

    fn face_for(&self, kind: Kind) -> u8 {
        if kind == Kind::Pull
            && let Some(face @ 0..=Fitting::BOTTOM) = self.handle_face
        {
            return face;
        }
        self.front.min(3)
    }
}
impl Default for Options {
    fn default() -> Self {
        Self {
            angles: None,
            mode: Mode::Hardware,
            zoom: 1.,
            kind: Kind::Hinge,
            front: 0,
            handle_face: None,
            handle_alignment: Default::default(),
            drill: true,
            right: false,
            vertical: false,
            alternate: [false; 4],
            path: true,
            orbit: false,
            positioning: false,
            face: 0,
            lid_step: 0,
            lid_edge: 0,
            lid_count: 2,
            lid_gap: 45.,
            lid_steel: false,
            lid_limit: 90.,
            lid_drill: true,
            lid_shelf: false,
            lid_model: false,
            lid_face: 0,
            catalog: Default::default(),
            library_open: false,
            library_query: String::new(),
            catalog_query: String::new(),
            product_view: Default::default(),
            placement_view: Default::default(),
        }
    }
}
#[derive(Default)]
pub(super) struct State {
    pub(super) options: Options,
    revision: Option<u64>,
    active: Option<u64>,
    // Only saved IDs live in the document. An edit owns its candidate and a
    // cached copy of the evaluated boards without the old mounting holes.
    editing: bool,
    clean: Option<Box<Model>>,
    draft: Fitting,
    scene: Option<Scene>,
    surfaces: Option<Arc<surface_appearance::Catalog>>,
    boards: Box<BoardView>,
    position: f64,
    playing: bool,
    lid_saved: bool,
    closing: bool,
    dragging: bool,
    pub(super) interact_hover: Option<usize>,
    pub(super) position_target: Option<u64>,
    position_release: Option<Pos2>,
    placement_drag: Option<viewport::PlacementDrag>,
    pivot: Option<DVec3>,
    pub(super) frame_model: bool,
    contacts: BTreeSet<u64>,
    dialog: Option<Dialog>,
    catalog_edit: Option<controls::catalog::Edit>,
    catalog_preview: controls::preview::Preview,
    picker: Option<controls::panels::Picker>,
    error: Option<&'static str>,
}
#[derive(Default)]
struct BoardView {
    snapshot: renderer::ModelSnapshot,
    faces: renderer::FaceCache,
    entities: renderer::EntityCache,
    cache: renderer::SceneCache,
}

struct Scene {
    source: Fitting,
    parent_motion: Option<Fitting>,
    preview: bool,
    gpu: Arc<cnc_view::Assembly>,
    travel_bounds: Option<(DVec3, DVec3)>,
    ids: Vec<u64>,
    // Map the retained mesh's (body, block) back to a fitting and mounting center.
    hardware: std::collections::BTreeMap<(usize, usize), (u64, DVec3)>,
    body: Option<Bounds>,
    stop: Option<(f64, u64)>,
    obstacle: Option<Bounds>,
    pull: Option<Bounds>,
}
fn title(m: &Model, id: u64) -> String {
    m.objects
        .get(&id)
        .map_or_else(|| "—".into(), |p| format!("{} (#{id})", p.name))
}
pub(super) fn lines(model: &Model, selected: &BTreeSet<u64>) -> Vec<(String, usize, f64)> {
    fitting_lines(model, selected, None, None)
}
fn fitting_lines(
    model: &Model,
    selected: &BTreeSet<u64>,
    omit: Option<u64>,
    draft: Option<&Fitting>,
) -> Vec<(String, usize, f64)> {
    let mut rows: Vec<(String, usize, f64)> = vec![];
    let ids = model.expand_entities(selected);
    let mut add = |name: String, count, price| {
        if let Some(row) = rows.iter_mut().find(|(n, _, p)| name == *n && *p == price) {
            row.1 += count;
        } else {
            rows.push((name, count, price));
        }
    };
    for f in model
        .fittings
        .iter()
        .filter(|(id, _)| Some(**id) != omit)
        .map(|(_, f)| f)
        .chain(draft)
        .filter(|f| !model.is_hidden(f.part) && (selected.is_empty() || ids.contains(&f.part)))
    {
        let mut label = f.product().to_string();
        if let Some(spec) = &f.spec {
            label.push_str(&format!(" · {}", spec.finish));
            if f.kind != Kind::Pull || f.knob {
                label.push_str(&format!(
                    " · {}{}",
                    spec.size,
                    if f.kind == Kind::Hinge && !f.lid {
                        "°"
                    } else {
                        " mm"
                    }
                ));
            }
        }
        if f.kind == Kind::Pull && !f.knob {
            label.push_str(&format!(" · {} mm", f.spacing));
        }
        add(label, f.quantity(), f.unit_price);
        if f.clips() > 0 {
            add(tr!("assembly.clips").into(), f.clips(), 1.25);
        }
    }
    rows
}
fn csv(rows: &[(String, usize, f64)], code: &str) -> Vec<u8> {
    let mut text = format!(
        "\u{feff}{};{};{} ({});{} ({})\r\n",
        tr!("assembly.hardware"),
        tr!("estimate_pdf.quantity"),
        tr!("time_estimates.price"),
        code,
        tr!("estimate_pdf.total"),
        code
    );
    for (name, n, price) in rows {
        text += &format!(
            "\"{}\";{n};{price:.2};{:.2}\r\n",
            name.replace('"', "\"\""),
            *n as f64 * price
        );
    }
    text.into_bytes()
}
impl Scene {
    fn matches(&self, draft: &Fitting, preview: bool) -> bool {
        let mut key = draft.clone();
        key.unit_price = self.source.unit_price;
        key.drill = self.source.drill;
        key == self.source && preview == self.preview
    }

    fn boards(
        model: &Model,
        moving: &BTreeSet<u64>,
    ) -> (Vec<u64>, Vec<Geometry>, Vec<(u64, bool, Bounds)>) {
        let mut ids = Vec::new();
        let mut parts = Vec::new();
        let mut boxes = Vec::new();
        for (&id, o) in &model.objects {
            if !model.is_board_object(id) || model.is_hidden(id) {
                continue;
            }
            let faces: Vec<_> = o
                .entities
                .iter()
                .copied()
                .filter(|f| model.faces.contains_key(f) && !model.hidden.contains(f))
                .collect();
            if faces.is_empty() {
                continue;
            }
            let moves = moving.contains(&id);
            if let Some(bounds) = Bounds::from_points(
                faces
                    .iter()
                    .flat_map(|id| &model.faces[id].vertices)
                    .map(|v| model.vertices[v].position),
            ) {
                boxes.push((id, moves, bounds));
            }
            ids.push(id);
            parts.push(Geometry {
                faces,
                moving: moves,
                ..Default::default()
            });
        }
        (ids, parts, boxes)
    }

    fn finish(f: &Fitting) -> cnc_view::Finish {
        match (f.kind, f.alternate) {
            (Kind::Hinge, false) if f.lid => cnc_view::Finish::Brass,
            (Kind::Pull, false) | (Kind::Pins, true) => cnc_view::Finish::Brass,
            (Kind::Pull, true) => cnc_view::Finish::Black,
            _ => cnc_view::Finish::Steel,
        }
    }

    fn travel_path(f: &Fitting, body: Bounds, limit: f64) -> Vec<[DVec3; 2]> {
        let point = f.frame() * f.travel_point(body);
        let at = |i| {
            f.motion(body, f64::from(i) * limit / 64.)
                .transform_point3(point)
        };
        (0..64).map(|i| [at(i), at(i + 1)]).collect()
    }

    fn new(
        stock: &Model,
        model: &Model,
        active: Option<u64>,
        draft: &Fitting,
        faces: Option<&renderer::FaceCache>,
        preview: bool,
    ) -> Self {
        let moving = stock.expand_entities(&BTreeSet::from([draft.part]));
        let (mut ids, mut parts, mut boxes) = Self::boards(model, &moving);
        let mut pull = None;
        let mut hardware = std::collections::BTreeMap::new();
        for (key, f) in stock
            .fittings
            .iter()
            .filter(|(id, _)| Some(**id) != active)
            .map(|(&id, f)| (Some(id), f))
            .chain([(active, draft)])
        {
            let Ok(layout) = f.layout(stock) else {
                continue;
            };
            let frame = f.frame();
            for (owner, b) in layout.metal {
                let points = b.corners().map(|p| frame * p);
                let finish = if preview && key.is_none() {
                    cnc_view::Finish::Preview
                } else {
                    Self::finish(f)
                };
                let i = if let Some(i) = ids.iter().position(|&id| id == owner) {
                    i
                } else if model.objects.contains_key(&owner) && !model.is_hidden(owner) {
                    parts.push(Geometry {
                        moving: moving.contains(&owner),
                        ..Default::default()
                    });
                    ids.push(owner);
                    parts.len() - 1
                } else {
                    continue;
                };
                let blocks = &mut parts[i].hardware;
                let start = blocks.len();
                blocks.push((points, finish, key));
                if !f.lid && f.kind == Kind::Hinge && owner == f.part {
                    let sign = if f.right { -1. } else { 1. };
                    for (offset, half) in [
                        (DVec3::new(0., 0.004, 0.), DVec3::new(0.015, 0.003, 0.013)),
                        (
                            DVec3::new(-sign * 0.017, 0.009, 0.),
                            DVec3::new(0.026, 0.004, 0.007),
                        ),
                    ] {
                        let center = b.center() + offset;
                        let block = Bounds {
                            lo: center - half,
                            hi: center + half,
                        };
                        blocks.push((block.corners().map(|v| frame * v), finish, key));
                    }
                }
                if let Some(key) = key {
                    for j in start..blocks.len() {
                        hardware.insert((i, j), (key, b.center()));
                    }
                }
                if f.kind == Kind::Pull
                    && !model.is_hidden(owner)
                    && let Some(bounds) = Bounds::from_points(points.into_iter())
                {
                    if moving.contains(&owner) {
                        pull = Some(bounds);
                    }
                    boxes.push((owner, moving.contains(&owner), bounds));
                }
            }
        }
        // A pull on a moving board follows its saved motion, even while
        // its mounting face, spacing or position is being previewed.
        let parent_motion = if draft.kind == Kind::Pull {
            stock
                .fittings
                .values()
                .find(|f| f.max_travel() > 0. && f.part == draft.part)
                .cloned()
        } else {
            None
        };
        let motion = parent_motion.as_ref().unwrap_or(draft);
        let body = motion.bounds(stock, motion.part);
        let stop = body.and_then(|b| first_contact(motion, b, &boxes));
        let obstacle = stop.and_then(|(_, id)| boxes.iter().find(|v| v.0 == id).map(|v| v.2));
        // Retain one travel ribbon. Only the pose and visibility change during playback.
        let mut path = vec![];
        if let Some(b) = body
            && motion.max_travel() > 0.
        {
            let stop = stop.map_or(motion.limit, |(v, _)| v.min(motion.limit));
            path = Self::travel_path(motion, b, stop);
        }
        let gpu = match faces {
            Some(faces) => cnc_view::Assembly::hardware(model, &parts, &path, faces),
            // Standalone clearance checks do not have a viewport cache.
            None => cnc_view::Assembly::build(model, &parts, &path),
        };
        // Fit and clip the full sweep once, including the moving hardware.
        // Changing the angle should never move the camera or rescan the model.
        let mut travel_bounds = gpu.posed_bounds(DMat4::IDENTITY, None, false);
        if let Some((lo, hi)) = &mut travel_bounds
            && let Some(b) = body
            && !path.is_empty()
            && let Some((min, max)) = gpu.posed_bounds(DMat4::IDENTITY, None, true)
        {
            let corners = Bounds { lo: min, hi: max }.corners();
            for i in 1..=64 {
                let pose = motion.motion(b, motion.limit * i as f64 / 64.);
                for p in corners {
                    let p = pose.transform_point3(p);
                    *lo = lo.min(p);
                    *hi = hi.max(p);
                }
            }
        }
        Self {
            parent_motion,
            source: draft.clone(),
            preview,
            gpu,
            travel_bounds,
            hardware,
            ids,
            body,
            stop,
            obstacle,
            pull,
        }
    }
}
// Hinges rotate about one cardinal axis. The six face normals therefore
// cover all distinct separating axes. This is conservative for
// shaped stock. Check the swept range once, never per playback frame.
fn first_contact(f: &Fitting, body: Bounds, boxes: &[(u64, bool, Bounds)]) -> Option<(f64, u64)> {
    if f.max_travel() == 0. {
        return None;
    }
    let moving: Vec<_> = boxes.iter().filter(|v| v.1).collect();
    let fixed: Vec<_> = boxes.iter().filter(|v| !v.1).collect();
    let hit = |amount| {
        let pose = f.motion(body, amount);
        let rot = DMat3::from_mat4(pose);
        for (_, _, a) in &moving {
            let ha = (a.hi - a.lo) * 0.5;
            let center = pose.transform_point3(a.center());
            for (id, _, b) in &fixed {
                let hb = (b.hi - b.lo) * 0.5;
                let delta = b.center() - center;
                if [
                    DVec3::X,
                    DVec3::Y,
                    DVec3::Z,
                    rot.x_axis,
                    rot.y_axis,
                    rot.z_axis,
                ]
                .iter()
                .all(|&n| {
                    n.dot(delta).abs() + 1e-6
                        < hb.dot(n.abs()) + ha.dot((rot.transpose() * n).abs())
                }) {
                    return Some(*id);
                }
            }
        }
        None
    };
    let steps = (f.max_travel() * 2.).ceil() as usize;
    for i in 0..=steps {
        let mut high = i as f64 * 0.5;
        if let Some(id) = hit(high) {
            let mut low = (high - 0.5).max(0.);
            for _ in 0..10 {
                let mid = (low + high) * 0.5;
                if hit(mid).is_some() {
                    high = mid
                } else {
                    low = mid
                }
            }
            return Some((low, id));
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FittingStatus {
    Preview,
    Modified,
    Applied,
}

impl FittingStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Preview => tr!("assembly.preview_only"),
            Self::Modified => tr!("assembly.pending"),
            Self::Applied => tr!("assembly.applied"),
        }
    }
}

impl State {
    // Camera pose, drilling sheet and playback never change the document.
    // Compare the actual fitting, including offsets and the linked-drill option.
    fn status(&self, m: &Model) -> FittingStatus {
        match self.active.and_then(|key| m.fittings.get(&key)) {
            None => FittingStatus::Preview,
            Some(saved) if *saved == self.draft => FittingStatus::Applied,
            Some(_) => FittingStatus::Modified,
        }
    }

    fn pending(&self, m: &Model) -> bool {
        self.draft.part != 0 && (self.editing || self.status(m) != FittingStatus::Applied)
    }
    fn clear_fitting(&mut self) {
        self.active = None;
        self.draft = Fitting::default();
        self.reset();
        self.options.mode = Mode::Hardware;
    }
    fn motion(&self) -> &Fitting {
        self.scene.as_ref().map_or(&self.draft, |sc| {
            sc.parent_motion.as_ref().unwrap_or(&sc.source)
        })
    }
    pub(super) fn can_move_lid(&self) -> bool {
        self.motion().lid
    }
    pub(super) fn is_lid(&self) -> bool {
        self.draft.lid
    }
    pub(super) fn at_endpoint(&self, open: bool) -> bool {
        self.position == if open { self.end() } else { 0. }
    }
    pub(super) fn set_endpoint(&mut self, open: bool) {
        self.playing = false;
        self.position = if open { self.end() } else { 0. };
    }
    pub(super) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }
    pub(super) fn positioning(&self) -> bool {
        self.options.positioning && !self.show_pattern() && self.picker.is_none()
    }
    pub(super) fn navigation(&self) -> Option<Tool> {
        Some(if self.options.positioning {
            Tool::Move
        } else if self.options.orbit {
            Tool::Orbit
        } else {
            Tool::Select
        })
    }
    pub(super) fn hint(&self, model: &Model) -> std::borrow::Cow<'static, str> {
        if self.positioning() {
            return tr!("assembly.position_hint").into();
        }
        if self.draft.part == 0 {
            return if self.options.orbit {
                tr!("tools.orbit")
            } else {
                tr!("assembly.interact")
            }
            .into();
        }
        let status = if self.editing && self.active.is_some() {
            FittingStatus::Modified
        } else {
            self.status(model)
        };
        if self.picker.is_none()
            && !self.options.orbit
            && (status == FittingStatus::Modified || self.draft.max_travel() == 0.)
        {
            return format!(
                "{} · {} · {}",
                status.label(),
                controls::name(model, self.draft.part),
                controls::product(&self.draft).0
            )
            .into();
        }
        let message = if self.picker.is_some() {
            tr!("assembly.pick_hint")
        } else if self.show_pattern() {
            tr!("assembly.centers")
        } else if self.options.orbit {
            tr!("tools.orbit")
        } else if self.is_lid() {
            tr!("assembly.lid_move")
        } else if self.draft.max_travel() > 0. {
            tr!("assembly.drag")
        } else {
            tr!("assembly.interact")
        };
        message.into()
    }
    pub(super) fn reset_project(&mut self) {
        let options = std::mem::take(&mut self.options);
        *self = Self::default();
        self.options = options;
    }

    #[cfg(test)]
    fn new_fitting(&mut self, part: u64) {
        let o = &self.options;
        self.draft = o.fitting(part, o.kind);
        if let Some(item) = o.catalog.preferred(&self.draft) {
            item.apply(&mut self.draft);
        }
        self.active = None;
        self.reset();
    }
    pub(super) fn can_switch_view(&self) -> bool {
        self.draft.part != 0 && self.picker.is_none()
    }
    pub(super) fn show_pattern(&self) -> bool {
        self.can_switch_view()
            && self.options.mode == Mode::Mounting
            && (!self.draft.lid || !self.options.lid_model)
    }
    fn reset(&mut self) {
        self.editing = false;
        self.placement_drag = None;
        self.interact_hover = None;
        self.position_target = None;
        self.position_release = None;
        self.clean = None;
        self.picker = None;
        self.lid_saved = false;
        self.closing = false;
        self.position = 0.;
        self.playing = false;

        self.error = None;
        self.scene = None;
    }
    fn contact(&self) -> Option<(f64, u64)> {
        let sc = self.scene.as_ref()?;
        let actual = sc.stop.filter(|(n, _)| *n < self.motion().limit);
        if self.draft.lid
            && !self.lid_saved
            && self.options.lid_shelf
            && let Some(b) = sc.body
        {
            let d = b.hi.y - b.lo.y;
            let h = b.hi.z - self.draft.lid_axis(b).z;
            if d.hypot(h) > 0.155 {
                let angle = ((0.155 / d.hypot(h)).asin() - h.atan2(d))
                    .to_degrees()
                    .max(0.);
                if angle < actual.map_or(self.draft.limit, |a| a.0) {
                    return Some((angle, 0)); // synthetic plane, never a document entity
                }
            }
        }
        actual
    }
    fn end(&self) -> f64 {
        self.contact().map_or(self.motion().limit, |v| v.0)
    }
}
impl BenchUpApp {
    pub(super) fn assembly_shortcuts(&mut self, ctx: &egui::Context) {
        if self.assembly.picker.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                self.assembly.picker = None;
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
                self.assembly.finish_pick(&self.doc.model, true);
            }
            return;
        }
        if self.assembly.pending(&self.doc.model)
            && !self.assembly.dialog_open()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.cancel_fitting();
            return;
        }
        if self.assembly.show_pattern() {
            return;
        }
        for tool in NAVIGATION_TOOLS {
            if let Some(key) = Key::from_name(self.general_settings.tool_shortcut(tool))
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
            {
                self.assembly_navigation(tool);
                ctx.request_repaint();
                return;
            }
        }
        if let Some(key) = self.general_settings.volume.hotkey()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
        {
            self.toggle_printer_volume(ctx);
        }
    }

    pub(super) fn assembly_navigation(&mut self, tool: Tool) {
        if self.assembly.show_pattern() {
            self.assembly_drilling(false);
        }
        self.assembly.options.orbit = tool == Tool::Orbit;
        self.assembly.options.positioning = tool == Tool::Move;
        self.assembly.placement_drag = None;
        self.assembly.position_target = None;
        self.assembly.position_release = None;
        self.assembly.dragging = false;
        if tool == Tool::Move {
            self.assembly.playing = false;
        }
        self.setting_orbit_focus = false;
    }

    /// The drawing is a view of the current fitting. Never restart the lid
    /// guide, switch the active fitting or reset the selected navigation tool.
    pub(super) fn assembly_drilling(&mut self, drilling: bool) {
        let a = &mut self.assembly;
        if a.show_pattern() == drilling {
            if !drilling && !a.is_lid() && a.options.mode == Mode::Motion {
                a.options.mode = Mode::Hardware;
                a.playing = false;
            }
            return;
        }
        self.setting_orbit_focus = false;
        a.playing = false;
        a.dragging = false;
        a.placement_drag = None;
        if a.draft.lid {
            a.options.lid_model = !drilling;
        }
        a.options.mode = if drilling || (a.draft.lid && !a.lid_saved && a.options.lid_step == 2) {
            Mode::Mounting
        } else if a.draft.lid && (a.lid_saved || a.options.lid_step != 1) {
            Mode::Motion
        } else {
            Mode::Hardware
        };
    }

    pub(super) fn select_fitting(&mut self, id: u64) {
        if let Some(f) = self.doc.model.fittings.get(&id) {
            self.assembly.active = Some(id);
            self.assembly.draft = f.clone();
            self.assembly.reset();
            self.assembly.position = match f.kind {
                Kind::Hinge => f.limit.min(92.),
                Kind::Slide => f.limit.min(210.),
                _ => 0.,
            };
            self.assembly.options.mode = if f.lid {
                self.assembly.lid_saved = true;
                Mode::Motion
            } else {
                Mode::Hardware
            };
            self.selected = BTreeSet::from([f.part]);
        }
    }
    fn fitting_for_part(&self, id: u64) -> Option<u64> {
        let m = &self.doc.model;
        let mut part = Some(id);
        while let Some(p) = part {
            if let Some((&key, _)) = m
                .fittings
                .iter()
                .find(|(_, f)| f.part == p && f.max_travel() > 0.)
            {
                return Some(key);
            }
            part = m.parent(p);
        }
        m.fittings
            .iter()
            .find_map(|(&key, f)| (f.part == id).then_some(key))
    }
    fn pick_assembly(&mut self, id: u64) {
        if let Some(key) = self.fitting_for_part(id) {
            self.select_fitting(key);
        } else {
            self.selected = BTreeSet::from([id]);
            self.assembly.clear_fitting();
        }
    }
    fn cancel_fitting(&mut self) {
        let sheet = self.assembly.show_pattern();
        if let Some(id) = self
            .assembly
            .active
            .filter(|id| self.doc.model.fittings.contains_key(id))
            .or_else(|| self.doc.model.fittings.keys().next().copied())
        {
            self.select_fitting(id);
            if sheet {
                self.assembly_drilling(true);
            }
        } else {
            self.assembly.clear_fitting();
        }
    }
    fn commit_fitting(
        &mut self,
        ctx: &egui::Context,
        key: Option<u64>,
        f: &Fitting,
        remove: bool,
    ) -> bool {
        if self.project.blocked()
            || self.history_preview.is_some()
            || !self.shared_edit_allowed(ctx)
        {
            return false;
        }
        let targets = f
            .parts()
            .chain(
                key.and_then(|k| self.doc.model.fittings.get(&k))
                    .into_iter()
                    .flat_map(|f| f.parts()),
            )
            .collect();
        if !self.shared_fastener_edit_allowed(ctx, &targets) {
            self.say(ctx, tr!("assembly.invalid"));
            return false;
        }
        let before = self.doc.model.clone();
        let part = f.part;
        match self
            .doc
            .model
            .set_fitting(key, (!remove).then(|| f.clone()))
        {
            Ok(id) => {
                self.finish_edit(tr!("assembly.hardware"), before, ctx);
                self.assembly.revision = Some(self.document_revision(ctx));
                if remove {
                    self.selected = BTreeSet::from([part]);
                    if let Some(next) = self
                        .assembly
                        .active
                        .filter(|&k| k != id && self.doc.model.fittings.contains_key(&k))
                        .or_else(|| self.doc.model.fittings.keys().next().copied())
                    {
                        self.select_fitting(next);
                    } else {
                        self.assembly.clear_fitting();
                    }
                    self.say(ctx, tr!("assembly.removed"));
                } else {
                    let o = &mut self.assembly.options;
                    o.remember_placement(f);
                    if f.kind == Kind::Pull {
                        o.handle_face = Some(f.front);
                        if !f.knob {
                            o.vertical = f.vertical;
                        }
                        // Keep preferred edge insets. Free placement on one
                        // particular board is local to its fitting.
                        o.handle_alignment = f.handle_axes().map(|axis| match axis {
                            HandleAxis::Center(_) => HandleAxis::default(),
                            edge => edge,
                        });
                    }
                    let sheet = key.is_some() && self.assembly.show_pattern();
                    let position = (key.is_some() && self.assembly.active == key)
                        .then_some(self.assembly.position);
                    self.select_fitting(id);
                    if let Some(position) = position {
                        self.assembly.position = position;
                    }
                    if sheet {
                        self.assembly_drilling(true);
                    }
                }
                true
            }
            Err(e) => {
                self.assembly.error = Some(e);
                self.say(ctx, e);
                false
            }
        }
    }
    pub(super) fn assembly_stage(&mut self, ui: &mut egui::Ui) {
        let revision = self.document_revision(ui.ctx());
        if self.assembly.revision != Some(revision) {
            self.assembly.dialog = None;
            self.assembly.picker = None;
            let mode = self.assembly.options.mode;
            let id = self
                .assembly
                .active
                .filter(|k| self.doc.model.fittings.contains_key(k));
            if let Some(k) = id {
                self.select_fitting(k)
            } else {
                let m = &self.doc.model;
                let selected = self
                    .selected
                    .iter()
                    .find(|p| m.objects.contains_key(p))
                    .copied();
                let saved = m
                    .fittings
                    .iter()
                    .find(|(_, f)| Some(f.part) == selected)
                    .or_else(|| m.fittings.iter().next())
                    .map(|(&id, _)| id);
                if let Some(id) = saved {
                    self.select_fitting(id);
                } else {
                    if let Some(id) = selected
                        .or_else(|| State::suggest_lid(m, &self.assembly.options))
                        .or_else(|| m.objects.keys().next().copied())
                    {
                        self.selected = BTreeSet::from([id]);
                    }
                    self.assembly.clear_fitting();
                }
            }
            self.assembly.contacts.clear();
            self.assembly.revision = Some(revision);
            if self.assembly.draft.part != 0 && (!self.assembly.draft.lid || mode == Mode::Mounting)
            {
                self.assembly.options.mode = mode;
            }
            if self.assembly.draft.max_travel() == 0. && mode == Mode::Motion {
                self.assembly.options.mode = Mode::Hardware;
            }
        }
        if !self.doc.model.objects.is_empty() {
            let catalog = surface_appearance::Catalog::for_viewport(
                ui.ctx(),
                &self.general_settings.stock,
                &self.time_estimates,
                revision,
                &self.doc.model,
            );
            if self
                .assembly
                .surfaces
                .as_ref()
                .is_none_or(|old| !Arc::ptr_eq(old, &catalog))
            {
                self.assembly.surfaces = Some(catalog);
            }
            self.assembly
                .refresh(&self.doc.model, &mut self.joinery_geometry);
        }
        let mut layout = std::mem::take(&mut self.assembly_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        layout.show_stage_sidebars(ui, &mut widths, 360., self);
        self.assembly_sidebar = layout;
        [self.left_inspector_width, self.inspector_width] = widths;
        // Reuse the same viewport, menus and tool layout as Design without
        // replacing the modeling tool the user will return to.
        let tool = self.tool;
        self.tool = self.assembly.navigation().unwrap_or(Tool::Select);
        self.viewport_panel(ui);
        self.tool = tool;
        self.assembly_dialog(ui.ctx());
    }

    pub(super) fn assembly_body(&mut self, ui: &mut egui::Ui, response: &egui::Response) {
        self.assembly
            .refresh(&self.doc.model, &mut self.joinery_geometry);
        self.assembly_view(ui, response);
    }
}
impl State {
    // Inference and rendering must use the same machined faces, with the
    // fitting's previous mounting holes removed during a placement edit.
    fn finished_boards<'a>(
        model: &'a Model,
        geometry: &'a mut joinery::GeometryCache,
        clean_cache: &'a mut Option<Box<Model>>,
        active: Option<u64>,
        preview: bool,
    ) -> &'a Model {
        if preview && clean_cache.is_none() && active.is_some() {
            *clean_cache = boards_without_fitting(model, active).map(Box::new);
        }
        if preview && let Some(clean) = clean_cache.as_deref() {
            clean
        } else if model.has_machining() {
            geometry.update_in_scope(model, MainSection::Assembly.joinery_scope(model));
            &geometry.result.as_ref().unwrap().model
        } else {
            model
        }
    }

    fn refresh(&mut self, model: &Model, geometry: &mut joinery::GeometryCache) {
        let preview = self.pending(model);
        let shown = &self.draft;
        if self
            .scene
            .as_ref()
            .is_none_or(|sc| !sc.matches(shown, preview))
        {
            let shown = shown.clone();
            let finished =
                Self::finished_boards(model, geometry, &mut self.clean, self.active, preview);
            let boards = &mut self.boards;
            let revision = boards.snapshot.update_scene(finished);
            boards.faces.update_for_revision(finished, revision);
            boards.entities.update_for_revision(finished, revision);
            self.scene = Some(Scene::new(
                model,
                finished,
                self.active,
                &shown,
                Some(&boards.faces),
                preview,
            ));
            self.position = self.position.min(self.end());
            if !preview && let Some(id) = self.active {
                if self.contact().is_some() {
                    self.contacts.insert(id);
                } else {
                    self.contacts.remove(&id);
                }
            }
        }
    }
}
fn boards_without_fitting(stock: &Model, owner: Option<u64>) -> Option<Model> {
    let id = owner?;
    if stock.fittings.get(&id)?.holes.is_empty() {
        return None;
    }
    let mut clean = stock.clone();
    clean.set_fitting(Some(id), None).ok()?;
    if clean.has_machining() {
        let mut geometry = joinery::GeometryCache::default();
        geometry.update_in_scope(&clean, MainSection::Assembly.joinery_scope(&clean));
        if let Some(result) = geometry.result {
            return Some(result.model);
        }
    }
    Some(clean)
}
fn unit(f: &Fitting) -> &'static str {
    if f.kind == Kind::Hinge { "°" } else { " mm" }
}

fn number(ui: &mut egui::Ui, label: &str, value: &mut f64, min: f64, max: f64, suffix: &str) {
    inspector_field(ui, label, label, |ui| {
        ui.add(
            egui::DragValue::new(value)
                .range(min..=max)
                .speed(0.5)
                .suffix(suffix),
        )
    });
}
fn hinge_placement(ui: &mut egui::Ui, f: &mut Fitting) {
    for (key, label, value) in [
        ("hinge_top", tr!("assembly.top"), &mut f.top),
        ("hinge_bottom", tr!("assembly.bottom"), &mut f.bottom),
    ] {
        inspector_field(ui, key, label, |ui| {
            ui.add(
                egui::DragValue::new(value)
                    .range(28.0..=3000.)
                    .speed(1.)
                    .max_decimals(2)
                    .suffix(" mm"),
            )
        });
    }
    inspector_field(ui, "hinge_count", tr!("estimate_pdf.quantity"), |ui| {
        // Only one digit is needed, so reserve the standard value button and gap.
        let spacing = ui.spacing();
        ui.spacing_mut().slider_width =
            (ui.available_width() - spacing.interact_size.x - spacing.item_spacing.x).max(20.);
        ui.control_slider(egui::Slider::new(&mut f.count, 2..=6).integer())
    });
}

fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::Hinge => tr!("assembly.hinges"),
        Kind::Slide => tr!("assembly.slides"),
        Kind::Pull => tr!("assembly.pulls"),
        Kind::Pins => tr!("assembly.pins"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assembly_stage_status_compares_the_fitting_not_the_view() {
        let mut m = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup"))
            .unwrap()
            .model;
        let mut a = State::default();
        a.draft = a.options.fitting(346, Kind::Pull);
        a.draft.front = Fitting::TOP;
        assert_eq!(a.status(&m), FittingStatus::Preview);
        let key = m.set_fitting(None, Some(a.draft.clone())).unwrap();
        a.active = Some(key);
        a.draft = m.fittings[&key].clone();
        a.options.mode = Mode::Mounting;
        a.options.orbit = true;
        a.options.face = 1;
        assert_eq!(a.status(&m), FittingStatus::Applied);
        a.draft.drill = false;
        assert_eq!(a.status(&m), FittingStatus::Modified);
        a.draft.drill = true;
        a.draft.spacing += 2.;
        assert_eq!(a.status(&m), FittingStatus::Modified);
        a.draft = m.fittings[&key].clone();
        assert_eq!(a.status(&m), FittingStatus::Applied);
        assert!(a.begin_lid(&m, 346, true));
        assert_eq!(a.status(&m), FittingStatus::Preview);
    }

    #[test]
    fn panel_picker_preserves_the_draft_until_confirmation() {
        let m = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup"))
            .unwrap()
            .model;
        let mut a = State::default();
        assert!(a.begin_lid(&m, 346, true));
        let before = a.draft.clone();
        a.start_pick(&m);
        let p = a.picker.as_mut().unwrap();
        assert_eq!(p.walls.len(), 4);
        p.select(239);
        assert!(p.invalid);
        assert_eq!(p.selected, Some(293));
        p.select(133);
        a.finish_pick(&m, false);
        assert_eq!(a.draft, before);
        a.start_pick(&m);
        a.picker.as_mut().unwrap().select(186);
        a.finish_pick(&m, true);
        assert_eq!((a.draft.front, a.draft.support), (3, Some(186)));
        assert!(a.draft.layout(&m).is_ok());
        assert!(m.fittings.is_empty());
    }
    #[test]
    fn lid_four_edges_open_vertically_with_live_holes_and_no_door_clips() {
        let original =
            crate::project_files::decode(include_bytes!("../../../assets/start/box.bup"))
                .unwrap()
                .model;
        let mut a = State::default();
        assert_eq!(State::suggest_lid(&original, &a.options), Some(346));
        assert!(a.begin_lid(&original, 346, false));
        assert_eq!(a.draft.front, 0);
        for (front, panel) in [(0, 293), (1, 133), (2, 79), (3, 186)] {
            let mut m = original.clone();
            let mut f = a.draft.clone();
            f.lid_edge(&m, front);
            assert_eq!(f.support, Some(panel));
            assert_eq!(f.clips(), 0);
            let b = f.bounds(&m, f.part).unwrap();
            let axis = f.frame() * f.lid_axis(b);
            let pose = f.motion(b, 90.);
            assert!(pose.transform_point3(axis).distance(axis) < 1e-9);
            let tip = pose.transform_point3(f.frame() * f.travel_point(b));
            assert!((tip.z - axis.z - (b.hi.y - b.lo.y)).abs() < 1e-9);
            assert_eq!(Scene::new(&m, &m, None, &f, None, false).stop, None);
            let id = m.set_fitting(None, Some(f.clone())).unwrap();
            assert_eq!(m.hardware_cost(&BTreeSet::new()), 13.);
            assert_eq!(m.fittings[&id].holes.len(), 8);
            for h in &m.fittings[&id].holes {
                assert_eq!(m.fitting_owner(*h), Some(id));
            }
            assert!(m.evaluate_joinery().errors.is_empty());
            let mut m: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
            f.count = 3;
            f.offset = 36.;
            m.set_fitting(Some(id), Some(f.clone())).unwrap();
            assert_eq!(m.fittings[&id].holes.len(), 12);
            f.lid_edge(&m, (front + 1) % 4);
            m.set_fitting(Some(id), Some(f.clone())).unwrap();
            m.validate().unwrap();
            assert_eq!(m.drills().len(), 12);
            f.drill = false;
            m.set_fitting(Some(id), Some(f)).unwrap();
            assert!(m.drills().is_empty());
            m.set_fitting(Some(id), None).unwrap();
            assert!(m.fittings.is_empty());
        }
    }
    #[test]
    fn lid_review_stops_at_an_overhead_shelf_and_keeps_settings() {
        let m = crate::project_files::decode(include_bytes!("../../../assets/start/box.bup"))
            .unwrap()
            .model;
        let mut a = State::default();
        assert!(a.begin_lid(&m, 346, true));
        a.go_lid(3);
        a.options.lid_shelf = true;
        a.refresh(&m, &mut Default::default());
        assert_eq!(a.end().floor(), 45.);
        let b = a.scene.as_ref().unwrap().body.unwrap();
        let shelf = Bounds {
            lo: DVec3::new(0., 0., 0.2765),
            hi: DVec3::new(0.3, 0.2, 0.3),
        };
        let (hit, id) = first_contact(&a.draft, b, &[(346, true, b), (222, false, shelf)]).unwrap();
        assert_eq!(id, 222);
        assert!((hit - a.end()).abs() < 0.01);
        a.draft.limit = 43.;
        assert!(a.contact().is_none());
        let restored: Options =
            serde_json::from_str(&serde_json::to_string(&a.options).unwrap()).unwrap();
        assert_eq!(a.options, restored);
        assert_eq!(
            serde_json::from_str::<Options>("{}").unwrap().lid_limit,
            90.
        );
        assert!(!serde_json::from_str::<Fitting>("{}").unwrap().lid);
    }

    #[test]
    fn assembly_mode_switches_retain_the_same_docks_and_toolbar_settings() {
        for mode in [Mode::Hardware, Mode::Mounting, Mode::Motion] {
            let options = Options {
                mode,
                orbit: true,
                face: 1,
                path: false,
                angles: Some([0.1, 0.5]),
                ..Default::default()
            };
            let restored: Options =
                serde_json::from_str(&serde_json::to_string(&options).unwrap()).unwrap();
            assert_eq!(options, restored);
            assert!(
                Section::Parts.visible((mode, false, false, false))
                    && Section::List.visible((mode, false, false, false))
                    && Section::Editor.visible((mode, false, false, false))
            );
            assert_eq!(
                Section::Placement.visible((mode, false, false, false)),
                mode == Mode::Hardware
            );
            assert_eq!(
                Section::Operations.visible((mode, false, false, false)),
                mode == Mode::Mounting
            );
            assert_eq!(
                Section::Clearance.visible((mode, false, false, false)),
                mode == Mode::Motion
            );
        }
    }

    #[test]
    fn assembly_machining_keeps_finger_joints_and_a_routed_lid_during_motion() {
        use benchup_core::{Ray, router::Settings};

        let mut model =
            crate::project_files::decode(include_bytes!("../../../assets/start/box.bup"))
                .unwrap()
                .model;
        // The lid's front top edge is 140 mm above the base of the box.
        let lid = 346;
        model.edit_context = Some(lid);
        model
            .drill(345, DVec3::new(0.15, 0.1, 0.14), 0.012, Some(0.008))
            .unwrap();
        model.routes.insert(
            336,
            Settings {
                width: 0.005,
                angle_degrees: 45.,
                ..Default::default()
            },
        );
        // Entering Assembly from Design with the lid open for editing must
        // restore the joints on all the other boards too.
        let mut geometry = joinery::GeometryCache::default();
        geometry.update(&model);
        let mut state = State::default();
        state.new_fitting(lid);
        state.refresh(&model, &mut geometry);
        let scene = state.scene.as_ref().unwrap();
        let mesh = scene.gpu.clone();
        let pick = |origin: DVec3, direction, pose: DMat4| {
            let ray = Ray {
                origin: mesh.point(pose.transform_point3(origin)),
                direction: pose.transform_vector3(direction),
            };
            let (index, point) = mesh.hit_pose(ray, mesh.normalized(pose)).unwrap();
            (scene.ids[index], point)
        };
        // The same corner alternates between the two boards along its height.
        let owners: BTreeSet<_> = (0..12)
            .map(|i| {
                let start = DVec3::new(0.006, -0.1, 0.005 + 0.01 * i as f64);
                pick(start, DVec3::Y, DMat4::IDENTITY).0
            })
            .collect();
        assert_eq!(owners, BTreeSet::from([79, 133]));
        // Pick the chamfer and the blind hole floor before and after swinging.
        for angle in [0., 60.] {
            let pose = state.draft.motion(scene.body.unwrap(), angle);
            for (y, z) in [(0.002, 0.137), (0.1, 0.132)] {
                let (owner, point) = pick(DVec3::new(0.15, y, 0.4), -DVec3::Z, pose);
                assert_eq!(owner, lid);
                assert!((point.z - z).abs() < 1e-6, "{point:?}");
            }
        }
        state.position = 20.;
        state.refresh(&model, &mut geometry);
        assert!(Arc::ptr_eq(&mesh, &state.scene.as_ref().unwrap().gpu));
    }

    pub(super) fn fitting_test_model() -> Model {
        let mut m = Model::default();
        let mut board = |lo: [f64; 3], hi: [f64; 3]| {
            let a = DVec3::from_array(lo) * 0.001;
            let size = DVec3::from_array(hi) * 0.001 - a;
            let x = DVec3::X * size.x;
            let y = DVec3::Y * size.y;
            let body = Model::solid_from_rectangle([a, a + x, a + x + y, a + y], DVec3::Z * size.z)
                .unwrap();
            let ids = m.paste_entities(&body, DVec3::ZERO);
            m.make_object(&ids, false, "Board").unwrap()
        };
        let left = board([0., 2., 0.], [18., 414., 750.]);
        let door = board([2., -20., 2.], [498., -2., 558.]);
        let right = board([491., 2., 0.], [509., 414., 750.]);
        let shelf = board([20., 14., 270.], [489., 393., 288.]);
        let slider = board([34., 2., 590.], [475., 355., 730.]);
        let obstacle = board([-118., -540., 0.], [-100., 410., 560.]);
        m.locked.insert(obstacle);
        let mut fitting = Fitting {
            part: door,
            support: Some(left),
            ..Default::default()
        };
        m.set_fitting(None, Some(fitting.clone())).unwrap();
        fitting.set_product(Kind::Pull, false);
        fitting.vertical = true;
        fitting.right = true;
        fitting.offset = 48.;
        m.set_fitting(None, Some(fitting)).unwrap();
        for (part, kind) in [(shelf, Kind::Pins), (slider, Kind::Slide)] {
            let mut fitting = Fitting {
                part,
                support: Some(left),
                opposite: Some(right),
                ..Default::default()
            };
            fitting.set_product(kind, false);
            m.set_fitting(None, Some(fitting)).unwrap();
        }
        m
    }

    #[test]
    fn assembly_clearance_and_estimate_track_the_active_part() {
        let model = fitting_test_model();
        let (&id, hinge) = model.fittings.iter().next().unwrap();
        let items = lines(&model, &BTreeSet::new());
        assert_eq!(items.iter().map(|r| r.1).sum::<usize>(), 8);
        assert_eq!(model.hardware_cost(&BTreeSet::new()), 47.);
        let scene = Scene::new(&model, &model, Some(id), hinge, None, false);
        let closed = scene.gpu.posed_bounds(DMat4::IDENTITY, None, true).unwrap();
        let motion = hinge.motion(scene.body.unwrap(), 90.);
        let open = scene.gpu.posed_bounds(motion, None, true).unwrap();
        assert!(open.0.y < closed.0.y - 0.3);
        let (angle, obstacle) = scene.stop.unwrap();
        assert!(angle > 90. && angle < 110., "{angle}");
        assert!(model.locked.contains(&obstacle));
        assert!(scene.ids.contains(&obstacle));
        let (&slide_id, slide) = model
            .fittings
            .iter()
            .find(|(_, f)| f.kind == Kind::Slide)
            .unwrap();
        assert_eq!(
            Scene::new(&model, &model, Some(slide_id), slide, None, false).stop,
            None
        );
        for scope in [
            BTreeSet::new(),
            BTreeSet::from([hinge.part]),
            BTreeSet::from([slide.part]),
        ] {
            let total = lines(&model, &scope)
                .iter()
                .map(|(_, n, p)| *n as f64 * p)
                .sum::<f64>();
            assert_eq!(total, model.hardware_cost(&scope));
        }
    }
}
