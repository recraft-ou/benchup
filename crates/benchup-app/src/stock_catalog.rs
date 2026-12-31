//! Wood catalog controls shared by Settings and the default stock preview.
use super::*;
use crate::inspector_table::{Column, InspectorTable};

impl BenchUpApp {
    pub(in crate::app) fn material_settings(&mut self, ui: &mut egui::Ui) {
        let editable = self.history_preview.is_none() && self.shared_edit_allowed(ui.ctx());
        let mut add_to_project = None;
        let settings = &mut self.general_settings;
        let confirmation = settings.stock.show(
            ui,
            &mut self.wood_type_filters,
            &mut settings.catalog,
            |ui, id| {
                let present = self.doc.model.stock_materials.contains_key(&id);
                if project_row(ui, &self.doc.name, present, editable) {
                    add_to_project = Some(id);
                }
            },
        );
        if let Some(id) = add_to_project {
            self.assign_design_material(&[], Some(id), ui.ctx());
            sidebar::set_section_open(ui.ctx(), "materials", true);
        }
        if confirmation.is_some() {
            self.material_confirmation = confirmation;
        }
    }

    pub(super) fn default_wood_window(&mut self, ctx: &egui::Context) {
        let catalog = &mut self.general_settings.stock;
        let missing = catalog.missing_default_wood_stock();
        let count = missing.len();
        if count == 0 {
            self.material_confirmation = None;
            return;
        }
        let mut add = false;
        let mut cancel = false;
        let response = Modal::new("add_default_wood_stock", 500.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.horizontal(|ui| {
                    let colors = Palette::for_ui(ui);
                    egui::Frame::new()
                        .fill(colors.accent.gamma_multiply(0.1))
                        .corner_radius(8)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            settings_ui::icon(ui, "settings_stock", colors.accent);
                        });
                    ui.text_label(
                        RichText::new(tr!("stock_settings.default_wood_title", count = count))
                            .size(19.)
                            .semibold(),
                    );
                });
            });
            modal.body(|ui| {
                ui.text_weak(
                    RichText::new(tr!("stock_settings.default_wood_confirmation")).size(14.),
                );
                ui.add_space(10.);
                preview(ui, &missing, catalog.units);
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                add = primary_button(ui, &tr!("stock_settings.confirm_add", count = count), true)
                    .clicked();
            });
        });
        if add {
            catalog.add_default_wood_stock();
            let now = ctx.input(|i| i.time);
            ctx.data_mut(|d| d.insert_temp(added_id(), (now, count)));
        }
        if add || cancel || response.should_close() {
            self.material_confirmation = None;
        }
    }
}

fn added_id() -> egui::Id {
    egui::Id::unique("settings/stock/added_defaults")
}

