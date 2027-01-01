//! Estimate's central report. Quantities, allowances and drying times come from
//! the same packing and treatment calculations as the inspector and PDF.
use super::*;
use crate::estimate_pdf::BREAKDOWN_COLUMN_WEIGHTS;
use egui::{Align, Color32, Frame, Layout, Margin, Sense, Ui};

#[path = "estimate_breakdown_report.rs"]
mod breakdown_report;

#[path = "estimate_quote.rs"]
mod quote;
use quote::quote_preview;
pub(in crate::app) use quote::{QuoteOptions, QuoteRender};

#[path = "estimate_agent.rs"]
mod agent;
pub(in crate::app) use agent::{EstimateSettings, breakdown as agent_breakdown};

const BREAKDOWN_CELL_PADDING: f32 = 12.;
const BREAKDOWN_FIELD_SIZE: egui::Vec2 = egui::vec2(86., 26.);

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::app) struct Pricing {
    hourly: Option<f64>,
    markup: f64,
    vat: f64,
    rounding: u8,
}

pub(super) struct Totals {
    cost: Option<f64>,
    net: Option<f64>,
    gross: Option<f64>,
}

impl Pricing {
    const ROUNDING_STEPS: [u8; 5] = [0, 1, 5, 10, 50];

    pub(in crate::app) fn sanitize(&mut self) {
        self.hourly = self
            .hourly
            .filter(|v| v.is_finite() && *v >= 0.)
            .map(|v| v.min(1e9));
        for (value, max) in [(&mut self.markup, 10000.), (&mut self.vat, 100.)] {
            *value = if value.is_finite() {
                value.clamp(0., max)
            } else {
                0.
            };
        }
        if !Self::ROUNDING_STEPS.contains(&self.rounding) {
            self.rounding = 0;
        }
    }

    pub(super) fn totals(self, materials: f64, minutes: f64, partial: bool) -> Totals {
        let labour = if minutes == 0. {
            Some(0.)
        } else {
            self.hourly.map(|rate| rate * minutes / 60.)
        };
        let cost = labour
            .map(|v| v + materials)
            .filter(|v| !partial && v.is_finite());
        let net = cost.map(|v| {
            let price = v * (1. + self.markup / 100.);
            if self.rounding == 0 {
                price
            } else {
                let step = f64::from(self.rounding);
                (price / step).round() * step
            }
        });
        let gross = net.map(|v| v * (1. + self.vat / 100.));
        Totals { cost, net, gross }
    }
}

impl Totals {
    pub(super) fn labels(&self) -> [(&'static str, Option<f64>); 3] {
        [
            (tr!("estimate_page.cost"), self.cost),
            (tr!("estimate_page.net"), self.net),
            (tr!("estimate_page.gross"), self.gross),
        ]
    }
}

pub(super) fn money(code: &str, value: Option<f64>) -> String {
    value
        .map(|v| {
            format!(
                "{} {}",
                currency::code(code),
                currency::format_value(code, v)
            )
        })
        .unwrap_or_else(|| "—".into())
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::app) struct OperationAllowances {
    cutting_minutes: [f64; 3],
    cutting_supplies: [f64; 3],
    joint_supplies: BTreeMap<JointKind, f64>,
    router_supplies: BTreeMap<Profile, f64>,
}

impl OperationAllowances {
    pub(in crate::app) fn sanitize(&mut self) {
        for value in self
            .cutting_minutes
            .iter_mut()
            .chain(&mut self.cutting_supplies)
            .chain(self.joint_supplies.values_mut())
            .chain(self.router_supplies.values_mut())
        {
            *value = if value.is_finite() {
                value.clamp(0., 1e9)
            } else {
                0.
            };
        }
    }
}

#[derive(Clone, Copy)]
struct Paper {
    bg: Color32,
    panel: Color32,
    table: EstimateTableColors,
    line: Color32,
    ink: Color32,
    muted: Color32,
    accent: Color32,
    hovered: Color32,
}

impl Paper {
    fn new(appearance: impl Into<Appearance>) -> Self {
        let appearance = appearance.into();
        let colors = Palette::new(appearance);
        let surfaces = Surfaces::new(appearance);
        Self {
            bg: surfaces.estimate,
            panel: surfaces.estimate_card,
            table: EstimateTableColors::new(colors, appearance.dark),
            line: colors.border,
            ink: colors.ink,
            muted: colors.muted,
            accent: colors.accent,
            hovered: colors.hovered,
        }
    }

    fn field_frame<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
        let size = egui::vec2(
            BREAKDOWN_FIELD_SIZE.x.min(ui.available_width()),
            BREAKDOWN_FIELD_SIZE.y,
        );
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, 6, self.table.field);
        // Keep long values inside the field without expanding the table row.
        let mut field_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center).with_main_align(Align::Max)),
        );
        field_ui.set_clip_rect(ui.clip_rect().intersect(rect));
        content(&mut field_ui)
    }

    fn field(self, ui: &mut Ui, field: egui::DragValue<'_>) -> egui::Response {
        self.field_frame(ui, |ui| {
            ui.visuals_mut().button_frame = false;
            let size = ui.available_size();
            ui.add(field.min_size(size).clip_text(true))
        })
    }
    fn card(self, padding: Margin) -> Frame {
        Frame::new()
            .fill(self.panel)
            .stroke(Stroke::new(1., self.line))
            .corner_radius(10)
            .inner_margin(padding)
    }

    fn caption(self, ui: &mut Ui, text: &str) {
        let width = ui.available_width();
        ui.text_label(section_label_within(ui, text, width).color(self.muted));
    }

    fn detail(self, ui: &mut Ui, text: impl Into<String>) {
        ui.text_label(
            RichText::new(text.into())
                .size(text_size::SMALL)
                .color(self.muted),
        );
    }
}

const STOCK: Color32 = Color32::from_rgb(207, 167, 113);
const CUT: Color32 = Color32::from_rgb(143, 167, 184);
const JOINT: Color32 = Color32::from_rgb(196, 106, 74);
const ROUTE: Color32 = Color32::from_rgb(154, 134, 194);
const SAND: Color32 = Color32::from_rgb(214, 179, 92);
const FINISH: Color32 = Color32::from_rgb(111, 156, 120);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::app) enum BreakdownCategory {
    #[default]
    Materials,
    Joinery,
    Router,
    Sanding,
    Finishing,
    Cutting,
}

impl BreakdownCategory {
    const OPERATIONS: [Self; 5] = [
        Self::Cutting,
        Self::Joinery,
        Self::Router,
        Self::Sanding,
        Self::Finishing,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Materials => tr!("estimate_page.materials"),
            Self::Cutting => tr!("estimate_page.cutting_milling"),
            Self::Joinery => tr!("app.main_section.joinery"),
            Self::Router => tr!("router.router"),
            Self::Sanding => tr!("time_estimates.sanding"),
            Self::Finishing => tr!("time_estimates.finishing"),
        }
    }

    fn color(self) -> Color32 {
        match self {
            Self::Materials => STOCK,
            Self::Cutting => CUT,
            Self::Joinery => JOINT,
            Self::Router => ROUTE,
            Self::Sanding => SAND,
            Self::Finishing => FINISH,
        }
    }

    fn table_key(self) -> &'static str {
        match self {
            Self::Materials => "estimate_stage/stock_table",
            Self::Cutting => "estimate_stage/cutting_table",
            Self::Joinery => "estimate_stage/joint_table",
            Self::Router => "estimate_stage/router_table",
            Self::Sanding => "estimate_stage/sanding_table",
            Self::Finishing => "estimate_stage/finishing_table",
        }
    }

    fn reveal(self, ui: &Ui, target: Option<Self>, rect: Rect) {
        if target == Some(self) {
            ui.scroll_to_rect(rect, Some(Align::Min));
        }
    }
}

struct StockLine {
    name: String,
    dimensions: [u64; 3],
    count: usize,
    price: Option<f64>,
    index: Option<usize>,
    excluded: usize,
}

