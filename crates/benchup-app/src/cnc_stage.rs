//! CNC sheet planning and per-part review for external CAM.
use super::*;
use crate::cutting_plan::cnc::{Format, Job, Output, Part, Role, layout};
use crate::inspector_table::{Column, InspectorTable};
use crate::renderer::cnc_view;
use benchup_core::{UnitSettings, i18n, tr};
use std::sync::Arc;
#[path = "cnc_preview.rs"]
mod drawing;
use benchup_core::cnc_plan::{Placement, Plan, Sheet};
#[path = "cnc_canvas.rs"]
mod canvas;
#[path = "cnc_controls.rs"]
mod controls;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Tab {
    Batch,
    Sheet,
    #[default]
    Part,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub machine: [f64; 2],
    tab: Tab,
    hand: bool,
    pub single: bool,
    zoom: f32,
    pan: Vec2,
    pub grid_snap: bool,
    pub grid_mm: f32,
    output: Output,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            machine: [1300., 2500.],
            tab: Tab::Part,
            hand: false,
            single: false,
            zoom: 1.,
            pan: Vec2::ZERO,
            grid_snap: true,
            grid_mm: 1.,
            output: Output::default(),
        }
    }
}
#[derive(Default)]
struct Workspace {
    plan: Plan,
    selected: BTreeSet<String>,
    sheet: usize,
    single: bool,
    pan: Vec2,
    dialog: Option<Dialog>,
    highlighted: Option<usize>,
    context_sheet: Option<usize>,
    drag: Option<canvas::Drag>,
    issues: layout::Issues,
    undo: Vec<Plan>,
    redo: Vec<Plan>,
    editing: Option<Plan>,
    drawing: drawing::Drawing,
    textures: Option<canvas::Textures>,
    outlines: std::collections::BTreeMap<String, drawing::Drawing>,
}
enum Dialog {
    Detail,
    Check,
    Export,
    Options,
    Add(Sheet),
    Remove,
    Scope(BTreeSet<String>),
}
fn stock_color(catalog: &stock_settings::Settings, sheet: &Sheet) -> Color32 {
    let Some(name) = &sheet.material else {
        return Color32::from_gray(172);
    };
    if let Some(stock) = catalog.wood.iter().find(|stock| {
        sheet
            .material_id
            .map_or_else(|| stock.name == *name, |id| stock.id == id)
    }) {
        return stock.color();
    }
    let [r, g, b] = stock_settings::default_wood_color(name, Default::default());
    Color32::from_rgb(r, g, b)
}

impl Workspace {
    fn show(&mut self, i: usize) {
        self.sheet = i;
        self.pan = Vec2::ZERO;
    }
    fn single(&mut self, single: bool) {
        self.single = single;
        self.pan = Vec2::ZERO;
    }
    fn refresh(&mut self, job: &Job, machine: [f64; 2]) {
        if self.plan.sheets.is_empty() {
            self.single = false;
        }
        self.sheet = self.sheet.min(self.plan.sheets.len().saturating_sub(1));
        self.issues = layout::inspect(job, &self.plan, machine);
    }
    fn commit(&mut self, old: Plan) {
        if self.undo.len() >= 48 {
            self.undo.remove(0);
        }
        self.undo.push(old);
        self.redo.clear();
    }
}

