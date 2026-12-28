//! The shared look of menus, context menus, submenus and dropdown lists.
//!
//! Every popup takes its spacing, corners, shadow and hover from here, so a
//! change reaches the app menu, the context menus and the combo boxes at once.
use eframe::egui::{self, Popup};

/// Compact rows, still tall enough to aim at with a trackpad.
pub(crate) const ITEM_HEIGHT: f32 = 25.;
pub(crate) const ITEM_RADIUS: u8 = 7;
/// The row corners plus the margin around the rows, so both curves are concentric.
pub(crate) const MENU_RADIUS: u8 = 12;
const MENU_MARGIN: i8 = 5;

/// Style of a menu and of the submenus it opens.
pub(crate) fn style(style: &mut egui::Style) {
    // The colors come from the style itself, so menus follow the chosen theme.
    let fill = style.visuals.extreme_bg_color;
    let border = style.visuals.widgets.noninteractive.bg_stroke;
    egui::menu::menu_style(style);
    let spacing = &mut style.spacing;
    spacing.menu_margin = egui::Margin::same(MENU_MARGIN);
    spacing.item_spacing.y = 1.;
    spacing.interact_size.y = ITEM_HEIGHT;
    spacing.button_padding = egui::vec2(8., 3.);
    spacing.icon_width = 18.;
    spacing.icon_spacing = 10.;

    let visuals = &mut style.visuals;
    visuals.window_fill = fill;
    visuals.window_stroke = border;
    visuals.menu_corner_radius = egui::CornerRadius::same(MENU_RADIUS);
    visuals.popup_shadow = shadow(visuals.dark_mode);
    let widgets = &mut visuals.widgets;
    // The parent of an open submenu stays lit like the row under the pointer.
    widgets.open.weak_bg_fill = widgets.hovered.weak_bg_fill;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = egui::CornerRadius::same(ITEM_RADIUS);
    }
}

/// One wide, soft shadow. Dark surfaces need a denser one to separate from the canvas.
pub(crate) fn shadow(dark: bool) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 0,
        color: egui::Color32::from_black_alpha(if dark { 130 } else { 36 }),
    }
}

/// The menu surface for popups that hold a form instead of a list of commands.
pub(crate) fn frame(ui: &egui::Ui, margin: i8) -> egui::Frame {
    let mut menu = ui.style().as_ref().clone();
    style(&mut menu);
    egui::Frame::popup(&menu).inner_margin(margin)
}

/// A dropdown menu toggled by clicking `button`.
pub(crate) fn popup<'a>(button: &egui::Response) -> Popup<'a> {
    Popup::menu(button).gap(4.).style(style)
}

/// A context menu on secondary click, at the pointer.
pub(crate) fn context(response: &egui::Response, content: impl FnOnce(&mut egui::Ui)) {
    Popup::context_menu(response).style(style).show(content);
}

/// A button that opens a menu, for places without a toolbar of their own.
pub(crate) fn button(
    ui: &mut egui::Ui,
    button: egui::Button<'_>,
    close_behavior: egui::PopupCloseBehavior,
    content: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let response = ui.add(button);
    popup(&response)
        .close_behavior(close_behavior)
        .show(content);
    response
}

/// Stroked chevron that replaces egui's solid submenu triangle.
pub(crate) fn submenu_arrow() -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(8., 12.), |ui, args| {
        crate::icons::submenu_chevron(
            ui.painter(),
            args.rect.center(),
            args.fallback_text_color.gamma_multiply(0.65),
        );
    })
}

/// Add the shortcut of a command at the right edge, written for this platform.
pub(crate) fn with_shortcut<'a>(
    ctx: &egui::Context,
    button: egui::Button<'a>,
    modifiers: egui::Modifiers,
    key: egui::Key,
) -> egui::Button<'a> {
    button.shortcut_text(ctx.format_shortcut(&egui::KeyboardShortcut::new(modifiers, key)))
}
