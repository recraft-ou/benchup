//! Project-owned assembly and part sheets. Preview and print use the same
//! vector geometry, orthographic cameras and physical paper composition.
use super::*;

pub(super) const SEARCH_ID: &str = "drawings/search";
use crate::{
    cutting_plan::{CuttingPlan, piece_mark},
    project_files,
    screenshots::{self, Format, Paper, Settings},
};
use benchup_core::{DrawingMachining, DrawingSet, DrawingSheet, connections::ConnectionOperation};
#[cfg(all(test,not(target_arch="wasm32")))]
use {eframe::wgpu,screenshot_dialog::Capture};
use benchup_core::document::{DrawingBlock,DrawingContent,DrawingEdge,DrawingPlacement,DrawingTarget};
#[path = "drawing_projection.rs"]
mod projection;
#[path = "drawing_page.rs"]
mod page;
#[path = "drawing_joints.rs"]
mod joints;
#[path = "drawing_running.rs"]
mod running;
#[path = "drawing_canvas.rs"]
mod canvas;
#[path = "drawing_angle.rs"]
mod angle;
#[path = "drawing_tolerance.rs"]
mod tolerance;
#[path = "drawing_tools.rs"]
mod tools;
use sidebar::{DockSection, InspectorHeaderAction, InspectorSide, SectionContents};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

#[path = "drawing_machining.rs"]
mod machining;
use machining::MachiningNotes;
#[path = "drawing_layout.rs"]
pub(crate) mod layout;
#[cfg(test)]
use benchup_core::document::DrawingSection;
use benchup_core::document::{DrawingTool, DrawingTolerance, DrawingTolerances};
use benchup_core::part_groups::PartGroups;
#[path = "drawings_agent.rs"]
mod agent;
pub(super) use agent::{AgentSet, call as agent_call, geometry as agent_geometry};

// Screenshot view indices in DrawingSheet field order (views, then additional_views).
const VIEWS: [usize; 7] = [1, 2, 5, 7, 3, 4, 6];
const MIN_PREVIEW_ZOOM: f32 = 50.;
const MAX_PREVIEW_ZOOM: f32 = 1200.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum ExportScope {
    Current,
    #[default]
    All,
}

fn exportable(sheet: &DrawingSheet, model: &Model) -> bool {
    sheet.object.is_none_or(|id| model.objects.contains_key(&id))
}

impl ExportScope {
    fn sheets(self, set: &DrawingSet, current: usize) -> impl Iterator<Item = &DrawingSheet> {
        set.sheets.iter().enumerate().filter_map(move |(i, sheet)| {
            let export = match self {
                Self::Current => i == current,
                Self::All => sheet.included,
            };
            export.then_some(sheet)
        })
    }

    fn available(self, set: &DrawingSet, current: usize, model: &Model) -> bool {
        let mut sheets = self.sheets(set, current).peekable();
        sheets.peek().is_some() && sheets.all(|sheet| exportable(sheet, model))
    }

    fn snapshot(self, set: &DrawingSet, current: usize) -> DrawingSet {
        DrawingSet {
            // An explicit single-sheet export is independent of the saved inclusion checkbox.
            sheets: self.sheets(set, current).cloned().map(|mut sheet| {
                sheet.included = true;
                sheet
            }).collect(),
            tolerances: set.tolerances,
            designer: set.designer.clone(),
            client: set.client.clone(),
            revision: set.revision.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    sheet_filter: String,
    export_scope: ExportScope,
    paper: Paper,
    landscape: bool,
    current: usize,
    zoom: f32,
    // Offset from the canvas center, as a fraction of the zoomed paper size.
    pan: Vec2,
    filter: String,
    units: Option<benchup_core::LengthUnit>,
    fraction: benchup_core::LengthFormat,
    fractional_precision: Option<u8>,
    length_precision: Option<u8>,
    angle_precision: Option<u8>,
    drawing_tool: DrawingTool,
    #[serde(skip_serializing)]
    last_annotation: DrawingTool,
    edit_view: u8,
    grid_mm: f32,
    grid_snap: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            sheet_filter: String::new(),
            export_scope: ExportScope::default(),
            paper: Paper::A3,
            landscape: true,
            current: 0,
            zoom: 100.,
            pan: Vec2::ZERO,
            filter: String::new(),
            units: None,
            fraction: Default::default(),
            fractional_precision: None,
            length_precision: None,
            angle_precision: None,
            drawing_tool: DrawingTool::Select,
            last_annotation: DrawingTool::Edge,
            edit_view: 1,
            grid_mm: DrawingSheet::DEFAULT_GRID_MM,
            grid_snap: true,
        }
    }
}

impl Preferences {
    fn grid_step(&self) -> f32 {
        page::grid_step(self.grid_mm)
    }

    pub(super) fn initialize_sheets(&self, sheets: &mut [DrawingSheet]) {
        for sheet in sheets {
            if sheet.blocks.is_none() && sheet.view_layout.is_empty() {
                sheet.template_grid_mm = Some(self.grid_mm);
            }
        }
    }

    fn viewport(&self) -> PaperView {
        PaperView {zoom: self.zoom, pan: self.pan}
    }

    fn remember_view(&mut self, view: PaperView) {
        self.zoom = view.zoom;
        self.pan = view.pan;
    }
}

/// Shared framing for CNC layouts and drawing pages. Pan is a fraction
/// of the zoomed paper, so resizing a sidebar keeps the same focus.
#[derive(Clone, Copy)]
pub(super) struct PaperView {
    pub zoom: f32,
    pub pan: Vec2,
}
impl PaperView {
    fn zoom_at(&mut self, anchor: Vec2, fit: Vec2, scroll: f32) {
        let old = self.zoom;
        self.zoom = (old * (scroll * 0.003).exp()).clamp(MIN_PREVIEW_ZOOM, MAX_PREVIEW_ZOOM);
        if self.zoom != old && fit.min_elem() > 0. {
            // Keep the same point on the sheet under the cursor.
            self.pan += anchor / fit * (100. / self.zoom - 100. / old);
        }
    }

    pub(super) fn scroll_paper(&mut self, ui: &egui::Ui, canvas: Rect, fit: Vec2, cursor: Pos2, speed: f32) {
        let line = ui.ctx().options(|options| options.input_options.line_scroll_speed);
        let anchor = cursor - canvas.center();
        // Use each event's modifiers. Smoothed deltas can outlive a key
        // release, and egui consumes Ctrl-wheel as zoom on most platforms.
        ui.input_mut(|input| {
            input.smooth_scroll_delta = Vec2::ZERO;
            for event in &input.events {
                match *event {
                    egui::Event::MouseWheel { unit, delta, modifiers, .. } if delta.is_finite() => {
                        let delta = delta * match unit {
                            egui::MouseWheelUnit::Point => 1.,
                            egui::MouseWheelUnit::Line => line,
                            egui::MouseWheelUnit::Page => canvas.height(),
                        };
                        if modifiers.ctrl {
                            self.zoom_at(anchor, fit, (delta.y + delta.x) * speed);
                        } else {
                            // Some platforms already redirect Shift-wheel to X.
                            let pan = if modifiers.shift {
                                egui::vec2(delta.y + delta.x, 0.)
                            } else {
                                delta
                            };
                            self.paper_rect(canvas, fit, pan);
                        }
                    }
                    // Browsers may report Ctrl-wheel as a pinch gesture.
                    egui::Event::Zoom(factor) if factor.is_finite() && factor > 0. => {
                        self.zoom_at(anchor, fit, factor.ln() / 0.003 * speed);
                    }
                    _ => {}
                }
            }
        });
    }

    pub(super) fn paper_rect(&mut self, canvas: Rect, fit: Vec2, drag: Vec2) -> Rect {
        let size = fit * (self.zoom / 100.);
        if size.min_elem() > 0. {
            // Keep at least a small strip of the sheet within reach on both axes.
            let overlap = size.min(canvas.size()).min(Vec2::splat(32.));
            let limit = ((canvas.size() + size) * 0.5 - overlap) / size;
            self.pan = (self.pan + drag / size).clamp(-limit, limit);
        }
        Rect::from_center_size(canvas.center() + self.pan * size, size)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum Section {
    Sheets,
    Views,
    Set,
    TitleBlock,
    Annotations,
    Tolerances,
}
impl DockSection for Section {
    type Visibility = ();
    const SECTIONS: &'static [Self] = &[Self::Sheets, Self::Views, Self::Set, Self::TitleBlock, Self::Tolerances, Self::Annotations];
    const ID_SALT: &'static str = "drawings";
    fn index(self) -> usize {
        self as usize
    }
    fn key(self) -> &'static str {
        match self {
            Self::Sheets => "drawings_sheets",
            Self::Views => "drawings_views",
            Self::Set => "drawings_set",
            Self::TitleBlock => "drawings_title_block",
            Self::Annotations => "drawings_annotations",
            Self::Tolerances => "drawings_tolerances",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Sheets => tr!("cutting_view.sheets"),
            Self::Views => tr!("drawings.this_sheet"),
            Self::TitleBlock => tr!("drawings.title_block"),
            Self::Set => tr!("drawings.set"),
            Self::Annotations => tr!("drawings.annotations"),
            Self::Tolerances => tr!("drawings.general_tolerances"),
        }
    }
    fn visible(self, _: ()) -> bool {
        true
    }
    fn default_open(self) -> bool {
        true
    }
    fn compact(self) -> bool {
        true
    }
    fn header_action(self) -> InspectorHeaderAction {
        match self {
            Self::Sheets => InspectorHeaderAction::AddAtRight,
            _ => InspectorHeaderAction::None,
        }
    }
    fn header_divider(self, count: Option<usize>) -> bool {
        self != Self::Sheets && count.is_some()
    }
    fn default_side(self) -> InspectorSide {
        if self == Self::Sheets {
            InspectorSide::Left
        } else {
            InspectorSide::Right
        }
    }
    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "drawings/left",
            InspectorSide::Right => "drawings/right",
        }
    }
}

#[derive(Clone, PartialEq)]
struct PreviewKey {
    revision: u64,
    tolerances: DrawingTolerances,
    sheet: DrawingSheet,
    settings: Settings,
    display: benchup_core::DisplaySettings,
    name: String,
    language: benchup_core::i18n::Language,
    units: benchup_core::UnitSettings,
    sheet_info: Option<DrawingSheetInfo>,
    marks_respect_grain: bool,
    editable: bool,
}

type SheetThumbnails = BTreeMap<usize,(PreviewKey,Arc<page::Page>)>;

#[derive(Default)]
pub(super) struct State {
    pub preferences: Preferences,
    thumbnails: SheetThumbnails,
    geometry: Option<(u64, benchup_core::i18n::Language, Arc<SheetGeometry>)>,
    key: Option<PreviewKey>,
    source: Option<page::Source>,
    preview: Option<Arc<page::Page>>,
    error: Option<String>,
    export: Option<Export>,
    rename_sheet: Option<(usize, String)>,
    editor: layout::Editor,
    canvas: canvas::Canvas,
    history: canvas::History,
}
impl State {
    pub(super) fn export_progress(&self) -> Option<(usize, usize)> {
        self.export.as_ref().map(|job| (job.sheet_index + 1, job.set.sheets.len()))
    }
    pub(super) fn reset_document(&mut self) {
        self.thumbnails.clear();
        self.rename_sheet = None;
        self.geometry = None;
        self.editor = Default::default();
        self.canvas = Default::default();
        self.history = Default::default();
        self.source = None;
        self.clear_preview();
    }
    fn clear_preview(&mut self) {
        self.key = None;
        self.preview = None;
        self.error = None;
    }
}

fn title<'a>(sheet: &'a DrawingSheet, model: &'a Model) -> &'a str {
    if !sheet.title.trim().is_empty() {
        return sheet.title.trim();
    }
    if sheet.blank {return tr!("drawings.blank");}
    if sheet.joint.is_some() {
        return tr!("drawings.joints");
    }
    if sheet.exploded {
        return tr!("drawings.exploded");
    }
    match sheet.object {
        None => tr!("drawings.assembly"),
        Some(id) => model
            .objects
            .get(&id)
            .map_or(tr!("drawings.missing"), |o| o.name.as_str()),
    }
}

fn sheet_heading(project: &str, sheet: &str) -> String {
    match (project.trim(), sheet.trim()) {
        ("", name) | (name, "") => name.to_owned(),
        (project, sheet) => [sheet, project].join(tr!("app.selection_separator")),
    }
}

fn settings(sheet: &DrawingSheet, prefs: &Preferences) -> Settings {
    let mut views = [false; 8];
    let enabled = sheet.views.into_iter().chain(sheet.additional_views);
    views[0] = sheet.section.is_some();
    for (view, on) in VIEWS.into_iter().zip(enabled) {
        views[view] = on;
    }
    Settings {
        views,
        paper: prefs.paper,
        landscape: prefs.landscape,
        combined: true,
        format: Format::Pdf,
        dpi: 150,
    }
}

pub(super) fn selected_views(settings: &Settings) -> Vec<usize> {
    VIEWS.into_iter().filter(|&view| settings.views[view]).collect()
}

pub(super) fn sheet_views(settings: &Settings, sheet: &DrawingSheet) -> Vec<usize> {
    let mut views = selected_views(settings);
    if sheet.section.is_some() {
        views.push(layout::SECTION);
    }
    views
}

fn caption(
    sheet: &DrawingSheet,
    model: &Model,
    set: &DrawingSet,
    index: usize,
    total: usize,
    quantity: Option<usize>,
) -> String {
    let mut fields = vec![format!("{index} / {total}"), title(sheet, model).to_owned()];
    if let Some(count) = quantity {
        fields.push(tr!("common.pieces", count = count));
    }
    if let Some(material) = sheet
        .object
        .and_then(|id| model.objects.get(&id))
        .and_then(|o| model.object_stock_material(o))
    {
        fields.push(material.name.clone());
    }
    if let Some(scale) = uniform_scale(sheet) {
        fields.push(format!("1:{scale}"));
    }
    for (label, value) in [
        (tr!("drawings.designer"), &set.designer),
        (tr!("drawings.client"), &set.client),
        (tr!("drawings.revision"), &set.revision),
    ] {
        if !value.trim().is_empty() {
            fields.push(format!("{label}  {value}"));
        }
    }
    fields.join("   ·   ")
}

#[derive(Clone, PartialEq)]
pub(super) struct DrawingSheetInfo {
    pub(super) exploded: bool,
    title: String,
    sequence: String,
    designer: String,
    client: String,
    revision: String,
    page: String,
}

#[derive(Default)]
pub(super) struct SheetDetails {
    pub(super) sheet_info: Option<DrawingSheetInfo>,
    pub(super) machining: MachiningNotes,
    pub(super) quantity: Option<usize>,
    pub(super) drawing: DrawingSheet,
    pub(super) tolerances: DrawingTolerances,
    pub(super) bores: layout::Bores,
    pub(super) part: Option<PartInfo>,
    /// Pieces that are this part's mirror image.
    pub(super) mirrored: usize,
    pub(super) marks: BTreeMap<u64, String>,
    pub(super) omitted_design_dimensions: bool,
    pub(super) joints: Option<joints::Joints>,
}

pub(super) struct PartInfo {
    blank: DVec3,
    finished: DVec3,
    grain: Option<DVec3>,
    /// The reference faces chosen on the part, as they look on the sheet.
    pub(super) primary: bool,
    pub(super) secondary: Option<DVec3>,
}

fn view_grid(count: usize, landscape: bool) -> [u32; 2] {
    match (count, landscape) {
        (0..=1, _) => [1, 1],
        (2, _) => [2, 1],
        (3..=4, _) => [2, 2],
        (_, true) => [4, 2],
        (_, false) => [2, 4],
    }
}

/// Divide the drawing area into one or two 2×2 blocks in reading order.
pub(super) fn sheet_view_tile(
    size: [u32; 2],
    landscape: bool,
    count: usize,
    index: usize,
) -> ([u32; 2], [u32; 2]) {
    // A single row of views can span the height of its grid.
    let block = (index / 4) as u32;
    let cell = (index % 4) as u32;
    let [cols, rows] = view_grid(count, landscape);
    let col = cell % 2 + if landscape { 2 * block } else { 0 };
    let row = cell / 2 + if landscape { 0 } else { 2 * block };
    let offset = [col * size[0] / cols, row * size[1] / rows];
    let end = [(col + 1) * size[0] / cols, (row + 1) * size[1] / rows];
    (offset, [end[0] - offset[0], end[1] - offset[1]])
}

impl DrawingSheetInfo {
    fn for_sheet(set: &DrawingSet, index: usize, model: &Model) -> Self {
        let sheet = &set.sheets[index];
        Self {
            exploded: sheet.exploded,
            title: title(sheet, model).to_owned(),
            sequence: sheet.assembly_sequence.clone(),
            designer: set.designer.clone(),
            client: set.client.clone(),
            revision: set.revision.clone(),
            page: if sheet.included {
                let number = set.sheets[..=index].iter().filter(|s| s.included).count();
                let total = set.sheets.iter().filter(|s| s.included).count();
                format!("{number} / {total}")
            } else {
                String::new()
            },
        }
    }
}

enum SheetAction {
    Export,
    Rename,
    Delete,
}