use sidebar::{DockSection, InspectorSide, SectionContents};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Section {
    Parts,
    Batch,
    Operations,
    Frame,
    View,
    Check,
}
impl DockSection for Section {
    type Visibility = ();
    fn visible(self, _: ()) -> bool {
        self != Self::Check
    }
    fn reserve_empty_side(_: ()) -> bool {
        false
    }
    const SECTIONS: &'static [Self] = &[
        Self::Parts,
        Self::Batch,
        Self::Operations,
        Self::Frame,
        Self::View,
        Self::Check,
    ];
    const ID_SALT: &'static str = "cnc";
    fn index(self) -> usize {
        self as usize
    }
    fn key(self) -> &'static str {
        match self {
            Self::View => "cnc_view",
            Self::Check => "cnc_check",
            Self::Parts => "cnc_parts",
            Self::Batch => "cnc_batch",
            Self::Operations => "cnc_operations",
            Self::Frame => "cnc_frame",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::View => tr!("cnc.view"),
            Self::Parts => DockSection::title(sidebar::InspectorSection::Outliner),
            Self::Batch => tr!("cnc.plan"),
            Self::Check => tr!("cnc.check"),
            Self::Operations => tr!("cnc.operations"),
            Self::Frame => tr!("cnc.frame"),
        }
    }
    fn default_open(self) -> bool {
        self != Self::Frame
    }
    fn default_side(self) -> InspectorSide {
        if matches!(self, Self::Parts | Self::View) {
            InspectorSide::Left
        } else {
            InspectorSide::Right
        }
    }
    fn initial_before(self) -> Option<Self> {
        (self == Self::View).then_some(Self::Parts)
    }
    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "cnc/left",
            InspectorSide::Right => "cnc/right",
        }
    }
}

pub(super) struct Cache {
    revision: u64,
    language: i18n::Language,
    scope: Option<BTreeSet<u64>>,
    confirmations: BTreeSet<String>,
    job: Job,
    assembly: Arc<cnc_view::Assembly>,
    pick: Option<(DVec3, DVec3, Option<usize>)>,
    workspace: Workspace,
}

struct Sections<'a> {
    app: &'a mut BenchUpApp,
    design: Option<u64>,
    job: &'a Job,
    ws: &'a mut Workspace,
    assembly: &'a Arc<cnc_view::Assembly>,
    pick: &'a mut Option<(DVec3, DVec3, Option<usize>)>,
    selection: bool,
    can_select: bool,
    hovered: Option<(usize, std::ops::Range<usize>)>,
    pointer_part: Option<usize>,
    active: usize,
    confirm: Option<(String, bool)>,
    enabled: bool,
    export: bool,
}

