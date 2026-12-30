use super::*;
use crate::cutting_layout::Settings as LayoutSettings;
use crate::cutting_plan::{CuttingPlan, MaterialRequirement};
use crate::inspector_table::{Column, InspectorTable};
use benchup_core::{AreaUnit, FaceStyle, UnitSettings, MaterialId, StockMaterial, surface_treatment};
use std::collections::BTreeMap;
use stock_settings::{Settings as StockCatalog, WoodType};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Brush {
    pub project: MaterialId,
    pub material: MaterialId,
}

#[derive(Default)]
pub(super) struct Cache {
    key: Option<(u64, LayoutSettings)>,
    requirements: Vec<MaterialRequirement>,
    unassigned: usize,
    skipped: usize,
}

impl Cache {
    fn update(&mut self, model: &Model, revision: u64, layout: LayoutSettings) {
        let layout = LayoutSettings {
            show_joinery: false,
            ..layout
        };
        if self.key != Some((revision, layout)) {
            let (plan, unassigned) = CuttingPlan::project_materials(model, layout);
            self.requirements = plan.material_requirements(layout);
            self.unassigned = unassigned;
            self.skipped = plan.skipped;
            self.key = Some((revision, layout));
        }
    }
}

#[derive(Default)]
struct Usage {
    parts: usize,
    pieces: usize,
    excluded: usize,
    unpriced: usize,
    quantity: f64,
    cost: f64,
}

struct MaterialRow {
    color: Color32,
    grain: f32,
    kind: WoodType,
    variants: Vec<(MaterialId, [u64; 3])>,
    min_thickness: u64,
    max_thickness: u64,
    min_rate: f64,
    max_rate: f64,
    usage: Usage,
}

fn purchasing_unit(kind: WoodType, dimensions: [u64; 3], unit: AreaUnit) -> (f64, &'static str) {
    let [thickness, width, length] = dimensions.map(|value| value as f64 / 10_000.);
    let area = width * length;
    match kind {
        WoodType::SolidWood => (
            area * thickness / (0.3048 * 0.3048 * 0.0254),
            tr!("design.board_feet_unit"),
        ),
        WoodType::Plywood
        | WoodType::Mdf
        | WoodType::Particleboard
        | WoodType::Osb
        | WoodType::Hardboard
        | WoodType::Veneer => (area / unit.factor(), unit.symbol()),
        _ => (1., tr!("design.piece_unit")),
    }
}

fn material_rows(
    model: &Model,
    catalog: &StockCatalog,
    requirements: &[MaterialRequirement],
    area_unit: AreaUnit,
) -> BTreeMap<(String, WoodType), MaterialRow> {
    let mut rows = BTreeMap::new();
    let mut inputs: BTreeMap<_, _> = model
        .stock_materials
        .iter()
        .map(|(&id, material)| ((Some(id), material), None))
        .collect();
    for required in requirements {
        inputs.insert((required.material_id, &required.material), Some(required));
    }
    for ((id, material), requirement) in inputs {
        let stock = catalog.wood.iter().find(|stock| Some(stock.id) == id);
        let kind = stock.map_or(WoodType::default(), |stock| stock.wood_type);
        let thickness = material.dimensions[0];
        let row = rows
            .entry((material.name.clone(), kind))
            .or_insert_with(|| MaterialRow {
                color: catalog.wood_color(id, material),
                grain: kind.appearance().1,
                kind,
                variants: Vec::new(),
                min_thickness: thickness,
                max_thickness: thickness,
                min_rate: f64::INFINITY,
                max_rate: 0.,
                usage: Usage::default(),
            });
        if let Some(id) = id {
            row.variants.push((id, material.dimensions));
        }
        row.min_thickness = row.min_thickness.min(thickness);
        row.max_thickness = row.max_thickness.max(thickness);
        let (quantity, _) = purchasing_unit(kind, material.dimensions, area_unit);
        let price = catalog.wood_price(id, material);
        if let Some(price) = price.filter(|_| quantity > 0.) {
            let rate = price / quantity;
            row.min_rate = row.min_rate.min(rate);
            row.max_rate = row.max_rate.max(rate);
        }
        if let Some(required) = requirement {
            row.usage.parts += required.parts;
            row.usage.pieces += required.quantity;
            row.usage.excluded += required.excluded;
            row.usage.quantity += quantity * required.quantity as f64;
            if let Some(price) = price {
                row.usage.cost += price * required.quantity as f64;
            } else {
                row.usage.unpriced += required.quantity;
            }
        }
    }
    rows
}

fn money(catalog: &StockCatalog, amount: f64) -> String {
    let code = currency::code(&catalog.currency);
    let symbol = if code == "EUR" { "€" } else { code };
    format!("{symbol} {}", currency::format_value(code, amount))
}

fn material_amount(row: &MaterialRow, units: UnitSettings) -> String {
    if row.usage.parts == 0 {
        tr!("design.unused").into()
    } else {
        material_quantity(row, units)
    }
}

