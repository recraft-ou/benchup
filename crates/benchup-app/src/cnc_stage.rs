//! Review the exact paths sent to external CAM. This is a 2D report like Cut list.
use super::*;
use crate::cutting_plan::cnc::{Job, Part, Role};
use crate::inspector_table::{Column, InspectorTable};
use crate::renderer::cnc_view;
use benchup_core::{i18n, tr};
use std::sync::Arc;
#[path = "cnc_preview.rs"]
mod drawing;
use sidebar::{DockSection, InspectorSide, SectionContents};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Section {
    Parts,
    Batch,
    Operations,
    Frame,
    View,
}
impl DockSection for Section {
    type Visibility = ();
    const SECTIONS: &'static [Self] = &[
        Self::Parts,
        Self::Batch,
        Self::Operations,
        Self::Frame,
        Self::View,
    ];
    const ID_SALT: &'static str = "cnc";
    fn index(self) -> usize {
        self as usize
    }
    fn key(self) -> &'static str {
        match self {
            Self::View => "cnc_view",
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
            Self::Batch => tr!("cnc.batch"),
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
    drawing: drawing::Drawing,
}

struct Sections<'a> {
    app: &'a mut BenchUpApp,
    design: Option<u64>,
    job: &'a Job,
    assembly: &'a Arc<cnc_view::Assembly>,
    pick: &'a mut Option<(DVec3, DVec3, Option<usize>)>,
    selection: bool,
    can_select: bool,
    hovered: Option<(usize, usize)>,
    active: usize,
    confirm: Option<(String, bool)>,
    enabled: bool,
    export: bool,
}

