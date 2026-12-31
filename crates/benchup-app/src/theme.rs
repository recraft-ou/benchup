use crate::color_theme::{self, Appearance, ColorTheme, ColorThemes};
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
pub(crate) const CHECK_FOCUS: Color32 = Color32::from_rgb(22, 124, 246);
pub(crate) const CHECK_TINT: Color32 = Color32::from_rgb(103, 185, 255);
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

pub(crate) fn warning_card<R>(ui: &mut egui::Ui, message: &str, footer: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let (text, background) = warning_colors(ui.visuals().dark_mode);
    let warning = ui.visuals().warn_fg_color;
    egui::Frame::new()
        .fill(background)
        .stroke(Stroke::new(1., warning.gamma_multiply(0.65)))
        .corner_radius(8)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (bounds, _) = ui.allocate_exact_size(egui::Vec2::splat(24.), egui::Sense::hover());
                crate::icons::sized_line_icon(ui.painter(), bounds.center(), "warning", warning, 28.);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(message)
                            .semibold()
                            .color(text),
                    )
                    .wrap(),
                );
            });

            footer(ui)
        })
        .inner
}

const PREFERENCE_KEY: &str = "benchup.theme.v1";

/// The interface type scale, in points. PDF pages, printed drawings and text
/// placed in the model keep their own sizes.
pub(crate) mod text_size {
    /// Badges and initials inside small shapes.
    pub(crate) const TINY: f32 = 10.;
    /// Uppercase labels, units, captions and secondary lines in dense rows.
    pub(crate) const SMALL: f32 = 11.;
    /// Supporting text beside body text.
    pub(crate) const SECONDARY: f32 = 12.;
    pub(crate) const BODY: f32 = 13.;
    /// Card and group titles, and the project name.
    pub(crate) const SUBTITLE: f32 = 15.;
    /// Measurements that are edited in place.
    pub(crate) const VALUE: f32 = 16.;
    /// Page, dialog and selection titles.
    pub(crate) const TITLE: f32 = 18.;
    /// Headline numbers in reports.
    pub(crate) const FIGURE: f32 = 22.;
    pub(crate) const HEADING: f32 = 26.;
    pub(crate) const DISPLAY: f32 = 42.;
}

const INTER_MEDIUM: &str = "benchup.inter.medium";
const INTER_SEMIBOLD: &str = "benchup.inter.semibold";
const MEDIUM_WEIGHT: f32 = 500.;
const SEMIBOLD_WEIGHT: f32 = 600.;

/// Weight 500 for text that is painted with a `FontId`.
pub(crate) fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(INTER_MEDIUM.into()))
}

/// Weight 600 for text that is painted with a `FontId`.
pub(crate) fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(INTER_SEMIBOLD.into()))
}

/// The face of drawing sheets. It follows the exported page, not the interface.
pub(crate) fn print_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(PRINT_FONT.into()))
}

/// Font weights for rich text. egui's `strong()` only changes the color.
pub(crate) trait TextWeight {
    fn medium(self) -> Self;
    fn semibold(self) -> Self;
}

impl TextWeight for egui::RichText {
    fn medium(self) -> Self {
        self.variation(b"wght", MEDIUM_WEIGHT)
    }

    fn semibold(self) -> Self {
        self.variation(b"wght", SEMIBOLD_WEIGHT)
    }
}

pub(crate) fn semibold_text(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).size(size).semibold()
}

/// The small uppercase label above a group of rows, controls or columns.
pub(crate) fn section_label(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text.to_uppercase())
        .size(text_size::SMALL)
        .semibold()
        .extra_letter_spacing(0.06 * text_size::SMALL)
        .color(ControlPalette::for_ui(ui).muted)
}

/// A section label for a narrow cell. It gives up letter spacing and then a
/// little size before a long word would break.
pub(crate) fn section_label_within(ui: &egui::Ui, text: &str, width: f32) -> egui::RichText {
    const MINIMUM_SIZE: f32 = 9.;
    let upper = text.to_uppercase();
    let widest_word = |size: f32, spacing: f32| {
        upper
            .split_whitespace()
            .map(|word| {
                let galley =
                    ui.painter()
                        .layout_no_wrap(word.to_owned(), semibold(size), Color32::WHITE);
                galley.size().x + spacing * word.chars().count() as f32
            })
            .fold(0., f32::max)
    };
    let label = section_label(ui, text);
    if widest_word(text_size::SMALL, 0.06 * text_size::SMALL) <= width {
        return label;
    }
    let mut size = text_size::SMALL;
    while size > MINIMUM_SIZE && widest_word(size, 0.) > width {
        size -= 0.5;
    }
    label.extra_letter_spacing(0.).size(size)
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
}