impl StockLine {
    fn detail(&self, units: benchup_core::UnitSettings) -> String {
        if self.dimensions == [0; 3] {
            tr!("assembly.hardware").into()
        } else if self.excluded > 0 {
            tr!("time_estimates.cuts_excluded_label", count = self.excluded)
        } else {
            cutting_view::dimensions(self.dimensions, units)
        }
    }
}

#[derive(Clone, Copy)]
enum OperationKind {
    Cut(usize),
    Joint(JointKind),
    Route(Profile),
    Treatment(Task),
}

impl OperationKind {
    fn label(self) -> String {
        match self {
            Self::Cut(0) => tr!("estimate_page.rough_cut").into(),
            Self::Cut(1) => tr!("estimate_page.cut_sheets").into(),
            Self::Cut(_) => tr!("estimate_page.cut_parts").into(),
            Self::Joint(kind) => kind.label().into(),
            Self::Route(profile) => profile.label().into(),
            Self::Treatment(task) => task.label(),
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Joint(_) => tr!("estimate_page.unit_joints"),
            Self::Route(_) => "m",
            _ => tr!("cutting_view.parts"),
        }
    }

    fn rate_unit(self) -> &'static str {
        match self {
            Self::Joint(_) => tr!("time_estimates.min_joint"),
            Self::Route(_) => tr!("estimate_page.min_meter"),
            Self::Treatment(_) => tr!("estimate_page.avg_min_part"),
            _ => tr!("estimate_page.min_part"),
        }
    }
}

struct Operation {
    kind: OperationKind,
    detail: String,
    quantity: f64,
    rate: f64,
    supplies: Option<f64>,
    work: f64,
    wait: f64,
}

impl Operation {
    fn supplies_cost(&self) -> f64 {
        self.quantity * self.supplies.unwrap_or_default()
    }
}

fn operation_cost(pricing: Pricing, minutes: f64, supplies: f64) -> Option<f64> {
    if minutes == 0. {
        Some(supplies)
    } else {
        pricing.hourly.map(|rate| rate * minutes / 60. + supplies)
    }
}

fn operation_currency(code: &str) -> &str {
    match currency::code(code) {
        "EUR" => "€",
        "GBP" => "£",
        code => code,
    }
}

fn operation_money(code: &str, value: Option<f64>) -> String {
    value.map_or_else(
        || "—".into(),
        |amount| {
            let unit = operation_currency(code);
            let value = currency::format_value(code, amount);
            let value = value.strip_suffix(".00").unwrap_or(&value);
            let gap = if unit == currency::code(code) {
                " "
            } else {
                ""
            };
            format!("{unit}{gap}{value}")
        },
    )
}

fn operation_time(minutes: f64) -> String {
    if !minutes.is_finite() || minutes >= u64::MAX as f64 || (0. < minutes && minutes < 1.) {
        return format_minutes(minutes);
    }
    let minutes = minutes.round() as u64;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => tr!("estimate_page.duration_minutes", minutes = minutes),
        (hours, 0) => tr!("estimate_page.duration_hours", hours = hours),
        (hours, minutes) => tr!(
            "estimate_page.duration_hours_minutes",
            hours = hours,
            minutes = format!("{minutes:02}")
        ),
    }
}

fn operation_columns() -> [&'static str; 6] {
    [
        tr!("estimate_page.operation"),
        tr!("cutting_view.quantity"),
        tr!("estimate_page.min_unit"),
        tr!("estimate_page.supplies_unit"),
        tr!("estimate_page.time"),
        tr!("estimate_page.cost"),
    ]
}

fn material_columns(unit_price: &str) -> [&str; 6] {
    [
        tr!("time_estimates.item"),
        tr!("cutting_view.quantity"),
        unit_price,
        "",
        "",
        tr!("estimate_page.cost"),
    ]
}

struct Data {
    time: TimeBreakdown,
    operations: [Vec<Operation>; BreakdownCategory::OPERATIONS.len()],
    stocks: Vec<StockLine>,
    finishes: Vec<FinishCost>,
    materials: f64,
    partial: bool,
    /// Wood surface to treat, in square metres.
    area: f64,
    /// Wood glue coverage, in square metres.
    glue: f64,
    issue: Option<String>,
    /// Share of purchased area left over for solid wood and sheet goods.
    waste: [Option<f64>; 2],
}

/// What the report is computed from. The stage reads the app's own values; an
/// agent's batch reads the settings it has changed so far.
#[derive(Clone, Copy)]
struct Inputs<'a> {
    model: &'a Model,
    selected: &'a BTreeSet<u64>,
    catalog: &'a stock_settings::Settings,
    layout: crate::cutting_layout::Settings,
    defaults: &'a Settings,
    joinery_rates: &'a JoineryRates,
    router_rates: &'a RouterRates,
    allowances: &'a OperationAllowances,
}

impl Data {
    fn frame(app: &mut BenchUpApp, ctx: &egui::Context) -> std::sync::Arc<Self> {
        let id = egui::Id::unique("estimate_stage/frame_data");
        let pass = ctx.cumulative_pass_nr();
        if let Some((_, snapshot)) = ctx
            .data(|m| m.get_temp::<(u64, std::sync::Arc<Self>)>(id))
            .filter(|(n, _)| *n == pass)
        {
            return snapshot;
        }
        let snapshot = std::sync::Arc::new(Self::read(app));
        ctx.data_mut(|m| m.insert_temp(id, (pass, snapshot.clone())));
        snapshot
    }
    fn read(app: &mut BenchUpApp) -> Self {
        let inputs = Inputs {
            model: &app.doc.model,
            selected: &app.selected,
            catalog: &app.general_settings.stock,
            layout: app.project.cutting_plan_layout,
            defaults: &app.time_estimates,
            joinery_rates: &app.joinery_rates,
            router_rates: &app.router_rates,
            allowances: &app.estimate_operation_allowances,
        };
        Self::compute(&mut app.estimate_cache, &inputs)
    }

