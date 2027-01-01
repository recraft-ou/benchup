use super::*;
use sidebar::{
    DockSection, InspectorHeaderAction, InspectorSection, InspectorSide, SectionContents,
};

pub(super) const ROUTES_SEARCH_ID: &str = "shaping_stage/search";
pub(super) const SHARP_EDGES_SEARCH_ID: &str = "shaping_stage/sharp_edges/search";

#[derive(Default)]
pub(super) struct ShapingLists {
    revision: Option<u64>,
    groups: Vec<BTreeSet<u64>>,
    leaders: std::collections::BTreeMap<u64, u64>,
    drill_revision: Option<u64>,
    drill_geometry: benchup_core::drill::DrillGeometry,
    pub(super) drills: std::collections::BTreeMap<u64, benchup_core::drill::Drill>,
    sharp: Vec<u64>,
}

impl ShapingLists {
    pub(super) fn update_drills(&mut self, model: &Model, revision: u64) {
        if self.drill_revision == Some(revision) {
            return;
        }
        // Bore ownership comes from the saved topology, including older projects.
        (self.drills, self.drill_geometry) = model.drills_with_geometry();
        self.leaders.clear();
        for (&leader, pattern) in &model.drill_patterns {
            self.leaders.extend(pattern.members.iter().map(|&id| (id, leader)));
        }
        self.drill_revision = Some(revision);
    }

    pub(super) fn drill_leader(&self, id: u64) -> u64 {
        self.leaders.get(&id).copied().unwrap_or(id)
    }

    pub(super) fn owns_drill_geometry(&self, id: u64) -> bool {
        self.drill_geometry.edges.contains(&id) || self.drill_geometry.faces.contains(&id)
    }

    pub(super) fn has_drill_geometry(&self) -> bool {
        !self.drill_geometry.edges.is_empty()
    }

    fn update(&mut self, model: &Model, entities: &renderer::EntityCache, revision: u64) {
        if self.revision == Some(revision) {
            return;
        }
        let mut groups = std::collections::BTreeMap::new();
        for (&id, settings) in &model.routes {
            let state = entities.get(id);
            let parent = entities.parent(id);
            let key = (
                parent,
                parent.is_none().then_some(id),
                settings.profile as u8,
                settings.bit.as_ref().map(|bit| serde_json::to_string(bit).unwrap_or_default()),
                settings.width.to_bits(),
                settings.depth.to_bits(),
                settings.offset.to_bits(),
                settings.angle_degrees.to_bits(),
                settings.reverse,
                state.hidden,
                state.locked,
            );
            groups.entry(key).or_insert_with(BTreeSet::new).insert(id);
        }
        self.groups = groups.into_values().collect();
        self.update_drills(model, revision);
        self.groups.extend(self.drills.keys().filter(|id| self.leaders.get(id).is_none_or(|leader| leader == *id)).map(|&id| BTreeSet::from([id])));

        let mut sides = std::collections::BTreeMap::new();
        for face in model.faces.values().filter(|face| {
            !entities.get(face.id).hidden && !model.reference_images.contains_key(&face.id)
        }) {
            let Some(plane) = benchup_core::faces::plane(model, &face.vertices) else {
                continue;
            };
            let owner = entities.parent(face.id);
            for ring in std::iter::once(&face.vertices).chain(&face.holes) {
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let key = (owner, a.min(b), a.max(b));
                    let (normals, count) = sides.entry(key).or_insert(([DVec3::ZERO; 2], 0_usize));
                    if *count < normals.len() {
                        normals[*count] = plane.normal;
                    }
                    *count += 1;
                }
            }
        }
        self.sharp = model
            .edges
            .values()
            .filter(|edge| !entities.get(edge.id).hidden && !model.routes.contains_key(&edge.id) && !self.drill_geometry.edges.contains(&edge.id))
            .filter_map(|edge| {
                let key = (
                    entities.parent(edge.id),
                    edge.a.min(edge.b),
                    edge.a.max(edge.b),
                );
                let (normals, count) = sides.get(&key)?;
                (*count == 2 && normals[0].dot(normals[1]).abs() < 1. - 1e-7).then_some(edge.id)
            })
            .collect();
        self.revision = Some(revision);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ShapingSection {
    Routes,
    Outliner,
    Tools,
    Editor,
    Estimate,
    History,
    CrossSection,
    SharpEdges,
}

impl DockSection for ShapingSection {
    type Visibility = ();
    const SECTIONS: &'static [Self] = &[
        Self::Routes,
        Self::Outliner,
        Self::Tools,
        Self::Editor,
        Self::Estimate,
        Self::History,
        Self::CrossSection,
        Self::SharpEdges,
    ];
    const ID_SALT: &'static str = "shaping_stage";

