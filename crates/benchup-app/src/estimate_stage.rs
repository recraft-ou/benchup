//! Dockable navigation, pricing and quote controls for the Estimate stage.
use super::*;
use sidebar::{
    DockSection, InspectorHeaderAction, InspectorSection, InspectorSide, SectionContents,
};
use time_estimates::BreakdownCategory;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Section {
    // Retained for saved sidebar layouts.
    Parts,
    Materials,
    Pricing,
    Quote,
    Totals,
    Breakdown,
}

impl Section {
    fn inspector(self) -> Option<InspectorSection> {
        match self {
            Self::Materials => Some(InspectorSection::MaterialEstimate),
            _ => None,
        }
    }
}

impl DockSection for Section {
    type Visibility = ();
    const SECTIONS: &'static [Self] = &[
        Self::Parts,
        Self::Materials,
        Self::Pricing,
        Self::Quote,
        Self::Totals,
        Self::Breakdown,
    ];
    const ID_SALT: &'static str = "estimate_stage";

    fn index(self) -> usize {
        self as usize
    }

    fn key(self) -> &'static str {
        match self {
            Self::Parts => "estimate_stage/parts",
            Self::Materials => "estimate_stage/materials",
            Self::Pricing => "estimate_stage/pricing",
            Self::Quote => "estimate_stage/quote_options",
            Self::Totals => "estimate_stage/totals",
            Self::Breakdown => "estimate_stage/breakdown",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Pricing => tr!("estimate_page.pricing"),
            Self::Quote => tr!("estimate_page.quote"),
            Self::Totals => tr!("quote.totals"),
            Self::Breakdown => tr!("estimate_page.breakdown"),
            Self::Materials => DockSection::title(InspectorSection::MaterialEstimate),
            Self::Parts => DockSection::title(InspectorSection::Outliner),
        }
    }

    fn default_open(self) -> bool {
        !matches!(self, Self::Parts | Self::Materials)
    }

    fn default_side(self) -> InspectorSide {
        match self {
            Self::Parts | Self::Breakdown => InspectorSide::Left,
            _ => InspectorSide::Right,
        }
    }

    fn compact(self) -> bool {
        self != Self::Breakdown
    }

    fn header_divider(self, count: Option<usize>) -> bool {
        matches!(self, Self::Pricing | Self::Quote | Self::Totals)
            || (self.compact() && count.is_some())
    }

    fn visible(self, _: ()) -> bool {
        self != Self::Parts
    }

    fn fills_pane(self) -> bool {
        self != Self::Breakdown
    }

    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "estimate_stage/left",
            InspectorSide::Right => "estimate_stage/right",
        }
    }

    fn header_action(self) -> InspectorHeaderAction {
        self.inspector()
            .map_or(InspectorHeaderAction::None, |s| s.header_action())
    }

    fn flush_body(self) -> bool {
        self == Self::Breakdown || self.inspector().is_some_and(|s| s.flush_body())
    }
}

struct Sections<'a> {
    app: &'a mut BenchUpApp,
    reveal: Option<BreakdownCategory>,
}

impl SectionContents<Section> for Sections<'_> {
    fn section_header_note(&mut self, ctx: &egui::Context, section: Section) -> Option<String> {
        (section == Section::Breakdown).then(|| self.app.estimate_labour_time(ctx))
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, fill_pane: bool) {
        if let Some(inspector) = section.inspector() {
            self.app.section_contents(ui, inspector, fill_pane);
        } else if section == Section::Breakdown {
            if let Some(category) = self.app.estimate_breakdown_sidebar(ui) {
                self.app.estimate_category = category;
                self.app.estimate_quote = false;
                self.reveal = Some(category);
            }
        } else {
            self.app.quote_sidebar(ui, section);
        }
    }

    fn section_header_action(&mut self, ui: &mut egui::Ui, section: Section, rect: Rect) {
        if let Some(inspector) = section.inspector() {
            self.app.section_header_action(ui, inspector, rect);
        }
    }

    fn has_footer(&self, _side: InspectorSide) -> bool {
        true
    }

    fn section_footer(&mut self, ui: &mut egui::Ui, side: InspectorSide) {
        if side == InspectorSide::Left {
            self.app.estimate_labour_footer(ui);
            return;
        }
        let quote = self.app.estimate_quote;
        let ready = !self.app.project.blocked() && (!quote || self.app.quote_export_ready());
        if workshop_controls::export_pdf_button(ui, ready).clicked() {
            if quote {
                self.app.export_quote(ui.ctx());
            } else {
                self.app.queue_pdf_export(ui.ctx(), pdf_export::Kind::Breakdown);
            }
        }
    }
}

impl BenchUpApp {
    pub(super) fn estimate_stage(&mut self, ui: &mut egui::Ui) {
        self.viewport = Rect::NOTHING;
        if self.estimate_quote {
            self.prepare_quote_image(ui.ctx());
        }
        let mut layout = std::mem::take(&mut self.estimate_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        let mut sections = Sections {
            app: self,
            reveal: None,
        };
        layout.show_stage_sidebars(ui, &mut widths, 360., &mut sections);
        let reveal = sections.reveal;
        self.estimate_sidebar = layout;
        [self.left_inspector_width, self.inspector_width] = widths;

        self.estimate_dashboard(ui, reveal);
    }
}
