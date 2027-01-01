//! Stock, finishing, whole-project joinery and routing estimates.
use benchup_core::tr;
use super::*;
use crate::inspector_table::{Column, InspectorTable, product_cell_text};
use benchup_core::{Model, router::Profile, surface_treatment::Task};
use benchup_core::{connections::ConnectionOperation, joinery::JointKind};
use std::collections::{BTreeMap, BTreeSet};

// Research checked 2026-10-29. These are planning assumptions, not universal benchmarks.
// Sanding: Teri Masaschi, 8–10 seconds/foot of travel:
// https://www.finewoodworking.com/project-guides/finishing/are-you-sanding-right
// Assume a 5-inch pad, 50% overlap and two traversals per grit:
// 2 / ((0.3048 / 9) * (0.127 / 2)) / 60 = 15.5 min/m², rounded to 16.
// Resene's stain-only allowance is 0.08 hours/m² = 4.8 min/m² (rounded to 5).
// Its three-coat polyurethane floor system is 0.29 hours/m² = 5.8 min/m²/coat
// (rounded to 6). This is a flat-surface proxy, not a furniture time study.
// Conditioner uses the stain apply/wipe rate as an explicit proxy.
// https://www.resene.com.au/paintdec/productivity-tables/index.htm
// Oil-based Minwax conditioner: 5–15 min penetration, stain within 2 hours.
// https://www.minwax.com/en/products/preparation/pre-stain-wood-conditioner
// PPG/Olympic penetrating oil-based stain: 8 hours minimum before topcoat.
// Faster formulations differ, so the user's label takes precedence.
// https://buyat.ppg.com/rep_pafpainttools_files/Olympic/TDB/626501.pdf
// Oil-based polyurethane: 4–6 hours between coats, 24 hours after the last
// coat before light use. Light use does not mean fully cured.
// https://www.minwax.com/en/products/protective-finishes/fast-drying-polyurethane
type WoodMaterials =
    std::collections::BTreeMap<benchup_core::MaterialId, benchup_core::StockMaterial>;

#[path = "estimate_dashboard.rs"]
mod dashboard;
pub(super) use dashboard::{
    BreakdownCategory, EstimateSettings, OperationAllowances, Pricing, QuoteOptions, QuoteRender,
    agent_breakdown,
};

pub(super) use benchup_core::surface_treatment::{Duration, Settings, Step};

pub(super) const JOINERY_SECTION_KEY: &str = "time_estimates_joinery";
fn joinery_scope() -> &'static str {
    tr!("time_estimates.counts_all_configured_wood_joints_regardless_of_selection")
}
fn joinery_allowance_note() -> &'static str {
    tr!("time_estimates.allowances_cover_layout_cutting_and_fitting_both_parts")
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct JoineryRates(BTreeMap<JointKind, f64>);

impl JoineryRates {
    // Planning allowances for a small shop using power tools and jigs. Simple
    // profiles take less time than joints with multiple cuts and more fitting.
    fn default_minutes(kind: JointKind) -> f64 {
        match kind {
            JointKind::MortiseTenon => 15.,
            JointKind::HalfLap => 8.,
            JointKind::TongueGroove => 8.,
            JointKind::Rabbet => 5.,
            JointKind::Dovetail => 25.,
            JointKind::Finger => 15.,
            JointKind::Screw | JointKind::PocketScrew | JointKind::Dowel | JointKind::Biscuit | JointKind::Domino => 5.,
            JointKind::Groove => 5.,
            JointKind::LooseTongue => 8.,
        }
    }

    pub(super) fn minutes(&self, kind: JointKind) -> f64 {
        self.0
            .get(&kind)
            .copied()
            .unwrap_or_else(|| Self::default_minutes(kind))
    }

    pub(super) fn set_minutes(&mut self, kind: JointKind, minutes: f64) {
        if minutes.is_finite() && minutes >= 0. {
            self.0.insert(kind, minutes);
        }
    }

    pub(super) fn sanitize(&mut self) {
        self.0
            .retain(|_, minutes| minutes.is_finite() && *minutes >= 0.);
    }
}

pub(super) const ROUTER_SECTION_KEY: &str = "time_estimates_router";

/// Editable planning allowances, rather than a machine feed-rate guarantee.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct RouterRates {
    pub setup_minutes: f64,
    pub minutes_per_meter: f64,
}

impl Default for RouterRates {
    fn default() -> Self {
        Self {
            setup_minutes: 5.,
            minutes_per_meter: 1.,
        }
    }
}

impl RouterRates {
    pub(super) fn work_minutes(&self, profiles: usize, meters: f64) -> f64 {
        self.setup_minutes * profiles as f64 + meters * self.minutes_per_meter
    }

    pub(super) fn sanitize(&mut self) {
        let defaults = Self::default();
        if !self.setup_minutes.is_finite() || self.setup_minutes < 0. {
            self.setup_minutes = defaults.setup_minutes;
        }
        if !self.minutes_per_meter.is_finite() || self.minutes_per_meter < 0. {
            self.minutes_per_meter = defaults.minutes_per_meter;
        }
    }
}

struct RouterRow {
    profile: Profile,
    count: usize,
    meters: f64,
}

impl RouterRow {
    fn work_minutes(&self, rates: &RouterRates) -> f64 {
        rates.work_minutes(1, self.meters)
    }
}

fn router_rows(model: &Model) -> Vec<RouterRow> {
    let mut totals = BTreeMap::<u8, (usize, f64)>::new();
    // Count source paths once. Tessellation, copies used for rendering and
    // selection must never multiply the machining allowance.
    for (&id, settings) in &model.routes {
        if settings.profile == Profile::None {
            continue;
        }
        let Some(edge) = model.edges.get(&id) else {
            continue;
        };
        let meters = model.edge_length(edge);
        if !meters.is_finite() || meters <= 0. {
            continue;
        }
        let total = totals.entry(settings.profile as u8).or_default();
        total.0 += 1;
        total.1 += meters;
    }
    Profile::ALL
        .into_iter()
        .chain([Profile::Library])
        .filter_map(|profile| {
            let &(count, meters) = totals.get(&(profile as u8))?;
            Some(RouterRow {
                profile,
                count,
                meters,
            })
        })
        .collect()
}

struct JoineryRow {
    kind: JointKind,
    count: usize,
    minutes_per_joint: f64,
}

impl JoineryRow {
    fn work_minutes(&self) -> f64 {
        self.count as f64 * self.minutes_per_joint
    }
}

struct TimeBreakdown {
    finishing: Vec<(Task, Duration, usize)>,
    joinery: [JoineryRow; JointKind::ALL.len()],
    joinery_work: f64,
    router: Vec<RouterRow>,
    router_work: f64,
    duration: Duration,
}

impl TimeBreakdown {
    fn has_routes(&self) -> bool { !self.router.is_empty() }

    fn has_joints(&self) -> bool {
        self.joinery.iter().any(|row| row.count > 0)
    }
}

// Model collections allow direct edits, so compare a source snapshot rather than
// relying on edit notifications. Scrolling only compares inputs; it never repeats
// face triangulation, solid measurement, or stock packing. Prices and units stay
// outside this cache so changing them updates the UI immediately.
#[derive(Default)]
pub(super) struct EstimateCache {
    source: Option<(Model, BTreeSet<u64>)>,
    glue_area: Option<f64>,
    area: Option<(WoodMaterials, std::collections::BTreeMap<u64, f64>)>,
    materials: Option<(
        crate::cutting_layout::Settings,
        Result<MaterialEstimate, String>,
    )>,
    #[cfg(test)]
    material_recomputations: usize,
    /// Set for one report on a model that cannot change meanwhile.
    single_use: bool,
}

struct MaterialEstimate {
    requirements: Vec<crate::cutting_plan::MaterialRequirement>,
    skipped: usize,
}

impl EstimateCache {
    /// For a single report, such as an agent's estimate. It keeps no copy of
    /// the model to compare later reads against.
    pub(super) fn single_use() -> Self {
        Self { single_use: true, ..Self::default() }
    }