fn material_quantity(row: &MaterialRow, units: UnitSettings) -> String {
    if row.kind == WoodType::SolidWood {
        let (_, unit) = purchasing_unit(row.kind, [1; 3], units.area);
        format!("{:.2} {unit}", row.usage.quantity)
    } else if matches!(
        row.kind,
        WoodType::Plywood
            | WoodType::Mdf
            | WoodType::Particleboard
            | WoodType::Osb
            | WoodType::Hardboard
            | WoodType::Veneer
    ) {
        units.format_area(row.usage.quantity * units.area.factor())
    } else {
        tr!("common.pieces", count = row.usage.pieces)
    }
}

#[test]
fn sheet_purchases_convert_area_and_unit_price_together() {
    let dimensions = [180, 3048, 6096];
    let (quantity, unit) = purchasing_unit(WoodType::Plywood, dimensions, AreaUnit::SquareFeet);
    assert_eq!(unit, "ft²");
    assert!((quantity - 2.).abs() < 1e-12);
    assert!((20. / quantity - 10.).abs() < 1e-12);
    assert_eq!(
        purchasing_unit(WoodType::SolidWood, dimensions, AreaUnit::SquareFeet),
        purchasing_unit(WoodType::SolidWood, dimensions, AreaUnit::SquareMeters)
    );
}

fn stock_description(row: &MaterialRow, catalog: &StockCatalog, units: UnitSettings) -> String {
    let thickness = |value| units.format_workshop_length(value as f64 / 10_000.);
    let mut description = if row.min_thickness == row.max_thickness {
        thickness(row.min_thickness)
    } else {
        format!("{}–{}", thickness(row.min_thickness), thickness(row.max_thickness))
    };
    if row.min_rate.is_finite() {
        let (_, price_unit) = purchasing_unit(row.kind, [1; 3], units.area);
        let mut rate = money(catalog, row.min_rate);
        if currency::format_value(&catalog.currency, row.min_rate)
            != currency::format_value(&catalog.currency, row.max_rate)
        {
            rate.push_str(&format!(
                "–{}",
                currency::format_value(&catalog.currency, row.max_rate)
            ));
        }
        description.push_str(&format!(" · {rate}/{price_unit}"));
    }
    description
}

fn swatch(ui: &mut egui::Ui, color: Color32, grain: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 8, color);
    if grain > 0. {
        let line = Stroke::new(1., color.lerp_to_gamma(Color32::BLACK, grain * 0.14));
        for x in [8., 14., 20., 26., 32.] {
            painter.line_segment(
                [
                    rect.left_top() + egui::vec2(x, 3.),
                    rect.left_bottom() + egui::vec2(x - 5., -3.),
                ],
                line,
            );
        }
    }
    painter.rect_stroke(
        rect,
        8,
        Stroke::new(1., color.gamma_multiply(0.83)),
        egui::StrokeKind::Inside,
    );
}

fn missing_materials_warning(ui: &mut egui::Ui) -> egui::Response {
    crate::theme::warning_card(ui, tr!("design.materials_missing_from_settings"), |ui| {
        let label = tr!("design.add_materials_to_settings");
        let width = ui.available_width();
        let padding = ui.spacing().button_padding;
        let mut layout = egui::text::LayoutJob::simple(
            label.to_owned(),
            egui::TextStyle::Button.resolve(ui.style()),
            ui.visuals().text_color(),
            (width - 2. * padding.x).max(1.),
        );
        layout.halign = egui::Align::Center;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(layout));
        let height = galley.size().y + 2. * padding.y;
        let button = ui.add(egui::Button::new(()).min_size(egui::vec2(width, height)));
        button.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
        });
        ui.painter().galley(
            button.rect.center() - galley.rect.center().to_vec2(),
            galley,
            ui.visuals().text_color(),
        );
        button
    })
}

#[cfg(test)]
#[test]
fn project_materials_warning_button_fills_the_card_and_centers_wrapped_text() {
    use crate::test_ui::ContextExt as _;

    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx.set_theme(theme);
        let mut button = Rect::NOTHING;
        let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.set_width(120.);
            button = missing_materials_warning(ui).rect;
        });
        let (_, background) = crate::theme::warning_colors(theme == egui::Theme::Dark);
        let card = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.fill == background => Some(rect.rect),
                _ => None,
            })
            .expect("Warning card must be painted");
        assert!((button.left() - card.left() - 10.).abs() <= 1.);
        assert!((card.right() - button.right() - 10.).abs() <= 1.);

        let label = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.text() == tr!("design.add_materials_to_settings") =>
                {
                    Some(text)
                }
                _ => None,
            })
            .expect("The full button label must be painted");
        assert!(label.galley.rows.len() > 1);
        assert!(!label.galley.elided);
        let text_bounds = label.galley.rect.translate(label.pos.to_vec2());
        assert!(button.contains_rect(text_bounds));
        assert!((button.center() - text_bounds.center()).length() <= 1.);
        for row in &label.galley.rows {
            assert!((label.pos.x + row.rect().center().x - button.center().x).abs() <= 1.);
        }
    }
}

fn compact_label(ui: &mut egui::Ui, text: RichText) {
    ui.add(crate::natural_text::Label::new(text).truncate());
}

