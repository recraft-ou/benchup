use super::settings_ui::{card, note, tab, toggle};
use benchup_core::tr;
#[path = "theme_picker.rs"]
mod theme_picker;
use super::shortcut_input::{shortcut_input, valid_tool_key};
use super::*;
use crate::inspector_table::{Column, InspectorTable};
#[cfg(test)]
use crate::test_ui::ContextExt as _;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Section {
    Colors,
    Navigation,
    Shortcuts,
    // The former Grid settings page moved to the viewport toolbar beside Units.
    #[serde(alias = "Grid")]
    Units,
    StockPricing,
    Hardware,
    SurfaceTreatment,
    // Older preferences opened this page under its former Diagnostics name.
    #[serde(alias = "Diagnostics")]
    Rendering,
    Tools,
    ExportScales,
    AgentConnection,
    #[default]
    #[serde(alias = "Autosave")]
    General,
}

impl Section {
    fn groups() -> [(&'static str, &'static [Self]); 4] {
        [
            (
                tr!("settings.workspace"),
                &[Self::General, Self::Units, Self::Colors],
            ),
            (
                tr!("settings.controls"),
                &[Self::Navigation, Self::Shortcuts, Self::Tools],
            ),
            (
                tr!("settings.materials_estimates"),
                &[Self::StockPricing, Self::Hardware, Self::SurfaceTreatment],
            ),
            (
                tr!("settings.system"),
                &[Self::AgentConnection, Self::Rendering, Self::ExportScales],
            ),
        ]
    }
    #[cfg(test)]
    const ALL: [Self; 12] = [
        Self::General,
        Self::Units,
        Self::Navigation,
        Self::Shortcuts,
        Self::Colors,
        Self::StockPricing,
        Self::Hardware,
        Self::SurfaceTreatment,
        Self::Rendering,
        Self::Tools,
        Self::ExportScales,
        Self::AgentConnection,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Colors => tr!("settings.axis_and_inference_colors"),
            Self::Navigation => tr!("settings.navigation"),
            Self::Shortcuts => tr!("settings.shortcuts"),
            Self::Units => tr!("settings.default_units"),
            Self::Hardware => tr!("assembly.hardware"),
            Self::StockPricing => tr!("sidebar.materials"),
            Self::SurfaceTreatment => tr!("settings.sanding_finishing"),
            Self::Rendering => tr!("settings.rendering"),
            Self::Tools => tr!("settings.tools"),
            Self::ExportScales => tr!("settings.export_scales"),
            Self::AgentConnection => tr!("agent_link.title"),
            Self::General => tr!("settings.general"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Colors => "settings_palette",
            Self::Navigation => "settings_mouse",
            Self::Shortcuts => "settings_shortcuts",
            Self::Units => "units",
            Self::Hardware => "settings_hardware",
            Self::StockPricing => "settings_stock",
            Self::SurfaceTreatment => "settings_brush",
            Self::Rendering => "settings_monitor",
            Self::Tools => "settings_tools",
            Self::ExportScales => "settings_cube",
            Self::AgentConnection => "settings_plug",
            Self::General => "settings_general",
        }
    }

    fn button(self, ui: &mut egui::Ui, selected: bool) -> egui::Response {
        let colors = Palette::for_ui(ui);
        let color = if selected { colors.accent } else { colors.ink };
        let width = ui.available_width();
        let label = ui.painter().layout(
            self.label().to_owned(),
            if selected {
                crate::theme::semibold(14.)
            } else {
                egui::FontId::proportional(14.)
            },
            color,
            (width - 51.).max(1.),
        );
        let height = (label.size().y + 17.).max(38.);
        let response = ui.add_sized([width, height], egui::Button::new("").frame(false));
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::RadioButton,
                ui.is_enabled(),
                selected,
                self.label(),
            )
        });
        if ui.is_rect_visible(response.rect) {
            if selected || response.hovered() || response.has_focus() {
                ui.painter().rect_filled(
                    response.rect,
                    7,
                    if selected {
                        colors.surface.lerp_to_gamma(colors.accent, 0.12)
                    } else {
                        colors.hovered
                    },
                );
                if selected {
                    ui.painter().rect_filled(
                        Rect::from_center_size(
                            response.rect.left_center() + egui::vec2(2., 0.),
                            egui::vec2(3., 22.),
                        ),
                        2,
                        colors.accent,
                    );
                }
            }
            icons::line_icon(
                ui.painter(),
                egui::pos2(response.rect.left() + 25., response.rect.center().y),
                self.icon(),
                if selected { color } else { colors.muted },
            );
            ui.painter().galley(
                egui::pos2(
                    response.rect.left() + 46.,
                    response.rect.center().y - label.size().y * 0.5,
                ),
                label,
                color,
            );
        }
        response
    }
}

pub(super) const TOOLS: [(Tool, &str); 18] = [
    (Tool::Select, "Space"),
    (Tool::Line, "L"),
    (Tool::Rectangle, "R"),
    (Tool::Circle, "C"),
    (Tool::Polygon, "G"),
    (Tool::Freehand, "D"),
    (Tool::Erase, "E"),
    (Tool::Orbit, "O"),
    (Tool::PushPull, "P"),
    (Tool::Scale, "S"),
    (Tool::Offset, "F"),
    (Tool::Move, "M"),
    (Tool::Paint, "B"),
    (Tool::TapeMeasure, "T"),
    (Tool::Protractor, "A"),
    (Tool::Dimensions, "I"),
    // Append to preserve the indices of saved custom shortcuts.
    (Tool::Rotate, "Q"),
    (Tool::Image, "J"),
];

const DEFAULT_LANGUAGE: &str = "en_US";
#[path = "language.rs"]
mod language;

pub(super) fn detected_language() -> &'static str {
    language::detected_language()
}

