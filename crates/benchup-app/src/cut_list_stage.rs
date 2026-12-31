//! The Cut list stage: the parts on the left, the cut table and stock sheets in the
//! centre, and the stock to buy, the summary, the layout options and the fixed export buttons
//! on the right.
//! Clicking a part, row or piece selects it in the model, and the model selection is
//! highlighted here.
//!
//! The side panels use the same docking as Design's sidebars, with their own sections
//! and saved layout, so sections can be reordered, collapsed, moved between sides and
//! split into areas.
use super::*;
use benchup_core::tr;
use crate::cutting_layout::Strategy;
use crate::cutting_plan::{CutReport, CutView};
use cutting_view::{Pick, Totals};
use sidebar::{DockSection, InspectorHeaderAction, InspectorSection, InspectorSide, SectionContents};

#[path = "cut_list_empty.rs"]
mod empty;
use empty::{Empty, EmptyStateCache};

const CENTRE_MIN_WIDTH: f32 = 360.;
/// How much of the footer the labels button takes next to the PDF export.
const LABELS_BUTTON_SHARE: f32 = 0.44;
const TABLE_SCROLL: &str = "cut_list/table";

/// The sections of the Cut list stage's sidebars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CutListSection {
    Parts,
    Stock,
    Summary,
    Layout,
}

impl DockSection for CutListSection {
    type Visibility = ();

    // Keep new sections at the end so older saved layouts only gain them.
    const SECTIONS: &'static [Self] = &[Self::Parts, Self::Stock, Self::Summary, Self::Layout];
    const ID_SALT: &'static str = "cut_list";

    fn index(self) -> usize {
        self as usize
    }

    fn key(self) -> &'static str {
        match self {
            Self::Parts => "cut_list_parts",
            Self::Stock => "cut_list_stock",
            Self::Summary => "cut_list_summary",
            Self::Layout => "cut_list_layout",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Parts => DockSection::title(InspectorSection::Outliner),
            Self::Stock => tr!("cutting_view.stock_to_buy"),
            Self::Summary => tr!("cutting_view.summary"),
            Self::Layout => tr!("cutting_view.layout_options"),
        }
    }

    fn default_open(self) -> bool {
        true
    }

    fn default_side(self) -> InspectorSide {
        match self {
            Self::Parts => InspectorSide::Left,
            Self::Stock | Self::Summary | Self::Layout => InspectorSide::Right,
        }
    }

    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "cut_list/left",
            InspectorSide::Right => "cut_list/right",
        }
    }

    fn header_action(self) -> InspectorHeaderAction {
        match self {
            Self::Parts => InspectorSection::Outliner.header_action(),
            _ => InspectorHeaderAction::None,
        }
    }

    fn compact(self) -> bool {
        self != Self::Parts
    }

    fn flush_body(self) -> bool {
        self == Self::Parts
    }
}

/// Runtime state of the open stage, reset when it closes.
#[derive(Default)]
pub(crate) struct State {
    /// The highlighted parts last frame; `None` before the stage first shows them.
    highlighted: Option<BTreeSet<u64>>,
    empty: EmptyStateCache,
    table_clicked: bool,
    reveal_part: Option<u64>,
    reveal_table: bool,
}

enum Report<'a> {
    Calculating,
    Empty(Empty),
    Ready(&'a CutView, Totals),
}

/// Draws the Cut list sections for one frame and collects what they ask for.
struct Sections<'a> {
    app: &'a mut BenchUpApp,
    report: &'a Report<'a>,
    selection: &'a mut bool,
    labels: bool,
    pdf: bool,
}