fn field(
    table: &mut InspectorTable<2>,
    ui: &mut egui::Ui,
    key: &'static str,
    label: &str,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let mut contents = Some(contents);
    table.row(ui, key, |column, ui| {
        if column == 0 {
            ui.text_label(
                RichText::new(label)
                    .size(text_size::BODY)
                    .color(PartsTextColors::for_ui(ui).muted),
            );
        } else {
            ui.spacing_mut().interact_size.y = 32.;
            contents.take().unwrap()(ui);
        }
    });
}

fn segments<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    choices: &[(T, String)],
    current: Option<T>,
) -> Option<T> {
    let mut picked = None;
    crate::theme::segment_group(ui, |ui| {
        let columns = choices.len().min(4);
        let spacing = ui.spacing().item_spacing.x;
        let available = ui.available_width();
        let width = ((available - spacing * (columns - 1) as f32) / columns as f32).floor();
        for (index, (value, name)) in choices.iter().enumerate() {
            let width = if index % columns == columns - 1 {
                available - (width + spacing) * (columns - 1) as f32
            } else {
                width
            };
            if ui
                .add_sized(
                    [width, 26.],
                    egui::Button::new(name)
                        .selected(current == Some(*value))
                        .wrap(),
                )
                .clicked()
            {
                picked = Some(*value);
            }
        }
    });
    picked
}

impl BenchUpApp {
    pub(super) fn active_material_brush(&self) -> Option<MaterialId> {
        let brush = self.material_brush?;
        (self.doc.display.face_style == FaceStyle::Materials
            && self.doc.project_id == Some(brush.project)
            && self.doc.model.stock_materials.contains_key(&brush.material))
        .then_some(brush.material)
    }

    pub(super) fn material_part_at(&mut self, ray: benchup_core::Ray) -> Option<u64> {
        self.prepare_picking();
        self.picking_cache
            .nearest(&self.face_cache, &self.entity_cache, ray, false)
            .and_then(|(face, _, _)| self.entity_cache.get(face).context)
            .filter(|id| self.doc.model.objects.contains_key(id))
    }

    fn material_brush_targets(
        &mut self,
        ray: benchup_core::Ray,
        identical: bool,
        ctx: &egui::Context,
    ) -> Option<Vec<u64>> {
        if !self.shared_edit_allowed(ctx) || self.history_preview.is_some() {
            return None;
        }
        let part = self.material_part_at(ray)?;
        if self.doc.model.selection_locked(&BTreeSet::from([part])) {
            self.say(ctx, tr!("app.locked"));
            return None;
        }
        let mut parts = vec![part];
        if identical {
            let revision = self.document_revision(ctx);
            parts.extend(self.identical_material_targets(revision, &[part]).into_keys());
        }
        Some(parts)
    }

    pub(super) fn paint_stock_material(
        &mut self,
        ray: benchup_core::Ray,
        identical: bool,
        ctx: &egui::Context,
    ) {
        let Some(material) = self.active_material_brush() else {
            self.say(ctx, tr!("design.choose_brush"));
            return;
        };
        if let Some(parts) = self.material_brush_targets(ray, identical, ctx) {
            self.assign_design_material(&parts, Some(material), ctx);
        }
    }

    pub(super) fn apply_grain_brush(
        &mut self,
        pos: Pos2,
        index: usize,
        identical: bool,
        ctx: &egui::Context,
    ) {
        let ray = self.doc.camera.ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
        if let Some(parts) = self.material_brush_targets(ray, identical, ctx) {
            self.apply_part_grain(&parts, index, ctx);
        }
    }

    pub(super) fn assign_design_material(
        &mut self,
        objects: &[u64],
        material: Option<MaterialId>,
        ctx: &egui::Context,
    ) {
        let before = self.doc.model.clone();
        if let Some(id) = material
            && let Some(stock) = self
                .general_settings
                .stock
                .wood
                .iter()
                .find(|stock| stock.id == id)
        {
            self.doc
                .model
                .stock_materials
                .insert(id, stock.definition());
        }
        for id in objects {
            let object = self.doc.model.objects.get_mut(id).unwrap();
            object.stock_material_id = material;
            object.stock_material = None;
        }
        if material.is_some() && self.doc.project_id.is_none() && self.doc.model != before {
            self.doc.project_id = Some(MaterialId::new_v4());
        }
        self.finish_edit(tr!("app.assign_stock_material"), before, ctx);
        ctx.request_repaint();
    }

    pub(super) fn project_materials_add_button(&mut self, ui: &mut egui::Ui) {
        use super::searchable_selector::{Choice, SearchableSelector};

        let choices: Vec<_> = self
            .general_settings
            .stock
            .wood
            .iter()
            .filter(|stock| !self.doc.model.stock_materials.contains_key(&stock.id))
            .map(|stock| Choice::new(Some(stock.id), tr!("stock_settings.mm", stock.name, stock.dimensions(self.doc.display.units))))
            .collect();
        let editable = !choices.is_empty()
            && self.shared_edit_allowed(ui.ctx())
            && self.history_preview.is_none();
        let mut material = None;
        ui.add_enabled_ui(editable, |ui| {
            SearchableSelector {
                id_salt: egui::IdSalt::new("add_project_material"),
                scroll_key: "materials/add_catalog",
                selected: egui::Atoms::new(tr!("design.add_material_to_project")),
                width: ui.available_width().min(231.),
                popup_width: 300.,
                hint: tr!("stock_settings.search_name_or_size"),
                empty_text: tr!("stock_settings.no_stock_materials_match_your_search"),
            }
            .show(ui, &mut material, &mut self.stock_material_filter, choices);
        });
        if let Some(id) = material {
            self.assign_design_material(&[], Some(id), ui.ctx());
            sidebar::set_section_open(ui.ctx(), "materials", true);
        }
    }

