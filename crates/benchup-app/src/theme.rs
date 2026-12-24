use eframe::egui::{
    self, Color32, FontFamily, FontId, Stroke, TextStyle,
    class::HasClasses,
    theme::{DefaultStyle, StyleProvider},
    widget_style::{ButtonStyle, CheckboxStyle, StyleArgs, TextEditStyle, WidgetState},
};

pub const INK: Color32 = Color32::from_rgb(39, 53, 46);
pub const MUTED: Color32 = Color32::from_rgb(104, 111, 124);
pub const ACCENT: Color32 = Color32::from_rgb(217, 72, 54);
pub const BORDER: Color32 = Color32::from_rgb(225, 228, 220);
pub const PAPER: Color32 = Color32::from_rgb(250, 251, 247);
pub const CANVAS: Color32 = Color32::from_rgb(240, 242, 234);
pub const GREEN: Color32 = Color32::from_rgb(78, 120, 91);
pub(crate) const JOINERY_PART_COLORS: [Color32; 2] = [
    Color32::from_rgb(45, 160, 235),
    Color32::from_rgb(245, 155, 45),
];
pub(crate) const JOINERY_PART_TINT: f32 = 0.44;

pub(crate) fn warning_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(255, 221, 155), Color32::from_rgba_unmultiplied(48, 34, 12, 235))
    } else {
        (Color32::from_rgb(94, 52, 0), Color32::from_rgba_unmultiplied(255, 239, 204, 235))
    }
}

const PREFERENCE_KEY: &str = "benchup.theme.v1";
const PROJECT_TITLE_FONT: &str = "benchup.project-title.extra-bold";
pub(crate) const SIDEBAR_TITLE_FONT: &str = "benchup.sidebar-title";
const ROBOTO_FONT: &str = "benchup.roboto";

pub fn project_title_font() -> FontFamily {
    FontFamily::Name(PROJECT_TITLE_FONT.into())
}

pub(crate) fn sidebar_title_font(style: &egui::Style) -> FontId {
    style
        .text_styles
        .get(&TextStyle::Name(SIDEBAR_TITLE_FONT.into()))
        .cloned()
        .unwrap_or_else(|| TextStyle::Button.resolve(style))
}

// UI colors are independent of the colors used for model geometry and inference.
#[derive(Clone, Copy)]
pub struct Palette {
    pub ink: Color32,
    pub accent: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub paper: Color32,
    pub canvas: Color32,
    pub surface: Color32,
    pub green: Color32,
    pub hovered: Color32,
    pub selected: Color32,
}

impl Palette {
    pub fn sidebar_fill(ui: &egui::Ui) -> Color32 {
        let colors = Self::for_ui(ui);
        if ui.visuals().dark_mode {
            colors.paper
        } else {
            colors.surface
        }
    }

    pub fn for_ui(ui: &egui::Ui) -> Self {
        Self::new(ui.visuals().dark_mode)
    }

    pub fn for_painter(p: &egui::Painter) -> Self {
        Self::new(p.ctx().global_style().visuals.dark_mode)
    }