    fn index(self) -> usize {
        self as usize
    }

    fn key(self) -> &'static str {
        match self {
            Self::Routes => "shaping/routes",
            Self::Outliner => "shaping/outliner",
            Self::Tools => "shaping/tools",
            Self::Editor => "shaping/editor",
            Self::Estimate => "shaping/estimate",
            Self::History => "shaping/history",
            Self::CrossSection => "shaping/cross_section",
            Self::SharpEdges => "shaping/sharp_edges",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Routes => tr!("app.main_section.shaping"),
            Self::Outliner => tr!("sidebar.outliner"),
            Self::Tools => tr!("app.tools"),
            Self::Editor => tr!("shaping.edge_profiles"),
            Self::Estimate => tr!("time_estimates.router_whole_project"),
            Self::History => tr!("sidebar.history"),
            Self::CrossSection => tr!("view_controls.sections"),
            Self::SharpEdges => tr!("shaping.sharp_edges"),
        }
    }

    // Keep hidden sections in saved layouts so existing splits and section order survive.
    fn visible(self, _: ()) -> bool {
        matches!(self, Self::Routes | Self::Editor)
    }

    fn default_open(self) -> bool {
        matches!(self, Self::Editor | Self::Routes)
    }

    fn default_side(self) -> InspectorSide {
        match self {
            Self::Routes | Self::Outliner | Self::SharpEdges => InspectorSide::Left,
            _ => InspectorSide::Right,
        }
    }

    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "shaping/left",
            InspectorSide::Right => "shaping/right",
        }
    }

    fn header_action(self) -> InspectorHeaderAction {
        if self == Self::Outliner {
            InspectorSection::Outliner.header_action()
        } else {
            InspectorHeaderAction::None
        }
    }

    fn flush_body(self) -> bool {
        self == Self::Outliner
    }
}

impl SectionContents<ShapingSection> for BenchUpApp {
    fn stage_sidebars_open(&self) -> bool {
        self.inspector
    }

    fn pane_placeholder(&self, section: ShapingSection) -> Option<crate::empty_state::EmptyState<'static>> {
        (section == ShapingSection::Editor && !self.model_has_list_geometry() && !self.shaping_tool_active())
            .then(|| crate::empty_state::EmptyState::new(tr!("empty.edges"), tr!("empty.edges_hint")))
    }

    fn footer_list(&self, side: InspectorSide) -> Option<ShapingSection> {
        (side == InspectorSide::Left).then_some(ShapingSection::SharpEdges)
    }

    fn context_title(&self, section: ShapingSection) -> Option<String> {
        if section == ShapingSection::Editor && (self.drilling() || self.selected_drill().is_some()) {
            return Some(tr!("drill.tool").into());
        }
        (section == ShapingSection::Editor)
            .then(|| self.shaping_feature())
            .flatten()
            .map(|(_, settings)| router::shaping_feature_title(&settings, self.doc.display.units))
    }

    fn sidebar_list(&self, section: ShapingSection) -> Option<sidebar::SidebarList<Self>> {
        if section == ShapingSection::SharpEdges {
            return Some(
                sidebar::SidebarList::new(
                    section,
                    self.shaping_lists.sharp.len(),
                    |app: &mut Self| {
                        sidebar::ListSearch::new(
                            SHARP_EDGES_SEARCH_ID,
                            tr!("design.find_part"),
                            &mut app.sharp_edges_filter,
                        )
                    },
                )
                .with_footer_row_height(
                    workshop_controls::LIST_ROW_HEIGHT + workshop_controls::ITEM_SPACING_Y,
                ),
            );
        }
        (section == ShapingSection::Routes).then(|| {
            sidebar::SidebarList::new(
                section,
                self.shaping_lists.groups.len(),
                |app: &mut Self| {
                    sidebar::ListSearch::new(
                        ROUTES_SEARCH_ID,
                        tr!("shaping.search_routes"),
                        &mut app.shaping_filter,
                    )
                },
            )
        })
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: ShapingSection, fill_pane: bool) {
        workshop_controls::controls(ui);
        match section {
            ShapingSection::Routes => self.shaping_routes(ui),
            ShapingSection::Outliner => self.outliner_rows(ui, fill_pane, None),
            ShapingSection::Editor => {
                if let Some(placeholder) = self.pane_placeholder(section) {
                    placeholder.show(ui);
                } else {
                    self.router_contents(ui);
                }
            }
            ShapingSection::History => self.history_contents(ui),
            ShapingSection::CrossSection => self.section_controls(ui),
            ShapingSection::SharpEdges => self.shaping_sharp_edges(ui),
            ShapingSection::Tools | ShapingSection::Estimate => {} // Retired, kept for saved layouts.
        }
    }

    fn section_header_action(&mut self, ui: &mut egui::Ui, section: ShapingSection, rect: Rect) {
        if section == ShapingSection::Outliner {
            self.section_header_action(ui, InspectorSection::Outliner, rect);
        }
    }

    fn take_scroll_request(&mut self, section: ShapingSection) -> bool {
        section == ShapingSection::Editor && std::mem::take(&mut self.router_editor.scroll_to)
    }
}

