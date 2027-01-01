//! Workshop sequence derived from the same visible pieces and marks as the cut list.
use super::*;
use std::collections::BTreeMap;

pub(super) const SEARCH_ID: &str = "plan/search";
use crate::cutting_plan::{CutReport, CutView, piece_mark};
use benchup_core::{connections::ConnectionOperation, document::PlanStep};
use serde::{Deserialize, Serialize};
use sidebar::{DockSection, InspectorSide, SectionContents};

#[path = "plan_agent.rs"]
mod agent;
pub(super) use agent::AgentPlan;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Section {
    Steps,
    Workshop,
    // Retained for layouts saved before report actions moved to the footer.
    Reports,
    Stock,
}

impl DockSection for Section {
    type Visibility = ();
    const SECTIONS: &'static [Self] = &[Self::Steps, Self::Workshop, Self::Reports, Self::Stock];
    const ID_SALT: &'static str = "plan";
    fn index(self) -> usize {
        self as usize
    }
    fn key(self) -> &'static str {
        match self {
            Self::Steps => "plan_steps",
            Self::Workshop => "plan_workshop",
            Self::Reports => "plan_reports",
            Self::Stock => "plan_stock",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Steps => tr!("plan.steps"),
            Self::Workshop => tr!("plan.workshop"),
            Self::Reports => tr!("plan.reports"),
            Self::Stock => tr!("cutting_view.stock_to_buy"),
        }
    }
    fn visible(self, _: ()) -> bool {
        self != Self::Reports
    }
    fn default_open(self) -> bool {
        true
    }
    fn default_side(self) -> InspectorSide {
        match self {
            Self::Steps => InspectorSide::Left,
            _ => InspectorSide::Right,
        }
    }
    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "plan/left",
            InspectorSide::Right => "plan/right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ShopTool {
    Measure,
    Saw,
    TrackSaw,
    Router,
    Clamps,
}
impl ShopTool {
    fn title(self) -> &'static str {
        match self {
            Self::Measure => tr!("plan.tape"),
            Self::TrackSaw => tr!("plan.track_saw"),
            Self::Saw => tr!("plan.hand_saw"),
            Self::Router => tr!("router.router"),
            Self::Clamps => tr!("plan.clamps"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    step_filter: String,
    step: PlanStep,
    tools_view: bool,
    guided_cut: bool,
    // None preserves a manually chosen method in older workspaces.
    #[serde(default)]
    ideal_tools: Option<bool>,
    available: BTreeSet<ShopTool>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            step_filter: String::new(),
            step: PlanStep::default(),
            tools_view: false,
            guided_cut: false,
            ideal_tools: Some(false),
            available: BTreeSet::new(),
        }
    }
}

impl Preferences {
    fn guided(&self) -> bool {
        match self.ideal_tools {
            None => self.guided_cut,
            Some(true) => true,
            Some(false) => self.available.contains(&ShopTool::TrackSaw),
        }
    }
}

struct Step {
    kind: PlanStep,
    rows: Vec<String>,
}
impl Step {
    fn title(&self) -> &'static str {
        match self.kind {
            PlanStep::Stock => tr!("plan.stock"),
            PlanStep::Cut => tr!("plan.cut"),
            PlanStep::Rout => tr!("time_estimates.router_task"),
            PlanStep::Join => tr!("app.main_section.joinery"),
            PlanStep::Finish => tr!("time_estimates.finishing"),
            PlanStep::Assemble => tr!("plan.assemble"),
        }
    }
    fn instruction(&self, guided_cut: bool) -> &'static str {
        match self.kind {
            PlanStep::Stock => tr!("plan.stock_help"),
            PlanStep::Cut if guided_cut => tr!("plan.guided_help"),
            PlanStep::Cut => tr!("plan.cut_help"),
            PlanStep::Rout => tr!("plan.rout_help"),
            PlanStep::Join => tr!("plan.join_help"),
            PlanStep::Finish => tr!("plan.finish_help"),
            PlanStep::Assemble => tr!("plan.assemble_help"),
        }
    }
    fn tools(&self, guided_cut: bool) -> &'static [ShopTool] {
        use ShopTool::*;
        match self.kind {
            PlanStep::Stock => &[Measure],
            PlanStep::Cut if guided_cut => &[Measure, TrackSaw],
            PlanStep::Cut => &[Measure, Saw],
            PlanStep::Rout => &[Router],
            PlanStep::Finish => &[],
            PlanStep::Join | PlanStep::Assemble => &[Clamps],
        }
    }
}