impl SectionContents<CutListSection> for Sections<'_> {
    fn sidebar_list(&self, section: CutListSection) -> Option<sidebar::SidebarList<Self>> {
        (section == CutListSection::Parts).then(|| sidebar::SidebarList::new(
            section, self.app.doc.model.objects.len(), |host: &mut Self| host.app.parts_search_input(),
        ))
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: CutListSection, fill_pane: bool) {
        ui.visuals_mut().disabled_alpha = 0.4;
        let currency = self.app.general_settings.stock.currency.clone();
        match section {
            CutListSection::Parts => {
                let reveal = self.app.project.cut_list.reveal_part.take();
                if self.app.doc.model.objects.is_empty() && matches!(self.report, Report::Empty(Empty::Flat(_))) {
                    crate::empty_state::EmptyState::new(tr!("empty.parts"), tr!("empty.parts_hint")).show(ui);
                } else {
                    self.app.outliner_rows(ui, fill_pane, reveal);
                }
            }
            CutListSection::Stock | CutListSection::Summary => match self.report {
                Report::Calculating => {
                    ui.text_weak(tr!("cutting_view.calculating"));
                }
                Report::Empty(reason) if section == CutListSection::Stock => reason.stock(ui),
                Report::Empty(reason) => reason.summary(ui, self.app.project.cutting_plan_used_area_cost),
                Report::Ready(view, totals) if section == CutListSection::Stock => {
                    cutting_view::stock_to_buy(ui, view, totals, &currency, self.app.doc.display.units);
                }
                Report::Ready(_, totals) => {
                    let used_cost = self.app.project.cutting_plan_used_area_cost;
                    cutting_view::summary(ui, totals, &currency, used_cost, self.app.doc.display.units);
                }
            },
            CutListSection::Layout => {
                self.app.cut_list_layout_options(ui, self.selection);
            }
        }
    }

    fn has_footer(&self, side: InspectorSide) -> bool {
        side == InspectorSide::Right
    }

    fn section_footer(&mut self, ui: &mut egui::Ui, _side: InspectorSide) {
        let enabled = !self.app.project.blocked() && matches!(self.report, Report::Ready(..));
        // The export label is the longer one in every language, so it gets the wider share.
        let gap = ui.spacing().item_spacing.x;
        let labels_width = ((ui.available_width() - gap) * LABELS_BUTTON_SHARE).floor();
        ui.horizontal_top(|ui| {
            self.labels |= ui
                .allocate_ui_with_layout(
                    egui::vec2(labels_width, 0.),
                    egui::Layout::top_down_justified(egui::Align::Center),
                    |ui| {
                        ui.add_enabled(
                            enabled,
                            icons::labeled_button(
                                "printer",
                                tr!("common.labels"),
                                Palette::for_ui(ui).ink,
                            ),
                        )
                    },
                )
                .inner
                .clicked();
            self.pdf |= workshop_controls::export_pdf_button(ui, enabled).clicked();
        });
    }


    fn section_header_action(&mut self, ui: &mut egui::Ui, section: CutListSection, rect: Rect) {
        if section == CutListSection::Parts {
            self.app.section_header_action(ui, InspectorSection::Outliner, rect);
        }
    }
}

