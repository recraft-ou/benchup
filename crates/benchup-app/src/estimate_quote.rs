//! Customer quote, built from the same scoped costs and durations as Breakdown.
use super::*;
use crate::estimate_pdf::Quote;

const QUOTE_PAPER: Color32 = crate::theme::PAPER;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(in crate::app) struct QuoteOptions {
    pub(super) single: bool,
    pub(super) image: bool,
}
impl Default for QuoteOptions {
    fn default() -> Self {
        Self {
            single: false,
            image: true,
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct QuoteRender {
    revision: Option<u64>,
    job: Option<screenshot_dialog::Capture>,
    texture: Option<egui::TextureHandle>,
    pixels: Option<([u32; 2], Vec<u8>)>,
    error: Option<String>,
}

fn quote_render_document(model: &Model) -> Document {
    let mut model = model.clone();
    model.edit_context = None;
    Document {
        model,
        display: benchup_core::DisplaySettings {
            background: [QUOTE_PAPER.r(), QUOTE_PAPER.g(), QUOTE_PAPER.b()],
            sky: false,
            dimensions: false,
            grain_direction: false,
            ..Default::default()
        },
        ..Default::default()
    }
}

impl BenchUpApp {
    pub(in crate::app) fn estimate_labour_time(&mut self, ctx: &egui::Context) -> String {
        format_minutes(Data::frame(self, ctx).time.duration.work)
    }

    pub(in crate::app) fn prepare_quote_image(&mut self, ctx: &egui::Context) {
        if !self.quote_options.image {
            return;
        }
        let revision = self.document_revision(ctx);
        let Some((device, queue)) = &self.screenshot_gpu else {
            return;
        };
        let cache = &mut self.quote_render;
        if cache.revision != Some(revision) {
            *cache = QuoteRender {
                revision: Some(revision),
                ..Default::default()
            };
            let doc = quote_render_document(&self.doc.model);
            match screenshot_dialog::Capture::quote_preview(device, queue, ctx, doc) {
                Ok(job) => cache.job = Some(job),
                Err(e) => cache.error = Some(e),
            }
        }
        if let Some(job) = &mut cache.job {
            match job.poll(ctx) {
                Ok(None) => ctx.request_repaint_after(std::time::Duration::from_millis(16)),
                Ok(Some(mut views)) => {
                    if let Some(im) = views.pop() {
                        let size = [im.width(), im.height()];
                        let mut rgb = Vec::with_capacity(size[0] as usize * size[1] as usize * 3);
                        let background =
                            [QUOTE_PAPER.r(), QUOTE_PAPER.g(), QUOTE_PAPER.b()].map(u16::from);
                        for px in im.pixels() {
                            for (v, bg) in px.0[..3].iter().zip(background) {
                                rgb.push(
                                    ((u16::from(*v) * u16::from(px[3])
                                        + bg * (255 - u16::from(px[3]))
                                        + 127)
                                        / 255) as u8,
                                );
                            }
                        }
                        cache.texture = Some(ctx.load_texture(
                            "quote-model",
                            egui::ColorImage::from_rgb(size.map(|v| v as usize), &rgb),
                            egui::TextureOptions::LINEAR,
                        ));
                        cache.pixels = Some((size, rgb));
                    }
                    cache.job = None;
                    ctx.request_repaint();
                }
                Err(e) => {
                    cache.error = Some(e);
                    cache.job = None;
                }
            }
        }
    }

    pub(in crate::app) fn quote_export_ready(&self) -> bool {
        !self.quote_options.image
            || self.screenshot_gpu.is_none()
            || self.quote_render.error.is_some()
            || self.quote_render.pixels.is_some()
    }

    fn quote_sheet(&self, d: &Data) -> Quote {
        let currency = &self.general_settings.stock.currency;
        let meta = &self.doc.quote;
        let duration = &d.time.duration;
        let price = self.estimate_pricing;
        let totals = price.totals(d.materials_and_supplies(), duration.work, d.partial);
        let materials = d
            .stocks
            .iter()
            .map(|s| s.name.as_str())
            .chain(d.finishes.iter().map(|s| s.name.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut components = vec![(
            tr!("estimate_page.materials"),
            materials.clone(),
            (!d.partial).then_some(d.materials),
        )];
        for ((name, _, minutes), rows) in d.stages().into_iter().zip(&d.operations) {
            let supplies = rows.iter().map(Operation::supplies_cost).sum();
            if minutes > 0. || supplies > 0. {
                components.push((
                    name,
                    format_minutes(minutes),
                    operation_cost(price, minutes, supplies),
                ));
            }
        }
        let rounded = |v| round_money(currency, v);
        let multiplier = totals
            .net
            .zip(totals.cost.filter(|cost| *cost > 0.))
            .map_or(1. + price.markup / 100., |(net, cost)| net / cost);
        let mut accumulated = 0.;
        let rows = if self.quote_options.single {
            vec![[
                self.doc.name.clone(),
                String::new(),
                money(currency, totals.net),
            ]]
        } else {
            components
                .into_iter()
                .map(|(name, details, value)| {
                    // Round cumulative line amounts so their displayed sum equals the net price.
                    let amount = value.map(|v| {
                        let before = rounded(accumulated);
                        accumulated += v * multiplier;
                        rounded(accumulated) - before
                    });
                    [name.into(), details, money(currency, amount)]
                })
                .collect()
        };
        let tax = tax_amount(&totals, currency);
        let contact = |name: &str, email: &str| {
            [name, email]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let issuer = if self.doc.drawings.designer.is_empty() {
            self.doc
                .project_author
                .as_ref()
                .map_or("", |a| a.name.as_str())
        } else {
            &self.doc.drawings.designer
        };
        Quote {
            name: self.doc.name.clone(),
            reference: meta.reference.clone(),
            client: contact(&self.doc.drawings.client, &meta.client_email),
            issuer: contact(issuer, &meta.issuer_email),
            description: if meta.description.is_empty() {
                materials
            } else {
                meta.description.clone()
            },
            currency: currency.clone(),
            rows,
            totals: vec![
                [tr!("quote.subtotal").into(), money(currency, totals.net)],
                [
                    format!("{} {} %", tr!("estimate_page.vat"), price.vat),
                    money(currency, tax),
                ],
                [
                    tr!("estimate_pdf.total").into(),
                    money(currency, totals.gross),
                ],
            ],
            terms: vec![
                [tr!("quote.valid").into(), meta.validity.clone()],
                [
                    tr!("estimate_page.lead").into(),
                    format_minutes(duration.work + duration.wait),
                ],
                [tr!("quote.payment").into(), meta.payment.clone()],
            ],
            notes: meta.notes.clone(),
            warning: if totals.gross.is_none() {
                tr!("time_estimates.estimate_incomplete").into()
            } else {
                String::new()
            },
            image_requested: self.quote_options.image,
            image: None,
        }
    }

    pub(in crate::app) fn export_quote(&mut self, ctx: &egui::Context) {
        self.prepare_quote_image(ctx);
        if !self.quote_export_ready() {
            return;
        }
        let d = Data::read(self);
        let mut sheet = self.quote_sheet(&d);
        if self.quote_options.image {
            sheet.image = self.quote_render.pixels.clone();
        }
        self.queue_pdf_export(ctx, pdf_export::Kind::Quote(sheet));
    }

    pub(in crate::app) fn estimate_breakdown_sidebar(
        &mut self,
        ui: &mut Ui,
    ) -> Option<BreakdownCategory> {
        workshop_controls::controls(ui);
        ui.spacing_mut().item_spacing.y = 1.;
        let d = Data::frame(self, ui.ctx());
        let currency = &self.general_settings.stock.currency;
        let pricing = self.estimate_pricing;
        let colors = Palette::for_ui(ui);
        let mut selected = None;
        let width = ui.available_width();
        let mut table = InspectorTable::with_column_spacing(
            width,
            [
                Column::fixed(26.),
                Column::flex(1.),
                Column::fixed((width * 0.35).min(100.)),
            ],
            2.,
        )
        .cell_padding(8.)
        .row_height(44.)
        .row_radius(8);
        let mut row = |category: BreakdownCategory, name: &str, detail: String, amount| {
            let id = ui.make_persistent_id(("estimate_category", category as u8));
            let active = self.estimate_category == category && !self.estimate_quote;
            let hovered = ui
                .ctx()
                .read_response(id)
                .is_some_and(|r| r.hovered() || r.has_focus());
            let fill = if active {
                Some(crate::theme::ControlPalette::for_ui(ui).selected)
            } else {
                hovered.then_some(colors.hovered)
            };
            let rect = table.row_filled(ui, id.with("row"), fill, |col, cell| match col {
                0 => dot(cell, category.color()),
                1 => {
                    cell.spacing_mut().item_spacing.y = 0.;
                    cell.text_label(name);
                    cell.text_label(RichText::new(&detail).small().weak());
                }
                _ => {
                    cell.with_layout(Layout::top_down(Align::Max), |ui| {
                        ui.label(semibold_text(money(currency, amount), 13.));
                    });
                }
            });
            let response = ui
                .interact(rect, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, name)
            });
            crate::theme::ControlPalette::for_ui(ui).paint_focus(ui, &response, 8);
            if response.clicked() {
                selected = Some(category);
            }
            if hovered != (response.hovered() || response.has_focus()) {
                ui.ctx().request_repaint();
            }
        };
        row(
            BreakdownCategory::Materials,
            tr!("estimate_pdf.materials"),
            if d.partial {
                tr!("time_estimates.estimate_incomplete").into()
            } else {
                tr!("estimate_page.no_labour").into()
            },
            Some(d.materials),
        );
        for ((category, (name, _, minutes)), rows) in BreakdownCategory::OPERATIONS
            .into_iter()
            .zip(d.stages())
            .zip(&d.operations)
        {
            if !rows.is_empty() {
                row(
                    category,
                    name,
                    format_minutes(minutes),
                    operation_cost(
                        pricing,
                        minutes,
                        rows.iter().map(Operation::supplies_cost).sum(),
                    ),
                );
            }
        }
        selected
    }

    pub(in crate::app) fn estimate_labour_footer(&mut self, ui: &mut Ui) {
        let d = Data::frame(self, ui.ctx());
        let pricing = self.estimate_pricing;
        let totals = pricing.totals(d.materials_and_supplies(), d.time.duration.work, d.partial);
        estimate_totals(
            ui,
            &d,
            pricing,
            &totals,
            &self.general_settings.stock.currency,
            false,
        );
    }

    pub(in crate::app) fn quote_sidebar(&mut self, ui: &mut Ui, section: estimate_stage::Section) {
        workshop_controls::controls(ui);
        ui.spacing_mut().item_spacing.y = 6.;
        match section {
            estimate_stage::Section::Pricing => {
                let d = Data::frame(self, ui.ctx());
                pricing_fields(
                    ui,
                    &mut self.estimate_pricing,
                    &mut self.general_settings.stock,
                    d.waste,
                );
            }
            estimate_stage::Section::Quote => self.quote_sidebar_options(ui),
            estimate_stage::Section::Totals => {
                let d = Data::frame(self, ui.ctx());
                let pricing = self.estimate_pricing;
                let totals =
                    pricing.totals(d.materials_and_supplies(), d.time.duration.work, d.partial);
                estimate_totals(
                    ui,
                    &d,
                    pricing,
                    &totals,
                    &self.general_settings.stock.currency,
                    true,
                );
            }
            _ => {}
        }
    }

    fn quote_sidebar_options(&mut self, ui: &mut Ui) {
        let mut table = estimate_form(ui);
        table.field(ui, "quote_line_items", tr!("quote.line_items"), |ui| {
            estimate_segments(
                ui,
                &mut self.quote_options.single,
                [(false, tr!("quote.itemized")), (true, tr!("quote.single"))],
            )
        });
        ui.control_checkbox(&mut self.quote_options.image, tr!("quote.image"));
        let meta = &mut self.doc.quote;
        let mut changed = false;
        for (field, label, value) in [
            (
                "client",
                tr!("drawings.client"),
                &mut self.doc.drawings.client,
            ),
            ("client_email", tr!("quote.email"), &mut meta.client_email),
            ("validity", tr!("quote.valid"), &mut meta.validity),
            ("reference", tr!("quote.reference"), &mut meta.reference),
            ("issuer", tr!("quote.from"), &mut self.doc.drawings.designer),
            ("issuer_email", tr!("quote.email"), &mut meta.issuer_email),
            ("payment", tr!("quote.payment"), &mut meta.payment),
            (
                "description",
                tr!("quote.description"),
                &mut meta.description,
            ),
            ("notes", tr!("quote.notes"), &mut meta.notes),
        ] {
            changed |= table
                .field(ui, ("quote_field", field), label, |ui| {
                    ui.text_edit_singleline(value)
                })
                .changed();
        }
        if changed {
            self.changed_without_geometry(ui.ctx());
            self.persist();
        }
    }
}

fn round_money(currency: &str, value: f64) -> f64 {
    // Use the same precision and tie handling as the displayed amount.
    currency::format_value(currency, value)
        .parse()
        .unwrap_or(value)
}

fn tax_amount(totals: &Totals, currency: &str) -> Option<f64> {
    totals
        .gross
        .zip(totals.net)
        .map(|(gross, net)| round_money(currency, gross) - round_money(currency, net))
}

fn estimate_totals(
    ui: &mut Ui,
    d: &Data,
    pricing: Pricing,
    totals: &Totals,
    curr: &str,
    full: bool,
) {
    let mut table =
        InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::flex(1.1)])
            .row_height(if full { 22. } else { 28. });
    ui.spacing_mut().item_spacing.y = 3.;
    let row =
        |table: &mut InspectorTable<2>, ui: &mut Ui, id, label: &str, value: String, emphasis| {
            table.row(ui, id, |column, cell| {
                if column == 0 {
                    let text = RichText::new(label);
                    cell.text_label(if emphasis {
                        text.size(15.).semibold()
                    } else {
                        text.weak()
                    });
                } else {
                    let size = if !emphasis {
                        13.
                    } else if full {
                        15.
                    } else {
                        17.
                    };
                    cell.with_layout(Layout::top_down(Align::Max), |ui| {
                        ui.label(semibold_text(&value, size));
                    });
                }
            });
        };
    let materials = money(curr, Some(d.materials_and_supplies()));
    for (id, label, value) in [
        (
            "labour",
            tr!("estimate_page.labour"),
            stage_cost(curr, pricing, d.time.duration.work),
        ),
        ("materials", tr!("estimate_page.materials"), materials),
        ("cost", tr!("estimate_page.cost"), money(curr, totals.cost)),
    ] {
        row(&mut table, ui, id, label, value, false);
    }
    if full {
        let margin = totals.net.zip(totals.cost).map(|(net, cost)| net - cost);
        let value = money(curr, margin);
        let margin_label = margin.zip(totals.net.filter(|net| *net != 0.)).map_or(
            value.clone(),
            |(margin, price)| {
                let share = tr!(
                    "cutting_view.percent",
                    value = (margin / price * 100.).round()
                );
                format!("{value} · {share}")
            },
        );
        row(
            &mut table,
            ui,
            "margin",
            tr!("estimate_page.margin"),
            margin_label,
            false,
        );
    }
    row(
        &mut table,
        ui,
        "net",
        tr!("estimate_page.net"),
        money(curr, totals.net),
        !full,
    );
    if full {
        let vat = tr!("cutting_view.percent", value = pricing.vat);
        row(
            &mut table,
            ui,
            "vat",
            &format!("{} {vat}", tr!("estimate_page.vat")),
            money(curr, tax_amount(totals, curr)),
            false,
        );
        ui.separator();
        row(
            &mut table,
            ui,
            "gross",
            tr!("estimate_pdf.total"),
            money(curr, totals.gross),
            true,
        );
    }
}

fn value(text: &str) -> &str {
    if text.is_empty() { "—" } else { text }
}
fn caption(ui: &mut Ui, text: &str) {
    ui.label(semibold_text(text.to_uppercase(), 10.).color(crate::theme::MUTED));
}
fn labelled(ui: &mut Ui, title: &str, text: &str) {
    caption(ui, title);
    ui.label(value(text));
}

pub(super) fn quote_preview(ui: &mut Ui, app: &mut BenchUpApp, d: &Data) {
    let q = app.quote_sheet(d);
    let width = ui.available_width().min(760.);
    let margin = if width > 520. { 42 } else { 18 };
    let image = if app.quote_options.image {
        app.quote_render.texture.as_ref()
    } else {
        None
    };
    ui.vertical_centered(|ui| {
        Frame::new()
            .fill(QUOTE_PAPER)
            .corner_radius(4)
            .shadow(egui::epaint::Shadow {
                offset: [0, 6],
                blur: 22,
                spread: 0,
                color: Color32::from_black_alpha(42),
            })
            .inner_margin(Margin::symmetric(margin, 32))
            .show(ui, |ui| {
                ui.set_width((width - 2. * f32::from(margin)).max(80.));
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(10., 6.);
                    ui.visuals_mut().override_text_color = Some(crate::theme::INK);
                    ui.visuals_mut().weak_text_color = Some(crate::theme::MUTED);
                    ui.visuals_mut().widgets.active.fg_stroke.color = crate::theme::INK;
                    ui.visuals_mut().widgets.noninteractive.bg_stroke =
                        Stroke::new(1., crate::theme::BORDER);
                    let brand = |ui: &mut Ui| {
                        ui.horizontal_wrapped(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::Vec2::splat(26.), Sense::hover());
                            crate::icons::logo(ui.painter(), rect);
                            ui.label(semibold_text("BenchUp", 17.));
                            ui.add_space(36.);
                            ui.vertical(|ui| {
                                caption(ui, tr!("estimate_page.quote"));
                                ui.label(semibold_text(&q.name, 13.));
                            });
                        });
                    };
                    let document_id = |ui: &mut Ui| {
                        ui.small(crate::estimate_pdf::generation_date().unwrap_or_default());
                        ui.small(value(&q.reference));
                    };
                    if width >= 500. {
                        ui.columns(2, |cols| {
                            brand(&mut cols[0]);
                            cols[1].with_layout(Layout::top_down(Align::Max), document_id);
                        });
                    } else {
                        brand(ui);
                        document_id(ui);
                    }
                    ui.separator();
                    ui.add_space(6.);
                    ui.columns(2, |cols| {
                        labelled(&mut cols[0], tr!("quote.prepared"), &q.client);
                        labelled(&mut cols[1], tr!("quote.from"), &q.issuer);
                    });
                    ui.add_space(6.);
                    ui.separator();
                    let picture = |ui: &mut Ui| {
                        if let Some(tex) = image {
                            let w = ui.available_width().min(220.);
                            ui.image((tex.id(), egui::vec2(w, w * 150. / 220.)));
                        } else if app.quote_options.image {
                            if let Some(error) = &app.quote_render.error {
                                ui.small(tr!("quote.render_error")).on_hover_text(error.as_str());
                            } else if app.screenshot_gpu.is_none() {
                                ui.small(tr!("quote.render_error"));
                            } else {
                                ui.spinner();
                                // The tab and image option can change after the stage prepares
                                // its image. Ensure the next frame starts the capture.
                                if app.quote_render.job.is_none() {
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                    };
                    let describe = |ui: &mut Ui| {
                        ui.label(semibold_text(&q.name, 18.));
                        ui.label(&q.description);
                    };
                    if width > 490. && app.quote_options.image {
                        ui.horizontal(|ui| {
                            ui.allocate_ui(egui::vec2(220., 150.), picture);
                            ui.allocate_ui_with_layout(
                                egui::vec2(ui.available_width(), 150.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.vertical(describe);
                                },
                            );
                        });
                    } else {
                        picture(ui);
                        describe(ui);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        caption(ui, tr!("quote.description"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            caption(ui, &tr!("estimate_pdf.amount", &q.currency))
                        });
                    });
                    for [name, detail, amount] in &q.rows {
                        quote_line(ui, name, amount.clone());
                        if !detail.is_empty() {
                            ui.small(detail);
                        }
                        ui.separator();
                    }
                    if !q.warning.is_empty() {
                        ui.label(semibold_text(&q.warning, 13.).color(crate::theme::ACCENT));
                    }
                    ui.with_layout(Layout::top_down(Align::Max), |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width().min(280.), 0.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                for (i, [label, amount]) in q.totals.iter().enumerate() {
                                    if i == 2 {
                                        ui.separator();
                                        ui.horizontal(|ui| {
                                            ui.label(semibold_text(label, 16.));
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(semibold_text(amount, 16.));
                                                },
                                            );
                                        });
                                    } else {
                                        quote_line(ui, label, amount.clone());
                                    }
                                }
                            },
                        );
                    });
                    ui.add_space(6.);
                    ui.separator();
                    if width >= 490. {
                        ui.columns(3, |cols| {
                            for (ui, [label, v]) in cols.iter_mut().zip(&q.terms) {
                                labelled(ui, label, v);
                            }
                        });
                    } else {
                        for [label, v] in &q.terms {
                            labelled(ui, label, v);
                        }
                    }
                    if !q.notes.is_empty() {
                        ui.label(&q.notes);
                    }
                    ui.add_space(24.);
                    ui.columns(2, |cols| {
                        for (ui, name) in cols
                            .iter_mut()
                            .zip([tr!("quote.accepted"), tr!("quote.date")])
                        {
                            ui.separator();
                            caption(ui, name);
                        }
                    });
                });
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_render_fits_visible_geometry_outside_the_edited_part() {
        let mut model = Model::default();
        let inside = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let part = model
            .make_object(&BTreeSet::from([inside]), false, "Edited part")
            .unwrap();
        let outside = DVec3::new(4., 0., 2.);
        model.add_edge(outside, outside + DVec3::Y).unwrap();
        let hidden = model.add_edge(DVec3::X * 100., DVec3::X * 101.).unwrap();
        model.hidden.insert(hidden);
        model.edit_context = Some(part);

        let capture = quote_render_document(&model);
        let mut entities = renderer::EntityCache::default();
        entities.update(&capture.model);
        let (_, bounds) = crate::screenshots::capture_points(&capture.model, &entities);

        assert_eq!(bounds, Some((DVec3::ZERO, outside + DVec3::Y)));
        assert_eq!(capture.model.edit_context, None);
        assert!(capture.selection.is_empty());
        assert!(capture.display.section_limits().iter().all(Option::is_none));
        assert_eq!(model.edit_context, Some(part));
    }

    #[test]
    fn quote_details_follow_the_document_and_survive_checkpoint_restoration() {
        let mut old = Document::default();
        let serialized = serde_json::to_string(&old).unwrap();
        assert!(!serialized.contains("\"quote\":"));
        old = Document::from_json(&serialized).unwrap();
        let mut doc = old.clone();
        doc.drawings.client = "Client".into();
        doc.quote.reference = "Test 41".into();
        doc.quote.payment = "On acceptance".into();
        let restored = doc
            .checkpoint(&old.model, &old.history)
            .restore(&old.model, &old.history)
            .unwrap();
        assert_eq!(restored.quote, doc.quote);
        assert_eq!(restored.drawings.client, doc.drawings.client);
        assert!(old.quote.payment.is_empty());
    }

    #[test]
    fn quote_lines_itemised_or_single_match_the_same_rounded_price() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X * 2.).unwrap();
        app.doc
            .model
            .routes
            .insert(edge, benchup_core::router::Settings::default());
        app.estimate_operation_allowances
            .router_supplies
            .insert(Profile::Chamfer, 0.5);
        let mut d = Data::read(&mut app);
        d.partial = false;
        d.materials = 33.33;
        assert_eq!(d.supplies(), 1.);
        assert_eq!(d.time.duration.work, 7.);
        app.estimate_pricing = Pricing {
            hourly: Some(42.),
            markup: 15.,
            vat: 10.,
            rounding: 10,
        };
        let itemised = app.quote_sheet(&d);
        let amount = |row: &str| {
            row.split_whitespace()
                .last()
                .unwrap()
                .parse::<f64>()
                .unwrap()
        };
        let sum: f64 = itemised.rows.iter().map(|r| amount(&r[2])).sum();
        assert_eq!(amount(&itemised.totals[0][1]), 50.);
        assert!((sum - amount(&itemised.totals[0][1])).abs() < 1e-8);
        app.quote_options.single = true;
        let single = app.quote_sheet(&d);
        assert_eq!(single.rows.len(), 1);
        assert_eq!(single.rows[0][2], itemised.totals[0][1]);
        assert_eq!(single.totals, itemised.totals);
        d.partial = true;
        assert!(!app.quote_sheet(&d).warning.is_empty());
    }
}