impl BenchUpApp {
    pub(super) fn cnc_history_label(&self, redo: bool) -> Option<String> {
        let w = &self.cnc_cache.as_ref()?.workspace;
        (w.dialog.is_none() && !(if redo { &w.redo } else { &w.undo }).is_empty())
            .then(|| tr!("cnc.plan").into())
    }
    pub(super) fn cnc_undo(&mut self, ctx: &egui::Context, redo: bool) {
        let Some(c) = &mut self.cnc_cache else { return };
        let w = &mut c.workspace;
        if w.dialog.is_some() {
            return;
        }
        let (from, to) = if redo {
            (&mut w.redo, &mut w.undo)
        } else {
            (&mut w.undo, &mut w.redo)
        };
        if let Some(plan) = from.pop() {
            to.push(std::mem::replace(&mut w.plan, plan));
            w.refresh(&c.job, self.cnc_options.machine);
            w.single(false);
            self.cnc_options.zoom = 1.;
            w.drag = None;
            w.editing = None;
            self.doc.cnc_plan = Some(w.plan.clone());
            self.changed_without_geometry(ctx);
        }
    }
    pub(super) fn cnc_stage(&mut self, ui: &mut egui::Ui) {
        self.viewport = Rect::NOTHING;
        let ctx = ui.ctx().clone();
        let revision = self.document_revision(&ctx);
        let language = i18n::current_language();
        let scope = self.cnc_selection.then(|| self.selected.clone());
        let mut cache = self
            .cnc_cache
            .take()
            .filter(|c| {
                c.revision == revision
                    && c.language == language
                    && c.scope == scope
                    && c.job.project == self.doc.name
                    && c.confirmations == self.doc.cnc_confirmations
            })
            .unwrap_or_else(|| {
                let (job, evaluated) = Job::collect_scene(
                    &self.doc.model,
                    self.doc.name.clone(),
                    scope.clone(),
                    &self.doc.cnc_confirmations,
                );
                let plan =
                    layout::prepare(&job, self.doc.cnc_plan.as_ref(), self.cnc_options.machine);
                let sheet = self
                    .doc
                    .cnc_focus
                    .as_ref()
                    .and_then(|id| plan.placements.get(id))
                    .and_then(|a| a.sheet)
                    .unwrap_or(0);
                let mut workspace = Workspace {
                    sheet,
                    single: self.cnc_options.single && !plan.sheets.is_empty(),
                    pan: self.cnc_options.pan,
                    plan,
                    ..Default::default()
                };
                workspace.refresh(&job, self.cnc_options.machine);
                Cache {
                    pick: None,
                    assembly: cnc_view::Assembly::new(&evaluated, &job.parts),
                    job,
                    revision,
                    language,
                    scope,
                    confirmations: self.doc.cnc_confirmations.clone(),
                    workspace,
                }
            });
        let job = &cache.job;
        let active = job
            .parts
            .iter()
            .position(|p| Some(&p.id) == self.doc.cnc_focus.as_ref())
            .unwrap_or(0);
        let ws = &mut cache.workspace;
        if ws.selected.is_empty()
            && let Some(p) = job.parts.get(active)
        {
            ws.selected.insert(p.id.clone());
        }
        let before = ws.plan.clone();
        let machine = self.cnc_options.machine;
        let mut sidebar = std::mem::take(&mut self.cnc_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        let mut sections = Sections {
            ws,
            job,
            assembly: &cache.assembly,
            pick: &mut cache.pick,
            selection: self.cnc_selection,
            can_select: !self.selected.is_empty(),
            hovered: None,
            pointer_part: None,
            active,
            confirm: None,
            enabled: !self.project.blocked(),
            export: false,
            design: None,
            app: self,
        };
        sidebar.show_stage_sidebars(ui, &mut widths, 360., &mut sections);
        sections.toolbar(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Surfaces::for_ui(ui).report))
            .show(ui, |ui| {
                sections.canvas(ui);
            });
        // The assembly and the list can be drawn before the sheet under the
        // pointer. Repaint on transitions only, without changing selection.
        let highlight = sections.pointer_part.filter(|_| {
            sections.ws.dialog.is_none()
                && !egui::Popup::is_any_open(&ctx)
                && !ctx.input(|i| i.pointer.any_down())
        });
        if sections.ws.highlighted != highlight {
            sections.ws.highlighted = highlight;
            ctx.request_repaint();
        }
        sections.dialog(&ctx);
        let Sections {
            active: focus,
            selection,
            confirm,
            export,
            design,
            ..
        } = sections;
        self.cnc_sidebar = sidebar;
        [self.left_inspector_width, self.inspector_width] = widths;
        self.cnc_options.pan = ws.pan;
        self.cnc_options.single = ws.single;
        if active != focus {
            self.doc.cnc_focus = Some(job.parts[focus].id.clone());
            self.changed_without_geometry(&ctx);
        }
        let changed = self.cnc_selection != selection || confirm.is_some();
        self.cnc_selection = selection;
        if let Some((key, polygon)) = confirm {
            let other = format!("polygon/{key}");
            let (choice, alternative) = if polygon { (other, key) } else { (key, other) };
            self.doc.cnc_confirmations.remove(&alternative);
            if !self.doc.cnc_confirmations.remove(&choice) {
                self.doc.cnc_confirmations.insert(choice);
            }
            self.changed_without_geometry(&ctx);
        }
        if ws.plan != before {
            ws.editing.get_or_insert(before);
            self.doc.cnc_plan = Some(ws.plan.clone());
            self.changed_without_geometry(&ctx);
            ws.refresh(job, self.cnc_options.machine);
        } else if machine != self.cnc_options.machine {
            ws.refresh(job, self.cnc_options.machine);
        }
        if !ctx.input(|i| i.pointer.primary_down())
            && let Some(old) = ws.editing.take()
            && old != ws.plan
        {
            ws.commit(old);
        }
        if changed {
            ctx.request_repaint();
            return;
        }
        if let Some(id) = design {
            self.switch_main_section(MainSection::Design, &ctx);
            if self.main_section == MainSection::Design && self.prepare_outliner_selection(id, &ctx)
            {
                self.selected = BTreeSet::from([id]);
            }
        }
        if export {
            match job.export(&ws.plan, self.cnc_options.machine, self.cnc_options.output) {
                Ok(bytes) => {
                    self.project.pending =
                        Some(crate::project_files::export_cnc(&ctx, &job.project, bytes))
                }
                Err(e) => self.say(&ctx, e),
            }
        }
        self.cnc_cache = Some(cache);
    }
}