impl BenchUpApp {
    pub(super) fn cut_list_stage(&mut self, ui: &mut egui::Ui) {
        self.viewport = Rect::NOTHING;
        let ctx = ui.ctx().clone();
        // Keep the report scope stable while either the tree or table edits the selection.
        self.project.cut_scope.get_or_insert_with(|| self.selected.clone());
        let selection_before = self.cut_report_selection();
        let mut selection = selection_before;
        let revision = self.document_revision(&ctx);
        let model = self.document_model.shared();
        let scope = if selection { self.cut_scope().clone() } else { BTreeSet::new() };
        let layout = self.project.cutting_plan_layout;
        // The cache lends its layout for the whole frame while the panels edit the app.
        let mut cache = std::mem::take(&mut self.project.cut_view);
        let _ = cache.view(&ctx, revision, &model, &scope, layout);
        // An empty-state action must never target a previous revision or selection.
        let report = match cache.current_for(revision, &scope, layout) {
            None => Report::Calculating,
            Some(Err(message)) => Report::Empty(
                self.project.cut_list.empty.reason(&model, revision, &scope, message),
            ),
            Some(Ok(view)) => Report::Ready(view, cutting_view::totals(view, &self.general_settings.stock)),
        };
        let highlighted = match &report {
            Report::Ready(view, _) => self.selected_cut_parts(view),
            _ => BTreeSet::new(),
        };
        let table_clicked = std::mem::take(&mut self.project.cut_list.table_clicked);
        if table_clicked || self.project.cut_list.highlighted.is_none() {
            self.project.cut_list.reveal_part = self.selected.first().copied();
        }
        if self.project.cut_list.highlighted.as_ref() != Some(&highlighted) {
            self.project.cut_list.reveal_table = !highlighted.is_empty() && !table_clicked;
            self.project.cut_list.highlighted = Some(highlighted.clone());
        }
        let reveal_table = self.project.cut_list.reveal_table;

        // The sidebars borrow the app while they draw the sections.
        let mut sidebar = std::mem::take(&mut self.cut_list_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        let mut sections = Sections {
            app: self,
            report: &report,
            selection: &mut selection,
            labels: false,
            pdf: false,
        };
        sidebar.show_stage_sidebars(ui, &mut widths, CENTRE_MIN_WIDTH, &mut sections);
        let Sections { labels, pdf, .. } = sections;
        self.cut_list_sidebar = sidebar;
        [self.left_inspector_width, self.inspector_width] = widths;
        let mut table_pick = None;

        let mut action = None;
        workshop_controls::report_page(ui, TABLE_SCROLL, tr!("app.main_section.cut_list"), |ui| {
            match report {
                Report::Ready(view, _) => {
                    ui.text_weak(tr!("cutting_view.lead"));
                    let (pick, revealed) =
                        cutting_view::show(ui, view, &self.general_settings.stock, &highlighted, layout.kerf_mm, reveal_table, self.doc.display.units);
                    table_pick = pick;
                    self.project.cut_list.reveal_table &= !revealed;
                }
                Report::Calculating => {
                    ui.text_weak(tr!("cutting_view.calculating"));
                }
                Report::Empty(reason) => {
                    if reason.show(ui, &model) {
                        action = Some(reason);
                    }
                }
            }
        });
        self.project.cut_view = cache;
        if let Some(reason) = action {
            self.start_cut_action(reason, &mut selection, &ctx);
        }
        self.cut_action_dialog(&ctx, revision);

        if labels {
            self.prepare_cut_report(CutReport::WorkshopLabels, &ctx);
        }
        if pdf {
            self.export_cut_report(&ctx, CutReport::CuttingPlan, selection);
        }
        if selection != selection_before {
            self.project.cutting_plan_selection_preference = Some(selection);
            // A new scope choice starts from the current selection.
            self.project.cut_scope = None;
        }
        if let Some(pick) = table_pick {
            self.select_cut_parts(pick, &ctx);
            self.project.cut_list.table_clicked = true;
        }
    }

    /// The scope and layout options of the cut list, with values in one column like
    /// the other sidebar tables.
    fn cut_list_layout_options(&mut self, ui: &mut egui::Ui, selection: &mut bool) {
        use crate::inspector_table::inspector_field;
        // Parts selected from the stage can become the new scope.
        let can_select = !self.cut_scope().is_empty() || !self.selected.is_empty();
        sidebar::scope_control(
            ui,
            selection,
            can_select,
            [tr!("projects.whole_project_visible_only"), tr!("projects.selected_parts_assemblies_visible_only")],
        );
        ui.add_space(4.);
        self.cut_allowance_field(ui);
        let fill = |ui: &egui::Ui| [ui.available_width(), ui.spacing().interact_size.y];
        let units = self.doc.display.units;
        let layout = &mut self.project.cutting_plan_layout;
        inspector_field(ui, "cut_list_kerf", tr!("projects.saw_kerf_cut_width"), |ui| {
            ui.add_sized(fill(ui), precision::mm_drag(&mut layout.kerf_mm, units).range(0. ..=100.))
        });
        inspector_field(ui, "cut_list_edge_trim", tr!("projects.edge_trim"), |ui| {
            ui.add_sized(fill(ui), precision::mm_drag(&mut layout.edge_trim_mm, units).range(0. ..=100.))
                .on_hover_text(tr!("projects.edge_trim_hint", threshold = units.format_length(0.6)))
        });
        inspector_field(ui, "cut_list_strategy", tr!("projects.cut_layout_strategy"), |ui| {
            crate::theme::select_box("cut_layout_strategy")
                .width(ui.available_width())
                .selected_text(layout.strategy.label())
                .show_ui(ui, |ui| {
                    for strategy in [Strategy::Fewest, Strategy::RipFirst, Strategy::LargestOffcut] {
                        ui.selectable_value(&mut layout.strategy, strategy, strategy.label())
                            .on_hover_text(strategy.hint());
                    }
                })
                .response
                .on_hover_text(layout.strategy.hint())
        });
        for (value, label, hint) in [
            (
                &mut layout.allow_rotation,
                tr!("projects.allow_rotating_pieces_90_degrees"),
                tr!("projects.leave_off_when_the_length_must_follow_the"),
            ),
            (
                &mut layout.respect_grain,
                tr!("projects.respect_wood_grain_direction"),
                tr!("projects.align_part_grain_with_stock_length"),
            ),
            (
                &mut layout.show_joinery,
                tr!("projects.show_wood_joinery"),
                tr!("projects.show_joinery_as_dashed_outlines"),
            ),
            (
                &mut self.project.cutting_plan_used_area_cost,
                tr!("projects.show_used_area_cost"),
                tr!("projects.used_area_cost_hint"),
            ),
        ] {
            ui.control_checkbox(value, label).on_hover_text(hint);
        }
        ui.add_space(4.);
        for note in [
            tr!("projects.only_visible_parts_with_assigned_stock_materials_are"),
            tr!("projects.layouts_use_assigned_stock_dimensions_and_saw_kerf"),
        ] {
            ui.text_weak(egui::RichText::new(note).small());
        }
    }

    pub(super) fn cut_allowance_field(&mut self, ui: &mut egui::Ui) {
        use crate::inspector_table::{Column, InspectorTable};

        let Some(id) = self
            .selected_part_id()
            .filter(|&id| self.doc.model.is_board_object(id))
        else {
            return;
        };
        let object = &self.doc.model.objects[&id];
        let current = object.cut_allowance_tenths_mm;
        let units = self.doc.display.units;
        let display = units.format_workshop_length(object.cut_allowance_mm() / 1000.);
        let editable = self.selected_part_edit_allowed(ui.ctx()) && !self.doc.model.is_hidden(id);
        let label = tr!("cutting_view.cut_allowance");
        let hint = tr!("cutting_view.cut_allowance_hint");
        let mut input = None;
        let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]).centered();
        table.row(ui, "part_cut_allowance", |column, ui| {
            if column == 0 {
                ui.text_label(label).on_hover_text(hint);
                return;
            }
            let input_id = ui.make_persistent_id(("cut_allowance_input", id, current));
            input =
                selection_toolbar::dimension_field(ui, input_id, &display, editable, |ui, edit| {
                    ui.add(edit.desired_width(ui.available_width()))
                        .accessible_name(label)
                        .on_hover_text(hint)
                },
            );
        });
        let Some(input) = input else { return };
        let allowance = precision::length(&input, units.length)
            .ok()
            .and_then(|metres| benchup_core::Object::cut_allowance_from_mm(metres * 1000.));
        match allowance {
            Some(allowance) if allowance != current => {
                let before = self.doc.model.clone();
                self.doc.model.objects.get_mut(&id).unwrap().cut_allowance_tenths_mm = allowance;
                self.finish_context_state_edit(
                    tr!("cutting_view.set_cut_allowance"),
                    before,
                    ui.ctx(),
                );
            }
            Some(_) => {}
            None => self.say(ui.ctx(), tr!("cutting_view.invalid_cut_allowance")),
        }
    }

    /// Cut list objects that are selected, directly, through an enclosing group, or
    /// through their own faces and edges.
    pub(super) fn selected_cut_parts(&self, view: &CutView) -> BTreeSet<u64> {
        let model = &self.doc.model;
        view.sections
            .iter()
            .flat_map(|section| &section.rows)
            .flat_map(|row| row.objects.iter().flatten())
            .copied()
            .filter(|id| {
                std::iter::successors(Some(*id), |id| model.parent(*id))
                    .any(|id| self.selected.contains(&id))
                    || model
                        .objects
                        .get(id)
                        .is_some_and(|object| !object.entities.is_disjoint(&self.selected))
            })
            .collect()
    }

    /// Selects clicked cut list parts. Parts from different groups are selected through
    /// their enclosing groups in the deepest context they share, because a selection
    /// stays inside one editing context.
    pub(super) fn select_cut_parts(&mut self, pick: Pick, ctx: &egui::Context) {
        let model = &self.doc.model;
        let objects: Vec<u64> = pick
            .objects
            .into_iter()
            .filter(|id| model.contains_entity(id))
            .collect();
        let ancestors = |id: u64| -> Vec<Option<u64>> {
            let mut chain: Vec<_> = std::iter::successors(model.parent(id), |id| model.parent(*id))
                .map(Some)
                .collect();
            chain.push(None);
            chain
        };
        let Some(&first) = objects.first() else {
            return;
        };
        let chains: Vec<_> = objects.iter().map(|id| ancestors(*id)).collect();
        let context = chains[0]
            .iter()
            .find(|context| chains.iter().all(|chain| chain.contains(context)))
            .copied()
            .flatten();
        let targets: BTreeSet<u64> = objects
            .iter()
            .filter_map(|id| {
                std::iter::successors(Some(*id), |id| model.parent(*id))
                    .find(|id| model.parent(*id) == context)
            })
            .collect();
        let additive = pick.additive && model.edit_context == context;
        let anchor = targets.first().copied().unwrap_or(first);
        self.project.cut_scope.get_or_insert_with(|| self.selected.clone());
        if !self.prepare_outliner_selection(anchor, ctx) {
            return;
        }
        if additive {
            for target in targets {
                if !self.selected.remove(&target) {
                    self.selected.insert(target);
                }
            }
        } else {
            self.selected = targets;
        }
        self.outliner_anchor = None;
        self.hover = None;
        ctx.request_repaint();
    }
}

#[cfg(test)]
#[path = "cut_list_stage_tests.rs"]
mod tests;