    pub(crate) fn new(dark: bool) -> Self {
        if dark {
            Self {
                ink: Color32::from_rgb(229, 234, 226),
                accent: Color32::from_rgb(246, 142, 125),
                muted: Color32::from_rgb(174, 181, 191),
                border: Color32::from_rgb(65, 77, 67),
                paper: Color32::from_rgb(30, 37, 32),
                canvas: Color32::from_rgb(39, 47, 41),
                surface: Color32::from_rgb(35, 43, 37),
                green: Color32::from_rgb(143, 187, 151),
                hovered: Color32::from_rgb(51, 64, 53),
                selected: Color32::from_rgb(83, 49, 41),
            }
        } else {
            Self {
                ink: INK,
                accent: ACCENT,
                muted: MUTED,
                border: BORDER,
                paper: PAPER,
                canvas: CANVAS,
                surface: Color32::WHITE,
                green: GREEN,
                hovered: Color32::from_rgb(235, 239, 229),
                selected: Color32::from_rgb(248, 229, 218),
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PartsTextColors {
    pub muted: Color32,
    pub faint: Color32,
}

impl PartsTextColors {
    pub(crate) fn for_ui(ui: &egui::Ui) -> Self {
        let colors = Palette::for_ui(ui);
        let background = Palette::sidebar_fill(ui);
        let faint = if ui.visuals().dark_mode { 0.56 } else { 0.43 };
        Self {
            muted: colors.muted,
            faint: background.lerp_to_gamma(colors.ink, faint),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ControlPalette {
    pub ink: Color32,
    pub muted: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub hover_border: Color32,
    pub subtle: Color32,
    pub hover: Color32,
    pub focus: Color32,
    pub primary_hover: Color32,
}

impl ControlPalette {
    pub(crate) fn for_ui(ui: &egui::Ui) -> Self {
        Self::new(ui.visuals().dark_mode)
    }

    pub(crate) fn new(dark: bool) -> Self {
        let colors = Palette::new(dark);
        let border = if dark {
            Color32::from_rgb(82, 91, 88)
        } else {
            Color32::from_rgb(218, 211, 201)
        };
        Self {
            ink: colors.ink,
            muted: colors.muted,
            surface: colors.surface,
            border,
            hover_border: border.lerp_to_gamma(colors.muted, 0.55),
            subtle: if dark {
                Color32::from_rgb(60, 68, 65)
            } else {
                Color32::from_rgb(245, 244, 241)
            },
            hover: if dark {
                Color32::from_rgb(48, 56, 53)
            } else {
                Color32::from_rgb(237, 235, 231)
            },
            focus: colors.accent,
            primary_hover: if dark {
                colors.ink.lerp_to_gamma(Color32::WHITE, 0.18)
            } else {
                colors.ink.lerp_to_gamma(colors.muted, 0.22)
            },
        }
    }

    pub(crate) fn paint_focus(self, ui: &egui::Ui, response: &egui::Response, radius: u8) {
        if response.has_focus() || response.is_pointer_button_down_on() {
            ui.painter().rect_stroke(
                response.rect,
                radius,
                Stroke::new(1., self.focus),
                egui::StrokeKind::Inside,
            );
        }
    }

    pub(crate) fn dimension_frame(
        self,
        ui: &mut egui::Ui,
        margin: impl Into<egui::Margin>,
        editable: bool,
        contents: impl FnOnce(&mut egui::Ui) -> egui::Response,
    ) -> egui::Response {
        let mut frame = egui::Frame::new()
            .fill(if editable { self.surface } else { self.subtle })
            .stroke(Stroke::new(1., self.border))
            .corner_radius(8)
            .inner_margin(margin)
            .begin(ui);
        frame.content_ui.visuals_mut().button_frame = false;
        let response = contents(&mut frame.content_ui);
        if editable {
            frame.frame.stroke = self.outline(response.widget_state());
        }
        frame.end(ui);
        response
    }

    /// Match native buttons when an icon or keycap requires custom painting.
    pub(crate) fn choice(self, state: WidgetState, selected: bool) -> (Color32, Stroke) {
        let fill = match state {
            WidgetState::Hovered => self.hover,
            WidgetState::Active => self.subtle,
            _ if selected => self.subtle,
            _ => self.surface,
        };
        let stroke = if selected && state != WidgetState::Active {
            Stroke::new(1., self.hover_border)
        } else {
            self.outline(state)
        };
        (fill, stroke)
    }

    pub(crate) fn outline(self, state: WidgetState) -> Stroke {
        Stroke::new(
            1.,
            match state {
                WidgetState::Active => self.focus,
                WidgetState::Hovered => self.hover_border,
                _ => self.border,
            },
        )
    }
}

const CHECKED: &str = "benchup.checked";
const SELECT_BOX: &str = "benchup.select-box";
const BORDERLESS_SELECT_BOX: &str = "benchup.borderless-select-box";
const CHECK_FILL: Color32 = Color32::from_rgb(226, 53, 43);

struct ControlStyle;

impl StyleProvider<CheckboxStyle> for ControlStyle {
    fn style(&mut self, args: &StyleArgs<'_>) -> CheckboxStyle {
        let mut style: CheckboxStyle = DefaultStyle.style(args);
        let colors = ControlPalette::new(args.style.visuals.dark_mode);
        let checked = args.classes.has_class(CHECKED);
        let active = args.state == WidgetState::Active;
        let hovered = args.state == WidgetState::Hovered;
        // A menu suppresses button borders. Keep the box legible independently
        // of the surrounding row, including the mixed state in the tag picker.
        style.checkbox_size = 15.;
        style.check_size = 9.;
        style.checkbox_frame = egui::Frame::new()
            .corner_radius(2)
            .fill(if checked {
                if active || hovered {
                    CHECK_FILL.lerp_to_gamma(Color32::BLACK, 0.12)
                } else {
                    CHECK_FILL
                }
            } else if hovered {
                colors.hover
            } else {
                colors.surface
            })
            .stroke(if checked && active {
                Stroke::new(1., colors.ink)
            } else if checked {
                Stroke::NONE
            } else {
                colors.outline(args.state)
            });
        // A plain third-party Checkbox has no value class. Keep its check visible too.
        style.check_stroke = Stroke::new(2., if checked { Color32::WHITE } else { CHECK_FILL });
        style
    }
}

// egui 0.37 does not include the checked value in CheckboxStyle's arguments.
// Pass it as a class and leave allocation, input, AccessKit and painting to egui.
pub(crate) fn checkbox_widget<'a>(
    value: &'a mut bool,
    label: impl egui::IntoAtoms<'a> + 'a,
    mixed: bool,
) -> impl egui::Widget + 'a {
    move |ui: &mut egui::Ui| {
        // egui resolves the style before it toggles the value on this pass.
        let clicked = ui.is_enabled()
            && ui
                .read_response(ui.next_auto_id())
                .is_some_and(|r| r.clicked());
        let marked = mixed || (*value != clicked);
        ui.add(
            egui::Checkbox::new(value, label)
                .indeterminate(mixed)
                .with_class_if(CHECKED, marked),
        )
    }
}

pub(crate) trait ControlUi {
    fn control_checkbox<'a>(
        &mut self,
        value: &'a mut bool,
        label: impl egui::IntoAtoms<'a> + 'a,
    ) -> egui::Response;
}

impl ControlUi for egui::Ui {
    fn control_checkbox<'a>(
        &mut self,
        value: &'a mut bool,
        label: impl egui::IntoAtoms<'a> + 'a,
    ) -> egui::Response {
        self.add(checkbox_widget(value, label, false))
    }
}

impl StyleProvider<ButtonStyle> for ControlStyle {
    fn style(&mut self, args: &StyleArgs<'_>) -> ButtonStyle {
        let mut style: ButtonStyle = DefaultStyle.style(args);
        let layout = &mut style.atom_layout;
        let colors = ControlPalette::new(args.style.visuals.dark_mode);
        if args.classes.has_class(SELECT_BOX)
            || (args.classes.has_class(&egui::DragValue::CLASS) && args.style.visuals.button_frame)
        {
            let open = args.classes.has_class(&egui::ComboBox::CLASS_OPEN);
            let state = if open {
                WidgetState::Active
            } else {
                args.state
            };
            let borderless = args.classes.has_class(BORDERLESS_SELECT_BOX);
            let fill = match state {
                WidgetState::Hovered => colors.hover,
                WidgetState::Active if borderless => colors.subtle,
                _ => colors.surface,
            };
            let stroke = if borderless {
                Stroke::NONE
            } else {
                colors.outline(state)
            };
            layout.frame = layout
                .frame
                .fill(fill)
                .apply_stroke_and_expansion_without_layout_shift(stroke, 0.);
            layout.text_style.color = colors.ink;
        } else if args.classes.has_class(&egui::Button::CLASS_SELECTED)
            && !args.classes.has_class(&egui::Button::CLASS_NO_FRAME)
        {
            layout.frame.fill = match args.state {
                WidgetState::Hovered | WidgetState::Active => {
                    colors.subtle.lerp_to_gamma(colors.ink, 0.08)
                }
                _ => colors.subtle,
            };
            layout.text_style.color = colors.ink;
            if layout.frame.stroke.width > 0. && args.state != WidgetState::Active {
                layout.frame.stroke.color = colors.hover_border;
            }
        }
        // egui's menu style removes all strokes, including keyboard focus.
        if args.state == WidgetState::Active
            && layout.frame.stroke == Stroke::NONE
            && !args.classes.has_class(&egui::Button::CLASS_NO_FRAME)
            && !args.classes.has_class(BORDERLESS_SELECT_BOX)
            && args.style.visuals.button_frame
        {
            layout.frame = layout
                .frame
                .apply_stroke_and_expansion_without_layout_shift(colors.outline(args.state), 0.);
        }
        style
    }
}

impl StyleProvider<TextEditStyle> for ControlStyle {
    fn style(&mut self, args: &StyleArgs<'_>) -> TextEditStyle {
        let mut style: TextEditStyle = DefaultStyle.style(args);
        if args.classes.has_class(&egui::DragValue::CLASS) && !args.style.visuals.button_frame {
            // Compound dimensions already have an outer frame with the label and unit.
            style.atom_layout.frame = egui::Frame::NONE;
        } else if !args.classes.has_class(&egui::TextEdit::CLASS_READ_ONLY) {
            let colors = ControlPalette::new(args.style.visuals.dark_mode);
            style.atom_layout.frame = style
                .atom_layout
                .frame
                .apply_stroke_and_expansion_without_layout_shift(colors.outline(args.state), 0.);
        }
        style
    }
}

pub(crate) fn select_box<'a>(id_salt: impl egui::AsIdSalt) -> egui::ComboBox<'a> {
    egui::ComboBox::from_id_salt(id_salt)
        .with_class(SELECT_BOX)
        .icon(|ui, rect, _, _| {
            crate::icons::dropdown_chevron(
                ui.painter(),
                rect.center(),
                ControlPalette::for_ui(ui).muted,
            );
        })
}

pub(crate) fn borderless_select_box<'a>(id_salt: impl egui::AsIdSalt) -> egui::ComboBox<'a> {
    select_box(id_salt).with_class(BORDERLESS_SELECT_BOX)
}

/// Give related choices one border and a soft inset selection.
pub(crate) fn segment_group<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    segment_group_sized(ui, 2, 26., egui::vec2(7., 3.), contents)
}

pub(crate) fn segment_group_sized<R>(
    ui: &mut egui::Ui,
    inset: i8,
    height: f32,
    padding: egui::Vec2,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let colors = ControlPalette::for_ui(ui);
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1., colors.border))
        .corner_radius(8)
        .inner_margin(inset)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2., 2.);
            ui.spacing_mut().button_padding = padding;
            ui.spacing_mut().interact_size.y = height;
            let visuals = ui.visuals_mut();
            // Allow each button's state to determine the text color.
            visuals.override_text_color = None;
            visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            visuals.widgets.inactive.fg_stroke.color = colors.muted;
            visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            visuals.widgets.active.bg_stroke = Stroke::new(1., colors.focus);
            for button in [
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
                &mut visuals.widgets.open,
            ] {
                button.corner_radius = egui::CornerRadius::same(6);
            }
            visuals.selection.bg_fill = colors.subtle;
            visuals.selection.stroke.color = colors.ink;
            ui.horizontal_wrapped(contents).inner
        })
        .inner
}