fn steps(
    model: &Model,
    view: Option<&CutView>,
    catalog: &stock_settings::Settings,
    joints_rate: &time_estimates::JoineryRates,
    router_rate: time_estimates::RouterRates,
    units: benchup_core::UnitSettings,
) -> Vec<Step> {
    let mut stock = Vec::new();
    let mut blanks = Vec::new();
    if let Some(view) = view {
        for section in &view.sections {
            stock.push(format!(
                "{} · {} · {}",
                section.material.name,
                cutting_view::dimensions(section.material.dimensions, units),
                catalog.stock_unit(section).count(section.sheets())
            ));
            if section.excluded() > 0 {
                stock.push(
                    tr!("cutting_plan.stock_count_covers_fitting_cuts_only_oversized_cuts").into(),
                );
            }
            for row in &section.rows {
                blanks.push(format!(
                    "{} · {} · {} · {} · {}",
                    piece_mark(row.mark),
                    row.names.join(", "),
                    section.material.name,
                    cutting_view::dimensions(row.dimensions, units),
                    tr!("common.pieces", count = row.quantity)
                ));
            }
        }
        if view.skipped > 0 {
            stock.push(tr!("cutting_plan.omitted_items", count = view.skipped));
        }
    }
    let mut profiles = Vec::new();
    let mut bits = BTreeSet::new();
    let mut meters = 0.;
    for (&edge, route) in &model.routes {
        if route.profile == benchup_core::router::Profile::None || model.is_hidden(edge) {
            continue;
        }
        let Some(path) = model.edges.get(&edge) else {
            continue;
        };
        bits.insert(route.title());
        meters += model.edge_length(path);
        let name = model
            .parent(edge)
            .and_then(|id| model.objects.get(&id))
            .map(|o| o.name.as_str())
            .unwrap_or("");
        profiles.push(format!(
            "{} · {} #{edge} · {} · {}",
            name,
            tr!("outliner.edge"),
            route.title(),
            tr!(
                "plan.depth",
                value = units.format_workshop_length(route.depth)
            )
        ));
    }
    if !profiles.is_empty() {
        profiles.insert(
            0,
            format!(
                "{} · {}",
                tr!("time_estimates.hands_on_work"),
                time_estimates::format_minutes(router_rate.work_minutes(bits.len(), meters))
            ),
        );
    }
    let mut joints = Vec::new();
    let mut assembly = Vec::new();
    for connection in model.connections.values() {
        if connection.members.iter().any(|&id| model.is_hidden(id)) {
            continue;
        }
        let [a, b] = connection.members.map(|id| {
            model
                .objects
                .get(&id)
                .map(|o| o.name.clone())
                .unwrap_or_else(|| format!("#{id}"))
        });
        let operation: String = match &connection.operation {
            ConnectionOperation::Fasteners(set) => set.kind.label().into(),
            ConnectionOperation::Joinery(set) => {
                joints.push(format!(
                    "{a} / {b} · {} · {}",
                    set.kind.label(),
                    time_estimates::format_minutes(joints_rate.minutes(set.kind))
                ));
                set.kind.label().into()
            }
        };
        assembly.push(format!("{a} / {b} · {operation}"));
    }
    [
        (PlanStep::Stock, stock),
        (PlanStep::Cut, blanks),
        (PlanStep::Rout, profiles),
        (PlanStep::Join, joints),
        (PlanStep::Assemble, assembly),
    ]
    .into_iter()
    .filter(|(_, rows)| !rows.is_empty())
    .map(|(kind, rows)| Step { kind, rows })
    .collect()
}

