use super::*;
use benchup_core::connections::ConnectionOperation;
use sidebar::{DockSection, InspectorSide, SectionContents};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum JoinerySection {
    Outliner,
    Editor,
    Joints,
    Contacts,
}

impl DockSection for JoinerySection {
    type Visibility = bool;
    const SECTIONS: &'static [Self] = &[Self::Outliner, Self::Editor, Self::Joints, Self::Contacts];
    const ID_SALT: &'static str = "joinery_stage";

    fn index(self) -> usize {
        self as usize
    }

    fn key(self) -> &'static str {
        match self {
            Self::Outliner => "joinery_stage/outliner",
            Self::Joints => "joinery_stage/joints",
            Self::Contacts => "joinery_stage/contacts",
            Self::Editor => "joinery_stage/editor",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Outliner => tr!("sidebar.outliner"),
            Self::Joints => tr!("sidebar.joints"),
            Self::Contacts => tr!("joinery.contacts"),
            Self::Editor => tr!("joinery.wood_joinery"),
        }
    }

    // Keep the serialized variant so old split layouts can be restored.
    fn visible(self, has_geometry: bool) -> bool {
        match self {
            Self::Editor => has_geometry,
            Self::Joints => true,
            Self::Outliner | Self::Contacts => false,
        }
    }

    fn reserve_empty_side(has_geometry: bool) -> bool {
        has_geometry
    }

    fn default_open(self) -> bool {
        !matches!(self, Self::Outliner | Self::Contacts)
    }

    fn default_side(self) -> InspectorSide {
        match self {
            Self::Contacts | Self::Outliner | Self::Joints => InspectorSide::Left,
            Self::Editor => InspectorSide::Right,
        }
    }

    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "joinery_stage/left",
            InspectorSide::Right => "joinery_stage/right",
        }
    }

    fn flush_body(self) -> bool {
        self == Self::Outliner
    }
}

impl SectionContents<JoinerySection> for BenchUpApp {
    fn stage_sidebars_open(&self) -> bool {
        self.inspector
    }

    fn stage_visibility(&self) -> bool {
        self.model_has_list_geometry()
    }

    fn scrolls_own_body(&self, section: JoinerySection, size: Vec2) -> bool {
        section == JoinerySection::Editor && self.joinery_edit_members().is_some()
            && size.y >= 250. && size.x >= 220.
    }

    fn footer_list(&self, side: InspectorSide) -> Option<JoinerySection> {
        (side == InspectorSide::Left).then_some(JoinerySection::Contacts)
    }

    fn context_title(&self, section: JoinerySection) -> Option<String> {
        if section != JoinerySection::Editor {
            return None;
        }
        let members = self.joinery_edit_members()?;
        Some(
            members
                .map(|id| {
                    self.doc
                        .model
                        .objects
                        .get(&id)
                        .map(|p| p.name.trim())
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| tr!("outliner.entity_number", id = id))
                })
                .join(" → "),
        )
    }

    fn sidebar_list(&self, section: JoinerySection) -> Option<sidebar::SidebarList<Self>> {
        if section == JoinerySection::Contacts {
            // Reuse the contact count computed by the list or a new joint draft.
            return Some(sidebar::SidebarList::new(section, self.cached_contact_count(), |app: &mut Self| {
                sidebar::ListSearch::new("joinery_stage/contacts/search", tr!("design.find_part"), &mut app.joinery.contacts_search)
            }));
        }
        (section == JoinerySection::Joints).then(|| {
            let total = self.doc
                .model
                .connections
                .values()
                .filter(|joint| {
                    matches!(joint.operation, ConnectionOperation::Joinery(_))
                        && joinery::joint_in_view(&self.doc.model, joint)
                        && joint
                            .members
                            .iter()
                            .all(|id| !self.doc.model.is_hidden(*id))
                })
                .count();
            sidebar::SidebarList::new(section, total, |app: &mut Self| sidebar::ListSearch::new(
                "joinery_stage/search", tr!("joinery.find_joint"), &mut app.joinery.search,
            ))
        })
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: JoinerySection, fill_pane: bool) {
        let family = crate::theme::sidebar_title_font(ui.style()).family;
        for text_style in [
            egui::TextStyle::Body,
            egui::TextStyle::Button,
            egui::TextStyle::Small,
        ] {
            if let Some(font) = ui.style_mut().text_styles.get_mut(&text_style) {
                font.family = family.clone();
            }
        }
        match section {
            JoinerySection::Outliner => self.outliner_rows(ui, fill_pane, None),
            JoinerySection::Joints => self.stage_joint_list(ui),
            JoinerySection::Contacts => self.stage_contacts(ui),
            JoinerySection::Editor => {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(3, 6))
                    .show(ui, |ui| {
                        workshop_controls::controls(ui);
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.spacing_mut().interact_size.y = 23.;
                        self.wood_joinery_panel(ui, fill_pane);
                    });
            }
        }
    }
}

impl BenchUpApp {
    pub(super) fn joinery_stage_sidebars(&mut self, ui: &mut egui::Ui) {
        self.connection_sidebar_selection(ui.ctx());
        let mut layout = std::mem::take(&mut self.joinery_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        layout.show_stage_sidebars(ui, &mut widths, 300., self);
        self.joinery_sidebar = layout;
        [self.left_inspector_width, self.inspector_width] = widths;
    }
}