impl Settings {
    pub(super) fn catalog_header(
        &mut self,
        ui: &mut egui::Ui,
        products: &mut bool,
    ) -> Option<MaterialConfirmation> {
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 9.;
            let title = ui.text_label(
                RichText::new(tr!("sidebar.materials"))
                    .variation(b"wght", 720.)
                    .size(27.),
            );
            title.on_hover_text(tr!(
                "stock_settings.save_the_wood_stock_and_finishing_products_you"
            ));
            let space = ui.available_size_before_wrap().x;
            let label_width = |label: &str| {
                ui.painter()
                    .layout_no_wrap(
                        label.to_owned(),
                        crate::theme::semibold(13.),
                        Color32::WHITE,
                    )
                    .size()
                    .x
            };
            let mut controls = label_width(tr!("stock_settings.currency")) + 100. + 9.;
            if !*products {
                controls += label_width(tr!("sidebar.units")) + 110. + 18.;
            }
            if space < controls {
                ui.end_row();
            } else {
                ui.add_space(space - controls);
            }
            self.options(ui, *products);
        });
        let mut confirmation = None;
        settings_ui::tabs(ui, |ui| {
            settings_ui::tab_with_count(
                ui,
                products,
                false,
                tr!("stock_settings.wood_stock"),
                Some(self.wood.len()),
            );
            settings_ui::tab(
                ui,
                products,
                true,
                tr!("finish_settings.finishing_products"),
            );
            if *products {
                return;
            }
            let count = self.missing_default_wood_stock().len();
            let colors = Palette::for_ui(ui);
            let remaining = ui.available_size_before_wrap().x;
            let badge = format!("  {}  ", tr!("stock_settings.missing_count", count = count));
            let label = tr!("stock_settings.default_wood");
            // Include the icon, chevron, gaps and button padding when deciding
            // whether the translated action needs a separate row.
            let required = if count == 0 {
                320.
            } else {
                72. + ui
                    .painter()
                    .layout_no_wrap(label.to_owned(), crate::theme::semibold(13.5), colors.ink)
                    .size()
                    .x
                    + ui.painter()
                        .layout_no_wrap(badge.clone(), crate::theme::semibold(12.), colors.accent)
                        .size()
                        .x
            };
            let action_width = if remaining < required + 8. {
                ui.end_row();
                width
            } else {
                remaining
            };
            ui.allocate_ui_with_layout(
                egui::vec2(action_width, 44.),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.;
                    if count == 0 {
                        let last = ui.data(|d| d.get_temp::<(f64, usize)>(added_id()));
                        let status = if let Some((time, added)) = last
                            && ui.input(|i| i.time) < time + 3.
                        {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_secs_f64(
                                    time + 3. - ui.input(|i| i.time),
                                ));
                            tr!("stock_settings.added_to_catalog", count = added)
                        } else {
                            tr!("stock_settings.default_wood_complete").to_owned()
                        };
                        ui.allocate_ui_with_layout(
                            egui::vec2((action_width - 28.).max(1.), 0.),
                            egui::Layout::top_down(egui::Align::Max),
                            |ui| {
                                ui.text_weak(status);
                            },
                        );
                        settings_ui::icon(ui, "settings_saved", colors.green);
                    } else {
                        let icon = egui::Atom::paint(Vec2::splat(18.), move |ui, args| {
                            icons::line_icon(
                                ui.painter(),
                                args.rect.center(),
                                "settings_stock",
                                colors.ink,
                            );
                        });
                        let badge = if required + 8. > action_width {
                            format!("  {count}  ")
                        } else {
                            badge
                        };
                        let badge = RichText::new(badge)
                            .size(12.)
                            .semibold()
                            .color(colors.accent)
                            .background_color(colors.surface.lerp_to_gamma(colors.accent, 0.1));
                        let action =
                            egui::Button::new((icon, RichText::new(label).semibold(), badge, "›"))
                                .gap(7.);
                        if ui.add(action).clicked() {
                            confirmation = Some(MaterialConfirmation::AddDefaults);
                        }
                    }
                },
            );
        });
        confirmation
    }
}

fn project_row(ui: &mut egui::Ui, name: &str, present: bool, editable: bool) -> bool {
    let colors = Palette::for_ui(ui);
    let mut add = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        settings_ui::icon(ui, "settings_cube", colors.muted);
        let available = ui.available_size_before_wrap().x;
        let stacked = available < 310.;
        let width = if stacked { available } else { available - 198. };
        ui.allocate_ui_with_layout(
            egui::vec2(width, 38.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                ui.text_weak(RichText::new(tr!("stock_settings.active_project")).size(12.));
                ui.add(crate::natural_text::Label::new(RichText::new(name).semibold()).truncate());
            },
        );
        if stacked {
            ui.end_row();
        }
        let space = ui.available_size_before_wrap().x;
        ui.allocate_ui_with_layout(
            egui::vec2(space, 36.),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if present {
                    ui.text_weak(tr!("stock_settings.in_project"));
                    settings_ui::icon(ui, "settings_saved", colors.green);
                } else {
                    add = ui
                        .add_enabled(
                            editable,
                            icons::labeled_button(
                                "settings_cube",
                                tr!("stock_settings.add_to_project"),
                                colors.ink,
                            ),
                        )
                        .clicked();
                }
            },
        );
    });
    add
}