impl BenchUpApp {
    pub(super) fn step_shaping_feature(&mut self, forward: bool, ctx: &egui::Context) {
        if self.history_preview.is_some() {
            return;
        }
        let current = self.selected_drill().or_else(|| self.shaping_feature().map(|(edge, _)| edge));
        let groups = &self.shaping_lists.groups;
        let index = current.and_then(|edge| groups.iter().position(|group| group.contains(&edge)));
        let editable = |group: &BTreeSet<u64>| {
            group.first().is_some_and(|&edge| {
                (self.doc.model.routes.contains_key(&edge) || self.shaping_lists.drills.contains_key(&edge))
                    && !self.doc.model.is_hidden(edge)
                    && !self.doc.model.is_locked(edge)
            })
        };
        let next = if forward {
            groups
                .iter()
                .skip(index.map_or(0, |i| i + 1))
                .find(|group| editable(group))
        } else {
            groups[..index.unwrap_or(groups.len())]
                .iter()
                .rev()
                .find(|group| editable(group))
        };
        if let Some(edges) = next.cloned() {
            if let Some(&id) = edges.first().filter(|id| self.shaping_lists.drills.contains_key(id)) {
                self.inspect_drill(id, ctx);
                return;
            }
            self.apply_shaping_menu_action(edges, router::ShapingMenuAction::Edit, ctx);
        }
    }