    fn compute(cache: &mut EstimateCache, inputs: &Inputs) -> Self {
        let Inputs { model, selected, catalog, layout, defaults, joinery_rates, router_rates, allowances } = *inputs;
        let area = cache.area(model, selected, catalog);
        let glue = cache.glue_area(model, selected);
        let finishes;
        let mut time;
        {
            let areas = &cache.area.as_ref().unwrap().1;
            time = time_breakdown(model, areas, defaults, joinery_rates, router_rates);
            finishes = finishing_costs(model, areas, defaults, &catalog.finishes);
        }
        let mut materials: f64 = finishes.iter().filter_map(|row| row.amount).sum();
        let mut partial = finishes.iter().any(|row| row.amount.is_none());
        let mut issue = None;
        let mut stocks = Vec::new();
        let mut used = [0.; 2];
        let mut bought = [0.; 2];
        let mut cut_parts = [0; 3];
        match cache.materials(model, selected, layout) {
            Ok(plan) => {
                if plan.skipped > 0 {
                    partial = true;
                    issue = Some(tr!(
                        "time_estimates.estimate_incomplete_items_omitted",
                        count = plan.skipped
                    ));
                }
                for row in &plan.requirements {
                    let price = catalog.wood_price(row.material_id, &row.material);
                    let stock = catalog
                        .wood
                        .iter()
                        .position(|s| Some(s.id) == row.material_id);
                    let bucket = stock.and_then(|i| match catalog.wood[i].wood_type {
                        stock_settings::WoodType::SolidWood => Some(0),
                        stock_settings::WoodType::Plywood
                        | stock_settings::WoodType::Mdf
                        | stock_settings::WoodType::Particleboard
                        | stock_settings::WoodType::Osb
                        | stock_settings::WoodType::Hardboard
                        | stock_settings::WoodType::Veneer => Some(1),
                        _ => None,
                    });
                    cut_parts[bucket.unwrap_or(2)] += row.parts;
                    if let Some(bucket) = bucket {
                        used[bucket] += row.used_area;
                        bought[bucket] += row.bought_area;
                    }
                    materials += price.unwrap_or_default() * row.quantity as f64;
                    partial |= price.is_none() || row.excluded > 0;
                    stocks.push(StockLine {
                        name: row.material.name.clone(),
                        dimensions: row.material.dimensions,
                        count: row.quantity,
                        price,
                        index: price.and(stock),
                        excluded: row.excluded,
                    });
                }
            }
            Err(message) => {
                partial = true;
                issue = Some(message.clone());
            }
        }
        for (name, count, price) in super::assembly_stage::lines(model, selected) {
            materials += count as f64 * price;
            stocks.push(StockLine {
                name,
                dimensions: [0; 3],
                count,
                price: Some(price),
                index: None,
                excluded: 0,
            });
        }
        let cutting: Vec<_> = cut_parts
            .into_iter()
            .enumerate()
            .filter(|&(_, count)| count > 0)
            .map(|(i, count)| Operation {
                kind: OperationKind::Cut(i),
                detail: match i {
                    0 => tr!("stock_settings.solid_wood"),
                    1 => tr!("estimate_page.sheet_goods"),
                    _ => "",
                }
                .into(),
                quantity: count as f64,
                rate: allowances.cutting_minutes[i],
                supplies: Some(allowances.cutting_supplies[i]),
                work: count as f64 * allowances.cutting_minutes[i],
                wait: 0.,
            })
            .collect();
        time.duration.work += cutting.iter().map(|row| row.work).sum::<f64>();
        let mut joint_members = BTreeMap::<JointKind, BTreeSet<u64>>::new();
        for connection in model.connections.values() {
            if let ConnectionOperation::Joinery(settings) = &connection.operation {
                joint_members
                    .entry(settings.kind)
                    .or_default()
                    .extend(connection.members);
            }
        }
        let joinery = time
            .joinery
            .iter()
            .filter(|r| r.count > 0)
            .map(|r| Operation {
                kind: OperationKind::Joint(r.kind),
                detail: tr!("design.part_count", count = joint_members[&r.kind].len()),
                quantity: r.count as f64,
                rate: r.minutes_per_joint,
                supplies: Some(
                    allowances
                        .joint_supplies
                        .get(&r.kind)
                        .copied()
                        .unwrap_or_default(),
                ),
                work: r.work_minutes(),
                wait: 0.,
            })
            .collect();
        let router = time
            .router
            .iter()
            .map(|r| Operation {
                kind: OperationKind::Route(r.profile),
                detail: tr!("shaping.edge_count", count = r.count),
                quantity: r.meters,
                rate: router_rates.minutes_per_meter,
                supplies: Some(
                    allowances
                        .router_supplies
                        .get(&r.profile)
                        .copied()
                        .unwrap_or_default(),
                ),
                work: r.work_minutes(router_rates),
                wait: 0.,
            })
            .collect();
        let (sanding, finishing) = time
            .finishing
            .iter()
            .map(|(task, duration, count)| Operation {
                kind: OperationKind::Treatment(*task),
                detail: String::new(),
                quantity: *count as f64,
                rate: duration.work / *count as f64,
                supplies: None,
                work: duration.work,
                wait: duration.wait,
            })
            .partition(|row| matches!(row.kind, OperationKind::Treatment(Task::Sanding(_))));
        Self {
            time,
            operations: [cutting, joinery, router, sanding, finishing],
            stocks,
            finishes,
            materials,
            partial,
            issue,
            waste: std::array::from_fn(|i| {
                (bought[i] > 0.).then(|| ((1. - used[i] / bought[i]) * 100.).clamp(0., 100.))
            }),
            area,
            glue,
        }
    }

    fn stock_subtotal(&self, curr: &str) -> (f64, String) {
        let total = self.stocks.iter()
            .filter_map(|row| row.price.map(|price| price * row.count as f64))
            .sum();
        let suffix = if self.stocks.iter().any(|row| row.price.is_none() || row.excluded > 0) {
            tr!("time_estimates.partial")
        } else {
            ""
        };
        (total, format!("{}{suffix}", money(curr, Some(total))))
    }

    fn stages(&self) -> [(&'static str, Color32, f64); BreakdownCategory::OPERATIONS.len()] {
        std::array::from_fn(|i| {
            let category = BreakdownCategory::OPERATIONS[i];
            (
                category.label(),
                category.color(),
                self.operations[i].iter().map(|row| row.work).sum(),
            )
        })
    }

    fn supplies(&self) -> f64 {
        self.operations
            .iter()
            .flatten()
            .map(Operation::supplies_cost)
            .sum()
    }

    fn materials_and_supplies(&self) -> f64 {
        self.materials + self.supplies()
    }

    fn drivers(&self, curr: &str) -> Vec<(f64, String)> {
        let total = self.time.duration.work;
        let mut ranked = self.stages();
        ranked.sort_by(|a, b| b.2.total_cmp(&a.2));
        let mut drivers = Vec::new();
        for (stage, _, work) in ranked.iter().filter(|s| s.2 > 0.).take(2) {
            drivers.push((
                *work * 100. / total,
                tr!(
                    "estimate_page.share_labour",
                    stage = stage,
                    duration = format_minutes(*work)
                ),
            ));
        }
        let priced = self
            .stocks
            .iter()
            .filter_map(|r| Some((&r.name, r.price? * r.count as f64)))
            .chain(
                self.finishes
                    .iter()
                    .filter_map(|r| Some((&r.name, r.amount?))),
            );
        if let Some((item, amount)) = priced
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|r| r.1 > 0.)
        {
            drivers.push((
                amount * 100. / self.materials_and_supplies(),
                tr!(
                    "estimate_page.share_material",
                    item = item,
                    amount = money(curr, Some(amount))
                ),
            ));
        }
        drivers
    }
}

fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10., 10.), Sense::hover());
    ui.painter().rect_filled(r, 3., color);
}

fn heading(ui: &mut Ui, paper: Paper, name: &str, color: Color32, total: &str) -> Rect {
    ui.horizontal_wrapped(|ui| {
        dot(ui, color);
        ui.text_label(semibold_text(name, text_size::SUBTITLE));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.text_label(semibold_text(total, text_size::BODY).color(paper.ink));
        });
    })
    .response
    .rect
}

fn kpis(ui: &mut Ui, p: Paper, values: [(&str, String, String); 4]) {
    let n = if ui.available_width() >= 720. {
        4
    } else if ui.available_width() >= 325. {
        2
    } else {
        1
    };
    for chunk in values.chunks(n) {
        ui.columns(n, |cols| {
            for (ui, (label, value, detail)) in cols.iter_mut().zip(chunk) {
                p.card(Margin::symmetric(14, 12)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.;
                    p.caption(ui, label);
                    ui.text_label(semibold_text(value, text_size::FIGURE));
                    ui.text_label(RichText::new(detail).size(text_size::SMALL).color(p.muted));
                });
            }
        });
    }
}