impl Palette {
    /// Match A and B in the constraint sheet, its links and the temporary
    /// selection tint. Keep the reference distinct even in the Forest theme.
    pub(crate) fn constraint_roles(self) -> [Color32; 2] {
        let similar = self.accent.to_array().into_iter().zip(self.green.to_array())
            .all(|(a, b)| a.abs_diff(b) <= 50);
        [self.accent, if similar { self.ink } else { self.green }]
    }

    pub(crate) fn constraint_tints(self) -> [(Color32, f32); 2] {
        let [source, reference] = self.constraint_roles();
        [(source, 0.27), (reference, 0.22)]
    }

    pub fn sidebar_fill(ui: &egui::Ui) -> Color32 {
        let colors = Self::for_ui(ui);
        if ui.visuals().dark_mode {
            colors.paper
        } else {
            colors.surface
        }
    }

    pub fn for_ui(ui: &egui::Ui) -> Self {
        Self::new(Appearance::for_ui(ui))
    }

    pub fn for_painter(p: &egui::Painter) -> Self {
        Self::new(Appearance::of(p.ctx()))
    }

    /// Colors drawn on the model, which do not follow the color theme.
    pub(crate) fn for_model(ui: &egui::Ui) -> Self {
        Self::new(Appearance::for_ui(ui).for_model())
    }

    pub(crate) fn new(appearance: impl Into<Appearance>) -> Self {
        let Appearance { theme, dark } = appearance.into();
        color_theme::interface_palette(theme, dark)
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
    /// Fill of a selected row or tool.
    pub selected: Color32,
    /// Icon and label of the selected tool.
    pub selected_tool: Color32,
    /// Border of a focused, pressed or open control.
    pub focus: Color32,
    /// Soft ring around `focus`.
    pub focus_ring: Color32,
    pub primary_hover: Color32,
}

impl ControlPalette {
    pub(crate) fn for_ui(ui: &egui::Ui) -> Self {
        Self::new(Appearance::for_ui(ui))
    }

    pub(crate) fn new(appearance: impl Into<Appearance>) -> Self {
        let appearance = appearance.into();
        let dark = appearance.dark;
        let colors = Palette::new(appearance);
        // Workshop marks a selection in pale red, like the design it comes from.
        let selected = if appearance.theme == ColorTheme::Workshop {
            color_theme::workshop_selected(dark)
        } else if appearance.theme == ColorTheme::Original {
            colors.surface.lerp_to_gamma(colors.green, if dark { 0.26 } else { 0.18 })
        } else {
            colors.surface.lerp_to_gamma(colors.accent, if dark { 0.14 } else { 0.12 })
        };
        let [border, subtle, hover] = if appearance.theme == ColorTheme::Workshop {
            color_theme::workshop_controls(dark)
        } else if appearance.theme != ColorTheme::Original {
            [colors.border, colors.canvas, colors.hovered]
        } else if dark {
            [
                Color32::from_rgb(82, 91, 88),
                Color32::from_rgb(60, 68, 65),
                Color32::from_rgb(48, 56, 53),
            ]
        } else {
            [
                Color32::from_rgb(218, 211, 201),
                Color32::from_rgb(245, 244, 241),
                Color32::from_rgb(237, 235, 231),
            ]
        };
        Self {
            ink: colors.ink,
            muted: colors.muted,
            surface: colors.surface,
            border,
            hover_border: border.lerp_to_gamma(colors.muted, 0.55),
            subtle,
            hover,
            selected,
            selected_tool: if appearance.theme != ColorTheme::Original {
                colors.accent
            } else {
                colors.ink
            },
            focus: colors.ink,
            focus_ring: colors.ink.gamma_multiply(if dark { 0.22 } else { 0.14 }),
            primary_hover: if dark {
                colors.ink.lerp_to_gamma(Color32::WHITE, 0.18)
            } else {
                colors.ink.lerp_to_gamma(colors.muted, 0.22)
            },
        }
    }

