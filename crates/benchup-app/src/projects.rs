use benchup_core::tr;
use super::*;
use crate::cutting_plan::CutReport;
use crate::project_files::{self, Outcome};
use std::{path::PathBuf, sync::mpsc::TryRecvError};

#[cfg(not(target_arch = "wasm32"))]
const EXTERNAL_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// Modification time and size flag a possible external write without reading the file.
fn file_stamp(path: &std::path::Path) -> Option<(std::time::SystemTime, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// A content hash tells a real external edit from a rewrite with the same bytes.
fn file_hash(path: &std::path::Path) -> Option<u64> {
    use std::hash::Hasher;
    let bytes = std::fs::read(path).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hasher.write(&bytes);
    Some(hasher.finish())
}

#[derive(Clone)]
pub(super) enum Action {
    New,
    Open,
    #[cfg(not(target_arch = "wasm32"))]
    OpenPath(PathBuf),
    #[cfg(not(target_arch = "wasm32"))]
    Recent(usize),
    #[cfg(not(target_arch = "wasm32"))]
    RestartForUpdate,
}

#[derive(Clone, Copy, Default)]
pub(super) enum Operation {
    #[default]
    Open,
    #[cfg(not(target_arch = "wasm32"))]
    Reload,
    Save,
    Import,
    Export,
    CutReport(CutReport),
    Screenshot,
    EstimatePdf,
    DrawingsPdf,
    WorkshopPlanPdf,
}

pub(super) struct Project {
    pub start_open: bool,
    pub start_units_chosen: bool,
    pub path: Option<PathBuf>,
    pub recent: Vec<RecentProject>,
    pub import_format: String,
    pub export_stl: bool,
    pub export_scale_open: bool,
    pub face_svg_separate: bool,
    pub face_svg_dialog: Option<Vec<face_svg::Outline>>,
    pub modified: bool,
    // Only the desktop poll reads these; the web build never has a project path.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub disk_stamp: Option<(std::time::SystemTime, u64)>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub disk_hash: Option<u64>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub external_checked: Option<std::time::Instant>,
    pub external_change: bool,
    pub pending: Option<project_files::Pending>,
    pub preview_save: Option<(super::screenshot_dialog::Capture, Option<PathBuf>, String)>,
    pub operation: Operation,
    pub snapshot: Option<String>,
    pub confirm: Option<Action>,
    pub after_save: Option<Action>,
    pub error: Option<String>,
    pub workshop_labels_selection: Option<bool>,
    // Both reports share scope so their marks can be printed for the same parts.
    pub cutting_plan_selection_preference: Option<bool>,
    pub cutting_plan_layout: crate::cutting_layout::Settings,
    pub cutting_plan_used_area_cost: bool,
    pub plan_cache: plan_stage::Cache,
    pub cut_view: super::cutting_view::Cache,
    /// The selection the cut list covered before a click in it changed the selection.
    /// It is kept only while the Cut list stage is open.
    pub cut_scope: Option<BTreeSet<u64>>,
    pub cut_list: super::cut_list_stage::State,
}
impl Default for Project {
    fn default() -> Self {
        Self {
            start_open: false,
            start_units_chosen: false,
            path: None,
            recent: Vec::new(),
            import_format: "skp".into(),
            export_stl: false,
            export_scale_open: false,
            face_svg_separate: false,
            face_svg_dialog: None,
            modified: false,
            disk_stamp: None,
            disk_hash: None,
            external_checked: None,
            external_change: false,
            pending: None,
            preview_save: None,
            operation: Operation::default(),
            snapshot: None,
            confirm: None,
            after_save: None,
            error: None,
            workshop_labels_selection: None,
            cutting_plan_selection_preference: None,
            cutting_plan_layout: crate::cutting_layout::Settings::default(),
            cutting_plan_used_area_cost: false,
            plan_cache: Default::default(),
            cut_view: Default::default(),
            cut_scope: None,
            cut_list: Default::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct RecentProject {
    pub(super) name: String,
    #[serde(default)]
    pub(super) preview: Option<project_files::Thumbnail>,
    #[serde(default)]
    pub(super) last_used: Option<u64>,
    #[serde(default)]
    pub(super) size_mm: Option<[u64; 3]>,
    #[serde(default)]
    pub(super) parts: Option<usize>,
    path: Option<PathBuf>,
    server: Option<(String, String)>,
    browser_file: Option<String>,
    #[serde(default)]
    browser_identity: Option<String>,
}

impl RecentProject {
    fn same_identity(&self, other: &Self) -> bool {
        if let Some(path) = &self.path { return other.path.as_ref() == Some(path); }
        if let Some(file) = &self.browser_file {
            return other.path.is_none() && other.browser_file.as_ref() == Some(file) && self.browser_identity == other.browser_identity && self.server == other.server;
        }
        other.path.is_none() && other.browser_file.is_none() && self.server == other.server
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn description(&self) -> String {
        let location = if let Some(path) = &self.path { path.display().to_string() }
        else if let Some(file) = &self.browser_file { tr!("projects.browser_file_browser_hides_the_full_path_reselect", file = file) }
        else { String::new() };
        if let Some((server, id)) = &self.server {
            let url = format!("{}/share/{id}", server.trim_end_matches('/'));
            if location.is_empty() { url } else { tr!("projects.location_and_share_link", location = location, url = url) }
        } else { location }
    }
}

impl Project {
    pub fn blocked(&self) -> bool {
        (self.pending.is_some() || self.preview_save.is_some())
            || self.confirm.is_some()
            || self.error.is_some()
            || self.workshop_labels_selection.is_some()
            || self.face_svg_dialog.is_some()
            || self.external_change
    }
}

impl BenchUpApp {
    pub(super) fn remember_recent_project(&mut self, browser_file: Option<(String, String)>) {
        self.remember_recent_preview(browser_file,None);
    }

    fn remember_recent_preview(&mut self, browser_file: Option<(String, String)>, preview: Option<project_files::Thumbnail>) {
        let path = self.project.path.clone().map(|path| {
            #[cfg(not(target_arch = "wasm32"))]
            { std::fs::canonicalize(&path).unwrap_or(path) }
            #[cfg(target_arch = "wasm32")]
            { path }
        });
        let server = self.doc.shared_project.as_ref().map(|link|
            (link.server.trim_end_matches('/').to_owned(), link.id.clone()));
        if path.is_none() && server.is_none() && browser_file.is_none() { return; }
        let (browser_file, browser_identity) = browser_file.map_or((None, None), |(name, identity)| (Some(name), Some(identity)));
        let size_mm = self.doc.model.bounds().map(|(lo, hi)| (hi - lo).to_array().map(|v| (v * 1000.).round() as u64));
        let entry = RecentProject {
            preview, last_used: Some(sharing::now_timestamp()), size_mm,
            parts: Some(self.doc.model.objects.len()), name: self.doc.name.clone(), path, server, browser_file, browser_identity };
        self.project.recent.retain(|old| !entry.same_identity(old));
        self.project.recent.insert(0, entry);
        self.project.recent.truncate(10);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn recent_projects_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        Self::menu_submenu(ui, tr!("projects.recent_projects"), None, |ui| {
            if self.project.recent.is_empty() { ui.label(tr!("projects.no_recent_projects")); }
            let mut chosen = None;
            let mut remove = None;
            for (index, entry) in self.project.recent.iter().enumerate() {
                let detail = entry.description();
                let mut label = egui::text::LayoutJob::default();
                label.append(&entry.name, 0., egui::TextFormat {
                    font_id: egui::TextStyle::Button.resolve(ui.style()),
                    color: ui.visuals().text_color(),
                    ..Default::default()
                });
                label.append(&tr!("projects.recent_project_detail", detail = detail), 0., egui::TextFormat {
                    font_id: egui::TextStyle::Small.resolve(ui.style()),
                    color: ui.visuals().weak_text_color(),
                    ..Default::default()
                });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(tr!("common.remove"))
                            .on_hover_text(tr!("projects.remove_from_recent_projects"))
                            .menu_activated()
                        {
                            remove = Some(index);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if ui.add(Self::menu_item_button(ui, label, None).wrap()).on_hover_text(detail).menu_activated() {
                                chosen = Some(index);
                            }
                        });
                    });
                });
            }
            if let Some(index) = remove {
                self.project.recent.remove(index);
                ctx.request_repaint();
                ui.close();
            } else if let Some(index) = chosen {
                self.request_project(Action::Recent(index), ctx);
                ui.close();
            }
        });
    }

    pub(super) fn replace_project(
        &mut self,
        mut doc: Document,
        path: Option<PathBuf>,
        ctx: &egui::Context,
    ) {
        if let Some(section) = self.deferred_section.take() {
            self.main_section = section;
        } else if self.project.start_open {
            self.main_section = MainSection::Design;
        }
        self.project.start_open = false;
        self.cnc_cache = None;
        self.reset_image_project();
        self.assembly.reset_project();
        self.router_editor = Default::default();
        self.fasteners.open=false;
        self.fastener_dialog=Default::default();
        self.release_shared_selection(ctx);
        self.sync_stock_materials(ctx);
        if doc.shared_project.is_none() {
            if let Some(path) = &path {
                project_files::set_document_name(&mut doc, path);
            }
        }
        doc.display.group_emphasis = self.doc.display.group_emphasis;
        doc.display.grain_direction = self.design_view_defaults()
            .map_or(self.doc.display.grain_direction, |view| view.grain_direction);
        doc.display.design_exploded = self.doc.display.design_exploded;
        doc.display.check_markers = self.doc.display.check_markers;
        doc.display.check_x_ray = self.doc.display.check_x_ray;
        self.checks.reset_project();
        doc.display.router_preview = self.doc.display.router_preview;
        doc.display.environment_horizon = self.doc.display.environment_horizon;
        doc.display.ground_shadow = self.doc.display.ground_shadow;
        doc.display.tool_tooltips = self.doc.display.tool_tooltips;
        doc.display.drawing_part_indicators = self.doc.display.drawing_part_indicators;
        doc.display.show_relationships = self.doc.display.show_relationships;
        // Snapping targets are app preferences, including when an older project
        // carries the former geometry master switch in its document.
        doc.snap_to_geometry = self.snap_to_edge
            || self.snap_to_face
            || self.snap_to_face_center
            || self.snap_to_measurements;
        if let Some((_, paint_target)) = self.tool_before_materials.take() {
            self.paint_target = paint_target;
        }
        let joinery_orbit = self.joinery.orbit;
        self.set_tool(Tool::Select);
        egui::DragAndDrop::clear_payload(ctx);
        storage::invalidate_selection_source();
        self.drawings.reset_document();
        self.constraint_point = None;
        self.pending_relation = None;
        self.picked_part_primitive = None;
        self.relationships = None;
        self.doc = doc;
        self.doc_epoch += 1;
        self.view_transition = None;
        self.touch_zoom = Default::default();
        self.trackpad_swipe = None;
        self.selected = Self::restore_document_selection(&mut self.doc);
        self.restore_initial_section_selection();
        self.project.cut_scope = None;
        self.project.cut_list = Default::default();
        self.joinery_dialog = Default::default();
        if self.main_section == MainSection::Joinery {
            self.joinery.orbit = joinery_orbit;
            self.resume_joinery_view(ctx);
        }
        self.outliner_anchor = None;
        self.hover = None;
        self.context_position = None;
        self.object_creation = None;
        self.object_rename = None;
        self.new_tag_name.clear();
        self.tag_rename = None;
        self.help = false;
        self.about = false;
        self.entity_cache = renderer::EntityCache::default();
        self.face_cache = renderer::FaceCache::default();
        self.picking_cache = crate::picking::PickingCache::default();
        self.paste_face_cache = renderer::FaceCache::default();
        self.changed(ctx);
        self.project.path = path;
        self.remember_project_file();
        self.sync_stock_materials(ctx);
        self.project.modified = false;
        self.project.confirm = None;
        self.project.after_save = None;
        self.project.error = None;
        self.project.workshop_labels_selection = None;
        let screenshot_settings = std::mem::take(&mut self.screenshot.settings);
        self.screenshot = screenshot_dialog::ScreenshotDialog::default();
        self.screenshot.settings = screenshot_settings;
        self.save_error = None;
        self.storage_recovery = false;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    pub(super) fn request_project(&mut self, action: Action, ctx: &egui::Context) {
        if self.project.blocked() {
            return;
        }
        if self.project.modified {
            self.project.confirm = Some(action);
        } else {
            self.perform_project(action, ctx);
        }
    }

    fn perform_project(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            #[cfg(not(target_arch = "wasm32"))]
            Action::OpenPath(path) => {
                self.project.operation = Operation::Open;
                self.project.pending = Some(project_files::open_path(ctx, path));
            }
            Action::New => {
                self.new_model(ctx);
                self.project.start_open = true;
            }
            Action::Open => {
                self.project.operation = Operation::Open;
                self.project.pending = Some(project_files::open(ctx));
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Recent(index) => {
                let Some(entry) = self.project.recent.get(index).cloned() else { return; };
                if let Some(path) = entry.path {
                    self.project.operation = Operation::Open;
                    self.project.pending = Some(project_files::open_path(ctx, path));
                    return;
                }
                if entry.browser_file.is_some() {
                    self.say(ctx, &tr!("projects.reselect_to_reopen_this_browser_file", entry.name));
                    self.perform_project(Action::Open, ctx);
                } else if let Some((server, id)) = entry.server {
                    if server.trim_end_matches('/') != self.account.server.trim_end_matches('/') {
                        self.project.error = Some(tr!("projects.this_project_belongs_to_connect_to_that_server", server = server));
                    } else {
                        self.sharing.preferences.invitation = id;
                        self.sharing.preferences.open = true;
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::RestartForUpdate => self.restart_for_update(ctx),
        }
    }

    pub(super) fn import_model(&mut self, ctx: &egui::Context) {
        if self.project.blocked() {
            return;
        }
        self.project.operation = Operation::Import;
        self.project.pending = Some(project_files::import(
            ctx,
            self.doc.model.clone(),
            self.project.import_format.clone(),
        ));
    }

    pub(super) fn export_model(&mut self, ctx: &egui::Context) {
        if self.project.blocked() {
            return;
        }
        if self.project.export_stl {
            self.project.export_scale_open = true;
            return;
        }
        self.export_model_at_scale(ctx, 1.);
    }

    pub(super) fn export_model_at_scale(&mut self, ctx: &egui::Context, scale: f64) {
        if self.project.blocked() {
            return;
        }
        let geometry=self.doc.model.evaluate_joinery();
        if !geometry.errors.is_empty() {
            let errors = geometry.errors.into_iter().map(|(id, error)| {
                if self.doc.model.routes.contains_key(&id) {
                    tr!("router.suspended", id = id, error = error)
                } else {
                    tr!("projects.wood_joint", id = id, error = error)
                }
            }).collect::<Vec<_>>();
            self.project.error = Some(errors.join(tr!("projects.joint_error_separator")));
            return;
        }
        match if self.project.export_stl {
            if scale == 1. {
                crate::mesh_exchange::export_stl(&geometry.model)
            } else {
                crate::mesh_exchange::export_stl_scaled(&geometry.model, scale)
            }
        } else {
            crate::interchange::export_obj(&geometry.model).map(String::into_bytes)
        } {
            Ok(contents) => {
                self.project.operation = Operation::Export;
                self.project.pending = Some(project_files::export(
                    ctx,
                    self.doc.name.clone(),
                    contents,
                    self.project.export_stl,
                ));
            }
            Err(error) => self.project.error = Some(error),
        }
    }

    /// The parts a cut report limited to the selection covers. Selecting parts from the
    /// Cut list stage keeps the scope it had, so the list does not shrink to the click.
    pub(super) fn cut_scope(&self) -> &BTreeSet<u64> {
        self.project.cut_scope.as_ref().unwrap_or(&self.selected)
    }

    pub(super) fn cut_report_selection(&self) -> bool {
        // Restoring a highlighted part on re-entry must not silently filter the report.
        self.project.cutting_plan_selection_preference == Some(true) && !self.cut_scope().is_empty()
    }

    #[allow(dead_code, reason = "Retained after removing its Tools menu entry")]
    pub(super) fn prepare_cut_report(&mut self, report: CutReport, ctx: &egui::Context) {
        if self.project.blocked() {
            return;
        }
        match report {
            CutReport::CuttingPlan => {
                self.switch_section_selection(MainSection::CutList, false, ctx);
            }
            CutReport::WorkshopLabels => {
                self.project.workshop_labels_selection = Some(self.cut_report_selection());
            }
        }
    }

    pub(super) fn export_cut_report(&mut self, ctx: &egui::Context, report: CutReport, selection: bool) {
        self.queue_pdf_export(ctx, pdf_export::Kind::CutReport(report, selection));
    }

    pub(super) fn queue_pdf_export(&mut self, ctx: &egui::Context, kind: pdf_export::Kind) {
        if self.project.blocked() { return; }
        // Reserve before any asynchronous work so browser popup permission is
        // still available. The viewer itself also displays a preparing message.
        let viewer = match project_files::PdfViewer::reserve() {
            Ok(viewer) => viewer,
            Err(error) => { self.project.error = Some(error); return; }
        };
        self.project.operation = match kind {
            pdf_export::Kind::WorkshopPlan(_) => Operation::WorkshopPlanPdf,
            pdf_export::Kind::Estimates | pdf_export::Kind::Breakdown | pdf_export::Kind::Quote(_) => Operation::EstimatePdf,
            pdf_export::Kind::CutReport(report, _) => Operation::CutReport(report),
        };
        let request = match kind {
            pdf_export::Kind::WorkshopPlan(sections) => pdf_export::Request::WorkshopPlan { name: self.doc.name.clone(), language: self.general_settings.language.clone(), sections },
            pdf_export::Kind::Quote(sheet) => pdf_export::Request::Quote {language:self.general_settings.language.clone(), sheet},
            pdf_export::Kind::Estimates => pdf_export::Request::Estimates(self.estimate_pdf_input(ctx)),
            pdf_export::Kind::Breakdown => pdf_export::Request::Breakdown {
                language: self.general_settings.language.clone(),
                input: self.estimate_pdf_input(ctx),
            },
            pdf_export::Kind::CutReport(report, selection) => {
                let selected = if selection { self.cut_scope().clone() } else { BTreeSet::new() };
                if selection && selected.is_empty() {
                    self.project.error = Some(tr!("projects.select_at_least_one_part_or_choose_the").into());
                    return;
                }
                self.document_revision(ctx);
                pdf_export::Request::CutReport {
                    report, name: self.doc.name.clone(), model: self.document_model.shared(),
                    selected, layout: self.project.cutting_plan_layout, units: self.doc.display.units,
                    stock_units: self.general_settings.stock.stock_units(),
                }
            }
        };
        self.project.pending = Some(pdf_export::start(
            ctx, self.doc.name.clone(), request, viewer, &self.general_settings.language,
        ));
        ctx.request_repaint();
    }

    pub(super) fn save_project(&mut self, ctx: &egui::Context, save_as: bool) {
        if self.shared_save_check(ctx, save_as) {
            return;
        }
        self.save_project_checked(ctx, save_as);
    }

    pub(super) fn save_project_checked(&mut self, ctx: &egui::Context, save_as: bool) {
        if self.project.blocked() {
            return;
        }
        self.sync_stock_materials(ctx);
        self.sync_section_state();
        if let Some(link) = &mut self.doc.shared_project {
            link.file_updated_at = sharing::now_timestamp();
        }
        let contents = match serde_json::to_string(&self.doc) {
            Ok(contents) => contents,
            Err(error) => {
                self.project.error = Some(tr!("projects.could_not_save_project", error = error));
                self.project.after_save = None;
                return;
            }
        };
        let path = if save_as {
            None
        } else {
            self.project.path.clone()
        };
        self.project.snapshot = Some(contents.clone());
        self.project.operation = Operation::Save;
        if let Some((device, queue)) = &self.screenshot_gpu {
            let settings = crate::screenshots::Settings {
                views: [true, false, false, false, false, false, false, false],
                ..Default::default()
            };
            let retained = (self.render_model.revision() != 0
                && self.doc.model.connections.is_empty()
                && self.history_preview.is_none() && self.modeling.is_none()
                && self.joint_highlight_preview_key().is_none())
                .then(|| self.scene_cache.capture_resident(
                    &super::screenshot_dialog::capture_display(&self.doc, Appearance::of(ctx)),
                    self.render_model.shared(), self.render_model.revision(),
                )).flatten().map(|scene| (scene, crate::screenshots::visible_points_with_entities(&self.doc.model, &self.entity_cache)));
            match super::screenshot_dialog::Capture::with_scene(
                device, queue, ctx, &self.doc, &settings, false, retained,
            ) {
                Ok(capture) => {
                    #[cfg(target_arch = "wasm32")]
                    { self.project.pending = Some(project_files::save_preview(ctx, path, self.doc.name.clone(), contents, capture)); }
                    #[cfg(not(target_arch = "wasm32"))]
                    { self.project.preview_save = Some((capture, path, contents)); }
                    ctx.request_repaint();
                    return;
                }
                Err(error) => {
                    self.project.error = Some(tr!("projects.could_not_capture_preview", error = error));
                    self.project.after_save = None;
                    self.project.snapshot = None;
                    return;
                }
            }
        }
        self.project.pending = Some(project_files::save(ctx, path, self.doc.name.clone(), contents));
    }

    fn remember_project_file(&mut self) {
        self.project.disk_stamp = self.project.path.as_deref().and_then(file_stamp);
        self.project.disk_hash = self.project.path.as_deref().and_then(file_hash);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn viewport_interaction_active(&self, ctx: &egui::Context) -> bool {
        self.gesture.is_some()
            || self.drawing.is_some()
            || self.modeling.is_some()
            || self.paste_preview.is_some()
            || self.section_drag.is_some()
            || self.text_editor.is_some()
            || self.object_creation.is_some()
            || self.object_rename.is_some()
            || ctx.egui_wants_keyboard_input()
            || ctx.input(|input| input.pointer.any_down())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_external_file(&mut self, ctx: &egui::Context) {
        let Some(path) = self.project.path.clone() else {
            return;
        };
        ctx.request_repaint_after(EXTERNAL_CHECK_INTERVAL);
        if self.project.external_checked.is_some_and(|checked| checked.elapsed() < EXTERNAL_CHECK_INTERVAL) {
            return;
        }
        self.project.external_checked = Some(std::time::Instant::now());
        if self.project.blocked() || self.viewport_interaction_active(ctx) {
            return;
        }
        let stamp = file_stamp(&path);
        if stamp.is_none() || stamp == self.project.disk_stamp {
            return;
        }
        self.project.disk_stamp = stamp;
        // Touching a file or saving identical bytes must not count as a change. An
        // unreadable write keeps the document; the next write to the file retries.
        let hash = file_hash(&path);
        if hash.is_none() || hash == self.project.disk_hash {
            return;
        }
        self.project.disk_hash = hash;
        if self.project.modified {
            self.project.external_change = true;
        } else {
            self.reload_project(ctx, path);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn reload_project(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.project.operation = Operation::Reload;
        self.project.pending = Some(project_files::open_path(ctx, path));
    }

    pub(super) fn poll_project(&mut self, ctx: &egui::Context) {
        if let Some((mut capture, path, contents)) = self.project.preview_save.take() {
            match capture.poll(ctx) {
                Ok(None) => {
                    self.project.preview_save = Some((capture, path, contents));
                    ctx.request_repaint_after(Duration::from_millis(16));
                    return;
                }
                result => {
                    let contents = match result.and_then(|pages| {
                        let page = pages.and_then(|pages| pages.into_iter().next())
                            .ok_or(tr!("project_files.empty_preview"))?;
                        project_files::with_preview(&contents, page)
                    }) {
                        Ok(contents) => contents,
                        Err(error) => {
                            self.project.error = Some(tr!("projects.could_not_capture_preview", error = error));
                            self.project.after_save = None;
                            self.project.snapshot = None;
                            return;
                        }
                    };
                    self.project.pending = Some(project_files::save(ctx, path, self.doc.name.clone(), contents));
                }
            }
        }
        let Some(pending) = &self.project.pending else {
            return;
        };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(tr!("projects.the_file_operation_did_not_complete").into()),
        };
        self.project.pending = None;
        let operation = self.project.operation;
        self.project.operation = Operation::Open;
        let snapshot = self.project.snapshot.take();
        let (result, browser_file) = match result {
            #[cfg(target_arch = "wasm32")]
            Ok(Outcome::BrowserOpened(doc, name, identity, preview)) => (Ok(Outcome::Opened(doc, None, preview)), Some((name, identity))),
            other => (other, None),
        };
        match result {
            #[cfg(target_arch = "wasm32")]
            Ok(Outcome::Template(doc, name)) => self.open_template(*doc, name, ctx),
            Ok(Outcome::Opened(mut doc, path, preview)) => {
                #[cfg(not(target_arch = "wasm32"))]
                let reloading = matches!(operation, Operation::Reload);
                #[cfg(target_arch = "wasm32")]
                let reloading = false;
                if reloading {
                    self.sync_section_state();
                    doc.camera = self.doc.camera.clone();
                    doc.orbit_focus = self.doc.orbit_focus;
                    doc.section_selections.clone_from(&self.doc.section_selections);
                }
                self.replace_project(*doc, path, ctx);
                if !reloading {
                    self.remember_recent_preview(browser_file, preview);
                }
                self.say(
                    ctx,
                    if reloading {
                        tr!("projects.project_reloaded_from_disk")
                    } else {
                        tr!("projects.project_opened")
                    },
                );
            }
            Ok(Outcome::Saved(path, preview)) => {
                let downloaded = cfg!(target_arch = "wasm32") && path.is_none();
                let modified = serde_json::to_string(&self.doc).ok() != snapshot;
                if let Some(path) = &path {
                    if self.doc.shared_project.is_none() {
                        project_files::set_document_name(&mut self.doc, path);
                    }
                    self.changed(ctx);
                }
                self.project.path = path;
                self.remember_project_file();
                let browser_file = downloaded.then(|| {
                    let name = project_files::file_name(&self.doc.name);
                    (name.clone(), name)
                });
                self.remember_recent_preview(browser_file, preview);
                self.project.modified = modified;
                self.say(
                    ctx,
                    if downloaded {
                        tr!("projects.project_download_started")
                    } else {
                        tr!("projects.project_saved")
                    },
                );
                if let Some(action) = self.project.after_save.take() {
                    if !self.project.modified {
                        self.perform_project(action, ctx);
                    }
                }
            }
            Ok(Outcome::Imported { model, selected, recovered }) => {
                if self.project.start_open {
                    self.main_section = MainSection::Design;
                    self.doc.display.units = self.general_settings.default_units;
                    self.project.start_open = false;
                }
                let before = std::mem::replace(&mut self.doc.model, *model);
                self.set_tool(Tool::Select);
                self.selected = selected;
                self.finish_edit(
                    if self.project.import_format == "skp" {
                        tr!("projects.import_sketchup")
                    } else {
                        tr!("projects.import_geometry")
                    },
                    before,
                    ctx,
                );
                self.fit(ctx);
                self.say(ctx, if recovered {
                    tr!("projects.geometry_recovered_from_a_damaged_sketchup_archive")
                } else {
                    tr!("projects.geometry_imported_as_editable_groups")
                });
            }
            Ok(Outcome::Exported) => self.say(
                ctx,
                match (operation, cfg!(target_arch = "wasm32")) {
                    (Operation::CutReport(CutReport::CuttingPlan), true) => {
                        tr!("projects.cutting_plan_pdf_opened_in_a_new_tab")
                    }
                    (Operation::CutReport(CutReport::CuttingPlan), false) => {
                        tr!("projects.cutting_plan_pdf_saved_and_opened")
                    }
                    (Operation::CutReport(CutReport::WorkshopLabels), true) => {
                        tr!("projects.workshop_labels_pdf_opened_in_a_new_tab")
                    }
                    (Operation::CutReport(CutReport::WorkshopLabels), false) => {
                        tr!("projects.workshop_labels_pdf_saved_and_opened")
                    }
                    (Operation::DrawingsPdf, _) => tr!("drawings.exported"),
                    (Operation::WorkshopPlanPdf, _) => tr!("plan.exported"),
                    (Operation::EstimatePdf, true) => tr!("projects.estimates_pdf_opened"),
                    (Operation::EstimatePdf, false) => tr!("projects.estimates_pdf_saved"),
                    (Operation::Screenshot, true) => tr!("projects.screenshot_download_started"),
                    (Operation::Screenshot, false) => tr!("projects.screenshot_exported"),
                    (_, true) => tr!("projects.geometry_download_started"),
                    (_, false) => tr!("projects.geometry_exported"),
                },
            ),
            #[cfg(target_arch = "wasm32")]
            Ok(Outcome::BrowserOpened(..)) => unreachable!(),
            Ok(Outcome::Cancelled) => self.project.after_save = None,
            // A reload can read a file another program is still writing. Keep the
            // current document; the next change to the file retries.
            #[cfg(not(target_arch = "wasm32"))]
            Err(_) if matches!(operation, Operation::Reload) => {}
            Err(error) => {
                self.project.after_save = None;
                self.project.error = Some(tr!("projects.could_not_complete_file_operation", error = error));
            }
        }
    }

    /// The scope of the workshop labels. The Cut list stage has its own layout options.
    pub(super) fn cut_report_controls(&mut self, ui: &mut egui::Ui, selection: &mut bool) {
        // Parts selected from the Cut list stage can become the new scope.
        ui.add_enabled_ui(!self.cut_scope().is_empty() || !self.selected.is_empty(), |ui| {
            ui.radio_value(
                selection,
                true,
                tr!("projects.selected_parts_assemblies_visible_only"),
            );
        });
        ui.radio_value(selection, false, tr!("projects.whole_project_visible_only"));
        ui.add_space(10.);
        ui.text_weak(tr!(
            "projects.only_visible_parts_with_assigned_stock_materials_are"
        ));
    }

    pub(super) fn project_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut selection) = self.project.workshop_labels_selection {
            let selection_before = selection;
            let report = CutReport::WorkshopLabels;
            let response = Modal::new("workshop_labels", 480.).show(ctx, |modal| {
                modal.header(|ui| {
                    ui.text_heading(tr!("projects.workshop_labels"));
                    ui.text_weak(tr!("projects.create_one_label_per_piece_with_its_cutting"));
                });
                modal.body(|ui| self.cut_report_controls(ui, &mut selection));
                modal.footer(|ui| {
                    if ui.button(tr!("common.cancel")).clicked() { Some(false) }
                    else if primary_button(ui, tr!("projects.generate_pdf"), true).clicked() { Some(true) }
                    else { None }
                })
            });
            if selection != selection_before {
                self.project.cutting_plan_selection_preference = Some(selection);
            }
            if let Some(generate) = response.inner {
                self.project.workshop_labels_selection = None;
                if generate {
                    self.export_cut_report(ctx, report, selection);
                }
            } else if response.should_close() {
                self.project.workshop_labels_selection = None;
            } else {
                self.project.workshop_labels_selection = Some(selection);
            }
        }
        if self.project.pending.is_some() || self.project.preview_save.is_some() {
            Modal::new("project_file_pending", 360.)
                .dismissible(false)
                .show(ctx, |modal| {
                    modal.header(|ui| {
                        ui.text_heading(tr!("projects.project_file"));
                    });
                    modal.body(|ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.text_label(match self.project.operation {
                                Operation::Open => tr!("projects.opening_project"),
                                #[cfg(not(target_arch = "wasm32"))]
                                Operation::Reload => tr!("projects.opening_project"),
                                Operation::Save => tr!("projects.saving_project"),
                                Operation::Import => tr!("projects.importing_geometry"),
                                Operation::Export => tr!("projects.exporting_geometry"),
                                Operation::CutReport(CutReport::CuttingPlan) => tr!("projects.preparing_cutting_plan_pdf"),
                                Operation::CutReport(CutReport::WorkshopLabels) => tr!("projects.preparing_workshop_labels_pdf"),
                                Operation::Screenshot => tr!("projects.exporting_screenshot"),
                                Operation::DrawingsPdf => tr!("project_files.preparing_pdf"),
                                Operation::WorkshopPlanPdf => tr!("plan.print"),
                                Operation::EstimatePdf => tr!("projects.preparing_estimates_pdf"),
                            });
                            if let Some((page,total)) = self.drawings.export_progress() {
                                ui.text_weak(format!("{page} / {total}"));
                            }
                        });
                    });
                    modal.footer(|ui| {
                        ui.text_weak(tr!("projects.please_wait"));
                    });
                });
        }
        if let Some(action) = self.project.confirm.clone() {
            let response = Modal::new("project_unsaved", 480.).show(ctx, |modal| {
                modal.header(|ui| {
                    ui.text_heading(tr!("projects.save_project_changes"));
                });
                modal.body(|ui| {
                    ui.text_label(tr!(
                        "projects.save_changes_to_as_a_project_file_before",
                        self.doc.name
                    ));
                });
                modal.footer(|ui| {
                    if ui.button(tr!("common.cancel")).clicked() {
                        Some(2)
                    } else if primary_button(ui, tr!("common.save"), true).clicked() {
                        Some(0)
                    } else if ui
                        .button(match action {
                            #[cfg(not(target_arch = "wasm32"))]
                            Action::RestartForUpdate if self.general_settings.autosave => {
                                tr!("projects.restart_with_local_recovery")
                            }
                            _ => tr!("projects.discard_changes"),
                        })
                        .clicked()
                    {
                        Some(1)
                    } else {
                        None
                    }
                })
            });
            if let Some(choice) = response.inner {
                self.project.confirm = None;
                match choice {
                    0 => {
                        self.project.after_save = Some(action);
                        self.save_project(ctx, false);
                    }
                    1 => self.perform_project(action, ctx),
                    _ => {}
                }
            } else if response.should_close() {
                self.project.confirm = None;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.project.external_change {
            let response = Modal::new("project_external_change", 480.).show(ctx, |modal| {
                modal.header(|ui| {
                    ui.text_heading(tr!("projects.project_changed_on_disk_title"));
                });
                modal.body(|ui| {
                    ui.text_label(tr!("projects.project_changed_on_disk", name = self.doc.name));
                });
                modal.footer(|ui| {
                    if primary_button(ui, tr!("projects.keep_my_changes"), true).clicked() {
                        Some(false)
                    } else if ui.button(tr!("projects.reload_from_disk")).clicked() {
                        Some(true)
                    } else {
                        None
                    }
                })
            });
            if let Some(reload) = response.inner {
                self.project.external_change = false;
                if let (true, Some(path)) = (reload, self.project.path.clone()) {
                    self.reload_project(ctx, path);
                }
            } else if response.should_close() {
                self.project.external_change = false;
            }
        }
        if let Some(error) = &self.project.error {
            let response = Modal::new("project_file_error", 480.).show(ctx, |modal| {
                modal.header(|ui| {
                    ui.text_heading(tr!("projects.project_file"));
                });
                modal.body(|ui| {
                    ui.text_label(error);
                });
                modal.footer(|ui| primary_button(ui, "OK", true).clicked())
            });
            if response.inner || response.should_close() {
                self.project.error = None;
            }
        }
    }
}

#[cfg(test)]
mod recent_tests {
    use super::*;

    #[test]
    fn recent_projects_deduplicate_move_to_front_and_cap_at_ten() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for index in 0..12 {
            app.project.path = Some(format!("project-{index}.benchup").into());
            app.remember_recent_project(None);
        }
        assert_eq!(app.project.recent.len(), 10);
        app.project.path = Some("project-5.bup".into());
        app.remember_recent_project(None);
        assert_eq!(app.project.recent.len(), 10);
        assert!(app.project.recent[0].path.as_ref().unwrap().ends_with("project-5.bup"));
        assert_ne!(app.project.recent[0].description(), app.project.recent[1].description());
    }

    #[test]
    fn browser_and_server_sources_are_distinct() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.remember_recent_project(Some(("model.bup".into(), "model.bup:100:1".into())));
        app.remember_recent_project(Some(("model.bup".into(), "model.bup:100:1".into())));
        assert_eq!(app.project.recent.len(), 1);
        app.doc.shared_project = Some(benchup_core::SharedProject {
            server: "https://example.test".into(), id: "project".into(),
            revision: 1, server_updated_at: 0, file_updated_at: 0,
        });
        app.remember_recent_project(None);
        assert_eq!(app.project.recent.len(), 2);
        assert!(app.project.recent[1].description().contains("reselect"));
    }
}
