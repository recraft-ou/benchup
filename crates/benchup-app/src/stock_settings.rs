//! Reusable purchasing catalog. Geometry and project assignments remain in documents.
use super::settings_ui::fields;
use benchup_core::tr;
use super::*;
#[cfg(test)]
use crate::test_ui::ContextExt as _;
use benchup_core::LengthUnit;

/// Purchasing categories; existing stock remains unspecified until classified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub(super) enum WoodType {
    #[default]
    Unspecified,
    SolidWood,
    Plywood,
    Mdf,
    Particleboard,
    Osb,
    Hardboard,
    Veneer,
    Other,
    /// Japanese cedar, ringed like the Mokume dataset's sugi samples (see `species` below).
    Sugi,
    /// Japanese cypress, ringed like the Mokume dataset's hinoki samples.
    Hinoki,
    /// Scots pine, ringed like a CC0 scan of a Dalarna wall log (see `species` below).
    Pine,
    /// Norway spruce: knots measured on a CT-scanned log, colour and rings PROVISIONAL.
    Spruce,
    BlackWalnut,
    Cherry,
    Maple,
    /// White oak, measured on the Mokume dataset's nara (Quercus crispula).
    Oak,
    RedOak,
    Beech,
}

impl WoodType {
    pub(super) const ALL: [Self; 19] = [
        Self::Unspecified,
        Self::SolidWood,
        Self::Plywood,
        Self::Mdf,
        Self::Particleboard,
        Self::Osb,
        Self::Hardboard,
        Self::Veneer,
        Self::Other,
        Self::Sugi,
        Self::Hinoki,
        Self::Pine,
        Self::Spruce,
        Self::BlackWalnut,
        Self::Cherry,
        Self::Maple,
        Self::Oak,
        Self::RedOak,
        Self::Beech,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Unspecified => tr!("stock_settings.unspecified"),
            Self::SolidWood => tr!("stock_settings.solid_wood"),
            Self::Plywood => tr!("stock_settings.plywood"),
            Self::Mdf => "MDF",
            Self::Particleboard => tr!("stock_settings.particleboard"),
            Self::Osb => "OSB",
            Self::Hardboard => tr!("stock_settings.hardboard"),
            Self::Veneer => tr!("stock_settings.veneer"),
            Self::Other => tr!("stock_settings.other"),
            Self::Sugi => "Sugi (Japanese cedar)",
            Self::Hinoki => "Hinoki (Japanese cypress)",
            Self::Pine => "Scots pine",
            Self::Spruce => "Norway spruce",
            Self::BlackWalnut => "Black walnut",
            Self::Cherry => "Cherry",
            Self::Maple => "Maple",
            Self::Oak => "Oak",
            Self::RedOak => "Red oak",
            Self::Beech => "Beech",
        }
    }

    /// Which species ring model the wood shader uses: 0 is the generic procedural wood, the
    /// others are measured on Mokume dataset samples (the ids are fixed: they ride in the
    /// low nibble of the per-vertex finish byte `surface_appearance` packs, 15 is reserved).
    pub(super) fn species(self) -> u8 {
        match self {
            Self::Sugi => 1,
            Self::Hinoki => 2,
            Self::Pine => 3,
            Self::Spruce => 4,
            Self::BlackWalnut => 5,
            Self::Cherry => 6,
            Self::Maple => 7,
            Self::Oak => 8,
            Self::RedOak => 9,
            Self::Beech => 10,
            _ => 0,
        }
    }

    /// The wood type whose ring model has this shader id (`species` is the inverse).
    pub(super) fn from_species(id: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|wood| id != 0 && wood.species() == id)
    }

    /// The wood type of stock only the project knows, from the species its definition names (such
    /// as stock an agent created).
    pub(super) fn of_material(material: &benchup_core::StockMaterial) -> Self {
        material
            .species
            .as_deref()
            .and_then(benchup_core::wood_species::find)
            .and_then(|species| Self::from_species(species.shader_id))
            .unwrap_or_default()
    }

    pub(super) fn appearance(self) -> ([u8; 3], f32) {
        match self {
            Self::Plywood => ([211, 178, 126], 0.66),
            Self::Veneer => ([188, 140, 88], 0.77),
            Self::Mdf => ([172, 143, 103], 0.0),
            Self::Particleboard => ([181, 149, 111], 0.0),
            Self::Osb => ([198, 164, 115], 0.0),
            Self::Hardboard => ([139, 100, 68], 0.0),
            // Mean colour (sRGB) of the long faces of each species' Mokume samples; the shader
            // darkens end grain by the measured ratio.
            Self::Sugi => ([204, 162, 137], 0.84),
            Self::Hinoki => ([231, 194, 168], 0.84),
            Self::BlackWalnut => ([140, 116, 101], 0.84),
            Self::Cherry => ([194, 150, 122], 0.84),
            Self::Maple => ([218, 184, 161], 0.84),
            Self::Oak => ([177, 145, 117], 0.84),
            Self::RedOak => ([203, 163, 136], 0.84),
            Self::Beech => ([216, 182, 159], 0.84),
            // Pine: the log scan shows end grain, so its mean colour is lightened by the
            // measured softwoods' ratio of end to long faces. Spruce: a guess (pale, creamy).
            Self::Pine => ([225, 193, 147], 0.84),
            Self::Spruce => ([223, 204, 168], 0.84),
            _ => ([199, 156, 105], 0.84),
        }
    }
}