    pub(super) fn open_material_settings(&mut self, ctx: &egui::Context) {
        self.general_settings.section = settings::Section::StockPricing;
        self.general_settings.catalog.products_tab = false;
        sidebar::set_section_open(ctx, "settings/stock/wood", true);
        self.settings_open = true;
    }

    pub(super) fn materials_contents(&mut self, ui: &mut egui::Ui) {
        let catalog = &self.general_settings.stock.wood;
        let missing = self.doc.model.stock_materials.keys().any(|id| {
            !catalog.iter().any(|stock| stock.id == *id)
        });
        if missing {
            if missing_materials_warning(ui).clicked() {
                self.add_project_materials_to_settings();
            }
            ui.add_space(8.);
        }
        let rows = self.project_material_rows(ui.ctx());
        self.material_palette(ui, &rows);
    }

    pub(super) fn add_project_materials_to_settings(&mut self) {
        for (&id, material) in &self.doc.model.stock_materials {
            if self.general_settings.stock.wood.iter().any(|stock| stock.id == id) {
                continue;
            }
            let [thickness_mm, width_mm, length_mm] = material.dimensions.map(|value| value as f64 / 10.);
            self.general_settings.stock.wood.push(stock_settings::Stock {
                id,
                name: material.name.clone(),
                thickness_mm,
                width_mm,
                length_mm,
                ..Default::default()
            });
        }
    }

    fn project_material_rows(
        &mut self,
        ctx: &egui::Context,
    ) -> BTreeMap<(String, WoodType), MaterialRow> {
        let revision = self.document_revision(ctx);
        let layout = self.project.cutting_plan_layout;
        self.materials_cache
            .update(&self.doc.model, revision, layout);
        material_rows(
            &self.doc.model,
            &self.general_settings.stock,
            &self.materials_cache.requirements,
            self.doc.display.units.area,
        )
    }

    /// Project-only definitions stay available even if missing from Settings.
    pub(super) fn available_stock_materials(&self) -> BTreeMap<MaterialId, StockMaterial> {
        let mut definitions = self.doc.model.stock_materials.clone();
        for stock in &self.general_settings.stock.wood {
            definitions.entry(stock.id).or_insert_with(|| stock.definition());
        }
        definitions
    }

