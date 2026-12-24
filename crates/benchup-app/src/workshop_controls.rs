//! Visual treatment for workshop controls. Docking and model state stay with the stage.
use super::*;

pub(super) const ITEM_SPACING_Y: f32 = 6.;
pub(super) const LIST_HEADING_TOP_SPACING: f32 = 10.;

pub(super) fn controls(ui: &mut egui::Ui) {
    let family = crate::theme::sidebar_title_font(ui.style()).family;
    let style = ui.style_mut();
    for (kind, size) in [
        (egui::TextStyle::Body, 13.),
        (egui::TextStyle::Button, 13.),
        (egui::TextStyle::Small, 11.5),
    ] {
        style
            .text_styles
            .insert(kind, FontId::new(size, family.clone()));
    }
    style.spacing.item_spacing = egui::vec2(6., ITEM_SPACING_Y);
    style.spacing.button_padding = egui::vec2(8., 4.);
    style.spacing.interact_size.y = 28.;
}

pub(super) fn border(ui: &egui::Ui) -> Stroke {
    Stroke::new(1., ControlPalette::for_ui(ui).border)
}

pub(super) fn muted(ui: &egui::Ui) -> Color32 {
    ControlPalette::for_ui(ui).muted
}

pub(super) fn label_font(size: f32) -> FontId {
    FontId::new(
        size,
        egui::FontFamily::Name(crate::theme::SIDEBAR_TITLE_FONT.into()),
    )
}

pub(super) fn group_heading(ui: &mut egui::Ui, title: &str, unit: Option<&str>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 18.;
        ui.label(
            RichText::new(title.to_uppercase())
                .font(label_font(11.))
                .strong()
                .color(muted(ui)),
        );
        if let Some(unit) = unit {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(unit.trim()).size(11.).color(muted(ui)));
            });
        }
    });
    ui.add_space(2.);
}

const TILE_ICON_SIZE: f32 = 24.;
const TILE_ICON_GAP: f32 = 3.;

pub(super) fn tile_grid<T: Copy>(
    ui: &mut egui::Ui,
    choices: &[T],
    label: impl Fn(T) -> &'static str,
    mut draw: impl FnMut(&mut egui::Ui, T, &'static str, Vec2),
) {
    ui.scope(|ui| {
        const GAP: f32 = 5.;
        const MIN_TILE_WIDTH: f32 = 70.;
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        let available = ui.available_width();
        let columns_that_fit = ((available + GAP) / (MIN_TILE_WIDTH + GAP)).floor().max(1.) as usize;
        // Use as few rows as the width allows, then balance the tiles across them.
        let rows = choices.len().div_ceil(columns_that_fit).max(1);
        let columns = choices.len().div_ceil(rows).max(1);
        let width = ((available + GAP) / columns as f32 - GAP).max(1.);
        let choices: Vec<_> = choices.iter().map(|&choice| (choice, label(choice))).collect();
        let label_height = choices.iter()
            .map(|&(_, label)| ui.painter().layout(
                label.to_owned(), label_font(11.), Color32::WHITE, (width - 8.).max(1.),
            ).size().y)
            .fold(0., f32::max);
        let height = (label_height + TILE_ICON_SIZE + TILE_ICON_GAP + 8.).ceil().max(54.);
        for row in choices.chunks(columns) {
            ui.horizontal(|ui| {
                for &(choice, label) in row {
                    draw(ui, choice, label, egui::vec2(width, height));
                }
            });
        }
    });
}

pub(super) fn tile(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    size: Vec2,
    paint_icon: impl FnOnce(&egui::Ui, Rect, Color32),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), selected, label)
    });
    let colors = ControlPalette::for_ui(ui);
    let (ink, fill, stroke) = if selected {
        // Keep the workshop accent on hover. A heavier inset border distinguishes
        // keyboard focus without changing the tile's size or hit target.
        let accent = colors.focus;
        let pressed = response.is_pointer_button_down_on();
        let (ink, hover) = if ui.visuals().dark_mode {
            (accent, Palette::for_ui(ui).selected)
        } else {
            // Increase contrast for the small label against the tinted surface.
            (
                accent.lerp_to_gamma(colors.ink, 0.23),
                colors.surface.lerp_to_gamma(accent, 0.16),
            )
        };
        let fill = if response.hovered() || pressed {
            hover
        } else {
            colors.surface.lerp_to_gamma(hover, 0.65)
        };
        let width = if response.has_focus() || pressed {
            2.
        } else {
            1.
        };
        (ink, fill, Stroke::new(width, accent))
    } else {
        let (fill, stroke) = colors.choice(response.widget_state(), false);
        let ink = if response.hovered() {
            colors.ink
        } else {
            colors.muted
        };
        (ink, fill, stroke)
    };
    ui.painter()
        .rect(rect.shrink(0.5), 8, fill, stroke, egui::StrokeKind::Inside);
    let mut job = egui::text::LayoutJob::simple(
        label.to_owned(),
        label_font(11.),
        ink,
        (size.x - 8.).max(1.),
    );
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    let label_offset = TILE_ICON_SIZE + TILE_ICON_GAP;
    let top = rect.center().y - (label_offset + galley.size().y) * 0.5;
    paint_icon(
        ui,
        Rect::from_center_size(
            egui::pos2(rect.center().x, top + TILE_ICON_SIZE * 0.5),
            Vec2::splat(TILE_ICON_SIZE),
        ),
        ink,
    );
    ui.painter().galley(
        egui::pos2(rect.center().x, top + label_offset),
        galley,
        ink,
    );
    response
}