fn stage_panel(ui: &mut Ui, p: Paper, data: &Data, curr: &str) {
    p.card(Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().interact_size.y = 18.;
        ui.spacing_mut().item_spacing.y = 6.;
        ui.horizontal(|ui| {
            p.caption(ui, tr!("estimate_page.stages"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                p.caption(ui, &format_minutes(data.time.duration.work))
            });
        });
        let total = data.time.duration.work;
        let stages = data.stages();
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 14.), Sense::hover());
        ui.painter().rect_filled(r, 7., p.bg);
        let mut minutes = 0.;
        for (_, color, value) in stages.iter().filter(|s| s.2 > 0.) {
            let start = minutes;
            minutes += value;
            let rect = Rect::from_x_y_ranges(
                egui::lerp(r.x_range(), (start / total) as f32)
                    ..=egui::lerp(r.x_range(), (minutes / total) as f32),
                r.y_range(),
            );
            let left = if start == 0. { 7 } else { 0 };
            let right = if minutes >= total - 1e-8 { 7 } else { 0 };
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius {
                    nw: left,
                    sw: left,
                    ne: right,
                    se: right,
                },
                *color,
            );
        }
        ui.horizontal_wrapped(|ui| {
            for (name, color, work) in stages.iter().filter(|s| s.2 > 0.) {
                ui.horizontal(|ui| {
                    dot(ui, *color);
                    ui.text_label(
                        RichText::new(*name)
                            .size(text_size::SECONDARY)
                            .color(p.muted),
                    );
                    ui.text_label(RichText::new(format_minutes(*work)).size(text_size::SECONDARY));
                });
            }
        });
        if total == 0. {
            ui.text_label(RichText::new(tr!("time_estimates.no_finishing_tasks")).color(p.muted));
        }
        ui.add_space(4.);
        p.caption(ui, tr!("estimate_page.drivers"));
        let driver = |ui: &mut Ui, percent: f64, note: String| {
            ui.horizontal_wrapped(|ui| {
                ui.text_label(
                    semibold_text(format!("{percent:.0} %"), text_size::BODY).color(p.accent),
                );
                ui.text_label(note);
            });
        };
        for (percent, note) in data.drivers(curr) {
            driver(ui, percent, note);
        }
    });
}

fn table<T>(
    ui: &mut Ui,
    p: Paper,
    id: &str,
    width: f32,
    columns: [&str; 6],
    rows: &[T],
    mut cell: impl FnMut(usize, &T, &mut Ui),
) {
    ui.push_id(id, |ui| {
        let scroll = sidebar::restored_scroll_area(
            ui,
            id,
            egui::ScrollArea::horizontal()
                .id_salt(id)
                .auto_shrink([false, true]),
        )
        .show(ui, |ui| {
            let card = p.card(Margin::ZERO).fill(p.table.row);
            card.show(ui, |ui| {
                let inset = card.stroke.width * 2.;
                let width = width - inset;
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.;
                let field_column =
                    Column::fixed(BREAKDOWN_FIELD_SIZE.x + 2. * BREAKDOWN_CELL_PADDING);
                let mut layout =
                    BREAKDOWN_COLUMN_WEIGHTS.map(|weight| Column::flex(f32::from(weight)));
                layout[1..=3].fill(field_column);
                let mut grid = InspectorTable::with_column_spacing(width, layout, 0.)
                    .cell_padding(BREAKDOWN_CELL_PADDING);
                let align = |column| if column == 0 { Align::Min } else { Align::Max };
                let corners = card.corner_radius - card.stroke.width as u8;
                Frame::new()
                    .fill(p.table.header)
                    .corner_radius(if rows.is_empty() {
                        corners
                    } else {
                        egui::CornerRadius {
                            sw: 0,
                            se: 0,
                            ..corners
                        }
                    })
                    .show(ui, |ui| {
                        grid.row(ui, "headers", |i, ui| {
                            ui.with_layout(Layout::top_down(align(i)), |ui| {
                                ui.add_space(7.);
                                let label =
                                    section_label_within(ui, columns[i], ui.available_width());
                                ui.text_label(label.color(p.ink));
                                ui.add_space(7.);
                            });
                        });
                    });
                for (index, row) in rows.iter().enumerate() {
                    let background = ui.painter().add(egui::Shape::Noop);
                    let rect = grid.row(ui, index, |i, ui| {
                        ui.with_layout(Layout::top_down(align(i)), |ui| {
                            ui.add_space(6.);
                            cell(i, row, ui);
                            ui.add_space(6.);
                        });
                    });
                    if ui.rect_contains_pointer(rect) {
                        let radius = if index + 1 == rows.len() {
                            egui::CornerRadius {
                                nw: 0,
                                ne: 0,
                                ..corners
                            }
                        } else {
                            egui::CornerRadius::ZERO
                        };
                        ui.painter().set(
                            background,
                            egui::Shape::rect_filled(rect, radius, p.table.hovered),
                        );
                    }
                    ui.painter()
                        .hline(rect.x_range(), rect.top(), Stroke::new(1., p.line));
                }
            });
        });
        sidebar::remember_scroll(ui.ctx(), id, scroll.state.clamped_offset());
    });
}

fn material_table(
    ui: &mut Ui,
    units: benchup_core::UnitSettings,
    p: Paper,
    d: &Data,
    catalog: &mut stock_settings::Settings,
    reveal: Option<BreakdownCategory>,
    width: f32,
) {
    let curr = catalog.currency.clone();
    let (total, subtotal) = d.stock_subtotal(&curr);
    let heading_rect = heading(
        ui,
        p,
        tr!("estimate_pdf.materials"),
        STOCK,
        &subtotal,
    );
    BreakdownCategory::Materials.reveal(ui, reveal, heading_rect);
    let unit_price = tr!("estimate_pdf.unit_price", currency::code(&curr));
    let columns = material_columns(&unit_price);
    table(
        ui,
        p,
        BreakdownCategory::Materials.table_key(),
        width,
        columns,
        &d.stocks,
        |i, r, ui| match i {
            0 => {
                ui.text_label(&r.name);
                ui.text_label(RichText::new(r.detail(units)).small().color(p.muted));
            }
            1 => {
                ui.text_label(r.count.to_string());
            }
            2 => {
                if let Some(stock) = r.index.and_then(|idx| catalog.wood.get_mut(idx)) {
                    p.field(ui, currency::price_input(&curr, &mut stock.price));
                } else if let Some(value) = r.price {
                    ui.text_label(money(&curr, Some(value)));
                } else {
                    ui.text_label(tr!("time_estimates.price_unavailable"));
                }
            }
            5 => {
                ui.text_label(money(&curr, r.price.map(|price| price * r.count as f64)));
            }
            _ => {}
        },
    );
    if let Some(note) = &d.issue {
        ui.text_label(RichText::new(note).color(p.muted));
    }
    if !d.finishes.is_empty() {
        heading(
            ui,
            p,
            tr!("estimate_page.materials"),
            FINISH,
            &money(&curr, Some(d.materials - total)),
        );
        table(
            ui,
            p,
            "estimate_stage/finish_products_table",
            width,
            columns,
            &d.finishes,
            |i, r, ui| match i {
                0 => {
                    ui.text_label(&r.name);
                    if let Some(note) = r.issue {
                        ui.small(note);
                    }
                }
                1 => {
                    ui.text_label(
                        r.containers
                            .map(|q| tr!("time_estimates.containers", count = q))
                            .unwrap_or_else(|| "—".into()),
                    );
                }
                2 => {
                    if let Some(product) = catalog
                        .finishes
                        .iter_mut()
                        .find(|f| Some(f.id) == r.product_id)
                    {
                        p.field(ui, currency::price_input(&curr, &mut product.price));
                    } else {
                        ui.text_label(money(&curr, r.price));
                    }
                }
                5 => {
                    ui.text_label(money(&curr, r.amount));
                }
                _ => {}
            },
        );
    }
    if d.partial {
        ui.text_label(
            RichText::new(tr!(
                "time_estimates.estimate_incomplete_the_priced_subtotal_excludes_items_with"
            ))
            .color(p.muted),
        );
    }
}

fn stage_cost(curr: &str, pricing: Pricing, mins: f64) -> String {
    let time = format_minutes(mins);
    match pricing.hourly {
        Some(rate) => format!("{time} · {}", money(curr, Some(rate * mins / 60.))),
        None => time,
    }
}

fn amount_text(value: f64) -> String {
    if value > 0. && value < 0.01 {
        format!("{value:.2e}")
    } else {
        format!("{value:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn operation_heading(
    ui: &mut Ui,
    p: Paper,
    category: BreakdownCategory,
    time: &str,
    cost: &str,
) -> Rect {
    ui.horizontal_wrapped(|ui| {
        dot(ui, category.color());
        ui.text_label(semibold_text(category.label(), text_size::SUBTITLE));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut total = egui::text::LayoutJob::default();
            RichText::new(format!("{time} · "))
                .size(text_size::BODY)
                .color(p.muted)
                .append_to(&mut total, ui.style(), Default::default(), Align::Center);
            semibold_text(cost, text_size::BODY).color(p.ink).append_to(
                &mut total,
                ui.style(),
                Default::default(),
                Align::Center,
            );
            ui.text_label(total);
        });
    })
    .response
    .rect
}

