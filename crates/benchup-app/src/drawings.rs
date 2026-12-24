//! Project-owned assembly and part sheets. Preview and print use the same
//! offscreen GPU scene, orthographic cameras and physical paper composition.
use super::*;

pub(super) const SEARCH_ID: &str = "drawings/search";
use crate::{
    cutting_plan::{CuttingPlan, piece_mark},
    project_files,
    screenshots::{self, Format, Paper, Settings},
};
use benchup_core::{DrawingMachining, DrawingSet, DrawingSheet, connections::ConnectionOperation};
use eframe::wgpu;
use screenshot_dialog::Capture;
use sidebar::{DockSection, InspectorSide, SectionContents};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

#[path = "drawing_machining.rs"]
mod machining;
use machining::MachiningNotes;
#[path = "drawing_part_groups.rs"]
mod part_groups;
use part_groups::PartGroups;

// Screenshot view indices in DrawingSheet field order (views, then additional_views).
const VIEWS: [usize; 7] = [1, 2, 5, 7, 3, 4, 6];
const MIN_PREVIEW_ZOOM: f32 = 50.;
const MAX_PREVIEW_ZOOM: f32 = 300.;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    sheet_filter: String,
    paper: Paper,
    landscape: bool,
    current: usize,
    zoom: f32,
    // Offset from the canvas center, as a fraction of the zoomed paper size.
    pan: Vec2,
    filter: String,
    units: Option<benchup_core::LengthUnit>,
    fraction: benchup_core::LengthFormat,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            sheet_filter: String::new(),
            paper: Paper::A3,
            landscape: true,
            current: 0,
            zoom: 100.,
            pan: Vec2::ZERO,
            filter: String::new(),
            units: None,
            fraction: Default::default(),
        }
    }
}

impl Preferences {
    fn zoom_at(&mut self, anchor: Vec2, fit: Vec2, scroll: f32) {
        let old = self.zoom;
        self.zoom = (old * (scroll * 0.003).exp()).clamp(MIN_PREVIEW_ZOOM, MAX_PREVIEW_ZOOM);
        if self.zoom != old && fit.min_elem() > 0. {
            // Keep the same point on the sheet under the cursor.
            self.pan += anchor / fit * (100. / self.zoom - 100. / old);
        }
    }

