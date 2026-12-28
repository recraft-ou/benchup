use super::egui;
use egui::menu::MenuState;
use egui::{Id, Key, PointerButton, Popup, PopupCloseBehavior, Response, Ui};
use std::time::Duration;

pub(super) const MENU_LEAVE_DELAY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Default)]
struct MenuHover {
    entered: bool,
    close_at: Option<f64>,
}

pub(super) fn pointer_in_menu(ctx: &egui::Context, popup_id: Id, pos: Option<egui::Pos2>) -> bool {
    let Some(layer) = pos.and_then(|pos| ctx.layer_id_at(pos)) else {
        return false;
    };
    let mut menu_id = popup_id;
    loop {
        if layer == egui::LayerId::new(egui::Order::Foreground, menu_id) {
            return true;
        }
        let Some(submenu_id) = MenuState::from_id(ctx, menu_id, |state| state.open_item) else {
            return false;
        };
        menu_id = submenu_id;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuPress {
    Held,
    Released,
}

impl MenuPress {
    fn id() -> Id {
        Id::unique("app_bar_menu_press_in_popup")
    }

    fn in_popup(ctx: &egui::Context) -> Option<Self> {
        ctx.data(|data| data.get_temp(Self::id()))
    }
}

pub(super) trait MenuItemResponse {
    fn menu_press_target(&self) -> Option<MenuPress>;

    fn menu_activated(&self) -> bool;
}

impl MenuItemResponse for Response {
    fn menu_press_target(&self) -> Option<MenuPress> {
        let press = MenuPress::in_popup(&self.ctx)?;
        let targeted = self.visible() && self.enabled() && self.container_contains_pointer();
        if targeted && press == MenuPress::Held {
            self.ctx.highlight_widget(self.id);
        }
        if self.highlighted() != (targeted && press == MenuPress::Held) {
            self.ctx.request_repaint();
        }
        targeted.then_some(press)
    }

    fn menu_activated(&self) -> bool {
        self.clicked() || self.menu_press_target() == Some(MenuPress::Released)
    }
}

pub(super) fn show_main_menu(response: &Response, content: impl FnOnce(&mut Ui)) {
    let ctx = &response.ctx;
    let popup_id = Popup::default_response_id(response);
    let held_id = popup_id.with("primary_held");
    let was_held = ctx.data(|data| data.get_temp::<bool>(held_id).unwrap_or(false));
    let primary = PointerButton::Primary;
    let (over_button, can_hover_open) = ctx.input(|input| {
        let pointer = &input.pointer;
        (
            pointer
                .hover_pos()
                .is_some_and(|pos| response.interact_rect.contains(pos)),
            input.focused
                && !input.key_pressed(Key::Escape)
                && !pointer.any_down()
                && !pointer.any_released(),
        )
    });
    // Open on entry so Escape can dismiss the menu with the pointer still over the logo.
    let was_over_button = ctx.data_mut(|data| {
        let previous = data.get_temp_mut_or_default::<bool>(popup_id.with("pointer_over_button"));
        std::mem::replace(previous, over_button)
    });
    let hover_open = over_button && !was_over_button && can_hover_open && response.hovered();
    let (pressed, released, down, click) = ctx.input(|input| {
        if !input.focused || input.key_pressed(Key::Escape) {
            return (false, false, false, false);
        }
        let pointer = &input.pointer;
        (
            pointer.button_pressed(primary),
            pointer.button_released(primary),
            pointer.button_down(primary),
            pointer.any_click(),
        )
    });
    let started = pressed && response.is_pointer_button_down_on();
    let held = down && (started || was_held);
    ctx.data_mut(|data| data.insert_temp(held_id, held));

    let clicked = response.clicked();
    // egui can award a click to the button just beyond its rectangle.
    let released_on_button =
        clicked || (was_held && released && response.container_contains_pointer());
    let press = if was_held && released && !released_on_button {
        Some(MenuPress::Released)
    } else {
        held.then_some(MenuPress::Held)
    };

    let popup = crate::menu::popup(response)
        .open_memory((started || clicked || hover_open).then_some(egui::SetOpenCommand::Bool(true)))
        // Check the whole menu tree for outside clicks after its submenus have been shown.
        .close_behavior(PopupCloseBehavior::IgnoreClicks)
        .show(|ui| {
            if let Some(press) = press {
                ui.data_mut(|data| data.insert_temp(MenuPress::id(), press));
            }
            content(ui);
            ui.data_mut(|data| data.remove::<MenuPress>(MenuPress::id()));
        });

    let hover_id = popup_id.with("hover_close");
    if popup.is_none() || !Popup::is_id_open(ctx, popup_id) {
        ctx.data_mut(|data| data.remove::<MenuHover>(hover_id));
        return;
    }

    let outside_click = !released_on_button
        && (click || press == Some(MenuPress::Released))
        && !pointer_in_menu(ctx, popup_id, ctx.input(|input| input.pointer.interact_pos()));
    let (pointer, now) = ctx.input(|input| (input.pointer.hover_pos(), input.time));
    let over_menu = pointer_in_menu(ctx, popup_id, pointer);
    let close_at = ctx.data_mut(|data| {
        let hover = data.get_temp_mut_or_default::<MenuHover>(hover_id);
        if over_button || over_menu {
            hover.entered |= can_hover_open;
            hover.close_at = None;
        } else if held {
            hover.close_at = None;
        } else if hover.entered {
            hover.close_at.get_or_insert(now + MENU_LEAVE_DELAY.as_secs_f64());
        }
        hover.close_at
    });
    if outside_click || close_at.is_some_and(|deadline| now >= deadline) {
        Popup::close_id(ctx, popup_id);
        ctx.data_mut(|data| data.remove::<MenuHover>(hover_id));
        ctx.request_repaint();
    } else if let Some(deadline) = close_at {
        ctx.request_repaint_after(Duration::from_secs_f64(deadline - now));
    }
}

pub(super) fn show_section(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    let button = egui::Button::new(title).right_text(crate::menu::submenu_arrow());
    egui::menu::SubMenuButton::from_button(button)
        .ui(ui, content)
        .0
        .menu_press_target();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn leaving_the_logo_and_menu_closes_after_a_grace_period() {
        let ctx = egui::Context::default();
        let frame = |time, pointer: Option<egui::Pos2>| {
            let mut button = None;
            let mut menu = None;
            ctx.run_test_ui(
                egui::RawInput {
                    time: Some(time),
                    events: pointer.into_iter().map(egui::Event::PointerMoved).collect(),
                    ..Default::default()
                },
                |ui| {
                    let response = ui.button("Logo");
                    show_main_menu(&response, |ui| {
                        menu = Some(ui.label("File").rect.center());
                    });
                    button = Some(response);
                },
            );
            (button.unwrap(), menu)
        };
        let (button, _) = frame(0., None);
        let popup_id = Popup::default_response_id(&button);
        let logo = button.rect.center();
        let outside = logo + egui::vec2(200., 0.);
        frame(0.01, Some(logo));
        let (_, menu) = frame(0.02, None);
        let menu = menu.unwrap();

        frame(0.05, Some(outside));
        assert!(Popup::is_id_open(&ctx, popup_id));
        frame(0.1, Some(menu));
        frame(0.3, None);
        assert!(Popup::is_id_open(&ctx, popup_id));

        frame(0.32, Some(outside));
        frame(0.4, None);
        assert!(Popup::is_id_open(&ctx, popup_id));
        frame(0.5, None);
        assert!(!Popup::is_id_open(&ctx, popup_id));
    }

    #[test]
    fn a_menu_button_click_can_release_just_past_either_side() {
        for side in [-1., 1.] {
            let ctx = egui::Context::default();
            let frame = |time, events| {
                let mut button = None;
                ctx.run_test_ui(
                    egui::RawInput {
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(16.);
                            let response = ui.add(
                                egui::Button::new("Menu").sense(egui::Sense::click_and_drag()),
                            );
                            show_main_menu(&response, |ui| {
                                ui.label("File");
                            });
                            button = Some(response);
                        });
                    },
                );
                button.unwrap()
            };
            let button = frame(0., vec![]);
            let popup_id = Popup::default_response_id(&button);
            let edge = button.interact_rect.center()
                + egui::vec2(side * button.interact_rect.width() / 2., 0.);
            let pointer = |pos, pressed| {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };

            frame(0.01, pointer(edge - egui::vec2(side, 0.), true));
            assert!(Popup::is_id_open(&ctx, popup_id));
            let button = frame(0.02, pointer(edge + egui::vec2(side, 0.), false));
            assert!(button.clicked_by(PointerButton::Primary));
            assert!(!button.container_contains_pointer());
            assert!(Popup::is_id_open(&ctx, popup_id));
        }
    }
}