// Match the materials shipped with the starter projects, including older copies.
pub(super) fn default_wood_color(name: &str, kind: WoodType) -> [u8; 3] {
    match name {
        "White oak" => [207, 167, 113],
        "Black walnut" => [123, 83, 56],
        "Birch plywood" => [230, 211, 168],
        "Hard maple" => [229, 199, 149],
        "Western red cedar" => [191, 128, 80],
        "Dark-stained cedar" => [105, 66, 45],
        _ => kind.appearance().0,
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Stock {
    #[serde(default)]
    pub id: benchup_core::MaterialId,
    pub name: String,
    pub wood_type: WoodType,
    pub thickness_mm: f64,
    pub width_mm: f64,
    pub length_mm: f64,
    pub dimension_locks: DimensionLocks,
    pub price: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance_color: Option<[u8; 3]>,
}

impl Default for Stock {
    fn default() -> Self {
        Self {
            id: benchup_core::MaterialId::new_v4(),
            name: tr!("stock_settings.wood_stock").into(),
            wood_type: WoodType::default(),
            thickness_mm: 19.,
            width_mm: 89.,
            length_mm: 2440.,
            dimension_locks: DimensionLocks::default(),
            price: 0.,
            appearance_color: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct DimensionLocks {
    pub thickness: bool,
    pub width: bool,
    pub length: bool,
}

impl Default for DimensionLocks {
    fn default() -> Self {
        Self { thickness: true, width: false, length: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct DimensionLockOverrides {
    pub thickness: Option<bool>,
    pub width: Option<bool>,
    pub length: Option<bool>,
}

impl DimensionLockOverrides {
    pub fn resolve(self, defaults: DimensionLocks) -> DimensionLocks {
        DimensionLocks {
            thickness: self.thickness.unwrap_or(defaults.thickness),
            width: self.width.unwrap_or(defaults.width),
            length: self.length.unwrap_or(defaults.length),
        }
    }
}

pub(super) fn dimension_input(
    ui: &mut egui::Ui,
    dimension: &str,
    locked: bool,
    input: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> bool {
    settings_ui::input_with_action(ui, true, input, |ui| {
        let action = if locked {
            tr!("context_menu.unlock")
        } else {
            tr!("context_menu.lock")
        };
        let label = format!("{dimension} · {action}");
        let size = ui.spacing().interact_size.y;
        let response = ui.add_sized([size, size], egui::Button::new("").frame(false));
        let colors = Palette::for_ui(ui);
        let color = if response.hovered() || response.has_focus() {
            colors.accent
        } else if locked {
            colors.ink
        } else {
            colors.muted
        };
        icons::line_icon(
            ui.painter(),
            response.rect.center(),
            if locked { "lock" } else { "unlock" },
            color,
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), locked, &label)
        });
        response.on_hover_text(label)
    })
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Settings {
    pub currency: String,
    pub currency_filter: String,
    pub units: LengthUnit,
    pub wood: Vec<Stock>,
    pub wood_defaults_initialized: bool,
    pub projects: std::collections::BTreeMap<String, ProjectUsage>,
    pub finishes: Vec<finish_settings::Finish>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct ProjectUsage {
    pub project_id: Option<benchup_core::MaterialId>,
    pub name: String,
    pub path: Option<String>,
    pub materials: std::collections::BTreeMap<benchup_core::MaterialId, usize>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct CatalogView {
    pub products_tab: bool,
    pub search: [String; 2],
    pub selected: [Option<benchup_core::MaterialId>; 2],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            currency: currency::DEFAULT.into(),
            currency_filter: String::new(),
            units: LengthUnit::Millimeters,
            wood: Vec::new(),
            wood_defaults_initialized: false,
            projects: Default::default(),
            finishes: Vec::new(),
        }
    }
}

impl Settings {
    // Seed after restoring the language. An empty catalog can also be a saved user choice.
    pub(super) fn initialize_wood_stock(&mut self) {
        if self.wood_defaults_initialized {
            return;
        }
        self.wood_defaults_initialized = true;
        if !self.wood.is_empty() {
            return;
        }

        const INCH: f64 = 25.4;
        let board = |name: String, thickness: f64, width: f64| Stock {
            name,
            wood_type: WoodType::SolidWood,
            thickness_mm: thickness * INCH,
            width_mm: width * INCH,
            length_mm: 96. * INCH,
            ..Stock::default()
        };
        // Nominal labels, dressed cross-sections in inches.
        for (nominal, size, thickness, width) in [
            (4, 4, 3.5, 3.5),
            (2, 4, 1.5, 3.5),
            (2, 6, 1.5, 5.5),
            (2, 10, 1.5, 9.25),
        ] {
            self.wood.push(Stock {
                dimension_locks: DimensionLocks { width: true, ..Default::default() },
                ..board(format!("{nominal}×{size}"), thickness, width)
            });
        }
        self.wood.push(Stock {
            wood_type: WoodType::Plywood,
            ..board(tr!("stock_settings.plywood").into(), 0.75, 48.)
        });
        for (name, source) in [
            (tr!("stock_settings.pine"), "Pine"),
            (tr!("stock_settings.white_oak"), "White oak"),
            (tr!("stock_settings.hard_maple"), "Hard maple"),
            (tr!("stock_settings.black_walnut"), "Black walnut"),
            (tr!("stock_settings.western_red_cedar"), "Western red cedar"),
        ] {
            self.wood.push(Stock {
                appearance_color: Some(default_wood_color(source, WoodType::SolidWood)),
                ..board(name.into(), 0.75, 5.5)
            });
        }
    }

    pub(super) fn wood_definitions(
        &self,
    ) -> std::collections::BTreeMap<benchup_core::MaterialId, benchup_core::StockMaterial> {
        self.wood.iter().map(|stock| (stock.id, stock.definition())).collect()
    }

    /// The wood type of project stock: the one set in Settings, else the species it names.
    pub(super) fn wood_kind(&self, id: Option<benchup_core::MaterialId>, material: &benchup_core::StockMaterial) -> WoodType {
        self.wood
            .iter()
            .find(|stock| Some(stock.id) == id)
            .map_or_else(|| WoodType::of_material(material), |stock| stock.wood_type)
    }

    pub(super) fn wood_color(
        &self,
        id: Option<benchup_core::MaterialId>,
        material: &benchup_core::StockMaterial,
    ) -> Color32 {
        let stock = self
            .wood
            .iter()
            .find(|stock| id.map_or_else(|| stock.definition() == *material, |id| stock.id == id));
        stock.map_or_else(
            || {
                let [r, g, b] = default_wood_color(&material.name, WoodType::of_material(material));
                Color32::from_rgb(r, g, b)
            },
            Stock::color,
        )
    }

    /// Unit price of the catalog stock behind a cut material, when its size still matches.
    pub(super) fn wood_price(
        &self,
        material_id: Option<benchup_core::MaterialId>,
        material: &benchup_core::StockMaterial,
    ) -> Option<f64> {
        material_id
            .and_then(|id| self.wood.iter().find(|stock| stock.id == id))
            .filter(|stock| stock.definition().dimensions == material.dimensions)
            .map(|stock| stock.price)
    }

    pub(super) fn normalize(&mut self) {
        currency::normalize(&mut self.currency);
        let mut used = BTreeSet::new();
        for stock in &mut self.wood {
            if stock.id.is_nil() || !used.insert(stock.id) {
                stock.id = benchup_core::MaterialId::new_v4();
                used.insert(stock.id);
            }
            for dimension in [
                &mut stock.thickness_mm,
                &mut stock.width_mm,
                &mut stock.length_mm,
            ] {
                *dimension = if dimension.is_finite() {
                    dimension.clamp(0.01, 1_000_000.)
                } else {
                    1.
                };
            }
            stock.price = if stock.price.is_finite() {
                stock.price.clamp(0., 1e9)
            } else {
                0.
            };
        }
        finish_settings::normalize(&mut self.finishes);
    }

    pub(super) fn options(&mut self, ui: &mut egui::Ui, products: bool) {
        ui.text_weak(
            RichText::new(tr!("stock_settings.currency"))
                .size(13.)
                .semibold(),
        );
        currency::selector_with_width(ui, &mut self.currency, &mut self.currency_filter, 100.)
            .on_hover_text(tr!(
                "stock_settings.used_for_all_prices_and_cost_estimates_in"
            ));
        if !products {
            ui.text_weak(
                RichText::new(tr!("stock_settings.sizing_units"))
                    .size(13.)
                    .semibold(),
            );
            crate::theme::select_box("stock_sizing_units")
                .width(110.)
                .selected_text(self.units.symbol())
                .show_ui(ui, |ui| {
                    for &unit in LengthUnit::ALL {
                        ui.selectable_value(&mut self.units, unit, unit.label());
                    }
                });
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        type_filters: &mut std::collections::BTreeMap<String, String>,
        view: &mut CatalogView,
    ) -> Option<benchup_core::MaterialId> {
        let products = view.products_tab;
        let index = usize::from(products);
        let query = &mut view.search[index];
        let selected = &mut view.selected[index];
        let mut requested_removal = None;
        let key = if products {
            "settings/stock/finishes/table"
        } else {
            "settings/stock/wood/table"
        };
        let width = ui.available_width();
        let stacked = width < 580.;
        let layout = if stacked {
            egui::Layout::top_down(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Min)
        };
        let list_width = if stacked { width } else { width * 0.323 };
        let list_height = if stacked { 138. } else { 254. };
        ui.with_layout(layout, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(list_width, list_height + 108.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let palette = Palette::for_ui(ui);
                    egui::Frame::new()
                        .inner_margin(11)
                        .fill(palette.canvas)
                        .stroke((1., palette.border))
                        .corner_radius(8)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 8.;
                            let hint = if products {
                                tr!("finish_settings.search_name_or_type")
                            } else {
                                tr!("stock_settings.search_name_or_size")
                            };
                            ui.add(
                                egui::TextEdit::singleline(query)
                                    .desired_width(ui.available_width())
                                    .hint_text(hint),
                            );
                            let filter = query.trim().to_lowercase();
                            let mut first = None;
                            let mut matched = false;
                            let scroll = sidebar::restored_scroll_area(
                                ui,
                                key,
                                egui::ScrollArea::vertical()
                                    .id_salt(key)
                                    .max_height(list_height)
                                    .auto_shrink([false, false]),
                            );
                            let output = scroll.show(ui, |ui| {
                                let mut item = |id, name: &str, details: String, color: Color32| {
                                    if !filter.is_empty()
                                        && !format!("{name} {details}")
                                            .to_lowercase()
                                            .contains(&filter)
                                    {
                                        return;
                                    }
                                    first.get_or_insert(id);
                                    let active = Some(id) == *selected;
                                    matched |= active;
                                    ui.push_id(id, |ui| {
                                        let (r, response) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 40.),
                                            Sense::click(),
                                        );
                                        if active || response.hovered() || response.has_focus() {
                                            ui.painter().rect(
                                                r,
                                                7,
                                                palette.surface,
                                                (1., palette.border),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                        let ink = if active { palette.accent } else { palette.ink };
                                        ui.painter().rect_filled(
                                            Rect::from_center_size(
                                                r.left_center() + egui::vec2(24., 0.),
                                                Vec2::splat(22.),
                                            ),
                                            5,
                                            color,
                                        );
                                        let rect = r.shrink2(egui::vec2(0., 4.));
                                        ui.scope_builder(
                                            egui::UiBuilder::new()
                                                .max_rect(Rect::from_min_max(
                                                    rect.min + egui::vec2(46., 0.),
                                                    rect.max - egui::vec2(31., 0.),
                                                ))
                                                .layout(egui::Layout::left_to_right(
                                                    egui::Align::Center,
                                                )),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(name).color(ink),
                                                    )
                                                    .truncate()
                                                    .selectable(false),
                                                );
                                            },
                                        );
                                        if active {
                                            let c = r.right_center() - egui::vec2(18., 0.);
                                            ui.painter().add(egui::Shape::line(
                                                vec![
                                                    c + egui::vec2(-2., -4.),
                                                    c + egui::vec2(2., 0.),
                                                    c + egui::vec2(-2., 4.),
                                                ],
                                                (1.5, ink),
                                            ));
                                        }
                                        response.widget_info(|| {
                                            egui::WidgetInfo::selected(
                                                egui::Role::Button,
                                                ui.is_enabled(),
                                                active,
                                                name,
                                            )
                                        });
                                        if response.on_hover_text(details).clicked() {
                                            *selected = Some(id);
                                            matched = true;
                                        }
                                    });
                                };
                                if products {
                                    for product in &self.finishes {
                                        let [r, g, b] = product
                                            .appearance
                                            .tint
                                            .or(product.visual_preset().0)
                                            .unwrap_or([218, 205, 180]);
                                        item(
                                            product.id,
                                            &product.name,
                                            product.finish_type.label().to_owned(),
                                            Color32::from_rgb(r, g, b),
                                        );
                                    }
                                } else {
                                    for stock in &self.wood {
                                        item(
                                            stock.id,
                                            &stock.name,
                                            stock.dimension_label(),
                                            stock.color(),
                                        );
                                    }
                                }
                            });
                            sidebar::remember_scroll(ui.ctx(), key, output.state.clamped_offset());
                            if !matched {
                                *selected = first;
                            }
                            let add = if products {
                                tr!("finish_settings.add_finishing_product")
                            } else {
                                tr!("stock_settings.add_wood_stock")
                            };
                            if ui
                                .add_sized([ui.available_width(), 34.], egui::Button::new(add))
                                .clicked()
                            {
                                query.clear();
                                if products {
                                    let entry = finish_settings::Finish::default();
                                    *selected = Some(entry.id);
                                    self.finishes.push(entry);
                                } else {
                                    let entry = Stock::default();
                                    *selected = Some(entry.id);
                                    self.wood.push(entry);
                                }
                            }
                        });
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 362.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    settings_ui::panel(ui, egui::Margin::symmetric(19, 12), |ui| {
                        ui.set_min_height(336.);
                        ui.spacing_mut().item_spacing.y = 13.;
                        let Some(id) = *selected else {
                            ui.text_weak(match (products, query.is_empty()) {
                                (true, true) => tr!(
                                    "finish_settings.no_finishing_products_yet_add_a_product_to"
                                ),
                                (true, false) => {
                                    tr!("finish_settings.no_products_match_your_search")
                                }
                                (false, true) => {
                                    tr!("stock_settings.no_wood_stock_yet_add_a_board_or")
                                }
                                (false, false) => {
                                    tr!("stock_settings.no_stock_materials_match_your_search")
                                }
                            });
                            return;
                        };
                        ui.push_id(id, |ui| {
                            if products {
                                if let Some(finish) = self.finishes.iter_mut().find(|f| f.id == id)
                                {
                                    if finish_settings::edit(ui, finish, &self.currency) {
                                        self.finishes.retain(|f| f.id != id);
                                        *selected = None;
                                    }
                                }
                                return;
                            }
                            let Some(stock) = self.wood.iter_mut().find(|s| s.id == id) else {
                                return;
                            };
                            ui.horizontal(|ui| {
                                settings_ui::heading(ui, tr!("settings.stock_details"));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if settings_ui::remove(ui)
                                            .on_hover_text(tr!("stock_settings.remove", stock.name))
                                            .clicked()
                                        {
                                            requested_removal = Some(id);
                                        }
                                    },
                                );
                            });
                            let mut edit = |column, ui: &mut egui::Ui| {
                                let factor = self.units.factor() * 1000.;
                                match column {
                                    0 => {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut stock.name)
                                                .hint_text(tr!("stock_settings.e_g_pine_2_4"))
                                                .char_limit(120),
                                        );
                                    }
                                    1 => {
                                        use super::searchable_selector::{
                                            Choice, SearchableSelector,
                                        };
                                        let key = format!("settings/stock/wood/{}/type", stock.id);
                                        SearchableSelector {
                                            id_salt: egui::IdSalt::new((&key, "selector")),
                                            scroll_key: &format!("{key}/results"),
                                            selected: egui::Atoms::new(stock.wood_type.label()),
                                            width: ui.available_width(),
                                            popup_width: 240.,
                                            hint: tr!("stock_settings.search_wood_types"),
                                            empty_text: tr!(
                                                "stock_settings.no_wood_types_match_your_search"
                                            ),
                                        }
                                        .show(
                                            ui,
                                            &mut stock.wood_type,
                                            type_filters.entry(key.clone()).or_default(),
                                            WoodType::ALL
                                                .into_iter()
                                                .map(|kind| Choice::new(kind, kind.label()))
                                                .collect(),
                                        );
                                    }
                                    2..=4 => {
                                        let (dimension, locked, label) = match column {
                                            2 => (
                                                &mut stock.thickness_mm,
                                                &mut stock.dimension_locks.thickness,
                                                tr!("stock_settings.thickness"),
                                            ),
                                            3 => (
                                                &mut stock.width_mm,
                                                &mut stock.dimension_locks.width,
                                                tr!("stock_settings.width"),
                                            ),
                                            _ => (
                                                &mut stock.length_mm,
                                                &mut stock.dimension_locks.length,
                                                tr!("stock_settings.length"),
                                            ),
                                        };
                                        let mut value = *dimension / factor;
                                        if dimension_input(ui, label, *locked, |ui| {
                                            let unit = self.units.symbol();
                                            let display = format!("{value} {unit}");
                                            let mut drag = egui::DragValue::new(&mut value)
                                                .range((0.01 / factor)..=(1_000_000. / factor))
                                                .speed(1. / factor)
                                                .max_decimals(4);
                                            // The sizing unit is also shown above the form.
                                            if ui.available_width() >= 82. {
                                                drag = drag.suffix(format!(" {unit}"));
                                            }
                                            let response = ui.add(drag).on_hover_text(display);
                                            if response.changed() {
                                                *dimension = value * factor;
                                            }
                                            response
                                        }) {
                                            *locked = !*locked;
                                        }
                                    }
                                    5 => {
                                        ui.add(currency::price_input(
                                            &self.currency,
                                            &mut stock.price,
                                        ))
                                        .on_hover_text(
                                            tr!("stock_settings.per_piece", self.currency),
                                        );
                                    }
                                    6 => {
                                        let fallback =
                                            default_wood_color(&stock.name, stock.wood_type);
                                        finish_settings::tint_input(
                                            ui,
                                            &mut stock.appearance_color,
                                            Some(fallback),
                                        )
                                    }
                                    _ => unreachable!(),
                                }
                            };
                            ui.add_space(5.);
                            fields(
                                ui,
                                "identity",
                                [tr!("stock_settings.stock"), tr!("stock_settings.type")],
                                &mut edit,
                            );
                            ui.add_space(5.);
                            fields(
                                ui,
                                "sizes",
                                [
                                    tr!("stock_settings.thickness"),
                                    tr!("stock_settings.width"),
                                    tr!("stock_settings.length"),
                                ],
                                |i, ui| edit(i + 2, ui),
                            );
                            ui.add_space(5.);
                            fields(
                                ui,
                                "cost",
                                [
                                    tr!("stock_settings.price_piece"),
                                    tr!("finish_settings.appearance_color"),
                                ],
                                |i, ui| edit(i + 5, ui),
                            );
                            ui.text_weak(tr!(
                                "stock_settings.sizes_in_prices_in_per_piece",
                                self.units.symbol(),
                                self.currency
                            ));
                        });
                    });
                },
            );
        });
        requested_removal
    }
}