/// Keep the existing workshop hit targets inside the shared segmented frame.
pub(super) fn group(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    crate::theme::segment_group_sized(ui, 2, 28., egui::vec2(8., 4.), add);
}

/// The badge, title and secondary line share one keyboard-accessible hit target.
pub(super) fn list_row(
    ui: &mut egui::Ui,
    badge: &str,
    title: &str,
    detail: &str,
    selected: bool,
) -> egui::Response {
    list_row_with_metadata(ui, badge, title, detail, "", selected)
}

pub(super) const LIST_ROW_HEIGHT: f32 = 44.;

pub(super) fn list_row_with_metadata(
    ui: &mut egui::Ui,
    badge: &str,
    title: &str,
    detail: &str,
    metadata: &str,
    selected: bool,
) -> egui::Response {
    let colors = ControlPalette::for_ui(ui);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(
            ui.available_width(),
            if metadata.is_empty() { LIST_ROW_HEIGHT } else { 40. },
        ),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::RadioButton,
            ui.is_enabled(),
            selected,
            format!("{title} {detail} {metadata}"),
        )
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    let fill = if selected {
        if metadata.is_empty() {
            colors.subtle
        } else {
            colors.surface.lerp_to_gamma(colors.focus, 0.14)
        }
    } else if response.hovered() {
        colors.hover
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, 8, fill);
    colors.paint_focus(ui, &response, 8);
    let center = egui::pos2(rect.left() + 19., rect.center().y);
    painter.circle(
        center,
        11.,
        Palette::sidebar_fill(ui),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    let family = crate::theme::sidebar_title_font(ui.style()).family;
    painter.text(
        center,
        Align2::CENTER_CENTER,
        badge,
        FontId::new(11., family.clone()),
        colors.muted,
    );
    let x = rect.left() + 40.;
    let right = rect.right() - 8.;
    let content_right = if !metadata.is_empty() && rect.width() >= 150. {
        let galley = painter.layout_no_wrap(
            metadata.to_owned(),
            FontId::new(11., family.clone()),
            colors.muted,
        );
        let left = right - galley.size().x;
        if left >= x + 35. {
            painter.galley(
                egui::pos2(left, rect.center().y - galley.size().y * 0.5),
                galley,
                colors.muted,
            );
            left - 8.
        } else {
            right
        }
    } else { right };
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(Rect::from_min_max(
        rect.min,
        egui::pos2(content_right, rect.bottom()),
    )));
    let title_y = if detail.is_empty() {
        rect.center().y
    } else {
        rect.top() + 14.
    };
    painter.text(
        egui::pos2(x, title_y),
        Align2::LEFT_CENTER,
        title,
        FontId::new(13., family.clone()),
        colors.ink,
    );
    if !detail.is_empty() {
        painter.text(
            egui::pos2(x, rect.bottom() - 13.),
            Align2::LEFT_CENTER,
            detail,
            FontId::new(11.5, family),
            colors.muted,
        );
    }
    response.on_hover_text(title)
}