// Keep display rounding independent of CAM precision.
fn component(x: f64) -> String {
    let x = (x * 1000.).round() / 1000.;
    if x == 0. { "0".into() } else { x.to_string() }
}
fn dimensions(v: DVec3, units: UnitSettings) -> String {
    v.to_array()
        .map(|mm| units.format_workshop_length(mm / 1000.))
        .join(" × ")
}

fn status(ui: &egui::Ui, ready: bool) -> Color32 {
    match (ui.visuals().dark_mode, ready) {
        (true, true) => Color32::from_rgb(146, 201, 161),
        (true, false) => Color32::from_rgb(240, 191, 99),
        (false, true) => Color32::from_rgb(54, 117, 76),
        (false, false) => Color32::from_rgb(151, 91, 6),
    }
}

fn role_color(ui: &egui::Ui, role: Role) -> Color32 {
    let dark = ui.visuals().dark_mode;
    match role {
        Role::Outer => Palette::for_ui(ui).ink,
        Role::Groove | Role::Pocket => {
            if dark {
                Color32::from_rgb(248, 185, 102)
            } else {
                Color32::from_rgb(180, 101, 14)
            }
        }
        Role::Inner => {
            if dark {
                Color32::from_rgb(155, 183, 240)
            } else {
                Color32::from_rgb(68, 99, 160)
            }
        }
        Role::DrillBlind => {
            if dark {
                Color32::from_rgb(200, 170, 246)
            } else {
                Color32::from_rgb(119, 80, 166)
            }
        }
        Role::DrillThrough => {
            if dark {
                Color32::from_rgb(109, 209, 199)
            } else {
                Color32::from_rgb(12, 122, 121)
            }
        }
    }
}

fn matches_query(p: &Part, query: &str) -> bool {
    sidebar::matches_part(&p.name, p.object, query) || p.id.to_lowercase().contains(query)
}