impl Stock {
    /// What a stock picker lists: the name, the wood type or species when there is one, and the
    /// sizes ("Wood stock · Sugi (Japanese cedar) (19 × 89 × 2440 mm)").
    pub(super) fn dimension_label(&self) -> String {
        // Round only the displayed millimetres, including for previously saved stock.
        let [thickness, width, length] = [self.thickness_mm, self.width_mm, self.length_mm]
            .map(|mm| (mm * 100.).round() / 100.);
        tr!("stock_settings.mm", typed_name(&self.name, self.wood_type), thickness, width, length)
    }

    pub(super) fn rgb(&self) -> [u8; 3] {
        self.appearance_color
            .unwrap_or_else(|| default_wood_color(&self.name, self.wood_type))
    }

    pub(super) fn color(&self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgb(r, g, b)
    }

    pub(super) fn definition(&self) -> benchup_core::StockMaterial {
        benchup_core::StockMaterial {
            name: self.name.clone(),
            dimensions: [self.thickness_mm, self.width_mm, self.length_mm]
                .map(crate::cutting_layout::tenths),
            species: None,
        }
    }
}

// Hovering UI controls must not rebuild catalogs or project usage records.
// Track only assignments and catalog data; camera and geometry edits are irrelevant.
#[derive(Clone, Default)]
struct StockSyncCache {
    input: Option<StockSyncInput>,
    #[cfg(test)]
    refreshes: usize,
}

