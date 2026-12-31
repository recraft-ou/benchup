//! Shared presentation for Settings. All state belongs to the calling preferences.
use super::*;
use crate::inspector_table::{Column, InspectorTable};

pub(super) fn style(ui: &mut egui::Ui) {
    let style = ui.style_mut();
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));
    style.spacing.interact_size.y = 34.;
    style.spacing.item_spacing = egui::vec2(16., 12.);
}

pub(super) fn icon(ui: &mut egui::Ui, name: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(20., 20.), Sense::hover());
    icons::line_icon(ui.painter(), rect.center(), name, color);
}

pub(super) fn heading(ui: &mut egui::Ui, title: &str) {
    ui.text_strong(RichText::new(title).size(17.));
}

pub(super) fn intro(ui: &mut egui::Ui, text: &str) {
    ui.text_weak(RichText::new(text).size(14.));
    ui.add_space(13.);
}

pub(super) fn heading_add(ui: &mut egui::Ui, title: &str, action: &str) -> bool {
    ui.horizontal(|ui| {
        heading(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let add = egui::Atom::paint(Vec2::splat(14.), |ui, args| {
                let c = args.rect.center();
                let stroke = Stroke::new(1.5, Palette::for_ui(ui).ink);
                ui.painter().hline((c.x - 4.)..=(c.x + 4.), c.y, stroke);
                ui.painter().vline(c.x, (c.y - 4.)..=(c.y + 4.), stroke);
            });
            ui.add(
                egui::Button::new((add, RichText::new(action).semibold()))
                    .min_size(egui::vec2(144., 34.)),
            )
            .clicked()
        })
        .inner
    })
    .inner
}

pub(super) fn remove(ui: &mut egui::Ui) -> egui::Response {
    let response = ui.add(
        egui::Button::new("")
            .frame(false)
            .min_size(egui::vec2(32., 32.)),
    );
    let colors = Palette::for_ui(ui);
    icons::line_icon(
        ui.painter(),
        response.rect.center(),
        "delete",
        if response.hovered() {
            colors.accent
        } else {
            colors.muted
        },
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tr!("common.remove"))
    });
    response.on_hover_text(tr!("common.remove"))
}

pub(super) fn card<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    panel(ui, egui::Margin::symmetric(17, 17), content)
}

pub(super) fn panel<R>(
    ui: &mut egui::Ui,
    padding: egui::Margin,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let p = Palette::for_ui(ui);
    egui::Frame::new()
        .fill(p.surface)
        .stroke((1., p.border))
        .corner_radius(10)
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(12., 8.);
            content(ui)
        })
        .inner
}

pub(super) fn table_panel<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    panel(ui, egui::Margin::ZERO, |ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        content(ui)
    })
}

pub(super) fn note(ui: &mut egui::Ui, text: &str) {
    let colors = Palette::for_ui(ui);
    egui::Frame::new()
        .fill(colors.canvas)
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(14, 13))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().interact_size.y = 20.;
            let row = ui.horizontal(|ui| {
                ui.add_space(29.);
                ui.add(egui::Label::new(RichText::new(text).weak().size(13.)).wrap());
            });
            let center = row.response.rect.left_center() + egui::vec2(10., 0.);
            icons::line_icon(ui.painter(), center, "info", colors.muted);
        });
}

pub(super) fn tabs(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let colors = Palette::for_ui(ui);
    let guide = ui.painter().add(egui::Shape::Noop);
    let width = ui.available_width();
    let r = ui
        .horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            content(ui);
        })
        .response
        .rect;
    ui.painter().set(
        guide,
        egui::Shape::line_segment(
            [r.left_bottom(), r.left_bottom() + egui::vec2(width, 0.)],
            (1., colors.border),
        ),
    );
    ui.add_space(11.);
}

pub(super) fn toggle(
    ui: &mut egui::Ui,
    value: &mut bool,
    title: &str,
    hint: &str,
) -> egui::Response {
    let row = ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x - 36.).max(1.);
        ui.allocate_ui_with_layout(
            egui::vec2(width, 32.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 5.;
                if hint.is_empty() {
                    ui.add_space(6.);
                }
                if hint.is_empty() {
                    ui.text_label(title);
                } else {
                    ui.text_strong(RichText::new(title).size(15.));
                    ui.text_weak(RichText::new(hint).size(13.));
                }
            },
        );
        ui.allocate_exact_size(egui::vec2(36., 20.), Sense::hover())
            .0
    });
    let response = ui.interact(
        row.response.rect,
        row.response.id.with("switch"),
        Sense::click(),
    );
    switch(ui, response, row.inner, value, title)
}