fn sheet_context_menu(
    ui: &mut egui::Ui,
    card: &egui::Response,
    index: usize,
    sheet: &mut DrawingSheet,
    model: &Model,
) -> Option<SheetAction> {
    // The frame owns the popup, including clicks on its thumbnail, caption and controls.
    let id = ui.make_persistent_id(("drawings/sheet_menu", index));
    let open = card.enabled() && card.container_secondary_clicked();
    if !open && !egui::Popup::is_id_open(ui.ctx(), id) {
        return None;
    }
    let popup = egui::Popup::context_menu(card)
        .id(id)
        .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
        .show(|ui| {
            crate::menu::style(ui.style_mut());
            ui.set_width(230.);
            canvas::menu_group(ui, "sheet_layout", title(sheet, model));
            let item = |label, icon| BenchUpApp::menu_item_button(ui, label, Some(icon));
            let export = item(tr!("drawings.export_sheet"), "export_pdf");
            let rename = item(tr!("context_menu.rename"), "rename");
            let delete = item(tr!("common.delete"), "delete");
            if ui.add_enabled(exportable(sheet, model), export).clicked() {
                ui.close();
                return Some(SheetAction::Export);
            }
            BenchUpApp::menu_checkbox(ui, &mut sheet.included, tr!("drawings.include"));
            ui.separator();
            if ui.add(rename).clicked() {
                ui.close();
                return Some(SheetAction::Rename);
            }
            if ui.add(delete).clicked() {
                ui.close();
                return Some(SheetAction::Delete);
            }
            None
        })?;
    ui.painter().rect_stroke(
        card.rect,
        10,
        Stroke::new(1.5, ControlPalette::for_ui(ui).focus),
        egui::StrokeKind::Inside,
    );
    popup.inner
}

struct Sections<'a> {
    visible: Vec<usize>,
    thumbnails: &'a SheetThumbnails,
    /// The one part that is selected in the project.
    selected: Option<u64>,
    doc: &'a mut Document,
    geometry: &'a SheetGeometry,
    prefs: &'a mut Preferences,
    cut_layout: crate::cutting_layout::Settings,
    export: Option<(ExportScope, usize)>,
    rename_sheet: &'a mut Option<(usize, String)>,
    canvas: &'a mut canvas::Canvas,
    editor: &'a mut layout::Editor,
    page: Option<&'a page::Page>,
    review: &'a [String],
}
impl Sections<'_> {
    fn sheet_picker(&mut self, ui: &mut egui::Ui, button: egui::Response) {
        let label = tr!("drawings.add");
        let model = &self.doc.model;
        let set = &mut self.doc.drawings;
        let first_new = set.sheets.len();
        let width = (ui.ctx().content_rect().width() - 36.).clamp(1., 336.);
        egui::Popup::menu(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .gap(5.)
            .width(width + 24.)
            .frame(egui::Frame::popup(ui.style()).inner_margin(12).corner_radius(10))
            .accessible_name(label)
            .show(|ui| {
                ui.set_width(width);
                let has_assembly = set
                    .sheets
                    .iter()
                    .any(|sheet| !sheet.blank && !sheet.exploded && sheet.object.is_none());
                let can_add_exploded = model.objects.len() >= 2
                    && !set.sheets.iter().any(|sheet| sheet.exploded && sheet.joint.is_none());
                let groups = self.geometry.part_groups();
                let existing = part_sheet_representatives(set, groups);
                let marks = self.geometry.cut_list_marks(self.cut_layout);
                let part_title = |representative, name: &str| {
                    marks
                        .get(&representative)
                        .map(|mark| marked_part_name(mark, name))
                };
                let mut missing_parts = model
                    .objects
                    .values()
                    .filter(|obj| !model.is_hidden(obj.id))
                    .map(|obj| (groups.representative(obj.id), obj))
                    .filter(|(representative, _)| !existing.contains(representative))
                    .peekable();
                if ui.button(tr!("drawings.blank")).clicked() {
                    set.sheets.push(DrawingSheet {
                        blank: true,
                        views: [false; 4],
                        blocks: Some(Vec::new()),
                        ..Default::default()
                    });
                    self.prefs.current = set.sheets.len() - 1;
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !has_assembly || can_add_exploded || missing_parts.peek().is_some(),
                        egui::Button::new(tr!("drawings.add_all")),
                    )
                    .clicked()
                {
                    if !has_assembly {
                        set.sheets.push(DrawingSheet::default());
                    }
                    if can_add_exploded {
                        set.sheets.push(exploded_sheet());
                    }
                    let mut added = BTreeSet::new();
                    set.sheets.extend(
                        missing_parts
                            .filter(|(representative, _)| added.insert(*representative))
                            .map(|(representative, obj)| {
                                part_sheet(model, obj.id, part_title(representative, &obj.name))
                            }),
                    );
                    self.prefs.current = set.sheets.len() - 1;
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(!has_assembly, egui::Button::new(tr!("drawings.assembly")))
                    .clicked()
                {
                    set.sheets.push(DrawingSheet::default());
                    self.prefs.current = set.sheets.len() - 1;
                    ui.close();
                }
                if ui
                    .add_enabled(
                        can_add_exploded,
                        egui::Button::new(tr!("drawings.exploded")),
                    )
                    .clicked()
                {
                    set.sheets.push(exploded_sheet());
                    self.prefs.current = set.sheets.len() - 1;
                    ui.close();
                }
                if ui
                    .add_enabled(self.selected.is_some(), egui::Button::new(tr!("drawings.joints_of_selected")))
                    .clicked()
                    && let Some(object) = self.selected.and_then(|id| model.objects.get(&id))
                {
                    set.sheets.push(joints::sheet(object.id, &object.name));
                    self.prefs.current = set.sheets.len() - 1;
                    ui.close();
                }
                if model.objects.is_empty() {
                    ui.label(tr!("drawings.no_parts"));
                }
                ui.separator();
                sidebar::ListSearch::new(
                    "drawings/add/search", tr!("outliner.search_objects"), &mut self.prefs.filter,
                ).show(ui);
                let term = self.prefs.filter.to_lowercase();
                let area = sidebar::restored_scroll_area(
                    ui,
                    "drawings/parts",
                    egui::ScrollArea::vertical()
                        .id_salt("drawings/parts")
                        .max_height(300.),
                );
                let output =
                    area.show(ui, |ui| {
                        let mut listed = BTreeSet::new();
                        for obj in model.objects.values().filter(|o| !model.is_hidden(o.id)) {
                            let representative = groups.representative(obj.id);
                            let title = part_title(representative, &obj.name);
                            let name = title.as_deref().unwrap_or(&obj.name);
                            if !term.is_empty() && !name.to_lowercase().contains(&term) {
                                continue;
                            }
                            if !listed.insert(representative) {
                                continue;
                            }
                            let count = groups.quantity(obj.id);
                            let label = if count > 1 {
                                format!("{name} · {}", tr!("common.pieces", count = count))
                            } else {
                                name.to_owned()
                            };
                            if ui
                                .add_enabled(
                                    !existing.contains(&representative),
                                    egui::Button::new(label),
                                )
                                .clicked()
                            {
                                set.sheets.push(part_sheet(model, obj.id, title));
                                self.prefs.current = set.sheets.len() - 1;
                                ui.close();
                            }
                        }
                    });
                sidebar::remember_scroll(
                    ui.ctx(),
                    "drawings/parts",
                    output.state.clamped_offset(),
                );
            });
        self.prefs.initialize_sheets(&mut set.sheets[first_new..]);
    }
}

impl SectionContents<Section> for Sections<'_> {
    fn sidebar_list(&self, section: Section) -> Option<sidebar::SidebarList<Self>> {
        (section == Section::Sheets).then(|| sidebar::SidebarList::new(
            section, self.doc.drawings.sheets.len(), |host: &mut Self| sidebar::ListSearch::new(
                SEARCH_ID, tr!("drawings.search"), &mut host.prefs.sheet_filter,
            ),
        ))
    }

    fn section_header_action(&mut self, ui: &mut egui::Ui, section: Section, rect: Rect) {
        if section != Section::Sheets {
            return;
        }
        let label = tr!("drawings.add");
        let button = sidebar::header_add_button(ui, rect, "drawings/add", label, false);
        if !button.enabled() {
            return;
        }
        self.sheet_picker(ui, button);
    }

    fn has_footer(&self, side: InspectorSide) -> bool {
        side == InspectorSide::Right
    }

    fn section_footer(&mut self, ui: &mut egui::Ui, _side: InspectorSide) {
        let model = &self.doc.model;
        let set = &self.doc.drawings;
        let current = ExportScope::Current.available(set, self.prefs.current, model);
        let all = ExportScope::All.available(set, self.prefs.current, model);
        let button = workshop_controls::export_pdf_button(ui, current || all);
        egui::Popup::menu(&button)
            .align(egui::RectAlign::TOP_START)
            .gap(4.)
            .width(button.rect.width())
            .style(crate::menu::style)
            .show(|ui| {
                let ink = Palette::for_ui(ui).ink;
                for (scope, enabled, icon, label) in [
                    (ExportScope::Current, current, "export_pdf", tr!("drawings.current_sheet")),
                    (ExportScope::All, all, "copy", tr!("drawings.all_sheets")),
                ] {
                    let item = icons::labeled_button(icon, label, ink)
                        .selected(self.prefs.export_scope == scope);
                    if ui.add_enabled(enabled, item).clicked() {
                        self.prefs.export_scope = scope;
                        self.export = Some((scope, self.prefs.current));
                        ui.close();
                    }
                }
            });
    }

    fn section_count(&self, section: Section) -> Option<usize> {
        match section {
            Section::Set => Some(self.doc.drawings.sheets.len()),
            Section::Annotations => self.page.map(|page| {
                page.layers.iter().map(|layer| layer.ink.annotations().len()).sum()
            }),
            _ => None,
        }
    }
    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, _: bool) {
        workshop_controls::controls(ui);
        let model = &self.doc.model;
        let units = drawing_units(self.doc, self.prefs);
        let set = &mut self.doc.drawings;
        match section {
            Section::Sheets => {
                if set.sheets.is_empty() {
                    crate::empty_state::EmptyState::new(tr!("empty.sheets"), tr!("empty.sheets_hint"))
                        .show(ui);
                    return;
                }
                let mut remove = None;
                let query = self.prefs.sheet_filter.trim().to_lowercase();
                for (i, sheet) in set.sheets.iter_mut().enumerate() {
                    if !query.is_empty() && !title(sheet, model).to_lowercase().contains(&query) {
                        continue;
                    }
                    let selected = i == self.prefs.current;
                    let colors = Palette::for_ui(ui);
                    let rename_id = ui.make_persistent_id(("drawings/rename", i));
                    let card = egui::Frame::new()
                        .fill(if selected {
                            ControlPalette::for_ui(ui).subtle
                        } else {
                            Color32::TRANSPARENT
                        })
                        .corner_radius(10)
                        .inner_margin(6)
                        .show(ui, |ui| {
                            let width = ui.available_width();
                            let paper = settings(sheet, self.prefs).paper_mm();
                            let (r, resp) = ui.allocate_exact_size(
                                egui::vec2(width, width * (paper[1] / paper[0]) as f32),
                                Sense::click(),
                            );
                            if ui.is_rect_visible(r) {
                                self.visible.push(i);
                                ui.painter().rect_filled(r, 3, Color32::WHITE);
                                if let Some((_,page)) = self.thumbnails.get(&i) {
                                    let body=screenshot_dialog::drawing_body_rect(r,&settings(sheet,self.prefs),&page.header_title,page.size);
                                    page.paint(&ui.painter().with_clip_rect(r.intersect(ui.clip_rect())),body);
                                }
                                ui.painter().rect_stroke(
                                    r,
                                    3,
                                    Stroke::new(
                                        1.,
                                        if selected { colors.ink } else { colors.border },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if resp.accessible_name(title(sheet, model)).clicked() {
                                self.prefs.current = i;
                            }
                            let name = title(sheet, model).to_owned();
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, 32.),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if BenchUpApp::icon_button(
                                        ui, "delete", &tr!("tag_menu.delete", name), true, colors.ink,
                                    ) {
                                        remove = Some(i);
                                    }
                                    ui.control_checkbox(&mut sheet.included, "")
                                        .accessible_name(format!("{} · {name}", tr!("drawings.include")))
                                        .on_hover_text(tr!("drawings.include"));
                                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        ui.label(RichText::new((i + 1).to_string()).weak());
                                        if let Some((_, draft)) = self.rename_sheet.as_mut().filter(|(idx, _)| *idx == i) {
                                            let input = BenchUpApp::name_input(ui, draft, rename_id)
                                                .accessible_name(tr!("tag_menu.rename", name));
                                            if input.lost_focus() {
                                                if !ui.input(|input| input.key_pressed(Key::Escape)) && draft != &name {
                                                    sheet.title = draft.trim().to_owned();
                                                }
                                                *self.rename_sheet = None;
                                            }
                                            return;
                                        }
                                        let response = ui.add(egui::Label::new(&name)
                                            .selectable(false).truncate().sense(Sense::click()));
                                        response.widget_info(|| egui::WidgetInfo::selected(
                                            egui::Role::RadioButton, ui.is_enabled(), selected, &name,
                                        ));
                                        ControlPalette::for_ui(ui).paint_focus(ui, &response, 3);
                                        if response.clicked() {
                                            self.prefs.current = i;
                                        }
                                    });
                                },
                            );
                        });
                    match sheet_context_menu(ui, &card.response, i, sheet, model) {
                        Some(SheetAction::Export) => self.export = Some((ExportScope::Current, i)),
                        Some(SheetAction::Rename) => {
                            *self.rename_sheet = Some((i, title(sheet, model).to_owned()));
                            BenchUpApp::request_name_input_focus(ui.ctx(), rename_id);
                            ui.ctx().request_repaint();
                        }
                        Some(SheetAction::Delete) => remove = Some(i),
                        None => {}
                    }
                }
                if let Some(index) = remove {
                    *self.rename_sheet = None;
                    set.sheets.remove(index);
                    if index < self.prefs.current {
                        self.prefs.current -= 1;
                    }
                    self.prefs.current = self.prefs.current.min(set.sheets.len().saturating_sub(1));
                }
            }
            Section::Views => {
                let mut add_joints = None;
                if let Some(sheet) = set.sheets.get_mut(self.prefs.current) {
                    let hint = if sheet.blank {
                        tr!("drawings.blank")
                    } else if sheet.joint.is_some() {
                        tr!("drawings.joints")
                    } else if sheet.exploded {
                        tr!("drawings.exploded")
                    } else {
                        sheet
                            .object
                            .and_then(|id| model.objects.get(&id))
                            .map_or(tr!("drawings.assembly"), |o| o.name.as_str())
                    };
                    ui.add(
                        egui::TextEdit::singleline(&mut sheet.title)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(10, 6)),
                    )
                    .accessible_name(tr!("drawings.this_sheet"));
                    if sheet.object.is_some() && !sheet.exploded {
                        ui.control_checkbox(
                            &mut sheet.machining.joinery,
                            tr!("drawings.include_joinery"),
                        );
                        ui.control_checkbox(
                            &mut sheet.machining.shaping,
                            tr!("drawings.include_shaping"),
                        );
                        let mut timber = sheet.timber;
                        if ui.control_checkbox(&mut timber, tr!("drawings.timber")).changed() {
                            sheet.set_timber(timber);
                        }
                        if timber && let Some(page) = self.page {
                            let label = tr!("drawings.dimension_from_zero");
                            if ui.add_enabled(!page.running.is_empty(), egui::Button::new(label)).clicked() {
                                running::apply(sheet, page);
                            }
                        }
                        if let Some(object) = sheet.object.and_then(|id| model.objects.get(&id))
                            && ui.button(tr!("drawings.joints")).clicked()
                        {
                            add_joints = Some(joints::sheet(object.id, &object.name));
                        }
                    }
                    if let Some(joint) = &mut sheet.joint
                        && let Some(joints) = self.page.and_then(|page| page.joints.as_ref())
                    {
                        ui.label(RichText::new(tr!("drawings.joint_parts")).small().weak());
                        let direct = joints.iter().filter(|(part, _)| part.direct && part.shown).count();
                        for (part, name) in joints {
                            let mut shown = part.shown;
                            // A joint needs one part that touches the timber.
                            ui.add_enabled_ui(!(part.direct && shown && direct == 1), |ui| {
                                if ui.control_checkbox(&mut shown, name).changed() {
                                    joint.show(part, shown);
                                }
                            });
                        }
                    }
                    self.canvas.controls(ui, sheet, self.page);
                    for warning in self.review {
                        ui.label(warning);
                    }
                    ui.separator();
                    ui.label(RichText::new(tr!("tools.scale")).small().weak());
                    workshop_controls::group(ui, |ui| {
                        ui.selectable_value(&mut sheet.scale, None, tr!("drawings.fit"));
                        for n in [2, 5, 10] {
                            ui.selectable_value(&mut sheet.scale, Some(n), format!("1:{n}"));
                        }
                        let label = match sheet.scale {
                            Some(n) if ![2, 5, 10].contains(&n) => format!("1:{n}"),
                            _ => "…".to_owned(),
                        };
                        crate::menu::button(ui, egui::Button::new(label), egui::PopupCloseBehavior::CloseOnClick, |ui| {
                            for n in [1, 20, 50, 100] {
                                if ui
                                    .selectable_value(
                                        &mut sheet.scale,
                                        Some(n),
                                        format!("1:{n}"),
                                    )
                                    .clicked()
                                {
                                    ui.close();
                                }
                            }
                        })
                        .accessible_name(tr!("tools.scale"));
                    });
                    if !sheet.exploded {
                        if let Some(section) = &mut sheet.section {
                            ui.horizontal(|ui| {
                                for (axis, label) in [(Axis::X, "X"), (Axis::Y, "Y"), (Axis::Z, "Z")] {
                                    ui.selectable_value(&mut section.axis, axis, label);
                                }
                                ui.control_slider(egui::Slider::new(&mut section.position, 0.01..=0.99)
                                    .custom_formatter(|value, _| format!("{:.0}%", value * 100.))
                                    .text(tr!("drawings.cut_position")));
                            });
                        }

                    }
                    if sheet.exploded {
                        ui.separator();
                        ui.label(tr!("drawings.assembly_sequence"));
                        ui.add(
                            egui::TextEdit::multiline(&mut sheet.assembly_sequence)
                                .hint_text(tr!("drawings.assembly_sequence_hint"))
                                .desired_rows(4)
                                .desired_width(f32::INFINITY),
                        )
                        .accessible_name(tr!("drawings.assembly_sequence"));
                    }
                }
                if let Some(sheet) = add_joints {
                    set.sheets.push(sheet);
                    self.prefs.current = set.sheets.len() - 1;
                }
            }
            Section::Set => {
                grid_settings(ui, &mut self.prefs.grid_snap, &mut self.prefs.grid_mm);
                ui.separator();
                ui.label(
                    RichText::new(tr!("screenshot_dialog.paper_size"))
                        .small()
                        .weak(),
                );
                workshop_controls::group(ui, |ui| {
                    for (p, name) in [
                        (Paper::A4, "A4"),
                        (Paper::A3, "A3"),
                        (Paper::Letter, tr!("drawings.letter")),
                        (Paper::Tabloid, tr!("drawings.tabloid")),
                    ] {
                        ui.selectable_value(&mut self.prefs.paper, p, name);
                    }
                    let label = match self.prefs.paper {
                        Paper::A5 | Paper::Legal => self.prefs.paper.label(),
                        _ => "…",
                    };
                    crate::menu::button(ui, egui::Button::new(label), egui::PopupCloseBehavior::CloseOnClick, |ui| {
                        for p in [Paper::A5, Paper::Legal] {
                            if ui
                                .selectable_value(&mut self.prefs.paper, p, p.label())
                                .clicked()
                            {
                                ui.close();
                            }
                        }
                    })
                    .accessible_name(tr!("screenshot_dialog.paper_size"));
                });
                workshop_controls::group(ui, |ui| {
                    ui.selectable_value(
                        &mut self.prefs.landscape,
                        true,
                        tr!("screenshot_dialog.landscape"),
                    );
                    ui.selectable_value(
                        &mut self.prefs.landscape,
                        false,
                        tr!("screenshot_dialog.portrait"),
                    );
                });
                crate::inspector_table::inspector_field(
                    ui,
                    "drawings/units",
                    tr!("drawings.units"),
                    |ui| {
                        crate::theme::select_box("drawings/units")
                            .width(ui.available_width())
                            .selected_text(
                                self.prefs
                                    .units
                                    .map_or(tr!("drawings.project_units"), |u| u.label()),
                            )
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.prefs.units,
                                    None,
                                    tr!("drawings.project_units"),
                                );
                                for unit in benchup_core::LengthUnit::ALL
                                    .iter()
                                    .filter(|&&unit| unit != benchup_core::LengthUnit::Kilometers)
                                {
                                    ui.selectable_value(
                                        &mut self.prefs.units,
                                        Some(*unit),
                                        unit.label(),
                                    );
                                }
                            })
                            .response
                    },
                );
                if matches!(
                    self.prefs.units,
                    Some(benchup_core::LengthUnit::Inches | benchup_core::LengthUnit::Feet)
                ) {
                    workshop_controls::group(ui, |ui| {
                        for format in benchup_core::LengthFormat::ALL {
                            ui.selectable_value(&mut self.prefs.fraction, *format, format.label());
                        }
                    });
                }
                precision_control(ui, "drawings/length_precision", tr!("sidebar.length_precision"),
                    &mut self.prefs.length_precision, &[0, 1, 2, 3, 4, 5, 6], false);
                precision_control(ui, "drawings/angle_precision", tr!("sidebar.angle_precision"),
                    &mut self.prefs.angle_precision, &[0, 1, 2, 3, 4, 5, 6], false);
                let unit = self.prefs.units.unwrap_or(self.doc.display.units.length);
                if matches!(unit, benchup_core::LengthUnit::Inches | benchup_core::LengthUnit::Feet) {
                    precision_control(ui, "drawings/fractional_precision", tr!("drawings.fraction_precision"),
                        &mut self.prefs.fractional_precision, &[2, 4, 8, 16, 32, 64], true);
                }
            }
            Section::Tolerances => tolerance::sidebar(ui, &mut set.tolerances, units),
            Section::Annotations => {
                if let Some(page) = self.page
                    && let Some(sheet) = set.sheets.get_mut(self.prefs.current)
                {
                    self.canvas.annotation_list(ui, sheet, page, self.prefs, self.editor);
                }
            }
            Section::TitleBlock => {
                for (label, field) in [
                    (tr!("drawings.designer"), &mut set.designer),
                    (tr!("drawings.client"), &mut set.client),
                    (tr!("drawings.revision"), &mut set.revision),
                ] {
                    crate::inspector_table::inspector_field(
                        ui,
                        ("title_block", label),
                        label,
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(field)
                                    .margin(egui::Margin::symmetric(9, 6))
                                    .desired_width(f32::INFINITY),
                            )
                            .accessible_name(label)
                        },
                    );
                }
            }
        }
    }
}