    pub(crate) fn paint_focus(self, ui: &egui::Ui, response: &egui::Response, radius: u8) {
        if response.has_focus() || response.is_pointer_button_down_on() {
            self.paint_focus_at(ui.painter(), response.rect, radius);
        }
    }

    pub(crate) fn paint_focus_at(self, painter: &egui::Painter, rect: egui::Rect, radius: u8) {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(FOCUS_RING_WIDTH, self.focus_ring),
            egui::StrokeKind::Outside,
        );
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1., self.focus),
            egui::StrokeKind::Inside,
        );
    }

    /// The same ring for controls that are painted by a frame.
    pub(crate) fn frame_ring(self, state: WidgetState) -> egui::Shadow {
        if state != WidgetState::Active {
            return egui::Shadow::NONE;
        }
        egui::Shadow {
            offset: [0, 0],
            blur: 0,
            spread: FOCUS_RING_WIDTH as u8,
            color: self.focus_ring,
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
            let state = response.widget_state();
            frame.frame.stroke = self.outline(state);
            frame.frame.shadow = self.frame_ring(state);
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

const FOCUS_RING_WIDTH: f32 = 3.;
const CHECKED: &str = "benchup.checked";
const SELECT_BOX: &str = "benchup.select-box";
const BORDERLESS_SELECT_BOX: &str = "benchup.borderless-select-box";
const CHECK_FILL: Color32 = Color32::from_rgb(226, 53, 43);

struct ControlStyle;

impl StyleProvider<CheckboxStyle> for ControlStyle {
    fn style(&mut self, args: &StyleArgs<'_>) -> CheckboxStyle {
        let mut style: CheckboxStyle = DefaultStyle.style(args);
        let colors = ControlPalette::new(Appearance::with_visuals(args.ctx, &args.style.visuals));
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
    fn control_slider(&mut self, slider: egui::Slider<'_>) -> egui::Response;

    fn control_checkbox<'a>(
        &mut self,
        value: &'a mut bool,
        label: impl egui::IntoAtoms<'a> + 'a,
    ) -> egui::Response;
}

impl ControlUi for egui::Ui {
    fn control_slider(&mut self, slider: egui::Slider<'_>) -> egui::Response {
        self.scope(|ui| {
            // egui uses the inactive widget fill for both the rail and the idle
            // handle. Keep this local and outline the handle in the theme's ink.
            let fill = if ui.visuals().dark_mode {
                Color32::from_rgb(121, 133, 127)
            } else {
                let colors = Palette::for_ui(ui);
                ui.spacing_mut().slider_rail_height = 4.;
                // Tinted palettes need a lighter track to separate it from the ink outline.
                let mix = match Appearance::for_ui(ui).theme {
                    ColorTheme::Original | ColorTheme::Workshop => 0.18,
                    ColorTheme::BenchUp | ColorTheme::Blueprint | ColorTheme::Forest | ColorTheme::Plum => 0.24,
                };
                colors.muted.lerp_to_gamma(colors.surface, mix)
            };
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.bg_fill = fill;
            for state in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
            ] {
                state.fg_stroke.width = 2.;
            }
            ui.add(slider)
        })
        .inner
    }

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
        let colors = ControlPalette::new(Appearance::with_visuals(args.ctx, &args.style.visuals));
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
                .shadow(if borderless {
                    egui::Shadow::NONE
                } else {
                    colors.frame_ring(state)
                })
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
        if args.state == WidgetState::Active && layout.frame.stroke.width > 0. {
            layout.frame.shadow = colors.frame_ring(args.state);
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
            let colors = ControlPalette::new(Appearance::with_visuals(args.ctx, &args.style.visuals));
            style.atom_layout.frame = style
                .atom_layout
                .frame
                .shadow(colors.frame_ring(args.state))
                .apply_stroke_and_expansion_without_layout_shift(colors.outline(args.state), 0.);
        }
        style
    }
}

pub(crate) fn select_box<'a>(id_salt: impl egui::AsIdSalt) -> egui::ComboBox<'a> {
    egui::ComboBox::from_id_salt(id_salt)
        .with_class(SELECT_BOX)
        .popup_style(crate::menu::style.into())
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
        let Appearance { theme, dark } = Appearance::for_ui(ui);
        if theme == ColorTheme::Workshop {
            let [major, minor] = color_theme::workshop_grid(dark);
            Self { major, minor }
        } else if theme != ColorTheme::Original {
            let p = Palette::new(Appearance { theme, dark });
            Self {
                major: p.canvas.lerp_to_gamma(p.muted, 0.48),
                minor: p.canvas.lerp_to_gamma(p.muted, 0.28),
            }
        } else if dark {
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
const INTER_FONT: &str = "benchup.inter";
const ROBOTO_FONT: &str = "benchup.roboto";
const PRINT_FONT: &str = "benchup.print";

fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    // Inter replaces egui's text fonts. Its symbol fonts remain as fallbacks.
    let mut fallback = fonts.families[&FontFamily::Proportional].clone();
    fallback.retain(|font| font != "Ubuntu-Light");
    if let Some(font) = crate::fonts::cjk() {
        fonts.font_data.insert(CJK_FONT.into(), font.clone().into());
        fallback.push(CJK_FONT.into());
    }
    // PDF exports embed Roboto, so it also covers Greek and Cyrillic names here.
    fonts.font_data.insert(
        ROBOTO_FONT.into(),
        egui::FontData::from_static(crate::fonts::ROBOTO).into(),
    );
    fallback.push(ROBOTO_FONT.into());
    let mut print = fallback.clone();
    print.insert(0, "Ubuntu-Light".into());
    fonts.families.insert(print_font(0.).family, print);

    for (font, weight, families) in [
        // The default digits are tabular, so measurements need no other face.
        (
            INTER_FONT,
            None,
            vec![FontFamily::Proportional, FontFamily::Monospace],
        ),
        (INTER_MEDIUM, Some(MEDIUM_WEIGHT), vec![medium(0.).family]),
        (
            INTER_SEMIBOLD,
            Some(SEMIBOLD_WEIGHT),
            vec![semibold(0.).family],
        ),
    ] {
        let mut data = egui::FontData::from_static(crate::fonts::INTER);
        if let Some(weight) = weight {
            data.tweak.coords.push(b"wght", weight);
        }
        fonts.font_data.insert(font.into(), data.into());
        for family in families {
            let mut faces = fallback.clone();
            faces.insert(0, font.into());
            fonts.families.insert(family, faces);
        }
    }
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
                reload_fonts(&ctx);
                if crate::fonts::cjk_is_full() {
                    return;
                }
            }
            status.store(IDLE, Ordering::Relaxed);
        });
    }));
}