fn switch(
    ui: &egui::Ui,
    mut response: egui::Response,
    track: Rect,
    value: &mut bool,
    title: &str,
) -> egui::Response {
    let colors = Palette::for_ui(ui);
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *value, title)
    });

    let p = ui.painter();
    p.rect_filled(track, 10, if *value { colors.accent } else { colors.muted });
    p.circle_filled(
        track.center() + egui::vec2(if *value { 8. } else { -8. }, 0.),
        7.,
        colors.surface,
    );
    if response.hovered() || response.has_focus() {
        p.rect_stroke(
            track.expand(3.),
            12,
            (1., colors.accent),
            egui::StrokeKind::Outside,
        );
    }
    response
}

pub(super) fn tab<T: Copy + PartialEq>(ui: &mut egui::Ui, active: &mut T, choice: T, label: &str) {
    tab_with_count(ui, active, choice, label, None);
}

pub(super) fn tab_with_count<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    active: &mut T,
    choice: T,
    label: &str,
    count: Option<usize>,
) {
    let colors = Palette::for_ui(ui);
    let selected = *active == choice;
    let text = RichText::new(label)
        .size(14.)
        .semibold()
        .color(if selected {
            colors.accent
        } else {
            colors.muted
        });
    let mut width = ui
        .painter()
        .layout_no_wrap(
            label.to_owned(),
            egui::TextStyle::Button.resolve(ui.style()),
            colors.ink,
        )
        .size()
        .x
        + 38.;
    let mut atoms = egui::Atoms::new(text);
    if let Some(count) = count {
        let ink = if selected {
            colors.accent
        } else {
            colors.muted
        };
        let badge = format!("  {count}  ");
        width += ui
            .painter()
            .layout_no_wrap(badge.clone(), crate::theme::semibold(12.), ink)
            .size()
            .x
            + 6.;
        atoms.push_right(
            RichText::new(badge)
                .size(12.)
                .semibold()
                .color(ink)
                .background_color(colors.surface.lerp_to_gamma(ink, 0.10)),
        );
    }
    let response = ui.add(
        egui::Button::new(atoms)
            .gap(6.)
            .frame(false)
            .min_size(egui::vec2(width, 44.)),
    );
    if selected || response.hovered() {
        let r = response.rect;
        ui.painter().line_segment(
            [r.left_bottom(), r.right_bottom()],
            (
                3.,
                if selected {
                    colors.accent
                } else {
                    colors.border
                },
            ),
        );
    }
    if response.clicked() {
        *active = choice;
    }
}

/// A value and an optional trailing action share one full-width field. Reserve
/// the action's hit target so typing and dragging cannot toggle it.
pub(super) fn input_with_action(
    ui: &mut egui::Ui,
    has_action: bool,
    input: impl FnOnce(&mut egui::Ui) -> egui::Response,
    action: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> bool {
    let height = (ui.spacing().interact_size.y - 2.).max(22.);
    let mut clicked = false;
    ControlPalette::for_ui(ui).dimension_frame(
        ui,
        egui::Margin {
            left: 9,
            ..Default::default()
        },
        true,
        |ui| {
            ui.spacing_mut().interact_size.y = height;
            ui.spacing_mut().item_spacing.x = 0.;
            ui.horizontal(|ui| {
                let reserved = if has_action { height } else { 0. };
                let width = (ui.available_width() - reserved).max(1.);
                // DragValue uses Extend for its formatted value. Allocate the
                // action slot independently so even a long value cannot push
                // its lock or reset button beyond the cell's clipping bounds.
                let (_, rect) = ui.allocate_space(egui::vec2(width, height));
                let mut value_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down_justified(egui::Align::Min)),
                );
                value_ui.set_clip_rect(ui.clip_rect().intersect(rect));
                value_ui.spacing_mut().text_edit_width = width;
                value_ui.spacing_mut().button_padding.y = 0.;
                let response = input(&mut value_ui);
                if has_action {
                    let button = action(ui);
                    clicked = button.clicked();
                    response.union(button)
                } else {
                    response
                }
            })
            .inner
        },
    );
    clicked
}

