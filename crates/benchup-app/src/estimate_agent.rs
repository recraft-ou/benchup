//! Live access to the Estimate stage: the settings behind its tables and the
//! breakdown it shows. Both read the same `Data` as the stage, so an agent sees
//! the designer's rates, supplies, waste and totals rather than a second estimate.
use super::*;
use benchup_core::document::QuoteDetails;
use benchup_tools::scene::{joint_kind_name, profile_name};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};

/// Cutting allowances are kept per kind of stock, in the order of the stage's rows.
const CUTTING_STOCK: [&str; 3] = ["solid_wood", "sheet_goods", "other_stock"];

/// Everything `set_estimate_settings` can change. A batch edits a copy, which
/// replaces the app's values only when every call succeeds.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct EstimateSettings {
    pub(in crate::app) pricing: Pricing,
    pub(in crate::app) allowances: OperationAllowances,
    pub(in crate::app) joinery_rates: JoineryRates,
    pub(in crate::app) router_rates: RouterRates,
    pub(in crate::app) quote_options: QuoteOptions,
    /// Saved in the project, with the client and issuer names the drawings share.
    pub(in crate::app) quote: QuoteDetails,
    pub(in crate::app) client: String,
    pub(in crate::app) issuer: String,
}

fn router_profiles() -> impl Iterator<Item = Profile> {
    Profile::ALL.into_iter().filter(|profile| *profile != Profile::None)
}

fn pricing_json(pricing: Pricing) -> Value {
    json!({
        "hourly_rate": pricing.hourly,
        "markup_percent": pricing.markup,
        "vat_percent": pricing.vat,
        "rounding": pricing.rounding,
    })
}

impl EstimateSettings {
    /// Whether the texts saved in the project differ, so the project needs saving.
    pub(in crate::app) fn project_texts_differ(&self, other: &Self) -> bool {
        self.quote != other.quote || self.client != other.client || self.issuer != other.issuer
    }

    pub(in crate::app) fn json(&self, currency_name: &str) -> Value {
        let allowances = &self.allowances;
        let per_kind = |value: &dyn Fn(JointKind) -> f64| -> Map<String, Value> {
            JointKind::ALL.into_iter().map(|kind| (joint_kind_name(kind).to_owned(), json!(value(kind)))).collect()
        };
        let cutting: Map<String, Value> = CUTTING_STOCK
            .iter()
            .enumerate()
            .map(|(index, stock)| {
                ((*stock).to_owned(), json!({
                    "minutes_per_part": allowances.cutting_minutes[index],
                    "supplies_per_part": allowances.cutting_supplies[index],
                }))
            })
            .collect();
        let router_supplies: Map<String, Value> = router_profiles()
            .map(|profile| {
                let supplies = allowances.router_supplies.get(&profile).copied().unwrap_or_default();
                (profile_name(profile).to_owned(), json!(supplies))
            })
            .collect();
        json!({
            "ok": true,
            "currency": currency::code(currency_name),
            "pricing": pricing_json(self.pricing),
            "joinery_minutes": per_kind(&|kind| self.joinery_rates.minutes(kind)),
            "router": {
                "setup_minutes": self.router_rates.setup_minutes,
                "minutes_per_meter": self.router_rates.minutes_per_meter,
            },
            "cutting": cutting,
            "joint_supplies": per_kind(&|kind| allowances.joint_supplies.get(&kind).copied().unwrap_or_default()),
            "router_supplies": router_supplies,
            "quote": {
                "line_items": if self.quote_options.single { "single" } else { "itemized" },
                "image": self.quote_options.image,
                "client": self.client,
                "client_email": self.quote.client_email,
                "validity": self.quote.validity,
                "reference": self.quote.reference,
                "issuer": self.issuer,
                "issuer_email": self.quote.issuer_email,
                "payment": self.quote.payment,
                "description": self.quote.description,
                "notes": self.quote.notes,
            },
        })
    }

