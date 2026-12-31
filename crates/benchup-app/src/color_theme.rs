//! Color themes for the interface. Light and dark mode stay a separate
//! preference, and each mode has its own theme setting. Every theme therefore
//! provides a light and a dark variant.
use crate::theme::{ACCENT, BORDER, CANVAS, GREEN, INK, MUTED, PAPER, Palette};
use eframe::egui::{self, Color32};

/// The theme of both modes until the user chooses another one. This is the only
/// line to edit in order to ship a different default.
pub(crate) const DEFAULT_THEME: ColorTheme = ColorTheme::Workshop;

/// Saved by name. A missing or unknown name selects the default theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(from = "String", into = "String")]
pub(crate) enum ColorTheme {
    Original,
    BenchUp,
    Workshop,
    Blueprint,
    Forest,
    Plum,
}

impl Default for ColorTheme {
    fn default() -> Self {
        DEFAULT_THEME
    }
}

impl ColorTheme {
    pub(crate) const ALL: [Self; 6] = [
        Self::Original, Self::BenchUp, Self::Workshop, Self::Blueprint, Self::Forest, Self::Plum,
    ];

    fn name(self) -> &'static str {
        match self {
            // Keep the original key so saved choices retain their colors after the rename.
            Self::Original => "benchup",
            Self::BenchUp => "benchup-red",
            Self::Workshop => "workshop",
            Self::Blueprint => "blueprint",
            Self::Forest => "forest",
            Self::Plum => "plum",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Original => benchup_core::tr!("settings.theme_default"),
            Self::BenchUp => benchup_core::tr!("start.brand"),
            Self::Workshop => benchup_core::tr!("settings.theme_workshop"),
            Self::Blueprint => benchup_core::tr!("settings.theme_blueprint"),
            Self::Forest => benchup_core::tr!("settings.theme_forest"),
            Self::Plum => benchup_core::tr!("settings.theme_plum"),
        }
    }
}

impl From<String> for ColorTheme {
    fn from(name: String) -> Self {
        Self::ALL
            .into_iter()
            .find(|theme| theme.name() == name)
            .unwrap_or_default()
    }
}

impl From<ColorTheme> for String {
    fn from(theme: ColorTheme) -> Self {
        theme.name().into()
    }
}

/// The themes chosen for light and dark mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColorThemes {
    pub light: ColorTheme,
    pub dark: ColorTheme,
}

impl ColorThemes {
    pub(crate) fn both(theme: ColorTheme) -> Self {
        Self { light: theme, dark: theme }
    }

    pub(crate) fn of_mode(self, dark: bool) -> ColorTheme {
        if dark { self.dark } else { self.light }
    }

    /// The themes in use by `ctx`. Saved preferences are applied between
    /// frames, so one frame never mixes two themes. A context without themes,
    /// such as the one that renders drawings, keeps the original colors.
    pub(crate) fn active(ctx: &egui::Context) -> Self {
        ctx.data(|data| data.get_temp(Self::id()))
            .unwrap_or(Self::both(ColorTheme::Original))
    }

    /// Only records the themes. Use `theme::set_color_themes` for a context
    /// that shows widgets, because its egui styles must change too.
    pub(crate) fn store(self, ctx: &egui::Context) {
        ctx.data_mut(|data| data.insert_temp(Self::id(), self));
    }

    fn id() -> egui::Id {
        egui::Id::unique("benchup.color_themes")
    }
}

/// A color theme in light or dark mode: everything the palettes depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Appearance {
    pub theme: ColorTheme,
    pub dark: bool,
}

impl Appearance {
    pub(crate) fn of(ctx: &egui::Context) -> Self {
        Self::with_visuals(ctx, &ctx.global_style().visuals)
    }

    /// A `Ui` can override the light or dark visuals of its context.
    pub(crate) fn for_ui(ui: &egui::Ui) -> Self {
        Self::with_visuals(ui.ctx(), ui.visuals())
    }