fn note_heading(ui: &mut Ui, p: Paper, title: &str, icon_color: Color32) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16., 16.), Sense::hover());
        crate::icons::sized_line_icon(ui.painter(), rect.center(), "info", icon_color, 16.);
        ui.add(egui::Label::new(semibold_text(title, text_size::BODY).color(p.ink)).wrap());
    });
}

fn operations(
    ui: &mut Ui,
    p: Paper,
    app: &mut BenchUpApp,
    d: &Data,
    reveal: Option<BreakdownCategory>,
    width: f32,
) {
    let curr = &app.general_settings.stock.currency;
    let pricing = app.estimate_pricing;
    for ((category, rows), (_, _, work)) in BreakdownCategory::OPERATIONS
        .into_iter()
        .zip(&d.operations)
        .zip(d.stages())
    {
        if rows.is_empty() {
            continue;
        }
        ui.add_space(10.);
        let supplies = rows.iter().map(Operation::supplies_cost).sum();
        let rect = operation_heading(
            ui,
            p,
            category,
            &operation_time(work),
            &operation_money(curr, operation_cost(pricing, work, supplies)),
        );
        category.reveal(ui, reveal, rect);
        table(
            ui,
            p,
            category.table_key(),
            width,
            operation_columns(),
            rows,
            |column, row, ui| match column {
                0 => {
                    ui.text_label(row.kind.label());
                    if !row.detail.is_empty() {
                        p.detail(ui, &row.detail);
                    }
                }
                1 => {
                    p.field_frame(ui, |ui| {
                        ui.add_space(7.);
                        ui.add(egui::Label::new(amount_text(row.quantity)).truncate());
                    });
                    p.detail(ui, row.kind.unit());
                }
                2 => {
                    let mut rate = match row.kind {
                        OperationKind::Cut(i) => {
                            app.estimate_operation_allowances.cutting_minutes[i]
                        }
                        OperationKind::Joint(kind) => app.joinery_rates.minutes(kind),
                        OperationKind::Route(_) => app.router_rates.minutes_per_meter,
                        OperationKind::Treatment(_) => row.rate,
                    };
                    if matches!(row.kind, OperationKind::Treatment(_)) {
                        ui.text_label(amount_text(rate));
                    } else {
                        let max = if matches!(row.kind, OperationKind::Cut(_)) {
                            1e9
                        } else {
                            f64::MAX
                        };
                        let input = p.field(
                            ui,
                            egui::DragValue::new(&mut rate).range(0. ..=max).speed(0.1),
                        );
                        let input = if let OperationKind::Joint(kind) = row.kind {
                            input.on_hover_text(tr!(
                                "time_estimates.default_allowance_is_minutes_per_joint",
                                JoineryRates::default_minutes(kind)
                            ))
                        } else {
                            input
                        };
                        if input.changed() {
                            match row.kind {
                                OperationKind::Cut(i) => {
                                    app.estimate_operation_allowances.cutting_minutes[i] = rate
                                }
                                OperationKind::Joint(kind) => {
                                    app.joinery_rates.set_minutes(kind, rate)
                                }
                                OperationKind::Route(_) => {
                                    app.router_rates.minutes_per_meter = rate
                                }
                                OperationKind::Treatment(_) => {}
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                    p.detail(ui, row.kind.rate_unit());
                }
                3 => {
                    if let Some(mut supplies) = row.supplies {
                        let decimals = currency::decimals(curr);
                        if p.field(
                            ui,
                            egui::DragValue::new(&mut supplies)
                                .range(0. ..=1e9)
                                .speed(if decimals == 0 { 1. } else { 0.1 })
                                .max_decimals(decimals),
                        )
                        .changed()
                        {
                            let rates = &mut app.estimate_operation_allowances;
                            match row.kind {
                                OperationKind::Cut(i) => rates.cutting_supplies[i] = supplies,
                                OperationKind::Joint(kind) => {
                                    rates.joint_supplies.insert(kind, supplies);
                                }
                                OperationKind::Route(profile) => {
                                    rates.router_supplies.insert(profile, supplies);
                                }
                                OperationKind::Treatment(_) => {}
                            }
                            ui.ctx().request_repaint();
                        }
                        p.detail(ui, operation_currency(curr));
                    } else {
                        ui.text_label("—");
                    }
                }
                4 => {
                    ui.text_label(operation_time(row.work));
                    if row.wait > 0. {
                        p.detail(
                            ui,
                            format!(
                                "{} · {}",
                                tr!("time_estimates.drying_waiting"),
                                operation_time(row.wait)
                            ),
                        );
                    }
                }
                _ => {
                    ui.text_label(operation_money(
                        curr,
                        operation_cost(pricing, row.work, row.supplies_cost()),
                    ));
                }
            },
        );
        match category {
            BreakdownCategory::Joinery => {
                p.detail(ui, joinery_scope());
                p.detail(ui, joinery_allowance_note());
            }
            BreakdownCategory::Router => {
                ui.horizontal_wrapped(|ui| {
                    ui.text_label(tr!("time_estimates.router_setup"));
                    if p.field(
                        ui,
                        egui::DragValue::new(&mut app.router_rates.setup_minutes)
                            .range(0. ..=f64::MAX)
                            .speed(0.1),
                    )
                    .changed()
                    {
                        ui.ctx().request_repaint();
                    }
                });
                p.card(Margin::symmetric(12, 9)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.;
                    note_heading(ui, p, tr!("estimate_page.routing_assumptions"), p.accent);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr!("time_estimates.router_allowance")).color(p.ink),
                        )
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr!("time_estimates.router_scope")).color(p.muted),
                        )
                        .wrap(),
                    );
                });
            }
            _ => {}
        }
    }
}

fn estimate_form(ui: &Ui) -> InspectorTable<2> {
    InspectorTable::new(ui.available_width(), [Column::flex(0.9), Column::flex(1.6)])
        .row_height(28.)
}

fn estimate_segments<T: Copy + PartialEq, L: AsRef<str>, const N: usize>(
    ui: &mut Ui,
    value: &mut T,
    choices: [(T, L); N],
) -> egui::Response {
    ui.scope(|ui| {
        crate::theme::segment_group_sized(ui, 2, 24., egui::vec2(4., 2.), |ui| {
            let available = ui.available_width();
            ui.set_min_width(available);
            let font = FontId::proportional(text_size::SECONDARY);
            let ink = Palette::for_ui(ui).ink;
            let widths = choices.each_ref().map(|(_, label)| {
                ui.painter()
                    .layout_no_wrap(label.as_ref().to_owned(), font.clone(), ink)
                    .size()
                    .x
                    .ceil()
                    + 8.
            });
            let gap = ui.spacing().item_spacing.x * N.saturating_sub(1) as f32;
            let extra = ((available - gap - widths.iter().sum::<f32>()).max(0.) / N as f32).floor();
            for ((option, label), width) in choices.into_iter().zip(widths) {
                let label = RichText::new(label.as_ref()).font(font.clone());
                let button = egui::Button::selectable(*value == option, label)
                    .wrap_mode(egui::TextWrapMode::Wrap);
                if ui
                    .add_sized([(width + extra).min(available), 24.], button)
                    .clicked()
                {
                    *value = option;
                }
            }
        });
    })
    .response
}