/// Grid lines stay visible against each theme's environment without competing
/// with model edges.
#[derive(Clone, Copy)]
pub struct GridPalette {
    pub major: Color32,
    pub minor: Color32,
}

impl GridPalette {
    pub fn for_ui(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode {
            Self {
                major: Color32::from_rgb(83, 96, 83),
                minor: Color32::from_rgb(61, 72, 61),
            }
        } else {
            Self {
                major: Color32::from_rgb(161, 168, 148),
                minor: Color32::from_rgb(188, 194, 175),
            }
        }
    }
}

/// Theme defaults for model faces and their style previews. User paint and tag
/// colors stay independent of the theme.
#[derive(Clone, Copy)]
pub struct FacePalette {
    pub front: Color32,
    pub side: Color32,
    pub shaded_side: Color32,
    pub back: Color32,
    pub inactive: Color32,
    pub selected: Color32,
    pub hovered: Color32,
    pub paste: Color32,
    pub section: Color32,
    pub materials: [Color32; 3],
}

impl FacePalette {
    pub fn for_ui(ui: &egui::Ui) -> Self {
        Self::new(ui.visuals().dark_mode)
    }

    fn new(dark: bool) -> Self {
        if dark {
            Self {
                front: Color32::from_rgb(112, 128, 116),
                side: Color32::from_rgb(84, 101, 88),
                shaded_side: Color32::from_rgb(70, 88, 76),
                back: Color32::from_rgb(77, 100, 119),
                inactive: Color32::from_rgb(52, 62, 54),
                selected: Color32::from_rgb(136, 78, 57),
                hovered: Color32::from_rgb(78, 110, 76),
                paste: Color32::from_rgb(86, 117, 77),
                section: Color32::from_rgb(124, 79, 61),
                materials: [
                    Color32::from_rgb(162, 124, 68),
                    Color32::from_rgb(129, 71, 54),
                    Color32::from_rgb(63, 105, 91),
                ],
            }
        } else {
            Self {
                front: Color32::from_rgb(244, 247, 239),
                side: Color32::from_rgb(210, 218, 207),
                shaded_side: Color32::from_rgb(169, 183, 168),
                back: Color32::from_rgb(150, 172, 185),
                inactive: Color32::from_rgb(231, 234, 225),
                selected: Color32::from_rgb(244, 202, 181),
                hovered: Color32::from_rgb(208, 227, 202),
                paste: Color32::from_rgb(218, 232, 207),
                section: Color32::from_rgb(183, 133, 111),
                materials: [
                    Color32::from_rgb(233, 192, 128),
                    Color32::from_rgb(191, 108, 83),
                    Color32::from_rgb(106, 153, 139),
                ],
            }
        }
    }
}