    /// Applies the values an agent passed and answers with all the settings.
    /// `read_only` refuses the texts that are saved in a view-only project.
    pub(in crate::app) fn update(
        &mut self,
        arguments: Value,
        currency_name: &str,
        read_only: bool,
    ) -> Result<Value, String> {
        let args: Args = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
        if args.is_empty() {
            return Err("Pass at least one setting to change; get_estimate_settings lists them".into());
        }
        let mut next = self.clone();
        if let Some(pricing) = args.pricing {
            if let Some(rate) = pricing.hourly_rate {
                next.pricing.hourly = rate.map(|rate| in_range("pricing.hourly_rate", rate, 0., 1e9)).transpose()?;
            }
            if let Some(markup) = pricing.markup_percent {
                next.pricing.markup = in_range("pricing.markup_percent", markup, 0., 10000.)?;
            }
            if let Some(vat) = pricing.vat_percent {
                next.pricing.vat = in_range("pricing.vat_percent", vat, 0., 100.)?;
            }
            if let Some(rounding) = pricing.rounding {
                if !Pricing::ROUNDING_STEPS.contains(&rounding) {
                    return Err("pricing.rounding must be 0, 1, 5, 10 or 50".into());
                }
                next.pricing.rounding = rounding;
            }
        }
        for (name, minutes) in args.joinery_minutes.unwrap_or_default() {
            let minutes = in_range(&format!("joinery_minutes.{name}"), minutes, 0., 1e6)?;
            next.joinery_rates.set_minutes(joint_kind(&name)?, minutes);
        }
        if let Some(router) = args.router {
            if let Some(minutes) = router.setup_minutes {
                next.router_rates.setup_minutes = in_range("router.setup_minutes", minutes, 0., 1e6)?;
            }
            if let Some(minutes) = router.minutes_per_meter {
                next.router_rates.minutes_per_meter = in_range("router.minutes_per_meter", minutes, 0., 1e6)?;
            }
        }
        if let Some(cutting) = args.cutting {
            for (index, stock) in [cutting.solid_wood, cutting.sheet_goods, cutting.other_stock].into_iter().enumerate() {
                let Some(stock) = stock else { continue };
                let name = CUTTING_STOCK[index];
                if let Some(minutes) = stock.minutes_per_part {
                    next.allowances.cutting_minutes[index] =
                        in_range(&format!("cutting.{name}.minutes_per_part"), minutes, 0., 1e9)?;
                }
                if let Some(supplies) = stock.supplies_per_part {
                    next.allowances.cutting_supplies[index] =
                        in_range(&format!("cutting.{name}.supplies_per_part"), supplies, 0., 1e9)?;
                }
            }
        }
        for (name, supplies) in args.joint_supplies.unwrap_or_default() {
            let supplies = in_range(&format!("joint_supplies.{name}"), supplies, 0., 1e9)?;
            next.allowances.joint_supplies.insert(joint_kind(&name)?, supplies);
        }
        for (name, supplies) in args.router_supplies.unwrap_or_default() {
            let supplies = in_range(&format!("router_supplies.{name}"), supplies, 0., 1e9)?;
            let profile = router_profiles().find(|profile| profile_name(*profile) == name).ok_or_else(|| {
                let names: Vec<_> = router_profiles().map(profile_name).collect();
                format!("unknown router profile {name}; use one of {}", names.join(", "))
            })?;
            next.allowances.router_supplies.insert(profile, supplies);
        }
        if let Some(quote) = args.quote {
            if let Some(line_items) = quote.line_items {
                next.quote_options.single = line_items == LineItems::Single;
            }
            if let Some(image) = quote.image {
                next.quote_options.image = image;
            }
            for (field, value, target) in [
                ("client", quote.client, &mut next.client),
                ("client_email", quote.client_email, &mut next.quote.client_email),
                ("validity", quote.validity, &mut next.quote.validity),
                ("reference", quote.reference, &mut next.quote.reference),
                ("issuer", quote.issuer, &mut next.issuer),
                ("issuer_email", quote.issuer_email, &mut next.quote.issuer_email),
                ("payment", quote.payment, &mut next.quote.payment),
                ("description", quote.description, &mut next.quote.description),
                ("notes", quote.notes, &mut next.quote.notes),
            ] {
                if let Some(value) = value {
                    *target = quote_text(field, value)?;
                }
            }
        }
        if read_only && next.project_texts_differ(self) {
            return Err("This project is read-only for the designer, so the quote texts saved in it cannot change".into());
        }
        *self = next;
        Ok(self.json(currency_name))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    pricing: Option<PricingArgs>,
    joinery_minutes: Option<BTreeMap<String, f64>>,
    router: Option<RouterArgs>,
    cutting: Option<CuttingArgs>,
    joint_supplies: Option<BTreeMap<String, f64>>,
    router_supplies: Option<BTreeMap<String, f64>>,
    quote: Option<QuoteArgs>,
}

impl Args {
    fn is_empty(&self) -> bool {
        self.pricing.is_none()
            && self.joinery_minutes.is_none()
            && self.router.is_none()
            && self.cutting.is_none()
            && self.joint_supplies.is_none()
            && self.router_supplies.is_none()
            && self.quote.is_none()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PricingArgs {
    /// Absent keeps the rate, null clears it.
    #[serde(default, deserialize_with = "present")]
    hourly_rate: Option<Option<f64>>,
    markup_percent: Option<f64>,
    vat_percent: Option<f64>,
    rounding: Option<u8>,
}

fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::<f64>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RouterArgs {
    setup_minutes: Option<f64>,
    minutes_per_meter: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CuttingArgs {
    solid_wood: Option<CuttingStockArgs>,
    sheet_goods: Option<CuttingStockArgs>,
    other_stock: Option<CuttingStockArgs>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CuttingStockArgs {
    minutes_per_part: Option<f64>,
    supplies_per_part: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LineItems {
    Itemized,
    Single,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuoteArgs {
    line_items: Option<LineItems>,
    image: Option<bool>,
    client: Option<String>,
    client_email: Option<String>,
    validity: Option<String>,
    reference: Option<String>,
    issuer: Option<String>,
    issuer_email: Option<String>,
    payment: Option<String>,
    description: Option<String>,
    notes: Option<String>,
}

fn joint_kind(name: &str) -> Result<JointKind, String> {
    JointKind::ALL.into_iter().find(|kind| joint_kind_name(*kind) == name).ok_or_else(|| {
        let names: Vec<_> = JointKind::ALL.into_iter().map(joint_kind_name).collect();
        format!("unknown joint kind {name}; use one of {}", names.join(", "))
    })
}

fn in_range(field: &str, value: f64, minimum: f64, maximum: f64) -> Result<f64, String> {
    if (minimum..=maximum).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{field} must be between {minimum} and {maximum}"))
    }
}

/// The stage edits these texts in single-line fields.
fn quote_text(field: &str, value: String) -> Result<String, String> {
    let value = value.trim();
    if value.chars().count() > benchup_tools::MAX_QUOTE_TEXT {
        return Err(format!("quote.{field} must be at most {} characters", benchup_tools::MAX_QUOTE_TEXT));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("quote.{field} must be a single line of text"));
    }
    Ok(value.to_owned())
}

fn round1(value: f64) -> f64 {
    (value * 10.).round() / 10.
}

fn operation_name(kind: OperationKind) -> String {
    match kind {
        OperationKind::Cut(index) => CUTTING_STOCK[index.min(CUTTING_STOCK.len() - 1)].to_owned(),
        OperationKind::Joint(kind) => joint_kind_name(kind).to_owned(),
        OperationKind::Route(profile) => profile_name(profile).to_owned(),
        OperationKind::Treatment(task) => task.label(),
    }
}

fn operation_unit(kind: OperationKind) -> &'static str {
    match kind {
        OperationKind::Joint(_) => "joints",
        OperationKind::Route(_) => "m",
        OperationKind::Cut(_) | OperationKind::Treatment(_) => "parts",
    }
}

/// The Estimate stage's report for every visible part, as the stage shows it with
/// nothing selected. `layout` and `settings` may be an agent's tentative values.
pub(in crate::app) fn breakdown(
    model: &Model,
    catalog: &stock_settings::Settings,
    layout: crate::cutting_layout::Settings,
    defaults: &Settings,
    settings: &EstimateSettings,
) -> Value {
    let selected = BTreeSet::new();
    let inputs = Inputs {
        model,
        selected: &selected,
        catalog,
        layout,
        defaults,
        joinery_rates: &settings.joinery_rates,
        router_rates: &settings.router_rates,
        allowances: &settings.allowances,
    };
    let d = Data::compute(&mut EstimateCache::single_use(), &inputs);
    let pricing = settings.pricing;
    let code = currency::code(&catalog.currency);
    let factor = 10_f64.powi(currency::decimals(code) as i32);
    let money = |amount: f64| {
        let scaled = amount * factor;
        if scaled.is_finite() { scaled.round() / factor } else { amount }
    };
    let duration = &d.time.duration;
    let totals = pricing.totals(d.materials_and_supplies(), duration.work, d.partial);
    let wood: Vec<Value> = d
        .stocks
        .iter()
        .map(|row| {
            let [thickness_mm, width_mm, length_mm] = row.dimensions.map(|size| size as f64 / 10.);
            json!({
                "name": row.name, "thickness_mm": thickness_mm, "width_mm": width_mm, "length_mm": length_mm,
                "quantity": row.count, "excluded_parts": row.excluded,
                "price_per_piece": row.price, "amount": row.price.map(|price| money(price * row.count as f64)),
            })
        })
        .collect();
    let finishing: Vec<Value> = d
        .finishes
        .iter()
        .map(|row| {
            json!({
                "product_id": row.product_id, "name": row.name, "containers": row.containers,
                "price_per_container": row.price, "amount": row.amount.map(money), "issue": row.issue,
            })
        })
        .collect();
    let operations: Vec<Value> = BreakdownCategory::OPERATIONS
        .into_iter()
        .zip(&d.operations)
        .flat_map(|(category, rows)| rows.iter().map(move |row| (category, row)))
        .map(|(category, row)| {
            json!({
                "category": category,
                "operation": operation_name(row.kind),
                "quantity": row.quantity,
                "unit": operation_unit(row.kind),
                "minutes_per_unit": row.rate,
                "supplies_per_unit": row.supplies,
                "work_minutes": round1(row.work),
                "wait_minutes": round1(row.wait),
                "supplies": money(row.supplies_cost()),
                "cost": operation_cost(pricing, row.work, row.supplies_cost()).map(money),
            })
        })
        .collect();
    json!({
        "currency": code,
        "partial": d.partial,
        "issue": d.issue,
        "labour": {
            "work_minutes": round1(duration.work),
            "wait_minutes": round1(duration.wait),
            "hourly_rate": pricing.hourly,
            // Like the totals, labour that takes no time costs nothing without a rate.
            "cost": operation_cost(pricing, duration.work, 0.).map(money),
        },
        "materials": {"wood": wood, "finishing": finishing, "subtotal": money(d.materials)},
        "supplies": money(d.supplies()),
        "materials_and_supplies": money(d.materials_and_supplies()),
        "waste_percent": {"solid_wood": d.waste[0].map(round1), "sheet_goods": d.waste[1].map(round1)},
        "operations": operations,
        "pricing": pricing_json(pricing),
        "totals": {
            "cost": totals.cost.map(money),
            "net": totals.net.map(money),
            "gross": totals.gross.map(money),
        },
        "surface_area_m2": (d.area * 1000.).round() / 1000.,
        "glue_area_m2": d.glue,
    })
}