#[derive(Clone)]
struct StockSyncInput {
    settings: Settings,
    assignments: Vec<(
        u64,
        Option<benchup_core::MaterialId>,
        Option<benchup_core::StockMaterial>,
    )>,
    definitions: std::collections::BTreeMap<benchup_core::MaterialId, benchup_core::StockMaterial>,
    project_id: Option<benchup_core::MaterialId>,
    name: String,
    path: Option<std::path::PathBuf>,
}

impl StockSyncInput {
    fn matches(&self, app: &BenchUpApp) -> bool {
        self.settings == app.general_settings.stock
            && self.definitions == app.doc.model.stock_materials
            && self.project_id == app.doc.project_id
            && self.name == app.doc.name
            && self.path == app.project.path
            && self.assignments.len() == app.doc.model.objects.len()
            && self.assignments.iter().zip(&app.doc.model.objects).all(
                |((id, material, legacy), (key, object))| {
                    id == key
                        && *material == object.stock_material_id
                        && *legacy == object.stock_material
                },
            )
    }

    fn capture(app: &BenchUpApp) -> Self {
        Self {
            settings: app.general_settings.stock.clone(),
            assignments: app
                .doc
                .model
                .objects
                .iter()
                .map(|(&id, object)| (id, object.stock_material_id, object.stock_material.clone()))
                .collect(),
            definitions: app.doc.model.stock_materials.clone(),
            project_id: app.doc.project_id,
            name: app.doc.name.clone(),
            path: app.project.path.clone(),
        }
    }
}