    fn shaping_routes(&mut self, ui: &mut egui::Ui) {
        if self.shaping_lists.groups.is_empty() {
            if !self.shaping_filter.trim().is_empty() {
                ui.text_weak(tr!("shaping.no_matches"));
            } else if !self.model_has_list_geometry() {
                crate::empty_state::EmptyState::empty_parts().show(ui);
            } else {
                crate::empty_state::EmptyState::new(
                    tr!("shaping.no_routes"),
                    tr!("router.click_edges"),
                )
                .show(ui);
            }
            return;
        }
        let model = &self.doc.model;
        let entities = &self.outliner_cache.entities;
        let query = self.shaping_filter.trim().to_lowercase();
        let mut matched = false;
        let mut picked = None;
        let mut menu_action = None;
        ui.add_space(workshop_controls::LIST_HEADING_TOP_SPACING);
        if !model.routes.is_empty() {
            workshop_controls::group_heading(ui, tr!("shaping.edge_profiles"), None);
        }
        for edges in &self.shaping_lists.groups {
            let id = *edges.first().unwrap();
            let Some(settings) = model.routes.get(&id) else {
                continue;
            };
            let parent = entities.parent(id);
            let edge = if edges.len() == 1 {
                tr!("router.edge", id = id)
            } else {
                tr!("shaping.edge_count", count = edges.len())
            };
            let detail = parent
                .and_then(|parent| model.objects.get(&parent))
                .map_or_else(|| edge.clone(), |piece| format!("{} · {edge}", piece.name));
            let profile = router::shaping_feature_title(settings, self.doc.display.units);
            if !query.is_empty()
                && !format!("{profile} {detail}")
                    .to_lowercase()
                    .contains(&query)
            {
                continue;
            }
            matched = true;
            let state = entities.get(id);
            let enabled = self.history_preview.is_none() && !state.hidden && !state.locked;
            let meters: f64 = edges
                .iter()
                .filter_map(|id| model.edges.get(id))
                .map(|edge| model.edge_length(edge))
                .sum();
            let minutes = self.router_rates.work_minutes(1, meters);
            let duration = if minutes >= 1. && minutes.round() < 60. {
                tr!("shaping.minutes", minutes = minutes.round() as u64)
            } else {
                time_estimates::format_minutes(minutes)
            };
            let row = ui
                .add_enabled_ui(enabled, |ui| {
                    let row = workshop_controls::list_row_with_metadata(
                        ui,
                        "",
                        &profile,
                        &detail,
                        &duration,
                        self.shaping_feature_selected(edges),
                    );
                    let icon = Rect::from_center_size(
                        egui::pos2(row.rect.left() + 19., row.rect.center().y),
                        Vec2::splat(15.),
                    );
                    if settings.bit.is_some() {
                        router::library::section(ui, icon.expand(3.), settings);
                    } else {
                        router::profile_tile_icon(
                            ui.painter(),
                            icon,
                            settings.profile,
                            workshop_controls::muted(ui),
                        );
                    }
                    row
                })
                .inner;
            if row.hovered() && ui.input(|i| i.pointer.hover_pos().is_some()) {
                self.outliner_hover.extend(edges);
            }
            crate::menu::context(&row, |ui| {
                if let Some(action) = self.shaping_edge_menu(ui, edges) {
                    menu_action = Some((edges.clone(), action));
                }
            });
            if row.clicked() {
                picked = Some((parent, edges.clone()));
            }
        }
        let mut drill_action = None;
        if !self.shaping_lists.drills.is_empty() {
            workshop_controls::group_heading(ui, tr!("drill.holes"), None);
        }
        for (&id, hole) in &self.shaping_lists.drills {
            if self.shaping_lists.drill_leader(id) != id { continue; }
            let diameter = self.doc.display.units.format_workshop_length(hole.settings.diameter);
            let title = if let Some(owner) = model.fitting_owner(id) {
                format!("{} · Ø {diameter}", model.fittings[&owner].product())
            } else if let Some(p) = model.drill_patterns.get(&id) {
                format!("{} {} × {} · Ø {diameter}", tr!("drill.dynamic"), p.grid.columns.count, p.grid.rows.count)
            } else {
                format!("{} · Ø {diameter}", tr!("drill.tool"))
            };
            let depth = hole.settings.depth.map(|depth| self.doc.display.units.format_workshop_length(depth))
                .unwrap_or_else(|| tr!("drill.through").into());
            let part = entities.parent(id).and_then(|p| model.objects.get(&p))
                .map_or("", |o| o.name.as_str());
            let detail = format!("{part} #{id}");
            if !query.is_empty() && !format!("{title} {detail} {depth}").to_lowercase().contains(&query) {
                continue;
            }
            matched = true;
            let state = entities.get(id);
            let enabled = self.history_preview.is_none() && !state.hidden && !state.locked;
            let row = ui.add_enabled_ui(enabled, |ui| {
                let row = workshop_controls::list_row_with_metadata(
                    ui, "", &title, &detail, &depth, self.selected_drill() == Some(id),
                );
                let icon = Rect::from_center_size(
                    egui::pos2(row.rect.left() + 19., row.rect.center().y), Vec2::splat(15.),
                );
                drill::drill_icon(ui.painter(), icon, workshop_controls::muted(ui));
                row
            }).inner;
            if row.hovered() && ui.input(|i| i.pointer.hover_pos().is_some()) {
                for key in model.drill_members(&id) {
                    if let Some(member) = self.shaping_lists.drills.get(key) {
                        self.outliner_hover.extend(&member.walls);
                    }
                }
            }
            if row.clicked() { drill_action = Some((id, false)); }
            crate::menu::context(&row, |ui| {
                if let Some(remove) = drill::menu(ui) { drill_action = Some((id, remove)); }
            });
        }
        if !matched {
            ui.text_weak(tr!("shaping.no_matches"));
        }
        if let Some((id, remove)) = drill_action {
            self.drill_action(id, remove, ui.ctx());
        } else if let Some((edges, action)) = menu_action {
            self.apply_shaping_menu_action(edges, action, ui.ctx());
        } else if let Some((parent, edges)) = picked {
            self.navigate_context(parent, ui.ctx());
            self.inspect_router_edges(edges, ui.ctx());
        }
    }