fn precision_control(ui: &mut egui::Ui, id: &str, title: &str, value: &mut Option<u8>, choices: &[u8], fraction: bool) {
    crate::inspector_table::inspector_field(ui, id, title, |ui| {
        let label = |n| if fraction { format!("1/{n}") } else { format!("{n}") };
        egui::ComboBox::from_id_salt(id)
            .width(ui.available_width())
            .selected_text(value.map_or_else(|| tr!("drawings.use_project").into(), label))
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, tr!("drawings.use_project"));
                for &n in choices { ui.selectable_value(value, Some(n), label(n)); }
            }).response
    });
}

fn drawing_units(doc: &Document, prefs: &Preferences) -> benchup_core::UnitSettings {
    let mut units = doc.display.units;
    if let Some(unit) = prefs.units {
        units.length = unit;
        units.length_format = prefs.fraction;
    }
    units.precision.length = prefs.length_precision.or(units.precision.length);
    units.precision.angle = prefs.angle_precision.or(units.precision.angle);
    if let Some(denominator) = prefs.fractional_precision {
        units.fraction_denominator = denominator;
    }
    units
}

fn part_sheet_representatives(set: &DrawingSet, groups: &PartGroups) -> BTreeSet<u64> {
    set.sheets.iter().filter(|sheet| !sheet.exploded)
        .filter_map(|sheet| sheet.object)
        .map(|id| groups.representative(id))
        .collect()
}

fn consolidate_part_sheets(set: &mut DrawingSet, groups: &PartGroups, current: &mut usize) {
    // Sheets saved before grouping can already contain both instances. Keep
    // separate sheets when the title, views, or any other sheet setting differs.
    let mut seen = BTreeMap::<u64, Vec<(usize, DrawingSheet)>>::new();
    let mut original_index = 0;
    let mut kept = 0;
    let selected = *current;
    set.sheets.retain(|sheet| {
        let duplicate = sheet
            .object
            .filter(|&id| !sheet.exploded && groups.quantity(id) > 1)
            .and_then(|id| {
                let representative = groups.representative(id);
                let sheets = seen.entry(representative).or_default();
                let normalized = DrawingSheet {
                    object: Some(representative),
                    ..sheet.clone()
                };
                if let Some((index, _)) = sheets.iter().find(|(_, prior)| prior == &normalized) {
                    Some(*index)
                } else {
                    sheets.push((kept, normalized));
                    None
                }
            });
        if original_index == selected {
            *current = duplicate.unwrap_or(kept);
        }
        original_index += 1;
        kept += usize::from(duplicate.is_none());
        duplicate.is_none()
    });
}

/// A new sheet for one part. A long, slender part gets the timber layout.
fn part_sheet(model: &Model, id: u64, title: Option<String>) -> DrawingSheet {
    let slender = layout::PartFrame::new(model, id).is_some_and(|frame| {
        let [a, b, c] = frame.size.to_array();
        b.min(c) > 1e-6 && a >= 8. * b.max(c)
    });
    DrawingSheet { title: title.unwrap_or_default(), object: Some(id), timber: slender, ..Default::default() }
}

/// A new exploded sheet shows the isometric view without dimensions.
fn exploded_sheet() -> DrawingSheet {
    DrawingSheet {
        exploded: true,
        views: [false, false, false, true],
        dimensions: false,
        ..Default::default()
    }
}

fn marked_part_name(mark: &str, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        mark.to_owned()
    } else {
        format!("{mark} · {name}")
    }
}

#[derive(Clone)]
struct Scene {
    name: String,
    cut_layout: crate::cutting_layout::Settings,
    display: benchup_core::DisplaySettings,
    geometry: Arc<SheetGeometry>,
}

pub(super) struct SheetGeometry {
    stock: Arc<Model>,
    evaluated: [OnceLock<benchup_core::joinery::GeometryEvaluation>; 3],
    part_groups: OnceLock<PartGroups>,
    cut_list_marks: [OnceLock<BTreeMap<u64, String>>; 2],
}

impl SheetGeometry {
    fn new(stock: Arc<Model>) -> Self {
        Self {
            stock,
            evaluated: Default::default(),
            part_groups: OnceLock::new(),
            cut_list_marks: Default::default(),
        }
    }

    fn part_groups(&self) -> &PartGroups {
        self.part_groups.get_or_init(|| {
            let evaluated = self.stock.has_machining()
                .then(|| self.evaluated[2].get_or_init(|| self.stock.evaluate_joinery()));
            PartGroups::new(&self.stock, evaluated)
        })
    }

    fn cut_list_marks(
        &self,
        settings: crate::cutting_layout::Settings,
    ) -> &BTreeMap<u64, String> {
        // Assigned parts use grain for measurement and omit joinery.
        self.cut_list_marks[usize::from(settings.respect_grain)].get_or_init(|| {
            let mut marks = BTreeMap::new();
            if let Ok(plan) = CuttingPlan::collect_assigned(&self.stock, &BTreeSet::new(), settings) {
                let groups = self.part_groups();
                for (index, group) in plan.ordered_groups().into_iter().enumerate() {
                    let mark = piece_mark(index);
                    for &id in group.objects.iter().flatten() {
                        marks.entry(groups.representative(id)).or_insert_with(|| mark.clone());
                    }
                }
            }
            marks
        })
    }

    fn quantity(&self, sheet: &DrawingSheet) -> Option<usize> {
        sheet.object.filter(|_| !sheet.exploded).map(|id| self.part_groups().quantity(id))
    }

    fn model_for(&self, sheet: &DrawingSheet) -> (&Model, &[(u64, String)]) {
        // Evaluate on the project so a joint can still see its mating board
        // and routing can see adjacent pieces before the sheet isolates a part.
        let options = if sheet.object.is_some() && !sheet.exploded {
            sheet.machining
        } else {
            DrawingMachining::default()
        };
        let has_joinery = self.stock.connections.values().any(|connection| {
            matches!(&connection.operation, ConnectionOperation::Joinery(_))
        });
        let has_shaping = !self.stock.routes.is_empty();
        let joinery = options.joinery && has_joinery;
        let shaping = options.shaping && has_shaping;
        if !joinery && !shaping {
            return (&self.stock, &[]);
        }
        let full = joinery == has_joinery && shaping == has_shaping;
        let index = if full { 2 } else { usize::from(shaping) };
        let evaluated = self.evaluated[index].get_or_init(|| {
            if full {
                return self.stock.evaluate_joinery();
            }
            let mut stock = (*self.stock).clone();
            if !joinery {
                stock.connections.retain(|_, connection| {
                    !matches!(&connection.operation, ConnectionOperation::Joinery(_))
                });
            }
            if !shaping {
                stock.routes.clear();
            }
            stock.evaluate_joinery()
        });
        (&evaluated.model, &evaluated.errors)
    }
}

impl Scene {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    fn new(name: String, display: benchup_core::DisplaySettings, model: Model) -> Self {
        Self { name, display, geometry: Arc::new(SheetGeometry::new(Arc::new(model))), cut_layout: Default::default() }
    }

    fn capture_sheet(
        &self,
        set: &DrawingSet,
        index: usize,
        units: benchup_core::UnitSettings,
    ) -> Result<(Document, SheetDetails), String> {
        let sheet = &set.sheets[index];
        let (model, errors) = self.geometry.model_for(sheet);
        let (drawn, joints) = joints::Joints::new(model, sheet)?.unzip();
        let mut document = source(self, model, sheet, units, drawn)?;
        let stock = &self.geometry.stock;
        let frame = sheet.object.filter(|_| !sheet.exploded)
            .and_then(|part| layout::PartFrame::new(stock, part));
        let mut machining = MachiningNotes::for_sheet(stock, &document.model, sheet, units, errors);
        let part = frame.as_ref().and_then(|frame| {
            let id = sheet.object?;
            let finished_sheet = DrawingSheet { machining: DrawingMachining::default(), ..sheet.clone() };
            let (finished, _) = self.geometry.model_for(&finished_sheet);
            let vertices = finished.selection_vertices(&BTreeSet::from([id]));
            let mut points = vertices.iter().map(|id| frame.point(finished.vertices[id].position));
            let first = points.next()?;
            let (lo, hi) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
            Some(PartInfo {
                blank: frame.size,
                finished: hi - lo,
                grain: stock.objects[&id].world_grain_axis().map(|axis| frame.vector(axis)),
                primary: frame.primary,
                secondary: frame.secondary,
            })
        });
        let omitted_design_dimensions = frame.as_ref().is_some_and(|frame| {
            let omitted = frame.apply(&mut document.model);
            machining.transform(frame, units);
            omitted
        });
        let bores = if !sheet.exploded && (sheet.object.is_some() || !sheet.annotations.is_empty()) {
            layout::bores(stock, sheet.object, frame.as_ref())
        } else {
            Default::default()
        };
        if let Some(part) = &part {
            // Drilled bores are already part of the board topology. The
            // shaping toggle controls the separate, non-destructive routes.
            machining.add_bores(&bores, part.blank, units);
        }
        let cut_list = self.geometry.cut_list_marks(self.cut_layout);
        let marks = if cut_list.is_empty() { BTreeMap::new() } else {
            let groups = self.geometry.part_groups();
            document.model.objects.keys().filter_map(|&id| {
                cut_list.get(&groups.representative(id)).cloned().map(|mark| (id, mark))
            }).collect()
        };
        let details = SheetDetails {
            sheet_info: Some(DrawingSheetInfo::for_sheet(set, index, stock)),
            machining,
            quantity: self.geometry.quantity(sheet),
            drawing: sheet.clone(),
            tolerances: set.tolerances,
            bores,
            part,
            mirrored: sheet.object.filter(|_| sheet.timber).map_or(0, |id| self.geometry.part_groups().mirrored(id)),
            marks,
            omitted_design_dimensions,
            joints,
        };
        Ok((document, details))
    }
}

fn source(
    doc: &Scene,
    model: &Model,
    sheet: &DrawingSheet,
    units: benchup_core::UnitSettings,
    joints: Option<Model>,
) -> Result<Document, String> {
    let mut model = if let Some(joints) = joints {
        joints
    } else if sheet.exploded {
        model
            .exploded_drawing()
            .ok_or(tr!("drawings.explode_needs_parts"))?
    } else if let Some(id) = sheet.object {
        if model.is_hidden(id) {
            return Err(tr!("interchange.there_is_no_visible_geometry_to_export").into());
        }
        if !model.objects.contains_key(&id) {
            return Err(tr!("drawings.missing").into());
        }
        let mut part = model.copy_entities(&BTreeSet::from([id]));
        // The capture app receives terminal geometry, including raw stock
        // when both operations are disabled.
        part.routes.clear();
        part.connections.retain(|_, connection| {
            !matches!(&connection.operation, ConnectionOperation::Joinery(_))
        });
        part
    } else {
        model.clone()
    };
    model.edit_context = None;
    if !sheet.dimensions {
        model.dimensions.clear();
    }
    let mut display = doc.display.clone();
    display.units = units;
    display.background = [255; 3];
    display.face_style = benchup_core::FaceStyle::HiddenLine;
    display.back_edges = sheet.back_edges;
    display.dimensions = sheet.dimensions && !sheet.exploded;
    display.drawing_part_indicators &= sheet.object.is_none();
    display.edges = true;
    display.grain_direction = false;
    display.section_planes = false;
    display.section_cuts = false;
    display.x_ray = false;
    display.hidden_geometry = false;
    display.hidden_objects = false;
    display.shadows = false;
    display.ground_shadow = false;
    Ok(Document {
        name: doc.name.clone(),
        model,
        display,
        ..Default::default()
    })
}

pub(super) struct SheetPart {
    name: String,
    pub(super) dimensions: String,
    material: String,
    pub(super) quantity: usize,
    faces: Vec<u64>,
}

const PARTS_HEADING: f32 = 23.;
const PARTS_ROW: f32 = 16.;

fn listed_parts(rect: Rect, count: usize) -> usize {
    let rows = ((rect.height() - PARTS_HEADING) / PARTS_ROW).floor() as usize;
    let capacity = rows.saturating_sub(1);
    if count <= capacity { count } else { capacity.saturating_sub(1) }
}