    fn validate(&mut self, model: &Model, selected: &BTreeSet<u64>) {
        if self.single_use {
            return;
        }
        let model_changed = self.source.as_ref().is_none_or(|(source, _)| source != model);
        if model_changed {
            self.glue_area = None;
        }
        if model_changed || self.source.as_ref().is_some_and(|(_, selection)| selection != selected) {
            self.source = Some((model.clone(), selected.clone()));
            self.area = None;
            self.materials = None;
        }
    }

    fn area(
        &mut self,
        model: &Model,
        selected: &BTreeSet<u64>,
        catalog: &stock_settings::Settings,
    ) -> f64 {
        self.validate(model, selected);
        let wood = catalog.wood_definitions();
        if self
            .area
            .as_ref()
            .is_none_or(|(previous, _)| *previous != wood)
        {
            let area = treatment_areas(model, selected, |owner, parents| {
                object_has_wood_material(model, owner, parents, &wood)
            });
            self.area = Some((wood, area));
        }
        self.area.as_ref().unwrap().1.values().sum()
    }

    pub(super) fn plan_timing(
        &mut self,
        model: &Model,
        catalog: &stock_settings::Settings,
        settings: &Settings,
        joints: &JoineryRates,
        router: &RouterRates,
    ) -> (Duration, Vec<String>) {
        let empty = BTreeMap::new();
        let areas = if settings.any_enabled() || model.objects.values().any(|o| o.surface_treatment.any_enabled()) {
            self.area(model, &BTreeSet::new(), catalog);
            &self.area.as_ref().unwrap().1
        } else {
            &empty
        };
        let report = time_breakdown(model, areas, settings, joints, router);
        let rows = report.finishing.into_iter().map(|(task, duration, count)| {
            format!("{} · {} {} · {} {}", tr!("time_estimates.objects", count = count, title = task.label()),
                tr!("time_estimates.hands_on_work"), format_minutes(duration.work),
                tr!("time_estimates.drying_waiting"), format_minutes(duration.wait))
        }).collect();
        (report.duration, rows)
    }

    fn glue_area(&mut self, model: &Model, selected: &BTreeSet<u64>) -> f64 {
        self.validate(model, selected);
        *self.glue_area.get_or_insert_with(|| model.estimated_wood_glue_area(None))
    }

    fn materials(
        &mut self,
        model: &Model,
        selected: &BTreeSet<u64>,
        layout: crate::cutting_layout::Settings,
    ) -> &Result<MaterialEstimate, String> {
        let layout = crate::cutting_layout::Settings { show_joinery: false, ..layout };
        self.validate(model, selected);
        if self
            .materials
            .as_ref()
            .is_none_or(|(previous, _)| *previous != layout)
        {
            #[cfg(test)]
            {
                self.material_recomputations += 1;
            }
            self.materials = Some((
                layout,
                crate::cutting_plan::CuttingPlan::collect_assigned(model, selected, layout).map(|plan| {
                    MaterialEstimate {
                        requirements: plan.material_requirements(layout),
                        skipped: plan.skipped,
                    }
                }),
            ));
        }
        &self.materials.as_ref().unwrap().1
    }
}

fn object_has_wood_material(
    model: &Model,
    mut id: u64,
    parents: &std::collections::BTreeMap<u64, u64>,
    wood: &WoodMaterials,
) -> bool {
    loop {
        let object = &model.objects[&id];
        if let Some(material) = model.object_stock_material(object) {
            return if let Some(id) = object.stock_material_id {
                wood.contains_key(&id)
            } else {
                wood.values().any(|stock| stock == material)
            };
        }
        let Some(parent) = parents.get(&id) else {
            return false;
        };
        id = *parent;
    }
}

// Attribute each face once to its nearest object. Material inheritance still follows
// the nearest assigned ancestor, so a child's material overrides its parent's.
fn treatment_areas(
    model: &Model,
    selected: &BTreeSet<u64>,
    include: impl Fn(u64, &BTreeMap<u64, u64>) -> bool,
) -> std::collections::BTreeMap<u64, f64> {
    let expanded = model.expand_entities(selected);
    let parents: std::collections::BTreeMap<_, _> = model
        .objects
        .values()
        .flat_map(|object| object.entities.iter().map(move |id| (*id, object.id)))
        .collect();
    let covered = benchup_tools::finish_sides::covered_by_object(model);
    let mut areas = std::collections::BTreeMap::new();
    for face in model.faces.values().filter(|face| {
        !model.is_hidden(face.id) && (selected.is_empty() || expanded.contains(&face.id))
    }) {
        let Some(owner) = parents.get(&face.id).copied() else {
            continue;
        };
        if !include(owner, &parents) || covered.get(&owner).is_some_and(|faces| !faces.contains(&face.id)) {
            continue;
        }
        let area = model.face_area(face);
        if area.is_finite() && area > 0. {
            *areas.entry(owner).or_default() += area;
        }
    }
    areas
}

/// Live quotes use the project's cutting layout and the device's finishing
/// defaults for catalog wood. Object recipes override the defaults.
pub(super) fn agent_costs(
    model: &Model,
    selected: &BTreeSet<u64>,
    catalog: &stock_settings::Settings,
    layout: crate::cutting_layout::Settings,
    defaults: &Settings,
) -> serde_json::Value {
    use crate::cutting_plan::CuttingPlan;
    use serde_json::json;

    let code = currency::code(&catalog.currency);
    let factor = 10_f64.powi(currency::decimals(code) as i32);
    let money = |amount: f64| {
        let scaled = amount * factor;
        if scaled.is_finite() { scaled.round() / factor } else { amount }
    };
    let (plan, unassigned) = CuttingPlan::assigned_materials(model, selected, layout);
    let mut partial = plan.skipped > 0 || unassigned > 0;
    let mut wood_subtotal = 0.;
    let wood: Vec<_> = plan.material_requirements(layout).into_iter().map(|row| {
        let price = catalog.wood_price(row.material_id, &row.material);
        let amount = price.map(|price| price * row.quantity as f64);
        wood_subtotal += amount.unwrap_or_default();
        partial |= price.is_none() || row.excluded > 0;
        let [thickness_mm, width_mm, length_mm] = row.material.dimensions.map(|size| size as f64 / 10.);
        json!({
            "material_id": row.material_id, "name": row.material.name,
            "thickness_mm": thickness_mm, "width_mm": width_mm, "length_mm": length_mm,
            "quantity": row.quantity, "excluded_parts": row.excluded,
            "price_per_piece": price, "amount": amount.map(money),
        })
    }).collect();
    let mut finishing_subtotal = 0.;
    let default_wood = defaults.any_enabled().then(|| catalog.wood_definitions());
    let areas = treatment_areas(model, selected, |owner, parents| {
        model.objects[&owner].surface_treatment_override().is_some()
            || default_wood.as_ref().is_some_and(|wood| object_has_wood_material(model, owner, parents, wood))
    });
    let finishing: Vec<_> = finishing_costs(model, &areas, defaults, &catalog.finishes)
        .into_iter().map(|cost| {
            finishing_subtotal += cost.amount.unwrap_or_default();
            partial |= cost.amount.is_none();
            json!({
                "product_id": cost.product_id, "name": cost.name,
                "containers": cost.containers, "price_per_container": cost.price,
                "amount": cost.amount.map(money), "issue": cost.issue,
            })
        }).collect();
    let hardware_subtotal = model.hardware_cost(selected);
    let subtotal = wood_subtotal + finishing_subtotal + hardware_subtotal;
    partial |= !subtotal.is_finite();
    json!({
        "available": true, "currency": code, "partial": partial,
        "wood_subtotal": money(wood_subtotal),
        "hardware_subtotal": money(hardware_subtotal),
        "finishing_subtotal": money(finishing_subtotal),
        "subtotal": money(subtotal),
        "wood": wood, "finishing": finishing,
        "unassigned_parts": unassigned, "skipped_parts": plan.skipped,
    })
}