impl Sections<'_> {
    fn view(&mut self, ui: &mut egui::Ui) {
        if self.assembly.is_empty() {
            ui.text_weak(if self.job.parts.is_empty() {
                tr!("empty.cnc_preview")
            } else {
                tr!("screenshot_dialog.preview_unavailable")
            });
            return;
        }
        let width = ui.available_width();
        let height = (width * 0.76)
            .clamp(140., 260.)
            .min(ui.ctx().content_rect().height() * 0.29);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, height), Sense::click_and_drag());
        if !rect.is_positive() || !ui.is_rect_visible(rect) {
            return;
        }
        let palette = Palette::for_ui(ui);
        ui.painter().rect(
            rect,
            9,
            Surfaces::for_ui(ui).report,
            Stroke::new(1., palette.border),
            egui::StrokeKind::Inside,
        );
        let target = Rect::from_min_size(rect.right_top() + egui::vec2(-35., 5.), Vec2::splat(30.));
        let exploded = self.app.doc.display.cnc_exploded;
        let fraction =
            ui.ctx()
                .animate_bool_with_time(ui.scope_id().with("cnc_explode"), exploded, 0.27);
        let size = dv(rect.size());
        let mut camera = cnc_view::camera(self.app.cnc_angles, size);
        if response.dragged() {
            camera.orbit(
                dv(response.drag_delta()) * 1.7 * self.app.general_settings.mouse_orbit_speed(),
            );
            self.app.cnc_angles = Some([camera.yaw, camera.pitch]);
        }
        if response.double_clicked() {
            self.app.cnc_angles = None;
            camera = cnc_view::camera(None, size);
        }
        let view = camera.view_with_clip_planes(size, 0.01, camera.distance + 2.);
        let hover = response
            .hover_pos()
            .filter(|p| !response.dragged() && !target.contains(*p))
            .and_then(|pos| {
                let ray = view.ray(dv(pos - rect.min));
                if let Some((origin, direction, hit)) = *self.pick
                    && (fraction == 0. || fraction == 1.)
                    && ray.origin == origin
                    && ray.direction == direction
                {
                    return hit;
                }
                let hit = self.assembly.pick_at(ray, fraction);
                *self.pick =
                    (fraction == 0. || fraction == 1.).then_some((ray.origin, ray.direction, hit));
                hit
            });
        if hover.is_some() {
            self.pointer_part = hover;
        }
        if response.clicked()
            && let Some(i) = hover
        {
            self.select(ui, i);
            if !matches_query(
                &self.job.parts[i],
                &self.app.outliner_filter.trim().to_lowercase(),
            ) {
                self.app.outliner_filter.clear();
            }
            ui.ctx().request_repaint();
        }
        let selected = self
            .job
            .parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| self.ws.selected.contains(&p.id).then_some(i))
            .collect();
        self.assembly
            .paint(ui, rect, &view, selected, fraction, self.ws.highlighted);
        let colors = ControlPalette::for_ui(ui);
        let ink = if exploded {
            colors.surface
        } else {
            colors.muted
        };
        let button = egui::Button::new(joinery::move_arrows(ink))
            .fill(if exploded { colors.ink } else { palette.paper })
            .stroke(Stroke::new(
                1.,
                if exploded { colors.ink } else { palette.border },
            ))
            .corner_radius(6);
        let toggle = ui.place(target, button);
        toggle.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                exploded,
                tr!("design.exploded_view"),
            )
        });
        let response = response
            .clone()
            .on_hover_and_drag_cursor(if response.dragged() {
                egui::CursorIcon::Grabbing
            } else if hover.is_some() {
                egui::CursorIcon::PointingHand
            } else {
                egui::CursorIcon::Grab
            });
        if toggle
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr!("design.exploded_view"))
            .clicked()
        {
            self.app.doc.display.cnc_exploded ^= true;
            *self.pick = None;
            ui.ctx().request_repaint();
        }
        if let Some(i) = hover {
            let p = &self.job.parts[i];
            response.on_hover_text(format!("{}  {}", p.name, p.id));
        }
        ui.add(
            egui::Label::new(
                RichText::new(tr!("cnc.orbit"))
                    .size(text_size::SMALL)
                    .color(palette.muted),
            )
            .wrap(),
        );
    }
}

// Separate from selection and machining warnings, including in dark mode.
const PART_HOVER: Color32 = Color32::from_rgb(0, 139, 159);

fn part_row(
    ui: &mut egui::Ui,
    units: UnitSettings,
    p: &Part,
    selected: bool,
    ws: &Workspace,
    design: &mut Option<u64>,
) -> egui::Response {
    let size = dimensions(p.size, units);
    let (name, mark) = if p.name.is_empty() {
        (p.id.as_str(), "")
    } else {
        (p.name.as_str(), p.id.as_str())
    };
    let ready = !ws.issues.contains_key(&p.id);
    let at = ws.plan.placements[&p.id];
    let badge = if ws.plan.excluded.contains(&p.id) {
        "—".to_owned()
    } else if let Some(sheet) = at.sheet {
        format!("F{:02}", sheet + 1)
    } else {
        "!".into()
    };
    let row = workshop_controls::status_row(
        ui,
        &badge,
        name,
        &size,
        mark,
        selected,
        Some(status(ui, ready)),
    );

    crate::menu::context(&row, |ui| {
        if ui
            .add_enabled(
                p.object.is_some(),
                BenchUpApp::menu_item_button(ui, tr!("cnc.design"), None),
            )
            .clicked()
        {
            *design = p.object;
            ui.close();
        }
        ui.separator();
        for (label, text) in [(tr!("cnc.copy_id"), &p.id), (tr!("cnc.copy_size"), &size)] {
            if ui
                .add(BenchUpApp::menu_item_button(ui, label, Some("copy")))
                .clicked()
            {
                clipboard::copy_text(ui.ctx(), text);
                ui.close();
            }
        }
    });
    row
}