/// Group visible parts by their printed description, dimensions and material.
/// A row and its balloon share an item number, even for repeated instances.
#[cfg(test)]
pub(super) fn sheet_parts(
    model: &Model,
    units: benchup_core::UnitSettings,
    entities: &renderer::EntityCache,
    inline_units: bool,
) -> Vec<SheetPart> {
    sheet_parts_with_marks(model, units, entities, inline_units, &BTreeMap::new(), None)
}

pub(super) fn sheet_parts_with_marks(
    model: &Model, units: benchup_core::UnitSettings, entities: &renderer::EntityCache,
    inline_units: bool, marks: &BTreeMap<u64, String>, joints: Option<&joints::Joints>,
) -> Vec<SheetPart> {
    let mut rows = BTreeMap::<_, (usize, Vec<u64>)>::new();
    // Exploded drawings state the units in their title block. Mixed
    // feet-and-inches still need both symbols within each measurement.
    let show_symbols = inline_units
        || (units.length == benchup_core::LengthUnit::Feet
            && units.length_format == benchup_core::LengthFormat::Fractional);
    let suffix = format!(" {}", units.length.symbol());
    for (&id, object) in &model.objects {
        if entities.get(id).hidden {
            continue;
        }
        let faces = object.entities.iter().copied().filter(|face| {
            model.faces.contains_key(face) && !entities.get(*face).hidden
        });
        let mut faces = faces.peekable();
        if faces.peek().is_none() {
            continue;
        }
        // A shortened timber has no length to cut by, so only its section counts.
        let section = joints.and_then(|joints| joints.sections.get(&id)).map(|section| section.to_vec());
        let dimensions = section
            .or_else(|| {
                let (lo, hi) = model.joinery_frame(id).ok()?.bounds(model, id)?;
                let mut dims = (hi - lo).to_array().to_vec();
                dims.sort_by(|a, b| b.total_cmp(a));
                Some(dims)
            })
            .map(|dims| {
                dims.into_iter().map(|v| {
                    let value = units.format_length(v);
                    if show_symbols {
                        value
                    } else {
                        value.strip_suffix(suffix.as_str()).unwrap_or(&value).to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join(" × ")
            })
            .unwrap_or_default();
        let material = model
            .object_stock_material(object)
            .map_or_else(String::new, |m| m.name.clone());
        let name = marks.get(&id).map_or_else(|| object.name.clone(), |mark| marked_part_name(mark, &object.name));
        let (quantity, members) = rows
            .entry((name, dimensions, material))
            .or_default();
        *quantity += 1;
        members.extend(faces);
    }
    rows.into_iter()
        .map(|((name, dimensions, material), (quantity, faces))| SheetPart {
            name,
            dimensions,
            material,
            quantity,
            faces,
        })
        .collect()
}

#[cfg(test)]
pub(super) fn paint_parts(
    ui: &egui::Ui,
    rect: Rect,
    parts: &[SheetPart],
    numbered: bool,
) -> usize {
    parts_table(ui, rect, parts, numbered, &mut layout::Ink::default(), true).0
}

fn parts_table(
    ui: &egui::Ui, rect: Rect, parts: &[SheetPart], numbered: bool, vector: &mut layout::Ink,
    paint: bool,
) -> (usize, bool) {
    let ink = Color32::from_rgb(41, 46, 48);
    let left = rect.left() + 16.;
    let right = rect.right() - 16.;
    let width = right - left;
    let mut y = rect.top();
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let title = tr!("drawings.parts_schedule").to_uppercase();
    if paint {
        p.text(egui::pos2(left, y), Align2::LEFT_TOP, &title, FontId::proportional(13.), ink);
    }
    vector.label(egui::pos2(left, y + 7.), title, 13., false);
    y += PARTS_HEADING;
    let limit = listed_parts(rect, parts.len());
    let font = FontId::proportional(11.);
    let number_width = |number: usize| {
        let text = p.layout_no_wrap(number.to_string(), font.clone(), ink);
        (text.size().x + 8.).max(width * 0.10).min(width * 0.5)
    };
    let item_width = if numbered { number_width(limit) } else { 0. };
    let quantity_width = parts[..limit]
        .iter()
        .map(|part| number_width(part.quantity))
        .fold(width * 0.10, f32::max);
    let remaining = width - item_width - quantity_width;
    let name_end = item_width + remaining * if numbered { 0.30 } else { 0.345 };
    let quantity_end = name_end + quantity_width;
    let dimensions_end = quantity_end + remaining * if numbered { 0.425 } else { 0.40 };
    let columns = [0., item_width, name_end, quantity_end, dimensions_end, width];
    let first = usize::from(!numbered);
    let mut clipped = false;
    let mut row = |y: f32, values: [&str; 5]| {
        if paint {
            p.hline(left..=right, y, Stroke::new(0.7, Color32::GRAY));
        }
        vector.line(egui::pos2(left, y), egui::pos2(right, y), 0.7);
        for (column, value) in columns[first..].windows(2).zip(&values[first..]) {
            let cell = Rect::from_min_max(
                egui::pos2(left + column[0], y),
                egui::pos2(left + column[1] - 3., y + PARTS_ROW),
            );
            let anchor = cell.left_center() + egui::vec2(3., 0.);
            if paint {
                p.with_clip_rect(cell.intersect(p.clip_rect())).text(
                    anchor, Align2::LEFT_CENTER, *value, font.clone(), ink,
                );
            }
            let available = f64::from(cell.width() - 4.);
            let mut shown = String::new();
            let mut width = 0.;
            for ch in value.chars() {
                width += crate::pdf_header::paper_width(ch.encode_utf8(&mut [0; 4]), 11.);
                if width > available {
                    clipped = true;
                    break;
                }
                shown.push(ch);
            }
            vector.label(anchor, shown, 11., false);
        }
    };
    row(
        y,
        [
            tr!("estimate_pdf.item"),
            tr!("cutting_view.parts"),
            tr!("cutting_plan.qty"),
            tr!("sidebar.dimensions"),
            tr!("sidebar.materials"),
        ],
    );
    y += PARTS_ROW;
    for (index, part) in parts[..limit].iter().enumerate() {
        row(
            y,
            [
                &(index + 1).to_string(),
                &part.name,
                &part.quantity.to_string(),
                &part.dimensions,
                &part.material,
            ],
        );
        y += PARTS_ROW;
    }
    if paint { p.hline(left..=right, y, Stroke::new(0.7, Color32::GRAY)); }
    vector.line(egui::pos2(left, y), egui::pos2(right, y), 0.7);
    if limit < parts.len() {
        let rest = format!("+{}", parts.len() - limit);
        if paint {
            p.text(egui::pos2(left, y + 3.), Align2::LEFT_TOP, &rest, FontId::proportional(11.), ink);
        }
        vector.label(egui::pos2(left, y + 10.), rest, 11., false);
    }
    (limit, clipped)

}

pub(super) fn uniform_scale(sheet: &DrawingSheet) -> Option<u16> {
    if let Some(blocks)=&sheet.blocks {
        let mut views=blocks.iter().filter_map(|block| match block.content {
            DrawingContent::View {orientation,scale,..}=>Some(page::scale(sheet,orientation,scale)),
            _=>None,
        });
        let first=views.next()??;
        return views.all(|s|s==Some(first)).then_some(first);
    }
    let mut views = VIEWS.into_iter().zip(sheet.views.into_iter().chain(sheet.additional_views))
        .filter_map(|(view, enabled)| enabled.then_some(view))
        .chain(sheet.section.map(|_| layout::SECTION));
    let scale = layout::view_scale(sheet, views.next()?)?;
    views.all(|view| layout::view_scale(sheet, view) == Some(scale)).then_some(scale)
}

pub(super) fn sheet_scale(denominator: Option<u16>) -> String {
    denominator.map_or_else(
        || tr!("drawings.not_to_scale").to_owned(),
        |n| format!("1:{}", n.max(1)),
    )
}

pub(super) struct SheetFooter {
    pub(super) height: f32,
    parts: Option<Rect>,
    notes: Option<Rect>,
    title: Rect,
    #[cfg(test)]
    pub(super) listed: usize,
}

impl SheetDetails {
    /// Size and number of pieces, for the line under a timber's sides.
    pub(super) fn timber_header(&self) -> Option<String> {
        let part = self.part.as_ref()?;
        let size = part.finished.to_array().map(running::label).join(" × ");
        let mut text = format!("{size} mm   ·   {}", tr!("common.pieces", count = self.quantity.unwrap_or(1)));
        if self.mirrored > 0 {
            text.push_str(&format!("   ·   {}", tr!("drawings.timber_mirrored", count = self.mirrored)));
        }
        Some(text)
    }

    pub(super) fn part_header(&self, units: benchup_core::UnitSettings) -> Option<String> {
        let part = self.part.as_ref()?;
        let sizes = |v: DVec3| v.to_array().map(|length| units.format_length(length)).join(" × ");
        let blank = sizes(part.blank);
        let finished = sizes(part.finished);
        let mut text = tr!("drawings.stock_finished", blank = blank, finished = finished);
        if let Some(grain) = part.grain {
            let axis = ["X", "Y", "Z"][grain.abs().max_position()];
            text.push_str(&format!("   ·   {}", tr!("drawings.grain_axis", axis = axis)));
        }
        Some(text)
    }

    pub(super) fn footer(&self, size: Vec2, part_count: usize) -> Option<SheetFooter> {
        let info = self.sheet_info.as_ref()?;
        const GAP: f32 = 12.;
        let heading = if self.part.is_some() { 32. } else { 0. };
        let parts_height = if part_count == 0 {
            0.
        } else {
            PARTS_HEADING + PARTS_ROW * (1. + part_count as f32) + GAP
        };
        let notes_height = if info.exploded {
            let steps = info.steps().count();
            if steps == 0 { 0. } else { 32. + 16. * steps as f32 + GAP }
        } else if self.machining.is_empty() {
            0.
        } else {
            self.machining.preferred_height() + GAP
        };

        // Leave at least half the space above the title block for the views.
        // Notes and the schedule share the remaining height when both are present.
        let budget = (size.y - DrawingSheetInfo::TITLE_BAND_HEIGHT - heading).max(0.) * 0.5;
        let notes_limit = budget - parts_height.min(budget * 0.45);
        let notes_height = notes_height.min(notes_limit);
        let parts_height = parts_height.min(budget - notes_height);
        let parts = (part_count > 0).then(|| {
            Rect::from_min_max(egui::pos2(0., GAP + heading), egui::pos2(size.x, parts_height + heading))
        });
        let notes = (notes_height > 0.).then(|| {
            let inset = if info.exploded { 16. } else { 0. };
            Rect::from_min_max(
                egui::pos2(inset, parts_height + GAP + heading),
                egui::pos2(size.x - inset, parts_height + notes_height + heading),
            )
        });
        let height = heading + parts_height + notes_height + DrawingSheetInfo::TITLE_BAND_HEIGHT;
        Some(SheetFooter {
            height,
            parts,
            notes,
            title: DrawingSheetInfo::title_rect(egui::vec2(size.x, height)),
            #[cfg(test)]
            listed: parts.map_or(0, |rect| listed_parts(rect, part_count)),
        })
    }

    pub(super) fn paint_footer(
        &self, ui: &egui::Ui, footer: &SheetFooter, parts: &[SheetPart], numbered: bool,
        project: &str, units: benchup_core::UnitSettings, denominator: Option<u16>,
        vector: &mut layout::Ink,
    ) -> Vec<String> {
        let Some(info) = &self.sheet_info else { return Vec::new() };
        let mut rows = Vec::new();
        if let Some(rect) = footer.parts {
            let (shown, clipped) = parts_table(ui, rect, parts, numbered, vector, false);
            if shown < parts.len() || clipped {
                rows.push(tr!("drawings.parts_schedule").into());
                rows.extend(parts.iter().enumerate().skip(if clipped { 0 } else { shown }).map(|(i, part)| {
                    format!("{}. {}  ·  ×{}  ·  {}  ·  {}", i + 1, part.name, part.quantity, part.dimensions, part.material)
                }));
            }
        }
        if info.exploded {
            let total = info.steps().count();
            let displayed = footer.notes.map_or(0, |rect| info.paint_sequence(ui, rect));
            if displayed < total {
                rows.push(tr!("drawings.assembly_sequence").into());
                rows.extend(info.steps().enumerate().skip(displayed).map(|(i, step)| format!("{}. {step}", i + 1)));
            }
        } else if !self.machining.is_empty() {
            let overflow = footer.notes.is_none_or(|rect| self.machining.paint(ui, rect));
            if overflow {
                rows.push(tr!("drawings.machining").into());
                rows.extend(self.machining.entries());
            }
        }
        info.paint_title_block(ui, footer.title, project, units, denominator);
        rows
    }

}

impl DrawingSheetInfo {
    fn steps(&self) -> impl Iterator<Item = &str> {
        self.sequence.lines().map(str::trim).filter(|line| !line.is_empty())
    }

    fn paint_sequence(&self, ui: &egui::Ui, rect: Rect) -> usize {
        if self.steps().next().is_none() {
            return 0;
        }
        let ink = Color32::from_rgb(41, 46, 48);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.text(
            rect.min,
            Align2::LEFT_TOP,
            tr!("drawings.assembly_sequence").to_uppercase(),
            FontId::proportional(13.),
            ink,
        );
        let mut y = rect.top() + 23.;
        let mut steps = self.steps().enumerate().peekable();
        while let Some((index, step)) = steps.next() {
            let margin = 26.;
            let text = painter.layout(
                step.to_owned(),
                FontId::proportional(11.),
                ink,
                rect.width() - margin,
            );
            let overflow_marker = if steps.peek().is_some() { 16. } else { 0. };
            if y + text.size().y + overflow_marker > rect.bottom() {
                painter.text(
                    egui::pos2(rect.left(), y),
                    Align2::LEFT_TOP,
                    "…",
                    FontId::proportional(11.),
                    ink,
                );
                return index;
            }
            painter.text(
                egui::pos2(rect.left(), y),
                Align2::LEFT_TOP,
                format!("{}.", index + 1),
                FontId::proportional(11.),
                ink,
            );
            let height = text.size().y;
            painter.galley(egui::pos2(rect.left() + margin, y), text, ink);
            y += height + 3.;
        }
        self.steps().count()
    }

    const TITLE_BAND_HEIGHT: f32 = 72.;

    fn title_rect(size: Vec2) -> Rect {
        Rect::from_min_max(
            egui::pos2(16., size.y - Self::TITLE_BAND_HEIGHT + 8.),
            egui::pos2(size.x - 16., size.y - 16.),
        )
    }

    fn paint_title_block(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        project: &str,
        units: benchup_core::UnitSettings,
        denominator: Option<u16>,
    ) {
        let ink = Color32::from_rgb(41, 46, 48);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let rule = Stroke::new(0.75, ink);
        painter.rect_stroke(rect, 0., rule, egui::StrokeKind::Inside);
        let cell = rect.size() / egui::vec2(4., 2.);
        for column in 1..4 {
            painter.vline(rect.left() + column as f32 * cell.x, rect.y_range(), rule);
        }
        painter.hline(rect.x_range(), rect.center().y, rule);
        let scale = denominator.map_or_else(|| tr!("drawings.see_view_scales").to_owned(), |denominator| sheet_scale(Some(denominator)));
        let fields = [
            (tr!("drawings.project"), project),
            (tr!("drawings.drawing"), self.title.as_str()),
            (tr!("tools.scale"), scale.as_str()),
            (tr!("sidebar.units"), units.length.symbol()),
            (tr!("drawings.designer"), self.designer.as_str()),
            (tr!("drawings.client"), self.client.as_str()),
            (tr!("drawings.revision"), self.revision.as_str()),
            (tr!("drawings.sheet"), self.page.as_str()),
        ];
        let muted = Color32::from_rgb(88, 96, 105);
        for (index, (label, value)) in fields.into_iter().enumerate() {
            let origin = rect.min + egui::vec2((index % 4) as f32, (index / 4) as f32) * cell;
            for (text, top, size, color) in [
                (label.to_uppercase(), 2., 8., muted),
                (if value.trim().is_empty() { "—" } else { value }.to_owned(), 11., 11., ink),
            ] {
                let mut job = egui::text::LayoutJob::simple(
                    text, FontId::proportional(size), color, cell.x - 10.,
                );
                job.wrap.max_rows = 1;
                painter.galley(origin + egui::vec2(5., top), painter.layout_job(job), color);
            }
        }
    }
}

const INDICATOR_RADIUS: f32 = 14.;
const DRAWING_INK: Color32 = Color32::from_rgb(38, 51, 43);
const ANNOTATION_INK: Color32 = Color32::from_rgb(25, 91, 200);
const INDICATOR_INK: Color32 = Color32::from_rgb(211, 49, 42);

fn indicator_position(scene: Rect, anchor: Pos2, occupied: &[Pos2]) -> Option<Pos2> {
    let inset = scene.shrink(INDICATOR_RADIUS + 1.);
    let outward = anchor - scene.center();
    let angle = outward.y.atan2(outward.x);
    [45., 59., 73., 34.].into_iter().find_map(|distance| {
        [0., 1., -1., 2., -2., 3., -3., 4.]
            .into_iter()
            .find_map(|step| {
                let direction = Vec2::angled(angle + step * std::f32::consts::FRAC_PI_4);
                let center = anchor + direction * distance;
                (inset.contains(center)
                    && occupied
                        .iter()
                        .all(|pos| pos.distance(center) >= 2. * INDICATOR_RADIUS + 5.))
                .then_some(center)
            })
    })
}

/// Lay out a sparse set of paper-space annotations once per capture. The
/// retained scene and annotation meshes are drawn by the same GPU pass.
pub(super) fn paint_part_indicators(
    ui: &egui::Ui,
    scene: Rect,
    camera: &Camera,
    parts: &[SheetPart],
    app: &mut BenchUpApp,
) {
    let view = camera.view(dv(scene.size()));
    let forward = (camera.target - camera.eye()).normalize();
    let model = &app.doc.model;
    // Capture paints the already evaluated drawing. Assemblies can retain
    // hardware connections, which use the evaluated scene's render caches.
    let (faces, entities, picking) = if model.connections.is_empty() {
        (&app.face_cache, &app.entity_cache, &mut app.picking_cache)
    } else {
        (&app.render_face_cache, &app.render_entity_cache, &mut app.render_picking_cache)
    };
    picking.set_display(&app.doc.display);
    picking.update(faces);
    let anchors: Vec<_> = parts
        .iter()
        .enumerate()
        .filter_map(|(index, part)| {
            // Prefer broad faces, and try other instances when the view hides
            // the first one. The dot must land on a visible face of this row.
            let mut candidates: Vec<_> = part
                .faces
                .iter()
                .map(|&id| {
                    let face = faces.get(id);
                    (face.area * face.normal.dot(forward).abs(), id)
                })
                .collect();
            candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
            let anchor = candidates.into_iter().find_map(|(_, id)| {
                let visible = |point| {
                    let pixel = view.project(point)?;
                    let anchor = scene.min + pv(pixel);
                    if !scene.contains(anchor) {
                        return None;
                    }
                    let (hit, _, _) = picking.nearest_unscoped(faces, entities, view.ray(pixel))?;
                    (hit == id).then_some(anchor)
                };
                faces.snap_center(model, id).and_then(visible).or_else(|| {
                    // Concave faces and faces with cutouts may have no centroid
                    // inside the outline. Try the largest triangle's interior.
                    let (_, center) = faces
                        .get(id)
                        .triangles
                        .iter()
                        .map(|&[a, b, c]| {
                            ((b - a).cross(c - a).length_squared(), (a + b + c) / 3.)
                        })
                        .max_by(|a, b| a.0.total_cmp(&b.0))?;
                    visible(center)
                })
            })?;
            Some((index + 1, anchor))
        })
        .collect();

    let ink = INDICATOR_INK;
    let painter = ui.painter().with_clip_rect(scene.intersect(ui.clip_rect()));
    let mut occupied: Vec<_> = anchors.iter().map(|&(_, anchor)| anchor).collect();
    let mut indicators = Vec::new();
    for (number, anchor) in anchors {
        if let Some(center) = indicator_position(scene, anchor, &occupied) {
            occupied.push(center);
            indicators.push((number, center));
            painter.line_segment([anchor, center], Stroke::new(2., ink.gamma_multiply(0.7)));
            painter.circle_filled(anchor, 2.6, ink);
        }
    }
    for (number, center) in indicators {
        painter.circle(center, INDICATOR_RADIUS, Color32::WHITE, Stroke::new(2., ink));
        painter.text(
            center,
            Align2::CENTER_CENTER,
            number.to_string(),
            FontId::proportional(16.),
            ink,
        );
    }
}

/// Two paper-space dimension strings per orthographic capture. Project only
/// the eight extent corners; the scene itself stays in the retained GPU pass.
pub(super) fn paint_extents(
    ui: &egui::Ui,
    scene: Rect,
    camera: &Camera,
    (lo, hi): (DVec3, DVec3),
    units: benchup_core::UnitSettings,
    ink: &mut layout::Ink,
) -> Vec<Rect> {
    let mut bounds = Rect::NOTHING;
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                if let Some(p) = camera.project(DVec3::new(x, y, z), dv(scene.size())) {
                    bounds.extend_with(scene.min + pv(p));
                }
            }
        }
    }
    if !bounds.is_finite() || !scene.expand(1.).contains_rect(bounds) {
        return Vec::new();
    }
    let span = hi - lo;
    let mut labels = Vec::with_capacity(2);
    let painter = ui.painter();
    let mut dimension = |horizontal: bool, value: f64| {
        if value < 1e-7 { return; }
        let (a, b, label) = if horizontal {
            let y = bounds.bottom() + 15.;
            (egui::pos2(bounds.left(), y), egui::pos2(bounds.right(), y),
             egui::pos2(bounds.center().x, y + 12.))
        } else {
            let x = bounds.right() + 15.;
            (egui::pos2(x, bounds.top()), egui::pos2(x, bounds.bottom()),
             egui::pos2(x + 5., bounds.center().y))
        };
        let side = if horizontal { Vec2::Y } else { Vec2::X };
        let tick = egui::vec2(3., -3.);
        ink.line(a, b, 1.1);
        for p in [a, b] {
            ink.line(p - 12. * side, p + side * 4., 0.7);
            ink.line(p - tick, p + tick, 1.1);
        }
        let text = units.format_length(value);
        let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(15.), Color32::BLACK);
        ink.label(label, text, 15., horizontal);
        labels.push(if horizontal { Rect::from_center_size(label, galley.size()) } else {
            Rect::from_min_size(label - Vec2::Y * galley.size().y * 0.5, galley.size())
        });
    };
    dimension(true, span.dot(camera.right().abs()));
    dimension(false, span.dot(camera.up().abs()));
    labels
}