fn object_tasks(
    model: &Model,
    areas: &std::collections::BTreeMap<u64, f64>,
    defaults: &Settings,
) -> Vec<(Task, Duration, usize)> {
    let mut groups = BTreeMap::<Task, (Duration, usize)>::new();
    for (id, area) in areas {
        let mut settings = model.objects[id]
            .surface_treatment_override()
            .unwrap_or(defaults)
            .clone();
        settings.sanitize();
        for (task, duration) in settings.tasks(*area) {
            let (total, count) = groups.entry(task).or_default();
            total.work += duration.work;
            // Objects dry together after each coat; wait for the slowest one.
            total.wait = total.wait.max(duration.wait);
            *count += 1;
        }
    }
    groups
        .into_iter()
        .map(|(task, (duration, count))| (task, duration, count))
        .collect()
}

fn time_breakdown(
    model: &Model,
    areas: &BTreeMap<u64, f64>,
    settings: &Settings,
    rates: &JoineryRates,
    router_rates: &RouterRates,
) -> TimeBreakdown {
    let mut counts = BTreeMap::new();
    // The persisted relation is the unit of work, even if it has multiple cuts
    // or shares a member with other joints.
    for connection in model.connections.values() {
        if let ConnectionOperation::Joinery(settings) = &connection.operation {
            *counts.entry(settings.kind).or_insert(0) += 1;
        }
    }
    let joinery = JointKind::ALL.map(|kind| JoineryRow {
        kind,
        count: counts.get(&kind).copied().unwrap_or_default(),
        minutes_per_joint: rates.minutes(kind),
    });
    let joinery_work = joinery.iter().map(JoineryRow::work_minutes).sum();
    let router = router_rows(model);
    let router_work = router.iter().map(|row| row.work_minutes(router_rates)).sum::<f64>();
    let finishing = object_tasks(model, areas, settings);
    let duration = finishing.iter().fold(
        Duration {
            work: joinery_work + router_work,
            wait: 0.,
        },
        |total, (_, task, _)| Duration {
            work: total.work + task.work,
            wait: total.wait + task.wait,
        },
    );
    TimeBreakdown {
        finishing,
        joinery,
        joinery_work,
        router,
        router_work,
        duration,
    }
}

#[derive(Debug)]
struct FinishCost {
    product_id: Option<benchup_core::MaterialId>,
    name: String,
    kind: Option<finish_settings::FinishType>,
    containers: Option<f64>,
    price: Option<f64>,
    amount: Option<f64>,
    issue: Option<&'static str>,
}

fn finishing_costs(
    model: &Model,
    areas: &std::collections::BTreeMap<u64, f64>,
    defaults: &Settings,
    products: &[finish_settings::Finish],
) -> Vec<FinishCost> {
    let mut demand = std::collections::BTreeMap::<Option<benchup_core::MaterialId>, f64>::new();
    for (id, area) in areas {
        if !area.is_finite() || *area <= 0. {
            continue;
        }
        let mut settings = model.objects[id]
            .surface_treatment_override()
            .unwrap_or(defaults)
            .clone();
        settings.sanitize();
        for step in [&settings.pre_stain, &settings.stain, &settings.varnish] {
            if step.enabled {
                *demand.entry(step.product_id).or_default() += area * f64::from(step.coats);
            }
        }
    }
    demand
        .into_iter()
        .map(|(id, area)| {
            let product = id.and_then(|id| products.iter().find(|product| product.id == id));
            let Some(product) = product else {
                return FinishCost {
                    product_id: id,
                    name: if id.is_some() {
                        tr!("time_estimates.unavailable_finishing_product")
                    } else {
                        tr!("time_estimates.unassigned_finishing_product")
                    }
                    .into(),
                    kind: None,
                    containers: None,
                    price: None,
                    amount: None,
                    issue: Some(tr!("time_estimates.choose_a_product_for_each_enabled_finishing_step")),
                };
            };
            // Coverage is specified for the exact configured container, regardless of
            // its volume or mass unit. Never convert mass to volume or assume density.
            let containers = product
                .coverage_m2_per_container
                .filter(|coverage| coverage.is_finite() && *coverage > 0.)
                .map(|coverage| (area / coverage).ceil())
                .filter(|quantity| quantity.is_finite() && *quantity > 0.);
            let price = (product.price.is_finite() && product.price > 0.).then_some(product.price);
            let amount = containers
                .zip(price)
                .map(|(quantity, price)| quantity * price)
                .filter(|amount| amount.is_finite());
            FinishCost {
                product_id: id,
                name: product.name.clone(),
                kind: Some(product.finish_type),
                containers,
                price,
                amount,
                issue: if containers.is_none() {
                    Some(tr!("time_estimates.coverage_missing_set_m2_per_container_per_coat"))
                } else if price.is_none() {
                    Some(tr!("time_estimates.price_missing_set_the_price_per_container_in"))
                } else if amount.is_none() {
                    Some(tr!("time_estimates.cost_exceeds_estimate_range"))
                } else {
                    None
                },
            }
        })
        .collect()
}

/// Shared by the estimate breakdown and the material cost inspector.
#[derive(Clone, Copy)]
struct EstimateTableColors {
    header: Color32,
    row: Color32,
    hovered: Color32,
    field: Color32,
}

impl EstimateTableColors {
    fn new(colors: Palette, dark: bool) -> Self {
        // Dark card surfaces can be very close to the page behind the table.
        let row = colors.surface.lerp_to_gamma(colors.ink, if dark { 0.05 } else { 0. });
        Self {
            header: colors.border.lerp_to_gamma(colors.ink, 0.10),
            row,
            hovered: if dark {
                colors.hovered.lerp_to_gamma(colors.ink, 0.04)
            } else {
                colors.hovered.lerp_to_gamma(row, 0.30)
            },
            field: row.lerp_to_gamma(colors.ink, 0.14),
        }
    }
}

// Monetary values always occupy one line; egui exposes the full value on hover
// when it needs to elide the text to fit a narrow inspector column.
fn price_text(ui: &mut egui::Ui, text: RichText) {
    ui.add(crate::natural_text::Label::new(text).truncate());
}

fn cost_group(ui: &mut egui::Ui, label: &str) {
    let colors = Palette::for_ui(ui);
    ui.separator();
    ui.add(
        crate::natural_text::Label::new(
            RichText::new(label).small().semibold().color(colors.muted),
        )
        .truncate(),
    );
}

fn finishing_cost_rows(
    ui: &mut egui::Ui,
    table: &mut InspectorTable<4>,
    costs: &[FinishCost],
    currency: &str,
    row_fill: Color32,
) {
    let colors = Palette::for_ui(ui);
    for kind in finish_settings::FinishType::ALL
        .into_iter()
        .map(Some)
        .chain([None])
    {
        if !costs.iter().any(|cost| cost.kind == kind) {
            continue;
        }
        cost_group(
            ui,
            kind.map_or(tr!("time_estimates.unresolved_finishing_products"), |kind| kind.label()),
        );
        for (index, cost) in costs
            .iter()
            .enumerate()
            .filter(|(_, cost)| cost.kind == kind)
        {
            table.row_filled(ui, ("finish_cost", index), Some(row_fill), |column, ui| {
                let text = match column {
                    0 => cost.name.clone(),
                    1 => cost
                        .containers
                        .map(|value| tr!("time_estimates.container_count", value = value))
                        .unwrap_or_else(|| "—".into()),
                    2 => cost
                        .price
                        .map(|value| currency::format_value(currency, value))
                        .unwrap_or_else(|| "—".into()),
                    _ => cost
                        .amount
                        .map(|value| currency::format_value(currency, value))
                        .unwrap_or_else(|| "—".into()),
                };
                if column >= 2 {
                    price_text(ui, RichText::new(text).semibold());
                    return;
                }
                let mut lines = vec![RichText::new(text).semibold()];
                if column == 0 {
                    if let Some(issue) = cost.issue {
                        lines.push(RichText::new(issue).small().color(colors.accent));
                    }
                }
                product_cell_text(ui, lines);
            });
        }
    }
}

fn glue_area_value(area: f64, units: benchup_core::UnitSettings) -> String {
    let text = units.format_area(area);
    if area > 0. && text == units.format_area(0.) {
        format!("{:.2e} {}", area / units.area.factor(), units.area.symbol())
    } else {
        text
    }
}

