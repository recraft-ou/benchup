//! Searchable lists in docked sections. Docking owns the header and its hit targets.
use super::*;
use crate::theme::ControlPalette;
use egui::AtomExt as _;

/// The header slots and search binding for a stage's list. Rows stay with their model.
pub(in crate::app) struct SidebarList<H: ?Sized> {
    pub(super) title: &'static str,
    pub(super) total: Option<usize>,
    pub(super) controls: InspectorHeaderAction,
    search: fn(&mut H) -> ListSearch<'_>,
    footer_row_height: Option<f32>,
}

impl<H: ?Sized> SidebarList<H> {
    pub(in crate::app) fn new(
        section: impl DockSection,
        total: impl Into<Option<usize>>,
        search: fn(&mut H) -> ListSearch<'_>,
    ) -> Self {
        Self {
            title: section.title(),
            total: total.into(),
            controls: section.header_action(),
            search,
            footer_row_height: None,
        }
    }

    pub(in crate::app) fn with_footer_row_height(mut self, height: f32) -> Self {
        self.footer_row_height = Some(height);
        self
    }

    pub(super) fn footer_margin(&self, ui: &egui::Ui, section: impl DockSection) -> egui::Margin {
        let mut margin = egui::Margin::symmetric(INSPECTOR_MARGIN, 4);
        if self.total == Some(0)
            && remembered_section_open(ui.ctx(), section.key()).unwrap_or(section.default_open())
        {
            margin.bottom = margin.left + FLUSH_BODY_MARGIN.left - FLUSH_BODY_MARGIN.bottom;
        }
        margin
    }

    pub(super) fn footer_height(&self, ui: &egui::Ui, section: impl DockSection, margin: egui::Margin) -> f32 {
        let header = inspector_header_height(ui, false) + margin.sum().y;
        if !remembered_section_open(ui.ctx(), section.key()).unwrap_or(section.default_open()) {
            return header;
        }
        // Fit short lists, and leave the majority of a short sidebar for the dock.
        let maximum = ui.available_height() * 0.45;
        if self.total == Some(0)
            && let Some(height) = ui.ctx().data(|d| d.get_temp::<f32>(
                egui::Id::unique((section.key(), "empty_footer_height")),
            ))
        {
            return (height + margin.sum().y).max(header);
        }
        let rows = self.total.unwrap_or(1) as f32;
        let row_height = self
            .footer_row_height
            .unwrap_or(ui.spacing().interact_size.y + ui.spacing().item_spacing.y);
        (header + 48. + rows * row_height)
            .min(maximum)
            .max(header)
    }

    pub(super) fn show_footer<S: DockSection>(&self, ui: &mut egui::Ui, host: &mut H, section: S)
    where
        H: SectionContents<S>,
    {
        let style = SectionStyle {
            default_open: section.default_open(),
            action: InspectorHeaderAction::None,
            count: self.total,
            note: None,
            compact: false,
            divider: false,
            flush: true,
        };
        let mut body_visible = false;
        let section_response = inspector_section_styled(ui, self.title, section.key(), style, None, None, |ui| {
            body_visible = true;
            self.show(ui, host, |host, ui| host.section_contents(ui, section, false));
        });
        if self.total == Some(0) && body_visible {
            let height = section_response.response.rect.height().ceil();
            let id = egui::Id::unique((section.key(), "empty_footer_height"));
            if ui.ctx().data(|d| d.get_temp::<f32>(id)) != Some(height) {
                ui.ctx().data_mut(|d| d.insert_temp(id, height));
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn show(
        &self,
        ui: &mut egui::Ui,
        host: &mut H,
        rows: impl FnOnce(&mut H, &mut egui::Ui),
    ) {
        (self.search)(host).show(ui);
        rows(host, ui);
    }
}

impl BenchUpApp {
    pub(in crate::app) fn model_has_list_geometry(&self) -> bool {
        let model = &self.doc.model;
        !(model.objects.is_empty() && model.vertices.is_empty() && model.edges.is_empty()
            && model.faces.is_empty() && model.guides.is_empty() && model.dimensions.is_empty()
            && model.texts.is_empty() && model.reference_images.is_empty())
    }
}

pub(in crate::app) struct ListSearch<'a> {
    id: &'static str,
    hint: &'static str,
    value: &'a mut String,
    focus: bool,
    help: Option<&'static str>,
}

impl<'a> ListSearch<'a> {
    pub(in crate::app) fn new(id: &'static str, hint: &'static str, value: &'a mut String) -> Self {
        Self {
            id,
            hint,
            value,
            focus: false,
            help: None,
        }
    }

    pub(super) fn with_focus(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }

    pub(super) fn with_help(mut self, help: &'static str) -> Self {
        self.help = Some(help);
        self
    }

    pub(in crate::app) fn show(self, ui: &mut egui::Ui) {
        let edit = egui::TextEdit::singleline(self.value).id(egui::Id::unique(self.id));
        let response = search_field(ui, self.hint, edit)
            .response
            .accessible_name(self.hint);
        if self.focus {
            response.request_focus();
            response.scroll_to_me(Some(egui::Align::Center));
        }
        if let Some(help) = self.help {
            response.on_hover_text(help);
        }
        ui.add_space(4.);
    }
}

pub(in crate::app) fn search_field(
    ui: &mut egui::Ui,
    hint: &str,
    edit: egui::TextEdit<'_>,
) -> egui::WidgetAtomResponse {
    let colors = ControlPalette::for_ui(ui);
    ui.scope(|ui| {
        ui.spacing_mut().icon_spacing = 8.;
        edit.font(FontId::new(
            13.,
            crate::theme::sidebar_title_font(ui.style()).family,
        ))
        .align(Align2::LEFT_CENTER)
        .min_size(egui::vec2(0., 32.))
        .prefix(
            egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
                icons::sized_line_icon(
                    ui.painter(),
                    args.rect.center(),
                    "search",
                    colors.muted,
                    22.,
                );
            })
            .atom_align(Align2::CENTER_CENTER),
        )
        .hint_text(hint.to_owned())
        .desired_width(f32::INFINITY)
        .margin(egui::Margin::symmetric(9, 0))
        .show(ui)
        .response
    })
    .inner
}