pub(crate) fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
}

/// Drawing sheets are rendered offscreen and keep their face when the interface
/// font changes, so existing sheets still fit their tables and title blocks.
pub(crate) fn install_print_fonts(ctx: &egui::Context) {
    let mut fonts = font_definitions();
    let print = fonts.families[&print_font(0.).family].clone();
    let mut mono = print.clone();
    mono.insert(0, "Hack".into());
    fonts.families.insert(FontFamily::Proportional, print);
    fonts.families.insert(FontFamily::Monospace, mono);
    ctx.set_fonts(fonts);
}

/// Installs newly loaded glyphs without swapping the faces a context uses.
#[cfg(any(target_arch = "wasm32", test))]
fn reload_fonts(ctx: &egui::Context) {
    let sheet = ctx.fonts(|fonts| {
        let families = &fonts.definitions().families;
        families[&FontFamily::Proportional] == families[&print_font(0.).family]
    });
    if sheet {
        install_print_fonts(ctx);
    } else {
        install_fonts(ctx);
    }
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    #[cfg(target_arch = "wasm32")]
    if !crate::fonts::cjk_is_full() {
        install_cjk_font_provider(ctx);
    }
    ctx.replace_widget_theme::<CheckboxStyle>(ControlStyle);
    ctx.replace_widget_theme::<ButtonStyle>(ControlStyle);
    ctx.replace_widget_theme::<TextEditStyle>(ControlStyle);
    let ColorThemes { light, dark } = ColorThemes::active(ctx);
    ctx.set_style_of(egui::Theme::Light, style(Appearance { theme: light, dark: false }));
    ctx.set_style_of(egui::Theme::Dark, style(Appearance { theme: dark, dark: true }));
    ctx.options_mut(|options| options.fallback_theme = egui::Theme::Light);
    ctx.set_theme(egui::ThemePreference::System);
}

