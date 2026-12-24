//! Shared empty states wrap text within panes and content-sized popups.
use crate::theme::Palette;
use eframe::egui::{self, Align, FontId, Vec2};

pub(crate) struct EmptyState<'a> {
    title: &'a str,
    description: &'a str,
    fit_content: bool,
}
impl<'a> EmptyState<'a> {
    pub fn new(title: &'a str, description: &'a str) -> Self {
        Self {
            title,
            description,
            fit_content: false,
        }
    }

    pub fn empty_parts() -> Self {
        Self::new(
            benchup_core::tr!("outliner.no_objects_or_geometry_yet"),
            benchup_core::tr!("outliner.draw_geometry_or_import_a_model_to_see"),
        )
    }

    pub fn fit_content(mut self) -> Self {
        self.fit_content = true;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        self.show_with_actions(ui, 0, |_| {})
    }

    pub fn show_with_actions(
        self,
        ui: &mut egui::Ui,
        rows: usize,
        actions: impl FnOnce(&mut egui::Ui),
    ) -> egui::Response {
        let colors = Palette::for_ui(ui);
        let available = ui.available_size();
        let width = if available.x.is_finite() {
            available.x.max(0.)
        } else {
            ui.clip_rect().width().max(0.)
        };
        let padding = 20_f32.min(width * 0.1);
        let text_width = (width - padding * 2.).max(1.);
        let layout = |text: &str, size, color| {
            let mut job = egui::text::LayoutJob::simple(
                text.into(),
                FontId::proportional(size),
                color,
                text_width,
            );
            job.halign = Align::Center;
            ui.painter().layout_job(job)
        };
        let title = layout(self.title, 14., colors.ink);
        let description = layout(self.description, 12., colors.muted);
        let gap = if self.title.is_empty() || self.description.is_empty() {
            0.
        } else {
            8.
        };
        let action_height = if rows == 0 { 0. } else {
            12. + rows as f32 * 32. + (rows - 1) as f32 * 4.
        };
        let content_height = title.size().y + gap + description.size().y + action_height;
        // Stacked content-sized sections have no assigned height. Give those
        // a compact natural size; docked/floating panes use their full height.
        let height = if self.fit_content {
            0.
        } else if available.y.is_finite() {
            available.y.max(0.)
        } else {
            120.
        }
        .max(content_height + 32.);
        ui.allocate_ui_with_layout(
            Vec2::new(width, height),
            egui::Layout::top_down(Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(width, height));
                ui.spacing_mut().item_spacing.y = 0.;
                ui.add_space((height - content_height) * 0.5);
                ui.add(egui::Label::new(title));
                ui.add_space(gap);
                ui.add(egui::Label::new(description));
                if rows > 0 {
                    ui.add_space(12.);
                    let font = FontId::new(13., crate::theme::sidebar_title_font(ui.style()).family);
                    ui.style_mut().text_styles.insert(egui::TextStyle::Button, font);
                    ui.spacing_mut().button_padding = egui::vec2(8., 4.);
                    ui.spacing_mut().interact_size.y = 32.;
                    ui.spacing_mut().item_spacing.y = 4.;
                    actions(ui);
                }
            },
        )
        .response
    }
}