pub(super) fn grid_settings(ui: &mut egui::Ui, snap: &mut bool, mm: &mut f32) {
    ui.control_checkbox(snap, tr!("settings.snap_to_grid"));
    ui.control_slider(egui::Slider::new(mm, 1.0..=50.0).step_by(1.)
        .suffix(" mm").text(tr!("drawings.grid_spacing")));
}

fn preview_controls(ui: &mut egui::Ui, doc: &Document, prefs: &mut Preferences) {
    let mut view = prefs.viewport();
    let sheets = &doc.drawings.sheets;
    let index = prefs.current;
    let current_title = title(&sheets[index], &doc.model);
    let label = tr!("drawings.sheet_position", current = index + 1, total = sheets.len(), title = current_title);
    sheet_controls(ui, "drawings_preview_controls", &mut view, 0., |ui| {
        sheet_navigation(ui, &mut prefs.current, sheets.len(), label, current_title.to_owned(),
            |i| format!("{} · {}", i+1, title(&sheets[i], &doc.model)));
    });
    prefs.remember_view(view);
}

pub(super) fn sheet_controls(
    ui: &mut egui::Ui, id: &'static str, view: &mut PaperView, extra: f32,
    navigation: impl FnOnce(&mut egui::Ui),
) {
    let stacked = ui.available_width() < 450. + extra;
    egui::Panel::top(id)
        .exact_size(if stacked { 84. } else { 47. })
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(Palette::sidebar_fill(ui))
            .inner_margin(egui::Margin::symmetric(12, 7)))
        .show(ui, |ui| {
            workshop_controls::controls(ui);
            ui.spacing_mut().interact_size.y = 32.;
            let width = ui.available_width();
            let navigation_width = (if stacked { width } else { width - 254. }).min(270. + extra);
            let navigation = |ui: &mut egui::Ui| {
                ui.allocate_ui_with_layout(egui::vec2(navigation_width, 32.),
                    egui::Layout::left_to_right(egui::Align::Center), navigation);
            };
            let mut zoom = |ui: &mut egui::Ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    preview_zoom_controls(ui, view);
                });
            };
            if stacked {
                navigation(ui);
                ui.add_space(4.);
                ui.horizontal(zoom);
            } else {
                ui.horizontal(|ui| {
                    navigation(ui);
                    zoom(ui);
                });
            }
        });
}

pub(super) fn sheet_navigation(
    ui: &mut egui::Ui, current: &mut usize, count: usize,
    label: String, current_title: String, item: impl Fn(usize) -> String,
) {
    let index = *current;
    let selector_width = (ui.available_width() - 74.).max(40.);
    crate::theme::segment_group(ui, |ui| {
        if ui
            .add_enabled(
                index > 0,
                egui::Button::new("‹").min_size(egui::vec2(30., 26.)),
            )
            .accessible_name(tr!("drawings.previous"))
            .on_hover_text(tr!("drawings.previous"))
            .clicked()
        {
            *current = index - 1;
        }
        ui.allocate_ui_with_layout(
            egui::vec2(selector_width, 26.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                crate::theme::borderless_select_box("drawings_sheet_picker")
                    .width(selector_width)
                    .truncate()
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for i in 0..count {
                            ui.selectable_value(current, i, item(i));
                        }
                    })
                    .response
                    .accessible_name(tr!("drawings.sheet"))
                    .on_hover_text(current_title);
            },
        );
        if ui
            .add_enabled(
                index + 1 < count,
                egui::Button::new("›").min_size(egui::vec2(30., 26.)),
            )
            .accessible_name(tr!("drawings.next"))
            .on_hover_text(tr!("drawings.next"))
            .clicked()
        {
            *current = index + 1;
        }
    });
}

fn preview_zoom_controls(ui: &mut egui::Ui, prefs: &mut PaperView) {
    let color = Palette::for_ui(ui).ink;
    if ui
        .add(
            icons::labeled_button("fit", tr!("drawings.fit_page"), color)
                .min_size(egui::vec2(0., 32.))
                .selected(prefs.zoom == 100. && prefs.pan == Vec2::ZERO),
        )
        .clicked()
    {
        prefs.zoom = 100.;
        prefs.pan = Vec2::ZERO;
    }
    ui.allocate_ui_with_layout(
        egui::vec2(152., 32.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            crate::theme::segment_group(ui, |ui| {
                let button_size = egui::vec2(30., 26.);
                if ui
                    .add_enabled(
                        prefs.zoom > MIN_PREVIEW_ZOOM,
                        egui::Button::new("−").min_size(button_size),
                    )
                    .accessible_name(tr!("drawings.zoom_out"))
                    .on_hover_text(tr!("drawings.zoom_out"))
                    .clicked()
                {
                    prefs.zoom = (prefs.zoom - 25.).max(MIN_PREVIEW_ZOOM);
                }
                crate::theme::borderless_select_box("drawings_preview_zoom")
                    .width(70.)
                    .selected_text(format!("{:.0}%", prefs.zoom))
                    .show_ui(ui, |ui| {
                        for zoom in [
                            MIN_PREVIEW_ZOOM,
                            75.,
                            100.,
                            125.,
                            150.,
                            200.,
                            250.,
                            300.,
                            400.,
                            600.,
                            800.,
                            MAX_PREVIEW_ZOOM,
                        ] {
                            ui.selectable_value(&mut prefs.zoom, zoom, format!("{zoom:.0}%"));
                        }
                    })
                    .response
                    .accessible_name(tr!("drawings.zoom"))
                    .on_hover_text(tr!("drawings.zoom"));
                if ui
                    .add_enabled(
                        prefs.zoom < MAX_PREVIEW_ZOOM,
                        egui::Button::new("+").min_size(button_size),
                    )
                    .accessible_name(tr!("drawings.zoom_in"))
                    .on_hover_text(tr!("drawings.zoom_in"))
                    .clicked()
                {
                    prefs.zoom = (prefs.zoom + 25.).min(MAX_PREVIEW_ZOOM);
                }
            });
        },
    );
}

impl BenchUpApp {
    pub(super) fn drawings_stage(&mut self, ui: &mut egui::Ui) {
        self.viewport = Rect::NOTHING;
        let ctx = ui.ctx().clone();
        // Reserve canvas shortcuts only if no editor or menu owned the keyboard before the sidebar pass.
        let canvas_keys = !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(&ctx);
        let revision = self.document_revision(&ctx);
        let language = benchup_core::i18n::current_language();
        if self
            .drawings
            .geometry
            .as_ref()
            .is_none_or(|(stamp, locale, _)| *stamp != revision || *locale != language)
        {
            let geometry = SheetGeometry::new(self.document_model.shared());
            self.drawings.geometry = Some((revision, language, Arc::new(geometry)));
        }
        let geometry = self.drawings.geometry.as_ref().unwrap().2.clone();
        self.drawings.preferences.current = self
            .drawings
            .preferences
            .current
            .min(self.doc.drawings.sheets.len().saturating_sub(1));
        let before = self.doc.drawings.clone();
        let before_index = self.drawings.preferences.current;
        self.drawings.canvas.activate(before_index);
        if self.doc.drawings.sheets.iter()
            .filter(|sheet| !sheet.exploded && sheet.object.is_some())
            .nth(1)
            .is_some()
        {
            consolidate_part_sheets(
                &mut self.doc.drawings,
                geometry.part_groups(),
                &mut self.drawings.preferences.current,
            );
        }
        let mut chosen = self.selected.iter().copied();
        let selected = chosen.next().filter(|id| chosen.next().is_none() && self.doc.model.is_board_object(*id));
        let mut widths = [self.left_inspector_width, self.inspector_width];
        let mut sections = Sections {
            visible: Vec::new(),
            thumbnails: &self.drawings.thumbnails,
            selected,
            doc: &mut self.doc,
            geometry: &geometry,
            prefs: &mut self.drawings.preferences,
            cut_layout: self.project.cutting_plan_layout,
            export: None,
            rename_sheet: &mut self.drawings.rename_sheet,
            canvas: &mut self.drawings.canvas,
            editor: &mut self.drawings.editor,
            page: self.drawings.preview.as_deref(),
            review: self.drawings.preview.as_ref().map_or(&[],|page|page.review.as_slice()),
        };
        self.drawings_sidebar
            .show_stage_sidebars(ui, &mut widths, 340., &mut sections);
        [self.left_inspector_width, self.inspector_width] = widths;
        if sections.doc.drawings.sheets.is_empty() {
            use crate::empty_state::{EmptyState, Illustration};
            egui::CentralPanel::default().show(ui, |ui| {
                EmptyState::new(tr!("empty.drawings"), tr!("empty.drawings_hint"))
                    .illustrated(Illustration::Drawings)
                    .show_with_actions(ui, 1, |ui| {
                        let button = crate::modal::primary_button(ui, tr!("drawings.add"), true);
                        sections.sheet_picker(ui, button);
                    });
            });
            self.finish_sheet_edit(&ctx,before,before_index);
            self.drawings.clear_preview();
            self.drawings.thumbnails = SheetThumbnails::default();
            return;
        }
        let visible = sections.visible;
        let export = sections.export;
        if ui.is_enabled() && !ui.ctx().egui_wants_keyboard_input() && !self.project.blocked() {
            let index = &mut self.drawings.preferences.current;
            ctx.input(|i| {
                if i.key_pressed(Key::ArrowLeft) {
                    *index = index.saturating_sub(1);
                }
                if i.key_pressed(Key::ArrowRight) {
                    *index = (*index + 1).min(self.doc.drawings.sheets.len().saturating_sub(1));
                }
            });
        }
        preview_controls(ui, &self.doc, &mut self.drawings.preferences);
        let scene = Scene {
            name: self.doc.name.clone(),
            cut_layout: self.project.cutting_plan_layout,
            geometry,
            display: self.doc.display.clone(),
        };
        if let Some((scope, index)) = export {
            self.start_drawing_export(&ctx, scene.clone(), scope, index);
        }
        if ui.is_enabled() && !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(&ctx)
            && ctx.input(|input| input.key_pressed(Key::Escape))
        {
            self.drawings.editor.cancel();
            self.drawings.canvas = Default::default();
            self.drawings.preferences.drawing_tool = DrawingTool::Select;
        }
        let prefs = &self.drawings.preferences.clone();
        let index = prefs.current;
        self.drawings.canvas.activate(index);
        let set = &self.doc.drawings;
        let sheet = &set.sheets[index];
        let units = drawing_units(&self.doc, prefs);
        // Build the active sheet's pick index once, independent of tool choice.
        let editing = !sheet.exploded && sheet.blocks.as_ref().is_none_or(|blocks|
            blocks.iter().any(|b| matches!(b.content, DrawingContent::View { .. })));
        let make_key=|i:usize,editable|PreviewKey {
            tolerances: set.tolerances,
            revision,settings:settings(&set.sheets[i],prefs),sheet:set.sheets[i].clone(),
            display:scene.display.clone(),name:scene.name.clone(),language,units,
            sheet_info:Some(DrawingSheetInfo::for_sheet(set,i,&scene.geometry.stock)),
            marks_respect_grain:scene.cut_layout.respect_grain,editable,
        };
        let key=make_key(index,editing);
        let settings=key.settings.clone();
        if self.drawings.key.as_ref()!=Some(&key) {
            self.drawings.clear_preview();
            match page::Source::update(&mut self.drawings.source,&scene,set,index,units,revision,editing) {
                Ok(())=>{
                    let page=Arc::new(page::Page::build(self.drawings.source.as_mut().unwrap(),&scene,set,index,&settings,editing));
                    self.drawings.preview=Some(page.clone());
                    self.drawings.thumbnails.insert(index,(key.clone(),page));
                }
                Err(e)=>self.drawings.error=Some(e),
            }
            self.drawings.key=Some(key);
            ctx.request_repaint();
        }
        let tool = prefs.effective_tool(self.drawings.preview.as_deref());
        self.drawings.editor.activate(index, tool);
        self.drawings.thumbnails.retain(|i,_|visible.contains(i)&&*i<set.sheets.len());
        for i in visible.into_iter().filter(|&i|i!=index && i<set.sheets.len()) {
            let key=make_key(i,false);
            if self.drawings.thumbnails.get(&i).is_some_and(|(k,_)|k==&key) {continue;}
            let mut source=None;
            if page::Source::update(&mut source,&scene,set,i,units,revision,false).is_ok() {
                let page=page::Page::build(source.as_mut().unwrap(),&scene,set,i,&key.settings,false);
                self.drawings.thumbnails.insert(i,(key,Arc::new(page)));
                ctx.request_repaint();
                break;
            }
        }
        let desk = Surfaces::for_ui(ui).desk;
        let rail_height = if self.doc.display.tool_tooltips || sheet.exploded { 122_f32 } else { 92. };
        let mut added_annotation = None;
        let mut open_design = false;
        let needs_model = !self.model_has_list_geometry() && !sheet.blank
            && sheet.blocks.is_none() && sheet.annotations.is_empty();
        let footer = {
                let sheets = &self.doc.drawings.sheets;
                let footer = if sheet.included && sheet.exploded {
                    String::new()
                } else if sheet.included {
                    caption(
                        sheet,
                        &self.doc.model,
                        &self.doc.drawings,
                        sheets[..=self.drawings.preferences.current]
                            .iter()
                            .filter(|s| s.included)
                            .count(),
                        sheets.iter().filter(|s| s.included).count(),
                        scene.geometry.quantity(sheet),
                    )
                } else {
                    let excluded = tr!("drawings.excluded");
                    scene.geometry.quantity(sheet).map_or_else(
                        || excluded.into(),
                        |count| format!("{excluded}   ·   {}", tr!("common.pieces", count = count)),
                    )
                };
            footer
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(desk).inner_margin(0))
            .show(ui, |ui| {
                workshop_controls::controls(ui);
                if let Some(error) = &self.drawings.error {
                    ui.label(error);
                }
                let (viewport, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
                // Keep the sheet clear of the tool rail and its optional hint.
                let mut canvas = viewport;
                canvas.max.y -= rail_height.min(viewport.height() * 0.45);
                let fit = screenshot_dialog::preview_paper_rect(canvas, &settings);
                let prefs = &mut self.drawings.preferences;
                let mut view = prefs.viewport();
                if response.hovered() && let Some(cursor) = response.hover_pos() {
                    view.scroll_paper(ui, canvas, fit.size(), cursor,
                        self.general_settings.mouse_zoom_speed() as f32);
                }
                let mut paper = view.paper_rect(canvas, fit.size(), Vec2::ZERO);
                if let Some(point) = self.drawings.canvas.reveal.take()
                    && let Some(page) = &self.drawings.preview
                {
                    let body = screenshot_dialog::drawing_body_rect(paper, &settings, &page.header_title, page.size);
                    let screen = body.min + point.to_vec2() * (body.width() / page.size.x);
                    if !canvas.shrink(24.).contains(screen) {
                        paper = view.paper_rect(canvas, fit.size(), canvas.center() - screen);
                    }
                }
                let heading = self.drawings.preview.as_ref()
                    .map_or(self.doc.name.as_str(), |page| page.header_title.as_str());
                screenshot_dialog::paint_paper(ui, viewport, paper, &settings, None, false, false,
                    heading,
                    tr!("app.main_section.drawings"), &footer, true);
                if let Some(page) = &self.drawings.preview {
                    let body = screenshot_dialog::drawing_body_rect(paper, &settings, &page.header_title, page.size);
                    let delta = self.drawings.canvas.show(ui, &response, canvas_keys, body, page,
                        &mut self.doc.drawings.sheets[index], prefs, units, &mut self.drawings.editor);
                    if tool == DrawingTool::Select && (needs_model || page.blocks.is_empty()) {
                        use crate::empty_state::{EmptyState, Illustration};
                        let area = body.intersect(canvas);
                        if area.width() >= 210. && area.height() >= 175. {
                            let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(area));
                            panel.set_clip_rect(ui.clip_rect().intersect(area));
                            if needs_model {
                                open_design = EmptyState::new(tr!("empty.drawings_model"), tr!("drawings.no_parts"))
                                    .illustrated(Illustration::Drawings)
                                    .show_action(&mut panel, tr!("empty.design_action"));
                            } else {
                                self.drawings.canvas.blank_sheet(&mut panel, page,
                                    &mut self.doc.drawings.sheets[index], prefs);
                            }
                        }
                    }
                    if (tool == DrawingTool::Angle || (editing && !matches!(tool, DrawingTool::Select | DrawingTool::PartIndicator))) && let Some(source) = &self.drawings.source {
                        if response.secondary_clicked() {
                            self.drawings.editor.cancel();
                        }
                        if !egui::Popup::is_any_open(&ctx)
                            && (!response.clicked() || !self.drawings.canvas.annotation_selected())
                        {
                            added_annotation = self.drawings.editor.interact(ui, page, source, body, &response, units);
                        }
                    }
                    if delta != Vec2::ZERO {
                        view.paper_rect(canvas, fit.size(), delta);
                        ctx.request_repaint();
                    }
                }
                prefs.remember_view(view);
                self.drawings.annotation_options(ui, viewport,
                    &mut self.doc.drawings.sheets[index], self.doc.display.tool_tooltips);
            });
        if let Some(mut annotation) = added_annotation {
            let annotations = &mut self.doc.drawings.sheets[index].annotations;
            if let Some(previous) = self.drawings.editor.repair.take().and_then(|(i, _)| annotations.get_mut(i)) {
                if !previous.text.is_empty() { annotation.text.clone_from(&previous.text); }
                annotation.tolerance = previous.tolerance;
                *previous = annotation;
            } else {
                annotations.push(annotation);
            }
        }
        self.finish_sheet_edit(&ctx,before,before_index);
        if open_design {
            self.start_in_parts(&ctx);
        }
    }