    fn material_replacement_menu(
        &self,
        ui: &mut egui::Ui,
        key: &(String, WoodType),
        material: &MaterialRow,
    ) -> Option<(Vec<u64>, MaterialId)> {
        Self::configure_entity_menu(ui);
        let model = &self.doc.model;
        let catalog = &self.general_settings.stock;
        let sources: BTreeSet<_> = material.variants.iter().map(|&(id, _)| id).collect();
        // Replace the assignments that own the material so nested parts keep inheriting it.
        let targets: BTreeSet<_> = model
            .objects
            .iter()
            .filter(|(_, object)| match object.stock_material_id {
                Some(id) => sources.contains(&id),
                None => {
                    key.1 == WoodType::default()
                        && object
                            .stock_material
                            .as_ref()
                            .is_some_and(|stock| stock.name == key.0)
                }
            })
            .map(|(&id, _)| id)
            .collect();
        let locked = model.selection_locked(&targets)
            || self
                .shared_lease()
                .is_some_and(|lease| !targets.is_subset(&model.expand_entities(&lease)));
        let definitions = self.available_stock_materials();
        let mut choices: Vec<_> = definitions
            .iter()
            .filter(|&(id, _)| !sources.contains(id))
            .map(|(&id, stock)| (selection_toolbar::material_label(stock, self.doc.display.units), id, stock))
            .collect();
        choices.sort_unstable_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));

        let label = tr!("design.replace_material_with");
        if targets.is_empty() || locked || choices.is_empty() {
            let button = Self::menu_item_button(ui, label, None)
                .right_text(crate::menu::submenu_arrow());
            let disabled = ui.add_enabled(false, button);
            if locked {
                disabled.on_disabled_hover_text(tr!("app.locked"));
            }
            return None;
        }

        let mut replacement = None;
        Self::menu_submenu(ui, label, None, |ui| {
            ui.set_min_width(230.);
            ui.set_max_width(360.);
            let key = "materials/replace_material";
            let max_height = (ui.ctx().content_rect().height() * 0.5).min(320.);
            let list = sidebar::restored_scroll_area(
                ui,
                key,
                egui::ScrollArea::vertical()
                    .id_salt(key)
                    .max_height(max_height),
            )
            .show(ui, |ui| {
                for (label, id, stock) in choices {
                    let swatch = stock_settings::wood_swatch(catalog.wood_color(Some(id), stock));
                    if ui
                        .add(egui::Button::new((swatch, label)).wrap())
                        .menu_activated()
                    {
                        replacement = Some(id);
                        ui.close();
                    }
                }
            });
            sidebar::remember_scroll(ui.ctx(), key, list.state.clamped_offset());
        });
        replacement.map(|id| (targets.into_iter().collect(), id))
    }

    fn material_palette(
        &mut self,
        ui: &mut egui::Ui,
        rows: &BTreeMap<(String, WoodType), MaterialRow>,
    ) {
        let colors = Palette::for_ui(ui);
        let secondary = PartsTextColors::for_ui(ui).muted;
        let active = (self.tool == Tool::Paint && self.paint_target == PaintTarget::Material)
            .then(|| self.active_material_brush())
            .flatten();
        let chosen = self.active_material_brush().or_else(|| {
            self.selected_part_id()
                .and_then(|id| inherited_material(&self.doc.model, id).0)
        });
        let editable = self.shared_edit_allowed(ui.ctx()) && self.history_preview.is_none();
        const CELL_PADDING: f32 = 7.;
        let text_width = |ui: &egui::Ui, text: String, font: FontId| {
            ui.painter()
                .layout_no_wrap(text, font, Color32::WHITE)
                .size()
                .x
        };
        // Counts stay whole in every language; long material names elide instead.
        let counts = rows
            .values()
            .map(|material| {
                let count = tr!("design.part_count", count = material.usage.parts);
                text_width(ui, count, semibold(text_size::BODY)).max(text_width(
                    ui,
                    material_amount(material, self.doc.display.units),
                    FontId::proportional(text_size::SECONDARY),
                ))
            })
            .fold(0., f32::max)
            .ceil()
            + 2. * CELL_PADDING;
        let mut table = InspectorTable::new(
            ui.available_width(),
            [
                Column::fixed(52.),
                Column::flex(1.),
                Column::fixed(counts.min(ui.available_width() * 0.4)),
            ],
        )
        .cell_padding(CELL_PADDING);
        if rows.is_empty() {
            ui.text_weak(tr!("design.no_project_materials"));
        }
        for (key, material) in rows {
            let (name, _) = key;
            let selected = material.variants.iter().any(|&(id, _)| Some(id) == active);
            let id = material
                .variants
                .iter()
                .find(|&&(id, _)| Some(id) == chosen)
                .or_else(|| material.variants.iter().min_by_key(|(_, size)| size[0]))
                .map(|&(id, _)| id);
            let background = ui.painter().add(egui::Shape::Noop);
            let row = table.row(ui, key, |column, ui| match column {
                0 => swatch(ui, material.color, material.grain),
                1 => {
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.horizontal(|ui| {
                        if selected {
                            // Reserve space for the badge so names can elide independently.
                            let badge = tr!("design.brush");
                            let text_width = ui
                                .painter()
                                .layout_no_wrap(
                                    badge.into(),
                                    FontId::proportional(text_size::TINY),
                                    colors.paper,
                                )
                                .size()
                                .x
                                + 11.;
                            let name_width =
                                (ui.available_width() - text_width - ui.spacing().item_spacing.x)
                                    .max(0.);
                            ui.allocate_ui_with_layout(
                                egui::vec2(name_width, 16.),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| compact_label(ui, RichText::new(name).size(text_size::BODY)),
                            );
                            egui::Frame::NONE
                                .fill(colors.accent)
                                .corner_radius(7)
                                .inner_margin(egui::Margin::symmetric(5, 0))
                                .show(ui, |ui| {
                                    ui.text_label(
                                        RichText::new(badge)
                                            .size(text_size::TINY)
                                            .color(colors.paper),
                                    );
                                });
                        } else {
                            compact_label(ui, RichText::new(name).size(text_size::BODY));
                        }
                    });
                    compact_label(
                        ui,
                        RichText::new(stock_description(material, &self.general_settings.stock, self.doc.display.units))
                            .size(text_size::SMALL)
                            .color(secondary),
                    );
                }
                _ => {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        compact_label(
                            ui,
                            RichText::new(tr!("design.part_count", count = material.usage.parts))
                                .semibold()
                                .size(text_size::BODY),
                        );
                        compact_label(
                            ui,
                            RichText::new(material_amount(material, self.doc.display.units))
                                .size(text_size::SECONDARY)
                                .color(secondary),
                        );
                    });
                }
            });
            let response = ui.interact(
                row,
                ui.make_persistent_id(("material_brush", key)),
                if editable {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::RadioButton,
                    editable && id.is_some(),
                    selected,
                    name,
                )
            });
            if selected || response.hovered() && editable && id.is_some() || response.has_focus() {
                ui.painter().set(
                    background,
                    egui::Shape::rect_filled(
                        row.expand2(egui::vec2(0., 3.)),
                        9,
                        if selected {
                            ControlPalette::for_ui(ui).selected
                        } else {
                            colors.hovered
                        },
                    ),
                );
            }
            if editable {
                let mut replacement = None;
                crate::menu::context(&response, |ui| {
                    replacement = self.material_replacement_menu(ui, key, material);
                });
                if let Some((targets, replacement)) = replacement {
                    self.assign_design_material(&targets, Some(replacement), ui.ctx());
                }
            }
            if let Some(id) = id
                && response.on_hover_text(tr!("design.use_as_brush")).clicked()
                && let Some(project) = self.doc.project_id
            {
                self.material_brush = Some(Brush {
                    project,
                    material: id,
                });
                self.activate_material_tool(if selected {
                    material_tools::MaterialTool::Select
                } else {
                    material_tools::MaterialTool::Assign
                });
            }
            ui.add_space(4.);
        }
    }

    pub(super) fn material_estimate_contents(&mut self, ui: &mut egui::Ui) {
        let rows = self.project_material_rows(ui.ctx());
        let catalog = &self.general_settings.stock;
        let colors = PartsTextColors::for_ui(ui);
        ui.text_label(
            RichText::new(tr!("design.including_waste"))
                .size(text_size::SMALL)
                .color(colors.muted),
        );
        let total: f64 = rows.values().map(|row| row.usage.cost).sum();
        if total > 0. {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.), Sense::hover());
            let painter = ui.painter().with_clip_rect(rect);
            let mut x = rect.left();
            for row in rows.values().filter(|row| row.usage.cost > 0.) {
                let width = rect.width() * (row.usage.cost / total) as f32;
                painter.rect_filled(
                    Rect::from_min_size(
                        egui::pos2(x, rect.top()),
                        egui::vec2(width, rect.height()),
                    ),
                    3,
                    row.color,
                );
                x += width;
            }
            ui.add_space(4.);
        }
        let mut table = InspectorTable::new(
            ui.available_width(),
            [Column::flex(0.52), Column::flex(0.48)],
        );
        for ((name, kind), row) in rows.iter().filter(|(_, row)| row.usage.parts > 0) {
            table.row(ui, ("material_cost", name, kind), |column, ui| {
                if column == 0 {
                    ui.horizontal(|ui| {
                        let (swatch, _) = ui.allocate_exact_size(Vec2::splat(8.), Sense::hover());
                        ui.painter().rect_filled(swatch, 2, row.color);
                        compact_label(ui, RichText::new(name).color(colors.muted));
                    });
                } else {
                    let cost = if row.usage.pieces == row.usage.unpriced && row.usage.unpriced > 0 {
                        tr!("time_estimates.unavailable").into()
                    } else {
                        money(catalog, row.usage.cost)
                    };
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        compact_label(
                            ui,
                            RichText::new(format!("{} · {cost}", material_quantity(row, self.doc.display.units)))
                                .semibold(),
                        );
                    });
                }
            });
        }
        ui.separator();
        table.row(ui, "material_cost_total", |column, ui| {
            if column == 0 {
                ui.text_label(RichText::new(tr!("design.estimated_cost")).color(colors.muted));
            } else {
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.text_strong(money(catalog, total));
                });
            }
        });
        let accent = Palette::for_ui(ui).accent;
        let unpriced = rows.values().map(|row| row.usage.unpriced).sum::<usize>();
        let excluded = rows.values().map(|row| row.usage.excluded).sum::<usize>();
        if self.materials_cache.unassigned > 0 {
            ui.text_label(
                RichText::new(tr!(
                    "design.unassigned_parts",
                    count = self.materials_cache.unassigned
                ))
                .size(text_size::SECONDARY)
                .color(accent),
            );
        }
        if self.materials_cache.skipped > 0 {
            ui.text_label(
                RichText::new(tr!(
                    "time_estimates.assigned_items_omitted",
                    count = self.materials_cache.skipped
                ))
                .size(text_size::SECONDARY)
                .color(accent),
            );
        }
        if excluded > 0 {
            ui.text_label(
                RichText::new(tr!(
                    "time_estimates.some_cuts_need_larger_stock_their_cost_is"
                ))
                .size(text_size::SECONDARY)
                .color(accent),
            );
        }
        if unpriced > 0 {
            ui.text_label(
                RichText::new(tr!(
                    "time_estimates.stock_pieces_without_price",
                    count = unpriced
                ))
                .size(text_size::SECONDARY)
                .color(accent),
            );
        }
    }
}