pub(super) fn format_minutes(minutes: f64) -> String {
    // Keep fractional-minute work visible without inflating the total of zero steps.
    if !minutes.is_finite() || minutes >= u64::MAX as f64 {
        return tr!("time_estimates.exceeds_estimate_range").into();
    }
    if minutes > 0. && minutes < 1. {
        return "<1 min".into();
    }
    let rounded = minutes.round() as u64;
    tr!("time_estimates.h_min", rounded / 60, rounded % 60)
}

fn inspector_inset(ui: &mut egui::Ui, border: bool, body: impl FnOnce(&mut egui::Ui)) {
    let colors = Palette::for_ui(ui);
    let mut frame = egui::Frame::new().fill(colors.canvas).corner_radius(5).inner_margin(10);
    if border { frame = frame.stroke(Stroke::new(1., colors.border)); }
    frame.show(ui, body);
}

fn joinery_controls(ui: &mut egui::Ui, rows: &[JoineryRow], rates: &mut JoineryRates) {
    sidebar::inspector_section(
        ui,
        tr!("time_estimates.joinery_whole_project"),
        JOINERY_SECTION_KEY,
        true,
        |ui| {
            ui.text_weak(joinery_scope());
            let mut table = InspectorTable::new(
                ui.available_width(),
                [
                    Column::flex(0.35),
                    Column::flex(0.15),
                    Column::flex(0.25),
                    Column::flex(0.25),
                ],
            )
            .striped();
            table.row(ui, "joinery_headers", |column, ui| {
                ui.text_label(
                    RichText::new(
                        [
                            tr!("time_estimates.joint"),
                            tr!("time_estimates.count"),
                            tr!("time_estimates.min_joint"),
                            tr!("time_estimates.hands_on"),
                        ][column],
                    )
                    .semibold(),
                );
            });
            for row in rows {
                table.row(ui, row.kind, |column, ui| match column {
                    0 => {
                        ui.text_label(row.kind.label());
                    }
                    1 => {
                        ui.text_label(row.count.to_string());
                    }
                    2 => {
                        let mut minutes = row.minutes_per_joint;
                        if ui
                            .add_sized(
                                [ui.available_width(), ui.spacing().interact_size.y],
                                egui::DragValue::new(&mut minutes)
                                    .speed(0.5)
                                    .range(0.0..=f64::MAX),
                            )
                            .on_hover_text(tr!(
                                "time_estimates.default_allowance_is_minutes_per_joint",
                                JoineryRates::default_minutes(row.kind)
                            ))
                            .changed()
                        {
                            rates.set_minutes(row.kind, minutes);
                            ui.ctx().request_repaint();
                        }
                    }
                    _ => {
                        ui.text_label(format_minutes(row.work_minutes()));
                    }
                });
            }
            ui.text_weak(joinery_allowance_note());
        },
    );
}

fn router_controls(
    ui: &mut egui::Ui,
    rows: &[RouterRow],
    rates: &mut RouterRates,
    units: &benchup_core::UnitSettings,
) {
    sidebar::inspector_section(
        ui,
        tr!("time_estimates.router_whole_project"),
        ROUTER_SECTION_KEY,
        false,
        |ui| router_estimate_contents(ui, rows, rates, units),
    );
}

fn router_estimate_contents(
    ui: &mut egui::Ui,
    rows: &[RouterRow],
    rates: &mut RouterRates,
    units: &benchup_core::UnitSettings,
) {
    ui.text_weak(tr!("time_estimates.router_scope"));
    for (id, label, minutes) in [
        (
            "router_setup",
            tr!("time_estimates.router_setup"),
            &mut rates.setup_minutes,
        ),
        (
            "router_rate",
            tr!("time_estimates.router_rate"),
            &mut rates.minutes_per_meter,
        ),
    ] {
        if crate::inspector_table::inspector_field(ui, id, label, |ui| {
            ui.add_sized(
                [ui.available_width(), ui.spacing().interact_size.y],
                egui::DragValue::new(minutes)
                    .range(0. ..=f64::MAX)
                    .speed(0.1),
            )
        })
        .changed()
        {
            ui.ctx().request_repaint();
        }
    }
    let mut table = InspectorTable::new(
        ui.available_width(),
        [
            Column::flex(0.32),
            Column::flex(0.14),
            Column::flex(0.27),
            Column::flex(0.27),
        ],
    )
    .striped();
    table.header(
        ui,
        [
            tr!("router.profile"),
            tr!("time_estimates.count"),
            tr!("app.length"),
            tr!("time_estimates.hands_on"),
        ],
    );
    for row in rows {
        table.row(ui, row.profile as u8, |column, ui| {
            ui.text_label(match column {
                0 => row.profile.label().to_owned(),
                1 => row.count.to_string(),
                2 => units.format_length(row.meters),
                _ => format_minutes(row.work_minutes(rates)),
            });
        });
    }
    let work = rows.iter().map(|row| row.work_minutes(rates)).sum::<f64>();
    table.row(ui, "router_total", |column, ui| {
        ui.text_label(match column {
            0 => tr!("time_estimates.total").to_owned(),
            3 => format_minutes(work),
            _ => String::new(),
        });
    });
    if rows.is_empty() {
        ui.text_weak(tr!("time_estimates.router_empty"));
    }
    ui.text_weak(tr!("time_estimates.router_allowance"));
}

fn rate_input(ui: &mut egui::Ui, rate: &mut f64) {
    ui.add(egui::DragValue::new(rate).speed(0.5).range(0.0..=f64::MAX));
}

fn wait_input(ui: &mut egui::Ui, hours: &mut f64) {
    ui.add(
        egui::DragValue::new(hours)
            .speed(0.25)
            .range(0.0..=f64::MAX)
            .suffix(" h"),
    );
}

fn finish_controls(
    ui: &mut egui::Ui,
    title: &str,
    wait_label: &str,
    key: &'static str,
    step: &mut Step,
    products: &[finish_settings::Finish],
    filter: &mut String,
    stage: finish_settings::FinishType,
) {
    let summary = products
        .iter()
        .find(|p| Some(p.id) == step.product_id)
        .map(|p| p.name.as_str())
        .unwrap_or_default();
    settings_ui::finish_step(ui, key, title, summary, &mut step.enabled, |ui| {
        settings_ui::fields(
            ui,
            "application",
            [
                tr!("time_estimates.product"),
                tr!("time_estimates.minutes_m2"),
                tr!("time_estimates.coats"),
                wait_label,
            ],
            |column, ui| match column {
                0 => {
                    finish_settings::selector(ui, key, &mut step.product_id, products, filter);
                }
                1 => rate_input(ui, &mut step.minutes_per_m2),
                2 => {
                    ui.add(egui::DragValue::new(&mut step.coats).range(1..=100));
                }
                _ => wait_input(ui, &mut step.drying_hours),
            },
        );
        if products.is_empty() {
            ui.text_weak(tr!(
                "time_estimates.add_finishing_products_in_settings_material"
            ));
        } else if step
            .product_id
            .is_some_and(|id| !products.iter().any(|product| product.id == id))
        {
            ui.text_weak(tr!(
                "time_estimates.the_selected_product_is_no_longer_in_settings"
            ));
        }
        let mut separate = step.final_drying_hours.is_some();
        if ui
            .control_checkbox(
                &mut separate,
                tr!("time_estimates.different_wait_after_final_coat"),
            )
            .changed()
        {
            step.final_drying_hours = separate.then_some(step.drying_hours);
        }
        if let Some(hours) = &mut step.final_drying_hours {
            let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]);
            table.row(ui, (key, "final_wait"), |column, ui| {
                if column == 0 {
                    ui.text_label(tr!("time_estimates.final_wait"));
                } else {
                    wait_input(ui, hours);
                }
            });
        }
        let product = products
            .iter()
            .find(|product| Some(product.id) == step.product_id);
        let (tint, strength, sheen) = product.map_or_else(|| stage.preset(), |p| p.visual_preset());
        let visual = product.map_or_else(Default::default, |p| p.appearance);
        settings_ui::fields(
            ui,
            "appearance",
            [
                tr!("finish_settings.appearance_color"),
                tr!("finish_settings.coat_strength"),
                tr!("finish_settings.sheen"),
            ],
            |column, ui| match column {
                0 => {
                    finish_settings::tint_input(ui, &mut step.appearance.tint, visual.tint.or(tint))
                }
                1 => finish_settings::strength_input(
                    ui,
                    &mut step.appearance.strength,
                    visual.strength.unwrap_or(strength),
                ),
                _ => finish_settings::sheen_input(
                    ui,
                    &mut step.appearance.sheen,
                    visual.sheen.unwrap_or(sheen),
                ),
            },
        );
    });
}