    pub(crate) fn with_visuals(ctx: &egui::Context, visuals: &egui::Visuals) -> Self {
        let dark = visuals.dark_mode;
        Self {
            theme: ColorThemes::active(ctx).of_mode(dark),
            dark,
        }
    }

    /// The original colors, which ignore the chosen theme.
    pub(crate) fn original(dark: bool) -> Self {
        Self {
            theme: ColorTheme::Original,
            dark,
        }
    }

    /// Model edges and exported geometry look the same in every color theme.
    pub(crate) fn for_model(self) -> Self {
        Self::original(self.dark)
    }

    /// Paint in `ctx` with this theme, for offscreen contexts of a single mode.
    pub(crate) fn store(self, ctx: &egui::Context) {
        ColorThemes::both(self.theme).store(ctx);
    }
}

/// Tests that predate color themes describe the original one.
#[cfg(test)]
impl From<bool> for Appearance {
    fn from(dark: bool) -> Self {
        Self::original(dark)
    }
}

/// Large areas behind panels and cards, which no `Palette` role describes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Surfaces {
    pub header: Color32,
    /// Behind the cards of a report, the estimate and the plan.
    pub report: Color32,
    /// Behind the templates of the Start page.
    pub start: Color32,
    pub estimate: Color32,
    pub estimate_card: Color32,
    pub plan: Color32,
    pub plan_preview: Color32,
    /// Around the sheets of paper in Drawings.
    pub desk: Color32,
}

impl Surfaces {
    pub(crate) fn for_ui(ui: &egui::Ui) -> Self {
        Self::new(Appearance::for_ui(ui))
    }

    pub(crate) fn new(appearance: Appearance) -> Self {
        let colors = Palette::new(appearance);
        match (appearance.theme, appearance.dark) {
            (ColorTheme::Original, false) => Self {
                header: Color32::from_gray(235),
                report: colors.canvas,
                start: colors.canvas,
                estimate: colors.canvas,
                estimate_card: colors.surface,
                plan: Color32::from_rgb(246, 245, 242),
                plan_preview: Color32::from_rgb(237, 236, 229),
                desk: Color32::from_rgb(232, 229, 224),
            },
            (ColorTheme::Original, true) => Self {
                header: colors.canvas,
                report: colors.paper.lerp_to_gamma(Color32::BLACK, 0.24),
                start: colors.canvas,
                estimate: colors.paper,
                estimate_card: colors.surface,
                plan: colors.canvas,
                plan_preview: colors.paper,
                desk: colors.canvas,
            },
            (ColorTheme::BenchUp | ColorTheme::Blueprint | ColorTheme::Forest | ColorTheme::Plum, dark) => Self {
                header: colors.paper,
                report: colors.canvas,
                start: colors.canvas,
                estimate: colors.canvas,
                estimate_card: colors.surface,
                plan: colors.canvas,
                plan_preview: colors.hovered,
                desk: colors.canvas.lerp_to_gamma(Color32::BLACK, if dark { 0.18 } else { 0.04 }),
            },
            (ColorTheme::Workshop, dark) => {
                let page = workshop_background(dark);
                let card = if dark { colors.paper } else { colors.surface };
                Self {
                    header: card,
                    report: page,
                    start: page,
                    estimate: page,
                    estimate_card: card,
                    plan: page,
                    plan_preview: if dark {
                        colors.surface
                    } else {
                        Color32::from_rgb(236, 234, 230)
                    },
                    desk: if dark {
                        Color32::from_rgb(18, 17, 14)
                    } else {
                        Color32::from_rgb(233, 231, 226)
                    },
                }
            }
        }
    }
}

/// The page behind panels, also used by the default viewport background.
fn workshop_background(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(25, 24, 20)
    } else {
        Color32::from_rgb(245, 244, 241)
    }
}

/// Background for viewports where the user has not chosen a color.
pub(crate) fn viewport_background(appearance: Appearance) -> Option<[u8; 3]> {
    match (appearance.theme, appearance.dark) {
        (ColorTheme::Original, _) => None,
        (ColorTheme::Workshop, false) => Some([245, 244, 241]),
        // One step above the page, so the model stays separate from the panels.
        (ColorTheme::Workshop, true) => Some([31, 30, 26]),
        _ => {
            let canvas = Palette::new(appearance).canvas;
            Some([canvas.r(), canvas.g(), canvas.b()])
        }
    }
}