pub(super) fn section_title(ui: &egui::Ui, text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text)
        .font(crate::theme::sidebar_title_font(ui.style()))
        .size(15.)
        .variation(b"wght", 700.)
}

pub(super) fn report_card(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let colors = crate::theme::Palette::for_ui(ui);
    egui::Frame::new()
        .fill(crate::theme::Palette::sidebar_fill(ui))
        .stroke(Stroke::new(1., colors.border))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contents(ui);
        });
}

pub(super) fn report_page(
    ui: &mut egui::Ui, scroll_key: &'static str, title: &str, contents: impl FnOnce(&mut egui::Ui),
) {
    let colors = Palette::for_ui(ui);
    let background = if ui.visuals().dark_mode {
        colors.paper.lerp_to_gamma(Color32::BLACK, 0.24)
    } else {
        colors.canvas
    };
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(background))
        .show(ui, |ui| {
            let area = sidebar::restored_scroll_area(
                ui,
                scroll_key,
                egui::ScrollArea::vertical()
                    .id_salt(scroll_key)
                    .auto_shrink([false, false]),
            );
            let output = area.show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(28, 24)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                    ui.text_label(egui::RichText::new(title)
                        .font(sidebar_title_font(ui.style())).size(18.).variation(b"wght", 700.).color(colors.ink));
                    contents(ui);
                });
            });
            sidebar::remember_scroll(ui.ctx(), scroll_key, output.state.clamped_offset());
        });
}

pub(super) fn export_pdf_button(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Center), |ui| {
        crate::modal::primary_button_with_icon(ui, tr!("common.export_pdf"), enabled, Some("export_pdf"))
    }).inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn selected_workshop_tile_keeps_its_accent_on_hover_and_focus() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            ctx.set_theme(theme);
            let colors = ControlPalette::new(theme == egui::Theme::Dark);
            let mut center = Pos2::ZERO;
            let mut paint = |events, focus: bool, enabled: bool| {
                let output = ctx.run_test_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            let response =
                                tile(ui, "Tool", true, egui::vec2(72., 64.), |_, _, _| {});
                            center = response.rect.center();
                            assert_eq!(response.enabled(), enabled);
                            if focus {
                                response.request_focus();
                            }
                        });
                    },
                );
                let frame = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r) if r.rect.center() == center => {
                            Some((r.fill, r.stroke))
                        }
                        _ => None,
                    })
                    .unwrap();
                let label = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == "Tool" => {
                            Some(t.galley.job.sections[0].format.color)
                        }
                        _ => None,
                    })
                    .unwrap();
                (center, frame, label)
            };
            let (pos, (fill, border), label) = paint(vec![], false, true);
            assert_eq!(border, Stroke::new(1., colors.focus));
            assert!(fill.r() > fill.g() && label.r() > label.g());
            let (_, (hover, stroke), hovered_label) =
                paint(vec![egui::Event::PointerMoved(pos)], true, true);
            assert_eq!(stroke, border);
            assert_eq!(hovered_label, label);
            assert!(hover.r() > hover.g() && hover != fill);
            let (_, (_, focused), _) = paint(vec![egui::Event::PointerGone], false, true);
            assert_eq!(focused, Stroke::new(2., colors.focus));
            let (_, (_, disabled), _) = paint(vec![], false, false);
            assert!(disabled.color.a() < border.color.a());
        }
    }
}