/// Editor for surface treatment defaults.
pub(super) fn treatment_controls(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    products: &[finish_settings::Finish],
    filters: &mut std::collections::BTreeMap<String, String>,
    finishing: &mut bool,
) {
    settings_ui::tabs(ui, |ui| {
        settings_ui::tab(ui, finishing, false, tr!("time_estimates.sanding"));
        settings_ui::tab(ui, finishing, true, tr!("time_estimates.finishing"));
    });
    settings.sanitize();
    if !*finishing {
        let add = settings_ui::heading_add(
            ui,
            tr!("settings.sanding_sequence"),
            tr!("time_estimates.add_grit"),
        );
        ui.add_space(8.);
        settings_ui::table_panel(ui, |ui| {
            let mut remove = None;
            let mut swap = None;
            let mut table = InspectorTable::new(
                ui.available_width(),
                [
                    Column::fixed(114.),
                    Column::flex(1.),
                    Column::flex(1.2),
                    Column::flex(1.5),
                    Column::flex(1.7),
                    Column::fixed(75.),
                ],
            )
            .settings_rows(if settings.sanding.len() > 4 { 46. } else { 60. });
            table.header(
                ui,
                [
                    tr!("settings.order"),
                    tr!("common.apply"),
                    tr!("time_estimates.grit_3"),
                    tr!("time_estimates.minutes_m2"),
                    tr!("time_estimates.between_coats"),
                    "",
                ],
            );
            for i in 0..settings.sanding_grits.len() {
                let mut grit = settings.sanding_grits[i];
                table.row(ui, ("sanding", i), |column, ui| match column {
                    0 => {
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(i > 0, egui::Button::new("↑").frame(false))
                                .on_hover_text(tr!("finish_settings.move_sanding_up"))
                                .clicked()
                            {
                                swap = Some((i, i - 1));
                            }
                            if ui
                                .add_enabled(
                                    i + 1 < settings.sanding.len(),
                                    egui::Button::new("↓").frame(false),
                                )
                                .on_hover_text(tr!("finish_settings.move_sanding_down"))
                                .clicked()
                            {
                                swap = Some((i, i + 1));
                            }
                        });
                    }
                    1 => {
                        ui.control_checkbox(&mut settings.sanding[i].enabled, "");
                    }
                    2 => {
                        ui.add(
                            egui::DragValue::new(&mut grit)
                                .range(1..=u32::MAX)
                                .speed(1.),
                        )
                        .on_hover_text(tr!(
                            "time_estimates.enter_any_positive_grit_number_including_values_above"
                        ));
                    }
                    3 => {
                        ui.add_enabled_ui(settings.sanding[i].enabled, |ui| {
                            rate_input(ui, &mut settings.sanding[i].minutes_per_m2)
                        });
                    }
                    4 => {
                        ui.control_checkbox(&mut settings.sanding_after_varnish[i], "")
                            .on_hover_text(tr!(
                                "time_estimates.between_varnish_coats_sand_after_each_coat_except"
                            ));
                    }
                    _ => {
                        if settings_ui::remove(ui).clicked() {
                            remove = Some(i);
                        }
                    }
                });
                if !settings.sanding_grits.contains(&grit) {
                    settings.sanding_grits[i] = grit;
                }
            }
            if let Some(i) = remove {
                settings.sanding_grits.remove(i);
                settings.sanding.remove(i);
                settings.sanding_after_varnish.remove(i);
            } else if let Some((i, j)) = swap {
                settings.sanding_grits.swap(i, j);
                settings.sanding.swap(i, j);
                settings.sanding_after_varnish.swap(i, j);
            }
            if add {
                let mut grit = settings
                    .sanding_grits
                    .iter()
                    .copied()
                    .max()
                    .unwrap_or(0)
                    .saturating_add(80)
                    .max(1);
                if settings.sanding_grits.contains(&grit) {
                    grit = (1..=u32::MAX)
                        .find(|value| !settings.sanding_grits.contains(value))
                        .unwrap_or(1);
                }
                settings.sanding_grits.push(grit);
                settings.sanding.push(Step {
                    enabled: true,
                    ..Step::default()
                });
                settings.sanding_after_varnish.push(false);
            }
        });
        ui.add_space(8.);
        settings_ui::note(
            ui,
            tr!("time_estimates.between_coats_applies_to_varnish_only_enable_varnish"),
        );
    } else {
        let wait = tr!("time_estimates.wait_per_coat");
        for (title, wait_label, key, step, stage) in [
            (
                tr!("time_estimates.pre_stain"),
                tr!("time_estimates.soak_per_coat"),
                "settings/treatment/pre_stain",
                &mut settings.pre_stain,
                finish_settings::FinishType::PreStain,
            ),
            (
                tr!("time_estimates.stain"),
                wait,
                "settings/treatment/stain",
                &mut settings.stain,
                finish_settings::FinishType::Stain,
            ),
            (
                tr!("time_estimates.varnish"),
                wait,
                "settings/treatment/varnish",
                &mut settings.varnish,
                finish_settings::FinishType::Varnish,
            ),
        ] {
            finish_controls(
                ui,
                title,
                wait_label,
                key,
                step,
                products,
                filters.entry(key.into()).or_default(),
                stage,
            );
        }
        ui.text_weak(tr!("finish_settings.viewport_preview_help"));
    }
    settings.sanitize();
}

/// Only the inputs needed for a report cross the worker boundary; no history,
/// rendering resources or account state is copied.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct PdfInput {
    name: String,
    model: std::sync::Arc<Model>,
    selected: BTreeSet<u64>,
    display: benchup_core::DisplaySettings,
    settings: Settings,
    joinery_rates: JoineryRates,
    #[serde(default)]
    router_rates: RouterRates,
    #[serde(default)]
    pricing: Pricing,
    #[serde(default)]
    operation_allowances: OperationAllowances,
    stock: stock_settings::Settings,
    layout: crate::cutting_layout::Settings,
}
impl PdfInput {
    pub(super) fn render(self) -> Result<Vec<u8>, String> {
        let mut app = self.into_app();
        crate::estimate_pdf::render(&app.time_estimate_report())
    }

    pub(super) fn render_breakdown(self) -> Result<Vec<u8>, String> {
        self.into_app().render_estimate_breakdown()
    }

    fn into_app(self) -> BenchUpApp {
        let mut app = BenchUpApp::with_document(Document {
            name: self.name, model: std::sync::Arc::unwrap_or_clone(self.model), display: self.display,
            ..Default::default()
        }, None, false);
        app.selected = self.selected;
        app.time_estimates = self.settings;
        app.joinery_rates = self.joinery_rates;
        app.router_rates = self.router_rates;
        app.estimate_pricing = self.pricing;
        app.estimate_operation_allowances = self.operation_allowances;
        app.general_settings.stock = self.stock;
        app.project.cutting_plan_layout = self.layout;
        app
    }
}

impl BenchUpApp {
    pub(super) fn export_time_estimates(&mut self, ctx: &egui::Context) {
        if self.project.blocked() {
            return;
        }
        self.queue_pdf_export(ctx, pdf_export::Kind::Estimates);
    }