fn languages() -> [(&'static str, &'static str); 7] {
    [
        (DEFAULT_LANGUAGE, tr!("settings.language.english")),
        ("zh_CN", tr!("settings.language.simplified_chinese")),
        ("pt_BR", tr!("settings.language.brazilian_portuguese")),
        ("vi_VN", tr!("settings.language.vietnamese")),
        ("es_419", tr!("settings.language.spanish")),
        ("it_IT", tr!("settings.language.italian")),
        ("fr_FR", tr!("settings.language.french")),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) enum NavigationType {
    #[default]
    MouseTrackpad,
    SpaceMouse,
}

impl NavigationType {
    fn label(self) -> &'static str {
        match self {
            Self::MouseTrackpad => tr!("settings.mouse_trackpad"),
            Self::SpaceMouse => tr!("settings.3d_mouse"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct GeneralSettings {
    pub section: Section,
    pub language: String,
    /// Themes of light and dark mode, which the title bar switches between.
    pub light_theme: ColorTheme,
    pub dark_theme: ColorTheme,
    pub autosave: bool,
    pub walking_tab: bool,
    pub finishing_tab: bool,
    pub navigation_type: NavigationType,
    pub middle_mouse_pan: bool,
    /// Holding V orbits (Shift + V pans) from any tool without clicking.
    pub hold_v_to_orbit: bool,
    /// Holding Space pans with a left drag from any tool; a tap keeps its shortcut.
    pub hold_space_to_pan: bool,
    pub trackpad_gestures: bool,
    pub orbit_speed: f64,
    pub pan_speed: f64,
    pub zoom_speed: f64,
    pub reverse_zoom: bool,
    pub invert_orbit: bool,
    pub invert_pan: bool,
    pub walk: walk::Settings,
    pub space_mouse: space_mouse::Settings,
    pub reset_axis_locks_on_action: bool,
    pub auto_group_new_shapes: bool,
    pub show_fps: bool,
    pub default_units: benchup_core::UnitSettings,
    pub volume: super::printer_volume::Settings,
    pub tool_keys: Vec<String>,
    pub catalog: stock_settings::CatalogView,
    pub stock: stock_settings::Settings,
    pub export_scale: export_scale::Preferences,
    pub agent: agent_link::Preferences,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            section: Section::default(),
            language: DEFAULT_LANGUAGE.into(),
            light_theme: ColorTheme::default(),
            dark_theme: ColorTheme::default(),
            autosave: true,
            walking_tab: false,
            finishing_tab: false,
            navigation_type: NavigationType::default(),
            middle_mouse_pan: false,
            hold_v_to_orbit: true,
            hold_space_to_pan: true,
            trackpad_gestures: false,
            orbit_speed: 1.,
            pan_speed: 1.,
            zoom_speed: 1.,
            reverse_zoom: false,
            invert_orbit: false,
            invert_pan: false,
            walk: walk::Settings::default(),
            space_mouse: space_mouse::Settings::default(),
            reset_axis_locks_on_action: true,
            auto_group_new_shapes: false,
            show_fps: false,
            default_units: Default::default(),
            volume: Default::default(),
            catalog: Default::default(),
            stock: Default::default(),
            export_scale: Default::default(),
            agent: Default::default(),
            tool_keys: TOOLS.iter().map(|(_, key)| key.to_string()).collect(),
        }
    }
}

impl GeneralSettings {
    pub(super) fn color_themes(&self) -> ColorThemes {
        ColorThemes { light: self.light_theme, dark: self.dark_theme }
    }

    pub(super) fn navigation_pans(&self, button: Option<egui::PointerButton>, shift: bool) -> bool {
        // Shift switches modes during a drag; only middle-button navigation
        // uses the alternate mapping. Orbit-tool and drawing controls stay fixed.
        shift ^ (button == Some(egui::PointerButton::Middle) && self.middle_mouse_pan)
    }

    // Keep the existing serialized fields and input-device bindings independent.
    // The selector only chooses which device's settings are being edited.
    fn navigation_speeds_mut(&mut self) -> [&mut f64; 3] {
        match self.navigation_type {
            NavigationType::MouseTrackpad => [
                &mut self.orbit_speed,
                &mut self.pan_speed,
                &mut self.zoom_speed,
            ],
            NavigationType::SpaceMouse => [
                &mut self.space_mouse.orbit_speed,
                &mut self.space_mouse.pan_speed,
                &mut self.space_mouse.zoom_speed,
            ],
        }
    }

    fn navigation_inversions_mut(&mut self) -> [&mut bool; 3] {
        match self.navigation_type {
            NavigationType::MouseTrackpad => [
                &mut self.invert_orbit,
                &mut self.invert_pan,
                // Preserve the existing saved reverse-scroll preference.
                &mut self.reverse_zoom,
            ],
            NavigationType::SpaceMouse => [
                &mut self.space_mouse.invert_orbit,
                &mut self.space_mouse.invert_pan,
                &mut self.space_mouse.invert_zoom,
            ],
        }
    }

    pub(super) fn mouse_orbit_speed(&self) -> f64 {
        self.orbit_speed * if self.invert_orbit { -1. } else { 1. }
    }

    pub(super) fn mouse_pan_speed(&self) -> f64 {
        self.pan_speed * if self.invert_pan { -1. } else { 1. }
    }

    pub(super) fn mouse_zoom_speed(&self) -> f64 {
        self.zoom_speed * if self.reverse_zoom { -1. } else { 1. }
    }

    pub(super) fn normalize(&mut self) {
        self.walk.normalize();
        self.space_mouse.normalize();
        self.stock.normalize();
        self.export_scale.normalize();
        self.volume.sanitize();
        self.agent.normalize();
        // Earlier builds saved bare codes; every catalog now uses language_REGION.
        match self.language.as_str() {
            "en" => self.language = "en_US".into(),
            "vi" => self.language = "vi_VN".into(),
            "es" => self.language = "es_419".into(),
            "it" => self.language = "it_IT".into(),
            "fr" => self.language = "fr_FR".into(),
            _ => {}
        }
        if !languages().iter().any(|&(code, _)| code == self.language.as_str()) {
            self.language = DEFAULT_LANGUAGE.into();
        }
        for speed in [
            &mut self.orbit_speed,
            &mut self.pan_speed,
            &mut self.zoom_speed,
        ] {
            *speed = if speed.is_finite() {
                speed.clamp(0.1, 4.)
            } else {
                1.
            };
        }
        // Migrate older shortcut lists without discarding custom assignments.
        if (16..TOOLS.len()).contains(&self.tool_keys.len()) {
            while self.tool_keys.len() < TOOLS.len() {
                let preferred = TOOLS[self.tool_keys.len()].1;
                let key = std::iter::once(preferred)
                    .chain(["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"])
                    .find(|key| !self.tool_keys.iter().any(|saved| saved.as_str() == *key))
                    .unwrap();
                self.tool_keys.push(key.into());
            }
        }
        if self.tool_keys.len() != TOOLS.len()
            || self
                .tool_keys
                .iter()
                .enumerate()
                .any(|(i, key)| !valid_tool_key(key) || self.tool_keys[..i].contains(key))
        {
            self.tool_keys = Self::default().tool_keys;
        }
    }

    pub(super) fn tool_for_key(&self, key: Key) -> Option<Tool> {
        self.tool_keys
            .iter()
            .position(|name| Key::from_name(name) == Some(key))
            .map(|index| TOOLS[index].0)
    }

    pub(super) fn tool_shortcut(&self, tool: Tool) -> &str {
        TOOLS
            .iter()
            .position(|(candidate, _)| *candidate == tool)
            .map(|index| self.tool_keys[index].as_str())
            .unwrap_or(tool.shortcut())
    }

    fn assign_key(&mut self, index: usize, key: String) {
        if let Some(other) = self.tool_keys.iter().position(|value| *value == key) {
            self.tool_keys.swap(index, other);
        } else {
            self.tool_keys[index] = key;
        }
    }
}

impl BenchUpApp {
    pub(super) fn axis_color(&self, axis: Axis) -> Color32 {
        let index = match axis {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        };
        let [r, g, b] = self.doc.display.axis_colors[index];
        Color32::from_rgb(r, g, b)
    }

    pub(super) fn inference_color(&self) -> Color32 {
        let [r, g, b] = self.doc.display.inference_color;
        Color32::from_rgb(r, g, b)
    }

    fn walking_controls(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 11.;
        settings_ui::field(ui, "walk_speed", tr!("settings.walking_speed"), |ui| {
            ui.add(
                egui::DragValue::new(&mut self.general_settings.walk.speed_kmh)
                    .speed(0.1)
                    .range(0.5..=12.)
                    .suffix(" km/h"),
            )
        });
        ui.separator();
        settings_ui::field(
            ui,
            "walk_look_sensitivity",
            tr!("settings.look_sensitivity"),
            |ui| {
                let mut percent = self.general_settings.walk.look_sensitivity * 100.;
                let response = ui
                    .add(
                        egui::DragValue::new(&mut percent)
                            .speed(1.)
                            .range(10. ..=200.)
                            .suffix(" %"),
                    )
                    .on_hover_text(tr!(
                        "settings.scales_mouse_look_while_walking_100_matches_orbit_sensitivity"
                    ));
                if response.changed() {
                    self.general_settings.walk.look_sensitivity = percent / 100.;
                }
                response
            },
        );

        let unit = self.doc.display.units.length;
        for (key, label, value, min, max) in [
            (
                "walk_eye_height",
                tr!("settings.eye_height"),
                &mut self.general_settings.walk.eye_height,
                0.5,
                2.3,
            ),
            (
                "walk_width",
                tr!("settings.body_width"),
                &mut self.general_settings.walk.width,
                0.2,
                1.2,
            ),
            (
                "walk_depth",
                tr!("settings.body_depth_length"),
                &mut self.general_settings.walk.depth,
                0.15,
                1.2,
            ),
        ] {
            ui.separator();
            settings_ui::field(ui, key, label, |ui| {
                let mut displayed = *value / unit.factor();
                let response = ui.add(
                    egui::DragValue::new(&mut displayed)
                        .speed(0.01 / unit.factor())
                        .range(min / unit.factor()..=max / unit.factor())
                        .suffix(format!(" {}", unit.symbol())),
                );
                if response.changed() {
                    *value = displayed * unit.factor();
                }
                response
            });
        }
    }

    fn navigation_settings_contents(&mut self, ui: &mut egui::Ui) {
        let prefs = &mut self.general_settings;
        let mut active = (!prefs.walking_tab).then_some(prefs.navigation_type);
        settings_ui::tabs(ui, |ui| {
            for kind in [NavigationType::MouseTrackpad, NavigationType::SpaceMouse] {
                tab(ui, &mut active, Some(kind), kind.label());
            }
            tab(ui, &mut active, None, tr!("settings.walking_person"));
        });
        prefs.walking_tab = active.is_none();
        let Some(device) = active else {
            ui.horizontal_top(|ui| {
                let width = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(width * 0.54, 317.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| card(ui, |ui| self.walking_controls(ui)),
                );
                let height = self
                    .doc
                    .display
                    .units
                    .format_length(self.general_settings.walk.eye_height);
                settings_ui::person(ui, &height);
            });
            ui.add_space(6.);
            settings_ui::heading(ui, tr!("settings.walking_controls"));
            settings_ui::walking_keys(ui);
            return;
        };
        prefs.navigation_type = device;
        card(ui, |ui| {
            let navigation_type = self.general_settings.navigation_type;
            if navigation_type == NavigationType::MouseTrackpad {
                settings_ui::field(
                    ui,
                    "settings/navigation/middle_mouse",
                    tr!("settings.middle_mouse_drag"),
                    |ui| {
                        crate::theme::select_box("settings_middle_mouse_drag")
                            .width(ui.available_width())
                            .selected_text(if self.general_settings.middle_mouse_pan {
                                tr!("settings.pan_shift_to_orbit")
                            } else {
                                tr!("settings.orbit_shift_to_pan")
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.general_settings.middle_mouse_pan,
                                    false,
                                    tr!("settings.orbit_shift_to_pan"),
                                );
                                ui.selectable_value(
                                    &mut self.general_settings.middle_mouse_pan,
                                    true,
                                    tr!("settings.pan_shift_to_orbit"),
                                );
                            })
                            .response
                    },
                );
                ui.separator();
                toggle(
                    ui,
                    &mut self.general_settings.hold_v_to_orbit,
                    tr!("settings.hold_v_to_orbit"),
                    "",
                )
                .on_hover_text(tr!("settings.hold_v_to_orbit_hint"));

                ui.separator();
                toggle(
                    ui,
                    &mut self.general_settings.hold_space_to_pan,
                    tr!("settings.hold_space_to_pan"),
                    "",
                )
                .on_hover_text(tr!("settings.hold_space_to_pan_hint"));

                #[cfg(target_os = "macos")]
                {
                    ui.separator();
                    toggle(
                        ui,
                        &mut self.general_settings.trackpad_gestures,
                        tr!("settings.trackpad_gestures"),
                        "",
                    )
                    .on_hover_text(tr!("settings.trackpad_gestures_hint"));
                }
            }
            if navigation_type == NavigationType::SpaceMouse {
                let space_mouse = &mut self.general_settings.space_mouse;
                let status = if !space_mouse.enabled {
                    tr!("settings.disabled").to_owned()
                } else {
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.space_mouse.browser_status()
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        match self.space_mouse.device() {
                            Some(device) => tr!("settings.connected", device = device),
                            None => tr!("settings.no_device_detected").to_owned(),
                        }
                    }
                };
                toggle(
                    ui,
                    &mut space_mouse.enabled,
                    tr!("settings.enable_3d_mouse"),
                    &status,
                );
                ui.separator();
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    #[cfg(target_arch="wasm32")]
                    if ui.add_enabled(space_mouse.enabled && self.space_mouse.browser_can_connect(), egui::Button::new(tr!("settings.connect_3d_mouse"))).clicked() {
                        self.space_mouse.connect_browser();
                    }
                    let width=ui.available_width();
                    ui.allocate_ui_with_layout(egui::vec2(width,44.),egui::Layout::top_down(egui::Align::Min),|ui|{
                        ui.columns(4,|cols|{
                            for (col,(action,effect)) in cols.iter_mut().zip([
                                (tr!("settings.tilt_twist"),tr!("tools.orbit")),
                                (tr!("settings.slide"),tr!("drawings.pan")),
                                (tr!("settings.push_pull"),tr!("drawings.zoom")),
                                (tr!("settings.fit_button"),tr!("view_controls.fit_model")),
                            ]) {
                                col.text_strong(RichText::new(action).size(13.));
                                col.text_weak(RichText::new(effect).size(13.));
                            }
                        });
                    }).response.on_hover_text(tr!("settings.tilt_or_twist_the_cap_to_orbit_slide_it_to_pan_and_push_or_pull_it_to_zoom_the_fit_button_frames_the_model"));
                });
                ui.add_space(12.);
            }
        });
        let enabled =
            device == NavigationType::MouseTrackpad || self.general_settings.space_mouse.enabled;
        ui.add_space(10.);
        settings_ui::heading(ui, tr!("settings.motion"));
        ui.add_enabled_ui(enabled, |ui| {
            settings_ui::table_panel(ui, |ui| {
                let mut table = InspectorTable::new(
                    ui.available_width(),
                    [Column::flex(1.), Column::flex(2.85), Column::fixed(100.)],
                )
                .settings_rows(43.);
                table.header(
                    ui,
                    [
                        tr!("settings.action"),
                        tr!("settings.speed"),
                        tr!("settings.invert"),
                    ],
                );
                let invert = [
                    tr!("settings.invert_tilt_and_twist"),
                    tr!("settings.invert_pan"),
                    tr!("settings.invert_zoom"),
                ];
                for (i, label) in [
                    tr!("settings.orbit_speed"),
                    tr!("settings.pan_speed"),
                    tr!("settings.zoom_speed"),
                ]
                .into_iter()
                .enumerate()
                {
                    table.row(ui, (device, i), |column, ui| match column {
                        0 => {
                            ui.text_strong(label);
                        }
                        1 => {
                            let colors = Palette::for_ui(ui);
                            let value = &mut *self.general_settings.navigation_speeds_mut()[i];
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 28.;
                                ui.scope(|ui| {
                                    ui.spacing_mut().slider_width =
                                        (ui.available_width() - 155.).max(60.).min(300.);
                                    ui.spacing_mut().interact_size.y = 18.;
                                    ui.spacing_mut().slider_rail_height = 4.;
                                    let visuals = ui.visuals_mut();
                                    visuals.selection.bg_fill = colors.accent;
                                    visuals.widgets.inactive.bg_fill = colors.border;
                                    // egui shares the idle fill between the rail and thumb.
                                    // Draw the thumb with a thick accent outline.
                                    visuals.widgets.inactive.fg_stroke =
                                        Stroke::new(7., colors.accent);
                                    visuals.widgets.inactive.expansion = -3.5;
                                    visuals.widgets.hovered.bg_fill = colors.accent;
                                    visuals.widgets.active.bg_fill = colors.accent;
                                    ui.add(
                                        egui::Slider::new(value, 0.1..=4.)
                                            .handle_shape(egui::style::HandleShape::Circle)
                                            .trailing_fill(true)
                                            .show_value(false),
                                    );
                                });
                                ui.add_sized(
                                    [78., 34.],
                                    egui::DragValue::new(value)
                                        .range(0.1..=4.)
                                        .speed(0.01)
                                        .suffix(tr!("settings.format")),
                                );
                            });
                        }
                        _ => {
                            ui.control_checkbox(
                                self.general_settings.navigation_inversions_mut()[i],
                                "",
                            )
                            .on_hover_text(invert[i]);
                        }
                    });
                }
            });
        });
    }

    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        benchup_core::i18n::set_language(&self.general_settings.language);
        let response = Modal::settings()
            .nested(self.main_section == MainSection::Assembly && self.assembly.dialog_open())
            .dismissible(self.material_removal.is_none() && !self.assembly.catalog_editing())
            .show(ctx, |modal| {
                modal.header(|ui| {
                    ui.spacing_mut().interact_size.y = 34.;
                    ui.spacing_mut().item_spacing.x = 13.;
                    let mut language_picker = |ui: &mut egui::Ui| {
                        let language = &mut self.general_settings.language;
                        let languages = languages();
                        let selected = languages
                            .iter()
                            .find(|&&(code, _)| code == language.as_str())
                            .unwrap_or(&languages[0]);
                        crate::theme::select_box("settings_language")
                            .width(144.)
                            .selected_text(selected.1)
                            .show_ui(ui, |ui| {
                                for &(code, name) in &languages {
                                    if ui
                                        .selectable_label(code == language.as_str(), name)
                                        .clicked()
                                    {
                                        *language = code.into();
                                        benchup_core::i18n::set_language(language);
                                        ui.ctx().request_repaint();
                                    }
                                }
                            })
                            .response
                    };
                    if ui.available_width() < 420. {
                        ui.text_label(
                            RichText::new(tr!("settings.settings"))
                                .size(21.)
                                .variation(b"wght", 720.),
                        );
                        ui.horizontal_wrapped(|ui| {
                            let label = ui.text_weak(tr!("settings.language"));
                            language_picker(ui).labelled_by(label.id);
                        });
                    } else {
                        ui.horizontal(|ui| {
                            let (logo, _) =
                                ui.allocate_exact_size(egui::vec2(34., 34.), Sense::hover());
                            icons::logo(ui.painter(), logo);
                            ui.text_label(
                                RichText::new(tr!("settings.settings"))
                                    .size(21.)
                                    .variation(b"wght", 720.),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let picker = language_picker(ui);
                                    let label = ui.text_weak(tr!("settings.language"));
                                    picker.labelled_by(label.id);
                                    settings_ui::icon(
                                        ui,
                                        "settings_language",
                                        Palette::for_ui(ui).muted,
                                    );
                                },
                            );
                        });
                    }
                });
                modal.body_unpadded(610., |ui| {
                    let size = ui.available_size();
                    let sidebar_width = (size.x * 0.25).clamp(130., 251.);
                    let colors = Palette::for_ui(ui);
                    let split = ui.cursor().min + egui::vec2(sidebar_width, 0.);
                    ui.painter()
                        .vline(split.x, split.y..=split.y + size.y, (1., colors.border));
                    ui.horizontal_top(|ui| {
                        // Frames inherit their parent's layout. Give both columns an
                        // explicit vertical layout instead of inheriting this row.
                        ui.allocate_ui_with_layout(
                            egui::vec2(sidebar_width, size.y),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                egui::Frame::new()
                                    .fill(colors.paper.lerp_to_gamma(colors.canvas, 0.35))
                                    .show(ui, |ui| {
                                        let key = "settings/sections";
                                        let scroll = sidebar::restored_scroll_area(
                                            ui,
                                            key,
                                            egui::ScrollArea::vertical()
                                                .id_salt(key)
                                                .min_scrolled_height(0.)
                                                .auto_shrink([false, false]),
                                        );
                                        let output = scroll.show(ui, |ui| {
                                            egui::Frame::new()
                                                .inner_margin(egui::Margin::symmetric(12, 14))
                                                .show(ui, |ui| {
                                                    self.settings_sections(ui);
                                                });
                                        });
                                        sidebar::remember_scroll(
                                            ui.ctx(),
                                            key,
                                            output.state.clamped_offset(),
                                        );
                                    });
                            },
                        );
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), size.y),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                let key = match self.general_settings.section {
                                    Section::Colors => "settings/colors",
                                    Section::Navigation => "settings/navigation",
                                    Section::Shortcuts => "settings/shortcuts",
                                    Section::Units => "settings/units",
                                    Section::Hardware => "settings/hardware",
                                    Section::StockPricing => "settings/stock",
                                    Section::SurfaceTreatment => "settings/treatment",
                                    Section::Rendering => "settings/rendering",
                                    Section::Tools => "settings/tools",
                                    Section::ExportScales => "settings/export_scales",
                                    Section::AgentConnection => "settings/agent_connection",
                                    // Keep the scroll preference from the former Autosave page.
                                    Section::General => "settings/autosave",
                                };
                                let scroll = sidebar::restored_scroll_area(
                                    ui,
                                    key,
                                    egui::ScrollArea::both()
                                        .id_salt(key)
                                        .min_scrolled_width(0.)
                                        .min_scrolled_height(0.)
                                        .auto_shrink([false, false]),
                                );
                                let output = scroll.show(ui, |ui| {
                                    // Keep padding inside the viewport so the scrollbar
                                    // stays against the settings panel edge.
                                    egui::Frame::new()
                                        .inner_margin(egui::Margin {
                                            left: 34,
                                            right: 33,
                                            top: 26,
                                            bottom: 22,
                                        })
                                        .show(ui, |ui| {
                                            let min_width = if self.general_settings.section
                                                == Section::StockPricing
                                            {
                                                320.
                                            } else {
                                                630.
                                            };
                                            ui.set_width(ui.available_width().max(min_width));
                                            settings_ui::style(ui);
                                            ui.spacing_mut().item_spacing.y = 8.;
                                            ui.text_label(
                                                RichText::new(
                                                    self.general_settings.section.label(),
                                                )
                                                .variation(b"wght", 720.)
                                                .size(27.),
                                            );
                                            ui.spacing_mut().item_spacing.y = 12.;
                                            self.settings_contents(ui);
                                        });
                                });
                                sidebar::remember_scroll(
                                    ui.ctx(),
                                    key,
                                    output.state.clamped_offset(),
                                );
                            },
                        );
                    });
                });
                modal.footer(|ui| {
                    let colors = Palette::for_ui(ui);
                    let close = egui::Button::new(
                        RichText::new(tr!("common.close"))
                            .semibold()
                            .color(colors.surface),
                    )
                    .fill(colors.accent)
                    .min_size(egui::vec2(98., 34.));
                    if ui.add(close).clicked() {
                        ui.close();
                    }
                    if self.general_settings.section == Section::Hardware {
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            self.hardware_restore_button(ui)
                        });
                        return;
                    }
                    let width = ui.available_size_before_wrap().x;
                    if width < 390. {
                        return;
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, ui.spacing().interact_size.y),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            settings_ui::icon(ui, "settings_saved", colors.accent);
                            ui.text_weak(tr!(
                                "settings.changes_are_saved_automatically_on_this_device"
                            ));
                        },
                    );
                });
            });
        self.hardware_settings_dialog(ctx);
        if response.should_close() && !self.assembly.catalog_editing() {
            self.settings_open = false;
        }
    }

    fn settings_sections(&mut self, ui: &mut egui::Ui) {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 3.;
        ui.spacing_mut().interact_size.y = 14.;
        for (index, (title, sections)) in Section::groups().iter().enumerate() {
            if index > 0 {
                ui.add_space(21.);
            }
            ui.horizontal(|ui| {
                ui.add_space(15.);
                ui.text_label(
                    RichText::new(title.to_uppercase())
                        .size(11.)
                        .variation(b"wght", 720.)
                        .color(Palette::for_ui(ui).muted),
                );
            });
            ui.add_space(4.);
            for &section in *sections {
                if section
                    .button(ui, self.general_settings.section == section)
                    .clicked()
                {
                    self.general_settings.section = section;
                }
            }
        }
    }

    fn settings_contents(&mut self, ui: &mut egui::Ui) {
        match self.general_settings.section {
            Section::ExportScales => self.general_settings.export_scale.settings_ui(ui),
            Section::AgentConnection => self.agent_link_settings(ui),
            Section::General => {
                settings_ui::intro(ui, tr!("settings.general_hint"));
                card(ui, |ui| {
                    toggle(
                        ui,
                        &mut self.general_settings.autosave,
                        tr!("settings.autosave_project_locally"),
                        tr!("settings.autosave_off_hint"),
                    );
                });
                ui.add_space(18.);
                settings_ui::heading(ui, tr!("app.appearance"));
                for (dark, label, theme) in [
                    (
                        false,
                        tr!("settings.light_theme"),
                        &mut self.general_settings.light_theme,
                    ),
                    (
                        true,
                        tr!("settings.dark_theme"),
                        &mut self.general_settings.dark_theme,
                    ),
                ] {
                    if dark {
                        ui.add_space(10.);
                    }
                    ui.text_strong(label);
                    ui.push_id(("settings/theme", dark), |ui| {
                        // The existing picker retains its compact captions and 50px previews.
                        ui.style_mut()
                            .text_styles
                            .insert(egui::TextStyle::Body, egui::FontId::proportional(13.));
                        theme_picker::show(ui, dark, theme)
                    });
                }
                ui.add_space(27.);
                note(ui, tr!("settings.mode_hint"));
            }
            Section::Tools => {
                settings_ui::intro(ui, tr!("settings.tools_hint"));
                ui.add_space(9.);
                settings_ui::heading(ui, tr!("settings.editing"));
                ui.add_space(3.);
                card(ui, |ui| {
                    toggle(
                        ui,
                        &mut self.general_settings.reset_axis_locks_on_action,
                        tr!("settings.reset_axis_locks_on_each_action"),
                        tr!("settings.axis_hint"),
                    )
                    .on_hover_text(tr!(
                        "settings.clear_both_axis_locks_after_completing_an_edit"
                    ));
                    ui.separator();
                    toggle(
                        ui,
                        &mut self.general_settings.auto_group_new_shapes,
                        tr!("settings.automatically_group_new_shapes"),
                        tr!("settings.group_hint"),
                    )
                    .on_hover_text(tr!("settings.group_new_shapes_outside_existing_objects"));
                });
                ui.add_space(18.);
                self.reference_volume_settings(ui);
            }
            Section::Rendering => {
                settings_ui::intro(ui, tr!("settings.rendering_hint"));
                card(ui, |ui| {
                    toggle(
                        ui,
                        &mut self.doc.display.shadow_antialiasing,
                        tr!("settings.shadow_antialiasing"),
                        tr!("settings.smooth_shadow_boundaries_with_4_multisampling_only_shadows"),
                    );
                    ui.separator();
                    settings_ui::shadows(ui, &mut self.doc.display.shadow_antialiasing);
                });
                ui.add_space(18.);
                settings_ui::heading(ui, tr!("settings.diagnostics"));
                ui.add_space(6.);
                card(ui, |ui| {
                    toggle(
                        ui,
                        &mut self.general_settings.show_fps,
                        tr!("settings.show_frames_per_second"),
                        tr!("settings.display_the_rendering_frame_rate_in_the_lower"),
                    );
                });
            }
            Section::SurfaceTreatment => {
                ui.text_weak(tr!(
                    "settings.defaults_for_objects_in_all_projects_objects_use"
                ));
                time_estimates::treatment_controls(
                    ui,
                    &mut self.time_estimates,
                    &self.general_settings.stock.finishes,
                    &mut self.finish_product_filters,
                    &mut self.general_settings.finishing_tab,
                );
            }
            Section::Hardware => self.hardware_settings(ui),
            Section::StockPricing => {
                ui.text_weak(tr!("settings.stock_hint")).on_hover_text(tr!(
                    "stock_settings.save_the_wood_stock_and_finishing_products_you"
                ));
                settings_ui::tabs(ui, |ui| {
                    let products = &mut self.general_settings.catalog.products_tab;
                    tab(ui, products, false, tr!("stock_settings.wood_stock"));
                    tab(
                        ui,
                        products,
                        true,
                        tr!("finish_settings.finishing_products"),
                    );
                });
                let products = self.general_settings.catalog.products_tab;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x =
                        if ui.available_width() < 650. { 9. } else { 16. };
                    self.general_settings.stock.options(ui, products);
                    if !products {
                        if ui.available_size_before_wrap().x < 207. {
                            ui.end_row();
                        }
                        let width = ui.available_size_before_wrap().x;
                        ui.add_space((width - 231.).max(0.));
                        self.project_materials_add_button(ui);
                    }
                });
                ui.add_space(10.);
                if let Some(id) = self.general_settings.stock.show(
                    ui,
                    &mut self.wood_type_filters,
                    &mut self.general_settings.catalog,
                ) {
                    self.material_removal = Some(id);
                }
            }
            Section::Colors => {
                let d = &mut self.doc.display;
                settings_ui::intro(ui, tr!("settings.colors_hint"));
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 30.;
                    let width = ui.available_width() * 0.454;
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 392.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(width);
                            if ui
                                .horizontal(|ui| {
                                    settings_ui::heading(ui, tr!("settings.viewport_colors"));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.button(
                                                RichText::new(tr!(
                                                    "settings.restore_default_colors"
                                                ))
                                                .size(13.)
                                                .semibold(),
                                            )
                                            .clicked()
                                        },
                                    )
                                    .inner
                                })
                                .inner
                            {
                                let defaults = benchup_core::DisplaySettings::default();
                                d.axis_colors = defaults.axis_colors;
                                d.inference_color = defaults.inference_color;
                                d.midpoint_color = defaults.midpoint_color;
                            }
                            ui.add_space(4.);
                            settings_ui::panel(ui, egui::Margin::symmetric(17, 16), |ui| {
                                for (label, color) in [
                                    tr!("settings.x_axis"),
                                    tr!("settings.y_axis"),
                                    tr!("settings.z_axis"),
                                ]
                                .into_iter()
                                .zip(&mut d.axis_colors)
                                {
                                    color_row(ui, label, color);
                                    ui.separator();
                                }
                                color_row(
                                    ui,
                                    tr!("settings.inference_points"),
                                    &mut d.inference_color,
                                );
                                ui.separator();
                                color_row(ui, tr!("settings.midpoints"), &mut d.midpoint_color);
                            });
                        },
                    );
                    settings_ui::axes(ui, d);
                });
                ui.add_space(16.);
                note(
                    ui,
                    tr!("settings.axis_inferences_use_the_corresponding_axis_color"),
                );
            }
            Section::Navigation => {
                ui.text_weak(tr!(
                    "settings.adjust_navigation_sensitivity_for_the_selected_device"
                ));
                self.navigation_settings_contents(ui);
            }
            Section::Shortcuts => {
                settings_ui::intro(ui, tr!("settings.key_hint"));
                ui.horizontal_wrapped(|ui| {
                    let reset = tr!("settings.restore_default_shortcuts");
                    let width = ui
                        .painter()
                        .layout_no_wrap(
                            reset.into(),
                            crate::theme::semibold(13.),
                            Palette::for_ui(ui).ink,
                        )
                        .size()
                        .x
                        + 24.;
                    ui.add(
                        egui::TextEdit::singleline(&mut self.shortcut_filter)
                            .desired_width((ui.available_width() - width - 24.).max(140.))
                            .hint_text(tr!("settings.search_tools")),
                    );
                    if ui
                        .add_sized(
                            [width, 34.],
                            egui::Button::new(RichText::new(reset).semibold()),
                        )
                        .clicked()
                    {
                        self.general_settings.tool_keys = GeneralSettings::default().tool_keys;
                        self.general_settings.volume.hotkey = None;
                    }
                });
                let query = self.shortcut_filter.to_lowercase();
                let entries: Vec<_> = TOOLS
                    .iter()
                    .map(|(tool, _)| tool.label())
                    .chain([tr!("settings.toggle_reference_volume")])
                    .enumerate()
                    .filter(|(_, name)| name.to_lowercase().contains(&query))
                    .collect();
                if entries.is_empty() {
                    ui.text_weak(tr!("settings.no_tools_match_your_search"));
                    return;
                }
                let count = if ui.available_width() > 600. && entries.len() > 1 {
                    2
                } else {
                    1
                };
                ui.add_space(8.);
                ui.columns(count, |cols| {
                    for (ui, chunk) in cols
                        .iter_mut()
                        .zip(entries.chunks(entries.len().div_ceil(count)))
                    {
                        settings_ui::panel(ui, egui::Margin::symmetric(15, 3), |ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            let mut table = InspectorTable::new(
                                ui.available_width(),
                                [
                                    Column::flex(1.),
                                    Column::fixed(
                                        if self.general_settings.volume.hotkey.is_some() {
                                            106.
                                        } else {
                                            72.
                                        },
                                    ),
                                ],
                            )
                            .row_height(28.);
                            for (n, &(index, label)) in chunk.iter().enumerate() {
                                if n > 0 {
                                    ui.separator();
                                }
                                ui.add_space(3.);
                                table.row(ui, ("settings_tool", index), |column, ui| {
                                    if column == 0 {
                                        ui.text_label(label);
                                    } else if index == TOOLS.len() {
                                        self.reference_volume_shortcut(ui);
                                    } else if let Some(key) = shortcut_input(
                                        ui,
                                        ("settings_tool_key", index),
                                        &self.general_settings.tool_keys[index],
                                        ui.available_width(),
                                    ) {
                                        self.general_settings.assign_key(index, key);
                                    }
                                });
                                ui.add_space(3.);
                            }
                            if count == 2
                                && chunk.last().is_some_and(|x| x.0 == TOOLS.len())
                                && chunk.len() * 2 < entries.len()
                            {
                                ui.add_space(11.);
                                ui.text_weak(RichText::new(tr!("settings.fixed_keys")).size(13.));
                                ui.add_space(10.);
                            }
                        });
                    }
                });
            }
            Section::Units => {
                settings_ui::intro(
                    ui,
                    tr!("settings.used_for_new_projects_change_the_current_project"),
                );
                ui.add_space(4.);
                Self::unit_settings_contents(ui, &mut self.general_settings.default_units, true);
            }
        }
    }
}

