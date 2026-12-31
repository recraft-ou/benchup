//! Shared empty states wrap text within panes and content-sized popups.
use crate::theme::{Palette, semibold, text_size};
use eframe::egui::{self, Align, FontId, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Illustration {
    Design,
    Joinery,
    Shaping,
    Hardware,
    Rectangle,
    CutList,
    Material,
    Hidden,
    Selection,
    Estimate,
    Drawings,
    Blank,
    Cnc,
}

impl Illustration {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Design => include_bytes!("../../../assets/empty/design.webp"),
            Self::Joinery => include_bytes!("../../../assets/empty/joinery.webp"),
            Self::Shaping => include_bytes!("../../../assets/empty/shaping.webp"),
            Self::Hardware => include_bytes!("../../../assets/empty/hardware.webp"),
            Self::Rectangle => include_bytes!("../../../assets/empty/rectangle.webp"),
            Self::CutList => include_bytes!("../../../assets/empty/cut_list.webp"),
            Self::Material => include_bytes!("../../../assets/empty/material.webp"),
            Self::Hidden => include_bytes!("../../../assets/empty/hidden.webp"),
            Self::Selection => include_bytes!("../../../assets/empty/selection.webp"),
            Self::Estimate => include_bytes!("../../../assets/empty/estimate.webp"),
            Self::Drawings => include_bytes!("../../../assets/empty/drawings.webp"),
            Self::Blank => include_bytes!("../../../assets/empty/blank.webp"),
            Self::Cnc => include_bytes!("../../../assets/empty/cnc.webp"),
        }
    }

    // Only one central workspace is visible. Keep its texture across frames
    // without retaining a full set of decoded illustrations on the GPU.
    fn texture(self, ctx: &egui::Context) -> egui::TextureHandle {
        let key = egui::Id::unique("empty_state/illustration");
        if let Some((art, handle)) = ctx.data(|d| d.get_temp::<(Self, egui::TextureHandle)>(key))
            && art == self
        {
            return handle;
        }
        let rgba = image::load_from_memory(self.bytes())
            .expect("embedded illustration")
            .into_rgba8();
        let pixels = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            &rgba,
        );
        let handle = ctx.load_texture("empty_state", pixels, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(key, (self, handle.clone())));
        handle
    }
}

pub(crate) struct EmptyState<'a> {
    title: &'a str,
    description: &'a str,
    fit_content: bool,
    art: Option<Illustration>,
}
impl<'a> EmptyState<'a> {
    pub fn new(title: &'a str, description: &'a str) -> Self {
        Self {
            title,
            description,
            fit_content: false,
            art: None,
        }
    }

    pub fn empty_parts() -> Self {
        Self::new(
            benchup_core::tr!("outliner.no_objects_or_geometry_yet"),
            benchup_core::tr!("outliner.draw_geometry_or_import_a_model_to_see"),
        )
    }

    pub fn illustrated(mut self, art: Illustration) -> Self {
        self.art = Some(art);
        self
    }

    pub fn show_action(self, ui: &mut egui::Ui, label: &str) -> bool {
        let mut clicked = false;
        self.show_with_actions(ui, 1, |ui| {
            clicked = crate::modal::primary_button(ui, label, true).clicked();
        });
        clicked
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
        let illustrated = self.art.is_some();
        let mut text_width = (width - padding * 2.).max(1.);
        if illustrated {
            text_width = text_width.min(430.);
        }
        let layout = |text: &str, font, color| {
            let mut job = egui::text::LayoutJob::simple(text.into(), font, color, text_width);
            job.halign = Align::Center;
            ui.painter().layout_job(job)
        };
        let title = layout(
            self.title,
            semibold(if illustrated {
                if width < 370. { 18. } else { 22. }
            } else {
                text_size::BODY
            }),
            colors.ink,
        );
        let description = layout(
            self.description,
            FontId::proportional(if illustrated {
                14.
            } else {
                text_size::SECONDARY
            }),
            colors.muted,
        );
        let gap = if self.title.is_empty() || self.description.is_empty() {
            0.
        } else {
            8.
        };
        let action_height = if rows == 0 {
            0.
        } else {
            12. + rows as f32 * 32. + (rows - 1) as f32 * 4.
        };
        let text_height = title.size().y + gap + description.size().y + action_height;
        let max_height = if available.y.is_finite() {
            available.y
        } else {
            ui.clip_rect().height()
        };
        let art_width = if illustrated {
            (width - padding)
                .min(480.)
                .min((max_height - text_height - 44.) * 480. / 252.)
        } else {
            0.
        };
        let art_height = if art_width >= 130. {
            art_width * 252. / 480. + 12.
        } else {
            0.
        };
        let content_height = text_height + art_height;
        // Stacked content-sized sections have no assigned height. Give those
        // a compact natural size; docked/floating panes use their full height.
        let height = if self.fit_content {
            0.
        } else if available.y.is_finite() {
            available.y.max(0.)
        } else if illustrated {
            max_height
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
                if art_height > 0.
                    && let Some(art) = self.art
                {
                    let texture = art.texture(ui.ctx());
                    ui.image((texture.id(), Vec2::new(art_width, art_height - 12.)));
                    ui.add_space(12.);
                }
                ui.add(egui::Label::new(title));
                ui.add_space(gap);
                ui.add(egui::Label::new(description));
                if rows > 0 {
                    ui.add_space(12.);
                    ui.spacing_mut().button_padding = egui::vec2(if illustrated { 16. } else { 8. }, 4.);
                    ui.spacing_mut().interact_size.y = 32.;
                    ui.spacing_mut().item_spacing.y = 4.;
                    actions(ui);
                }
            },
        )
        .response
    }
}