const CJK_FONT: &str = "benchup.chinese";

fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        PROJECT_TITLE_FONT.into(),
        egui::FontData::from_static(include_bytes!(
            "../../../assets/fonts/NotoSansDisplay-ExtraBold.ttf"
        ))
        .into(),
    );
    fonts.font_data.insert(
        ROBOTO_FONT.into(),
        egui::FontData::from_static(crate::fonts::ROBOTO).into(),
    );
    let cjk = crate::fonts::cjk();
    if let Some(font) = cjk {
        fonts.font_data.insert(CJK_FONT.into(), font.clone().into());
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let fallback = fonts.families.entry(family).or_default();
        if cjk.is_some() {
            fallback.push(CJK_FONT.into());
        }
        fallback.push(ROBOTO_FONT.into());
    }
    let mut title_fonts = fonts.families[&FontFamily::Proportional].clone();
    title_fonts.insert(0, PROJECT_TITLE_FONT.into());
    fonts.families.insert(project_title_font(), title_fonts);
    let mut sidebar_fonts = fonts.families[&FontFamily::Proportional].clone();
    sidebar_fonts.retain(|font| font != ROBOTO_FONT);
    sidebar_fonts.insert(0, ROBOTO_FONT.into());
    fonts
        .families
        .insert(FontFamily::Name(SIDEBAR_TITLE_FONT.into()), sidebar_fonts);
    fonts
}

