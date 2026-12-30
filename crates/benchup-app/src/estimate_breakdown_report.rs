//! Builds the printable Breakdown from the Estimate dashboard's data.
use super::*;
use crate::estimate_pdf::{Breakdown, BreakdownSection, BreakdownSummary};

impl BenchUpApp {
    pub(in crate::app) fn render_estimate_breakdown(&mut self) -> Result<Vec<u8>, String> {
        let data = Data::read(self);
        let curr = &self.general_settings.stock.currency;
        let pricing = self.estimate_pricing;
        let totals = pricing.totals(
            data.materials_and_supplies(),
            data.time.duration.work,
            data.partial,
        );
        let empty = self.breakdown_is_empty();
        let summary = (!empty).then(|| BreakdownSummary {
            cards: self.breakdown_kpis(&data, curr, &totals),
            prices: totals
                .labels()
                .map(|(label, value)| (label, money(curr, value))),
            work: format_minutes(data.time.duration.work),
            stages: data
                .stages()
                .into_iter()
                .map(|(label, color, minutes)| {
                    (
                        format!("{label} · {}", format_minutes(minutes)),
                        color,
                        minutes,
                    )
                })
                .collect(),
            drivers: data.drivers(curr),
        });
        let mut sections = Vec::new();

        if !empty {
            let unit_price = tr!("estimate_pdf.unit_price", currency::code(curr));
            let material_columns = material_columns(&unit_price).map(String::from);
            let (stock_total, subtotal) = data.stock_subtotal(curr);
            let mut stock = BreakdownSection::new(
                tr!("estimate_pdf.materials"),
                STOCK,
                subtotal,
                material_columns.clone(),
                data.stocks.iter().map(|row| {
                    [
                        format!("{}\n{}", row.name, row.detail(self.doc.display.units)),
                        row.count.to_string(),
                        row.price
                            .map(|value| currency::format_value(curr, value))
                            .unwrap_or_else(|| tr!("time_estimates.price_unavailable").into()),
                        String::new(),
                        String::new(),
                        money(curr, row.price.map(|price| price * row.count as f64)),
                    ]
                }),
            );
            stock.after.extend(data.issue.clone());
            sections.push(stock);

            if !data.finishes.is_empty() {
                sections.push(BreakdownSection::new(
                    tr!("finish_settings.finishing_products"),
                    FINISH,
                    money(curr, Some(data.materials - stock_total)),
                    material_columns,
                    data.finishes.iter().map(|row| {
                        [
                            row.issue.map_or_else(
                                || row.name.clone(),
                                |issue| format!("{}\n{issue}", row.name),
                            ),
                            row.containers
                                .map(|count| tr!("time_estimates.containers", count = count))
                                .unwrap_or_else(|| "—".into()),
                            row.price
                                .map(|value| currency::format_value(curr, value))
                                .unwrap_or_else(|| "—".into()),
                            String::new(),
                            String::new(),
                            money(curr, row.amount),
                        ]
                    }),
                ));
            }
            if data.partial {
                sections.last_mut().unwrap().after.push(
                    tr!(
                        "time_estimates.estimate_incomplete_the_priced_subtotal_excludes_items_with"
                    )
                    .into(),
                );
            }
        }

        for ((category, rows), (name, color, work)) in BreakdownCategory::OPERATIONS
            .into_iter()
            .zip(&data.operations)
            .zip(data.stages())
        {
            if rows.is_empty() {
                continue;
            }
            let supplies = rows.iter().map(Operation::supplies_cost).sum();
            let subtotal = format!(
                "{} · {}",
                operation_time(work),
                money(curr, operation_cost(pricing, work, supplies)),
            );
            let mut section = BreakdownSection::new(
                name,
                color,
                subtotal,
                operation_columns().map(String::from),
                rows.iter().map(|row| {
                    let name = row.kind.label();
                    let time = operation_time(row.work);
                    [
                        if row.detail.is_empty() {
                            name
                        } else {
                            format!("{name}\n{}", row.detail)
                        },
                        format!("{}\n{}", amount_text(row.quantity), row.kind.unit()),
                        format!("{}\n{}", amount_text(row.rate), row.kind.rate_unit()),
                        money(curr, row.supplies),
                        if row.wait == 0. {
                            time
                        } else {
                            format!(
                                "{time}\n{} · {}",
                                tr!("time_estimates.drying_waiting"),
                                operation_time(row.wait)
                            )
                        },
                        money(curr, operation_cost(pricing, row.work, row.supplies_cost())),
                    ]
                }),
            );
            match category {
                BreakdownCategory::Joinery => {
                    section
                        .after
                        .extend([joinery_scope().into(), joinery_allowance_note().into()]);
                }
                BreakdownCategory::Router => {
                    section.after.extend([
                        format!(
                            "{} · {}",
                            tr!("time_estimates.router_setup"),
                            self.router_rates.setup_minutes
                        ),
                        tr!("time_estimates.router_scope").into(),
                        tr!("time_estimates.router_allowance").into(),
                    ]);
                }
                _ => {}
            }
            sections.push(section);
        }
        let notes = if empty {
            Vec::new()
        } else {
            self.breakdown_notes(&data).into()
        };
        crate::estimate_pdf::render_breakdown(&Breakdown {
            name: &self.doc.name,
            summary,
            sections,
            notes,
        })
    }
}