    fn finish_sheet_edit(&mut self,ctx:&egui::Context,before:DrawingSet,index:usize) {
        let changed=self.doc.drawings!=before;
        let active=ctx.input(|i|i.pointer.primary_down());
        self.drawings.history.record(before,index,changed,active);
        if changed {self.changed_without_geometry(ctx);ctx.request_repaint();}
    }

    pub(super) fn drawing_history_label(&self,redo:bool)->Option<String> {
        self.drawings.history.available(redo).then(||tr!("app.main_section.drawings").to_owned())
    }

    pub(super) fn undo_drawing(&mut self,ctx:&egui::Context,redo:bool) {
        if !self.shared_edit_allowed(ctx) {self.say(ctx,self.shared_edit_block_reason(ctx));return;}
        if self.drawings.history.restore(&mut self.doc.drawings,&mut self.drawings.preferences.current,redo) {
            self.drawings.canvas=Default::default();
            self.drawings.rename_sheet = None;
            self.drawings.editor.cancel();
            self.changed_without_geometry(ctx);
            ctx.request_repaint();
        }
    }
}

struct Export {
    scene: Scene,
    units: benchup_core::UnitSettings,
    set: DrawingSet,
    pages: Vec<screenshots::PdfImage>,
    captions: Vec<String>,
    sheet_index: usize,
    source: Option<page::Source>,
    prefs: Preferences,
    sender: std::sync::mpsc::Sender<Result<project_files::Outcome, String>>,
}

impl BenchUpApp {
    fn start_drawing_export(
        &mut self,
        ctx: &egui::Context,
        scene: Scene,
        scope: ExportScope,
        index: usize,
    ) {
        if self.project.blocked() {
            return;
        }
        let set = scope.snapshot(&self.doc.drawings, index);
        if set.sheets.is_empty() {
            return;
        }
        // A sheet's context menu does not change the footer's remembered choice.
        let mut prefs = self.drawings.preferences.clone();
        prefs.export_scope = scope;
        let (sender, receiver) = std::sync::mpsc::channel();
        self.project.operation = projects::Operation::DrawingsPdf;
        self.project.pending = Some(receiver);
        self.drawings.export = Some(Export {
            scene,
            units: drawing_units(&self.doc, &prefs),
            set,
            pages: Vec::new(),
            captions: Vec::new(),
            sheet_index: 0,
            source: None,
            prefs,
            sender,
        });
        ctx.request_repaint();
    }
    pub(super) fn poll_drawing_export(&mut self, ctx: &egui::Context) {
        let Some(mut job) = self.drawings.export.take() else {
            return;
        };
        let index = job.sheet_index;
        let sheet = &job.set.sheets[index];
        let settings = settings(sheet, &job.prefs);
        if let Err(error)=page::Source::update(&mut job.source,&job.scene,&job.set,index,job.units,0,false) {
            let _=job.sender.send(Err(error));
            return;
        }
        let page=page::Page::build(job.source.as_mut().unwrap(),&job.scene,&job.set,index,&settings,false);
        let sheet_title=title(sheet,&job.scene.geometry.stock);
        if let Some(issue)=&page.issue {
            let _=job.sender.send(Err(tr!("drawings.review_export",title=sheet_title,issue=issue)));
            return;
        }
        job.captions.push(if sheet.exploded {String::new()} else {
            caption(sheet,&job.scene.geometry.stock,&job.set,index+1,job.set.sheets.len(),job.scene.geometry.quantity(sheet))
        });
        for (i, image) in page.into_pdf_pages(settings.paper_mm(), sheet_title).enumerate() {
            if i > 0 {
                job.captions.push(tr!("drawings.continuation_caption", title = sheet_title));
            }
            job.pages.push(image);
        }
        job.sheet_index+=1;
        if job.sheet_index < job.set.sheets.len() {
            self.drawings.export = Some(job);
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            let name = job.scene.name;
            let report = tr!("app.main_section.drawings");
            let suffix = match job.prefs.export_scope {
                ExportScope::Current => sheet_title,
                ExportScope::All => report,
            };
            let file_name = tr!("project_files.report_name", name = name, suffix = suffix);
            #[cfg(target_arch = "wasm32")]
            let font_text = std::iter::once(name.as_str())
                .chain(job.captions.iter().map(String::as_str))
                .chain(job.pages.iter().flat_map(screenshots::PdfImage::texts))
                .collect::<Vec<_>>()
                .join("\n");
            #[cfg(target_arch = "wasm32")]
            let chinese = benchup_core::i18n::is_chinese();
            let finish = move || {
                let bytes = screenshots::pdf_book(
                    settings.paper_mm(),
                    job.pages,
                    &name,
                    report,
                    &job.captions,
                );
                #[cfg(not(target_arch = "wasm32"))]
                {
                    project_files::save_named_pdf(report, &file_name, &bytes)
                }
                #[cfg(target_arch = "wasm32")]
                {
                    project_files::download_pdf(&file_name, &bytes)
                }
            };
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.project.pending = Some(project_files::run(ctx, finish));
            }
            #[cfg(target_arch = "wasm32")]
            {
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let result = async {
                        crate::fonts::cjk_for_pdf([font_text.as_str()], chinese).await?;
                        finish()
                    }.await;
                    let _ = job.sender.send(result);
                    ctx.request_repaint();
                });
            }
        }
    }
}