#[cfg(target_arch = "wasm32")]
fn install_cjk_font_provider(ctx: &egui::Context) {
    use egui::epaint::text::FallbackRequest;
    use std::sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    };

    const IDLE: u8 = 0;
    const REQUESTED: u8 = 1;
    const STARTED: u8 = 2;
    let status = Arc::new(AtomicU8::new(IDLE));
    let requested = Arc::clone(&status);
    ctx.add_font_provider(Arc::new(move |request: &FallbackRequest<'_>| {
        if crate::fonts::contains_cjk(request.cluster) {
            let _ = requested.compare_exchange(IDLE, REQUESTED, Ordering::Relaxed, Ordering::Relaxed);
        }
        None
    }));
    ctx.on_end_pass("benchup.cjk_font", Arc::new(move |ui| {
        if status.compare_exchange(REQUESTED, STARTED, Ordering::Relaxed, Ordering::Relaxed).is_err() {
            return;
        }
        let ctx = ui.ctx().clone();
        let status = Arc::clone(&status);
        let has_subset = ctx.fonts(|fonts| fonts.definitions().font_data.contains_key(CJK_FONT));
        // Reload the font definitions after text layout, including any cached fallback glyphs.
        wasm_bindgen_futures::spawn_local(async move {
            if crate::fonts::load_cjk(has_subset).await.is_ok() {
                ctx.set_fonts(font_definitions());
                if crate::fonts::cjk_is_full() {
                    return;
                }
            }
            status.store(IDLE, Ordering::Relaxed);
        });
    }));
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
    #[cfg(target_arch = "wasm32")]
    if !crate::fonts::cjk_is_full() {
        install_cjk_font_provider(ctx);
    }
    ctx.replace_widget_theme::<CheckboxStyle>(ControlStyle);
    ctx.replace_widget_theme::<ButtonStyle>(ControlStyle);
    ctx.replace_widget_theme::<TextEditStyle>(ControlStyle);
    ctx.set_style_of(egui::Theme::Light, style(false));
    ctx.set_style_of(egui::Theme::Dark, style(true));
    ctx.options_mut(|options| options.fallback_theme = egui::Theme::Light);
    ctx.set_theme(egui::ThemePreference::System);
}