    fn shaping_sharp_edges(&mut self, ui: &mut egui::Ui) {
        if self.shaping_lists.sharp.is_empty() {
            ui.add(
                crate::natural_text::Label::new(RichText::new(tr!("shaping.no_sharp_edges")).weak())
                    .wrap(),
            );
            return;
        }

        const SCROLL_KEY: &str = "shaping_stage/sharp_edges/footer_rows";
        let area = egui::ScrollArea::vertical()
            .id_salt(SCROLL_KEY)
            .max_height(ui.available_height())
            .min_scrolled_height(0.)
            .auto_shrink([false, true]);
        let list = sidebar::restored_scroll_area(ui, SCROLL_KEY, area)
            .show(ui, |ui| self.shaping_sharp_edge_rows(ui));
        sidebar::remember_scroll(ui.ctx(), SCROLL_KEY, list.state.clamped_offset());
    }

    fn shaping_sharp_edge_rows(&mut self, ui: &mut egui::Ui) {
        let mut picked = None;
        let mut menu_action = None;
        let query = self.sharp_edges_filter.trim().to_lowercase();
        let mut matched = false;
        for &id in &self.shaping_lists.sharp {
            let parent = self.outliner_cache.entities.parent(id);
            let label = tr!("router.edge", id = id);
            let part = parent
                .and_then(|id| self.doc.model.objects.get(&id))
                .map_or("", |part| part.name.as_str());
            if !query.is_empty() && !format!("{part} {label}").to_lowercase().contains(&query) {
                continue;
            }
            matched = true;
            let enabled =
                self.history_preview.is_none() && !self.outliner_cache.entities.get(id).locked;
            let edges = BTreeSet::from([id]);
            let row = ui
                .add_enabled_ui(enabled, |ui| {
                    workshop_controls::list_row(
                        ui,
                        "",
                        &label,
                        part,
                        self.shaping_feature_selected(&edges),
                    )
                })
                .inner;
            if row.hovered() && ui.input(|i| i.pointer.hover_pos().is_some()) {
                self.outliner_hover.insert(id);
            }
            crate::menu::context(&row, |ui| {
                if let Some(action) = self.shaping_edge_menu(ui, &edges) {
                    menu_action = Some((edges.clone(), action));
                }
            });
            if row.clicked() {
                picked = Some((parent, edges));
            }
        }
        if !matched {
            ui.text_weak(tr!("shaping.no_matches"));
        }
        if let Some((edges, action)) = menu_action {
            self.apply_shaping_menu_action(edges, action, ui.ctx());
        } else if let Some((parent, edges)) = picked {
            self.navigate_context(parent, ui.ctx());
            self.inspect_router_edges(edges, ui.ctx());
        }
    }

    pub(super) fn shaping_stage_sidebars(&mut self, ui: &mut egui::Ui) {
        let revision = self.document_revision(ui.ctx());
        self.outliner_cache
            .entities
            .update_for_revision(&self.doc.model, revision);
        self.shaping_lists
            .update(&self.doc.model, &self.outliner_cache.entities, revision);
        self.reveal_router_section(ui.ctx());
        let mut layout = std::mem::take(&mut self.shaping_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        layout.show_stage_sidebars(ui, &mut widths, 300., self);
        self.shaping_sidebar = layout;
        [self.left_inspector_width, self.inspector_width] = widths;
    }
}