/// Colors at the center and at the edges of the default viewport background.
pub(crate) fn viewport_glow(appearance: Appearance) -> Option<[Color32; 2]> {
    match (appearance.theme, appearance.dark) {
        (ColorTheme::Original, _) => None,
        (ColorTheme::Workshop, false) => {
            Some([Color32::from_rgb(251, 251, 250), Color32::from_rgb(236, 234, 230)])
        }
        (ColorTheme::Workshop, true) => {
            Some([Color32::from_rgb(42, 40, 35), Color32::from_rgb(20, 19, 16)])
        }
        _ => {
            let colors = Palette::new(appearance);
            let shade = if appearance.dark { 0.23 } else { 0.04 };
            Some([colors.surface, colors.canvas.lerp_to_gamma(Color32::BLACK, shade)])
        }
    }
}

pub(crate) fn interface_palette(theme: ColorTheme, dark: bool) -> Palette {
    match (theme, dark) {
        (ColorTheme::Workshop, _) => workshop_palette(dark),
        (ColorTheme::Original, true) => Palette {
            ink: Color32::from_rgb(229, 234, 226),
            accent: Color32::from_rgb(246, 142, 125),
            muted: Color32::from_rgb(174, 181, 191),
            border: Color32::from_rgb(65, 77, 67),
            paper: Color32::from_rgb(30, 37, 32),
            canvas: Color32::from_rgb(39, 47, 41),
            surface: Color32::from_rgb(35, 43, 37),
            green: Color32::from_rgb(143, 187, 151),
            hovered: Color32::from_rgb(51, 64, 53),
        },
        (ColorTheme::Original, false) => Palette {
            ink: INK,
            accent: ACCENT,
            muted: MUTED,
            border: BORDER,
            paper: PAPER,
            canvas: CANVAS,
            surface: Color32::WHITE,
            green: GREEN,
            hovered: Color32::from_rgb(235, 239, 229),
        },
        // The logo's ivory and salmon pair with a deeper version of its red
        // for small text on light surfaces.
        (ColorTheme::BenchUp, false) => Palette {
            ink: Color32::from_rgb(57, 31, 29),
            accent: Color32::from_rgb(174, 45, 31),
            muted: Color32::from_rgb(108, 79, 75),
            border: Color32::from_rgb(233, 202, 191),
            paper: Color32::from_rgb(255, 249, 242),
            canvas: Color32::from_rgb(248, 234, 229),
            surface: Color32::from_rgb(255, 252, 250),
            green: Color32::from_rgb(44, 105, 77),
            hovered: Color32::from_rgb(255, 237, 230),
        },
        (ColorTheme::BenchUp, true) => Palette {
            ink: Color32::from_rgb(255, 242, 235),
            accent: Color32::from_rgb(242, 163, 139),
            muted: Color32::from_rgb(223, 185, 176),
            border: Color32::from_rgb(103, 62, 56),
            paper: Color32::from_rgb(46, 27, 26),
            canvas: Color32::from_rgb(32, 19, 18),
            surface: Color32::from_rgb(60, 37, 35),
            green: Color32::from_rgb(149, 216, 174),
            hovered: Color32::from_rgb(70, 42, 40),
        },
        (ColorTheme::Blueprint, false) => Palette {
            ink: Color32::from_rgb(19, 46, 73),
            accent: Color32::from_rgb(20, 93, 166),
            muted: Color32::from_rgb(72, 94, 116),
            border: Color32::from_rgb(198, 215, 230),
            paper: Color32::from_rgb(245, 249, 254),
            canvas: Color32::from_rgb(232, 241, 250),
            surface: Color32::from_rgb(252, 253, 255),
            green: Color32::from_rgb(35, 112, 80),
            hovered: Color32::from_rgb(223, 237, 251),
        },
        (ColorTheme::Blueprint, true) => Palette {
            ink: Color32::from_rgb(226, 241, 255),
            accent: Color32::from_rgb(129, 201, 255),
            muted: Color32::from_rgb(171, 197, 222),
            border: Color32::from_rgb(51, 79, 108),
            paper: Color32::from_rgb(19, 38, 60),
            canvas: Color32::from_rgb(14, 27, 43),
            surface: Color32::from_rgb(28, 50, 75),
            green: Color32::from_rgb(137, 213, 181),
            hovered: Color32::from_rgb(35, 61, 88),
        },
        (ColorTheme::Forest, false) => Palette {
            ink: Color32::from_rgb(22, 58, 49),
            accent: Color32::from_rgb(0, 105, 88),
            muted: Color32::from_rgb(64, 95, 86),
            border: Color32::from_rgb(191, 216, 205),
            paper: Color32::from_rgb(242, 249, 244),
            canvas: Color32::from_rgb(229, 242, 235),
            surface: Color32::from_rgb(249, 255, 251),
            green: Color32::from_rgb(50, 112, 66),
            hovered: Color32::from_rgb(220, 239, 229),
        },
        (ColorTheme::Forest, true) => Palette {
            ink: Color32::from_rgb(226, 247, 233),
            accent: Color32::from_rgb(112, 225, 183),
            muted: Color32::from_rgb(165, 205, 189),
            border: Color32::from_rgb(51, 86, 74),
            paper: Color32::from_rgb(18, 44, 37),
            canvas: Color32::from_rgb(13, 32, 27),
            surface: Color32::from_rgb(27, 56, 47),
            green: Color32::from_rgb(159, 213, 143),
            hovered: Color32::from_rgb(34, 67, 56),
        },
        (ColorTheme::Plum, false) => Palette {
            ink: Color32::from_rgb(64, 36, 63),
            accent: Color32::from_rgb(132, 51, 105),
            muted: Color32::from_rgb(105, 77, 104),
            border: Color32::from_rgb(223, 203, 223),
            paper: Color32::from_rgb(252, 246, 251),
            canvas: Color32::from_rgb(245, 235, 245),
            surface: Color32::from_rgb(255, 251, 255),
            green: Color32::from_rgb(59, 112, 76),
            hovered: Color32::from_rgb(241, 225, 240),
        },
        (ColorTheme::Plum, true) => Palette {
            ink: Color32::from_rgb(249, 233, 250),
            accent: Color32::from_rgb(251, 167, 219),
            muted: Color32::from_rgb(213, 181, 214),
            border: Color32::from_rgb(90, 61, 89),
            paper: Color32::from_rgb(48, 30, 48),
            canvas: Color32::from_rgb(33, 21, 35),
            surface: Color32::from_rgb(64, 41, 64),
            green: Color32::from_rgb(168, 214, 174),
            hovered: Color32::from_rgb(75, 50, 75),
        },
    }
}