pub(super) fn color_popup(response: &egui::Response, rgb: &mut Color32) -> bool {
    egui::Popup::from_toggle_button_response(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            egui::color_picker::color_picker_color32(ui, rgb, egui::color_picker::Alpha::Opaque)
        })
        .is_some_and(|output| output.inner)
}

pub(super) fn field(
    ui: &mut egui::Ui,
    key: &str,
    label: &str,
    contents: impl FnOnce(&mut egui::Ui) -> egui::Response,
) {
    let mut contents = Some(contents);
    let mut table =
        InspectorTable::new(ui.available_width(), [Column::flex(1.65), Column::flex(1.)])
            .row_height(34.);
    let mut label_id = None;
    table.row(ui, key, |index, cell| {
        if index == 0 {
            label_id = Some(cell.text_strong(label).id);
        } else {
            let response = contents.take().unwrap()(cell);
            if let Some(id) = label_id {
                response.labelled_by(id);
            }
        }
    });
}

/// Wrap a set of related inputs into one row with aligned labels.
pub(super) fn fields<const N: usize>(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    labels: [&str; N],
    mut cell: impl FnMut(usize, &mut egui::Ui),
) {
    ui.push_id(key, |ui| {
        ui.spacing_mut().item_spacing.y = 8.;
        let width = ui.available_width();
        if width < 110. * N as f32 {
            for (index, label) in labels.into_iter().enumerate() {
                ui.push_id(index, |ui| {
                    let mut table = InspectorTable::new(width, [Column::flex(1.)]).row_height(34.);
                    table.field_labels(ui, [label]);
                    table.row(ui, "value", |_, ui| cell(index, ui));
                });
            }
            return;
        }
        let mut table =
            InspectorTable::with_column_spacing(width, [Column::flex(1.); N], 13.).row_height(34.);
        table.field_labels(ui, labels);
        table.row(ui, "values", |i, ui| cell(i, ui));
    });
}

fn grid(ui: &mut egui::Ui, height: f32) -> (egui::Painter, Rect) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let colors = Palette::for_ui(ui);
    painter.rect_filled(rect, 8, colors.canvas);
    let stroke = (0.6, colors.border);
    for i in 1..(rect.width() / 20.) as i32 {
        painter.vline(rect.left() + i as f32 * 20., rect.y_range(), stroke);
    }
    for i in 1..(height / 20.) as i32 {
        painter.hline(rect.x_range(), rect.top() + i as f32 * 20., stroke);
    }
    (painter, rect)
}