fn pricing_fields(
    ui: &mut Ui,
    pricing: &mut Pricing,
    catalog: &mut stock_settings::Settings,
    waste: [Option<f64>; 2],
) {
    let curr = catalog.currency.clone();
    let mut table = estimate_form(ui).row_height(30.);
    table.row(ui, "quote_labour_rate", |i, cell| {
        if i == 0 {
            let mut enabled = pricing.hourly.is_some();
            if cell
                .control_checkbox(&mut enabled, tr!("estimate_page.rate"))
                .changed()
            {
                pricing.hourly = enabled.then_some(0.);
            }
        } else {
            cell.with_layout(Layout::top_down_justified(Align::Max), |cell| {
                if let Some(rate) = &mut pricing.hourly {
                    cell.add(
                        currency::price_input(&curr, rate)
                            .suffix(" / h")
                            .clip_text(true),
                    );
                } else {
                    cell.add_enabled(false, egui::Button::new("—"));
                }
            });
        }
    });
    for (id, label, value) in [
        (
            "solid_wood_waste",
            tr!("estimate_page.solid_wood_waste"),
            waste[0],
        ),
        ("sheet_waste", tr!("estimate_page.sheet_waste"), waste[1]),
    ] {
        table.row(ui, id, |i, cell| {
            if i == 0 {
                cell.add(crate::natural_text::Label::new(RichText::new(label).weak()).wrap())
                    .on_hover_text(tr!("estimate_page.waste_hint"));
            } else {
                let text = value.map_or_else(
                    || "—".into(),
                    |v| tr!("cutting_view.percent", value = v.round()),
                );
                let height = cell.spacing().interact_size.y;
                crate::theme::ControlPalette::for_ui(cell)
                    .dimension_frame(cell, Margin::symmetric(8, 0), false, |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), height),
                            Layout::right_to_left(Align::Center),
                            |ui| ui.text_label(RichText::new(text).weak()),
                        )
                        .response
                    })
                    .on_hover_text(tr!("estimate_page.waste_hint"));
            }
        });
    }
    for (id, label, value, max) in [
        (
            "quote_markup",
            tr!("estimate_page.markup"),
            &mut pricing.markup,
            10000.,
        ),
        (
            "quote_vat",
            tr!("estimate_page.vat"),
            &mut pricing.vat,
            100.,
        ),
    ] {
        table.row(ui, id, |i, cell| {
            if i == 0 {
                cell.text_label(RichText::new(label).weak());
            } else {
                cell.with_layout(Layout::top_down_justified(Align::Max), |cell| {
                    cell.add(
                        egui::DragValue::new(&mut *value)
                            .range(0. ..=max)
                            .suffix(" %")
                            .clip_text(true),
                    );
                });
            }
        });
    }
    table.row(ui, "estimate_currency", |i, cell| {
        let hint = tr!("stock_settings.used_for_all_prices_and_cost_estimates_in");
        if i == 0 {
            cell.text_label(RichText::new(tr!("stock_settings.currency")).weak())
                .on_hover_text(hint);
        } else {
            let width = cell.available_width();
            currency::selector_with_width(
                cell,
                &mut catalog.currency,
                &mut catalog.currency_filter,
                width,
            )
            .on_hover_text(hint);
        }
    });
    table.field(
        ui,
        "estimate_rounding",
        tr!("estimate_page.round_price"),
        |ui| {
            let choices = Pricing::ROUNDING_STEPS.map(|step| {
                let label = if step == 0 {
                    tr!("common.none").into()
                } else {
                    step.to_string()
                };
                (step, label)
            });
            estimate_segments(ui, &mut pricing.rounding, choices)
        },
    );
}

// Allocate both tabs before painting either state. Active, hover and focus
// only change colours, so borders and button styling cannot shift the labels.
fn switch_mode(ui: &mut Ui, p: Paper, quote: &mut bool) {
    let font = egui::FontId::proportional(text_size::BODY);
    let labels = [tr!("estimate_page.breakdown"), tr!("estimate_page.quote")];
    let galleys = labels.map(|label| {
        ui.painter()
            .layout_no_wrap(label.into(), font.clone(), p.ink)
    });
    let widths = galleys.each_ref().map(|g| (g.size().x + 44.).max(84.));
    let (outer, _) = ui.allocate_exact_size(
        egui::vec2(widths.iter().sum::<f32>() + 10., 36.),
        Sense::hover(),
    );
    ui.painter().rect(
        outer,
        9.,
        p.bg,
        Stroke::new(1., p.line),
        egui::StrokeKind::Inside,
    );
    let mut x = outer.left() + 4.;
    let responses = std::array::from_fn::<_, 2, _>(|i| {
        let rect = Rect::from_min_size(egui::pos2(x, outer.top() + 4.), egui::vec2(widths[i], 28.));
        x += widths[i] + 2.;
        ui.interact(
            rect,
            egui::Id::unique(("estimate_stage/mode", i)),
            Sense::click(),
        )
    });
    if let Some(i) = responses.iter().position(|r| r.clicked()) {
        *quote = i == 1;
    }
    for (i, response) in responses.iter().enumerate() {
        let rect = response.rect;
        let selected = *quote == (i == 1);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), selected, labels[i])
        });
        if selected || response.hovered() || response.has_focus() {
            ui.painter().rect(
                rect,
                6.,
                if selected { p.panel } else { p.hovered },
                Stroke::new(1., if response.has_focus() { p.ink } else { p.line }),
                egui::StrokeKind::Inside,
            );
        }
        let ink = if selected { p.ink } else { p.muted };
        let start = rect.center().x - (galleys[i].size().x + 21.) * 0.5;
        crate::icons::sized_line_icon(
            ui.painter(),
            egui::pos2(start + 7., rect.center().y),
            ["cut_list", "export_pdf"][i],
            ink,
            15.,
        );
        ui.painter().galley_with_override_text_color(
            egui::pos2(start + 21., rect.center().y - galleys[i].size().y * 0.5),
            galleys[i].clone(),
            ink,
        );
    }
}

fn facts(ui: &mut Ui, p: Paper, totals: &Totals, curr: &str, minutes: f64) {
    let mut job = egui::text::LayoutJob::default();
    for (label, value) in std::iter::once((tr!("estimate_page.labour"), format_minutes(minutes)))
        .chain(totals.labels().map(|(name, v)| (name, money(curr, v))))
    {
        let gap = if job.text.is_empty() { "" } else { "    " };
        RichText::new(format!("{gap}{label} "))
            .size(text_size::SECONDARY)
            .color(p.muted)
            .append_to(&mut job, ui.style(), Default::default(), Align::Center);
        semibold_text(value, text_size::BODY)
            .color(p.ink)
            .append_to(&mut job, ui.style(), Default::default(), Align::Center);
    }
    ui.add(egui::Label::new(job).wrap());
}

fn quote_line(ui: &mut Ui, label: &str, value: String) {
    ui.horizontal_wrapped(|ui| {
        ui.text_label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.text_label(RichText::new(value).semibold())
        });
    });
}

impl BenchUpApp {
    fn breakdown(
        &mut self,
        ui: &mut Ui,
        p: Paper,
        d: &Data,
        curr: &str,
        totals: &Totals,
        reveal: Option<BreakdownCategory>,
    ) {
        if self.breakdown_is_empty() {
            use crate::empty_state::{EmptyState, Illustration};
            let open = EmptyState::new(tr!("empty.estimate"), tr!("empty.estimate_hint"))
                .illustrated(Illustration::Estimate)
                .show_action(ui, tr!("empty.design_action"));
            if open {
                self.start_in_parts(ui.ctx());
            }
            return;
        }
        kpis(ui, p, self.breakdown_kpis(d, curr, totals));
        ui.add_space(5.);
        stage_panel(ui, p, d, curr);
        ui.add_space(3.);
        let width = ui.available_width().max(600.);
        if d.stocks.iter().any(|row| row.price.is_none()) {
            p.card(Margin::same(12)).show(ui, |ui| {
                ui.text_label(tr!("empty.price_hint"));
                if ui.button(tr!("empty.material_action")).clicked() {
                    self.open_material_settings(ui.ctx());
                }
            });
        }
        material_table(ui, self.doc.display.units, p, d, &mut self.general_settings.stock, reveal, width);
        operations(ui, p, self, d, reveal, width);
        ui.add_space(10.);
        self.show_breakdown_notes(ui, p, d);
    }