fn workshop_palette(dark: bool) -> Palette {
    if dark {
        Palette {
            ink: Color32::from_rgb(236, 231, 220),
            accent: Color32::from_rgb(255, 125, 97),
            muted: Color32::from_rgb(170, 164, 151),
            border: Color32::from_rgb(52, 50, 43),
            paper: Color32::from_rgb(34, 33, 28),
            canvas: Color32::from_rgb(43, 42, 36),
            surface: Color32::from_rgb(40, 39, 33),
            green: Color32::from_rgb(146, 201, 161),
            hovered: Color32::from_rgb(48, 47, 40),
        }
    } else {
        Palette {
            ink: Color32::from_rgb(29, 33, 38),
            accent: Color32::from_rgb(214, 59, 50),
            // Slightly darker than the prototype, so small text keeps a
            // contrast of 4.5:1 on every surface.
            muted: Color32::from_rgb(98, 103, 109),
            border: Color32::from_rgb(232, 229, 223),
            paper: Color32::from_rgb(251, 250, 248),
            canvas: Color32::from_rgb(245, 244, 241),
            surface: Color32::WHITE,
            green: Color32::from_rgb(62, 122, 82),
            hovered: Color32::from_rgb(243, 241, 237),
        }
    }
}

/// Fill of selected rows and tools.
pub(crate) fn workshop_selected(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(59, 38, 33)
    } else {
        Color32::from_rgb(251, 233, 230)
    }
}

