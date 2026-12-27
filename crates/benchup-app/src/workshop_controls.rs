//! Visual treatment for workshop controls. Docking and model state stay with the stage.
use super::*;

pub(super) const ITEM_SPACING_Y: f32 = 6.;
pub(super) const LIST_HEADING_TOP_SPACING: f32 = 10.;

pub(super) fn controls(ui: &mut egui::Ui) {
    let style = ui.style_mut();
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

pub(super) fn group_heading(ui: &mut egui::Ui, title: &str, unit: Option<&str>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 18.;
        ui.label(section_label(ui, title));
        if let Some(unit) = unit {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(unit.trim())
                        .size(text_size::SMALL)
                        .color(muted(ui)),
                );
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
        let choices: Vec<_> = choices
            .iter()
            .map(|&choice| (choice, label(choice)))
            .collect();
        let label_height = choices
            .iter()
            .map(|&(_, label)| tile_label(ui, label, Color32::WHITE, width).size().y)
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

fn tile_label(
    ui: &egui::Ui,
    label: &str,
    ink: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    tool_rail::tool_label_galley(ui, label, ink, (width - 8.).max(1.), usize::MAX)
}

pub(super) fn tile(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    size: Vec2,
    paint_icon: impl FnOnce(&egui::Ui, Rect, Color32),
) -> egui::Response {
    tile_with_preview(ui, label, selected, size, Vec2::splat(TILE_ICON_SIZE), paint_icon)
}

/// Keep the shared tile label, focus and selection treatment for wider previews.
pub(super) fn thumbnail(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    mut size: Vec2,
    height: f32,
    paint: impl FnOnce(&egui::Ui, Rect),
) -> egui::Response {
    size.y += height - TILE_ICON_SIZE;
    let preview = egui::vec2((size.x - 12.).max(1.), height);
    tile_with_preview(ui, label, selected, size, preview, |ui, rect, _| paint(ui, rect))
}

fn tile_with_preview(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    size: Vec2,
    preview: Vec2,
    paint_icon: impl FnOnce(&egui::Ui, Rect, Color32),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), selected, label)
    });
    let colors = ControlPalette::for_ui(ui);
    let (ink, fill, stroke) = if selected {
        // Keep the selection tint on hover. The focus border and ring distinguish
        // the keyboard position without changing the tile's size or hit target.
        let green = Palette::for_ui(ui).green;
        let pressed = response.is_pointer_button_down_on();
        let fill = if response.hovered() || pressed {
            colors.selected.lerp_to_gamma(green, 0.08)
        } else {
            colors.selected
        };
        let border = if response.has_focus() || pressed {
            colors.focus
        } else {
            green
        };
        (colors.ink, fill, Stroke::new(1., border))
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
    colors.paint_focus(ui, &response, 8);
    let galley = tile_label(ui, label, ink, size.x);
    let label_offset = preview.y + TILE_ICON_GAP;
    let top = rect.center().y - (label_offset + galley.size().y) * 0.5;
    paint_icon(
        ui,
        Rect::from_center_size(
            egui::pos2(rect.center().x, top + preview.y * 0.5),
            preview,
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
    status_row(ui, badge, title, detail, metadata, selected, None)
}

pub(super) fn status_row(
    ui: &mut egui::Ui,
    badge: &str,
    title: &str,
    detail: &str,
    metadata: &str,
    selected: bool,
    status: Option<Color32>,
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
        colors.selected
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
        status.map_or_else(|| Palette::sidebar_fill(ui), |c| c.gamma_multiply(0.12)),
        status.map_or(ui.visuals().widgets.noninteractive.bg_stroke, |c| Stroke::new(1., c.gamma_multiply(0.3))),
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        badge,
        FontId::proportional(text_size::SMALL),
        status.unwrap_or(colors.muted),
    );
    let x = rect.left() + 40.;
    let right = rect.right() - 8.;
    let content_right = if !metadata.is_empty() && rect.width() >= 150. {
        let galley = painter.layout_no_wrap(
            metadata.to_owned(),
            FontId::proportional(text_size::SMALL),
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
        medium(text_size::BODY),
        colors.ink,
    );
    if !detail.is_empty() {
        painter.text(
            egui::pos2(x, rect.bottom() - 13.),
            Align2::LEFT_CENTER,
            detail,
            FontId::proportional(text_size::SMALL),
            colors.muted,
        );
    }
    response.on_hover_text(title)
}

pub(super) fn section_title(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text)
        .size(text_size::SUBTITLE)
        .semibold()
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
    report_body(ui, scroll_key, |ui| {
        ui.text_label(semibold_text(title, text_size::TITLE).color(Palette::for_ui(ui).ink));
        contents(ui);
    });
}

pub(super) fn report_body(
    ui: &mut egui::Ui, scroll_key: &'static str, contents: impl FnOnce(&mut egui::Ui),
) {
    let background = Surfaces::for_ui(ui).report;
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
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(28, 24))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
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
    fn selected_workshop_tile_stays_green_and_takes_the_focus_border() {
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
            let green = crate::theme::Palette::new(theme == egui::Theme::Dark).green;
            let (pos, (fill, border), label) = paint(vec![], false, true);
            assert_eq!(border, Stroke::new(1., green));
            assert_eq!(label, colors.ink);
            assert!(fill.g() > fill.r());
            let (_, (hover, stroke), hovered_label) =
                paint(vec![egui::Event::PointerMoved(pos)], true, true);
            assert_eq!(stroke, border);
            assert_eq!(hovered_label, label);
            assert!(hover.g() > hover.r() && hover != fill);
            let (_, (_, focused), _) = paint(vec![egui::Event::PointerGone], false, true);
            assert_eq!(focused, Stroke::new(1., colors.focus));
            let (_, (_, disabled), _) = paint(vec![], false, false);
            assert!(disabled.color.a() < border.color.a());
        }
    }
}