fn printable(steps: &[Step], model: &Model, options: &Preferences) -> Vec<(String, Vec<String>)> {
    steps
        .iter()
        .map(|step| {
            let guided = options.guided();
            let mut lines = vec![step.instruction(guided).to_owned()];
            let tools = step
                .tools(guided)
                .iter()
                .map(|t| {
                    format!(
                        "{} {}",
                        if options.available.contains(t) {
                            "[x]"
                        } else {
                            "[ ]"
                        },
                        t.title()
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !tools.is_empty() {
                lines.push(format!("{} · {tools}", tr!("app.tools")));
            }
            lines.extend(step.rows.iter().cloned());
            (
                format!(
                    "{}  {}",
                    if model.plan_progress.get(&step.kind) == Some(&true) {
                        "[x]"
                    } else {
                        "[ ]"
                    },
                    step.title()
                ),
                lines,
            )
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Cache {
    preview_stamp: Option<(u64, Appearance, f32, benchup_core::DisplaySettings)>,
    capture: Option<screenshot_dialog::Capture>,
    image: Option<egui::TextureHandle>,
    preview_error: Option<String>,
    duration: time_estimates::Duration,
    recipe: time_estimates::Settings,
    joints_rate: time_estimates::JoineryRates,
    router_rate: time_estimates::RouterRates,
    wood: Vec<stock_settings::Stock>,
    stock_colors: Vec<Color32>,
    key: Option<(
        u64,
        crate::cutting_layout::Settings,
        benchup_core::i18n::Language,
        benchup_core::UnitSettings,
        bool,
    )>,
    steps: Vec<Step>,
}

const MODEL_PREVIEW_SIZE: Vec2 = egui::vec2(300., 204.);

impl Cache {
    fn update_preview(&mut self, app: &BenchUpApp, ctx: &egui::Context, revision: u64) {
        let Some((device, queue)) = app.screenshot_gpu.as_ref() else {
            return;
        };
        let appearance = Appearance::of(ctx);
        if !self
            .preview_stamp
            .as_ref()
            .is_some_and(|(r, d, p, s)| *r == revision && *d == appearance && *p == ctx.pixels_per_point() && *s == app.doc.display)
        {
            self.preview_stamp = Some((revision, appearance, ctx.pixels_per_point(), app.doc.display.clone()));
            self.image = None;
            self.preview_error = None;
            self.capture = match screenshot_dialog::Capture::model_preview(
                device, queue, ctx, &app.doc, MODEL_PREVIEW_SIZE,
            ) {
                Ok(job) => Some(job),
                Err(e) => {
                    self.preview_error = Some(e);
                    None
                }
            };
        }
        if let Some(job) = &mut self.capture {
            match job.poll(ctx) {
                Ok(None) => ctx.request_repaint_after(Duration::from_millis(16)),
                Ok(Some(views)) => {
                    if let Some(im) = views.first() {
                        self.image = Some(ctx.load_texture(
                            "plan-project",
                            egui::ColorImage::from_rgba_unmultiplied(
                                [im.width() as usize, im.height() as usize],
                                im.as_raw(),
                            ),
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    self.capture = None;
                }
                Err(e) => {
                    self.preview_error = Some(e);
                    self.capture = None;
                }
            }
        }
    }
}

fn stock_swatch(
    model: &Model,
    section: &crate::cutting_plan::MaterialSection,
    catalog: &stock_settings::Settings,
) -> Color32 {
    let objects = section
        .rows
        .iter()
        .flat_map(|row| row.objects.iter().flatten().copied())
        .collect();
    let mut counts = BTreeMap::new();
    for entity in model.expand_entities(&objects) {
        if let Some(&color) = model.face_colors.get(&entity) {
            *counts.entry(color).or_insert(0usize) += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|([r, g, b], _)| Color32::from_rgb(r, g, b))
        .unwrap_or_else(|| catalog.wood_color(section.material_id, &section.material))
}

fn badge(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let colors = Palette::for_ui(ui);
    let label = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::proportional(text_size::SMALL),
        colors.muted,
    );
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(label.size().x + 10., 17.), Sense::hover());
    ui.painter().rect_filled(rect, 5., colors.canvas);
    ui.painter()
        .galley(rect.center() - label.size() * 0.5, label, colors.muted);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    response
}

fn section_heading(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(semibold_text(title, text_size::VALUE));
        if !detail.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(detail).small().weak());
            });
        }
    });
}

fn wood_row(ui: &mut egui::Ui, units: benchup_core::UnitSettings, color: Color32, name: &str, dimensions: [u64; 3], detail: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(44., 30.), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 4, Palette::for_ui(ui).canvas);
        let length = egui::vec2(25., 12.);
        let depth = (dimensions[1] as f32 / dimensions[2].max(1) as f32 * 15.).clamp(4., 12.);
        let across = egui::vec2(depth, -depth * 0.6);
        let edge = egui::vec2(0., 2.5);
        let a = rect.center() - (length + across + edge) * 0.5;
        let b = a + length;
        let c = b + across;
        let d = a + across;
        for (vertices, tint) in [
            ([a, b, b + edge, a + edge], color.gamma_multiply(0.68)),
            ([b, c, c + edge, b + edge], color.gamma_multiply(0.78)),
            ([a, b, c, d], color),
        ] {
            p.add(egui::Shape::convex_polygon(
                vertices.to_vec(),
                tint,
                Stroke::NONE,
            ));
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.;
            ui.text_label(semibold_text(name, text_size::BODY));
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    cutting_view::dimensions(dimensions, units),
                    detail
                ))
                .size(text_size::SMALL)
                .color(Palette::for_ui(ui).muted),
            );
        });
    });
}