/// Fill, text and keycaps of the tool hint. It lets the model show through a little.
pub(crate) fn workshop_hint(dark: bool) -> [Color32; 3] {
    if dark {
        [
            Color32::from_rgba_unmultiplied(58, 55, 47, 242),
            Color32::from_rgb(236, 231, 220),
            Color32::from_white_alpha(31),
        ]
    } else {
        [
            Color32::from_rgba_unmultiplied(29, 33, 38, 219),
            Color32::from_rgb(233, 234, 236),
            Color32::from_white_alpha(36),
        ]
    }
}

/// Border, subtle fill and hover fill of buttons and fields.
pub(crate) fn workshop_controls(dark: bool) -> [Color32; 3] {
    if dark {
        [
            Color32::from_rgb(70, 67, 58),
            Color32::from_rgb(59, 57, 49),
            Color32::from_rgb(51, 49, 41),
        ]
    } else {
        [
            Color32::from_rgb(217, 213, 205),
            Color32::from_rgb(245, 244, 241),
            Color32::from_rgb(239, 237, 232),
        ]
    }
}

/// Major and minor grid lines.
pub(crate) fn workshop_grid(dark: bool) -> [Color32; 2] {
    if dark {
        [Color32::from_rgb(91, 87, 75), Color32::from_rgb(66, 63, 54)]
    } else {
        [Color32::from_rgb(168, 162, 148), Color32::from_rgb(196, 191, 179)]
    }
}

/// Visuals that the original theme leaves at egui's neutral values.
pub(crate) fn interface_visuals(
    visuals: &mut egui::Visuals,
    theme: ColorTheme,
    colors: Palette,
    border: Color32,
) {
    let dark = visuals.dark_mode;
    let (link, warning, error) = if dark {
        (
            Color32::from_rgb(157, 187, 227),
            Color32::from_rgb(240, 191, 99),
            if theme == ColorTheme::Workshop {
                Color32::from_rgb(255, 143, 133)
            } else {
                // The tinted selection fills need a brighter error label.
                Color32::from_rgb(255, 165, 154)
            },
        )
    } else {
        (
            Color32::from_rgb(60, 95, 143),
            Color32::from_rgb(138, 86, 8),
            Color32::from_rgb(179, 38, 30),
        )
    };
    visuals.hyperlink_color = if theme == ColorTheme::Workshop { link } else { colors.accent };
    visuals.warn_fg_color = warning;
    visuals.error_fg_color = error;
    visuals.code_bg_color = colors.canvas;
    visuals.window_stroke.color = border;
}

/// Only the original theme keeps the message colors supplied by the caller.
pub(crate) fn error_text(ui: &egui::Ui, default: Color32) -> Color32 {
    match Appearance::for_ui(ui).theme {
        ColorTheme::Original => default,
        _ => ui.visuals().error_fg_color,
    }
}