impl SectionContents<Section> for Sections<'_> {
    fn sidebar_list(&self, section: Section) -> Option<sidebar::SidebarList<Self>> {
        (section == Section::Parts).then(|| {
            sidebar::SidebarList::new(section, self.job.parts.len(), |host: &mut Self| {
                host.app.parts_search_input()
            })
        })
    }

    fn has_footer(&self, side: InspectorSide) -> bool {
        side == InspectorSide::Right
    }
    fn section_footer(&mut self, ui: &mut egui::Ui, _side: InspectorSide) {
        self.check_panel(ui);
    }
    fn section_count(&self, section: Section) -> Option<usize> {
        match section {
            Section::Operations => self.job.parts.get(self.active).map(|p| p.operations.len()),
            _ => None,
        }
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, _fill: bool) {
        workshop_controls::controls(ui);
        let units = self.app.doc.display.units;
        let parts = &self.job.parts;
        let current = parts.get(self.active);
        match section {
            Section::View => self.view(ui),
            Section::Parts => {
                ui.spacing_mut().item_spacing.y = 3.;
                let query = self.app.outliner_filter.trim().to_lowercase();
                let mut visible = false;
                for (i, p) in parts.iter().enumerate() {
                    if !matches_query(p, &query) {
                        continue;
                    }
                    visible = true;
                    ui.push_id(&p.id, |ui| {
                        let row = part_row(
                            ui,
                            units,
                            p,
                            self.ws.selected.contains(&p.id),
                            self.ws,
                            &mut self.design,
                        );
                        if row.hovered() {
                            self.pointer_part = Some(i);
                        }
                        if self.ws.highlighted == Some(i) {
                            ui.painter().rect(
                                row.rect,
                                8,
                                PART_HOVER.gamma_multiply(0.10),
                                Stroke::new(1.6, PART_HOVER),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if row.clicked() {
                            self.select(ui, i);
                        }
                    });
                }
                if parts.is_empty() {
                    crate::empty_state::EmptyState::new(tr!("empty.parts"), tr!("cnc.select_hint"))
                        .fit_content().show(ui);
                } else if !visible {
                    ui.text_weak(tr!("outliner.no_matching_objects"));
                }
            }
            Section::Batch => self.properties(ui),
            Section::Check => {} // Legacy saved layouts. The check now lives in the footer.
            Section::Operations => {
                let Some(p) = current else {
                    ui.text_weak(tr!("empty.cnc_operations"));
                    return;
                };
                if self.ws.selected.len() > 1 {
                    ui.text_weak(tr!("design.selected_parts", self.ws.selected.len()));
                    return;
                }
                if p.operations.is_empty() {
                    ui.text_weak(tr!("cnc.no_ops"));
                    return;
                }
                ui.spacing_mut().item_spacing.y = 3.;
                let mut table = InspectorTable::with_column_spacing(
                    ui.available_width(),
                    [Column::fixed(26.), Column::flex(1.), Column::fixed(73.)],
                    5.,
                )
                .row_height(30.);
                table.header_aligned(
                    ui,
                    ["", tr!("joinery.machining"), tr!("router.depth")],
                    [egui::Align::Min, egui::Align::Min, egui::Align::Max],
                );
                // Consecutive equivalent operations share a depth row. Keep
                // every candidate that still needs a decision independently editable.
                let mut ops = p.operations.iter().enumerate().peekable();
                while let Some((i, op)) = ops.next() {
                    let mut count = 1;
                    while ops
                        .next_if(|(_, other)| same_operation(op, other))
                        .is_some()
                    {
                        count += 1;
                    }
                    let color = role_color(ui, op.role);
                    let row = table.row(ui, (&p.id, i), |col, cell| match col {
                        0 => {
                            let (r, _) =
                                cell.allocate_exact_size(egui::Vec2::splat(22.), Sense::hover());
                            cell.painter().circle_filled(
                                r.center(),
                                11.,
                                color.gamma_multiply(0.11),
                            );
                            cell.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                (i + 1).to_string(),
                                semibold(text_size::SMALL),
                                color,
                            );
                        }
                        1 => {
                            cell.spacing_mut().item_spacing.y = 2.;
                            if count > 1 {
                                let mut name = format!("{count} × {}", op.role.label());
                                if let Some((_, d)) = op.circle {
                                    name.push_str(&format!(
                                        "  Ø{}",
                                        units.format_workshop_length(d / 1000.)
                                    ));
                                }
                                cell.text_label(name);
                                return;
                            }
                            cell.text_label(op.role.label());
                            if let Some((c, d)) = op.circle {
                                cell.label(
                                    RichText::new(format!(
                                        "Ø{}   X {}   Y {}",
                                        units.format_workshop_length(d / 1000.),
                                        units.format_workshop_length(c.x / 1000.),
                                        units.format_workshop_length(c.y / 1000.)
                                    ))
                                    .size(text_size::SMALL)
                                    .color(workshop_controls::muted(cell)),
                                );
                            }
                        }
                        _ => right_value(cell, &units.format_workshop_length(op.depth / 1000.)),
                    });
                    if ui.rect_contains_pointer(row) {
                        ui.painter().rect_filled(row, 6, color.gamma_multiply(0.07));
                        self.hovered = Some((self.active, i..i + count));
                    }
                    if let Some(key) = &op.candidate {
                        let mut circle = op.confirmed && op.circle.is_some();
                        let mut polygon = op.circle.is_none();
                        ui.indent((&p.id, i), |ui| {
                            ui.spacing_mut().interact_size.y = 21.;
                            ui.spacing_mut().item_spacing.y = 2.;
                            if ui.checkbox(&mut circle, tr!("cnc.confirm")).changed() {
                                self.confirm = Some((key.clone(), false));
                            }
                            if ui.checkbox(&mut polygon, tr!("cnc.polygon")).changed() {
                                self.confirm = Some((key.clone(), true));
                            }
                        });
                        ui.add_space(4.);
                    }
                    if ops.peek().is_some() {
                        ui.separator();
                    }
                }
            }
            Section::Frame => {
                let Some(p) = current.filter(|p| !p.operations.is_empty()) else {
                    ui.text_weak(tr!("cnc.no_ops"));
                    return;
                };
                let mut table = InspectorTable::new(
                    ui.available_width(),
                    [Column::flex(1.), Column::flex(2.5)],
                )
                .row_height(24.);
                let vectors = std::iter::once((tr!("core.inference.origin"), p.origin))
                    .chain(["X", "Y", "Z"].into_iter().zip(p.axes))
                    .chain(p.grain_local.map(|v| (tr!("cnc.grain"), v)));
                for (name, v) in vectors {
                    table.row(ui, name, |col, cell| {
                        if col == 0 {
                            cell.text_weak(name);
                        } else {
                            let values = if name == tr!("core.inference.origin") {
                                v.to_array()
                                    .map(|mm| units.format_workshop_length(mm / 1000.))
                            } else {
                                v.to_array().map(component)
                            };
                            right_value(cell, &format!("({})", values.join(", ")));
                        }
                    });
                }
            }
        }
    }
}

fn same_operation(
    a: &crate::cutting_plan::cnc::Operation,
    b: &crate::cutting_plan::cnc::Operation,
) -> bool {
    a.candidate.is_none()
        && b.candidate.is_none()
        && a.role == b.role
        && (a.depth - b.depth).abs() < 1e-6
        && match (a.circle, b.circle) {
            (Some((_, x)), Some((_, y))) => (x - y).abs() < 1e-6,
            (None, None) => true,
            _ => false,
        }
}
fn right_value(ui: &mut egui::Ui, value: &str) {
    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
        ui.text_label(semibold_text(value, text_size::SECONDARY));
    });
}
fn key_value(ui: &mut egui::Ui, key: &str, value: &str) {
    InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::fixed(74.)])
        .row_height(20.)
        .row(ui, key, |col, cell| {
            if col == 0 {
                cell.text_label(key);
            } else {
                right_value(cell, value);
            }
        });
}