impl BenchUpApp {
    pub(super) fn sync_stock_materials(&mut self, ctx: &egui::Context) {
        let cache_id = egui::Id::unique("stock_sync_cache");
        if ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<StockSyncCache>(cache_id)
                .input
                .as_ref()
                .is_some_and(|input| input.matches(self))
        }) {
            return;
        }
        self.general_settings.stock.normalize();
        let catalog = self.general_settings.stock.wood_definitions();
        let mut document_changed = self.doc.model.sync_stock_materials(&catalog);
        self.doc.history.sync_stock_materials(&catalog);
        let mut materials = std::collections::BTreeMap::new();
        for object in self.doc.model.objects.values() {
            if let Some(id) = object.stock_material_id {
                *materials.entry(id).or_insert(0) += 1;
            }
        }
        if (!materials.is_empty() || !self.doc.model.stock_materials.is_empty())
            && self.doc.project_id.is_none()
        {
            self.doc.project_id = Some(benchup_core::MaterialId::new_v4());
            document_changed = true;
        }
        if let Some(id) = self.doc.project_id {
            let path = self
                .project
                .path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned());
            // Save As keeps the old file's last-known associations. Only retire
            // the temporary record for a project that has just gained a path.
            if path.is_some() {
                self.general_settings
                    .stock
                    .projects
                    .retain(|_, usage| usage.project_id != Some(id) || usage.path.is_some());
            }
            let key = self.material_usage_key().unwrap();
            self.general_settings.stock.projects.insert(
                key,
                ProjectUsage {
                    project_id: Some(id),
                    name: self.doc.name.clone(),
                    path,
                    materials,
                },
            );
        }
        if document_changed {
            self.changed(ctx);
        }
        let input = StockSyncInput::capture(self);
        ctx.data_mut(|data| {
            let cache = data.get_temp_mut_or_default::<StockSyncCache>(cache_id);
            cache.input = Some(input);
            #[cfg(test)]
            {
                cache.refreshes += 1;
            }
        });
    }

    fn material_usage_key(&self) -> Option<String> {
        self.doc.project_id.map(|id| {
            format!("{id}/{}",
                self.project
                    .path
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_else(|| self.doc.name.clone()),
            )
        })
    }

    pub(super) fn material_removal_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.material_removal else {
            return;
        };
        let Some(stock) = self
            .general_settings
            .stock
            .wood
            .iter()
            .find(|stock| stock.id == id)
        else {
            self.material_removal = None;
            return;
        };
        let name = stock.name.clone();
        let current_key = self.material_usage_key();
        let mut remove = false;
        let mut cancel = false;
        let response = Modal::new("remove_stock_material", 520.).show(ctx, |modal| {
            modal.header(|ui| { ui.text_heading(tr!("stock_settings.remove_material")); });
            modal.body(|ui| {
                ui.text_label(tr!("stock_settings.remove_from_settings_material", name = name));
                ui.text_label(tr!("stock_settings.this_material_may_be_associated_with_objects_in"));
                ui.add_space(8.);
                ui.text_strong(tr!("stock_settings.known_project_associations_on_this_device"));
                let mut found = false;
                for (project_key, usage) in &self.general_settings.stock.projects {
                    if let Some(count) = usage.materials.get(&id).filter(|count| **count > 0) {
                        found = true;
                        let current = if Some(project_key) == current_key.as_ref() { tr!("stock_settings.current_project") } else { "" };
                        let label = tr!(
                            "stock_settings.assigned_objects",
                            count = *count,
                            project = usage.name,
                            current = current,
                        );
                        let response = ui.text_label(label);
                        if let Some(path) = &usage.path { response.on_hover_text(path); }
                    }
                }
                if !found { ui.text_weak(tr!("stock_settings.no_known_project_associations")); }
                ui.text_weak(tr!("stock_settings.usage_is_based_on_projects_opened_on_this"));
                ui.add_space(8.);
                ui.text_label(tr!("stock_settings.existing_projects_keep_their_material_definitions_and_assignments"));
            });
            modal.footer(|ui| {
                if ui.button(tr!("common.cancel")).clicked() { cancel = true; }
                if primary_button(ui, tr!("stock_settings.remove_material_2"), true).clicked() { remove = true; }
            });
        });
        if remove {
            self.general_settings
                .stock
                .wood
                .retain(|stock| stock.id != id);
            self.sketch_stock_lock_overrides.remove(&id);
        }
        if remove || cancel || response.should_close() {
            self.material_removal = None;
        }
    }
}