    fn paper_rect(&mut self, canvas: Rect, fit: Vec2, drag: Vec2) -> Rect {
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
}
impl DockSection for Section {
    type Visibility = ();
    const SECTIONS: &'static [Self] = &[Self::Sheets, Self::Views, Self::Set, Self::TitleBlock];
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
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Sheets => tr!("cutting_view.sheets"),
            Self::Views => tr!("drawings.this_sheet"),
            Self::TitleBlock => tr!("drawings.title_block"),
            Self::Set => tr!("drawings.set"),
        }
    }
    fn default_open(self) -> bool {
        true
    }
    fn compact(self) -> bool {
        true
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

#[derive(PartialEq)]
struct PreviewKey {
    revision: u64,
    sheet: DrawingSheet,
    settings: Settings,
    display: benchup_core::DisplaySettings,
    name: String,
    language: benchup_core::i18n::Language,
    units: benchup_core::UnitSettings,
    sheet_info: Option<DrawingSheetInfo>,
}

#[derive(Default)]
struct SheetThumbnails {
    stamp: Option<(
        u64,
        benchup_core::DisplaySettings,
        Settings,
        benchup_core::UnitSettings,
        DrawingSet,
        benchup_core::i18n::Language,
    )>,
    pages: BTreeMap<usize, Option<egui::TextureHandle>>,
    pending: Option<(usize, Capture)>,
}

impl SheetThumbnails {
    fn update(
        &mut self,
        ctx: &egui::Context,
        scene: &Scene,
        set: &DrawingSet,
        prefs: &Preferences,
        units: benchup_core::UnitSettings,
        revision: u64,
        visible: &[usize],
        gpu: Option<&(wgpu::Device, wgpu::Queue)>,
    ) {
        let base = settings(&DrawingSheet::default(), prefs);
        let language = benchup_core::i18n::current_language();
        if !self.stamp.as_ref().is_some_and(|(r, d, s, u, p, l)| {
            *r == revision
                && d == &scene.display
                && s == &base
                && *u == units
                && p == set
                && *l == language
        }) {
            self.pages.clear();
            self.pending = None;
            self.stamp = Some((
                revision,
                scene.display.clone(),
                base,
                units,
                set.clone(),
                language,
            ));
        }
        let Some((device, queue)) = gpu else { return };
        self.pages.retain(|i, _| visible.contains(i));
        if let Some((index, capture)) = &mut self.pending {
            match capture.poll_sheet(ctx) {
                Ok(None) => {
                    ctx.request_repaint_after(Duration::from_millis(16));
                    return;
                }
                result => {
                    let texture = result.ok().flatten().map(|im| {
                        ctx.load_texture(
                            "sheet-thumbnail",
                            egui::ColorImage::from_rgba_unmultiplied(
                                [im.width() as usize, im.height() as usize],
                                im.as_raw(),
                            ),
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    self.pages.insert(*index, texture);
                    self.pending = None;
                    ctx.request_repaint();
                }
            }
        }
        if let Some(&i) = visible.iter().find(|i| !self.pages.contains_key(i)) {
            let Some(sheet) = set.sheets.get(i) else { return };
            if !sheet.has_views() {
                self.pages.insert(i, None);
                ctx.request_repaint();
                return;
            }
            let job = scene.capture_sheet(set, i, units).and_then(|(doc, details)| {
                Capture::thumbnail(
                    device,
                    queue,
                    ctx,
                    doc,
                    &settings(sheet, prefs),
                    sheet.scale,
                    details,
                )
            });
            match job {
                Ok(capture) => self.pending = Some((i, capture)),
                Err(_) => {
                    self.pages.insert(i, None);
                }
            }
            ctx.request_repaint();
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub preferences: Preferences,
    thumbnails: SheetThumbnails,
    geometry: Option<(u64, benchup_core::i18n::Language, Arc<SheetGeometry>)>,
    key: Option<PreviewKey>,
    preview: Option<egui::TextureHandle>,
    capture: Option<Capture>,
    requested_extent: u32,
    refinement: Option<(u32, f64)>,
    error: Option<String>,
    export: Option<Export>,
}
impl State {
    pub(super) fn export_progress(&self) -> Option<(usize, usize)> {
        self.export
            .as_ref()
            .map(|job| (job.pages.len() + 1, job.set.sheets.len()))
    }
    pub(super) fn reset_document(&mut self) {
        self.thumbnails = Default::default();
        self.geometry = None;
        self.clear_preview();
    }
    fn clear_preview(&mut self) {
        self.key = None;
        self.preview = None;
        self.capture = None;
        self.requested_extent = 0;
        self.refinement = None;
        self.error = None;
    }

    fn request_preview(&mut self, ctx: &egui::Context, extent: u32) -> bool {
        if extent <= self.requested_extent {
            self.refinement = None;
            return false;
        }
        if self.requested_extent != 0 {
            // Coalesce scroll and resize events while the current sheet stays visible.
            let now = ctx.input(|i| i.time);
            let refinement = self.refinement.get_or_insert((extent, now + 0.15));
            if refinement.0 != extent {
                *refinement = (extent, now + 0.15);
            }
            if now < refinement.1 {
                ctx.request_repaint_after(Duration::from_secs_f64(refinement.1 - now));
                return false;
            }
        }
        if self.capture.is_some() {
            return false;
        }
        self.requested_extent = extent;
        self.refinement = None;
        true
    }
}

fn preview_extent(paper: Vec2, pixels_per_point: f32, texture_limit: u32) -> u32 {
    const MAX_EXTENT: u32 = 4096;
    let pixels = (paper.max_elem() * pixels_per_point).ceil() as u32;
    // Round up in steps to reuse a preview across nearby zoom levels. Bound
    // the full-sheet texture and the readback used by the shared compositor.
    let extent = if pixels <= 900 {
        900
    } else {
        pixels.min(MAX_EXTENT).div_ceil(512) * 512
    };
    extent.min(texture_limit)
}

fn title<'a>(sheet: &'a DrawingSheet, model: &'a Model) -> &'a str {
    if !sheet.title.trim().is_empty() {
        return sheet.title.trim();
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
fn settings(sheet: &DrawingSheet, prefs: &Preferences) -> Settings {
    let mut views = [false; 8];
    let enabled = sheet.views.into_iter().chain(sheet.additional_views);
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
    if let Some(scale) = sheet.scale {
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
    let [cols, rows] = match (count, landscape) {
        (0..=1, _) => [1, 1],
        (2, _) => [2, 1],
        (3..=4, _) => [2, 2],
        (_, true) => [4, 2],
        (_, false) => [2, 4],
    };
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

struct Sections<'a> {
    visible: Vec<usize>,
    thumbnails: &'a SheetThumbnails,
    doc: &'a mut Document,
    geometry: &'a SheetGeometry,
    prefs: &'a mut Preferences,
    cut_layout: crate::cutting_layout::Settings,
    export: bool,
    gpu: bool,
}
impl SectionContents<Section> for Sections<'_> {
    fn sidebar_list(&self, section: Section) -> Option<sidebar::SidebarList<Self>> {
        (section == Section::Sheets).then(|| sidebar::SidebarList::new(
            section, self.doc.drawings.sheets.len(), |host: &mut Self| sidebar::ListSearch::new(
                SEARCH_ID, tr!("drawings.search"), &mut host.prefs.sheet_filter,
            ),
        ))
    }

    fn has_footer(&self, _side: InspectorSide) -> bool {
        true
    }

    fn section_footer(&mut self, ui: &mut egui::Ui, side: InspectorSide) {
        let model = &self.doc.model;
        let set = &mut self.doc.drawings;
        match side {
            InspectorSide::Left => {
                egui::containers::menu::MenuButton::from_button(
                    egui::Button::new(tr!("drawings.add")).min_size(egui::vec2(
                        ui.available_width(),
                        ui.spacing().interact_size.y,
                    )),
                )
                .config(
                    egui::containers::menu::MenuConfig::new()
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
                )
                .ui(ui, |ui| {
                    let has_assembly = set
                        .sheets
                        .iter()
                        .any(|sheet| !sheet.exploded && sheet.object.is_none());
                    let can_add_exploded = model.objects.len() >= 2
                        && !set.sheets.iter().any(|sheet| sheet.exploded);
                    let exploded_sheet = || DrawingSheet {
                        exploded: true,
                        views: [false, false, false, true],
                        dimensions: false,
                        ..Default::default()
                    };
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
                    if model.objects.is_empty() {
                        ui.label(tr!("drawings.no_parts"));
                    }
                    ui.separator();
                    let groups = self.geometry.part_groups();
                    let existing = part_sheet_representatives(set, groups);
                    let marks = self.geometry.cut_list_marks(self.cut_layout);
                    let part_title = |representative, name: &str| {
                        marks
                            .get(&representative)
                            .map(|mark| marked_part_name(mark, name))
                    };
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
                                    set.sheets.push(DrawingSheet {
                                        title: title.unwrap_or_default(),
                                        object: Some(obj.id),
                                        ..Default::default()
                                    });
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
                    let mut missing_parts = model
                        .objects
                        .values()
                        .filter(|obj| !model.is_hidden(obj.id))
                        .map(|obj| (groups.representative(obj.id), obj))
                        .filter(|(representative, _)| !existing.contains(representative))
                        .peekable();
                    ui.separator();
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
                                .map(|(representative, obj)| DrawingSheet {
                                    title: part_title(representative, &obj.name).unwrap_or_default(),
                                    object: Some(obj.id),
                                    ..Default::default()
                                }),
                        );
                        self.prefs.current = set.sheets.len() - 1;
                        ui.close();
                    }
                });
            }
            InspectorSide::Right => {
                let mut included = set.sheets.iter().filter(|s| s.included).peekable();
                let valid = included.peek().is_some()
                    && included.all(|s| {
                        s.has_views()
                            && s.object.is_none_or(|id| model.objects.contains_key(&id))
                    });
                self.export |= workshop_controls::export_pdf_button(ui, self.gpu && valid).clicked();
            }
        }
    }

    fn section_count(&self, section: Section) -> Option<usize> {
        (section == Section::Set)
            .then_some(self.doc.drawings.sheets.len())
    }
    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, _: bool) {
        workshop_controls::controls(ui);
        let model = &self.doc.model;
        let set = &mut self.doc.drawings;
        match section {
            Section::Sheets => {
                let mut remove = None;
                let query = self.prefs.sheet_filter.trim().to_lowercase();
                for (i, sheet) in set.sheets.iter_mut().enumerate() {
                    if !query.is_empty() && !title(sheet, model).to_lowercase().contains(&query) {
                        continue;
                    }
                    let selected = i == self.prefs.current;
                    let colors = Palette::for_ui(ui);
                    egui::Frame::new()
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
                                if let Some(Some(tex)) = self.thumbnails.pages.get(&i) {
                                    ui.painter().image(
                                        tex.id(),
                                        r.shrink(4.),
                                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                                        Color32::WHITE,
                                    );
                                }
                                ui.painter().rect_stroke(
                                    r,
                                    3,
                                    Stroke::new(
                                        1.,
                                        if selected {
                                            colors.accent
                                        } else {
                                            colors.border
                                        },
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
                }
                if let Some(index) = remove {
                    set.sheets.remove(index);
                    if index < self.prefs.current {
                        self.prefs.current -= 1;
                    }
                    self.prefs.current = self.prefs.current.min(set.sheets.len().saturating_sub(1));
                }
            }
            Section::Views => {
                if let Some(sheet) = set.sheets.get_mut(self.prefs.current) {
                    let hint = if sheet.exploded {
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
                    }
                    ui.label(RichText::new(tr!("screenshot_dialog.views")).weak());
                    use crate::inspector_table::{Column, InspectorTable};
                    let mut table =
                        InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]);
                    let labels = screenshots::view_labels();
                    let mut views = VIEWS
                        .into_iter()
                        .zip(sheet.views.iter_mut().chain(&mut sheet.additional_views));
                    for row in 0..VIEWS.len().div_ceil(2) {
                        table.row(ui, ("projection", row), |_, ui| {
                            if let Some((view, enabled)) = views.next() {
                                ui.control_checkbox(enabled, labels[view]);
                            }
                        });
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
                        ui.menu_button(label, |ui| {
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
                        .response
                        .accessible_name(tr!("tools.scale"));
                    });
                    if !sheet.exploded {
                        ui.control_checkbox(&mut sheet.dimensions, tr!("sidebar.dimensions"));
                    }
                    ui.control_checkbox(&mut sheet.back_edges, tr!("sidebar.back_edges"));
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
            }
            Section::Set => {
                ui.control_checkbox(
                    &mut self.doc.display.drawing_part_indicators,
                    tr!("drawings.part_indicators"),
                );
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
                    ui.menu_button(label, |ui| {
                        for p in [Paper::A5, Paper::Legal] {
                            if ui
                                .selectable_value(&mut self.prefs.paper, p, p.label())
                                .clicked()
                            {
                                ui.close();
                            }
                        }
                    })
                    .response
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

fn drawing_units(doc: &Document, prefs: &Preferences) -> benchup_core::UnitSettings {
    let mut units = doc.display.units;
    if let Some(unit) = prefs.units {
        units.length = unit;
        units.length_format = prefs.fraction;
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
    display: benchup_core::DisplaySettings,
    geometry: Arc<SheetGeometry>,
}

struct SheetGeometry {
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
        Self { name, display, geometry: Arc::new(SheetGeometry::new(Arc::new(model))) }
    }

    fn capture_sheet(
        &self,
        set: &DrawingSet,
        index: usize,
        units: benchup_core::UnitSettings,
    ) -> Result<(Document, SheetDetails), String> {
        let sheet = &set.sheets[index];
        let (model, errors) = self.geometry.model_for(sheet);
        let document = source(self, model, sheet, units)?;
        let machining = MachiningNotes::for_sheet(&self.geometry.stock, &document.model, sheet, units, errors);
        let details = SheetDetails {
            sheet_info: Some(DrawingSheetInfo::for_sheet(set, index, &self.geometry.stock)),
            machining,
            quantity: self.geometry.quantity(sheet),
        };
        Ok((document, details))
    }
}

fn source(
    doc: &Scene,
    model: &Model,
    sheet: &DrawingSheet,
    units: benchup_core::UnitSettings,
) -> Result<Document, String> {
    let mut model = if sheet.exploded {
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
    dimensions: String,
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
pub(super) fn sheet_parts(
    model: &Model,
    units: benchup_core::UnitSettings,
    entities: &renderer::EntityCache,
    inline_units: bool,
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
        let dimensions = model
            .joinery_frame(id)
            .ok()
            .and_then(|frame| frame.bounds(model, id))
            .map(|(lo, hi)| {
                let mut dims = (hi - lo).to_array();
                dims.sort_by(|a, b| b.total_cmp(a));
                dims.map(|v| {
                    let value = units.format_length(v);
                    if show_symbols {
                        value
                    } else {
                        value.strip_suffix(suffix.as_str()).unwrap_or(&value).to_owned()
                    }
                })
                .join(" × ")
            })
            .unwrap_or_default();
        let material = model
            .object_stock_material(object)
            .map_or_else(String::new, |m| m.name.clone());
        let (quantity, members) = rows
            .entry((object.name.clone(), dimensions, material))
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

pub(super) fn paint_parts(
    ui: &egui::Ui,
    rect: Rect,
    parts: &[SheetPart],
    numbered: bool,
) -> usize {
    let ink = Color32::from_rgb(41, 46, 48);
    let left = rect.left() + 16.;
    let right = rect.right() - 16.;
    let width = right - left;
    let mut y = rect.top();
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.text(
        egui::pos2(left, y),
        Align2::LEFT_TOP,
        tr!("drawings.parts_schedule").to_uppercase(),
        FontId::proportional(13.),
        ink,
    );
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
    let row = |y: f32, values: [&str; 5]| {
        p.hline(left..=right, y, Stroke::new(0.7, Color32::GRAY));
        for (column, value) in columns[first..].windows(2).zip(&values[first..]) {
            let cell = Rect::from_min_max(
                egui::pos2(left + column[0], y),
                egui::pos2(left + column[1] - 3., y + PARTS_ROW),
            );
            p.with_clip_rect(cell.intersect(p.clip_rect())).text(
                cell.left_center() + egui::vec2(3., 0.),
                Align2::LEFT_CENTER,
                *value,
                font.clone(),
                ink,
            );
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
    p.hline(left..=right, y, Stroke::new(0.7, Color32::GRAY));
    if limit < parts.len() {
        p.text(
            egui::pos2(left, y + 3.),
            Align2::LEFT_TOP,
            format!("+{}", parts.len() - limit),
            FontId::proportional(11.),
            ink,
        );
    }
    limit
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
    pub(super) listed: usize,
}

impl SheetDetails {
    pub(super) fn footer(&self, size: Vec2, part_count: usize) -> Option<SheetFooter> {
        let info = self.sheet_info.as_ref()?;
        const GAP: f32 = 12.;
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
        let budget = (size.y - DrawingSheetInfo::TITLE_BAND_HEIGHT).max(0.) * 0.5;
        let notes_limit = budget - parts_height.min(budget * 0.45);
        let notes_height = notes_height.min(notes_limit);
        let parts_height = parts_height.min(budget - notes_height);
        let parts = (part_count > 0).then(|| {
            Rect::from_min_max(egui::pos2(0., GAP), egui::pos2(size.x, parts_height))
        });
        let notes = (notes_height > 0.).then(|| {
            let inset = if info.exploded { 16. } else { 0. };
            Rect::from_min_max(
                egui::pos2(inset, parts_height + GAP),
                egui::pos2(size.x - inset, parts_height + notes_height),
            )
        });
        let height = parts_height + notes_height + DrawingSheetInfo::TITLE_BAND_HEIGHT;
        Some(SheetFooter {
            height,
            parts,
            notes,
            title: DrawingSheetInfo::title_rect(egui::vec2(size.x, height)),
            listed: parts.map_or(0, |rect| listed_parts(rect, part_count)),
        })
    }

    pub(super) fn paint_footer(
        &self,
        ui: &egui::Ui,
        footer: &SheetFooter,
        parts: &[SheetPart],
        numbered: bool,
        project: &str,
        units: benchup_core::UnitSettings,
        denominator: Option<u16>,
    ) {
        let Some(info) = &self.sheet_info else { return };
        if let Some(rect) = footer.parts {
            paint_parts(ui, rect, parts, numbered);
        }
        if let Some(rect) = footer.notes {
            if info.exploded {
                info.paint_sequence(ui, rect);
            } else {
                self.machining.paint(ui, rect);
            }
        }
        info.paint_title_block(ui, footer.title, project, units, denominator);
    }
}

impl DrawingSheetInfo {
    fn steps(&self) -> impl Iterator<Item = &str> {
        self.sequence.lines().map(str::trim).filter(|line| !line.is_empty())
    }

    fn paint_sequence(&self, ui: &egui::Ui, rect: Rect) {
        if self.steps().next().is_none() {
            return;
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
                break;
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
        let scale = sheet_scale(denominator);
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
    // A fixed print scale can deliberately crop a large part. Never dimension
    // cropped endpoints as though they were the full part.
    if !bounds.is_finite() || !scene.expand(1.).contains_rect(bounds) {
        return Vec::new();
    }
    let span = hi - lo;
    let ink = Color32::from_rgb(52, 68, 59);
    let stroke = Stroke::new(1.1, ink);
    let extension = Stroke::new(0.7, Color32::GRAY);
    let font = FontId::proportional(15.);
    let painter = ui.painter();
    let tick = egui::vec2(3., -3.);
    let mut labels = Vec::with_capacity(2);
    let width = span.dot(camera.right().abs());
    if width > 1e-7 {
        let y = bounds.bottom() + 15.;
        painter.hline(bounds.x_range(), y, stroke);
        for x in [bounds.left(), bounds.right()] {
            painter.vline(x, bounds.bottom() + 3. ..=y + 4., extension);
            let p = egui::pos2(x, y);
            painter.line_segment([p - tick, p + tick], stroke);
        }
        labels.push(painter.text(
            egui::pos2(bounds.center().x, y + 3.),
            Align2::CENTER_TOP,
            units.format_length(width),
            font.clone(),
            ink,
        ));
    }
    let height = span.dot(camera.up().abs());
    if height > 1e-7 {
        let x = bounds.right() + 15.;
        painter.vline(x, bounds.y_range(), stroke);
        for y in [bounds.top(), bounds.bottom()] {
            painter.hline(bounds.right() + 3. ..=x + 4., y, extension);
            let p = egui::pos2(x, y);
            painter.line_segment([p - tick, p + tick], stroke);
        }
        labels.push(painter.text(
            egui::pos2(x + 5., bounds.center().y),
            Align2::LEFT_CENTER,
            units.format_length(height),
            font,
            ink,
        ));
    }
    labels
}

fn preview_controls(ui: &mut egui::Ui, doc: &Document, prefs: &mut Preferences) {
    let stacked = ui.available_width() < 450.;
    egui::Panel::top("drawings_preview_controls")
        .exact_size(if stacked { 100. } else { 58. })
        .show_separator_line(true)
        .frame(
            egui::Frame::new()
                .fill(Palette::sidebar_fill(ui))
                .inner_margin(egui::Margin::symmetric(12, 10)),
        )
        .show(ui, |ui| {
            workshop_controls::controls(ui);
            ui.spacing_mut().interact_size.y = 32.;
            let width = ui.available_width();
            let navigation_width = (if stacked { width } else { width - 254. }).min(270.);
            let navigation = |ui: &mut egui::Ui, prefs: &mut Preferences| {
                ui.allocate_ui_with_layout(
                    egui::vec2(navigation_width, 32.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| sheet_navigation(ui, doc, &mut prefs.current),
                );
            };
            let zoom = |ui: &mut egui::Ui, prefs: &mut Preferences| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    preview_zoom_controls(ui, prefs);
                });
            };
            if stacked {
                navigation(ui, prefs);
                ui.add_space(4.);
                ui.horizontal(|ui| zoom(ui, prefs));
            } else {
                ui.horizontal(|ui| {
                    navigation(ui, prefs);
                    zoom(ui, prefs);
                });
            }
        });
}

fn sheet_navigation(ui: &mut egui::Ui, doc: &Document, current: &mut usize) {
    let sheets = &doc.drawings.sheets;
    let index = *current;
    let count = sheets.len();
    let current_title = title(&sheets[index], &doc.model);
    let label = tr!(
        "drawings.sheet_position",
        current = index + 1,
        total = count,
        title = current_title
    );
    let selector_width = (ui.available_width() - 74.).max(40.);
    crate::theme::segment_group_sized(ui, 2, 32., egui::vec2(7., 3.), |ui| {
        if ui
            .add_enabled(
                index > 0,
                egui::Button::new("‹").min_size(egui::vec2(30., 32.)),
            )
            .accessible_name(tr!("drawings.previous"))
            .on_hover_text(tr!("drawings.previous"))
            .clicked()
        {
            *current = index - 1;
        }
        ui.allocate_ui_with_layout(
            egui::vec2(selector_width, 32.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                crate::theme::borderless_select_box("drawings_sheet_picker")
                    .width(selector_width)
                    .truncate()
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for (i, sheet) in sheets.iter().enumerate() {
                            ui.selectable_value(
                                current,
                                i,
                                format!("{} · {}", i + 1, title(sheet, &doc.model)),
                            );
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
                egui::Button::new("›").min_size(egui::vec2(30., 32.)),
            )
            .accessible_name(tr!("drawings.next"))
            .on_hover_text(tr!("drawings.next"))
            .clicked()
        {
            *current = index + 1;
        }
    });
}

fn preview_zoom_controls(ui: &mut egui::Ui, prefs: &mut Preferences) {
    let color = Palette::for_ui(ui).ink;
    if ui
        .add(
            icons::labeled_button("fit", tr!("drawings.fit_page"), color)
                .min_size(egui::vec2(0., 36.))
                .selected(prefs.zoom == 100. && prefs.pan == Vec2::ZERO),
        )
        .clicked()
    {
        prefs.zoom = 100.;
        prefs.pan = Vec2::ZERO;
    }
    ui.allocate_ui_with_layout(
        egui::vec2(142., 38.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            crate::theme::segment_group_sized(ui, 2, 32., egui::vec2(7., 3.), |ui| {
                let button_size = egui::vec2(30., 32.);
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
        let mut widths = [self.left_inspector_width, self.inspector_width];
        let mut sections = Sections {
            visible: Vec::new(),
            thumbnails: &self.drawings.thumbnails,
            doc: &mut self.doc,
            geometry: &geometry,
            prefs: &mut self.drawings.preferences,
            cut_layout: self.project.cutting_plan_layout,
            export: false,
            gpu: self.screenshot_gpu.is_some(),
        };
        self.drawings_sidebar
            .show_stage_sidebars(ui, &mut widths, 340., &mut sections);
        let visible = sections.visible;
        let export = sections.export;
        [self.left_inspector_width, self.inspector_width] = widths;
        if self.doc.drawings != before {
            self.changed_without_geometry(&ctx);
        }
        if self.doc.drawings.sheets.is_empty() {
            self.drawings.clear_preview();
            self.drawings.thumbnails = SheetThumbnails::default();
            egui::CentralPanel::default().show(ui, |ui| {
                ui.centered_and_justified(|ui| ui.weak(tr!("drawings.no_sheets")));
            });
            return;
        }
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
            geometry,
            display: self.doc.display.clone(),
        };
        self.drawings.thumbnails.update(
            &ctx,
            &scene,
            &self.doc.drawings,
            &self.drawings.preferences,
            drawing_units(&self.doc, &self.drawings.preferences),
            revision,
            &visible,
            self.screenshot_gpu.as_ref(),
        );
        if export {
            self.start_drawing_export(&ctx, scene.clone());
        }
        let prefs = &self.drawings.preferences;
        let index = prefs.current;
        let sheet = &self.doc.drawings.sheets[index];
        let settings = settings(sheet, prefs);
        let units = drawing_units(&self.doc, prefs);
        let sheet_info = Some(DrawingSheetInfo::for_sheet(&self.doc.drawings, index, &scene.geometry.stock));
        let key = PreviewKey {
            revision,
            settings: settings.clone(),
            sheet: DrawingSheet {
                included: true,
                ..sheet.clone()
            },
            display: self.doc.display.clone(),
            name: self.doc.name.clone(),
            language,
            units,
            sheet_info,
        };
        if self.drawings.key.as_ref() != Some(&key) {
            self.drawings.clear_preview();
            self.drawings.key = Some(key);
        }
        if let Some(capture) = &mut self.drawings.capture {
            match capture.poll_sheet(&ctx) {
                Ok(Some(page)) => {
                    self.drawings.preview = Some(ctx.load_texture(
                        "drawing_sheet",
                        egui::ColorImage::from_rgba_unmultiplied(
                            [page.width() as usize, page.height() as usize],
                            page.as_raw(),
                        ),
                        egui::TextureOptions::LINEAR,
                    ));
                    self.drawings.capture = None;
                }
                Ok(None) => ctx.request_repaint_after(Duration::from_millis(16)),
                Err(e) => {
                    if self.drawings.preview.is_none() {
                        self.drawings.error = Some(e);
                    }
                    self.drawings.capture = None;
                }
            }
        }
        let colors = Palette::for_ui(ui);
        let desk = if ui.visuals().dark_mode {
            colors.canvas
        } else {
            Color32::from_rgb(232, 229, 224)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(desk).inner_margin(0))
            .show(ui, |ui| {
                workshop_controls::controls(ui);
                if let Some(error) = &self.drawings.error {
                    ui.label(error);
                }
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
                let (canvas, response) = ui.allocate_exact_size(ui.available_size(), Sense::drag());
                let fit = screenshot_dialog::preview_paper_rect(canvas, &settings);
                let prefs = &mut self.drawings.preferences;
                if response.hovered() && let Some(cursor) = response.hover_pos() {
                    let scroll = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y);
                    let speed = self.general_settings.mouse_zoom_speed() as f32;
                    prefs.zoom_at(cursor - canvas.center(), fit.size(), scroll * speed);
                }
                let dragging = response.dragged_by(egui::PointerButton::Primary);
                let delta = if dragging {
                    response.drag_delta()
                } else {
                    Vec2::ZERO
                };
                response.on_hover_cursor(if dragging {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                });
                let paper = prefs.paper_rect(canvas, fit.size(), delta);
                if settings.views.contains(&true) {
                    let gpu = self.screenshot_gpu.as_ref();
                    let ui_limit = ctx.input(|i| i.max_texture_side) as u32;
                    let texture_limit = gpu.map_or(ui_limit, |(device, _)| {
                        ui_limit.min(device.limits().max_texture_dimension_2d)
                    });
                    let extent = preview_extent(paper.size(), ctx.pixels_per_point(), texture_limit);
                    if self.drawings.request_preview(&ctx, extent) {
                        let result = (|| {
                            let (device, queue) = gpu.ok_or(tr!(
                                "screenshot_dialog.a_compatible_gpu_renderer_is_required_for_screenshots"
                            ))?;
                            let (document, details) = scene.capture_sheet(
                                &self.doc.drawings,
                                index,
                                units,
                            )?;
                            Capture::drawing(
                                device,
                                queue,
                                &ctx,
                                document,
                                &settings,
                                Some(extent),
                                sheet.scale,
                                details,
                            )
                        })();
                        match result {
                            Ok(capture) => {
                                self.drawings.capture = Some(capture);
                                self.drawings.error = None;
                            }
                            Err(e) if self.drawings.preview.is_none() => {
                                self.drawings.error = Some(e);
                            }
                            Err(_) => {}
                        }
                        ctx.request_repaint();
                    }
                }
                screenshot_dialog::paint_paper(
                    ui,
                    canvas,
                    paper,
                    &settings,
                    self.drawings.preview.as_ref(),
                    self.drawings.capture.is_some(),
                    false,
                    &self.doc.name,
                    tr!("app.main_section.drawings"),
                    &footer,
                );
            });
    }
}

struct Export {
    scene: Scene,
    units: benchup_core::UnitSettings,
    set: DrawingSet,
    pages: Vec<screenshots::PdfImage>,
    captions: Vec<String>,
    capture: Option<Capture>,
    prefs: Preferences,
    sender: std::sync::mpsc::Sender<Result<project_files::Outcome, String>>,
}

impl BenchUpApp {
    fn start_drawing_export(&mut self, ctx: &egui::Context, scene: Scene) {
        if self.project.blocked() {
            return;
        }
        let mut set = self.doc.drawings.clone();
        set.sheets.retain(|sheet| sheet.included);
        if set.sheets.is_empty() {
            return;
        }
        let prefs = self.drawings.preferences.clone();
        let captions = set.sheets
            .iter()
            .enumerate()
            .map(|(i, sheet)| {
                if sheet.exploded {
                    String::new()
                } else {
                    caption(sheet, &self.doc.model, &set, i + 1, set.sheets.len(), scene.geometry.quantity(sheet))
                }
            })
            .collect();
        let (sender, receiver) = std::sync::mpsc::channel();
        self.project.operation = projects::Operation::DrawingsPdf;
        self.project.pending = Some(receiver);
        self.drawings.export = Some(Export {
            scene,
            units: drawing_units(&self.doc, &prefs),
            set,
            pages: Vec::new(),
            captions,
            capture: None,
            prefs,
            sender,
        });
        ctx.request_repaint();
    }
    pub(super) fn poll_drawing_export(&mut self, ctx: &egui::Context) {
        let Some(mut job) = self.drawings.export.take() else {
            return;
        };
        let index = job.pages.len();
        let sheet = &job.set.sheets[index];
        let settings = settings(sheet, &job.prefs);
        let result = (|| {
            if job.capture.is_none() {
                let (device, queue) = self.screenshot_gpu.as_ref().ok_or(tr!(
                    "screenshot_dialog.a_compatible_gpu_renderer_is_required_for_screenshots"
                ))?;
                let (document, details) = job.scene.capture_sheet(&job.set, index, job.units)?;
                job.capture = Some(Capture::drawing(
                    device,
                    queue,
                    ctx,
                    document,
                    &settings,
                    None,
                    sheet.scale,
                    details,
                )?);
            }
            job.capture.as_mut().unwrap().poll_sheet(ctx)
        })();
        match result {
            Err(error) => {
                let _ = job.sender.send(Err(error));
                return;
            }
            Ok(Some(page)) => {
                job.pages
                    .push(screenshots::PdfImage::encode(&page, job.pages.len()));
                job.capture = None;
            }
            Ok(None) => {}
        }
        if job.pages.len() < job.set.sheets.len() {
            self.drawings.export = Some(job);
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            let name = job.scene.name;
            #[cfg(target_arch = "wasm32")]
            let font_text = std::iter::once(name.as_str())
                .chain(job.captions.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("\n");
            #[cfg(target_arch = "wasm32")]
            let chinese = benchup_core::i18n::is_chinese();
            let finish = move || {
                let report = tr!("app.main_section.drawings");
                let bytes = screenshots::pdf_book(
                    settings.paper_mm(),
                    job.pages,
                    &name,
                    report,
                    &job.captions,
                );
                #[cfg(not(target_arch = "wasm32"))]
                {
                    project_files::save_named_pdf(
                        report,
                        &tr!("project_files.report_name", name = name, suffix = report),
                        &bytes,
                    )
                }
                #[cfg(target_arch = "wasm32")]
                {
                    project_files::download_pdf(
                        &tr!("project_files.report_name", name = name, suffix = report),
                        &bytes,
                    )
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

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
    fn drawing_preview_resolution_tracks_zoom_and_display_density() {
        let fit = egui::vec2(800., 566.);
        assert_eq!(preview_extent(fit, 1., 8192), 900);
        assert_eq!(preview_extent(fit * 2., 1., 8192), 2048);
        assert_eq!(preview_extent(fit, 2., 8192), 2048);
        assert_eq!(preview_extent(fit * 3., 2., 8192), 4096);
        assert_eq!(preview_extent(fit * 3., 2., 2048), 2048);
    }

    #[test]
    fn drawings_canvas_anchors_zoom_and_restores_framing() {
        let mut prefs: Preferences = serde_json::from_str(r#"{"zoom":125}"#).unwrap();
        let canvas = Rect::from_min_size(Pos2::ZERO, egui::vec2(640., 480.));
        let fit = egui::vec2(608., 430.);
        let cursor = egui::pos2(470., 200.);
        let initial = prefs.paper_rect(canvas, fit, egui::vec2(15., -30.));
        let point = (cursor - initial.min) / initial.size();
        prefs.zoom_at(cursor - canvas.center(), fit, 80.);
        let zoomed = prefs.paper_rect(canvas, fit, Vec2::ZERO);
        assert!(zoomed.width() > initial.width());
        assert!((zoomed.min + point * zoomed.size()).distance(cursor) < 0.001);
        prefs.zoom_at(cursor - canvas.center(), fit, -80.);
        let restored = prefs.paper_rect(canvas, fit, Vec2::ZERO);
        assert!(initial.min.distance(restored.min) < 0.001);
        let delta = egui::vec2(40., -25.);
        let dragged = prefs.paper_rect(canvas, fit, delta);
        assert!(dragged.min.distance(restored.min + delta) < 0.001);
        assert_eq!(prefs, serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap());
        let extreme = prefs.paper_rect(canvas, fit, Vec2::splat(10000.));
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
            checkpoint["metadata"]["drawings"]["sheets"][1],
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
        let (isolated, _) = scene.capture_sheet(&doc.drawings, 1, doc.display.units).unwrap();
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
                doc.display.units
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
            pages.push(page);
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
        let pdf = screenshots::pdf_pages(
            settings.paper_mm(),
            &pages,
            &doc.name,
            tr!("app.main_section.drawings"),
            &captions,
        );
        let raw = String::from_utf8_lossy(&pdf);
        assert_eq!(raw.matches("/Type /Page ").count(), pages.len());
        assert_eq!(raw.matches("/Logo Do").count(), pages.len());
        if let Some(dir) = std::env::var_os("BENCHUP_PDF_QA_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("drawings.pdf"), pdf).unwrap();
        }
    }
}