pub(super) fn inherited_material(model: &Model, id: u64) -> (Option<MaterialId>, Option<&StockMaterial>) {
    let object = &model.objects[&id];
    if object.stock_material_id.is_some() || object.stock_material.is_some() {
        return (
            object.stock_material_id,
            model.object_stock_material(object),
        );
    }
    let mut current = model.parent(id);
    while let Some(parent) = current {
        let object = &model.objects[&parent];
        if let Some(material) = model.object_stock_material(object) {
            return (object.stock_material_id, Some(material));
        }
        current = model.parent(parent);
    }
    (None, None)
}

pub(super) fn common<T: Copy + PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

fn grit_enabled(settings: &surface_treatment::Settings, grit: u32) -> bool {
    settings
        .sanding_grits
        .iter()
        .zip(&settings.sanding)
        .any(|(&value, step)| value == grit && step.enabled)
}

fn set_grit(settings: &mut surface_treatment::Settings, grit: u32, enabled: bool) {
    settings.sanitize();
    let mut found = false;
    for (&value, step) in settings.sanding_grits.iter().zip(&mut settings.sanding) {
        if value == grit {
            step.enabled = enabled;
            found = true;
        }
    }
    if enabled && !found {
        let index = settings
            .sanding_grits
            .iter()
            .position(|&value| value > grit)
            .unwrap_or(settings.sanding_grits.len());
        settings.sanding_grits.insert(index, grit);
        settings.sanding.insert(
            index,
            surface_treatment::Step {
                enabled,
                ..Default::default()
            },
        );
        settings.sanding_after_varnish.insert(index, false);
    }
}