pub(super) fn axes(ui: &mut egui::Ui, d: &benchup_core::DisplaySettings) {
    let (p, r) = grid(ui, 392.);
    let colors = Palette::for_ui(ui);
    p.text(
        r.left_top() + egui::vec2(20., 24.),
        egui::Align2::LEFT_CENTER,
        tr!("settings.live_preview"),
        crate::theme::semibold(13.),
        colors.muted,
    );
    for (fraction, rgb, label) in [
        (0.09, d.inference_color, tr!("settings.inference_points")),
        (0.55, d.midpoint_color, tr!("settings.midpoints")),
    ] {
        let pt = r.left_bottom() + egui::vec2(r.width() * fraction, -36.);
        p.circle_filled(pt, 5., Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        p.text(
            pt + egui::vec2(12., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.),
            colors.ink,
        );
    }
    let c = r.center();
    let scale = (r.width() / 350.).min(1.);
    let at = |x: f32, y: f32| c + egui::vec2(x, y) * scale;
    for (i, (x, y, name)) in [(140., 80., "X"), (-140., 80., "Y"), (0., -126., "Z")]
        .into_iter()
        .enumerate()
    {
        let [red, g, b] = d.axis_colors[i];
        let color = Color32::from_rgb(red, g, b);
        p.line_segment([at(0., 10.), at(x, y)], (2., color));
        p.text(
            at(x * 1.1, y * 1.1),
            egui::Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(15.),
            color,
        );
    }
    let a = at(-80., -30.);
    let b = at(80., -30.);
    let top = at(0., -70.);
    let front = at(0., 10.);
    let down = egui::vec2(0., 68. * scale);
    for (points, fill) in [
        (vec![a, top, b, front], [244, 222, 193]),
        (vec![a, front, front + down, a + down], [215, 167, 118]),
        (vec![front, b, b + down, front + down], [184, 130, 81]),
    ] {
        p.add(egui::Shape::convex_polygon(
            points,
            Color32::from_rgb(fill[0], fill[1], fill[2]),
            (1.4, Color32::from_rgb(105, 77, 53)),
        ));
    }
    for (pt, [red, g, b]) in [
        (a, d.inference_color),
        (front.lerp(b, 0.5), d.midpoint_color),
    ] {
        p.circle(pt, 6., Color32::from_rgb(red, g, b), (2., Color32::WHITE));
    }
}

pub(super) fn walking_keys(ui: &mut egui::Ui) {
    let colors = Palette::for_ui(ui);
    let help = tr!(
        "settings.wasd_arrows_walk_shift_crouch_space_jump_alt_sit_stand_move_mouse_look_escape_exit"
    );
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 27.;
        for (key, action) in [
            (tr!("settings.walk_keys"), tr!("tools.move")),
            (tr!("settings.shift_key"), tr!("settings.crouch")),
            (tr!("shortcuts.space"), tr!("settings.jump")),
            (tr!("settings.alt_key"), tr!("settings.sit_stand")),
            (tr!("shortcuts.escape"), tr!("settings.exit_walk")),
        ] {
            let width = ui
                .painter()
                .layout_no_wrap(key.into(), crate::theme::semibold(12.), colors.ink)
                .size()
                .x
                + ui.painter()
                    .layout_no_wrap(action.into(), egui::FontId::proportional(13.), colors.ink)
                    .size()
                    .x
                + 37.;
            ui.allocate_ui_with_layout(
                egui::vec2(width, 32.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 9.;
                    egui::Frame::new()
                        .fill(colors.canvas)
                        .corner_radius(6)
                        .stroke((1., colors.border))
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.text_strong(RichText::new(key).size(12.));
                        });
                    ui.text_label(RichText::new(action).size(13.));
                },
            );
        }
    })
    .response
    .on_hover_text(help);
}

pub(super) fn person(ui: &mut egui::Ui, height: &str) {
    let (p, r) = grid(ui, 317.);
    let colors = Palette::for_ui(ui);
    p.text(
        r.center_bottom() - egui::vec2(0., 22.),
        egui::Align2::CENTER_CENTER,
        tr!("settings.headroom"),
        egui::FontId::proportional(12.),
        colors.muted,
    );
    let help = tr!(
        "settings.eye_height_is_measured_above_the_floor_body_width_and_depth_determine_obstacle_clearance_allow_12_cm_above_the_eyes_for_the_head"
    );
    ui.interact(r, ui.scope_id().with("walking_height_help"), Sense::hover())
        .on_hover_text(help);
    let c = r.center() + egui::vec2(22., 0.);
    let eye = c - egui::vec2(0., 97.);
    p.circle_filled(eye, 18., colors.ink);
    p.rect_filled(
        Rect::from_center_size(c - egui::vec2(0., 30.), egui::vec2(45., 90.)),
        15,
        colors.ink,
    );
    for side in [-1., 1.] {
        for (x, y, w, h) in [(34., -35., 11., 74.), (12., 60., 17., 105.)] {
            p.rect_filled(
                Rect::from_center_size(c + egui::vec2(x * side, y), egui::vec2(w, h)),
                7,
                colors.ink,
            );
        }
    }
    let x = r.left() + r.width() * 0.2;
    p.hline(x..=eye.x, eye.y, (1., colors.accent));
    p.circle_filled(eye, 3., colors.accent);
    p.vline(x, eye.y..=c.y + 112., (1., colors.accent));
    p.hline(r.x_range(), c.y + 112., (1., colors.muted));
    let label = egui::pos2(x, c.y);
    p.rect_filled(
        Rect::from_center_size(label, egui::vec2(98., 26.)),
        4,
        colors.canvas,
    );
    p.text(
        label,
        egui::Align2::CENTER_CENTER,
        height,
        egui::FontId::proportional(14.),
        colors.accent,
    );
}