/// Change the colors of `ctx` between frames. Light and dark mode, and any
/// other style setting, stay as they are.
pub(crate) fn set_color_themes(ctx: &egui::Context, themes: ColorThemes) {
    if ColorThemes::active(ctx) == themes {
        return;
    }
    themes.store(ctx);
    for (mode, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        let theme = themes.of_mode(dark);
        let visuals = style(Appearance { theme, dark }).visuals;
        ctx.style_mut_of(mode, |style| style.visuals = visuals);
    }
    ctx.request_repaint();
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

fn style(appearance: Appearance) -> egui::Style {
    let dark = appearance.dark;
    let colors = Palette::new(appearance);
    let controls = ControlPalette::new(appearance);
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
    visuals.selection.bg_fill = controls.selected;
    visuals.selection.stroke = Stroke::new(1., controls.focus);
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
    visuals.popup_shadow = crate::menu::shadow(dark);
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
    if appearance.theme != ColorTheme::Original {
        color_theme::interface_visuals(&mut visuals, appearance.theme, colors, controls.border);
    }
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8., 8.);
    style.spacing.button_padding = egui::vec2(10., 5.);
    style.spacing.interact_size = egui::vec2(32., 32.);
    style.spacing.icon_spacing = 6.;
    // A thin gray handle that only darkens under the pointer.
    style.spacing.scroll.bar_width = 8.;
    style.spacing.scroll.active_handle_opacity = 0.25;
    style.spacing.scroll.interact_handle_opacity = 0.5;
    for (text_style, size) in [
        (TextStyle::Small, text_size::SMALL),
        (TextStyle::Body, text_size::BODY),
        (TextStyle::Button, text_size::BODY),
        (TextStyle::Heading, text_size::TITLE),
    ] {
        style
            .text_styles
            .insert(text_style, FontId::proportional(size));
    }
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::monospace(text_size::SECONDARY),
    );
    style
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    fn laid_out_width(ctx: &egui::Context, text: egui::RichText) -> f32 {
        let mut width = 0.;
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            width = egui::WidgetText::from(text.clone())
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    TextStyle::Body,
                )
                .size()
                .x;
        });
        width
    }

    #[test]
    fn regular_medium_and_semibold_are_distinct_and_rich_text_matches_painted_text() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let text = || egui::RichText::new("Hamburgefonstiv").size(40.);
        let painted = [FontId::proportional(40.), medium(40.), semibold(40.)]
            .map(|font| laid_out_width(&ctx, text().font(font)));
        let rich =
            [text(), text().medium(), text().semibold()].map(|text| laid_out_width(&ctx, text));
        assert!(painted[0] + 1. < painted[1], "{painted:?}");
        assert!(painted[1] + 1. < painted[2], "{painted:?}");
        for (painted, rich) in painted.into_iter().zip(rich) {
            assert!((painted - rich).abs() < 0.1, "{painted} != {rich}");
        }
    }

    #[test]
    fn digits_share_one_width_in_every_interface_weight() {
        let ctx = egui::Context::default();
        apply(&ctx);
        for size in [text_size::SMALL, text_size::BODY, text_size::FIGURE] {
            for font in [
                FontId::proportional(size),
                FontId::monospace(size),
                medium(size),
                semibold(size),
            ] {
                let width = |digit: char| {
                    let text = digit.to_string().repeat(20);
                    laid_out_width(&ctx, egui::RichText::new(text).font(font.clone()))
                };
                let expected = width('0');
                for digit in '1'..='9' {
                    assert!((width(digit) - expected).abs() < 0.1, "{digit} in {font:?}");
                }
            }
        }
    }

    #[test]
    fn drawing_sheets_keep_their_own_faces() {
        // The test helper installs the interface fonts, so this runs without it.
        let width = |install: &dyn Fn(&egui::Context), font: FontId| {
            let ctx = egui::Context::default();
            install(&ctx);
            let measure = || {
                let mut width = 0.;
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let text = "Side elevation 1:20".to_owned();
                    let galley = ui
                        .painter()
                        .layout_no_wrap(text, font.clone(), Color32::BLACK);
                    width = galley.size().x;
                });
                output.textures_delta.clear();
                width
            };
            let first = measure();
            // Fonts that finish loading later leave the faces alone.
            if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&print_font(0.).family)) {
                reload_fonts(&ctx);
                assert_eq!(measure(), first);
            }
            first
        };
        // egui's stock faces, which sheets have always used.
        let stock = |ctx: &egui::Context| ctx.set_fonts(egui::FontDefinitions::default());
        for font in [FontId::proportional(20.), FontId::monospace(20.)] {
            let sheet = width(
                &|ctx| {
                    apply(ctx);
                    install_print_fonts(ctx);
                },
                font.clone(),
            );
            assert_eq!(sheet, width(&stock, font.clone()));
            assert_ne!(sheet, width(&apply, font));
        }
        // The on-screen paper preview uses the same face as the sheet.
        assert_eq!(
            width(&apply, print_font(20.)),
            width(&stock, FontId::proportional(20.))
        );
    }

    #[test]
    fn narrow_section_labels_shrink_before_breaking_a_word() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            let word = |width| {
                let label = section_label_within(ui, "Consommables / unité", width);
                let longest = egui::WidgetText::from(label).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Wrap),
                    width,
                    egui::TextStyle::Body,
                );
                longest
                    .rows
                    .iter()
                    .map(|row| row.text())
                    .collect::<Vec<_>>()
            };
            for width in [84., 90., 100., 110.] {
                assert!(
                    word(width).iter().any(|row| row.contains("CONSOMMABLES")),
                    "{width}: {:?}",
                    word(width)
                );
            }
        });
    }

    #[test]
    fn every_catalog_character_has_a_glyph_in_every_interface_weight() {
        use skrifa::MetadataProvider as _;
        let ctx = egui::Context::default();
        apply(&ctx);
        let _ = ctx.run_test_ui(egui::RawInput::default(), |_| {});
        let inter = skrifa::FontRef::new(crate::fonts::INTER).unwrap();
        let inter = inter.charmap();
        let catalogs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/i18n");
        let mut count = 0;
        for entry in std::fs::read_dir(catalogs).unwrap() {
            let path = entry.unwrap().path();
            let catalog = std::fs::read_to_string(&path).unwrap();
            let chinese = path.file_stem().unwrap() == "zh_CN";
            let messages: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&catalog).unwrap();
            let mut texts = Vec::new();
            for message in messages.values() {
                match message {
                    serde_json::Value::Object(forms) => {
                        texts.extend(forms.values().filter_map(|form| form.as_str()));
                    }
                    message => texts.extend(message.as_str()),
                }
            }
            count += 1;
            // Section labels are uppercase, so check both cases.
            let characters: std::collections::BTreeSet<_> = texts
                .iter()
                .flat_map(|text| {
                    text.chars()
                        .chain(text.chars().flat_map(char::to_uppercase))
                })
                .filter(|ch| !ch.is_control())
                .collect();
            for ch in characters {
                for font in [FontId::proportional(13.), medium(13.), semibold(13.)] {
                    assert!(
                        ctx.fonts_mut(|fonts| fonts.has_glyph(&font, ch)),
                        "{path:?} needs {ch:?} in {font:?}"
                    );
                }
                // Every catalog names Chinese in its own script.
                assert!(
                    chinese || ch >= '\u{2e80}' || inter.map(ch).is_some(),
                    "Inter needs {ch:?} for {path:?}; run scripts/subset_ui_font.py"
                );
            }
        }
        assert!(count >= 7);
    }

    #[test]
    fn inter_has_no_contextual_alternates() {
        // They would draw "->" as an arrow and the x in "10x20" as a
        // multiplication sign instead of the characters that were typed.
        use skrifa::raw::TableProvider as _;
        let inter = skrifa::FontRef::new(crate::fonts::INTER).unwrap();
        let features = inter.gsub().unwrap().feature_list().unwrap();
        for record in features.feature_records() {
            assert_ne!(record.feature_tag(), skrifa::Tag::new(b"calt"));
        }
    }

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

    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let [r, g, b, _] = egui::Rgba::from(color).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (luminance(a), luminance(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn slider_track_and_handle_contrast_in_both_themes() {
        for palette in ColorTheme::ALL {
            check_slider(palette, egui::Theme::Light, false);
            check_slider(palette, egui::Theme::Dark, true);
        }

        fn check_slider(palette: ColorTheme, theme: egui::Theme, dark: bool) {
            let ctx = egui::Context::default();
            apply(&ctx);
            set_color_themes(&ctx, ColorThemes::both(palette));
            ctx.set_theme(theme);
            let colors = Palette::new(Appearance { theme: palette, dark });
            let mut rail_size = egui::Vec2::ZERO;
            let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                let height = ui.spacing().slider_rail_height;
                rail_size = egui::vec2(ui.spacing().slider_width, if dark { height } else { 4. });
                let before = ui.visuals().widgets.inactive;
                ui.control_slider(egui::Slider::new(&mut 0.5, 0.0..=1.0));
                assert_eq!(ui.visuals().widgets.inactive, before);
                assert_eq!(ui.spacing().slider_rail_height, height);
            });
            let mut rects = Vec::new();
            for shape in &output.shapes {
                collect_rects(&shape.shape, &mut rects);
            }
            let rail = rects
                .iter()
                .find(|r| r.rect.size() == rail_size)
                .expect("slider track");
            let dark_fill = Color32::from_rgb(121, 133, 127);
            assert_eq!(rail.fill == dark_fill, dark);
            for background in [colors.paper, colors.surface, colors.canvas] {
                assert!(contrast(rail.fill, background) >= 3., "track on {palette:?} {theme:?}");
            }
            let handle = rects
                .iter()
                .find(|r| {
                    r.rect.contains(rail.rect.center())
                        && r.rect.height() > rail.rect.height()
                        && r.rect.width() < rail.rect.width()
                })
                .expect("slider handle");
            assert!(
                contrast(handle.stroke.color, rail.fill) >= 3.,
                "handle on {palette:?} {theme:?}"
            );
            assert!(handle.stroke.width >= 2.);
        }
    }

    #[test]
    fn focus_and_selection_colors_are_readable_and_never_red() {
        for dark in [false, true] {
            let (colors, controls) = (Palette::new(dark), ControlPalette::new(dark));
            assert_ne!(controls.focus, colors.accent);
            assert!(controls.selected.g() > controls.selected.r());
            assert!(contrast(controls.focus, controls.surface) > 4.5);
            assert!(contrast(controls.ink, controls.selected) > 4.5);
            let visuals = style(dark.into()).visuals;
            assert_eq!(visuals.selection.bg_fill, controls.selected);
            assert_eq!(visuals.selection.stroke.color, controls.focus);
        }
    }

    fn collect_rects<'a>(shape: &'a egui::Shape, rects: &mut Vec<&'a egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_rects(s, rects)),
            egui::Shape::Rect(rect) => rects.push(rect),
            _ => {}
        }
    }

    #[test]
    fn focused_fields_buttons_and_open_select_boxes_share_the_ink_border_and_ring() {
        for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
            for control in 0..4 {
                let ctx = egui::Context::default();
                apply(&ctx);
                ctx.set_theme(theme);
                let (colors, accent) = (ControlPalette::new(dark), Palette::new(dark).accent);
                let mut text = "Board".to_owned();
                let mut value = 12.5;
                let mut frame = |events, focus: bool| {
                    let mut center = egui::Pos2::ZERO;
                    let output = ctx.run_test_ui(
                        egui::RawInput {
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            let response = match control {
                                0 => ui.button("Save"),
                                1 => ui.text_edit_singleline(&mut text),
                                2 => ui.add(egui::DragValue::new(&mut value)),
                                _ => {
                                    select_box("material")
                                        .selected_text("Oak")
                                        .show_ui(ui, |ui| ui.label("Pine"))
                                        .response
                                }
                            };
                            center = response.rect.center();
                            if focus {
                                response.request_focus();
                            }
                        },
                    );
                    (output, center)
                };
                let (_, center) = frame(vec![], control < 3);
                if control == 3 {
                    let press = |pressed| egui::Event::PointerButton {
                        pos: center,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    };
                    frame(vec![egui::Event::PointerMoved(center), press(true)], false);
                    frame(vec![press(false)], false);
                    frame(vec![egui::Event::PointerGone], false);
                }
                let (output, center) = frame(vec![], false);
                let mut rects = Vec::new();
                for shape in &output.shapes {
                    collect_rects(&shape.shape, &mut rects);
                }
                rects.retain(|rect| rect.rect.contains(center));
                assert!(
                    rects
                        .iter()
                        .any(|rect| rect.stroke == Stroke::new(1., colors.focus)),
                    "control {control} has no focus border in {theme:?}: {rects:?}"
                );
                assert!(
                    rects.iter().any(|rect| rect.fill == colors.focus_ring),
                    "control {control} has no ring in {theme:?}: {rects:?}"
                );
                assert!(rects.iter().all(|rect| rect.stroke.color != accent));
            }
        }
    }
}