    pub(super) fn estimate_pdf_input(&mut self, ctx: &egui::Context) -> PdfInput {
        self.document_revision(ctx);
        PdfInput {
            name: self.doc.name.clone(), model: self.document_model.shared(),
            selected: self.selected.clone(), display: self.doc.display.clone(),
            settings: self.time_estimates.clone(), joinery_rates: self.joinery_rates.clone(),
            router_rates: self.router_rates,
            pricing: self.estimate_pricing,
            operation_allowances: self.estimate_operation_allowances.clone(),
            stock: self.general_settings.stock.clone(), layout: self.project.cutting_plan_layout,
        }
    }

    fn time_estimate_report(&mut self) -> crate::estimate_pdf::Report {
        use crate::estimate_pdf::{Group, Report};
        let area = self.estimate_cache.area(
            &self.doc.model,
            &self.selected,
            &self.general_settings.stock,
        );
        let areas = &self.estimate_cache.area.as_ref().unwrap().1;
        let time = time_breakdown(
            &self.doc.model,
            areas,
            &self.time_estimates,
            &self.joinery_rates,
            &self.router_rates,
        );
        let finishes = finishing_costs(
            &self.doc.model,
            areas,
            &self.time_estimates,
            &self.general_settings.stock.finishes,
        );
        let duration = &time.duration;
        let catalog = &self.general_settings.stock;
        let mut total: f64 = finishes.iter().filter_map(|cost| cost.amount).sum();
        let mut partial = finishes.iter().any(|cost| cost.amount.is_none());
        let mut report = Report {
            name: self.doc.name.clone(),
            currency: currency::code(&catalog.currency).into(),
            tasks: time
                .has_joints()
                .then(|| {
                    [
                        tr!("time_estimates.joinery_whole_project_2").into(),
                        format_minutes(time.joinery_work),
                        format_minutes(0.),
                    ]
                })
                .into_iter()
                .chain(time.has_routes().then(|| [
                    tr!("time_estimates.router_task").into(), format_minutes(time.router_work), format_minutes(0.),
                ]))
                .chain(time.finishing.iter().map(|(task, duration, count)| {
                    [
                        tr!("time_estimates.objects", count = *count, title = task.label()),
                        format_minutes(duration.work),
                        format_minutes(duration.wait),
                    ]
                }))
                .collect(),
            joinery: time
                .joinery
                .iter()
                .filter(|row| row.count > 0)
                .map(|row| {
                    [
                        row.kind.label().into(),
                        row.count.to_string(),
                        row.minutes_per_joint.to_string(),
                        format_minutes(row.work_minutes()),
                    ]
                })
                .collect(),
            totals: [
                format_minutes(duration.work + duration.wait),
                format_minutes(duration.work),
                format_minutes(duration.wait),
            ],
            ..Default::default()
        };
        report.notes.push(tr!("time_estimates.wood_surfaces_finishing_applies_only_to_objects_assigned",
            self.doc.display.units.format_area(area), if self.selected.is_empty() { tr!("time_estimates.visible") } else { tr!("time_estimates.selected") }));
        if time.has_routes() {
            report.notes.push(tr!("time_estimates.router_report_note",
                setup = self.router_rates.setup_minutes, rate = self.router_rates.minutes_per_meter));
        }
        report.notes.push(tr!(
            "time_estimates.joinery_whole_project_3",
            JOINERY_SCOPE = joinery_scope(),
            JOINERY_ALLOWANCE_NOTE = joinery_allowance_note(),
        ));
        report.notes.push(tr!("time_estimates.kerf_rotation_stock_uses_each_part_s_full",
            self.doc.display.units.format_workshop_length(self.project.cutting_plan_layout.kerf_mm / 1000.),
            if self.project.cutting_plan_layout.allow_rotation { tr!("time_estimates.rotation_on") } else { tr!("time_estimates.rotation_off") }));
        report.notes.push(tr!("time_estimates.finishes_whole_containers_purchased_surface_area_and_coats").into());
        match self.estimate_cache.materials(
            &self.doc.model,
            &self.selected,
            self.project.cutting_plan_layout,
        ) {
            Ok(plan) => {
                partial |= plan.skipped > 0;
                if plan.skipped > 0 {
                    report.notes.push(tr!(
                        "time_estimates.estimate_incomplete_items_omitted",
                        count = plan.skipped
                    ));
                }
                let mut group = Group {
                    title: tr!("time_estimates.wood_stock").into(),
                    rows: Vec::new(),
                };
                for required in &plan.requirements {
                    let price = catalog.wood_price(required.material_id, &required.material);
                    total += required.quantity as f64 * price.unwrap_or(0.);
                    partial |= price.is_none() || required.excluded > 0;
                    let mut item = required.material.name.clone();
                    if price.is_none() {
                        item.push_str(tr!("time_estimates.price_unavailable_add_a_price_in_settings_material"));
                    }
                    if required.excluded > 0 {
                        item.push_str(&tr!(
                            "time_estimates.cuts_excluded_note",
                            count = required.excluded
                        ));
                    }
                    group.rows.push([
                        item,
                        tr!("common.pieces", count = required.quantity),
                        price
                            .map(|value| currency::format_value(&catalog.currency, value))
                            .unwrap_or_else(|| tr!("time_estimates.unavailable").into()),
                        price
                            .map(|value| {
                                currency::format_value(
                                    &catalog.currency,
                                    required.quantity as f64 * value,
                                )
                            })
                            .unwrap_or_else(|| tr!("time_estimates.unavailable").into()),
                    ]);
                }
                if !group.rows.is_empty() {
                    report.costs.push(group);
                }
            }
            Err(message) => {
                partial = true;
                report.notes.push(tr!("time_estimates.no_stock_estimate_yet_assign_stock_materials_to", message = message));
            }
        }
        for kind in finish_settings::FinishType::ALL
            .into_iter()
            .map(Some)
            .chain([None])
        {
            let mut group = Group {
                title: kind
                    .map_or(tr!("time_estimates.unresolved_finishing_products"), |kind| kind.label())
                    .into(),
                rows: Vec::new(),
            };
            for cost in finishes.iter().filter(|cost| cost.kind == kind) {
                let mut item = cost.name.clone();
                if let Some(product) = cost
                    .product_id
                    .and_then(|id| catalog.finishes.iter().find(|product| product.id == id))
                {
                    item.push_str(&tr!(
                        "time_estimates.container",
                        product.container_size,
                        product.container_unit.label()
                    ));
                    if let Some(coverage) = product.coverage_m2_per_container {
                        item.push_str(&tr!("time_estimates.coverage_m2_per_container_per_coat", coverage = coverage));
                    }
                }
                if let Some(issue) = cost.issue {
                    item.push_str(&tr!("time_estimates.product_issue", issue = issue));
                }
                group.rows.push([
                    item,
                    cost.containers
                        .map(|value| tr!("time_estimates.containers", count = value))
                        .unwrap_or_else(|| tr!("time_estimates.unknown").into()),
                    cost.price
                        .map(|value| currency::format_value(&catalog.currency, value))
                        .unwrap_or_else(|| tr!("time_estimates.unavailable").into()),
                    cost.amount
                        .map(|value| currency::format_value(&catalog.currency, value))
                        .unwrap_or_else(|| tr!("time_estimates.unavailable").into()),
                ]);
            }
            if !group.rows.is_empty() {
                report.costs.push(group);
            }
        }
        let mut hardware = Group {
            title: tr!("assembly.hardware").into(),
            rows: Vec::new(),
        };
        for (name, n, price) in assembly_stage::lines(&self.doc.model, &self.selected) {
            let amount = n as f64 * price;
            total += amount;
            hardware.rows.push([
                name,
                n.to_string(),
                currency::format_value(&catalog.currency, price),
                currency::format_value(&catalog.currency, amount),
            ]);
        }
        if !hardware.rows.is_empty(){report.costs.push(hardware);}
        report.notes.push(tr!("wood_glue.estimate_note", area = glue_area_value(
            self.estimate_cache.glue_area(&self.doc.model, &self.selected), self.doc.display.units
        )));
        if area <= 0. {
            report.notes.push(
                tr!("time_estimates.no_visible_surfaces_with_assigned_wood_materials_in").into(),
            );
        } else if time.finishing.is_empty() {
            report.notes.push(tr!("time_estimates.no_treatment_tasks_enabled_choose_sanding_grits_or").into());
        }
        report.summary = [
            if report.costs.is_empty() && partial {
                tr!("time_estimates.unavailable").into()
            } else {
                format!(
                    "{} {}{}",
                    report.currency,
                    currency::format_value(&catalog.currency, total),
                    if partial { tr!("time_estimates.partial") } else { "" }
                )
            },
            format_minutes(duration.work),
            format_minutes(duration.wait),
        ];
        if self.estimate_pricing != Pricing::default() {
            let prices = self.estimate_pricing.totals(total, duration.work, partial);
            for (label, value) in prices.labels() {
                report.notes.push(format!("{label} · {}", dashboard::money(&catalog.currency, value)));
            }
        }
        if partial {
            report.notes.insert(0, tr!("time_estimates.estimate_incomplete_the_priced_subtotal_excludes_items_with").into());
        }
        report
    }