pub fn restore_preference(ctx: &egui::Context, storage: Option<&dyn eframe::Storage>) {
    let saved =
        storage.and_then(|storage| crate::identity::preference_string(storage, PREFERENCE_KEY));
    let preference = match saved.as_deref() {
        Some("light") => egui::ThemePreference::Light,
        Some("dark") => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    };
    ctx.set_theme(preference);
}

pub fn save_preference(preference: egui::ThemePreference, storage: &mut dyn eframe::Storage) {
    storage.set_string(PREFERENCE_KEY, preference.name().to_owned());
    storage.flush();
}

fn style(dark: bool) -> egui::Style {
    let colors = Palette::new(dark);
    let controls = ControlPalette::new(dark);
    let mut style = egui::Style::default();
    style.interaction.tooltip_delay = 1.0;
    // Each newly hovered tool should wait, even after another tooltip was shown.
    style.interaction.tooltip_grace_time = 0.0;
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(colors.ink);
    visuals.weak_text_color = Some(controls.muted);
    visuals.panel_fill = colors.paper;
    visuals.window_fill = colors.paper;
    visuals.faint_bg_color = colors.canvas;
    visuals.extreme_bg_color = colors.surface;
    visuals.text_edit_bg_color = Some(controls.surface);
    visuals.selection.bg_fill = colors.selected;
    visuals.selection.stroke = Stroke::new(1., controls.focus);
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., colors.border);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(8);
    for (state, fill, border) in [
        (
            &mut visuals.widgets.inactive,
            controls.surface,
            controls.border,
        ),
        (
            &mut visuals.widgets.hovered,
            controls.hover,
            controls.hover_border,
        ),
        (&mut visuals.widgets.active, controls.subtle, controls.focus),
        (&mut visuals.widgets.open, controls.subtle, controls.focus),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1., border);
        state.fg_stroke = Stroke::new(1., controls.ink);
        state.corner_radius = egui::CornerRadius::same(8);
        state.expansion = 0.;
    }
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8., 8.);
    style.spacing.button_padding = egui::vec2(10., 5.);
    style.spacing.interact_size = egui::vec2(32., 32.);
    style.spacing.icon_spacing = 6.;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13., FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13., FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Name(SIDEBAR_TITLE_FONT.into()),
        FontId::new(13., FontFamily::Name(SIDEBAR_TITLE_FONT.into())),
    );
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(11., FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(20., FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12., FontFamily::Monospace),
    );
    style
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn checkboxes_keep_their_hit_area_and_render_checked_and_mixed_states_in_menus() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            apply(&ctx);
            ctx.set_theme(theme);
            let mut unchecked = false;
            let mut checked = true;
            let mut mixed = false;
            let mut rows = [egui::Rect::NOTHING; 3];
            let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                egui::menu::menu_style(ui.style_mut());
                rows[0] = ui.control_checkbox(&mut unchecked, "Off").rect;
                rows[1] = ui.control_checkbox(&mut checked, "On").rect;
                rows[2] = ui.add(checkbox_widget(&mut mixed, "Mixed", true)).rect;
            });
            let colors = ControlPalette::new(theme == egui::Theme::Dark);
            for (index, row) in rows.into_iter().enumerate() {
                assert!(row.height() >= 32.);
                let icon = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if row.contains(r.rect.center())
                                && r.rect.size() == egui::Vec2::splat(15.) =>
                        {
                            Some(r)
                        }
                        _ => None,
                    })
                    .expect("small checkbox inside a full-height target");
                if index == 0 {
                    assert_eq!(icon.fill, colors.surface);
                    assert_eq!(icon.stroke, Stroke::new(1., colors.border));
                } else {
                    assert_eq!(icon.fill, CHECK_FILL);
                }
            }
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Path(path) if path.points.len() == 3
                && rows[1].contains(path.points[0])
                && path.stroke.color == egui::epaint::ColorMode::Solid(Color32::WHITE)
            )));
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::LineSegment {points, stroke} if rows[2].contains(points[0]) && stroke.color == Color32::WHITE
            )));
        }
    }

    #[test]
    fn keyboard_activation_paints_the_new_value_immediately_and_disabled_clicks_do_nothing() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut checked = false;
        let mut disabled = false;
        let mut disabled_pos = egui::Pos2::ZERO;
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.control_checkbox(&mut checked, "Visible").request_focus();
            disabled_pos = ui
                .add_enabled(false, checkbox_widget(&mut disabled, "Locked", false))
                .rect
                .center();
        });
        let output = ctx.run_test_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Space,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                let response = ui.control_checkbox(&mut checked, "Visible");
                assert!(response.changed());
                assert!(response.has_focus());
                ui.add_enabled(false, checkbox_widget(&mut disabled, "Locked", false));
            },
        );
        assert!(checked);
        let colors = ControlPalette::new(ctx.global_style().visuals.dark_mode);
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.fill == CHECK_FILL.lerp_to_gamma(Color32::BLACK, 0.12)
            && r.stroke.color == colors.ink
        )));
        for pressed in [true, false] {
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(disabled_pos),
                        egui::Event::PointerButton {
                            pos: disabled_pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    ui.control_checkbox(&mut checked, "Visible");
                    let response =
                        ui.add_enabled(false, checkbox_widget(&mut disabled, "Locked", false));
                    assert!(!response.enabled() && !response.changed());
                },
            );
        }
        assert!(!disabled);
    }

    #[test]
    fn native_controls_share_the_outline_and_segment_selection_in_both_themes() {
        for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
            let ctx = egui::Context::default();
            apply(&ctx);
            ctx.set_theme(theme);
            let colors = ControlPalette::new(dark);
            let mut text = "Board".to_owned();
            let mut centers = [egui::Pos2::ZERO; 5];
            let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                centers[0] = ui.button("Save").rect.center();
                centers[1] = ui.text_edit_singleline(&mut text).rect.center();
                centers[2] = select_box("material")
                    .selected_text("Oak")
                    .show_ui(ui, |_| ())
                    .response
                    .rect
                    .center();
                centers[3] = ui.add(egui::DragValue::new(&mut 12.5)).rect.center();
                centers[4] = segment_group(ui, |ui| {
                    let selected = ui.add(egui::Button::new("Along length").selected(true));
                    let _ = ui.button("Across");
                    selected.rect.center()
                });
            });
            for center in centers {
                assert!(
                    output.shapes.iter().any(|shape| {
                        matches!(&shape.shape, egui::Shape::Rect(rect)
                        if rect.rect.contains(center)
                            && rect.corner_radius == egui::CornerRadius::same(8)
                            && rect.stroke.color == colors.border)
                    }),
                    "Missing control outline in {theme:?}"
                );
            }
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect)
                    if rect.rect.contains(centers[4]) && rect.fill == colors.subtle && rect.stroke == Stroke::NONE)
            }));
        }
    }
}