pub(super) fn shadows(ui: &mut egui::Ui, smooth: &mut bool) {
    let colors = Palette::for_ui(ui);
    ui.columns(2, |cols| {
        for (i, ui) in cols.iter_mut().enumerate() {
            let (r, response) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 154.), Sense::click());
            let label = if i == 0 {
                tr!("settings.off")
            } else {
                tr!("settings.smooth")
            };
            if response.clicked() {
                *smooth = i == 1;
            }
            let selected = *smooth == (i == 1);
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::RadioButton,
                    ui.is_enabled(),
                    selected,
                    label,
                )
            });
            let p = ui.painter_at(r);
            p.rect_filled(r, 8, colors.canvas);
            if selected || response.has_focus() {
                p.rect_stroke(r, 8, (1.5, colors.accent), egui::StrokeKind::Inside);
            }
            let scale = (r.width() / 250.).min(1.);
            let at = |x: f32, y: f32| r.center() + egui::vec2(x, y) * scale;
            let shadow = colors.canvas.lerp_to_gamma(Color32::BLACK, 0.31);
            if i == 0 {
                for n in 0..20 {
                    let x = n as f32 * 6.;
                    p.rect_filled(
                        Rect::from_min_max(
                            at(x - 20., -x * 0.4 + 41. - (120. - x) * 0.52),
                            at(x - 14., 41. - x * 0.4),
                        ),
                        0,
                        shadow,
                    );
                }
            } else {
                p.add(egui::Shape::convex_polygon(
                    vec![at(-20., -21.), at(100., -7.), at(-20., 41.)],
                    shadow,
                    egui::Stroke::NONE,
                ));
            }
            let a = at(-85., -39.);
            let b = at(41., -39.);
            let f = at(-22., -15.);
            let v = egui::vec2(0., 57. * scale);
            for (pts, k) in [
                (vec![a, at(-22., -63.), b, f], [234, 201, 156]),
                (vec![a, f, f + v, a + v], [208, 166, 117]),
                (vec![f, b, b + v, f + v], [172, 120, 75]),
            ] {
                p.add(egui::Shape::convex_polygon(
                    pts,
                    Color32::from_rgb(k[0], k[1], k[2]),
                    egui::Stroke::NONE,
                ));
            }
            p.text(
                r.center_bottom() - egui::vec2(0., 16.),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(14.),
                if selected {
                    colors.accent
                } else {
                    colors.muted
                },
            );
        }
    });
}

/// Enabling a step and expanding its editor are independent preferences.
pub(super) fn finish_step(
    ui: &mut egui::Ui,
    key: &str,
    title: &str,
    summary: &str,
    enabled: &mut bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let id = ui.make_persistent_id(key);
    sidebar::restore_section(ui.ctx(), id, key, false);
    panel(ui, egui::Margin::symmetric(15, 9), |ui| {
        let state =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
        let open = state.is_open();
        let mut clicked = false;
        let mut header = state.show_header(ui, |ui| {
            let width = (ui.available_width() - 48.).max(1.);
            let label = ui.allocate_ui_with_layout(
                egui::vec2(width, 28.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(width);
                    ui.text_strong(title);
                    if !open && !summary.is_empty() {
                        ui.add_space(20.);
                        ui.add(
                            egui::Label::new(
                                RichText::new(summary).color(Palette::for_ui(ui).muted),
                            )
                            .truncate(),
                        );
                    }
                },
            );
            clicked = ui
                .interact(label.response.rect, id.with("title"), Sense::click())
                .clicked();
            let (track, response) = ui.allocate_exact_size(egui::vec2(36., 20.), Sense::click());
            switch(ui, response, track, enabled, title)
                .on_hover_text(tr!("finish_settings.apply_step"));
        });
        if clicked {
            header.toggle();
        }
        header.body_unindented(|ui| {
            ui.separator();
            // CollapsingState tracks the disclosure, but its unindented body
            // shares the parent scope. Repeated selectors need a per-step ID.
            ui.push_id(key, |ui| {
                ui.add_enabled_ui(*enabled, contents);
            });
        });
    });
    sidebar::remember_section(ui.ctx(), id, key);
}