impl BenchUpApp {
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
                Cache {
                    pick: None,
                    assembly: cnc_view::Assembly::new(&evaluated, &job.parts),
                    job,
                    revision,
                    language,
                    scope,
                    confirmations: self.doc.cnc_confirmations.clone(),
                    drawing: Default::default(),
                }
            });
        let job = &cache.job;
        let active = job
            .parts
            .iter()
            .position(|p| Some(&p.id) == self.doc.cnc_focus.as_ref())
            .unwrap_or(0);
        let mut sidebar = std::mem::take(&mut self.cnc_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        let mut sections = Sections {
            job,
            assembly: &cache.assembly,
            pick: &mut cache.pick,
            selection: self.cnc_selection,
            can_select: !self.selected.is_empty(),
            hovered: None,
            active,
            confirm: None,
            enabled: !self.project.blocked(),
            export: false,
            design: None,
            app: self,
        };
        sidebar.show_stage_sidebars(ui, &mut widths, 360., &mut sections);
        let Sections {
            active: focus,
            selection,
            hovered,
            confirm,
            export,
            design,
            ..
        } = sections;
        self.cnc_sidebar = sidebar;
        [self.left_inspector_width, self.inspector_width] = widths;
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
        workshop_controls::report_body(ui, "cnc/report", |ui| {
            if let Some(p) = job.parts.get(focus) {
                let highlighted = hovered.filter(|(id, _)| *id == focus).map(|(_, op)| op);
                drawing::preview(ui, p, &mut cache.drawing, highlighted);
            } else {
                ui.heading(tr!("cnc.empty"));
                if self.cnc_selection {
                    ui.text_weak(tr!("cnc.select_hint"));
                }
            }
        });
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
            match job.zip() {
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
fn mm(x: f64) -> String {
    let x = (x * 1000.).round() / 1000.;
    if x == 0. { "0".into() } else { x.to_string() }
}
fn dimensions(v: DVec3) -> String {
    format!("{} × {} × {} mm", mm(v.x), mm(v.y), mm(v.z))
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

// eframe uses navigator.clipboard, which is absent on HTTP previews.
// Supply only the requested text during this user-initiated copy event.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(inline_js = "
export function copyPartText(value) {
    if (window.isSecureContext) return false;
    const write = event => {
        event.clipboardData.setData('text/plain', value);
        event.preventDefault();
        event.stopImmediatePropagation();
    };
    window.addEventListener('copy', write, true);
    try {
        return document.execCommand('copy');
    } finally {
        window.removeEventListener('copy', write, true);
    }
}
")]
extern "C" {
    #[wasm_bindgen(catch, js_name = copyPartText)]
    fn copy_part_text(value: &str) -> Result<bool, wasm_bindgen::JsValue>;
}

fn copy_value(ctx: &egui::Context, value: &str) {
    #[cfg(target_arch = "wasm32")]
    if copy_part_text(value).unwrap_or(false) {
        return;
    }
    ctx.copy_text(value.to_owned());
}

fn matches_query(p: &Part, query: &str) -> bool {
    sidebar::matches_part(&p.name, p.object, query) || p.id.to_lowercase().contains(query)
}

impl Sections<'_> {
    fn view(&mut self, ui: &mut egui::Ui) {
        if self.assembly.is_empty() {
            ui.text_weak(if self.job.parts.is_empty() {
                tr!("cnc.empty")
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
            .filter(|_| !response.dragged())
            .and_then(|pos| {
                let ray = view.ray(dv(pos - rect.min));
                if let Some((origin, direction, hit)) = *self.pick
                    && ray.origin == origin
                    && ray.direction == direction
                {
                    return hit;
                }
                let hit = self.assembly.pick(ray);
                *self.pick = Some((ray.origin, ray.direction, hit));
                hit
            });
        if response.clicked()
            && let Some(i) = hover
        {
            self.active = i;
            if !matches_query(
                &self.job.parts[i],
                &self.app.outliner_filter.trim().to_lowercase(),
            ) {
                self.app.outliner_filter.clear();
            }
            ui.ctx().request_repaint();
        }
        self.assembly.paint(ui, rect, &view, self.active, hover);
        let response = response
            .clone()
            .on_hover_and_drag_cursor(if response.dragged() {
                egui::CursorIcon::Grabbing
            } else if hover.is_some() {
                egui::CursorIcon::PointingHand
            } else {
                egui::CursorIcon::Grab
            });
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

fn part_row(ui: &mut egui::Ui, p: &Part, i: usize, active: &mut usize, design: &mut Option<u64>) {
    let size = dimensions(p.size);
    let (name, mark) = if p.name.is_empty() {
        (p.id.as_str(), "")
    } else {
        (p.name.as_str(), p.id.as_str())
    };
    let ready = p.ready();
    let row = workshop_controls::status_row(
        ui,
        if ready { "✓" } else { "!" },
        name,
        &size,
        mark,
        i == *active,
        Some(status(ui, ready)),
    );
    if row.clicked() {
        *active = i;
    }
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
                copy_value(ui.ctx(), text);
                ui.close();
            }
        }
    });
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
        let parts = &self.job.parts;
        ui.spacing_mut().item_spacing.y = 5.;
        let ready = parts.iter().filter(|p| p.ready()).count();
        key_value(
            ui,
            tr!("cnc.ready"),
            &format!("{} / {}", ready, parts.len()),
        );
        let (track, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.), Sense::hover());
        ui.painter()
            .rect_filled(track, 3, Palette::for_ui(ui).border);
        if ready > 0 {
            let width = track.width() * ready as f32 / parts.len() as f32;
            ui.painter().rect_filled(
                Rect::from_min_size(track.min, egui::vec2(width, track.height())),
                3,
                status(ui, true),
            );
        } else if !parts.is_empty() {
            ui.label(
                RichText::new(tr!("cnc.reports"))
                    .color(status(ui, false))
                    .size(text_size::SECONDARY),
            );
        }
        ui.add_space(6.);
        self.export |= ui
            .with_layout(
                egui::Layout::top_down_justified(egui::Align::Center),
                |ui| {
                    crate::modal::primary_button_with_icon(
                        ui,
                        tr!("cnc.export"),
                        self.enabled && !parts.is_empty(),
                        Some("export"),
                    )
                },
            )
            .inner
            .clicked();
    }

    fn section_count(&self, section: Section) -> Option<usize> {
        match section {
            Section::Operations => self.job.parts.get(self.active).map(|p| p.operations.len()),
            _ => None,
        }
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, _fill: bool) {
        workshop_controls::controls(ui);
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
                        part_row(ui, p, i, &mut self.active, &mut self.design);
                    });
                }
                if !visible {
                    ui.text_weak(if parts.is_empty() {
                        tr!("cnc.empty")
                    } else {
                        tr!("outliner.no_matching_objects")
                    });
                }
            }
            Section::Batch => {
                sidebar::scope_control(
                    ui,
                    &mut self.selection,
                    self.can_select,
                    [
                        tr!("estimate_stage.scope_whole"),
                        if self.can_select {
                            tr!("cnc.selection")
                        } else {
                            tr!("cnc.select_hint")
                        },
                    ],
                );
                for (id, e) in &self.job.errors {
                    ui.label(RichText::new(format!("#{id}  {e}")).color(status(ui, false)));
                }
            }
            Section::Operations => {
                let Some(p) = current else { return };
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
                for (i, op) in p.operations.iter().enumerate() {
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
                            cell.text_label(op.role.label());
                            if let Some((c, d)) = op.circle {
                                cell.label(
                                    RichText::new(format!(
                                        "Ø{}   X {}   Y {}",
                                        mm(d),
                                        mm(c.x),
                                        mm(c.y)
                                    ))
                                    .size(text_size::SMALL)
                                    .color(workshop_controls::muted(cell)),
                                );
                            }
                        }
                        _ => right_value(cell, &format!("{} mm", mm(op.depth))),
                    });
                    if ui.rect_contains_pointer(row) {
                        ui.painter().rect_filled(row, 6, color.gamma_multiply(0.07));
                        self.hovered = Some((self.active, i));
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
                    if i + 1 < p.operations.len() {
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
                            right_value(
                                cell,
                                &format!(
                                    "({}, {}, {}){}",
                                    mm(v.x),
                                    mm(v.y),
                                    mm(v.z),
                                    if name == tr!("core.inference.origin") {
                                        " mm"
                                    } else {
                                        ""
                                    }
                                ),
                            );
                        }
                    });
                }
            }
        }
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