    fn material_cost_estimate_contents(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        self.estimate_cache.area(
            &self.doc.model,
            &self.selected,
            &self.general_settings.stock,
        );
        let finish_costs = finishing_costs(
            &self.doc.model,
            &self.estimate_cache.area.as_ref().unwrap().1,
            &self.time_estimates,
            &self.general_settings.stock.finishes,
        );
        let empty_plan = MaterialEstimate {
            requirements: Vec::new(),
            skipped: 0,
        };
        let (plan, stock_issue) = match self.estimate_cache.materials(
            &self.doc.model,
            &self.selected,
            self.project.cutting_plan_layout,
        ) {
            Ok(plan) => (plan, None),
            Err(message) => (&empty_plan, Some(message.as_str())),
        };
        let catalog = &self.general_settings.stock;
        let requirements: Vec<_> = plan
            .requirements
            .iter()
            .map(|required| {
                let price = catalog.wood_price(required.material_id, &required.material);
                (required, price)
            })
            .collect();
        let unpriced: usize = requirements
            .iter()
            .filter(|(_, price)| price.is_none())
            .map(|(required, _)| required.quantity)
            .sum();
        let excluded: usize = requirements
            .iter()
            .map(|(required, _)| required.excluded)
            .sum();
        let partial = unpriced > 0
            || excluded > 0
            || plan.skipped > 0
            || finish_costs.iter().any(|cost| cost.amount.is_none());

        inspector_inset(ui, true, |ui| {
            ui.set_min_width(ui.available_width());
            let title = tr!("time_estimates.cost_estimate");
            ui.text_label(RichText::new(title).small().color(colors.muted));
            ui.separator();
            let mut table = InspectorTable::with_column_spacing(
                ui.available_width(),
                [
                    Column::flex(0.4),
                    Column::flex(0.14),
                    Column::flex(0.23),
                    Column::flex(0.23),
                ],
                0.,
            )
            .cell_padding(4.)
            .row_radius(4);
            let fills = EstimateTableColors::new(colors, ui.visuals().dark_mode);
            let currency = currency::code(&catalog.currency);
            let headers = [
                tr!("time_estimates.item").to_owned(),
                tr!("time_estimates.quantity").to_owned(),
                tr!("time_estimates.unit_price", currency = currency),
                tr!("time_estimates.amount", currency = currency),
            ];
            egui::Frame::new()
                .fill(fills.header)
                .corner_radius(4)
                .show(ui, |ui| table.header(ui, headers.each_ref().map(String::as_str)));
            let hardware = assembly_stage::lines(&self.doc.model, &self.selected);
            if !hardware.is_empty() {
                cost_group(ui, tr!("assembly.hardware"));
            }
            for (i, (name, n, price)) in hardware.into_iter().enumerate() {
                let row = [
                    name,
                    n.to_string(),
                    currency::format_value(currency, price),
                    currency::format_value(currency, price * n as f64),
                ];
                table.row_filled(ui, ("hardware", i), Some(fills.row), |col, ui| {
                    ui.text_label(&row[col]);
                });
            }
            if !requirements.is_empty() { cost_group(ui, tr!("time_estimates.wood_stock")); }
            for (required, price) in &requirements {
                let values = [
                    required.quantity.to_string(),
                    price
                        .map(|price| currency::format_value(&catalog.currency, price))
                        .unwrap_or_else(|| "—".into()),
                    price
                        .map(|price| {
                            currency::format_value(
                                &catalog.currency,
                                required.quantity as f64 * price,
                            )
                        })
                        .unwrap_or_else(|| "—".into()),
                ];
                table.row_filled(
                    ui,
                    ("material_cost", &required.material.name),
                    Some(fills.row),
                    |column, ui| {
                        if column == 0 {
                            let mut lines = vec![RichText::new(&required.material.name).semibold()];
                            if price.is_none() {
                                lines.push(
                                    RichText::new(tr!("time_estimates.price_unavailable"))
                                        .small()
                                        .color(colors.accent),
                                );
                            }
                            if required.excluded > 0 {
                                lines.push(
                                    RichText::new(tr!(
                                        "time_estimates.cuts_excluded_label",
                                        count = required.excluded,
                                    ))
                                    .small()
                                    .color(colors.accent),
                                );
                            }
                            product_cell_text(ui, lines);
                        } else {
                            price_text(ui, RichText::new(&values[column - 1]).semibold());
                        }
                    },
                );
            }
            finishing_cost_rows(ui, &mut table, &finish_costs, currency, fills.row);
            if let Some(message) = stock_issue {
                ui.text_label(RichText::new(tr!("time_estimates.no_stock_estimate_yet")).small().color(colors.muted))
                    .on_hover_text(message);
            }
            if !finish_costs.is_empty() {
                ui.text_label(RichText::new(tr!("time_estimates.finishes_whole_containers_needs_combined_across_objects_and"))
                    .small().color(colors.muted));
            }
        });
        ui.add_space(6.);
        if partial {
            inspector_inset(ui, false, |ui| {
                ui.set_min_width(ui.available_width());
                ui.text_label(
                    RichText::new(tr!("time_estimates.estimate_incomplete"))
                        .semibold()
                        .color(colors.accent),
                );
                if unpriced > 0 {
                    ui.text_label(tr!("time_estimates.stock_pieces_without_price", count = unpriced));
                }
                if excluded > 0 {
                    ui.text_label(tr!("time_estimates.some_cuts_need_larger_stock_their_cost_is"));
                }
                if plan.skipped > 0 {
                    ui.text_label(tr!("time_estimates.assigned_items_omitted", count = plan.skipped));
                }
            });
            ui.add_space(6.);
        }
        ui.text_label(RichText::new(tr!("time_estimates.kerf_rotation",
            self.doc.display.units.format_workshop_length(self.project.cutting_plan_layout.kerf_mm / 1000.),
            if self.project.cutting_plan_layout.allow_rotation { tr!("time_estimates.rotation_on") } else { tr!("time_estimates.rotation_off") }
        )).small().color(colors.muted))
            .on_hover_text(tr!("time_estimates.uses_each_part_s_full_bounding_box_with"));
    }