pub(crate) fn warning_text(ui: &egui::Ui, default: Color32) -> Color32 {
    match Appearance::for_ui(ui).theme {
        ColorTheme::Original => default,
        _ => ui.visuals().warn_fg_color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;
    use crate::theme::{ControlPalette, GridPalette, PartsTextColors};

    fn appearance(theme: ColorTheme, dark: bool) -> Appearance {
        Appearance { theme, dark }
    }

    fn rgb(color: Color32) -> [u8; 3] {
        assert_eq!(color.a(), 255);
        [color.r(), color.g(), color.b()]
    }

    fn mode(dark: bool) -> egui::Theme {
        if dark { egui::Theme::Dark } else { egui::Theme::Light }
    }

    /// Run `check` in a context that shows the given theme.
    fn with_ui(theme: ColorTheme, dark: bool, mut check: impl FnMut(&egui::Ui)) {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx.set_theme(mode(dark));
        crate::theme::set_color_themes(&ctx, ColorThemes::both(theme));
        ctx.run_test_ui(egui::RawInput::default(), |ui| check(ui));
    }

    #[test]
    fn default_theme_keeps_the_colors_from_before_themes_existed() {
        struct Expected {
            palette: [[u8; 3]; 9],
            controls: [[u8; 3]; 3],
            selected: [u8; 3],
            grid: [[u8; 3]; 2],
            surfaces: [[u8; 3]; 8],
            link: [u8; 3],
            viewport: [u8; 3],
        }
        for (dark, expected) in [
            (
                false,
                Expected {
                    palette: [
                        [39, 53, 46],
                        [217, 72, 54],
                        [104, 111, 124],
                        [225, 228, 220],
                        [250, 251, 247],
                        [240, 242, 234],
                        [255, 255, 255],
                        [78, 120, 91],
                        [235, 239, 229],
                    ],
                    controls: [[218, 211, 201], [245, 244, 241], [237, 235, 231]],
                    selected: [223, 231, 225],
                    grid: [[161, 168, 148], [188, 194, 175]],
                    surfaces: [
                        [235, 235, 235],
                        [240, 242, 234],
                        [240, 242, 234],
                        [240, 242, 234],
                        [255, 255, 255],
                        [246, 245, 242],
                        [237, 236, 229],
                        [232, 229, 224],
                    ],
                    link: rgb(egui::Visuals::light().hyperlink_color),
                    viewport: [244, 243, 241],
                },
            ),
            (
                true,
                Expected {
                    palette: [
                        [229, 234, 226],
                        [246, 142, 125],
                        [174, 181, 191],
                        [65, 77, 67],
                        [30, 37, 32],
                        [39, 47, 41],
                        [35, 43, 37],
                        [143, 187, 151],
                        [51, 64, 53],
                    ],
                    controls: [[82, 91, 88], [60, 68, 65], [48, 56, 53]],
                    selected: [63, 80, 67],
                    grid: [[83, 96, 83], [61, 72, 61]],
                    surfaces: [
                        [39, 47, 41],
                        rgb(Color32::from_rgb(30, 37, 32).lerp_to_gamma(Color32::BLACK, 0.24)),
                        [39, 47, 41],
                        [30, 37, 32],
                        [35, 43, 37],
                        [39, 47, 41],
                        [30, 37, 32],
                        [39, 47, 41],
                    ],
                    link: rgb(egui::Visuals::dark().hyperlink_color),
                    viewport: [32; 3],
                },
            ),
        ] {
            with_ui(ColorTheme::Original, dark, |ui| {
                let p = Palette::for_ui(ui);
                let palette = [
                    p.ink, p.accent, p.muted, p.border, p.paper, p.canvas, p.surface, p.green,
                    p.hovered,
                ];
                assert_eq!(palette.map(rgb), expected.palette, "dark: {dark}");
                let c = ControlPalette::for_ui(ui);
                assert_eq!([c.border, c.subtle, c.hover].map(rgb), expected.controls);
                assert_eq!(rgb(c.selected), expected.selected);
                assert_eq!([c.ink, c.muted, c.surface], [p.ink, p.muted, p.surface]);
                let g = GridPalette::for_ui(ui);
                assert_eq!([g.major, g.minor].map(rgb), expected.grid);
                let s = Surfaces::for_ui(ui);
                let surfaces = [
                    s.header, s.report, s.start, s.estimate, s.estimate_card, s.plan,
                    s.plan_preview, s.desk,
                ];
                assert_eq!(surfaces.map(rgb), expected.surfaces, "dark: {dark}");

                let visuals = ui.visuals();
                let base = match dark {
                    true => egui::Visuals::dark(),
                    false => egui::Visuals::light(),
                };
                assert_eq!(rgb(visuals.hyperlink_color), expected.link);
                assert_eq!(visuals.warn_fg_color, base.warn_fg_color);
                assert_eq!(visuals.error_fg_color, base.error_fg_color);
                assert_eq!(visuals.code_bg_color, base.code_bg_color);
                assert_eq!(visuals.window_stroke, base.window_stroke);
                assert_eq!(visuals.panel_fill, p.paper);
                assert_eq!(visuals.selection.bg_fill, c.selected);
                assert_eq!(error_text(ui, Color32::RED), Color32::RED);
                assert_eq!(warning_text(ui, Color32::YELLOW), Color32::YELLOW);
                let display = benchup_core::DisplaySettings::default();
                assert_eq!(
                    crate::environment::for_theme(&display, Appearance::for_ui(ui)).background,
                    expected.viewport
                );
            });
        }
    }

    #[test]
    fn benchup_uses_the_logo_colors_and_red_accents_in_both_modes() {
        let light = interface_palette(ColorTheme::BenchUp, false);
        let dark = interface_palette(ColorTheme::BenchUp, true);
        assert_eq!(rgb(light.paper), [255, 249, 242]);
        assert_eq!(rgb(dark.accent), [242, 163, 139]);
        for palette in [light, dark] {
            assert!(palette.accent.r() > palette.accent.g());
            assert!(palette.accent.r() > palette.accent.b());
        }
    }

    #[test]
    fn themed_text_is_readable_on_every_surface() {
        // WCAG relative luminance.
        fn luminance(color: Color32) -> f32 {
            let [r, g, b, _] = egui::Rgba::from(color).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        fn contrast(a: Color32, b: Color32) -> f32 {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        }
        for (theme, dark) in ColorTheme::ALL.into_iter()
            .filter(|theme| *theme != ColorTheme::Original)
            .flat_map(|theme| [false, true].map(|dark| (theme, dark)))
        {
            with_ui(theme, dark, |ui| {
                let p = Palette::for_ui(ui);
                let c = ControlPalette::for_ui(ui);
                let s = Surfaces::for_ui(ui);
                let [r, g, b] = viewport_background(Appearance::for_ui(ui)).unwrap();
                let backgrounds = [
                    p.paper, p.canvas, p.surface, p.hovered, c.selected, c.subtle, c.hover,
                    s.header, s.report, s.start, s.estimate, s.estimate_card, s.plan,
                    s.plan_preview, s.desk, Color32::from_rgb(r, g, b),
                ];
                let visuals = ui.visuals();
                let texts = [
                    ("ink", p.ink),
                    ("muted", p.muted),
                    ("parts", PartsTextColors::for_ui(ui).muted),
                    ("weak", visuals.weak_text_color()),
                    ("link", visuals.hyperlink_color),
                    ("warning", visuals.warn_fg_color),
                    ("error", visuals.error_fg_color),
                ];
                for (name, text) in texts {
                    for background in backgrounds {
                        let ratio = contrast(text, background);
                        assert!(ratio >= 4.5, "{theme:?} {name} on {background:?}, dark {dark}: {ratio}");
                    }
                }
                let (text, background) = crate::theme::warning_colors(dark);
                let background = p.paper.blend(background);
                assert!(contrast(text, background) >= 4.5);
            });
        }
    }

    #[test]
    fn themes_have_distinct_panels_and_preserve_custom_viewport_colors() {
        let custom = benchup_core::DisplaySettings {
            background: [97, 111, 105],
            ..Default::default()
        };
        let mut panels = std::collections::BTreeSet::new();
        for theme in ColorTheme::ALL {
            for dark in [false, true] {
                let appearance = appearance(theme, dark);
                assert!(panels.insert(rgb(Palette::new(appearance).paper)));
                let display = crate::environment::for_theme(&custom, appearance);
                assert_eq!(display.background, custom.background);
                assert_eq!(appearance.for_model(), Appearance::original(dark));
            }
        }
    }

    #[test]
    fn themes_are_saved_by_name_and_unknown_names_use_the_default() {
        for theme in ColorTheme::ALL {
            let saved = serde_json::to_string(&theme).unwrap();
            assert_eq!(serde_json::from_str::<ColorTheme>(&saved).unwrap(), theme);
        }
        assert_eq!(serde_json::to_string(&ColorTheme::Workshop).unwrap(), "\"workshop\"");
        for name in ["", "midnight", "Workshop "] {
            assert_eq!(ColorTheme::from(name.to_owned()), DEFAULT_THEME);
        }
    }

    #[test]
    fn switching_replaces_the_colors_of_both_modes_and_keeps_other_style_settings() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx.all_styles_mut(|style| style.animation_time = 0.5);
        let original = [egui::Theme::Light, egui::Theme::Dark].map(|mode| ctx.style_of(mode));
        for theme in ColorTheme::ALL {
            crate::theme::set_color_themes(&ctx, ColorThemes::both(theme));
            for (dark, original) in [false, true].into_iter().zip(&original) {
                let style = ctx.style_of(mode(dark));
                let colors = Palette::new(appearance(theme, dark));
                assert_eq!(style.visuals.panel_fill, colors.paper);
                assert_eq!(style.visuals.override_text_color, Some(colors.ink));
                assert_eq!(style.visuals.dark_mode, dark);
                assert_eq!(style.animation_time, 0.5);
                assert_eq!(style == *original, theme == ColorTheme::Original);
            }
        }
    }

    #[test]
    fn light_and_dark_mode_use_their_own_theme() {
        use ColorTheme::{BenchUp, Original};
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for (light, dark) in [(BenchUp, Original), (Original, BenchUp)] {
            crate::theme::set_color_themes(&ctx, ColorThemes { light, dark });
            for (is_dark, theme) in [(false, light), (true, dark)] {
                ctx.set_theme(mode(is_dark));
                ctx.run_test_ui(egui::RawInput::default(), |ui| {
                    let expected = Palette::new(appearance(theme, is_dark));
                    assert_eq!(Palette::for_ui(ui).paper, expected.paper);
                    assert_eq!(Palette::for_painter(ui.painter()).paper, expected.paper);
                    assert_eq!(ui.visuals().panel_fill, expected.paper);
                });
            }
        }
    }

    #[test]
    fn menus_and_selected_rows_follow_the_theme() {
        for theme in ColorTheme::ALL {
            for dark in [false, true] {
                with_ui(theme, dark, |ui| {
                    let (colors, controls) = (Palette::for_ui(ui), ControlPalette::for_ui(ui));
                    let mut menu = ui.style().as_ref().clone();
                    crate::menu::style(&mut menu);
                    assert_eq!(menu.visuals.window_fill, controls.surface);
                    assert_eq!(menu.visuals.window_stroke.color, colors.border);
                    assert_eq!(menu.visuals.widgets.hovered.weak_bg_fill, controls.hover);
                    assert_eq!(ui.visuals().selection.bg_fill, controls.selected);
                    // Warm red and plum selections have more red than green.
                    let red = controls.selected.r() > controls.selected.g();
                    assert_eq!(
                        red,
                        matches!(theme, ColorTheme::BenchUp | ColorTheme::Workshop | ColorTheme::Plum)
                    );
                });
            }
        }
    }

    #[test]
    fn cached_icons_follow_the_theme() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx.set_theme(egui::Theme::Dark);
        let mut colors = Vec::new();
        for theme in [ColorTheme::Original, ColorTheme::BenchUp, ColorTheme::Original] {
            crate::theme::set_color_themes(&ctx, ColorThemes::both(theme));
            let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::Vec2::splat(32.));
                crate::icons::ui_tool(ui.painter(), rect, benchup_core::Tool::Line);
            });
            let icon: std::collections::BTreeSet<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh),
                    _ => None,
                })
                .flat_map(|mesh| mesh.vertices.iter().map(|vertex| vertex.color.to_array()))
                .collect();
            assert!(!icon.is_empty());
            colors.push(icon);
        }
        assert_ne!(colors[0], colors[1]);
        assert_eq!(colors[0], colors[2]);
    }
}