fn color_row(ui: &mut egui::Ui, label: &str, color: &mut [u8; 3]) {
    ui.horizontal(|ui| {
        ui.set_min_height(44.);
        ui.text_strong(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let palette = Palette::for_ui(ui);
            let mut rgb = Color32::from_rgb(color[0], color[1], color[2]);
            let text = format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
            let response = ui.add_sized([152., 34.], egui::Button::new(""));
            let center = response.rect.left_center();
            ui.painter().rect_filled(
                Rect::from_center_size(center + egui::vec2(21., 0.), Vec2::splat(22.)),
                4,
                rgb,
            );
            ui.painter().text(
                center + egui::vec2(41., 0.),
                egui::Align2::LEFT_CENTER,
                &text,
                egui::FontId::proportional(13.),
                palette.ink,
            );
            icons::dropdown_chevron(
                ui.painter(),
                response.rect.right_center() - egui::vec2(17., 0.),
                palette.muted,
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    ui.is_enabled(),
                    format!("{label} {text}"),
                )
            });
            if settings_ui::color_popup(&response, &mut rgb) {
                *color = [rgb.r(), rgb.g(), rgb.b()];
            }
        });
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn printer_volume_persists_and_defaults_for_older_saves() {
        // Preferences saved before this feature must still load.
        let older: GeneralSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(
            older.volume,
            printer_volume::Settings::default(),
            "missing volume settings fall back to the defaults"
        );

        let mut settings = GeneralSettings::default();
        settings.volume.visible = true;
        settings.volume.entries[0].size_m = [0.3, 0.25, 0.4];
        settings.volume.hotkey = Some("V".into());

        let saved = serde_json::to_string(&settings).unwrap();
        let restored: GeneralSettings = serde_json::from_str(&saved).unwrap();
        assert!(restored.volume.visible);
        assert_eq!(restored.volume.entries[0].size_m, [0.3, 0.25, 0.4]);
        assert_eq!(restored.volume.hotkey.as_deref(), Some("V"));
    }

    #[test]
    fn normalize_keeps_valid_volume_and_clamps_damaged_values() {
        let mut settings = GeneralSettings::default();
        // A zero width is repaired, a non-finite depth falls back, an absurd
        // height clamps: each axis is handled independently.
        settings.volume.entries[0].size_m = [0., f64::INFINITY, 1e12];
        settings.normalize();
        assert_eq!(
            settings.volume.entries[0].size_m,
            [
                printer_volume::MIN_M,
                printer_volume::Settings::default().size_m()[1],
                printer_volume::MAX_M
            ]
        );
    }

    fn rendered_text(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn collect(shape: &egui::Shape, text: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(value) => text.push(value.galley.job.text.clone()),
                egui::Shape::Vec(values) => {
                    for value in values {
                        collect(value, text);
                    }
                }
                _ => {}
            }
        }
        let mut text = Vec::new();
        for shape in shapes {
            collect(&shape.shape, &mut text);
        }
        text
    }

    #[test]
    fn former_grid_settings_page_loads_as_default_units() {
        let legacy: GeneralSettings = serde_json::from_str(r#"{"section":"Grid"}"#).unwrap();
        assert_eq!(legacy.section, Section::Units);
    }

    #[test]
    fn settings_groups_include_every_section_once() {
        let grouped: Vec<_> = super::Section::groups()
            .iter()
            .flat_map(|(_, sections)| sections.iter().copied())
            .collect();
        assert_eq!(grouped.first(), Some(&Section::General));
        assert_eq!(grouped.len(), super::Section::ALL.len());
        for section in super::Section::ALL {
            assert_eq!(grouped.iter().filter(|&&value| value == section).count(), 1);
        }
    }

    #[test]
    fn general_is_the_default_and_restores_the_former_autosave_page() {
        assert_eq!(GeneralSettings::default().section, Section::General);
        let legacy: GeneralSettings =
            serde_json::from_str(r#"{"section":"Autosave","autosave":false}"#).unwrap();
        assert_eq!(legacy.section, Section::General);
        assert!(!legacy.walking_tab && !legacy.finishing_tab);
        assert_eq!(legacy.catalog, stock_settings::CatalogView::default());
        assert!(!legacy.autosave);
    }

    #[test]
    fn rendering_includes_frame_rate_and_loads_the_former_diagnostics_page() {
        let legacy: GeneralSettings = serde_json::from_str(r#"{"section":"Diagnostics","show_fps":true}"#).unwrap();
        assert_eq!(legacy.section, Section::Rendering);
        assert!(legacy.show_fps);
        assert_eq!(serde_json::to_value(&legacy).unwrap()["section"], "Rendering");

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings = legacy;
        let output = ctx.run_test_ui(egui::RawInput::default(), |ui| app.settings_contents(ui));
        let text = rendered_text(&output.shapes);
        for label in [tr!("settings.shadow_antialiasing"), tr!("settings.show_frames_per_second")] {
            assert!(text.iter().any(|value| value == label));
        }
    }
    use super::*;

    #[test]
    fn adding_rotate_migrates_existing_custom_keys_and_resolves_conflicts() {
        for custom in ["H", "Q"] {
            let mut settings = GeneralSettings::default();
            settings.tool_keys.truncate(16);
            settings.tool_keys[1] = custom.into();
            let old = settings.tool_keys.clone();
            settings.normalize();
            assert_eq!(&settings.tool_keys[..old.len()], old.as_slice());
            assert_eq!(settings.tool_keys.len(), TOOLS.len());
            assert_eq!(settings.tool_for_key(Key::from_name(custom).unwrap()), Some(Tool::Line));
            let rotation = settings.tool_shortcut(Tool::Rotate);
            assert_ne!(rotation, custom);
            assert_eq!(settings.tool_for_key(Key::from_name(rotation).unwrap()), Some(Tool::Rotate));
        }
    }

    #[test]
    fn adding_image_keeps_custom_shortcuts_and_picks_an_unused_key() {
        let mut settings = GeneralSettings::default();
        settings.tool_keys.truncate(17);
        settings.tool_keys[1] = "J".into();
        let original = settings.tool_keys.clone();
        settings.normalize();
        assert_eq!(&settings.tool_keys[..17], &original);
        assert_eq!(settings.tool_for_key(Key::J), Some(Tool::Line));
        assert_ne!(settings.tool_shortcut(Tool::Image), "J");
        assert_eq!(settings.tool_shortcut(Tool::Rotate), "Q");
    }

    #[test]
    fn reassigning_shortcuts_swaps_conflicts_and_repairs_invalid_saved_values() {
        let mut settings = GeneralSettings::default();
        settings.assign_key(1, "R".into());
        assert_eq!(settings.tool_for_key(Key::R), Some(Tool::Line));
        assert_eq!(settings.tool_for_key(Key::L), Some(Tool::Rectangle));
        settings.normalize();
        assert_eq!(settings.tool_for_key(Key::R), Some(Tool::Line));
        settings.tool_keys[0] = "Escape".into();
        settings.orbit_speed = f64::NAN;
        settings.normalize();
        assert_eq!(settings.tool_keys, GeneralSettings::default().tool_keys);
        assert_eq!(settings.orbit_speed, 1.);
        let old: GeneralSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old, GeneralSettings::default());
    }

    #[test]
    fn navigation_controls_edit_separate_device_values_when_switching() {
        let mut settings = GeneralSettings::default();
        for (kind, values, inversions) in [
            (
                NavigationType::MouseTrackpad,
                [2., 0.5, 3.],
                [true, false, true],
            ),
            (
                NavigationType::SpaceMouse,
                [0.4, 2.5, 1.5],
                [false, true, false],
            ),
        ] {
            settings.navigation_type = kind;
            for (speed, value) in settings.navigation_speeds_mut().into_iter().zip(values) {
                *speed = value;
            }
            for (invert, value) in settings
                .navigation_inversions_mut()
                .into_iter()
                .zip(inversions)
            {
                *invert = value;
            }
        }
        for (kind, expected, inversions) in [
            (
                NavigationType::MouseTrackpad,
                [2., 0.5, 3.],
                [true, false, true],
            ),
            (
                NavigationType::SpaceMouse,
                [0.4, 2.5, 1.5],
                [false, true, false],
            ),
        ] {
            settings.navigation_type = kind;
            assert_eq!(
                settings.navigation_speeds_mut().map(|value| *value),
                expected
            );
            assert_eq!(
                settings.navigation_inversions_mut().map(|value| *value),
                inversions
            );
        }
        assert!(settings.space_mouse.enabled);
    }

    #[test]
    fn navigation_pairs_each_device_speed_with_direction() {
        for kind in [NavigationType::MouseTrackpad, NavigationType::SpaceMouse] {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.general_settings.navigation_type = kind;
            let mut output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 900.))),
                    ..Default::default()
                },
                |ui| app.navigation_settings_contents(ui),
            );
            let text = rendered_text(&output.shapes);
            output.textures_delta.clear();
            assert!(
                text.iter()
                    .any(|label| label == tr!("settings.walking_person"))
            );
            assert!(text.iter().any(|label| label == kind.label()));
            assert_eq!(
                text.iter().any(|label| label == "Middle mouse drag"),
                kind == NavigationType::MouseTrackpad
            );
            assert_eq!(
                text.iter().any(|label| label == "Orbit (Shift to pan)"),
                kind == NavigationType::MouseTrackpad
            );
            for label in ["Orbit speed", "Pan speed", "Zoom speed"] {
                assert_eq!(
                    text.iter().filter(|value| value.as_str() == label).count(),
                    1
                );
            }
            assert!(!text.iter().any(|label| label == "Reverse scroll zoom"));
            assert!(!text.iter().any(|label| label == "Navigate with a 3D mouse"));
            assert_eq!(
                text.iter().any(|label| label == "Enable 3D Mouse"),
                kind == NavigationType::SpaceMouse
            );
            for heading in ["Action", "Speed", "Invert"] {
                assert_eq!(
                    text.iter()
                        .filter(|value| value.as_str() == heading)
                        .count(),
                    1
                );
            }
        }
    }

    #[test]
    fn stock_dimensions_fill_the_field_and_reserve_the_lock_target() {
        let ctx = egui::Context::default();
        for width in [104., 116., 154., 240.] {
            let _ = ctx.run_test_ui(Default::default(), |ui| {
                ui.set_width(width);
                settings_ui::style(ui);
                let mut value = 24.;
                let mut value_rect = Rect::NOTHING;
                let field = ui
                    .vertical(|ui| {
                        stock_settings::dimension_input(ui, "Thickness", true, |ui| {
                            let response = ui.add(egui::DragValue::new(&mut value).suffix(" mm"));
                            value_rect = response.rect;
                            response
                        });
                    })
                    .response
                    .rect;
                assert!((field.width() - width).abs() <= 1., "{field:?}");
                assert!((field.height() - 34.).abs() <= 1., "{field:?}");
                assert!(
                    (field.right() - value_rect.right() - 33.).abs() <= 1.,
                    "{field:?} {value_rect:?}"
                );
            });
        }
    }

    #[test]
    fn material_controls_fit_when_the_modal_narrows() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings.section = Section::StockPricing;
        app.general_settings.stock.finishes.push(Default::default());
        for products in [false, true] {
            app.general_settings.catalog.products_tab = products;
            for width in [780., 684., 630., 580., 520., 390.] {
                let _ = ctx.run_test_ui(Default::default(), |ui| {
                    ui.set_width(width);
                    settings_ui::style(ui);
                    let bounds = ui.vertical(|ui| app.settings_contents(ui)).response.rect;
                    assert!(
                        bounds.width() <= width + 1.,
                        "products={products} width={width} bounds={bounds:?}"
                    );
                });
            }
        }
    }

    #[test]
    fn info_boxes_wrap_within_the_settings_column() {
        let ctx = egui::Context::default();
        for width in [300., 630., 673.] {
            let _ = ctx.run_test_ui(Default::default(), |ui| {
                ui.set_width(width);
                settings_ui::style(ui);
                let bounds = ui
                    .vertical(|ui| {
                        note(ui, &"Example of a lengthy settings explanation. ".repeat(6));
                    })
                    .response
                    .rect;
                assert!(bounds.width() <= width + 1., "{bounds:?}");
                assert!(bounds.height() > 46., "{bounds:?}");
            });
        }
    }

    #[test]
    fn every_settings_section_renders_in_the_shared_modal() {
        for section in Section::ALL {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.settings_open = true;
            app.general_settings.section = section;
            let mut output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1100., 800.))),
                    ..Default::default()
                },
                |_| app.settings_window(&ctx),
            );
            output.textures_delta.clear();
            assert!(app.settings_open);
        }
    }

    #[test]
    fn supported_languages_include_simplified_chinese() {
        assert!(languages().contains(&("zh_CN", "Simplified Chinese")));
        let mut settings = GeneralSettings::default();
        settings.language = "zh_CN".into();
        settings.normalize();
        assert_eq!(settings.language, "zh_CN");
    }

    #[test]
    fn supported_languages_include_brazilian_portuguese() {
        assert!(languages().contains(&("pt_BR", "Brazilian Portuguese")));
        let mut settings = GeneralSettings::default();
        settings.language = "pt_BR".into();
        settings.normalize();
        assert_eq!(settings.language, "pt_BR");
    }

    #[test]
    fn supported_languages_include_vietnamese() {
        assert!(languages().contains(&("vi_VN", "Vietnamese")));
        let mut settings = GeneralSettings::default();
        settings.language = "vi_VN".into();
        settings.normalize();
        assert_eq!(settings.language, "vi_VN");
    }

    #[test]
    fn supported_languages_include_spanish() {
        assert!(languages().contains(&("es_419", "Spanish")));
        let mut settings = GeneralSettings::default();
        settings.language = "es_419".into();
        settings.normalize();
        assert_eq!(settings.language, "es_419");
    }

    #[test]
    fn every_language_code_uses_language_and_region() {
        for (code, _) in languages() {
            let (language, region) = code.split_once('_').expect(code);
            assert!(!language.is_empty() && !region.is_empty(), "{code}");
        }
    }

    #[test]
    fn saved_bare_language_codes_migrate_to_regional_codes() {
        for (saved, expected) in [("en", "en_US"), ("vi", "vi_VN"), ("es", "es_419"), ("unsupported", "en_US")] {
            let mut settings = GeneralSettings::default();
            settings.language = saved.into();
            settings.normalize();
            assert_eq!(settings.language, expected, "{saved}");
        }
        assert_eq!(GeneralSettings::default().language, "en_US");
    }

    #[test]
    fn language_picker_shows_native_names_in_translated_catalogs() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) { benchup_core::i18n::set_language("en"); }
        }
        let _reset = Reset;
        let native = [
            ("en_US", "English"),
            ("zh_CN", "简体中文"),
            ("pt_BR", "Português (Brasil)"),
            ("vi_VN", "Tiếng Việt"),
            ("es_419", "Español"),
            ("it_IT", "Italiano"),
            ("fr_FR", "Français"),
        ];
        for (language, _) in &native[1..] {
            benchup_core::i18n::set_language(language);
            assert_eq!(languages(), native, "{language}");
        }
    }

    #[test]
    fn settings_labels_switch_languages_in_the_same_window() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) { benchup_core::i18n::set_language("en"); }
        }
        let _reset = Reset;
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.settings_open = true;
        for (language, title, group, export_scales) in [
            ("en_US", "Settings", "Workspace", "Export scales"),
            ("zh_CN", "设置", "工作区", "导出比例"),
            ("pt_BR", "Configurações", "Área de trabalho", "Escalas de exportação"),
            ("vi_VN", "Cài đặt", "Không gian làm việc", "Tỷ lệ xuất"),
            ("es_419", "Configuración", "Espacio de trabajo", "Escalas de exportación"),
            ("en_US", "Settings", "Workspace", "Export scales"),
        ] {
            app.general_settings.language = language.into();
            let input = || egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1100., 800.))),
                ..Default::default()
            };
            ctx.run_test_ui(input(), |_| app.settings_window(&ctx));
            let output = ctx.run_test_ui(input(), |_| app.settings_window(&ctx));
            let text = rendered_text(&output.shapes);
            assert!(text.iter().any(|label| label == title));
            assert!(text.iter().any(|label| label == &group.to_uppercase()));
            assert_eq!(Section::ExportScales.label(), export_scales);
        }
    }

    #[test]
    fn settings_header_shows_the_language_picker() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.settings_open = true;
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1100., 800.))),
            ..Default::default()
        };
        ctx.run_test_ui(input(), |_| app.settings_window(&ctx));
        let output = ctx.run_test_ui(input(), |_| app.settings_window(&ctx));
        let text = rendered_text(&output.shapes);
        assert!(text.iter().any(|label| label == "Language"));
        assert!(text.iter().any(|label| label == "English"));
    }
    #[test]
    fn legacy_toolbar_preferences_keep_reference_volume_visibility_and_shortcut() {
        let mut settings: GeneralSettings = serde_json::from_str(
            r#"{"volume":{"show_button":false,"visible":true,"size_m":[0.3,0.2,0.1],"hotkey":"V"}}"#,
        ).unwrap();
        settings.normalize();
        assert!(settings.volume.visible);
        assert_eq!(settings.volume.entries[0].size_m, [0.3, 0.2, 0.1]);
        assert_eq!(settings.volume.hotkey.as_deref(), Some("V"));
        assert!(!serde_json::to_string(&settings.volume).unwrap().contains("show_button"));
    }

    #[test]
    fn reference_volume_values_are_in_tools_and_shortcut_is_searchable() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings.section = Section::Tools;
        let output = ctx.run_test_ui(egui::RawInput::default(), |ui| app.settings_contents(ui));
        let text = rendered_text(&output.shapes);
        assert!(text.iter().any(|label| label == tr!("settings.printer_and_tool_volume")));
        assert!(text.iter().any(|label| label == tr!("settings.width_x")));

        app.general_settings.section = Section::Shortcuts;
        app.shortcut_filter = "reference volume".into();
        app.general_settings.volume.hotkey = Some("V".into());
        let output = ctx.run_test_ui(egui::RawInput::default(), |ui| app.settings_contents(ui));
        let text = rendered_text(&output.shapes);
        assert!(text.iter().any(|label| label == tr!("settings.toggle_reference_volume")));
        assert!(text.iter().any(|label| label == "V"));
        assert!(!text.iter().any(|label| label == tr!("settings.no_tools_match_your_search")));
    }

    #[test]
    fn every_printer_volume_label_is_translated_in_all_catalogs() {
        const CATALOGS: [(&str, &str); 7] = [
            ("en_US", include_str!("../../../assets/i18n/en_US.json")),
            ("es_419", include_str!("../../../assets/i18n/es_419.json")),
            ("fr_FR", include_str!("../../../assets/i18n/fr_FR.json")),
            ("it_IT", include_str!("../../../assets/i18n/it_IT.json")),
            ("pt_BR", include_str!("../../../assets/i18n/pt_BR.json")),
            ("vi_VN", include_str!("../../../assets/i18n/vi_VN.json")),
            ("zh_CN", include_str!("../../../assets/i18n/zh_CN.json")),
        ];
        const KEYS: [&str; 13] = [
            "app.show_or_hide_the_printer_or_tool_volume",
            "app.the_model_is_outside_the_printer_or_tool_volume",
            "settings.printer_and_tool_volume",
            "settings.a_locked_reference_box_for_a_printer_s_build",
            "settings.width_x",
            "settings.depth_y",
            "settings.height_z",
            "settings.clear_the_toggle_shortcut",
            "reference_volume.entry",
            "reference_volume.add",
            "reference_volume.empty",
            "reference_volume.settings_hint",
            "settings.toggle_reference_volume",
        ];
        for (language, raw) in CATALOGS {
            let catalog: serde_json::Value = serde_json::from_str(raw).unwrap();
            for key in KEYS {
                let text = catalog
                    .get(key)
                    .and_then(|value| value.as_str())
                    .unwrap_or_else(|| panic!("{language} is missing {key}"));
                assert!(!text.trim().is_empty(), "{language} has an empty {key}");
            }
        }
    }

}