/// A stock name with its wood type, unless the name already says it.
pub(super) fn typed_name(name: &str, kind: WoodType) -> String {
    if matches!(kind, WoodType::Unspecified | WoodType::Other) || name.to_lowercase().contains(&kind.label().to_lowercase()) {
        return name.to_owned();
    }
    format!("{name} · {}", kind.label())
}

pub(super) fn wood_swatch(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(Vec2::splat(14.), move |ui, args| {
        ui.painter().rect_filled(args.rect, 4, color);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wood_stock_labels_round_to_hundredths_without_trailing_zeroes() {
        let stock = Stock {
            name: "4×4".into(),
            thickness_mm: 3.5 * 25.4,
            width_mm: 3.5 * 25.4,
            length_mm: 96. * 25.4,
            ..Stock::default()
        };
        assert_eq!(stock.dimension_label(), tr!("stock_settings.mm", "4×4", "88.9", "88.9", "2438.4"));
        let custom = Stock {
            thickness_mm: 19.05,
            width_mm: 234.948,
            length_mm: 2400.,
            ..stock
        };
        assert_eq!(custom.dimension_label(), tr!("stock_settings.mm", "4×4", "19.05", "234.95", "2400"));
        assert_eq!(custom.width_mm, 234.948);
    }

    #[test]
    fn wood_stock_defaults_use_dressed_sizes_and_cuttable_lengths() {
        let mut settings = Settings::default();
        settings.initialize_wood_stock();
        assert_eq!(settings.wood.len(), 10);
        assert_eq!(settings.wood_definitions().len(), 10);
        let sizes = [(88.9, 88.9), (38.1, 88.9), (38.1, 139.7), (38.1, 234.95), (19.05, 1219.2)];
        for (i, stock) in settings.wood.iter().enumerate() {
            let (thickness, width) = sizes.get(i).copied().unwrap_or((19.05, 139.7));
            assert!((stock.thickness_mm - thickness).abs() < 0.001);
            assert!((stock.width_mm - width).abs() < 0.001);
            assert!((stock.length_mm - 2438.4).abs() < 0.001);
            assert_eq!(stock.dimension_locks, DimensionLocks {
                thickness: true, width: i < 4, length: false,
            });
            assert_eq!(stock.wood_type, if i == 4 { WoodType::Plywood } else { WoodType::SolidWood });
        }
    }

    #[test]
    fn wood_stock_preserves_existing_catalog() {
        let mut settings = Settings::default();
        let custom = Stock::default();
        settings.wood.push(custom.clone());
        settings.initialize_wood_stock();
        assert_eq!(settings.wood, [custom]);
    }

    #[test]
    fn legacy_stock_defaults_to_unspecified_and_all_types_round_trip() {
        let old: Stock = serde_json::from_str(r#"{"name":"Oak","price":12.5}"#).unwrap();
        assert_eq!(old.dimension_locks, DimensionLocks {
            thickness: true,
            width: false,
            length: false,
        });
        assert_eq!(old.wood_type, WoodType::Unspecified);
        assert_eq!(old.name, "Oak");
        for wood_type in WoodType::ALL {
            let stock = Stock {
                wood_type,
                ..old.clone()
            };
            let saved = serde_json::to_string(&stock).unwrap();
            assert_eq!(serde_json::from_str::<Stock>(&saved).unwrap(), stock);
        }
    }

    #[test]
    fn picker_labels_name_the_species_and_the_sizes() {
        let sugi = Stock {
            name: "Wood stock".into(),
            wood_type: WoodType::Sugi,
            thickness_mm: 105.,
            width_mm: 105.,
            length_mm: 3000.,
            ..Default::default()
        };
        assert_eq!(sugi.dimension_label(), "Wood stock · Sugi (Japanese cedar) (105 × 105 × 3000 mm)");
        for wood_type in [WoodType::Unspecified, WoodType::Other] {
            assert_eq!(Stock { wood_type, ..sugi.clone() }.dimension_label(), "Wood stock (105 × 105 × 3000 mm)");
        }
    }

    #[test]
    fn species_ids_are_unique_stable_and_below_the_sentinel_value() {
        // The id rides in the low nibble of a shader byte whose full values mean "glue" and
        // "guide": 15 is reserved, and saved projects only keep the wood type, not the id.
        assert_eq!(
            [
                WoodType::Sugi,
                WoodType::Hinoki,
                WoodType::Pine,
                WoodType::Spruce,
                WoodType::BlackWalnut,
                WoodType::Cherry,
                WoodType::Maple,
                WoodType::Oak,
                WoodType::RedOak,
                WoodType::Beech
            ]
            .map(WoodType::species),
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
        );
        let ids: Vec<u8> = WoodType::ALL.iter().map(|kind| kind.species()).filter(|id| *id != 0).collect();
        assert_eq!(ids.len(), 10);
        assert!(WoodType::ALL.iter().all(|kind| kind.species() < 15));
        assert_eq!(WoodType::Unspecified.species(), 0);
        assert_eq!(WoodType::Plywood.species(), 0);
    }

    #[test]
    fn both_catalogs_show_the_selected_currency_on_editable_prices() {
        fn collect(shape: &egui::Shape, labels: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => labels.push(text.galley.job.text.clone()),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect(shape, labels);
                    }
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let mut settings = Settings {
            wood: vec![Stock::default()],
            finishes: vec![finish_settings::Finish::default()],
            ..Default::default()
        };
        for currency in ["USD", "EUR"] {
            for products_tab in [false, true] {
                let mut view = CatalogView {
                    products_tab,
                    ..Default::default()
                };
                settings.currency = currency.into();
                let mut labels = Vec::new();
                for _ in 0..3 {
                    let output = ctx.run_test_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                egui::vec2(1200., 900.),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            // Count the currency on the price itself, independently
                            // from the code shown in the header selector.
                            settings.show(ui, &mut Default::default(), &mut view);
                        },
                    );
                    labels.clear();
                    for shape in &output.shapes {
                        collect(&shape.shape, &mut labels);
                    }
                }
                assert_eq!(
                    labels.iter().filter(|text| text.trim() == currency).count(),
                    1,
                    "Selected price must display the currency: {labels:?}"
                );
                let unit = if products_tab { "container" } else { "piece" };
                assert!(
                    labels
                        .iter()
                        .any(|text| text.contains(&format!("Prices in {currency} per {unit}")))
                );
            }
        }
    }

    #[test]
    fn catalog_ids_are_stable_and_missing_or_duplicate_ids_are_upgraded() {
        let mut old: Settings =
            serde_json::from_str(r#"{"wood":[{"name":"Oak"},{"name":"Oak"}]}"#).unwrap();
        assert!(old.wood[0].id.is_nil());
        old.normalize();
        let first = old.wood[0].id;
        let second = old.wood[1].id;
        assert_ne!(first, second);
        old.wood[0].name = "Renamed oak".into();
        old.wood.swap(0, 1);
        old.normalize();
        assert_eq!(old.wood[1].id, first);
        let saved = serde_json::to_string(&old).unwrap();
        let restored: Settings = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored, old);
        old.wood[0].id = first;
        old.normalize();
        assert_ne!(old.wood[0].id, old.wood[1].id);
    }

    #[test]
    fn old_catalogs_default_empty_and_invalid_values_are_normalized() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old, Settings::default());
        let mut settings = Settings {
            wood: vec![Stock {
                thickness_mm: -1.,
                width_mm: f64::NAN,
                length_mm: f64::INFINITY,
                price: -5.,
                ..Default::default()
            }],
            ..Default::default()
        };
        settings.normalize();
        assert_eq!(settings.wood[0].thickness_mm, 0.01);
        assert_eq!(settings.wood[0].width_mm, 1.);
        assert_eq!(settings.wood[0].length_mm, 1.);
        assert_eq!(settings.wood[0].price, 0.);
    }
}

#[cfg(test)]
#[path = "stock_settings_tests.rs"]
mod stock_settings_tests;
