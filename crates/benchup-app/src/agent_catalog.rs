//! Live access to the same purchasing catalog as Settings → Material.
use super::{currency, finish_settings, stock_settings};
use benchup_core::{MaterialId, Model};
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) fn list(catalog: &stock_settings::Settings, arguments: &Value) -> Result<Value, String> {
    if !arguments.as_object().is_some_and(|args| args.is_empty()) {
        return Err("list_stock_catalog takes no arguments".into());
    }
    Ok(json!({
        "ok": true,
        "currency": currency::code(&catalog.currency),
        "wood": catalog.wood.iter().map(wood_entry).collect::<Vec<_>>(),
        "finishes": catalog.finishes.iter().map(finish_entry).collect::<Vec<_>>(),
    }))
}

fn wood_entry(stock: &stock_settings::Stock) -> Value {
    json!({
        "id": stock.id, "name": stock.name, "wood_type": stock.wood_type,
        "thickness_mm": stock.thickness_mm, "width_mm": stock.width_mm,
        "length_mm": stock.length_mm, "price_per_piece": stock.price,
    })
}

fn finish_entry(product: &finish_settings::Finish) -> Value {
    json!({
        "id": product.id, "name": product.name, "finish_type": product.finish_type,
        "container_size": product.container_size, "container_unit": product.container_unit,
        "price_per_container": product.price,
        "coverage_m2_per_container": product.coverage_m2_per_container,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StockArgs {
    id: Option<MaterialId>,
    name: Option<String>,
    thickness_mm: Option<f64>,
    width_mm: Option<f64>,
    length_mm: Option<f64>,
    price_per_piece: f64,
    currency: Option<String>,
}

pub(super) fn set_stock_price(
    catalog: &mut stock_settings::Settings,
    model: &Model,
    arguments: Value,
) -> Result<Value, String> {
    let args: StockArgs = serde_json::from_value(arguments).map_err(|err| err.to_string())?;
    let currency = validated_currency(args.currency, &catalog.currency)?;
    let id = validated_id(args.id)?;
    let existing = catalog.wood.iter().position(|stock| stock.id == id);
    let project_stock = model.stock_materials.get(&id);
    let mut stock = if let Some(index) = existing {
        catalog.wood[index].clone()
    } else if let Some(definition) = project_stock {
        let [thickness_mm, width_mm, length_mm] = definition.dimensions.map(|d| d as f64 / 10.);
        stock_settings::Stock {
            id,
            name: definition.name.clone(),
            wood_type: stock_settings::WoodType::of_material(definition),
            thickness_mm,
            width_mm,
            length_mm,
            ..Default::default()
        }
    } else {
        if args.name.is_none()
            || args.thickness_mm.is_none()
            || args.width_mm.is_none()
            || args.length_mm.is_none()
        {
            return Err(
                "New wood stock requires name, thickness_mm, width_mm and length_mm".into(),
            );
        }
        stock_settings::Stock {
            id,
            ..Default::default()
        }
    };
    stock.name = validated_name(args.name.unwrap_or(stock.name))?;
    for (field, value, target) in [
        ("thickness_mm", args.thickness_mm, &mut stock.thickness_mm),
        ("width_mm", args.width_mm, &mut stock.width_mm),
        ("length_mm", args.length_mm, &mut stock.length_mm),
    ] {
        *target = in_range(field, value.unwrap_or(*target), 0.01, 1e6)?;
    }
    stock.price = in_range("price_per_piece", args.price_per_piece, 0., 1e9)?;
    let existing = existing.or_else(|| {
        args.id
            .is_none()
            .then(|| {
                catalog.wood.iter().position(|candidate| {
                    candidate.name == stock.name
                        && [
                            candidate.thickness_mm,
                            candidate.width_mm,
                            candidate.length_mm,
                        ] == [stock.thickness_mm, stock.width_mm, stock.length_mm]
                })
            })
            .flatten()
    });
    let saved = if let Some(index) = existing {
        // An ID-less retry updates the price without overwriting UI settings.
        let previous = &mut catalog.wood[index];
        stock.id = previous.id;
        stock.wood_type = previous.wood_type;
        stock.dimension_locks = previous.dimension_locks;
        stock.appearance_color = previous.appearance_color;
        *previous = stock;
        previous
    } else {
        catalog.wood.push(stock);
        catalog.wood.last_mut().unwrap()
    };
    catalog.currency = currency;
    Ok(
        json!({"ok": true, "material_id": saved.id, "stock": wood_entry(saved), "currency": catalog.currency}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FinishArgs {
    id: Option<MaterialId>,
    name: Option<String>,
    finish_type: Option<finish_settings::FinishType>,
    container_size: Option<f64>,
    container_unit: Option<finish_settings::ContainerUnit>,
    price_per_container: f64,
    coverage_m2_per_container: Option<f64>,
    currency: Option<String>,
}

pub(super) fn set_finish_product(
    catalog: &mut stock_settings::Settings,
    arguments: Value,
) -> Result<Value, String> {
    let args: FinishArgs = serde_json::from_value(arguments).map_err(|err| err.to_string())?;
    let currency = validated_currency(args.currency, &catalog.currency)?;
    let id = validated_id(args.id)?;
    let existing = catalog.finishes.iter().position(|product| product.id == id);
    let mut product = match existing {
        Some(index) => catalog.finishes[index].clone(),
        None if args.name.is_some() => finish_settings::Finish {
            id,
            ..Default::default()
        },
        None => return Err("New finishing products require name".into()),
    };
    product.name = validated_name(args.name.unwrap_or(product.name))?;
    product.finish_type = args.finish_type.unwrap_or(product.finish_type);
    product.container_size = in_range(
        "container_size",
        args.container_size.unwrap_or(product.container_size),
        0.001,
        1e6,
    )?;
    product.container_unit = args.container_unit.unwrap_or(product.container_unit);
    product.price = in_range("price_per_container", args.price_per_container, 0., 1e9)?;
    if let Some(coverage) = args.coverage_m2_per_container {
        let coverage = in_range("coverage_m2_per_container", coverage, 0., f64::MAX)?;
        product.coverage_m2_per_container = (coverage > 0.).then_some(coverage);
    }
    finish_settings::normalize(std::slice::from_mut(&mut product));
    let result = json!({"ok": true, "product_id": product.id, "product": finish_entry(&product), "currency": currency});
    if let Some(index) = existing {
        catalog.finishes[index] = product;
    } else {
        catalog.finishes.push(product);
    }
    catalog.currency = currency;
    Ok(result)
}

fn validated_id(id: Option<MaterialId>) -> Result<MaterialId, String> {
    match id {
        Some(id) if id.is_nil() => Err("id must be a non-nil UUID".into()),
        Some(id) => Ok(id),
        None => Ok(MaterialId::new_v4()),
    }
}

fn validated_currency(currency: Option<String>, current: &str) -> Result<String, String> {
    let Some(currency) = currency else {
        return Ok(current.to_owned());
    };
    if currency.len() == 3 && currency.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        Ok(currency.to_ascii_uppercase())
    } else {
        Err("currency must be a three-letter code".into())
    }
}

fn validated_name(name: String) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 128 {
        return Err("name must be 1–128 characters".into());
    }
    Ok(name.to_owned())
}

fn in_range(field: &str, value: f64, minimum: f64, maximum: f64) -> Result<f64, String> {
    if (minimum..=maximum).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{field} must be between {minimum} and {maximum}"))
    }
}