#[cfg(test)]
pub(super) fn assembly_set() -> DrawingSet {
    DrawingSet {
        sheets: vec![DrawingSheet::default()],
        ..Default::default()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    pub(super) fn drawing_board(size: DVec3) -> (Model, u64) {
        let mut model = Model::default();
        let corners = [DVec3::ZERO, DVec3::X * size.x, size.with_z(0.), DVec3::Y * size.y, DVec3::ZERO];
        model.draw_polyline(&corners, false).unwrap();
        let face = *model.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices).unwrap().normal;
        model.push_pull(face, size.z / normal.z).unwrap();
        let part = model.make_object(&model.root_entities(), false, "Rail").unwrap();
        (model, part)
    }

    #[test]
    fn drawings_pocket_rims_come_from_finished_joinery() {
        use benchup_core::connections::{Connection, ConnectionOperation};
        use benchup_core::joinery::{JointKind, JointSettings};
        let (mut model, first) = drawing_board(DVec3::new(0.3, 0.1, 0.04));
        let copy = model.clone();
        model.paste_entities(&copy, DVec3::X * 0.25);
        let second = *model.objects.keys().find(|&&id| id != first).unwrap();
        let settings = JointSettings { kind: JointKind::PocketScrew, depth_axis: 0, width_axis: 1,
            pocket_count: 2, ..Default::default() };
        let diameter = settings.pocket_thickness;
        model.add_connection(Connection { members: [first, second], entry_face: None,
            operation: ConnectionOperation::Joinery(settings) }).unwrap();
        let cut = model.evaluate_joinery();
        assert!(cut.errors.is_empty(), "{:?}", cut.errors);
        let mut entities = renderer::EntityCache::default();
        entities.update(&cut.model);
        let mut bores = layout::Bores::new();
        layout::finished_rims(&cut.model, &entities, &mut bores);
        for expected in [diameter, diameter * 2.2] {
            assert!(bores.values().filter(|b| (b.settings.diameter - expected).abs() < 1e-6).count() >= 2,
                "missing {expected}, found {:?}", bores.values().map(|b| b.settings.diameter).collect::<Vec<_>>());
        }
        let scene = Scene::new("Pocket screws".into(), Default::default(), model);
        let mut set = assembly_set();
        set.sheets[0].blocks = Some(vec![DrawingBlock {
            id: 1, frame: [0., 0., 1., 1.],
            content: DrawingContent::View { orientation: 1, scale: None, back_edges: None,
                dimensions: Default::default() },
        }]);
        let mut cache = None;
        page::Source::update(&mut cache, &scene, &set, 0, Default::default(), 1, true).unwrap();
        let prefs = self::settings(&set.sheets[0], &Preferences::default());
        let page = page::Page::build(cache.as_mut().unwrap(), &scene, &set, 0, &prefs, true);
        let view = page.layers[0].view.as_ref().unwrap();
        let camera = &view.projection.camera;
        let mut mouths = 0;
        for bore in bores.values().filter(|b| b.normal.z.abs()>0.999 && (b.settings.diameter-diameter*2.2).abs()<1e-6) {
            let d = bore.center-camera.target;
            let point = view.origin + egui::vec2(d.dot(camera.right()) as f32, -d.dot(camera.up()) as f32)*view.factor;
            assert!(page.picks[0].has_rim(1, point, 0.01));
            mouths += 1;
        }
        assert_eq!(mouths, 2);
    }

    #[test]
    fn drawings_orient_stock_locate_bores_and_retain_the_source_model() {
        let size = DVec3::new(0.6, 0.1, 0.03);
        let (mut model, part) = drawing_board(size);
        model.rotate_selection(&BTreeSet::from([part]), DVec3::ZERO, DVec3::Z, 30.).unwrap();
        let rotation = glam::DQuat::from_rotation_z(30_f64.to_radians());
        let top = model.faces.values().find(|face|
            model.face_contains(face, rotation * DVec3::new(0.12, 0.03, 0.03), false)).unwrap().id;
        model.drill(top, rotation * DVec3::new(0.12, 0.03, 0.03), 0.008, Some(0.012)).unwrap();
        model.drill(top, rotation * DVec3::new(0.30, 0.05, 0.03), 0.010, None).unwrap();

        let units = benchup_core::UnitSettings { length: benchup_core::LengthUnit::Millimeters, ..Default::default() };
        let scene = Scene::new("Rail".into(), Default::default(), model.clone());
        let set = DrawingSet { sheets: vec![DrawingSheet { object: Some(part), ..Default::default() }], ..Default::default() };
        let (document, details) = scene.capture_sheet(&set, 0, units).unwrap();
        let bounds = document.model.joinery_frame(part).unwrap().bounds(&document.model, part).unwrap();
        assert!((bounds.1 - bounds.0 - size).length() < 1e-6);
        let part = details.part.unwrap();
        assert!((part.blank - size).length() < 1e-6);
        assert!((part.finished - size).length() < 1e-6);
        assert_eq!(details.bores.len(), 2);
        let rows: Vec<_> = details.machining.entries().collect();
        assert!(rows.iter().any(|row| row.contains("Ø8.000 mm") && row.contains("12.000 mm")
            && row.contains("X 120.000 mm") && row.contains("Y 30.000 mm") && row.contains("Z+")));
        assert!(rows.iter().any(|row| row.contains("Ø10.000 mm") && row.contains(tr!("drawings.through"))));
        assert_eq!(scene.geometry.stock.as_ref(), &model);
    }

    #[test]
    fn drawings_save_view_frames_sections_annotations_and_resolve_section_edges() {
        use benchup_core::document::{DrawingAnchor, DrawingAnnotation, DrawingView};
        let (mut model, part) = drawing_board(DVec3::new(0.6, 0.1, 0.03));
        let mut sheet = DrawingSheet {
            object: Some(part),
            section: Some(DrawingSection { axis: Axis::Y, position: 0.5 }),
            ..Default::default()
        };
        sheet.view_layout.insert(8, DrawingView { scale: Some(2), frame: Some([0.5, 0.1, 0.5, 0.5]) });
        let edge = model.edges.values().find(|edge| {
            let (a, b) = model.points(edge);
            (a.y - b.y).abs() > 0.09
        }).unwrap().id;
        sheet.annotations.push(DrawingAnnotation {
            view: 8, kind: DrawingTool::Center, tolerance: None, anchors: vec![DrawingAnchor::SectionEdge(edge)],
            label: [0.4, 0.5], text: String::new(),
            running: false,
        });
        let restored: DrawingSheet = serde_json::from_str(&serde_json::to_string(&sheet).unwrap()).unwrap();
        assert_eq!(restored, sheet);
        assert_eq!(layout::view_scale(&restored, 8), Some(2));
        assert_eq!(layout::view_rect(&restored, 8, [1000, 500], ([0, 0], [10, 10])),
            ([500, 50], [500, 250]));
        let plane = layout::cut_plane(restored.section.unwrap(), (DVec3::ZERO, DVec3::new(0.6, 0.1, 0.03))).unwrap();
        let outline = layout::section_outline(&model, plane);
        assert!(!outline.is_empty());
        assert!(outline.iter().flatten().all(|p| (p.y - 0.05).abs() < 1e-8));
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(400., 200.));
        let camera = screenshots::fitted_camera(&[DVec3::ZERO, DVec3::new(0.6, 0.1, 0.03)],
            &Camera::default(), 3, [400, 200]);
        let mut ink = layout::Ink::default();
        let annotation = &restored.annotations[0];
        let units = benchup_core::UnitSettings::default();
        assert!(layout::annotation_ink(annotation, &model, &Default::default(), Some(plane),
            &camera, rect, rect, units, None, &mut ink).is_some());
        model.edges.remove(&edge);
        assert!(layout::annotation_ink(annotation, &model, &Default::default(), Some(plane),
            &camera, rect, rect, units, None, &mut ink).is_none());
    }

    #[test]
    fn drawings_bookshelf_section_has_independent_scale_and_cut_geometry() {
        let doc = project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup")).unwrap();
        let scene = Scene::new(doc.name, doc.display, doc.model);
        let mut sheet = DrawingSheet {
            views: [true, true, false, false],
            scale: Some(10),
            section: Some(DrawingSection::default()),
            ..Default::default()
        };
        sheet.view_layout.insert(8, benchup_core::document::DrawingView { scale: Some(5), ..Default::default() });
        let prefs = Preferences { paper: Paper::Letter, ..Default::default() };
        let settings = settings(&sheet, &prefs);
        assert_eq!(sheet_views(&settings, &sheet), [1, 2, 8]);
        assert_eq!(uniform_scale(&sheet), None);
        assert_eq!(layout::view_scale(&sheet, 2), Some(10));
        assert_eq!(layout::view_scale(&sheet, 8), Some(5));
        let set = DrawingSet { sheets: vec![sheet], ..Default::default() };
        let (drawing, details) = scene.capture_sheet(&set, 0, Default::default()).unwrap();
        let mut entities = renderer::EntityCache::default();
        entities.update(&drawing.model);
        let (_, bounds) = screenshots::capture_points(&drawing.model, &entities);
        let plane = layout::cut_plane(details.drawing.section.unwrap(), bounds.unwrap()).unwrap();
        let cut = layout::section_outline(&drawing.model, plane);
        assert!(!cut.is_empty());
        assert!(cut.iter().flatten().all(|p| (p.y - plane.1).abs() < 1e-8));
        assert!(sheet_parts(&drawing.model, Default::default(), &entities, true).len() > 1);
    }

    #[test]
    fn drawings_export_scope_respects_inclusion_without_editing_the_current_sheet() {
        let mut set = DrawingSet {
            sheets: ["Assembly", "Detail", "Top"].map(|title| DrawingSheet {
                title: title.into(),
                included: title != "Detail",
                ..Default::default()
            }).to_vec(),
            designer: "Ada".into(),
            ..Default::default()
        };
        let model = Model::default();
        let current = ExportScope::Current.snapshot(&set, 1);
        assert_eq!(current.designer, "Ada");
        assert_eq!(current.sheets.len(), 1);
        assert_eq!(current.sheets[0].title, "Detail");
        assert_eq!(DrawingSheetInfo::for_sheet(&current, 0, &model).page, "1 / 1");
        assert!(!set.sheets[1].included);
        let all = ExportScope::All.snapshot(&set, 1);
        assert_eq!(all.sheets, [set.sheets[0].clone(), set.sheets[2].clone()]);

        set.sheets[0].object = Some(999);
        assert!(ExportScope::Current.available(&set, 1, &model));
        assert!(!ExportScope::Current.available(&set, 0, &model));
        assert!(!ExportScope::All.available(&set, 1, &model));
        set.sheets[0].included = false;
        assert!(ExportScope::All.available(&set, 1, &model));
        set.sheets[2].included = false;
        assert!(!ExportScope::All.available(&set, 1, &model));
        assert!(ExportScope::Current.available(&set, 1, &model));
        set.sheets.clear();
        assert!(!ExportScope::Current.available(&set, 0, &model));
        assert!(!ExportScope::All.available(&set, 0, &model));
    }

    #[test]
    fn drawings_pdf_keeps_continuation_rows_and_vector_annotations() {
        let mut ink = layout::Ink::default();
        ink.line(egui::pos2(10., 10.), egui::pos2(50., 10.), 1.);
        ink.label(egui::pos2(30., 15.), "520 mm", 12., true);
        let mut pages = vec![screenshots::PdfImage::encode(&image::RgbaImage::new(100, 100), 0).drawing(ink)];
        let paper = [210., 297.];
        let rows: Vec<_> = (0..150).map(|i| format!("Machining item {i:03}")).collect();
        let header = sheet_heading("Bookcase", "Section");
        let continuation = screenshots::drawing_continuation(paper, &header, "Section", &rows);
        assert!(continuation.len() > 2);
        for lines in continuation { pages.push(screenshots::PdfImage::continuation(&header, lines)); }
        let count = pages.len();
        let result = String::from_utf8_lossy(&screenshots::pdf_book(paper, pages, "Bookcase", "Drawings", &[])).into_owned();
        assert_eq!(result.matches("/Type /Page ").count(), count);
        assert_eq!(result.matches("/Logo Do").count(), count);
        assert_eq!(result.matches(r"(Section \267 Bookcase) Tj").count(), count - 1);
        assert!(result.contains("(Bookcase) Tj"));
        assert!(result.contains("(520 mm) Tj"));
        for item in rows { assert!(result.contains(&format!("({item}) Tj"))); }
    }

    #[test]
    fn drawings_wine_rack_groups_both_neck_cradles() {
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/wine-rack.bup")).unwrap();
        let necks: Vec<_> = doc.model.objects.values()
            .filter(|object| object.name == "Neck cradle")
            .map(|object| object.id)
            .collect();
        assert_eq!(necks.len(), 2);
        let geometry = SheetGeometry::new(Arc::new(doc.model.clone()));
        let groups = geometry.part_groups();
        let representative = groups.representative(necks[0]);
        assert_eq!(groups.representative(necks[1]), representative);
        let sheet = DrawingSheet { object: Some(necks[0]), ..Default::default() };
        assert_eq!(geometry.quantity(&sheet), Some(2));
        let caption = caption(&sheet, &doc.model, &doc.drawings, 1, 1, geometry.quantity(&sheet));
        assert!(caption.contains(&tr!("common.pieces", count = 2)));

        let other = necks.into_iter().find(|&id| Some(id) != sheet.object).unwrap();
        let duplicate = DrawingSheet {
            object: Some(other),
            ..sheet.clone()
        };
        let detail = DrawingSheet {
            scale: Some(2),
            ..duplicate.clone()
        };
        let mut current = doc.drawings.sheets.len() + 1;
        doc.drawings.sheets.extend([sheet.clone(), duplicate, detail.clone()]);
        let count = doc.drawings.sheets.len();
        consolidate_part_sheets(&mut doc.drawings, groups, &mut current);
        assert_eq!(doc.drawings.sheets.len(), count - 1);
        assert_eq!(doc.drawings.sheets[current], sheet);
        assert_eq!(doc.drawings.sheets.last(), Some(&detail));
    }

    #[test]
    fn drawings_share_cut_list_marks_and_report_live_quantities() {
        let corners = [
            DVec3::ZERO,
            DVec3::X * 0.3,
            DVec3::new(0.3, 0.1, 0.),
            DVec3::Y * 0.1,
            DVec3::ZERO,
        ];
        let mut blank = Model::default();
        blank.draw_polyline(&corners, false).unwrap();
        let face = *blank.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&blank, &blank.faces[&face].vertices).unwrap().normal;
        blank.push_pull(face, 0.04 / normal.z).unwrap();

        let mut model = Model::default();
        let [a, b, routed, walnut] = ["Rail", "Rail copy", "Routed rail", "Walnut rail"].map(|name| {
            let entities = model.paste_entities(&blank, DVec3::X * model.objects.len() as f64);
            let id = model.make_object(&entities, false, name).unwrap();
            model.objects.get_mut(&id).unwrap().stock_material = Some(benchup_core::StockMaterial {
                name: if name == "Walnut rail" { "Walnut" } else { "Oak" }.into(),
                dimensions: [400, 1500, 6000],
                species: None,
            });
            id
        });
        model.rotate_selection(&BTreeSet::from([b]), DVec3::X, DVec3::new(1., 2., 3.), 43.).unwrap();
        let edge = model.objects[&routed].entities.iter().copied().find(|id| model.edges.contains_key(id)).unwrap();
        model.routes.insert(edge, Default::default());

        let geometry = SheetGeometry::new(Arc::new(model.clone()));
        let groups = geometry.part_groups();
        assert_eq!(groups.representative(b), a);
        assert_eq!(groups.quantity(a), 2);
        assert_eq!(groups.quantity(routed), 1);
        assert_eq!(groups.quantity(walnut), 1);
        let plan = CuttingPlan::collect_assigned(&model, &BTreeSet::new(), Default::default()).unwrap();
        assert!(plan.groups.iter().any(|group| [a, b, routed].iter().all(|id| group.objects.contains(&Some(*id)))));
        let marks = geometry.cut_list_marks(Default::default());
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[&a], marks[&routed]);
        assert_ne!(marks[&a], marks[&walnut]);

        let sheet = DrawingSheet { object: Some(b), ..Default::default() };
        let set = DrawingSet { sheets: vec![sheet.clone()], ..Default::default() };
        let quantity = geometry.quantity(&sheet);
        assert_eq!(quantity, Some(2));
        assert!(caption(&sheet, &model, &set, 1, 1, quantity)
            .contains(&tr!("common.pieces", count = 2)));
        assert_eq!(part_sheet_representatives(&set, groups), BTreeSet::from([a]));

        model.hidden.insert(b);
        let updated = SheetGeometry::new(Arc::new(model));
        assert_eq!(updated.part_groups().quantity(a), 1);
    }

    #[test]
    fn narrow_parts_schedule_keeps_item_numbers_and_quantities_inside_cells() {
        use crate::test_ui::ContextExt;

        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(160., 260.));
        let parts: Vec<_> = (0..12)
            .map(|_| SheetPart {
                name: "Rail".into(),
                dimensions: "100 × 50 × 20".into(),
                material: "Oak".into(),
                quantity: 1234,
                faces: Vec::new(),
            })
            .collect();
        let output = egui::Context::default().run_test_ui(
            egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ui| assert_eq!(paint_parts(ui, rect, &parts, true), parts.len()),
        );
        for label in ["12", "1234"] {
            let (shape, text) = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => Some((shape, text)),
                    _ => None,
                })
                .unwrap();
            assert!(shape.clip_rect.contains_rect(text.visual_bounding_rect()));
            assert!(text.pos.x >= shape.clip_rect.left() + 2.);
        }
    }

    #[test]
    fn drawing_view_tiles_fill_up_to_two_grids() {
        let sheet = DrawingSheet { additional_views: [true; 3], ..Default::default() };
        assert_eq!(selected_views(&settings(&sheet, &Preferences::default())), VIEWS);
        let size = [401, 301];
        for landscape in [false, true] {
            assert_eq!(sheet_view_tile(size, landscape, 1, 0), ([0, 0], size));
            assert_eq!(
                sheet_view_tile(size, landscape, 2, 1),
                ([200, 0], [201, 301]),
            );
            assert_eq!(
                sheet_view_tile(size, landscape, 3, 2),
                ([0, 150], [200, 151]),
            );
            assert_eq!(
                sheet_view_tile(size, landscape, 4, 3),
                ([200, 150], [201, 151]),
            );
        }
        assert_eq!(
            sheet_view_tile(size, true, 5, 4),
            ([200, 0], [100, 150]),
        );
        assert_eq!(
            sheet_view_tile(size, true, 7, 6),
            ([200, 150], [100, 151]),
        );
        assert_eq!(
            sheet_view_tile(size, false, 5, 4),
            ([0, 150], [200, 75]),
        );
        assert_eq!(
            sheet_view_tile(size, false, 7, 6),
            ([0, 225], [200, 76]),
        );
    }

    #[test]
    fn drawing_footer_spans_the_sheet_and_keeps_details_below_views() {
        let set = DrawingSet {
            sheets: vec![
                DrawingSheet { included: false, ..Default::default() },
                DrawingSheet::default(),
                DrawingSheet {
                    exploded: true,
                    title: "Frame assembly".into(),
                    assembly_sequence: "Glue the frame.\n\nCheck the diagonals.\nFit the shelf.\nFasten the shelf.\nAttach the top.".into(),
                    ..Default::default()
                },
            ],
            designer: "Léa".into(),
            revision: "B".into(),
            ..Default::default()
        };
        let regular = DrawingSheetInfo::for_sheet(&set, 1, &Model::default());
        assert!(!regular.exploded);
        assert_eq!(regular.page, "1 / 2");
        assert_eq!(regular.revision, "B");
        let regular = SheetDetails { sheet_info: Some(regular), ..Default::default() };
        let page = egui::vec2(1000., 700.);
        let footer = regular.footer(page, 6).unwrap();
        assert_eq!(footer.parts.unwrap().width(), page.x);
        assert_eq!(footer.listed, 6);
        assert!(footer.notes.is_none());
        assert_eq!(footer.title.width(), page.x - 32.);
        assert!(footer.parts.unwrap().bottom() < footer.title.top());
        assert!(regular.footer(page, 0).unwrap().parts.is_none());

        let details = DrawingSheetInfo::for_sheet(&set, 2, &Model::default());
        assert_eq!(details.page, "2 / 2");
        assert_eq!(details.title, "Frame assembly");
        assert_eq!(details.designer, "Léa");
        assert_eq!(details.steps().count(), 5);
        assert_eq!(details.steps().nth(1), Some("Check the diagonals."));
        let details = SheetDetails { sheet_info: Some(details), ..Default::default() };
        for page in [page, page.yx()] {
            let footer = details.footer(page, 6).unwrap();
            let table = footer.parts.unwrap();
            let notes = footer.notes.unwrap();
            assert_eq!(table.width(), page.x);
            assert_eq!(notes.width(), page.x - 32.);
            assert_eq!(footer.listed, 6);
            assert!(notes.top() > table.bottom());
            assert!(notes.height() >= 100.);
            assert!(notes.bottom() < footer.title.top());
            assert!(footer.title.bottom() < footer.height);
            assert!(footer.height <= (page.y + DrawingSheetInfo::TITLE_BAND_HEIGHT) * 0.5);
        }
        let footer = details.footer(page, 100).unwrap();
        assert!((1..100).contains(&footer.listed));
        assert!(footer.parts.unwrap().bottom() < footer.notes.unwrap().top());

        let old: DrawingSheet = serde_json::from_str(r#"{"exploded":true}"#).unwrap();
        assert!(old.assembly_sequence.is_empty());
        let mut doc = Document::default();
        doc.drawings = set;
        let json = serde_json::to_string(&doc).unwrap();
        assert_eq!(Document::from_json(&json).unwrap().drawings, doc.drawings);
    }

    #[test]
    fn drawing_indicator_rows_group_repeated_parts_and_exclude_hidden_parts() {
        let doc =
            project_files::decode(include_bytes!("../tests/fixtures/hall-bench.bup")).unwrap();
        let mut model = doc.model.exploded_drawing().unwrap();
        let mut entities = renderer::EntityCache::default();
        entities.update(&model);
        let parts = sheet_parts(&model, doc.display.units, &entities, false);
        let legs = parts.iter().find(|part| part.name == "Leg").unwrap();
        assert_eq!(legs.quantity, 4);

        let leg = model.objects.values().find(|obj| obj.name == "Leg").unwrap();
        let hidden = leg.entities.clone();
        model.hidden.insert(leg.id);
        entities.update(&model);
        let parts = sheet_parts(&model, doc.display.units, &entities, false);
        let legs = parts.iter().find(|part| part.name == "Leg").unwrap();
        assert_eq!(legs.quantity, 3);
        assert!(legs.faces.iter().all(|id| !hidden.contains(id)));
    }

    #[test]
    fn drawing_indicator_positions_keep_balloons_inside_and_apart() {
        let scene = Rect::from_min_size(Pos2::ZERO, egui::vec2(150., 110.));
        let anchor = egui::pos2(8., 8.);
        let first = indicator_position(scene, anchor, &[]).unwrap();
        let second = indicator_position(scene, anchor, &[first]).unwrap();
        assert!(scene.shrink(INDICATOR_RADIUS).contains(first));
        assert!(scene.shrink(INDICATOR_RADIUS).contains(second));
        assert!((first.distance(anchor) - 45.).abs() < 0.01);
        assert!(first.distance(second) >= 2. * INDICATOR_RADIUS + 5.);
    }

    #[test]
    fn preview_controls_share_one_height() {
        use crate::test_ui::ContextExt as _;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut doc = Document::default();
        doc.drawings.sheets = vec![DrawingSheet::default(); 2];
        let mut prefs = Preferences { zoom: 125., ..Default::default() };
        let mut heights = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 400.))),
                ..Default::default()
            };
            let output = ctx.run_test_ui(input, |ui| preview_controls(ui, &doc, &mut prefs));
            heights.clear();
            for shape in &output.shapes {
                if let egui::Shape::Rect(rect) = &shape.shape
                    && rect.stroke.width > 0.
                    && rect.stroke.color.a() > 0
                {
                    heights.push(rect.rect.height());
                }
            }
        }
        // The sheet picker, the zoom group and Fit page.
        assert_eq!(heights.len(), 3, "{heights:?}");
        assert!(heights.iter().all(|height| (height - heights[0]).abs() <= 2.), "{heights:?}");
        assert!(heights.iter().all(|height| (30. ..=32.).contains(height)), "{heights:?}");
    }

    #[test]
    fn drawings_canvas_anchors_zoom_and_restores_framing() {
        let mut prefs: Preferences = serde_json::from_str(r#"{"zoom":125}"#).unwrap();
        let canvas = Rect::from_min_size(Pos2::ZERO, egui::vec2(640., 480.));
        let fit = egui::vec2(608., 430.);
        let cursor = egui::pos2(470., 200.);
        let mut view = prefs.viewport();
        let initial = view.paper_rect(canvas, fit, egui::vec2(15., -30.));
        let point = (cursor - initial.min) / initial.size();
        view.zoom_at(cursor - canvas.center(), fit, 80.);
        let zoomed = view.paper_rect(canvas, fit, Vec2::ZERO);
        assert!(zoomed.width() > initial.width());
        assert!((zoomed.min + point * zoomed.size()).distance(cursor) < 0.001);
        view.zoom_at(cursor - canvas.center(), fit, -80.);
        let restored = view.paper_rect(canvas, fit, Vec2::ZERO);
        assert!(initial.min.distance(restored.min) < 0.001);
        let delta = egui::vec2(40., -25.);
        let dragged = view.paper_rect(canvas, fit, delta);
        assert!(dragged.min.distance(restored.min + delta) < 0.001);
        prefs.remember_view(view);
        assert_eq!(prefs, serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap());
        let extreme = view.paper_rect(canvas, fit, Vec2::splat(10000.));
        assert!(extreme.intersect(canvas).size().min_elem() >= 31.99);
    }

    #[test]
    fn drawing_settings_include_additional_projections_and_preserve_legacy_defaults() {
        let prefs = Preferences::default();
        let legacy: DrawingSheet =
            serde_json::from_str(r#"{"views":[false,true,false,false]}"#).unwrap();
        assert_eq!(legacy.additional_views, [false; 3]);
        assert_eq!(settings(&legacy, &prefs).selected(), vec![2]);
        assert_eq!(
            settings(&DrawingSheet::default(), &prefs).selected(),
            vec![1, 2, 5, 7]
        );

        let mut sheet = DrawingSheet {
            views: [false; 4],
            ..legacy
        };
        assert!(!sheet.has_views());
        for (index, projection) in [3, 4, 6].into_iter().enumerate() {
            sheet.additional_views[index] = true;
            assert!(sheet.has_views());
            assert_eq!(settings(&sheet, &prefs).selected(), vec![projection]);
            sheet.additional_views[index] = false;
        }
    }

    #[test]
    fn drawings_preserve_part_sheets_in_project_and_checkpoint() {
        let mut doc = Document::default();
        let edge = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let part = doc
            .model
            .make_object(&BTreeSet::from([edge]), false, "Stile")
            .unwrap();
        doc.model.add_edge(DVec3::Y, DVec3::Y * 2.).unwrap();
        let sheet = DrawingSheet {
            title: "Stile detail".into(),
            object: Some(part),
            machining: DrawingMachining { joinery: true, shaping: false },
            views: [false, true, false, false],
            additional_views: [true, false, true],
            scale: Some(10),
            ..Default::default()
        };
        doc.drawings.sheets.push(sheet.clone());
        doc.drawings.designer = "Léa".into();
        let bytes = project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(
            project_files::decode(&bytes).unwrap().drawings,
            doc.drawings
        );
        let checkpoint = serde_json::to_value(doc.checkpoint(&doc.model, &doc.history)).unwrap();
        assert_eq!(checkpoint["metadata"]["drawings"]["designer"], "Léa");
        assert_eq!(
            checkpoint["metadata"]["drawings"]["sheets"][0],
            serde_json::to_value(&sheet).unwrap()
        );
        let legacy = {
            let mut json = serde_json::to_value(&doc).unwrap();
            json.as_object_mut().unwrap().remove("drawings");
            json
        };
        assert_eq!(
            serde_json::from_value::<Document>(legacy).unwrap().drawings,
            DrawingSet::default()
        );
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let (isolated, _) = scene.capture_sheet(&doc.drawings, 0, doc.display.units).unwrap();
        assert_eq!(isolated.model.edges.len(), 1);
        assert!(isolated.model.dimensions.is_empty());
        assert!(doc.model.dimensions.is_empty());
        assert_eq!(
            settings(&sheet, &Preferences::default()).selected(),
            vec![2, 3, 6]
        );
        assert!(
            source(
                &scene,
                &doc.model,
                &DrawingSheet {
                    object: Some(u64::MAX),
                    ..sheet
                },
                doc.display.units,
                None,
            )
            .is_err()
        );
    }

    #[test]
    #[ignore = "Requires a GPU adapter; measures the width of drawing strokes at a board joint"]
    fn wine_rack_drawing_keeps_full_width_at_the_rail_joint() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let ctx = egui::Context::default();
        apply(&ctx);

        let doc =
            project_files::decode(include_bytes!("../../../assets/start/wine-rack.bup")).unwrap();
        let units = doc.display.units;
        let scene = Scene::new(doc.name, doc.display, doc.model);
        let sheet = DrawingSheet {
            views: [false, false, false, true],
            ..Default::default()
        };
        let settings = settings(&sheet, &Preferences::default());
        let set = DrawingSet {
            sheets: vec![sheet],
            ..Default::default()
        };
        let (mut drawing, _) = scene.capture_sheet(&set, 0, units).unwrap();
        drawing.display.drawing_part_indicators = false;
        let points = screenshots::visible_points(&drawing.model);

        // Cross the retained renderer's threshold without changing the visible scene.
        let mut large = drawing.clone();
        for copy in 1..=1024_usize.div_ceil(drawing.model.faces.len()) {
            let hidden = large
                .model
                .paste_entities(&drawing.model, DVec3::X * copy as f64);
            large.model.hidden.extend(hidden);
        }
        assert!(large.model.faces.len() >= 1024);
        for (document, extent) in [
            (drawing.clone(), Some(2048)),
            (drawing.clone(), None),
            (large, Some(2048)),
        ] {
            let mut capture = Capture::drawing(
                &device,
                &queue,
                &ctx,
                document,
                &settings,
                extent,
                None,
                SheetDetails::default(),
            )
            .unwrap();
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let page = capture.poll_sheet(&ctx).unwrap().unwrap();
            let scale =
                page.width() as f32 / settings.pixels()[0] as f32 * settings.dpi as f32 / 96.;
            let view = Rect::from_min_max(
                egui::pos2(16., 36.),
                egui::pos2(
                    page.width() as f32 / scale - 16.,
                    page.height() as f32 / scale - 16.,
                ),
            );
            let camera = screenshots::fitted_camera(
                &points,
                &drawing.camera,
                7,
                [view.width() as u32, view.height() as u32],
            );
            let ink_width = |point| {
                let pixel = (view.min + pv(camera.project(point, dv(view.size())).unwrap()))
                    .to_vec2()
                    * scale;
                let x = pixel.x.floor() as u32;
                let y = pixel.y.floor() as u32;
                (x - 4..=x + 4)
                    .map(|x| {
                        let [r, _, _, a] = page.get_pixel(x, y).0;
                        f32::from(255 - r) * f32::from(a) / (255. * 255.)
                    })
                    .sum::<f32>()
            };
            for z in [0.072, 0.079, 0.086] {
                let joint = ink_width(DVec3::new(0.018, 0.016, z));
                let silhouette = ink_width(DVec3::new(0., 0., z));
                assert!(
                    silhouette > 1.,
                    "reference edge has insufficient ink at {extent:?}"
                );
                assert!(
                    (joint / silhouette - 1.).abs() < 0.12,
                    "rail joint at {z} and {extent:?}: {joint:.2} versus {silhouette:.2} at the silhouette",
                );
                let hidden = ink_width(DVec3::new(0.012, 0.016, z));
                assert!(
                    hidden < 0.1,
                    "rail edge shows through the side panel at {extent:?}: {hidden:.2}"
                );
            }
        }
    }

    #[test]
    #[ignore = "Requires a GPU adapter; samples visible creases in the sheet preview and PDF raster"]
    fn drawing_plateau_edges_are_continuous() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut doc =
            project_files::decode(include_bytes!("../tests/fixtures/hall-bench.bup")).unwrap();
        doc.display.drawing_part_indicators = false;
        let units = doc.display.units;
        let scene = Scene::new(doc.name, doc.display, doc.model);
        let sheet = DrawingSheet::default();
        let settings = settings(&sheet, &Preferences::default());
        let set = DrawingSet { sheets: vec![sheet], ..Default::default() };
        let (drawing, sheet_details) = scene.capture_sheet(&set, 0, units).unwrap();
        assert!(sheet_details.machining.is_empty());
        let points = screenshots::visible_points(&drawing.model);
        let mut entities = renderer::EntityCache::default();
        entities.update(&drawing.model);
        let part_count = sheet_parts(&drawing.model, units, &entities, true).len();
        let (lo, hi) = points.iter().fold((points[0], points[0]), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
        // The top of this bench occupies the full XY bounds. All four edges
        // of its upper rectangle must be visible in an isometric drawing.
        let corners = [
            DVec3::new(lo.x, lo.y, hi.z),
            DVec3::new(hi.x, lo.y, hi.z),
            hi,
            DVec3::new(lo.x, hi.y, hi.z),
        ];
        for extent in [Some(900), Some(2048), None] {
            let (drawing, details) = scene.capture_sheet(&set, 0, units).unwrap();
            let camera = drawing.camera.clone();
            let mut capture = Capture::drawing(
                &device,
                &queue,
                &ctx,
                drawing,
                &settings,
                extent,
                None,
                details,
            )
            .unwrap();
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(Duration::from_secs(30)),
                })
                .unwrap();
            let page = capture.poll_sheet(&ctx).unwrap().unwrap();
            if let Some(extent) = extent {
                assert_eq!(page.width().max(page.height()), extent);
            }
            let scale = page.width() as f32 / settings.pixels()[0] as f32 * settings.dpi as f32 / 96.;
            let logical_page = egui::vec2(page.width() as f32, page.height() as f32) / scale;
            let footer = sheet_details.footer(logical_page, part_count).unwrap();
            let view_height = page.height() - (footer.height * scale).ceil() as u32;
            let ([x, y], [w, h]) =
                sheet_view_tile([page.width(), view_height], settings.landscape, 4, 3);
            let size = egui::vec2(w as f32, h as f32) / scale;
            let view = Rect::from_min_max(
                egui::pos2(16., 36.),
                egui::pos2(size.x - 16., size.y - 16.),
            );
            let camera = screenshots::fitted_camera(
                &points,
                &camera,
                7,
                [view.width() as u32, view.height() as u32],
            );
            let pixel = |p| {
                (view.min + pv(camera.project(p, dv(view.size())).unwrap())).to_vec2() * scale
                    + egui::vec2(x as f32, y as f32)
            };
            let has_ink = |p: egui::Vec2| {
                let x = p.x.floor() as u32;
                let y = p.y.floor() as u32;
                (y - 1..=y + 1).any(|y| (x - 1..=x + 1).any(|x| {
                    let [r, _, _, a] = page.get_pixel(x, y).0;
                    (255 - u16::from(r)) * u16::from(a) / 255 > 38
                }))
            };
            for i in 0..4 {
                let visible = (1..100).filter(|&n| {
                    has_ink(pixel(corners[i].lerp(corners[(i + 1) % 4], n as f64 / 100.)))
                }).count();
                assert!(visible >= 96, "preview extent={extent:?}, edge={i}, visible={visible}/99");
            }
            // The underside of the 25 mm top along the back edge is concealed
            // by the top face. Giving all edges priority over faces would also
            // make this line visible.
            for n in 20..80 {
                let p = corners[2].lerp(corners[3], n as f64 / 100.) - DVec3::Z * 0.025;
                assert!(!has_ink(pixel(p)), "preview extent={extent:?}, rear edge visible at {p:?}");
            }
        }
    }

    #[test]
    #[ignore = "Requires a hardware GPU; checks exploded sheet details in all capture paths"]
    fn exploded_details_render_in_thumbnails_previews_and_pdf() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        assert_ne!(adapter.get_info().device_type, wgpu::DeviceType::Cpu);
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let ctx = egui::Context::default();
        apply(&ctx);
        let doc =
            project_files::decode(include_bytes!("../tests/fixtures/hall-bench.bup")).unwrap();
        let units = doc.display.units;
        let mut scene = Scene::new(doc.name, doc.display, doc.model);
        let sheet = DrawingSheet {
            exploded: true,
            views: [false, false, false, true],
            dimensions: false,
            assembly_sequence: "Glue the end frames.\nJoin the frames with long aprons.".into(),
            ..Default::default()
        };
        let set = DrawingSet { sheets: vec![sheet.clone()], ..Default::default() };
        let settings = settings(&sheet, &Preferences::default());
        for numbered in [true, false] {
            scene.display.drawing_part_indicators = numbered;
            for extent in [Some(320), Some(900), None] {
                let (doc, details) = scene.capture_sheet(&set, 0, units).unwrap();
                let mut capture = if extent == Some(320) {
                    Capture::thumbnail(&device, &queue, &ctx, doc, &settings, None, details)
                } else {
                    Capture::drawing(&device, &queue, &ctx, doc, &settings, extent, None, details)
                }
                .unwrap();
                device
                    .poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(Duration::from_secs(30)),
                    })
                    .unwrap();
                let page = capture.poll_sheet(&ctx).unwrap().unwrap();
                let has_red_ink = page.pixels().any(|&image::Rgba([r, g, b, a])| {
                    a > 64 && r.saturating_sub(g.max(b)) > 60
                });
                assert_eq!(has_red_ink, numbered, "capture extent {extent:?}");
                // The full-width table and title block both draw rules across
                // the page, including directly below the center of the view.
                let bottom = page.height() * 2 / 3;
                let center = page.width() / 2;
                assert!((bottom..page.height()).any(|y| {
                    [center / 2, center, center + center / 2]
                        .into_iter()
                        .all(|x| page.get_pixel(x, y).0[3] > 16)
                }));
            }
        }
    }

    #[test]
    #[ignore = "Requires hardware GPU; renders the project and a part sheet through the print path"]
    fn drawings_gpu_pdf() {
        use eframe::wgpu;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        eprintln!("Drawings GPU: {:?}", adapter.get_info());
        assert_ne!(adapter.get_info().device_type, wgpu::DeviceType::Cpu);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let ctx = egui::Context::default();
        apply(&ctx);
        let bytes = std::env::var_os("BENCHUP_DRAWINGS_QA_PROJECT")
            .map(|path| std::fs::read(path).unwrap())
            .unwrap_or_else(|| include_bytes!("../../../assets/examples/Example.bup").to_vec());
        let mut doc = project_files::decode(&bytes).unwrap();
        doc.drawings.designer = "Léa".into();
        doc.drawings.revision = "B".into();
        let id = doc
            .model
            .objects
            .values()
            .find(|o| {
                !doc.model.is_hidden(o.id)
                    && o.entities.iter().any(|id| doc.model.faces.contains_key(id))
            })
            .unwrap()
            .id;
        doc.drawings.sheets.push(DrawingSheet {
            object: Some(id),
            ..Default::default()
        });
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model);
        let prefs = Preferences {
            units: Some(benchup_core::LengthUnit::Millimeters),
            ..Default::default()
        };
        let mut pages = Vec::new();
        let mut captions = Vec::new();
        for (i, sheet) in doc.drawings.sheets.iter().enumerate() {
            let settings = settings(sheet, &prefs);
            let units = benchup_core::UnitSettings {
                length: benchup_core::LengthUnit::Millimeters,
                ..Default::default()
            };
            let (prepared, details) = scene.capture_sheet(&doc.drawings, i, units).unwrap();
            let mut capture = Capture::drawing(
                &device,
                &queue,
                &ctx,
                prepared,
                &settings,
                None,
                sheet.scale,
                details,
            )
            .unwrap();
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(Duration::from_secs(60)),
                })
                .unwrap();
            let page = capture.poll_sheet(&ctx).unwrap().unwrap();
            assert!(page.pixels().filter(|p| p[3] > 0).count() > 1000);
            pages.push(screenshots::PdfImage::encode(&page, pages.len()).drawing(capture.drawing_ink));
            captions.push(caption(
                sheet,
                &scene.geometry.stock,
                &doc.drawings,
                i + 1,
                doc.drawings.sheets.len(),
                scene.geometry.quantity(sheet),
            ));
        }
        let settings = settings(&doc.drawings.sheets[0], &prefs);
        let page_count = pages.len();
        let pdf = screenshots::pdf_book(
            settings.paper_mm(),
            pages,
            &doc.name,
            tr!("app.main_section.drawings"),
            &captions,
        );
        let raw = String::from_utf8_lossy(&pdf);
        assert_eq!(raw.matches("/Type /Page ").count(), page_count);
        assert_eq!(raw.matches("/Logo Do").count(), page_count);
        if let Some(dir) = std::env::var_os("BENCHUP_PDF_QA_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("drawings.pdf"), pdf).unwrap();
        }
    }
}