    pub(super) fn time_estimates_contents(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        let area = self.estimate_cache.area(
            &self.doc.model,
            &self.selected,
            &self.general_settings.stock,
        );
        let time = time_breakdown(
            &self.doc.model,
            &self.estimate_cache.area.as_ref().unwrap().1,
            &self.time_estimates,
            &self.joinery_rates,
            &self.router_rates,
        );
        if self.doc.model.connections.is_empty()
            && self.doc.model.edges.is_empty()
            && self.doc.model.faces.is_empty()
            && self.doc.model.objects.is_empty()
        {
            crate::empty_state::EmptyState::new(tr!("time_estimates.no_estimates_yet"),
                tr!("time_estimates.draw_or_import_parts_to_estimate_time_and")).show(ui);
            ui.add_space(8.);
            joinery_controls(ui, &time.joinery, &mut self.joinery_rates);
            router_controls(ui, &time.router, &mut self.router_rates, &self.doc.display.units);
            return;
        }
        let finish_costs = finishing_costs(
            &self.doc.model,
            &self.estimate_cache.area.as_ref().unwrap().1,
            &self.time_estimates,
            &self.general_settings.stock.finishes,
        );
        let finish_total = finish_costs
            .iter()
            .filter_map(|cost| cost.amount)
            .sum::<f64>()
            + self.doc.model.hardware_cost(&self.selected);
        let finish_partial = finish_costs.iter().any(|cost| cost.amount.is_none());
        let duration = &time.duration;
        let catalog = &self.general_settings.stock;
        let material_summary = match self.estimate_cache.materials(
            &self.doc.model,
            &self.selected,
            self.project.cutting_plan_layout,
        ) {
            Ok(plan) => {
                let mut total = finish_total;
                let mut partial = plan.skipped > 0 || finish_partial;
                for required in &plan.requirements {
                    let price = catalog.wood_price(required.material_id, &required.material);
                    total += required.quantity as f64 * price.unwrap_or(0.);
                    partial |= price.is_none() || required.excluded > 0;
                }
                format!(
                    "{} {}{}",
                    currency::code(&catalog.currency),
                    currency::format_value(&catalog.currency, total),
                    if partial { tr!("time_estimates.partial") } else { "" },
                )
            }
            Err(_) if !finish_costs.is_empty() => tr!(
                "time_estimates.partial_2",
                currency::code(&catalog.currency),
                currency::format_value(&catalog.currency, finish_total),
            ),
            Err(_) => tr!("time_estimates.unavailable").to_owned(),
        };
        {
            let mut summary = InspectorTable::new(
                ui.available_width(),
                [Column::flex(1.), Column::flex(1.)],
            )
            .striped()
            .cell_padding(8.);
            summary.header(ui, [tr!("time_estimates.estimate"), tr!("time_estimates.value")]);
            for (key, label, value, accent) in [
                ("price", tr!("time_estimates.price"), material_summary, colors.green),
                (
                    "work",
                    tr!("time_estimates.hands_on_work"),
                    format_minutes(duration.work),
                    colors.accent,
                ),
                (
                    "wait",
                    tr!("time_estimates.drying_waiting"),
                    format_minutes(duration.wait),
                    colors.muted,
                ),
                (
                    "wood_glue",
                    tr!("wood_glue.estimate_label"),
                    glue_area_value(self.estimate_cache.glue_area(&self.doc.model, &self.selected), self.doc.display.units),
                    colors.muted,
                ),
            ] {
                // Darken accents in the light theme to keep normal-sized values readable.
                let value_color = if ui.visuals().dark_mode {
                    accent
                } else {
                    let darken = |channel: u8, ink: u8| {
                        (channel as f32 * 0.65 + ink as f32 * 0.35).round() as u8
                    };
                    egui::Color32::from_rgb(
                        darken(accent.r(), colors.ink.r()),
                        darken(accent.g(), colors.ink.g()),
                        darken(accent.b(), colors.ink.b()),
                    )
                };
                summary.row(ui, ("estimate_summary", key), |column, cell| {
                    cell.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        if column == 0 {
                            ui.text_label(label);
                        } else {
                            let text = RichText::new(&value).semibold().color(value_color);
                            if key == "price" {
                                price_text(ui, text);
                            } else {
                                ui.text_label(text);
                            }
                        }
                    });
                });
            }
            ui.text_label(
                RichText::new(if self.selected.is_empty() {
                    tr!("time_estimates.materials_all_visible_parts")
                } else {
                    tr!("time_estimates.materials_selected_parts")
                })
                .small()
                .color(colors.muted),
            );
            ui.add_space(8.);
            ui.text_label(
                RichText::new(
                    tr!("time_estimates.time_includes_whole_project_joinery_sanding_finishing_and"),
                )
                .small()
                .color(colors.muted),
            );
        }
        {
            ui.add_space(8.);
            ui.separator();
            ui.add_space(4.);
        }
        {
            ui.horizontal_wrapped(|ui| {
                let area = self.doc.display.units.format_area(area);
                let label = if self.selected.is_empty() {
                    tr!("time_estimates.visible_wood_surfaces")
                } else {
                    tr!("time_estimates.selected_wood_surfaces")
                };
                ui.text_strong(area);
                ui.text_label(RichText::new(label).small().color(colors.muted));
            });
            ui.text_label(RichText::new(tr!("time_estimates.finishing_applies_only_to_objects_assigned_a_material")).small().color(colors.muted));
            ui.add_space(6.);
            inspector_inset(ui, true, |ui| {
                ui.set_min_width(ui.available_width());
                if area <= 0. && !time.has_joints() && !time.has_routes() {
                    crate::empty_state::EmptyState::new(tr!("time_estimates.no_surfaces_to_estimate"),
                        if self.selected.is_empty() { tr!("time_estimates.no_visible_surfaces_with_assigned_wood_materials") }
                        else { tr!("time_estimates.select_faces_or_groups_with_assigned_wood_materials") }).show(ui);
                } else if time.finishing.is_empty() && !time.has_joints() && !time.has_routes() {
                    crate::empty_state::EmptyState::new(tr!("time_estimates.no_finishing_tasks"),
                        tr!("time_estimates.choose_sanding_grits_or_finishes_for_objects_in")).show(ui);
                }
                if time.has_joints() || time.has_routes() || !time.finishing.is_empty() {
                    ui.text_label(
                        RichText::new(tr!("time_estimates.sequential_total"))
                            .small()
                            .color(colors.muted),
                    );
                    ui.text_label(
                        RichText::new(format_minutes(duration.work + duration.wait))
                            .size(text_size::TITLE)
                            .semibold()
                            .color(colors.green),
                    );
                    ui.separator();
                    let mut table = InspectorTable::new(
                        ui.available_width(),
                        [Column::flex(1.), Column::flex(1.), Column::flex(1.)],
                    )
                    .striped();
                    table.header(ui, [tr!("time_estimates.task"), tr!("time_estimates.hands_on"), tr!("time_estimates.drying_waiting")]);
                    if time.has_joints() {
                        let values = [
                            tr!("time_estimates.joinery_whole_project_2").into(),
                            format_minutes(time.joinery_work),
                            "-".into(),
                        ];
                        table.row(ui, "joinery_total", |column, ui| {
                            ui.text_label(RichText::new(&values[column]).small());
                        });
                    }
                    if time.has_routes() {
                        let values = [tr!("time_estimates.router_task").to_owned(), format_minutes(time.router_work), "-".into()];
                        table.row(ui, "router_total", |column, ui| {
                            ui.text_label(RichText::new(&values[column]).small());
                        });
                    }
                    for (index, (task, duration, _)) in time.finishing.iter().enumerate() {
                        table.row(ui, ("task", index), |column, ui| {
                            if column == 0 {
                                ui.text_label(
                                    RichText::new(task.short_label())
                                    .small(),
                                )
                                .on_hover_text(task.label());
                            } else {
                                let minutes = if column == 1 { duration.work } else { duration.wait };
                                ui.text_label(
                                    RichText::new(if minutes == 0. {
                                        "-".to_owned()
                                    } else {
                                        format_minutes(minutes)
                                    })
                                    .small(),
                                );
                            }
                        });
                    }
                    ui.separator();
                    table.row(ui, "total", |column, ui| {
                        let text = match column {
                            0 => tr!("time_estimates.total").to_owned(),
                            _ => {
                                let minutes = if column == 1 {
                                    duration.work
                                } else {
                                    duration.wait
                                };
                                if minutes == 0. {
                                    "-".to_owned()
                                } else {
                                    format_minutes(minutes)
                                }
                            }
                        };
                        ui.text_label(RichText::new(text).small().semibold());
                    });
                    ui.text_label(
                        RichText::new(tr!("time_estimates.includes_final_drying_objects_dry_together_between_steps"))
                            .small()
                            .color(colors.muted),
                    );
                }
            });
        }
        ui.add_space(8.);
        self.material_cost_estimate_contents(ui);
        ui.add_space(8.);
        joinery_controls(ui, &time.joinery, &mut self.joinery_rates);
        router_controls(ui, &time.router, &mut self.router_rates, &self.doc.display.units);
    }
}

#[cfg(test)]
#[path = "time_estimates_tests.rs"]
mod tests;