fn preview(ui: &mut egui::Ui, missing: &[Stock], units: LengthUnit) {
    let colors = Palette::for_ui(ui);
    settings_ui::table_panel(ui, |ui| {
        let width = ui.available_width();
        let mut table = InspectorTable::new(width, [Column::flex(1.1), Column::flex(1.)])
            .cell_padding(10.)
            .row_height(36.)
            .centered();
        let dimensions = tr!("stock_settings.dimensions", unit = units.symbol());
        table.row_filled(ui, "header", Some(colors.canvas), |i, ui| {
            let align = [egui::Align::Min, egui::Align::Max][i];
            ui.with_layout(egui::Layout::top_down(align), |ui| {
                ui.text_weak(
                    RichText::new([tr!("stock_settings.to_add"), dimensions.as_str()][i])
                        .size(12.)
                        .semibold(),
                );
            });
        });
        let mut table = table.row_height(54.);
        for stock in missing {
            let row = table.row(ui, &stock.name, |i, ui| {
                if i == 0 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.;
                        if width >= 340. {
                            let (r, _) =
                                ui.allocate_exact_size(egui::vec2(43., 34.), Sense::hover());
                            board(ui.painter(), r, stock);
                        }
                        ui.text_strong(&stock.name);
                    });
                } else {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        ui.text_weak(RichText::new(stock.catalog_sizes(units)).size(12.5));
                    });
                }
            });
            ui.painter()
                .hline(row.x_range(), row.top(), (1., colors.border));
        }
    });
}

pub(super) fn list_row(
    ui: &mut egui::Ui,
    r: Rect,
    name: &str,
    ink: Color32,
    color: Color32,
    wood: Option<&Stock>,
    units: LengthUnit,
) {
    let wide = r.width() > 220.;
    let offset = if let Some(stock) = wood {
        let size = if wide {
            egui::vec2(52., 35.)
        } else {
            egui::vec2(32., 23.)
        };
        board(
            ui.painter(),
            Rect::from_center_size(r.left_center() + egui::vec2(7. + size.x / 2., 0.), size),
            stock,
        );
        size.x + 14.
    } else {
        ui.painter().rect_filled(
            Rect::from_center_size(r.left_center() + egui::vec2(24., 0.), Vec2::splat(22.)),
            5,
            color,
        );
        46.
    };
    let lines = if wood.is_some() { 34. } else { 17. };
    let rect = Rect::from_min_max(
        r.min + egui::vec2(offset, (r.height() - lines) * 0.5),
        r.max - egui::vec2(28., 0.),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                let name = RichText::new(name).color(ink);
                ui.add(
                    egui::Label::new(if wood.is_some() {
                        name.semibold()
                    } else {
                        name
                    })
                    .truncate()
                    .selectable(false),
                );
                if let Some(stock) = wood {
                    let label = format!("{} {}", stock.catalog_sizes(units), units.symbol());
                    ui.add(
                        egui::Label::new(RichText::new(label).size(11.5).weak())
                            .truncate()
                            .selectable(false),
                    );
                }
            });
        },
    );
}

/// An isometric swatch distinguishes boards from sheets without loading textures.
fn board(p: &egui::Painter, rect: Rect, stock: &Stock) {
    let panel = matches!(
        stock.wood_type,
        WoodType::Plywood
            | WoodType::Mdf
            | WoodType::Osb
            | WoodType::Hardboard
            | WoodType::Particleboard
            | WoodType::Veneer
    );
    let h = if panel {
        0.08
    } else {
        (0.17 + stock.thickness_mm / 380.).min(0.41)
    };
    let w = if panel {
        0.31
    } else {
        (0.11 + stock.width_mm / 1400.).min(0.29)
    } as f32;
    let point = |x: f32, y: f32, z: f32| {
        rect.min
            + rect.size()
                * egui::vec2(
                    0.05 + (0.90 - w) * x + w * y,
                    0.54 - 0.32 * x + 0.23 * y + (z - 0.5) * h as f32,
                )
    };
    let face = |a, b, c, d, color| {
        p.add(egui::Shape::convex_polygon(
            vec![a, b, c, d],
            color,
            Stroke::NONE,
        ))
    };
    let base = stock.color();
    let shade = |k| base.lerp_to_gamma(Color32::BLACK, k);
    face(
        point(0., 0., 0.),
        point(1., 0., 0.),
        point(1., 1., 0.),
        point(0., 1., 0.),
        base.lerp_to_gamma(Color32::WHITE, 0.16),
    );
    face(
        point(0., 1., 0.),
        point(1., 1., 0.),
        point(1., 1., 1.),
        point(0., 1., 1.),
        shade(0.08),
    );
    face(
        point(0., 0., 0.),
        point(0., 1., 0.),
        point(0., 1., 1.),
        point(0., 0., 1.),
        shade(0.27),
    );
    for t in [0.25, 0.5, 0.75] {
        p.line_segment([point(0.05, t, 0.), point(0.94, t, 0.)], (0.5, shade(0.05)));
        p.line_segment([point(0., 1., t), point(1., 1., t)], (0.5, shade(0.20)));
    }
}