struct Panels<'a> {
    app: &'a mut BenchUpApp,
    steps: &'a [Step],
    duration: &'a time_estimates::Duration,
    stock_colors: &'a [Color32],
    image: Option<&'a egui::TextureHandle>,
    preview_error: Option<&'a str>,
    view: Option<&'a CutView>,
    active: usize,
    ready: bool,
    print: bool,
}
impl Panels<'_> {
    fn done(&self, step: &Step) -> bool {
        self.app.doc.model.plan_progress.get(&step.kind) == Some(&true)
    }
    fn select(&mut self, index: usize) {
        self.active = index;
        self.app.plan_options.step = self.steps[index].kind;
        self.app.plan_options.tools_view = false;
    }
    fn tool(&mut self, ui: &mut egui::Ui, tool: ShopTool) {
        let available = &mut self.app.plan_options.available;
        let mut has = available.contains(&tool);
        if ui.control_checkbox(&mut has, tool.title()).changed() {
            if has {
                available.insert(tool);
            } else {
                available.remove(&tool);
            }
        }
    }
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Palette::sidebar_fill(ui))
            .inner_margin(egui::Margin::symmetric(18, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let blocked = self.steps.iter().filter(|s| !self.done(s)
                    && s.tools(self.app.plan_options.guided()).iter().any(|t| !self.app.plan_options.available.contains(t))).count();
                let mut stats = format!("{}  {}     {}  {}", tr!("time_estimates.hands_on_work"),
                    time_estimates::format_minutes(self.duration.work), tr!("time_estimates.drying_waiting"),
                    time_estimates::format_minutes(self.duration.wait));
                if blocked > 0 {
                    stats.push_str(&format!("     {}", tr!("plan.missing_tools", count = blocked)));
                }
                let font = FontId::proportional(text_size::SECONDARY);
                let stats_width = ui.painter().layout_no_wrap(stats.clone(), font.clone(), Palette::for_ui(ui).muted).size().x;
                let stats_row = |ui: &mut egui::Ui| {
                    ui.label(RichText::new(&stats).font(font.clone()).weak())
                        .on_hover_text(tr!("time_estimates.time_includes_whole_project_joinery_sanding_finishing_and"));
                };
                let mut separate_stats = true;
                ui.horizontal_wrapped(|ui| {
                    workshop_controls::group(ui, |ui| {
                        for (tools_view, label, icon) in [
                            (false, tr!("plan.steps"), "cut_list"),
                            (true, tr!("app.tools"), "settings"),
                        ] {
                            let glyph = egui::Atom::paint(Vec2::splat(15.), move |ui, args| {
                                icons::sized_line_icon(
                                    ui.painter(),
                                    args.rect.center(),
                                    icon,
                                    Palette::for_ui(ui).muted,
                                    15.,
                                );
                            });
                            if ui
                                .add(egui::Button::selectable(
                                    self.app.plan_options.tools_view == tools_view,
                                    (glyph, label),
                                ))
                                .clicked()
                            {
                                self.app.plan_options.tools_view = tools_view;
                            }
                        }
                    });
                    ui.label(RichText::new(tr!("plan.plan_with")).size(text_size::SECONDARY).weak());
                    workshop_controls::group(ui, |ui| {
                        let colors = Palette::for_ui(ui);
                        for (mode, title) in [(false, tr!("plan.shop_only")), (true, tr!("plan.ideal_tools"))] {
                            let selected = self.app.plan_options.ideal_tools == Some(mode);
                            let text = RichText::new(title).color(if selected { colors.paper } else { colors.ink });
                            let mut button = egui::Button::selectable(selected, text);
                            if selected { button = button.fill(colors.ink); }
                            if ui.add(button).clicked() { self.app.plan_options.ideal_tools = Some(mode); }
                        }
                    });
                    let spare = ui.available_rect_before_wrap().width() - stats_width - ui.spacing().item_spacing.x;
                    if spare > 10. {
                        ui.add_space(spare - 2.);
                        stats_row(ui);
                        separate_stats = false;
                    }
                });
                if separate_stats { ui.horizontal_wrapped(stats_row); }
            });
    }
    fn content(&mut self, ui: &mut egui::Ui, message: Option<&str>) {
        if let Some(message) = message {
            ui.text_weak(message);
        }
        if self.steps.is_empty() {
            return;
        }
        if self.app.plan_options.tools_view {
            ui.heading(tr!("plan.workshop"));
            let required: BTreeSet<_> = self
                .steps
                .iter()
                .flat_map(|s| s.tools(self.app.plan_options.guided()).iter().copied())
                .collect();
            let available = required
                .intersection(&self.app.plan_options.available)
                .count();
            ui.text_weak(tr!("plan.ready", ready = available, total = required.len()));
            for tool in required {
                self.tool(ui, tool);
                let uses = self
                    .steps
                    .iter()
                    .filter(|s| s.tools(self.app.plan_options.guided()).contains(&tool))
                    .map(Step::title)
                    .collect::<Vec<_>>();
                ui.text_weak(uses.join(" · "));
                ui.separator();
            }
            return;
        }
        let step = &self.steps[self.active];
        ui.label(
            RichText::new(
                tr!(
                    "plan.position",
                    current = self.active + 1,
                    total = self.steps.len()
                )
                .to_uppercase(),
            )
            .size(text_size::SMALL)
            .weak()
            .semibold(),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(semibold_text(step.title(), text_size::TITLE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let done = self.done(step);
                let colors = Palette::for_ui(ui);
                let label = if done {
                    tr!("plan.done")
                } else {
                    tr!("plan.mark_done")
                };
                let button = icons::labeled_button(
                    "apply",
                    label,
                    if done { colors.green } else { colors.ink },
                )
                .selected(done)
                .stroke(Stroke::new(1., colors.border))
                .corner_radius(6);
                if ui.add(button).clicked() {
                    self.app.set_plan_done(ui.ctx(), step.kind, !done);
                }
                if ui
                    .add_enabled(self.active + 1 < self.steps.len(), egui::Button::new("›"))
                    .on_hover_text(tr!("plan.next"))
                    .clicked()
                {
                    self.select(self.active + 1);
                }
                if ui
                    .add_enabled(self.active > 0, egui::Button::new("‹"))
                    .on_hover_text(tr!("plan.previous"))
                    .clicked()
                {
                    self.select(self.active - 1);
                }
            });
        });
        let step = &self.steps[self.active];
        let tools = step.tools(self.app.plan_options.guided());
        ui.label(
            RichText::new(
                tools
                    .iter()
                    .map(|tool| tool.title())
                    .collect::<Vec<_>>()
                    .join(" · "),
            )
            .small()
            .weak(),
        );
        ui.add_space(5.);
        let colors = Palette::for_ui(ui);
        let card = egui::Frame::new()
            .fill(Palette::sidebar_fill(ui))
            .stroke(Stroke::new(1., colors.border))
            .corner_radius(10)
            .inner_margin(14);
        let width = ui.available_width();
        let stacked = width < 590.;
        let row_layout = if stacked {
            egui::Layout::top_down(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Min)
        };
        ui.with_layout(row_layout, |ui| {
            let card_width = if stacked { width } else { width * 0.67 };
            ui.spacing_mut().item_spacing.x = 12.;
            card.fill(Surfaces::for_ui(ui).plan_preview)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width((card_width - 30.).max(1.));
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), MODEL_PREVIEW_SIZE.y),
                        Sense::hover(),
                    );
                    if let Some(tex) = self.image {
                        let uv = Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.));
                        let sz = tex.size_vec2();
                        let fit = sz * (r.width() / sz.x).min(r.height() / sz.y);
                        ui.painter().image(
                            tex.id(),
                            Rect::from_center_size(r.center(), fit),
                            uv,
                            Color32::WHITE,
                        );
                    } else if let Some(message) = self.preview_error {
                        ui.label(message);
                    }
                    badge(ui, &self.app.doc.name);
                });
            });
            card.show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(
                        (if stacked {
                            width
                        } else {
                            width - card_width - 12.
                        } - 30.)
                            .max(1.),
                    );
                    if !stacked {
                        ui.set_min_height(232.);
                    }
                    ui.label(section_label(ui, tr!("plan.why_now")));
                    ui.text_label(step.instruction(self.app.plan_options.guided()));
                    ui.add_space(4.);
                    if let Some(view) = self.view {
                        let model = &self.app.doc.model;
                        let members: BTreeSet<_> = match step.kind {
                            PlanStep::Rout => model
                                .routes
                                .iter()
                                .filter(|(id, r)| {
                                    r.profile != benchup_core::router::Profile::None
                                        && !model.is_hidden(**id)
                                })
                                .filter_map(|(edge, _)| model.parent(*edge))
                                .collect(),
                            PlanStep::Join | PlanStep::Assemble => model
                                .connections
                                .values()
                                .filter(|c| c.members.iter().all(|id| !model.is_hidden(*id)))
                                .filter(|c| {
                                    step.kind == PlanStep::Assemble
                                        || matches!(c.operation, ConnectionOperation::Joinery(_))
                                })
                                .flat_map(|c| c.members)
                                .collect(),
                            _ => BTreeSet::new(),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(4.);
                            for row in view.sections.iter().flat_map(|s| &s.rows) {
                                let relevant = match step.kind {
                                    PlanStep::Stock | PlanStep::Cut => true,
                                    PlanStep::Finish => row.objects.iter().flatten().any(|id| {
                                        model.objects.get(id).is_some_and(|o| {
                                            o.surface_treatment_override()
                                                .unwrap_or(&self.app.time_estimates)
                                                .any_enabled()
                                        })
                                    }),
                                    _ => {
                                        row.objects.iter().flatten().any(|id| members.contains(id))
                                    }
                                };
                                if relevant {
                                    badge(ui, &piece_mark(row.mark))
                                        .on_hover_text(row.names.join(", "));
                                }
                            }
                        });
                    }
                });
            });
        });
        ui.add_space(10.);
        if step.kind == PlanStep::Cut
            && let Some(view) = self.view
        {
            workshop_controls::group(ui, |ui| {
                for (method, name) in [(false, tr!("plan.hand_saw")), (true, tr!("plan.track_saw"))]
                {
                    if ui
                        .selectable_label(self.app.plan_options.guided() == method, name)
                        .clicked()
                    {
                        self.app.plan_options.ideal_tools = None;
                        self.app.plan_options.guided_cut = method;
                    }
                }
            });
            let selected = self.app.selected_cut_parts(view);
            let (picked, _) = cutting_view::show(
                ui,
                view,
                &self.app.general_settings.stock,
                &selected,
                self.app.project.cutting_plan_layout.kerf_mm,
                false,
                self.app.doc.display.units,
            );
            if let Some(picked) = picked {
                self.app.select_cut_parts(picked, ui.ctx());
            }
            return;
        }
        if step.kind == PlanStep::Stock
            && let Some(view) = self.view
        {
            let stock = &self.app.general_settings.stock;
            let totals = cutting_view::totals(view, stock);
            section_heading(
                ui,
                tr!("plan.project_wood"),
                &tr!("common.pieces", count = totals.pieces),
            );
            let width = ui.available_width();
            let stacked = width < 600.;
            let column = if stacked { width } else { (width - 12.) * 0.5 };
            let layout = if stacked {
                egui::Layout::top_down(egui::Align::Min)
            } else {
                egui::Layout::left_to_right(egui::Align::Min)
            };
            let mut open_stock = false;
            let mut open_cuts = false;
            let mut backgrounds = Vec::new();
            let pair = ui.with_layout(layout, |ui| {
                ui.spacing_mut().item_spacing.x = 12.;
                for buy in [false, true] {
                    let background = ui.painter().add(egui::Shape::Noop);
                    let body = egui::Frame::new().inner_margin(15).show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width((column - 30.).max(1.));
                            let title = if buy { tr!("cutting_view.stock_to_buy") } else { tr!("plan.stock") };
                            ui.horizontal_wrapped(|ui| {
                                ui.label(section_label(ui, title));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let value = if buy { totals.purchase_amount(&stock.currency) } else { totals.pieces.to_string() };
                                    ui.label(RichText::new(value).small().weak());
                                });
                            });
                            for (section, &color) in view.sections.iter().zip(self.stock_colors) {
                                if buy && section.sheets() == 0 { continue; }
                                ui.separator();
                                if buy {
                                    let count = section.sheets();
                                    let mut detail = stock.stock_unit(section).count(count);
                                    if let Some(price) = stock.wood_price(section.material_id, &section.material) {
                                        detail.push_str(&format!(" · {}", currency::format_value(&stock.currency, price * count as f64)));
                                    }
                                    wood_row(ui, self.app.doc.display.units, color, &section.material.name, section.material.dimensions, &detail);
                                } else {
                                    let marks = section.rows.iter().map(|r| piece_mark(r.mark)).collect::<Vec<_>>().join(", ");
                                    let pieces = section.rows.iter().map(|row| row.quantity).sum::<usize>();
                                    wood_row(ui, self.app.doc.display.units, color, &section.material.name, section.material.dimensions,
                                        &format!("{} · {}", tr!("common.pieces", count = pieces), marks));
                                }
                            }
                            if buy {
                                if view.sections.iter().any(|s| s.excluded() > 0) {
                                    ui.text_weak(tr!("cutting_plan.stock_count_covers_fitting_cuts_only_oversized_cuts"));
                                }
                                if totals.unpriced_sheets() > 0 {
                                    ui.text_weak(tr!("time_estimates.stock_pieces_without_price", count = totals.unpriced_sheets()));
                                }
                                if let Some((section, offcut)) = view.sections.iter().flat_map(|s|
                                    s.layout.stock.iter().flat_map(|sheet| sheet.reusable_offcuts()).map(move |r| (s,r)))
                                    .max_by_key(|(_, r)| u128::from(r.length) * u128::from(r.width)) {
                                    let tint = if ui.visuals().dark_mode { Color32::from_rgb(63, 52, 32) }
                                        else { Color32::from_rgb(250, 240, 213) };
                                    egui::Frame::new().fill(tint).corner_radius(6).inner_margin(8).show(ui, |ui| {
                                        ui.text_label(format!("{} · {}", section.material.name, crate::cutting_plan::offcut_label(offcut, self.app.doc.display.units)));
                                    });
                                }
                                ui.separator();
                                ui.horizontal_wrapped(|ui| {
                                    ui.visuals_mut().hyperlink_color = colors.accent;
                                    open_cuts = ui.link(tr!("app.main_section.cut_list")).clicked();
                                    open_stock = ui.link(tr!("stock_settings.wood_stock")).clicked();
                                });
                            }
                        })
                    });
                    backgrounds.push((background, body.response.rect));
                }
            });
            for (shape, mut rect) in backgrounds {
                if !stacked {
                    rect.max.y = pair.response.rect.bottom();
                }
                ui.painter().set(
                    shape,
                    egui::Shape::Vec(vec![
                        egui::Shape::rect_filled(rect, 10, card.fill),
                        egui::Shape::rect_stroke(rect, 10, card.stroke, egui::StrokeKind::Inside),
                    ]),
                );
            }
            if open_cuts {
                self.app.switch_main_section(MainSection::CutList, ui.ctx());
            }
            if open_stock {
                self.app.open_material_settings(ui.ctx());
            }
            ui.add_space(12.);
        }
        section_heading(ui, tr!("plan.how_to"), "");
        ui.horizontal_wrapped(|ui| {
            for tool in tools {
                badge(ui, tool.title());
            }
        });
        let colors = Palette::for_ui(ui);
        egui::Frame::new()
            .fill(Palette::sidebar_fill(ui))
            .stroke(Stroke::new(1., colors.border))
            .corner_radius(8.)
            .inner_margin(14.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let instructions = [
                    tr!("plan.measure_stock"),
                    tr!("plan.match_marks"),
                    tr!("plan.check_offcuts"),
                ];
                let mut rows: Vec<_> = if step.kind == PlanStep::Stock {
                    instructions.to_vec()
                } else {
                    step.rows.iter().map(String::as_str).collect()
                };
                let skipped;
                if let Some(view) = self.view
                    && step.kind == PlanStep::Stock
                    && view.skipped > 0
                {
                    skipped = tr!("cutting_plan.omitted_items", count = view.skipped);
                    rows.push(&skipped);
                }
                for (index, row) in rows.into_iter().enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, &(index + 1).to_string());
                        ui.text_label(row);
                    });
                }
            });
    }
}