    fn breakdown_is_empty(&self) -> bool {
        self.doc.model.objects.is_empty()
            && self.doc.model.connections.is_empty()
            && self.doc.model.edges.is_empty()
            && self.doc.model.faces.is_empty()
    }

    fn breakdown_kpis(&self, d: &Data, curr: &str, totals: &Totals) -> [(&'static str, String, String); 4] {
        let duration = &d.time.duration;
        let rate = self.estimate_pricing.hourly;
        let share = totals.cost.filter(|v| *v > 0.).map(|v| {
            tr!(
                "estimate_page.share",
                value = (100. * d.materials_and_supplies() / v).round() as u64
            )
        });
        let cost_detail = if d.partial {
            tr!("time_estimates.estimate_incomplete").to_owned()
        } else {
            share.unwrap_or_default()
        };
        [
            (
                tr!("estimate_page.labour"),
                format_minutes(duration.work),
                rate.map(|v| {
                    format!(
                        "{} · {} / h",
                        money(curr, Some(v * duration.work / 60.)),
                        money(curr, Some(v))
                    )
                })
                .unwrap_or_else(|| tr!("estimate_page.rate_needed").into()),
            ),
            (
                tr!("estimate_page.materials"),
                money(curr, Some(d.materials_and_supplies())),
                cost_detail,
            ),
            (
                tr!("estimate_page.net"),
                money(curr, totals.net),
                format!(
                    "{} {} %",
                    tr!("estimate_page.markup"),
                    self.estimate_pricing.markup
                ),
            ),
            (
                tr!("estimate_page.lead"),
                format_minutes(duration.work + duration.wait),
                format!(
                    "{} · {}",
                    tr!("time_estimates.drying_waiting"),
                    format_minutes(duration.wait)
                ),
            ),
        ]
    }

    fn breakdown_notes(&self, d: &Data) -> [String; 6] {
        let selected = !self.selected.is_empty();
        [
            if selected {
                tr!("time_estimates.materials_selected_parts")
            } else {
                tr!("time_estimates.materials_all_visible_parts")
            }
            .into(),
            format!(
                "{} · {}",
                if selected {
                    tr!("time_estimates.selected_wood_surfaces")
                } else {
                    tr!("time_estimates.visible_wood_surfaces")
                },
                self.doc.display.units.format_area(d.area),
            ),
            tr!("time_estimates.finishing_applies_only_to_objects_assigned_a_material").into(),
            tr!("time_estimates.includes_final_drying_objects_dry_together_between_steps").into(),
            tr!("wood_glue.estimate_note", area = glue_area_value(d.glue, self.doc.display.units)),
            tr!(
                "time_estimates.kerf_rotation",
                self.doc
                    .display
                    .units
                    .format_workshop_length(self.project.cutting_plan_layout.kerf_mm / 1000.),
                if self.project.cutting_plan_layout.allow_rotation {
                    tr!("time_estimates.rotation_on")
                } else {
                    tr!("time_estimates.rotation_off")
                }
            ),
        ]
    }

    fn show_breakdown_notes(&self, ui: &mut Ui, p: Paper, d: &Data) {
        let [scope, surfaces, finishing, drying, glue, kerf] = self.breakdown_notes(d);
        let groups: [(&str, &[String]); 3] = [
            (&scope, &[surfaces, glue]),
            (tr!("time_estimates.finishing"), &[finishing, drying]),
            (tr!("estimate_page.cutting_milling"), &[kerf]),
        ];
        p.card(Margin::same(14)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            note_heading(ui, p, tr!("quote.notes"), p.muted);
            ui.separator();
            let group = |ui: &mut Ui, (title, notes): (&str, &[String])| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    ui.add(
                        egui::Label::new(semibold_text(title, text_size::SECONDARY).color(p.ink))
                            .wrap(),
                    );
                    for note in notes {
                        ui.add(
                            egui::Label::new(
                                RichText::new(note.as_str())
                                    .size(text_size::SECONDARY)
                                    .color(p.muted),
                            )
                            .wrap(),
                        );
                    }
                });
            };
            if ui.available_width() >= 810. {
                ui.spacing_mut().item_spacing.x = 20.;
                ui.columns(groups.len(), |columns| {
                    for (ui, notes) in columns.iter_mut().zip(groups) {
                        group(ui, notes);
                    }
                });
            } else {
                for notes in groups {
                    group(ui, notes);
                }
            }
        });
    }

    pub(in crate::app) fn estimate_dashboard(
        &mut self,
        ui: &mut Ui,
        reveal: Option<BreakdownCategory>,
    ) {
        let p = Paper::new(Appearance::for_ui(ui));
        let d = Data::frame(self, ui.ctx());
        let curr = self.general_settings.stock.currency.clone();
        let totals = self.estimate_pricing.totals(
            d.materials_and_supplies(),
            d.time.duration.work,
            d.partial,
        );
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg))
            .show(ui, |ui| {
                Frame::new()
                    .fill(p.panel)
                    .inner_margin(Margin::symmetric(22, 12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if ui.available_width() > 930. {
                            ui.horizontal(|ui| {
                                switch_mode(ui, p, &mut self.estimate_quote);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    facts(ui, p, &totals, &curr, d.time.duration.work)
                                });
                            });
                        } else {
                            switch_mode(ui, p, &mut self.estimate_quote);
                            facts(ui, p, &totals, &curr, d.time.duration.work);
                        }
                    });
                let key = if self.estimate_quote {
                    "estimate_stage/quote"
                } else {
                    "estimate_stage/report"
                };
                let area = sidebar::restored_scroll_area(
                    ui,
                    key,
                    egui::ScrollArea::vertical()
                        .id_salt(key)
                        .auto_shrink([false, false]),
                );
                let out = area.show(ui, |ui| {
                    let pad = if ui.available_width() < 540. { 10 } else { 26 };
                    Frame::new()
                        .inner_margin(Margin::symmetric(pad, 22))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing = egui::vec2(10., 9.);
                            if self.estimate_quote {
                                quote_preview(ui, self, &d);
                            } else {
                                self.breakdown(ui, p, &d, &curr, &totals, reveal);
                            }
                        });
                });
                sidebar::remember_scroll(ui.ctx(), key, out.state.clamped_offset());
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutting_allowances_apply_to_cut_list_parts() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let stock = stock_settings::Stock {
            wood_type: stock_settings::WoodType::Plywood,
            width_mm: 600.,
            length_mm: 1200.,
            price: 25.,
            ..Default::default()
        };
        let model = &mut app.doc.model;
        let corners = [
            DVec3::ZERO,
            DVec3::X * 0.8,
            DVec3::new(0.8, 0.4, 0.),
            DVec3::Y * 0.4,
        ];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        model.push_pull(face, 0.019).unwrap();
        let panel = model
            .make_object(&model.root_entities(), false, "Panel")
            .unwrap();
        model.objects.get_mut(&panel).unwrap().stock_material_id = Some(stock.id);
        model.stock_materials.insert(stock.id, stock.definition());
        app.general_settings.stock.wood = vec![stock];
        app.estimate_operation_allowances.cutting_minutes[1] = 8.;
        app.estimate_operation_allowances.cutting_supplies[1] = 1.5;
        let data = Data::read(&mut app);
        let [row] = data.operations[0].as_slice() else {
            panic!("expected one cutting row")
        };
        assert!(matches!(row.kind, OperationKind::Cut(1)));
        assert_eq!(row.quantity, 1.);
        assert_eq!(data.time.duration.work, 8.);
        assert_eq!(data.materials_and_supplies(), 26.5);
    }

    #[test]
    fn breakdown_tables_share_column_boundaries_and_input_widths() {
        use crate::test_ui::ContextExt as _;

        for window_width in [420., 900.] {
            let ctx = egui::Context::default();
            let paper = Paper::new(true);
            let mut bounds = [[egui::Rangef::NOTHING; 6]; 3];
            ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Pos2::ZERO,
                        egui::vec2(window_width, 400.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let width = ui.available_width().max(600.);
                    for (index, (id, columns)) in [
                        ("stock", material_columns("Unit price")),
                        ("products", material_columns("Unit price")),
                        ("operations", operation_columns()),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        table(
                            ui,
                            paper,
                            id,
                            width,
                            columns,
                            &[()],
                            |column, _, ui| {
                                let cell = ui.available_rect_before_wrap().x_range();
                                bounds[index][column] = cell;
                                if (1..=3).contains(&column) {
                                    let input = paper.field(ui, egui::DragValue::new(&mut 12.5));
                                    assert!(
                                        (input.rect.width() - BREAKDOWN_FIELD_SIZE.x).abs() <= 1.
                                    );
                                    assert!((input.rect.right() - cell.max).abs() <= 1.);
                                }
                            },
                        );
                    }
                },
            );
            assert!(bounds[0].windows(2).all(|pair| pair[0].max < pair[1].min));
            assert_eq!(bounds[0], bounds[1]);
            assert_eq!(bounds[0], bounds[2]);
        }
    }

    #[test]
    fn estimate_tables_stand_out_in_every_theme() {
        fn contrast(a: Color32, b: Color32) -> f32 {
            let luminance = |color: Color32| {
                let [r, g, b, _] = egui::Rgba::from(color).to_array();
                0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
            };
            let (a, b) = (luminance(a), luminance(b));
            a.max(b) / a.min(b)
        }

        for theme in ColorTheme::ALL {
            for dark in [false, true] {
                let appearance = Appearance { theme, dark };
                let p = Paper::new(appearance);
                let fills = p.table;
                for bg in [p.bg, Palette::new(appearance).canvas] {
                    assert!(contrast(fills.header, bg) >= 1.25, "{appearance:?}");
                    assert!(contrast(fills.row, bg) >= 1.05, "{appearance:?}");
                }
                assert!(contrast(fills.header, fills.row) >= 1.25, "{appearance:?}");
                assert!(contrast(fills.field, p.bg) >= 1.08, "{appearance:?}");
                for fill in [fills.row, fills.hovered] {
                    assert!(contrast(fills.field, fill) >= 1.1, "{appearance:?}");
                    assert!(contrast(p.muted, fill) >= 4.5, "{appearance:?}");
                }
                for fill in [fills.header, fills.row, fills.hovered, fills.field] {
                    assert!(contrast(p.ink, fill) >= 4.5, "{appearance:?}");
                }
            }
        }
    }

    #[test]
    fn breakdown_table_header_follows_the_rounded_border() {
        use crate::test_ui::ContextExt as _;

        let p = Paper::new(true);
        for rows in [&["White oak"][..], &[]] {
            let ctx = egui::Context::default();
            let out = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(640., 200.))),
                    ..Default::default()
                },
                |ui| {
                    let width = ui.available_width();
                    table(
                        ui,
                        p,
                        "materials",
                        width,
                        material_columns("Unit price"),
                        rows,
                        |column, item, ui| {
                            if column == 0 {
                                ui.label(*item);
                            } else if column == 2 {
                                p.field(ui, egui::DragValue::new(&mut 12.5));
                            }
                        },
                    );
                },
            );
            let rect_with_fill = |fill| {
                out.shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Rect(rect) if rect.fill == fill => Some(rect),
                        _ => None,
                    })
                    .unwrap()
            };
            let border = rect_with_fill(p.table.row);
            let header = rect_with_fill(p.table.header);
            let interior = border.rect.shrink(border.stroke.width);
            assert_eq!(header.rect.left_top(), interior.left_top());
            assert_eq!(header.rect.right_top(), interior.right_top());
            let mut expected = border.corner_radius - border.stroke.width as u8;
            if !rows.is_empty() {
                let field = rect_with_fill(p.table.field);
                assert!(field.rect.top() >= header.rect.bottom());
                expected.sw = 0;
                expected.se = 0;
            }
            assert_eq!(header.corner_radius, expected);
        }
    }

    #[test]
    fn quote_tabs_keep_their_hitboxes_and_label_positions_through_clicks_at_both_widths() {
        use crate::test_ui::ContextExt as _;
        for width in [1848., 1032.] {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            let labels = [tr!("estimate_page.breakdown"), tr!("estimate_page.quote")];
            let frame = |app: &mut BenchUpApp, events: Vec<egui::Event>| {
                let out = ctx.run_test_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 850.))),
                        events,
                        ..Default::default()
                    },
                    |ui| app.estimate_stage(ui),
                );
                std::array::from_fn::<_, 2, _>(|i| {
                    let rect = ctx
                        .read_response(egui::Id::unique(("estimate_stage/mode", i)))
                        .unwrap()
                        .rect;
                    let text = out
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t)
                                if t.galley.job.text == labels[i] && rect.contains(t.pos) =>
                            {
                                Some(t.visual_bounding_rect())
                            }
                            _ => None,
                        })
                        .unwrap();
                    let icon = out
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                            _ => None,
                        })
                        .filter(|b| rect.contains_rect(*b) && b.right() < text.left())
                        .fold(Rect::NOTHING, Rect::union);
                    assert!(icon.is_positive());
                    let active = out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == rect && r.fill == Paper::new(ctx.global_style().visuals.dark_mode).panel));
                    assert_eq!(active, app.estimate_quote == (i == 1));
                    (rect, text, icon)
                })
            };
            frame(&mut app, vec![]);
            let base = frame(&mut app, vec![]);
            for i in [1, 0, 1, 0] {
                let pos = base[i].0.center();
                for pressed in [true, false] {
                    assert_eq!(
                        frame(
                            &mut app,
                            vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    button: egui::PointerButton::Primary,
                                    pressed,
                                    modifiers: egui::Modifiers::NONE
                                }
                            ]
                        ),
                        base
                    );
                }
                assert_eq!(app.estimate_quote, i == 1);
                assert_eq!(frame(&mut app, vec![]), base);
            }
        }
    }

    #[test]
    fn quote_uses_hands_on_minutes_adds_markup_before_tax_and_preserves_unknowns() {
        let p = Pricing {
            hourly: Some(40.),
            markup: 25.,
            vat: 20.,
            ..Default::default()
        };
        let t = p.totals(60., 60., false);
        assert_eq!(
            (t.cost, t.net, t.gross),
            (Some(100.), Some(125.), Some(150.))
        );
        let rounded = Pricing { rounding: 10, ..p }.totals(60., 60., false);
        assert_eq!(
            (rounded.cost, rounded.net, rounded.gross),
            (Some(100.), Some(130.), Some(156.))
        );
        assert!(p.totals(60., 60., true).gross.is_none());
        assert!(Pricing::default().totals(60., 60., false).cost.is_none());
        assert_eq!(Pricing::default().totals(60., 0., false).cost, Some(60.));
        assert_eq!(
            Pricing {
                hourly: Some(0.),
                ..p
            }
            .totals(60., 60., false)
            .cost,
            Some(60.)
        );
    }

    #[test]
    fn breakdown_navigation_returns_from_quote_to_the_requested_category() {
        use crate::test_ui::ContextExt as _;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut doc = Document::default();
        let edge = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        doc.model
            .routes
            .insert(edge, benchup_core::router::Settings::default());
        let mut app = BenchUpApp::with_document(doc, None, true);
        app.project.modified = false;
        app.estimate_quote = true;
        let frame = |app: &mut BenchUpApp, events| {
            ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1400., 850.))),
                    events,
                    ..Default::default()
                },
                |ui| app.estimate_stage(ui),
            )
        };
        frame(&mut app, vec![]);
        let out = frame(&mut app, vec![]);
        let router = out
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.job.text == tr!("router.router") && text.pos.x < 200. =>
                {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(router),
                    egui::Event::PointerButton {
                        pos: router,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(app.estimate_category, BreakdownCategory::Router);
        assert!(!app.estimate_quote);
        assert!(!app.project.modified);
    }
}
