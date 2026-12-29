//! Live access to the Cut list stage: the cutting plan it shows and its layout
//! options. The plan comes from the same view as the stage and its PDF.
use super::{currency, cutting_view, stock_settings};
use crate::cutting_layout::{Rect, Settings as LayoutSettings, Strategy};
use crate::cutting_plan::{CutRow, Grain, MaterialSection, piece_mark};
use benchup_core::Model;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The Cut list options an agent can change. A batch edits a copy, which
/// replaces the app's options only when every call succeeds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CuttingOptions {
    pub(super) layout: LayoutSettings,
    pub(super) used_area_cost: bool,
}

fn options_json(options: &CuttingOptions) -> Value {
    let layout = options.layout;
    json!({
        "kerf_mm": layout.kerf_mm,
        "edge_trim_mm": layout.edge_trim_mm,
        "strategy": layout.strategy,
        "allow_rotation": layout.allow_rotation,
        "respect_grain": layout.respect_grain,
        "show_joinery": layout.show_joinery,
        "show_used_area_cost": options.used_area_cost,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionArgs {
    kerf_mm: Option<f64>,
    edge_trim_mm: Option<f64>,
    strategy: Option<Strategy>,
    allow_rotation: Option<bool>,
    respect_grain: Option<bool>,
    show_joinery: Option<bool>,
    show_used_area_cost: Option<bool>,
}

pub(super) fn set_cutting_options(options: &mut CuttingOptions, arguments: Value) -> Result<Value, String> {
    let args: OptionArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
    if args.kerf_mm.is_none()
        && args.edge_trim_mm.is_none()
        && args.strategy.is_none()
        && args.allow_rotation.is_none()
        && args.respect_grain.is_none()
        && args.show_joinery.is_none()
        && args.show_used_area_cost.is_none()
    {
        return Err("Pass at least one option to change; get_cutting_plan returns the options in use".into());
    }
    let mut next = *options;
    if let Some(kerf) = args.kerf_mm {
        next.layout.kerf_mm = in_range("kerf_mm", kerf, 0., 100.)?;
    }
    if let Some(trim) = args.edge_trim_mm {
        next.layout.edge_trim_mm = in_range("edge_trim_mm", trim, 0., 100.)?;
    }
    if let Some(strategy) = args.strategy {
        next.layout.strategy = strategy;
    }
    for (value, target) in [
        (args.allow_rotation, &mut next.layout.allow_rotation),
        (args.respect_grain, &mut next.layout.respect_grain),
        (args.show_joinery, &mut next.layout.show_joinery),
        (args.show_used_area_cost, &mut next.used_area_cost),
    ] {
        if let Some(value) = value {
            *target = value;
        }
    }
    next.layout.validate()?;
    *options = next;
    Ok(json!({"ok": true, "options": options_json(options)}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanArgs {
    ids: Option<Vec<u64>>,
    #[serde(default)]
    placements: bool,
}

/// The cutting plan of the Cut list stage for the whole project or for `ids`.
pub(super) fn cutting_plan(
    model: &Model,
    catalog: &stock_settings::Settings,
    options: &CuttingOptions,
    arguments: Value,
) -> Result<Value, String> {
    let args: PlanArgs = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
    let scope: BTreeSet<u64> = match &args.ids {
        None => BTreeSet::new(),
        Some(ids) if ids.is_empty() => {
            return Err("ids must list at least one object; omit it for the whole project".into());
        }
        Some(ids) => {
            if let Some(missing) = ids.iter().find(|id| !model.contains_entity(id)) {
                return Err(format!("entity {missing} does not exist"));
            }
            ids.iter().copied().collect()
        }
    };
    let code = currency::code(&catalog.currency);
    let factor = 10_f64.powi(currency::decimals(code) as i32);
    let money = |amount: f64| {
        let scaled = amount * factor;
        if scaled.is_finite() { scaled.round() / factor } else { amount }
    };
    let mut out = json!({
        "ok": true,
        "scope": if scope.is_empty() { "project" } else { "ids" },
        "options": options_json(options),
        "currency": code,
    });
    let view = match cutting_view::compute(model, &scope, options.layout) {
        Ok(view) => view,
        // The stage shows this message instead of a plan, for example when no
        // visible part has a stock material yet.
        Err(message) => {
            out["materials"] = json!([]);
            out["totals"] = json!({
                "pieces": 0, "materials": 0, "stock_pieces": 0, "net_area_m2": 0., "waste_percent": null,
                "material_cost": 0., "used_area_cost": 0., "unpriced_stock_pieces": 0, "partial": false,
            });
            out["note"] = json!(message);
            return Ok(out);
        }
    };
    let totals = cutting_view::totals(&view, catalog);
    let [material_cost, used_area_cost] = totals.material_costs();
    let excluded: usize = view.sections.iter().map(MaterialSection::excluded).sum();
    out["materials"] = view
        .sections
        .iter()
        .map(|section| {
            let price = catalog.wood_price(section.material_id, &section.material);
            section_json(section, price, args.placements, &money)
        })
        .collect();
    out["totals"] = json!({
        "pieces": totals.pieces,
        "materials": totals.materials,
        "stock_pieces": view.sections.iter().map(MaterialSection::sheets).sum::<usize>(),
        "net_area_m2": area(totals.area),
        "waste_percent": totals.waste.map(round1),
        "material_cost": money(material_cost),
        "used_area_cost": money(used_area_cost),
        "unpriced_stock_pieces": totals.unpriced_sheets(),
        "excluded_pieces": excluded,
        "partial": totals.unpriced_sheets() > 0 || excluded > 0 || view.skipped > 0,
    });
    out["skipped_parts"] = json!(view.skipped);
    Ok(out)
}

fn section_json(
    section: &MaterialSection,
    price: Option<f64>,
    placements: bool,
    money: &dyn Fn(f64) -> f64,
) -> Value {
    let [thickness_mm, width_mm, length_mm] = section.material.dimensions.map(mm);
    let stock_pieces = section.sheets();
    let bought = stock_pieces as f64 * section.sheet_area();
    let used = section.used_area();
    let parts: Vec<Value> = section
        .rows
        .iter()
        .map(|row| {
            let [thickness_mm, width_mm, length_mm] = row.dimensions.map(mm);
            let mirrored: Vec<_> = row.mirrored.iter()
                .map(|kind| json!({"ids": kind.ids, "mirrored_ids": kind.mirrored}))
                .collect();
            json!({
                "mark": piece_mark(row.mark),
                "mirrored_pairs": mirrored,
                "names": row.names,
                "ids": row.objects.iter().flatten().collect::<Vec<_>>(),
                "quantity": row.quantity,
                "length_mm": length_mm, "width_mm": width_mm, "thickness_mm": thickness_mm,
                "grain": match row.grain {
                    Grain::Unassigned => "unassigned",
                    Grain::AlongLength => "along_length",
                    Grain::ThroughThickness => "through_thickness",
                },
                "rectangular": row.rectangular,
            })
        })
        .collect();
    let excluded: Vec<Value> = section
        .layout
        .oversized
        .iter()
        .map(|piece| {
            json!({
                "mark": piece_mark(piece.mark), "quantity": piece.quantity,
                "length_mm": mm(piece.length), "width_mm": mm(piece.width),
            })
        })
        .collect();
    let stock: Vec<Value> = section
        .layout
        .stock
        .iter()
        .enumerate()
        .map(|(index, stock)| {
            let cut: f64 = stock.placements.iter().map(|placed| rect_area(placed.rect)).sum();
            let mut piece = json!({
                "index": index + 1,
                "pieces": stock.placements.len(),
                "used_area_m2": area(cut),
            });
            if placements {
                piece["placements"] = stock
                    .placements
                    .iter()
                    .map(|placed| {
                        let mut entry = rect_json(placed.rect);
                        entry["mark"] = json!(piece_mark(placed.mark));
                        entry["id"] = json!(placed_object(&section.rows, placed.mark, placed.part_index));
                        entry["rotated"] = json!(placed.rotated);
                        entry
                    })
                    .collect();
                piece["offcuts"] = stock.reusable_offcuts().map(rect_json).collect();
            }
            piece
        })
        .collect();
    json!({
        "material_id": section.material_id,
        "name": section.material.name,
        "thickness_mm": thickness_mm, "width_mm": width_mm, "length_mm": length_mm,
        "stock_pieces": stock_pieces,
        "price_per_piece": price,
        "amount": price.map(|price| money(price * stock_pieces as f64)),
        "net_area_m2": area(section.area),
        "used_area_m2": area(used),
        "bought_area_m2": area(bought),
        "waste_percent": (bought > 0.).then(|| round1(((1. - used / bought) * 100.).clamp(0., 100.))),
        "parts": parts,
        "excluded": excluded,
        "stock": stock,
    })
}

/// The object cut from a placement, when the piece belongs to one.
fn placed_object(rows: &[CutRow], mark: usize, part_index: usize) -> Option<u64> {
    rows.iter().find(|row| row.mark == mark).and_then(|row| row.objects.get(part_index).copied().flatten())
}

/// A rectangle on a stock piece: x runs along the stock length, y across its width.
fn rect_json(rect: Rect) -> Value {
    json!({"x_mm": mm(rect.x), "y_mm": mm(rect.y), "length_mm": mm(rect.length), "width_mm": mm(rect.width)})
}

/// Square metres of a rectangle measured in tenths of a millimetre.
fn rect_area(rect: Rect) -> f64 {
    rect.length as f64 * rect.width as f64 / 100_000_000.
}

fn mm(tenths: u64) -> f64 {
    tenths as f64 / 10.
}

fn area(square_metres: f64) -> f64 {
    (square_metres * 10_000.).round() / 10_000.
}

fn round1(value: f64) -> f64 {
    (value * 10.).round() / 10.
}

fn in_range(field: &str, value: f64, minimum: f64, maximum: f64) -> Result<f64, String> {
    if (minimum..=maximum).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{field} must be between {minimum} and {maximum}"))
    }
}