impl SectionContents<Section> for Panels<'_> {
    fn sidebar_list(&self, section: Section) -> Option<sidebar::SidebarList<Self>> {
        (section == Section::Steps).then(|| {
            sidebar::SidebarList::new(section, self.steps.len(), |host: &mut Self| {
                sidebar::ListSearch::new(
                    SEARCH_ID,
                    tr!("plan.search"),
                    &mut host.app.plan_options.step_filter,
                )
            })
        })
    }

    fn has_footer(&self, side: InspectorSide) -> bool {
        side == InspectorSide::Right
    }

    fn section_footer(&mut self, ui: &mut egui::Ui, _: InspectorSide) {
        let enabled = !self.app.project.blocked();
        let has_cuts = self.steps.iter().any(|step| step.kind == PlanStep::Cut);
        let layout = egui::Layout::top_down_justified(egui::Align::Center);
        ui.columns(2, |columns| {
            let labels = columns[0]
                .with_layout(layout, |ui| {
                    ui.add_enabled(
                        enabled && has_cuts,
                        icons::labeled_button(
                            "printer",
                            tr!("common.labels"),
                            Palette::for_ui(ui).ink,
                        ),
                    )
                })
                .inner;
            if labels.clicked() {
                self.app
                    .export_cut_report(&labels.ctx, CutReport::WorkshopLabels, false);
            }
            self.print |= columns[1]
                .with_layout(layout, |ui| {
                    crate::modal::primary_button_with_icon(
                        ui,
                        tr!("common.export_pdf"),
                        enabled && self.ready && !self.steps.is_empty(),
                        Some("export_pdf"),
                    )
                })
                .inner
                .clicked();
        });
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, _: bool) {
        workshop_controls::controls(ui);
        match section {
            Section::Steps => {
                let completed = self.steps.iter().filter(|s| self.done(s)).count();
                if !self.steps.is_empty() {
                    ui.label(
                        RichText::new(tr!(
                            "plan.progress",
                            done = completed,
                            total = self.steps.len()
                        ))
                        .weak()
                        .size(text_size::SECONDARY),
                    );
                    ui.add(
                        egui::ProgressBar::new(completed as f32 / self.steps.len() as f32)
                            .desired_width(ui.available_width())
                            .desired_height(5.)
                            .corner_radius(3),
                    );
                }
                let query = self.app.plan_options.step_filter.trim().to_lowercase();
                for (i, step) in self.steps.iter().enumerate() {
                    let badge = if self.done(step) {
                        "✓".to_string()
                    } else {
                        (i + 1).to_string()
                    };
                    let tools = step
                        .tools(self.app.plan_options.guided())
                        .iter()
                        .map(|tool| tool.title())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if !query.is_empty()
                        && !step.title().to_lowercase().contains(&query)
                        && !tools.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    if workshop_controls::list_row(
                        ui,
                        &badge,
                        step.title(),
                        &tools,
                        self.active == i && !self.app.plan_options.tools_view,
                    )
                    .clicked()
                    {
                        self.select(i);
                    }
                }
            }
            Section::Workshop => {
                if let Some(step) = self.steps.get(self.active) {
                    ui.text_weak(step.title());
                    if step.tools(self.app.plan_options.guided()).is_empty() {
                        ui.text_weak(tr!("plan.finish_help"));
                    }
                    for &tool in step.tools(self.app.plan_options.guided()) {
                        self.tool(ui, tool);
                    }
                }
                ui.separator();
                let required: BTreeSet<_> = self
                    .steps
                    .iter()
                    .flat_map(|s| s.tools(self.app.plan_options.guided()).iter().copied())
                    .collect();
                let ready = required
                    .intersection(&self.app.plan_options.available)
                    .count();
                ui.label(RichText::new(tr!("plan.project_tools")).semibold());
                ui.text_weak(tr!("plan.ready", ready = ready, total = required.len()));
                for tool in required {
                    ui.push_id(("project", tool), |ui| self.tool(ui, tool));
                }
            }
            Section::Stock => {
                if let Some(view) = self.view {
                    let stock = &self.app.general_settings.stock;
                    cutting_view::stock_to_buy(
                        ui,
                        view,
                        &cutting_view::totals(view, stock),
                        &stock.currency,
                        self.app.doc.display.units,
                    );
                }
            }
            Section::Reports => {}
        }
    }
}
impl BenchUpApp {
    fn set_plan_done(&mut self, ctx: &egui::Context, step: PlanStep, done: bool) {
        let before = self.doc.model.clone();
        if done {
            self.doc.model.plan_progress.insert(step, true);
        } else {
            self.doc.model.plan_progress.remove(&step);
        }
        self.finish_edit(tr!("plan.progress_edit"), before, ctx);
    }
    pub(super) fn plan_stage(&mut self, ui: &mut egui::Ui) {
        self.viewport = Rect::NOTHING;
        let ctx = ui.ctx().clone();
        let revision = self.document_revision(&ctx);
        let model = self.document_model.shared();
        let settings = self.project.cutting_plan_layout;
        let scope = BTreeSet::new();
        let mut cuts = std::mem::take(&mut self.project.cut_view);
        cuts.view(&ctx, revision, &model, &scope, settings);
        let result = cuts.current_for(revision, &scope, settings);
        let ready = result.is_some();
        let view = cutting_view::finished(result);
        let mut cache = std::mem::take(&mut self.project.plan_cache);
        let key = (
            revision,
            settings,
            benchup_core::i18n::current_language(),
            self.doc.display.units,
            ready,
        );
        if cache.key != Some(key)
            || cache.recipe != self.time_estimates
            || cache.joints_rate != self.joinery_rates
            || cache.router_rate != self.router_rates
            || cache.wood != self.general_settings.stock.wood
        {
            cache.steps = steps(
                &model,
                view.as_ref().ok().copied(),
                &self.general_settings.stock,
                &self.joinery_rates,
                self.router_rates,
                self.doc.display.units,
            );
            cache.stock_colors = view
                .as_ref()
                .ok()
                .into_iter()
                .flat_map(|v| &v.sections)
                .map(|section| stock_swatch(&model, section, &self.general_settings.stock))
                .collect();
            cache.joints_rate.clone_from(&self.joinery_rates);
            cache.router_rate = self.router_rates;
            let (duration, finishing) = self.estimate_cache.plan_timing(
                &model,
                &self.general_settings.stock,
                &self.time_estimates,
                &self.joinery_rates,
                &self.router_rates,
            );
            cache.duration = duration;
            if !finishing.is_empty() {
                cache.steps.push(Step {
                    kind: PlanStep::Finish,
                    rows: finishing,
                });
            }
            cache.recipe.clone_from(&self.time_estimates);
            cache.wood.clone_from(&self.general_settings.stock.wood);
            cache.key = Some(key);
        }
        let preview = view.as_ref().ok().copied();
        let message = view.err();
        let mut layout = std::mem::take(&mut self.plan_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        let active = cache
            .steps
            .iter()
            .position(|s| s.kind == self.plan_options.step)
            .unwrap_or(0);
        if !self.plan_options.tools_view && !cache.steps.is_empty() {
            cache.update_preview(self, &ctx, revision);
        }
        let mut panels = Panels {
            image: cache.image.as_ref(),
            preview_error: cache.preview_error.as_deref(),
            app: self,
            steps: &cache.steps,
            duration: &cache.duration,
            stock_colors: &cache.stock_colors,
            view: preview,
            active,
            ready,
            print: false,
        };
        layout.show_stage_sidebars(ui, &mut widths, 360., &mut panels);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Surfaces::for_ui(ui).plan)
                    .inner_margin(0),
            )
            .show(ui, |ui| {
                workshop_controls::controls(ui);
                let key = "plan/content";
                let area = sidebar::restored_scroll_area(
                    ui,
                    key,
                    egui::ScrollArea::vertical()
                        .id_salt(key)
                        .auto_shrink([false, false]),
                );
                let out = area.show(ui, |ui| {
                    panels.toolbar(ui);
                    let padding = ((ui.available_width() - 960.) * 0.5).max(16.);
                    ui.horizontal_top(|ui| {
                        ui.add_space((padding - ui.spacing().item_spacing.x).max(0.));
                        let width = (ui.available_width() - padding).max(1.);
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(width);
                                ui.add_space(16.);
                                panels.content(ui, message.as_deref());
                            },
                        );
                    });
                });
                sidebar::remember_scroll(ui.ctx(), key, out.state.clamped_offset());
            });
        if panels.print {
            let sections = printable(&cache.steps, &self.doc.model, &self.plan_options);
            self.queue_pdf_export(&ctx, pdf_export::Kind::WorkshopPlan(sections));
        }
        self.plan_sidebar = layout;
        [self.left_inspector_width, self.inspector_width] = widths;
        self.project.plan_cache = cache;
        self.project.cut_view = cuts;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_stage_timing_includes_joinery_without_finishing() {
        use benchup_core::{
            connections::Connection,
            joinery::{JointKind, JointSettings},
        };

        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.model.connections.insert(
            3,
            Connection {
                members: [1, 2],
                entry_face: None,
                operation: ConnectionOperation::Joinery(JointSettings {
                    kind: JointKind::Biscuit,
                    ..Default::default()
                }),
            },
        );
        app.joinery_rates.set_minutes(JointKind::Biscuit, 11.);
        let (duration, finish) = app.estimate_cache.plan_timing(
            &app.doc.model,
            &app.general_settings.stock,
            &app.time_estimates,
            &app.joinery_rates,
            &app.router_rates,
        );
        assert_eq!(duration.work, 11.);
        assert_eq!(duration.wait, 0.);
        assert!(finish.is_empty());
    }

    #[test]
    fn plan_stage_workshop_mode_tracks_inventory_and_restores_legacy_choices() {
        let mut prefs = Preferences::default();
        assert_eq!(prefs.ideal_tools, Some(false));
        assert!(!prefs.guided());
        prefs.available.insert(ShopTool::TrackSaw);
        assert!(prefs.guided());
        prefs.available.clear();
        prefs.ideal_tools = Some(true);
        assert!(prefs.guided());
        let legacy: Preferences = serde_json::from_str(r#"{"guided_cut":true}"#).unwrap();
        assert_eq!(legacy.ideal_tools, None);
        assert!(legacy.guided());
    }

    #[test]
    #[ignore = "Writes a workshop plan from the bundled project to target/qa"]
    fn example_plan_pdf_preview() {
        let doc: Document =
            serde_json::from_str(include_str!("../../../assets/examples/Example.bup")).unwrap();
        let layout = crate::cutting_layout::Settings::default();
        let cut = crate::cutting_plan::CuttingPlan::collect_with_layout(
            &doc.model,
            &BTreeSet::new(),
            layout,
        )
        .unwrap()
        .view(layout);
        let rows = steps(
            &doc.model,
            Some(&cut),
            &Default::default(),
            &Default::default(),
            Default::default(),
            doc.display.units,
        );
        assert!(rows.iter().any(|step| step.kind == PlanStep::Cut));
        let sections = printable(&rows, &doc.model, &Preferences::default());
        let bytes = crate::estimate_pdf::render_plan(&doc.name, &sections).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qa");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("workshop-plan.pdf"), bytes).unwrap();
    }

    #[test]
    fn workshop_pdf_paginates_long_part_lists() {
        let rows = (0..90)
            .map(|n| format!("P{n} · Oak · 500 × 200 × 20 mm"))
            .collect();
        let bytes =
            crate::estimate_pdf::render_plan("工作台", &[("Cut and label parts".into(), rows)])
                .unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(pdf.starts_with("%PDF"));
        assert!(pdf.contains("/ActualText <FEFF5DE5>"));
        assert!(pdf.matches("/Type /Page ").count() > 1);
        assert_eq!(
            pdf.matches("/Type /Page ").count(),
            pdf.matches("/Logo Do").count()
        );
    }
}