pub(super) enum TreatmentEdit {
    Sand(u32, bool),
    Finish(Option<MaterialId>),
    Coats(u32),
}

impl BenchUpApp {
    pub(super) fn material_selection(&mut self, ui: &mut egui::Ui) {
        let objects: Vec<_> = self
            .selected
            .iter()
            .copied()
            .filter(|id| self.doc.model.objects.contains_key(id))
            .collect();
        if objects.is_empty() {
            ui.text_weak(tr!("design.select_parts_for_materials"));
            return;
        }
        let revision = self.document_revision(ui.ctx());
        let identical = self.identical_material_targets(revision, &objects);
        let model = &self.doc.model;
        let editable = self.selected_part_edit_allowed(ui.ctx())
            && objects.iter().all(|&id| !model.is_hidden(id));
        let sizes: Vec<_> = objects
            .iter()
            .map(|&id| self.outliner_cache.part_size(model, revision, id))
            .collect();
        let catalog = &self.general_settings.stock;
        let grain = common(objects.iter().zip(&sizes).map(|(&id, size)| {
            let size = (*size)?;
            let grain = std::iter::successors(Some(id), |id| model.parent(*id))
                .find_map(|id| model.objects[&id].world_grain_axis());
            grain.map_or(Some(0), |grain| {
                (0..2).find(|&index| grain.dot(size.basis.col(size.order[index])).abs() > 1. - 1e-8)
            })
        }))
        .flatten();

        let treatments: Vec<_> = objects
            .iter()
            .map(|id| {
                model.objects[id]
                    .surface_treatment_override()
                    .unwrap_or(&self.time_estimates)
            })
            .collect();
        let finish = common(treatments.iter().map(|settings| {
            settings
                .varnish
                .enabled
                .then_some(settings.varnish.product_id)
                .flatten()
        }));
        let coats = common(
            treatments
                .iter()
                .map(|settings| settings.varnish.enabled.then_some(settings.varnish.coats)),
        )
        .flatten();
        let mut grits = BTreeSet::from([80, 120, 150, 180, 240, 320]);
        for settings in &treatments {
            grits.extend(
                settings
                    .sanding_grits
                    .iter()
                    .zip(&settings.sanding)
                    .filter_map(|(&grit, step)| (step.enabled || grit != 220).then_some(grit)),
            );
        }
        let mut grain_edit = None;
        let mut clear_grain = false;
        let mut choose_grain = false;
        let mut treatment_edit = None;
        let mut apply_identical = false;
        ui.add_enabled_ui(editable, |ui| {
            ui.spacing_mut().item_spacing.y = 8.;
            let mut table = InspectorTable::new(
                ui.available_width(),
                [Column::flex(0.32), Column::flex(0.68)],
            );
            field(&mut table, ui, "grain", tr!("design.grain"), |ui| {
                ui.add_enabled_ui(sizes.iter().all(Option::is_some), |ui| {
                    grain_edit = segments(
                        ui,
                        &[
                            (0, tr!("design.grain_along_length").into()),
                            (1, tr!("design.grain_across").into()),
                        ],
                        grain,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    choose_grain = ui.button(tr!("grain_direction.set_direction")).clicked();
                    clear_grain = ui.button(tr!("grain_direction.clear")).clicked();
                });
            });
            field(
                &mut table,
                ui,
                "sanding",
                tr!("time_estimates.sanding"),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4., 4.);
                        ui.spacing_mut().interact_size.y = 26.;
                        for grit in grits {
                            let selected = treatments
                                .iter()
                                .all(|settings| grit_enabled(settings, grit));
                            let button = egui::Button::new(
                                RichText::new(grit.to_string()).size(text_size::SECONDARY),
                            )
                            .selected(selected)
                            .min_size(egui::vec2(if grit < 100 { 36. } else { 42. }, 26.));
                            let response = ui.add(button);
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::CheckBox,
                                    ui.is_enabled(),
                                    selected,
                                    grit.to_string(),
                                )
                            });
                            if response.clicked() {
                                treatment_edit = Some(TreatmentEdit::Sand(grit, !selected));
                            }
                        }
                    });
                },
            );
            field(&mut table, ui, "finish", tr!("design.finish"), |ui| {
                let mut product = finish.flatten();
                let key = "entity/treatment/quick_finish";
                if finish_settings::selector_with_label(
                    ui,
                    key,
                    &mut product,
                    &catalog.finishes,
                    self.finish_product_filters.entry(key.into()).or_default(),
                    finish.is_none().then(|| tr!("app.mixed")),
                )
                .changed()
                {
                    treatment_edit = Some(TreatmentEdit::Finish(product));
                }
            });
            field(&mut table, ui, "coats", tr!("time_estimates.coats"), |ui| {
                let mut choices = vec![(1, "1".into()), (2, "2".into()), (3, "3".into())];
                if let Some(coats) = coats.filter(|&coats| coats > 3) {
                    choices.push((coats, coats.to_string()));
                }
                if let Some(coats) = segments(ui, &choices, coats) {
                    treatment_edit = Some(TreatmentEdit::Coats(coats));
                }
            });
            let label = if identical.is_empty() {
                tr!("design.identical_included")
            } else {
                tr!("design.apply_to_identical")
            };
            let color = Palette::for_ui(ui).ink;
            let icon = egui::Atom::paint(Vec2::splat(14.), move |ui, args| {
                icons::sized_line_icon(ui.painter(), args.rect.center(), "copy", color, 14.);
            });
            apply_identical = ui
                .add_enabled(
                    !identical.is_empty(),
                    egui::Button::new((icon, label))
                        .wrap()
                        .corner_radius(8)
                        .min_size(egui::vec2(ui.available_width(), 32.)),
                )
                .clicked();
        });
        if let Some(index) = grain_edit {
            self.apply_part_grain(&objects, index, ui.ctx());
        }
        if clear_grain {
            self.edit_grain(objects.iter().copied().collect(), None, ui.ctx());
        } else if choose_grain {
            self.set_tool(Tool::GrainDirection);
        }
        if let Some(edit) = treatment_edit {
            self.apply_treatment_edit(&objects, edit, ui.ctx());
        }
        if apply_identical {
            self.apply_materials_to_identical(identical, ui.ctx());
        }
    }

    fn apply_part_grain(&mut self, objects: &[u64], index: usize, ctx: &egui::Context) {
        let revision = self.document_revision(ctx);
        let model = &self.doc.model;
        let mut definitions = BTreeSet::new();
        let mut edits = Vec::new();
        for &id in objects {
            let Some(size) = self.outliner_cache.part_size(model, revision, id) else {
                return;
            };
            if let ObjectKind::Component { definition } = model.objects[&id].kind
                && !definitions.insert(definition)
            {
                continue;
            }
            edits.push((id, size.basis.col(size.order[index])));
        }
        let before = self.doc.model.clone();
        for (id, axis) in edits {
            if let Err(message) = self.doc.model.set_grain_direction(id, Some(axis)) {
                self.doc.model = before;
                self.say(ctx, message);
                return;
            }
        }
        self.finish_edit(tr!("grain_direction.assign"), before, ctx);
    }

    pub(super) fn apply_treatment_edit(
        &mut self,
        objects: &[u64],
        edit: TreatmentEdit,
        ctx: &egui::Context,
    ) {
        let before = self.doc.model.clone();
        for id in objects {
            let object = self.doc.model.objects.get_mut(id).unwrap();
            let current = object.surface_treatment_override().unwrap_or(&self.time_estimates);
            let mut settings = current.clone();
            match edit {
                TreatmentEdit::Sand(grit, enabled) => set_grit(&mut settings, grit, enabled),
                TreatmentEdit::Finish(id) => {
                    settings.varnish.enabled = id.is_some();
                    settings.varnish.product_id = id;
                }
                TreatmentEdit::Coats(coats) => {
                    settings.varnish.enabled = true;
                    settings.varnish.coats = coats;
                }
            }
            if &settings != current {
                object.surface_treatment = settings;
                object.surface_treatment_customized = true;
            }
        }
        self.finish_edit(tr!("time_estimates.change_sanding_and_finishing"), before, ctx);
    }

    fn identical_material_targets(
        &mut self,
        revision: u64,
        selected: &[u64],
    ) -> BTreeMap<u64, u64> {
        let mut targets = BTreeMap::new();
        let model = &self.doc.model;
        for &source in selected {
            for &target in self.outliner_cache.identical_parts(model, revision, source) {
                if !selected.contains(&target)
                    && model.entity_in_context(target) == Some(target)
                    && !model.is_hidden(target)
                    && !model.selection_locked(&BTreeSet::from([target]))
                {
                    targets.entry(target).or_insert(source);
                }
            }
        }
        targets
    }

    fn apply_materials_to_identical(&mut self, targets: BTreeMap<u64, u64>, ctx: &egui::Context) {
        let before = self.doc.model.clone();
        for (&target, &source) in &targets {
            let origin = &before.objects[&source];
            let (material, legacy) = inherited_material(&before, source);
            let part = self.doc.model.objects.get_mut(&target).unwrap();
            part.stock_material_id = material;
            part.stock_material = if material.is_none() {
                legacy.cloned()
            } else {
                None
            };
            part.surface_treatment.clone_from(&origin.surface_treatment);
            part.surface_treatment_customized = origin.surface_treatment_customized;
            if let Some(axis) = origin.grain_axis() {
                let direction = part.transform.unwrap_or_default().linear() * axis;
                if let Err(message) = self.doc.model.set_grain_direction(target, Some(direction)) {
                    self.doc.model = before;
                    self.say(ctx, message);
                    return;
                }
            } else if let Err(message) = self.doc.model.set_grain_direction(target, None) {
                self.doc.model = before;
                self.say(ctx, message);
                return;
            }
        }
        self.finish_edit(tr!("design.apply_to_identical"), before, ctx);
        self.selected.extend(targets.into_keys());
        self.hover = None;
    }
}
