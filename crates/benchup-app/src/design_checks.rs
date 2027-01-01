//! Checks is a Design subview. Keep the stock model untouched until Apply.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
use Kind::*;
use benchup_core::{
    MaterialId, StockMaterial,
    design_checks::{self as validation, Finding, Fix, Kind, Report},
};
use sidebar::{DockSection, InspectorSide, SectionContents};
use std::collections::BTreeMap;
#[path = "check_diagram.rs"]
mod diagram;
#[path = "check_view.rs"]
mod view;

#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
enum Mode {
    #[default]
    #[serde(alias = "Section")]
    Model,
    Isolate,
    Exploded,
}
#[derive(Clone, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub(super) active: bool,
    query: String,
    mode: Mode,
    pub(super) orbit: bool,
    before: bool,
    alternative: BTreeMap<Kind, usize>,
}
#[derive(Default)]
pub(super) struct State {
    pub(super) options: Preferences,
    pub(super) report_open: bool,
    report: Report,
    // Updated together on each scan. The viewport uses these IDs for both
    // retained selection outlines and filtering edge/face hits.
    pub(super) review_parts: BTreeSet<u64>,
    // Explicit inspection is transient and independent of the Parts selection.
    focused_parts: BTreeSet<u64>,
    pub(super) hovered_part: Option<u64>,
    hovered_row: Option<usize>,
    hovered_marker: Option<usize>,
    leaders: view::LeaderCache,
    orbit_pivot: Option<DVec3>,
    exploded: Option<Exploded>,
    exploded_camera: Option<Camera>,
    pub(super) separation: f64,
    alerts: [usize; 2],
    catalog: BTreeMap<MaterialId, StockMaterial>,
    revision: Option<(u64, usize, Option<MaterialId>, benchup_core::i18n::Language)>,
    selected: usize,
    preview: Option<Model>,
    isolated: Option<Model>,
    fit: bool,
    error: Option<String>,
    advance: bool,
    decisions: BTreeMap<String, validation::Review>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Section {
    Findings,
    Review,
    Detail,
    Drawing,
    Suggestion,
    Parts,
    // Kept for layouts saved before Project check became a fixed footer.
    Project,
}
impl DockSection for Section {
    type Visibility = ();
    const SECTIONS: &'static [Self] = &[
        Self::Findings,
        Self::Review,
        Self::Detail,
        Self::Drawing,
        Self::Suggestion,
        Self::Parts,
    ];
    const ID_SALT: &'static str = "design_checks";
    fn index(self) -> usize {
        self as usize
    }
    fn key(self) -> &'static str {
        match self {
            Self::Findings => "checks/findings",
            Self::Review => "checks/review",
            Self::Project => "checks/project",
            Self::Detail => "checks/detail",
            Self::Drawing => "checks/drawing",
            Self::Suggestion => "checks/fix",
            Self::Parts => "checks/parts",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Findings => tr!("joinery.checks"),
            Self::Review => tr!("checks.workshop"),
            Self::Project => tr!("checks.project"),
            Self::Detail => tr!("checks.finding"),
            Self::Drawing => tr!("checks.section"),
            Self::Suggestion => tr!("checks.suggested"),
            Self::Parts => tr!("checks.parts"),
        }
    }
    fn visible(self, _: ()) -> bool {
        self != Self::Project
    }
    fn default_open(self) -> bool {
        true
    }
    fn default_side(self) -> InspectorSide {
        match self {
            Self::Findings | Self::Review | Self::Project => InspectorSide::Left,
            _ => InspectorSide::Right,
        }
    }
    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "checks/left",
            InspectorSide::Right => "checks/right",
        }
    }
}

fn mm(v: f64) -> String {
    let v = v * 1000.;
    if (v - v.round()).abs() < 0.005 {
        format!("{v:.0} mm")
    } else {
        format!("{v:.2} mm")
    }
}
fn title(k: Kind) -> &'static str {
    match k {
        Collision => tr!("joinery.collision"),
        Roundover => tr!("checks.round"),
        Cut => tr!("joinery.invalid_cut"),
        Overlap => tr!("checks.overlap"),
        Thin => tr!("checks.thin"),
        Missing => tr!("outliner.no_material_assigned"),
        Grain => tr!("checks.grain"),
        Assembly => tr!("checks.order"),
    }
}
fn status(f: &Finding) -> &'static str {
    if f.resolved {
        tr!("checks.done")
    } else if f.deferred {
        tr!("checks.aside")
    } else {
        match f.kind.severity() {
            0 => tr!("checks.error"),
            1 => tr!("checks.warning"),
            2 => tr!("checks.note"),
            _ => tr!("checks.manual"),
        }
    }
}
const WARNING: Color32 = Color32::from_rgb(206, 133, 32);

fn tint(f: &Finding, p: Palette) -> Color32 {
    if f.resolved {
        p.green
    } else if f.deferred {
        p.muted
    } else {
        match f.kind.severity() {
            0 => p.accent,
            1 => WARNING,
            2 => Color32::from_rgb(79, 124, 173),
            _ => p.muted,
        }
    }
}
fn names(f: &Finding, m: &Model) -> String {
    if f.kind == Assembly {
        return tr!("app.model").to_string();
    }
    let ids = if f.kind == Collision && f.parts.len() >= 3 {
        &f.parts[2..]
    } else {
        &f.parts[..]
    };
    ids.iter()
        .filter_map(|id| m.objects.get(id))
        .map(|o| o.name.clone())
        .collect::<Vec<_>>()
        .join(" · ")
}
fn explanation(f: &Finding) -> String {
    if f.resolved && !f.kind.manual() {
        return tr!("checks.done").to_owned();
    }
    match f.kind {
        Collision => tr!("checks.clash_text", amount = mm(f.measure)),
        Roundover => tr!(
            "checks.round_text",
            radius = mm(f.measure),
            thickness = mm(f.size)
        ),
        Overlap => tr!("checks.overlap_text", amount = mm(f.measure)),
        Thin => tr!("checks.thin_text", stock = mm(f.measure), need = mm(f.size)),
        Missing => tr!("checks.missing_text").into(),
        Grain => tr!("checks.grain_text", width = mm(f.measure)),
        Assembly => tr!("checks.order_text").into(),
        Cut => f.detail.clone(),
    }
}
fn full_button(ui: &mut egui::Ui, label: &str, primary: bool) -> bool {
    let colors = Palette::for_ui(ui);
    let button = if primary {
        egui::Button::new(RichText::new(label).color(colors.surface)).fill(colors.ink)
    } else {
        egui::Button::new(label)
    };
    ui.add_sized([ui.available_width(), 32.], button).clicked()
}
// Render and pick one immutable layout. Offsets belong to the same
// evaluated geometry as the boards, including proposed machining.
struct Exploded {
    layout: exploded_view::Layout,
    after: bool,
}

impl Exploded {
    fn new(source: &Model, after: bool) -> Option<Self> {
        let evaluated;
        let model = if source.connections.is_empty() && source.routes.is_empty() {
            source
        } else {
            evaluated = source.evaluate_joinery();
            &evaluated.model
        };
        Some(Self {
            layout: exploded_view::Layout::new(model)?,
            after,
        })
    }

    fn anchor(&self, f: &Finding, amount: f64) -> Option<DVec3> {
        // A tenon collision is located in the receiving leg.
        let id = if f.kind == Collision {
            f.parts.last()?
        } else {
            f.parts.first()?
        };
        Some(f.anchor + *self.layout.offsets.get(id)? * amount)
    }
}

impl State {
    pub(super) fn exploded_model(&self) -> Option<&std::sync::Arc<Model>> {
        self.exploded.as_ref().map(|v| &v.layout.model)
    }

    pub(super) fn explosion_frame(
        &mut self,
        display: &benchup_core::DisplaySettings,
        scene: &mut renderer::SceneCache,
    ) -> Option<std::sync::Arc<Model>> {
        Some(
            self.exploded
                .as_mut()?
                .layout
                .render(self.separation, display, scene),
        )
    }

    pub(super) fn orbit_selection(&self) -> Option<&BTreeSet<u64>> {
        (!self.focused_parts.is_empty()).then_some(&self.focused_parts)
    }

    pub(super) fn inspection_model(&self) -> Option<&Model> {
        match self.options.mode {
            Mode::Isolate => self.isolated.as_ref(),
            Mode::Exploded => self.exploded_model().map(|model| model.as_ref()),
            Mode::Model => None,
        }
    }

    pub(super) fn reset_project(&mut self) {
        let options = std::mem::take(&mut self.options);
        *self = Self {
            options,
            ..Self::default()
        };
    }
    fn current(&self) -> Option<&Finding> {
        self.report.findings.get(self.selected)
    }
    fn update_report(&mut self, report: Report) {
        self.alerts = [0; 2];
        for f in report.findings.iter().filter(|f| f.pending()) {
            if let Some(count) = self.alerts.get_mut(f.kind.severity()) {
                *count += 1;
            }
        }
        self.hovered_marker = None;
        self.hovered_row = None;
        self.focused_parts.clear();
        self.leaders = Default::default();
        self.exploded = None;
        self.report = report;
        self.refresh_outlines();
    }

    // A part can have several findings, while a row or pin names exactly one.
    fn linked(&self, index: usize, f: &Finding) -> bool {
        if let Some(i) = self.hovered_row.or(self.hovered_marker) {
            return i == index;
        }
        self.hovered_part.is_some_and(|id| f.parts.contains(&id))
    }

    pub(super) fn hover_parts(&self) -> BTreeSet<u64> {
        if let Some(i) = self.hovered_row.or(self.hovered_marker)
            && let Some(f) = self.report.findings.get(i)
        {
            return f.parts.iter().copied().collect();
        }
        self.hovered_part.into_iter().collect()
    }

    fn showing_after(&self) -> bool {
        self.preview.is_some() && !self.options.before
    }

    fn refresh_outlines(&mut self) {
        self.hovered_part = None;
        // The proposed correction hides only its own finding. A board shared
        // by another open finding still needs a selectable outline.
        let corrected = self.showing_after().then_some(self.selected);
        self.review_parts = self
            .report
            .findings
            .iter()
            .enumerate()
            .filter(|(i, f)| Some(*i) != corrected && !f.resolved && !f.deferred)
            .flat_map(|(_, f)| f.parts.iter().copied())
            .collect();
    }

    pub(super) fn focused_parts(&self, rendering_preview: bool) -> Option<&BTreeSet<u64>> {
        // In Model the proposed document moves out of State while rendering.
        // In Isolate it stays here and the preview slot holds a subset instead.
        let after = self.showing_after() || (rendering_preview && self.options.mode == Mode::Model);
        (!after).then_some(&self.focused_parts)
    }

    fn select_part(&mut self, part: u64) {
        let matches = |f: &Finding| !f.resolved && !f.deferred && f.parts.contains(&part);
        let findings = &self.report.findings;
        // Clicking a different member of the same joint keeps its finding open.
        // Only a repeat click on the same board cycles to another finding.
        let start = if findings.get(self.selected).is_some_and(matches) {
            self.selected
                + usize::from(self.focused_parts.len() == 1 && self.focused_parts.contains(&part))
        } else {
            0
        };
        if let Some(index) = (start..findings.len())
            .chain(0..start)
            .find(|&i| matches(&findings[i]))
        {
            self.options.query.clear();
            if index != self.selected {
                self.select(index);
            }
            self.focused_parts.clear();
            self.focused_parts.insert(part);
        }
    }

    fn count(&self) -> usize {
        self.report.findings.iter().filter(|f| f.pending()).count()
    }
    fn totals(&self) -> String {
        let f = &self.report.findings;
        format!(
            "{} {} · {} {} · {} {}",
            f.iter().filter(|v| v.resolved && !v.kind.manual()).count(),
            tr!("checks.done"),
            self.count(),
            tr!("checks.open"),
            f.iter().filter(|v| v.deferred).count(),
            tr!("checks.aside")
        )
    }
    fn scope(&self) -> String {
        format!(
            "{} {} · {} {} · {} {}",
            self.report.boards.len(),
            tr!("cutting_view.parts"),
            self.report.joints,
            tr!("sidebar.joints"),
            self.report.profiles,
            if self.report.profiles == 1 {
                tr!("checks.profile")
            } else {
                tr!("sidebar.profiles")
            }
        )
    }
    fn choice(&self, f: &Finding) -> usize {
        if f.resolved {
            return 0;
        }
        self.options
            .alternative
            .get(&f.kind)
            .copied()
            .filter(|&i| i < f.fixes.len())
            .unwrap_or(0)
    }
    fn description(&self, f: &Finding) -> String {
        if f.resolved
            && let Some(fix) = f.fixes.first()
        {
            return self.caption(fix);
        }
        explanation(f)
    }
    fn caption(&self, fix: &Fix) -> String {
        match fix {
            Fix::Mitre(_) => tr!("checks.mitre").into(),
            Fix::Shorten(v) => tr!("checks.shorten", length = mm(v[0])),
            Fix::Radius(v) => tr!("checks.radius", radius = mm(*v)),
            Fix::RemoveProfile => tr!("checks.remove").into(),
            Fix::Trim { .. } => tr!("checks.trim").into(),
            Fix::Join(_) => tr!("checks.join").into(),
            Fix::Stock(id) => {
                let s = &self.catalog[id];
                format!("{} · {}", s.name, mm(s.dimensions[0] as f64 / 10000.))
            }
        }
    }
    fn cancel(&mut self) {
        if self.preview.take().is_some() {
            // Another proposal can replace the previous one without a
            // Before frame in between (e.g. changing the radio choice).
            self.exploded = None;
            self.refresh_outlines();
        }
        self.isolated = None;
        self.error = None;
    }
    fn select(&mut self, index: usize) {
        self.selected = index;
        self.cancel();
        self.focused_parts.clear();
        if let Some(f) = self.report.findings.get(index)
            && !f.resolved
            && !f.deferred
        {
            self.focused_parts.extend(&f.parts);
        }
        if self.options.mode == Mode::Isolate {
            self.fit = true
        }
    }
    fn progress(&self) -> usize {
        self.report
            .findings
            .iter()
            .position(Finding::pending)
            .or_else(|| {
                self.report
                    .findings
                    .iter()
                    .position(|v| v.kind.manual() && !v.resolved)
            })
            .unwrap_or(0)
    }
    fn summary(&self) -> &'static str {
        if self.report.boards.is_empty() {
            tr!("checks.empty")
        } else if self.report.partial {
            tr!("checks.partial")
        } else if self.count() > 0 {
            tr!("checks.open")
        } else if self.report.findings.iter().any(|f| f.deferred) {
            tr!("checks.aside")
        } else {
            tr!("checks.passed")
        }
    }
}
impl BenchUpApp {
    pub(super) fn checking_design(&self) -> bool {
        self.main_section == MainSection::Design && self.checks.options.active
    }
    pub(super) fn open_design_checks(&mut self) {
        self.close_constraint_sheet();
        self.set_tool(Tool::Select);
        self.inspector = true;
        self.checks.orbit_pivot = None;
        self.checks.options.active = true;
    }
    pub(super) fn exit_check_preview(&mut self) {
        if self.checks.options.mode == Mode::Exploded {
            self.checks.options.mode = Mode::Model;
            self.checks.fit = false;
        } else if self.checks.preview.is_some() || self.checks.options.mode != Mode::Model {
            self.checks.cancel();
            self.checks.options.mode = Mode::Model;
            self.checks.fit = true;
        } else {
            self.checks.options.active = false
        }
    }
    pub(super) fn design_tabs(&mut self, ui: &egui::Ui, inset: Rect) -> Rect {
        let active = self.checking_design();
        if !active {
            self.scan_design(ui.ctx());
        }
        let [errors, warnings] = self.checks.alerts;
        egui::Area::new(egui::Id::unique("design/viewport-tabs"))
            .order(egui::Order::Foreground)
            .fixed_pos(inset.min)
            .movable(false)
            .constrain(false)
            .enabled(ui.is_enabled())
            .show(ui.ctx(), |ui| {
                ui.set_max_width(inset.width());
                ui.set_clip_rect(inset.intersect(ui.clip_rect()));
                let colors = crate::theme::ControlPalette::for_ui(ui);
                super::viewports::quick_views::view_strip(ui, |ui| {
                    for (checks, icon, name) in [
                        (false, "checks_parts", tr!("cutting_view.parts")),
                        (true, "checks", tr!("joinery.checks")),
                    ] {
                        let selected = checks == active;
                        let mut text = RichText::new(name);
                        if selected {
                            text = text.color(colors.surface);
                        }
                        let ink = if selected { colors.surface } else { colors.muted };
                        let mut contents = egui::Atoms::new((icons::button_icon(icon, ink), text));
                        if checks {
                            for (count, kind, color) in [
                                (errors, "error", Palette::for_ui(ui).accent),
                                (warnings, "warning", WARNING),
                            ] {
                                if count > 0 {
                                    contents.push_right(egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
                                        icons::line_icon(ui.painter(), args.rect.center(), kind, color);
                                    }));
                                }
                            }
                        }
                        let button = egui::Button::new(contents).gap(6.);
                        let button = if selected { button.fill(colors.ink) } else { button };
                        let mut response = ui.add(button.selected(selected));
                        if checks {
                            let summary = format!("{} {errors} · {} {warnings}",
                                tr!("checks.errors"), tr!("checks.warnings"));
                            response = response.accessible_name(format!("{name} · {summary}"))
                                .on_hover_text(summary);
                        }
                        if response.clicked() && !selected {
                            if checks {
                                self.open_design_checks();
                            } else {
                                self.checks.cancel();
                                self.checks.options.active = false;
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                });
            })
            .response
            .rect
    }
    fn scan_design(&mut self, ctx: &egui::Context) {
        let key = (
            self.document_revision(ctx),
            self.doc.history.position(),
            self.doc.project_id,
            benchup_core::i18n::current_language(),
        );
        if self.checks.revision == Some(key)
            && self.checks.decisions == self.doc.model.design_reviews
        {
            return;
        }
        let catalog = self.available_stock_materials();
        // The viewport will need the same cuts on the first frame. Editing
        // stock may suspend joints, so only share a complete assembly here.
        let model = &self.doc.model;
        let evaluation = if model.edit_context.is_none()
            && self.modeling.is_none()
            && self.history_preview.is_none()
            && (!model.routes.is_empty() || !model.connections.is_empty())
        {
            self.joinery_geometry.update(model);
            self.joinery_geometry.result.as_ref()
        } else {
            None
        };
        let c = &mut self.checks;
        let last = c.current().map(|f| f.key.clone());
        c.catalog = catalog;
        c.decisions = self.doc.model.design_reviews.clone();
        c.update_report(validation::scan_with_evaluation(model, &c.catalog, evaluation));
        c.cancel();
        let next = if c.advance || c.revision.is_none() {
            c.progress()
        } else {
            c.report
                .findings
                .iter()
                .position(|f| Some(&f.key) == last.as_ref())
                .unwrap_or_else(|| c.progress())
        };
        c.select(next);
        // An automatically opened card does not imply a viewport pick.
        c.focused_parts.clear();
        if c.advance && c.count() == 0 {
            c.report_open = true;
        }
        c.advance = false;
        c.revision = Some(key);
    }
    fn insert_bench(&mut self, ctx: &egui::Context) {
        if self.doc.model != Model::default() {
            return;
        }
        match validation::hall_bench() {
            Ok(m) => {
                let before = std::mem::replace(&mut self.doc.model, m);
                if self.commit_changed_edit(tr!("checks.insert"), before, ctx) {
                    if self.project.path.is_none()
                        && self.doc.name == tr!("core.document.untitled_model")
                    {
                        self.doc.name = tr!("checks.bench").into();
                    }
                    self.checks.options.query.clear();
                    self.checks.options.mode = Mode::Model;
                    self.checks.revision = None;
                    self.checks.fit = true;
                    self.doc.camera.projection = benchup_core::Projection::Parallel;
                    self.doc.camera.pitch = 0.39;
                    self.doc.camera.yaw = -1.04;
                    self.scan_design(ctx);
                }
            }
            Err(err) => self.checks.error = Some(err),
        }
    }
    pub(super) fn design_checks(&mut self, ui: &mut egui::Ui) {
        self.scan_design(ui.ctx());
        self.checks.hovered_row = None;
        let mut layout = std::mem::take(&mut self.checks_sidebar);
        let mut widths = [self.left_inspector_width, self.inspector_width];
        layout.show_stage_sidebars(ui, &mut widths, 325., self);
        self.checks_sidebar = layout;
        [self.left_inspector_width, self.inspector_width] = widths;
        self.scan_design(ui.ctx());
        self.viewport_panel(ui);
        if self.checks.report_open {
            self.check_report(ui.ctx());
        }
    }
    fn decide(&mut self, ctx: &egui::Context, f: &Finding) {
        let before = self.doc.model.clone();
        if f.deferred || f.resolved {
            self.doc.model.design_reviews.remove(&f.key);
        } else {
            f.record(&mut self.doc.model, f.kind.manual());
        }
        if self.commit_changed_edit(tr!("checks.project"), before, ctx) {
            self.checks.advance = !f.kind.manual() && !f.deferred;
            self.checks.revision = None;
            self.scan_design(ctx);
            if let Some(i) = self
                .checks
                .report
                .findings
                .iter()
                .position(|v| v.key == f.key)
                && (f.kind.manual() || f.deferred)
            {
                self.checks.select(i);
            }
        }
    }
    fn preview_check(&mut self, f: &Finding) {
        let c = &mut self.checks;
        c.cancel();
        match f.preview(&self.doc.model, c.choice(f), &c.catalog) {
            Ok(model) => {
                c.preview = Some(model);
                c.options.before = false;
                c.refresh_outlines();
            }
            Err(e) => c.error = Some(e),
        }
    }
    fn apply_check(&mut self, ctx: &egui::Context) {
        if let Some(after) = self.checks.preview.take() {
            let before = std::mem::replace(&mut self.doc.model, after);
            if self.commit_changed_edit(tr!("checks.apply"), before, ctx) {
                self.checks.advance = true;
                self.checks.options.mode = Mode::Model;
                self.checks.options.query.clear();
                self.scan_design(ctx);
            }
        }
    }
}

impl SectionContents<Section> for BenchUpApp {
    fn has_footer(&self, side: InspectorSide) -> bool {
        side == InspectorSide::Left
    }

    fn section_footer(&mut self, ui: &mut egui::Ui, _side: InspectorSide) {
        let colors = Palette::for_ui(ui);
        ui.label(
            RichText::new(tr!("checks.project").to_uppercase())
                .size(11.)
                .strong()
                .color(colors.muted),
        );
        self.section_contents(ui, Section::Project, false);
    }

    fn sidebar_list(&self, section: Section) -> Option<sidebar::SidebarList<Self>> {
        (section == Section::Findings).then(|| {
            sidebar::SidebarList::new(section, self.checks.alerts.iter().sum::<usize>(), |app: &mut Self| {
                sidebar::ListSearch::new(
                    "checks/search",
                    tr!("checks.find"),
                    &mut app.checks.options.query,
                )
            })
        })
    }

    fn context_title(&self, section: Section) -> Option<String> {
        let f = self.checks.current()?;
        match section {
            Section::Drawing if f.kind == Collision => Some(tr!("checks.top_section").into()),
            Section::Suggestion if f.kind.manual() => Some(tr!("checks.manual").into()),
            _ => None,
        }
    }
    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, _fill: bool) {
        let colors = Palette::for_ui(ui);
        ui.spacing_mut().item_spacing.y = 6.;
        match section {
            Section::Findings => {
                if self.checks.report.boards.is_empty() {
                    ui.text_weak(tr!("checks.empty"));
                    return;
                }
                if self.checks.count() == 0 || self.checks.report.partial {
                    ui.label(RichText::new(self.checks.summary()).strong());
                }
                self.finding_rows(ui, false);
            }
            Section::Review => self.finding_rows(ui, true),
            Section::Project => {
                let c = &mut self.checks;
                let total = c
                    .report
                    .findings
                    .iter()
                    .filter(|f| !f.kind.manual())
                    .count();
                let done = c
                    .report
                    .findings
                    .iter()
                    .filter(|f| !f.kind.manual() && f.resolved)
                    .count();
                ui.label(c.totals());
                ui.add(
                    egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                        .desired_height(5.)
                        .fill(colors.green),
                );
                ui.text_weak(c.scope());
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
                    if ui
                        .add_sized([width, 32.], egui::Button::new(tr!("checks.check")))
                        .clicked()
                    {
                        c.revision = None;
                        c.report_open = true;
                    }
                    if ui
                        .add_sized([width, 32.], egui::Button::new(tr!("checks.view")))
                        .clicked()
                    {
                        c.report_open = true;
                    }
                });
            }
            _ => {
                let Some(f) = self.checks.current().cloned() else {
                    return;
                };
                match section {
                    Section::Detail => {
                        ui.label(RichText::new(title(f.kind)).size(18.).strong());
                        ui.text_weak(names(&f, &self.doc.model));
                        ui.label(self.checks.description(&f));
                    }
                    Section::Drawing => {
                        let compare =
                            !f.fixes.is_empty() && (f.resolved || self.checks.preview.is_some());
                        if !f.resolved || compare {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(
                                    ui.available_width(),
                                    (ui.available_width() * 0.58).clamp(115., 200.),
                                ),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(rect, 7, colors.canvas);
                            let after = compare && (f.resolved || !self.checks.options.before);
                            let fix = after.then(|| &f.fixes[self.checks.choice(&f)]);
                            diagram::paint(ui, rect.shrink(6.), &f, fix, &self.checks);
                        }
                        if compare {
                            self.check_measures(ui, &f);
                        }
                    }
                    Section::Suggestion => self.suggest(ui, &f),
                    Section::Parts => {
                        let mut t = InspectorTable::new(
                            ui.available_width(),
                            [Column::flex(1.), Column::flex(1.)],
                        )
                        .row_height(32.);
                        for id in &f.parts {
                            let [z, y, x] = self.checks.report.boards[id].dimensions;
                            t.row(ui, *id, |i, ui| {
                                if i == 0 {
                                    if ui.link(&self.doc.model.objects[id].name).clicked() {
                                        self.checks.options.active = false;
                                        if self.prepare_outliner_selection(*id, ui.ctx()) {
                                            self.selected = BTreeSet::from([*id]);
                                        }
                                    }
                                } else {
                                    let size = [x, y, z]
                                        .map(|v| mm(v).trim_end_matches(" mm").to_owned())
                                        .join(" × ");
                                    ui.label(
                                        RichText::new(format!("{size} mm"))
                                            .size(11.5)
                                            .color(colors.muted),
                                    );
                                }
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
impl BenchUpApp {
    fn finding_rows(&mut self, ui: &mut egui::Ui, manual: bool) {
        let c = &mut self.checks;
        let palette = Palette::for_ui(ui);
        let query = c.options.query.trim().to_lowercase();
        let mut pick = None;
        let mut hovered = None;
        let mut any = false;
        for (group, label, key) in [
            (0, tr!("checks.errors"), "checks/errors"),
            (1, tr!("checks.warnings"), "checks/warnings"),
            (2, tr!("quote.notes"), "checks/notes"),
            (4, tr!("checks.aside"), "checks/deferred"),
            (5, tr!("checks.done"), "checks/resolved"),
            (3, tr!("checks.manual"), "checks/reviews"),
        ] {
            if (group == 3) != manual {
                continue;
            }
            let matches: Vec<_> = c
                .report
                .findings
                .iter()
                .enumerate()
                .filter(|(_, f)| {
                    let section = if f.kind.manual() {
                        3
                    } else if f.resolved {
                        5
                    } else if f.deferred {
                        4
                    } else {
                        f.kind.severity()
                    };
                    group == section
                        && (query.is_empty()
                            || title(f.kind).to_lowercase().contains(&query)
                            || f.parts.iter().any(|k| {
                                self.doc.model.objects[k]
                                    .name
                                    .to_lowercase()
                                    .contains(&query)
                            }))
                })
                .collect();
            if matches.is_empty() {
                continue;
            }
            any = true;
            let mut rows = |ui: &mut egui::Ui| {
                for &(idx, f) in &matches {
                    let active = idx == c.selected;
                    let (rect, res) = ui
                        .allocate_exact_size(egui::vec2(ui.available_width(), 46.), Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let res = res
                        .accessible_name(title(f.kind))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let p = ui.painter().with_clip_rect(rect);
                    let color = tint(f, palette);
                    // A touch release can leave the interaction target alive for
                    // a frame. Only a pointer still on screen should preview a row.
                    let pointing = res.hover_pos().is_some();
                    if pointing {
                        hovered = Some(idx);
                    }
                    let linked = pointing || c.linked(idx, f);
                    if active || linked {
                        p.rect_filled(
                            rect,
                            7,
                            if active {
                                color.linear_multiply(0.14)
                            } else {
                                palette.hovered
                            },
                        );
                    }
                    if linked {
                        p.rect_stroke(rect, 7, Stroke::new(1.5, color), egui::StrokeKind::Inside);
                    }
                    let at = rect.left_center() + egui::vec2(15., 0.);
                    if manual {
                        p.rect_stroke(
                            Rect::from_center_size(at, Vec2::splat(13.)),
                            2,
                            Stroke::new(1., color),
                            egui::StrokeKind::Inside,
                        );
                        if f.resolved {
                            p.text(
                                at,
                                Align2::CENTER_CENTER,
                                "✓",
                                FontId::proportional(13.),
                                color,
                            );
                        }
                    } else {
                        p.circle_filled(at, 10., color);
                        p.text(
                            at,
                            Align2::CENTER_CENTER,
                            if f.resolved {
                                "✓".to_string()
                            } else {
                                (idx + 1).to_string()
                            },
                            FontId::proportional(12.),
                            Color32::WHITE,
                        );
                    }
                    p.text(
                        at + egui::vec2(18., -8.),
                        Align2::LEFT_CENTER,
                        title(f.kind),
                        FontId::proportional(13.),
                        palette.ink,
                    );
                    p.text(
                        at + egui::vec2(18., 9.),
                        Align2::LEFT_CENTER,
                        names(f, &self.doc.model),
                        FontId::proportional(11.5),
                        palette.muted,
                    );
                    if res.clicked() {
                        pick = Some(idx);
                    }
                }
            };
            if manual {
                rows(ui);
            } else {
                sidebar::inspector_section(
                    ui,
                    &format!("{label}  {}", matches.len()),
                    key,
                    true,
                    rows,
                );
            }
        }
        if hovered.is_some() {
            c.hovered_row = hovered;
        }
        if !any && !manual && !query.is_empty() {
            ui.text_weak(tr!("checks.no_match"));
        }
        if let Some(i) = pick {
            c.select(i);
        }
    }
    fn suggest(&mut self, ui: &mut egui::Ui, f: &Finding) {
        if f.kind.manual() {
            let mut checked = f.resolved;
            if ui
                .checkbox(
                    &mut checked,
                    if f.kind == Grain {
                        tr!("checks.confirm_grain")
                    } else {
                        tr!("checks.confirm_order")
                    },
                )
                .changed()
            {
                self.decide(ui.ctx(), f);
            }
            if full_button(ui, tr!("checks.next"), true) {
                if let Some(i) = self
                    .checks
                    .report
                    .findings
                    .iter()
                    .enumerate()
                    .position(|(i, a)| i != self.checks.selected && a.kind.manual() && !a.resolved)
                {
                    self.checks.select(i)
                } else {
                    self.checks.report_open = true;
                }
            }
        } else if f.resolved {
            if self.doc.history.can_revert_check(&f.key) {
                if full_button(ui, tr!("checks.revert"), false) {
                    self.undo(ui.ctx(), false);
                    self.checks.revision = None;
                }
            } else {
                ui.text_weak(tr!("checks.earlier"));
            }
        } else if f.deferred {
            if full_button(ui, tr!("checks.reopen"), true) {
                self.decide(ui.ctx(), f);
            }
        } else {
            let choice = self.checks.choice(f);
            let preview = self.checks.preview.is_some();
            for (i, fix) in f.fixes.iter().enumerate() {
                let p = Palette::for_ui(ui);
                let border = if choice == i { p.ink } else { p.border };
                let response = egui::Frame::new()
                    .stroke(Stroke::new(1., border))
                    .corner_radius(8)
                    .inner_margin(7)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let res = ui.radio(choice == i, self.checks.caption(fix));
                        if matches!(fix, Fix::Mitre(_)) {
                            ui.label(
                                RichText::new(tr!("checks.keep", length = mm(f.size)))
                                    .size(11.5)
                                    .color(p.muted),
                            );
                        }
                        res
                    });
                if response.inner.clicked()
                    || ui
                        .interact(
                            response.response.rect,
                            ui.make_persistent_id(("choice", i)),
                            Sense::click(),
                        )
                        .clicked()
                {
                    self.checks.options.alternative.insert(f.kind, i);
                    self.checks.error = None;
                    if preview {
                        self.preview_check(f)
                    }
                }
            }
            if let Some(message) = &self.checks.error {
                ui.colored_label(error_text(ui, ACCENT), message);
            }
            if preview {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                    let p = Palette::for_ui(ui);
                    if ui
                        .add_sized(
                            [width, 32.],
                            egui::Button::new(RichText::new(tr!("checks.apply")).color(p.surface))
                                .fill(p.ink),
                        )
                        .clicked()
                    {
                        self.apply_check(ui.ctx());
                    }
                    if ui
                        .add_sized([width, 32.], egui::Button::new(tr!("common.cancel")))
                        .clicked()
                    {
                        if self.checks.options.mode == Mode::Exploded {
                            self.checks.cancel();
                        } else {
                            self.exit_check_preview();
                        }
                    }
                });
            } else {
                if f.fixes.is_empty() {
                    ui.text_weak(tr!("checks.unavailable"));
                } else if full_button(ui, tr!("checks.preview"), true) {
                    self.preview_check(f);
                }
                if f.kind.severity() > 0 && full_button(ui, tr!("checks.defer"), false) {
                    self.decide(ui.ctx(), f);
                }
            }
        }
    }
    fn check_measures(&self, ui: &mut egui::Ui, f: &Finding) {
        let mut t = InspectorTable::new(
            ui.available_width(),
            [Column::flex(1.2), Column::flex(1.), Column::flex(1.)],
        )
        .row_height(30.);
        t.header(
            ui,
            [
                tr!("tools.tape_measure"),
                tr!("checks.before"),
                tr!("checks.after"),
            ],
        );
        let mut row = |name: &str, before: String, after: String| {
            t.row(ui, name, |i, ui| {
                ui.label([name, &before, &after][i]);
            })
        };
        let fix = &f.fixes[self.checks.choice(f)];
        match fix {
            Fix::Mitre(_) | Fix::Shorten(_) => {
                row(
                    tr!("app.length"),
                    mm(f.size),
                    mm(if let Fix::Shorten(v) = fix {
                        v[0]
                    } else {
                        f.size
                    }),
                );
                row(
                    tr!("checks.tip"),
                    tr!("joinery.square").into(),
                    if matches!(fix, Fix::Mitre(_)) {
                        format!("45° {}", tr!("joinery.mitred"))
                    } else {
                        tr!("joinery.square").into()
                    },
                );
                row(tr!("checks.depth"), mm(f.measure), mm(0.));
            }
            Fix::Radius(_) | Fix::RemoveProfile => {
                row(
                    tr!("app.radius"),
                    mm(f.measure),
                    mm(if let Fix::Radius(v) = fix { *v } else { 0. }),
                );
            }
            Fix::Trim { .. } | Fix::Join(_) => {
                row(
                    tr!("app.length"),
                    mm(f.size),
                    mm(if matches!(fix, Fix::Trim { .. }) {
                        f.size - f.measure
                    } else {
                        f.size
                    }),
                );
                row(tr!("checks.depth"), mm(f.measure), mm(0.));
            }
            Fix::Stock(id) => {
                row(
                    tr!("stock_settings.thickness"),
                    if f.kind == Thin {
                        mm(f.measure)
                    } else {
                        "—".into()
                    },
                    mm(self.checks.catalog[id].dimensions[0] as f64 / 10000.),
                );
            }
        }
    }
    fn report_text(&self) -> String {
        let c = &self.checks;
        let mut text = format!(
            "{} · {}\n{}\n{}\n{}\n{}\n",
            tr!("checks.project"),
            self.doc.name,
            c.scope(),
            c.summary(),
            c.totals(),
            tr!("checks.coverage")
        );
        for f in &c.report.findings {
            text.push_str(&format!(
                "\n{} · {} — {}\n{}\n",
                title(f.kind),
                names(f, &self.doc.model),
                status(f),
                c.description(f)
            ));
        }
        text
    }
    fn check_report(&mut self, ctx: &egui::Context) {
        let c = &mut self.checks;
        let mut selected = None;
        let mut save = false;
        let response = Modal::new("checks/report", 500.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.heading(format!("{} · {}", tr!("checks.project"), self.doc.name));
                ui.text_weak(c.scope());
            });
            modal.body(|ui| {
                let p = Palette::for_ui(ui);
                egui::Frame::new()
                    .inner_margin(10)
                    .corner_radius(8)
                    .fill(p.hovered)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(c.summary()).strong());
                        ui.text_weak(c.totals());
                    });
                sidebar::inspector_section(ui, tr!("checks.ran"), "checks/coverage", false, |ui| {
                    ui.label(tr!("checks.coverage"));
                    for (name, n) in [
                        (tr!("sidebar.joints"), c.report.joints),
                        (tr!("sidebar.profiles"), c.report.profiles),
                        (tr!("sidebar.materials"), c.report.boards.len()),
                    ] {
                        ui.label(format!(
                            "{} · {}",
                            name,
                            if n == 0 {
                                tr!("checks.na").to_string()
                            } else {
                                n.to_string()
                            }
                        ));
                    }
                });
                for (idx, f) in c.report.findings.iter().enumerate() {
                    let row = ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() * 0.62).max(60.));
                            ui.label(title(f.kind));
                            ui.text_weak(names(f, &self.doc.model));
                        });
                        if ui
                            .button(RichText::new(status(f)).color(tint(f, p)))
                            .clicked()
                        {
                            selected = Some(idx);
                        }
                    });
                    if row.response.interact(Sense::click()).clicked() {
                        selected = Some(idx)
                    }
                    ui.separator();
                }
            });
            modal.footer(|ui| {
                if ui.button(tr!("common.close")).clicked() {
                    c.report_open = false;
                }
                if primary_button(ui, tr!("checks.continue"), !c.report.findings.is_empty())
                    .clicked()
                {
                    selected = Some(c.progress());
                }
                if ui.button(tr!("checks.save")).clicked() {
                    save = true;
                }
            });
        });
        if let Some(i) = selected {
            c.select(i);
            c.options.mode = Mode::Model;
            c.options.query.clear();
            c.report_open = false;
        }
        if response.should_close() {
            c.report_open = false;
        }
        if save {
            self.project.pending = Some(crate::project_files::export_report(
                ctx,
                &format!("{} - {}", self.doc.name, tr!("checks.project")),
                self.report_text().into_bytes(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn design_checks_share_full_assembly_cuts_but_skip_scoped_edit_geometry() {
        let ctx = egui::Context::default();
        let model = validation::hall_bench().unwrap();
        let board = model.connections.values().next().unwrap().members[0];
        for context in [None, Some(board)] {
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.doc.model = model.clone();
            app.doc.model.edit_context = context;
            app.scan_design(&ctx);
            assert_eq!(app.joinery_geometry.result.is_some(), context.is_none());
            let expected = validation::scan(&app.doc.model, &app.checks.catalog);
            let findings = |report: &Report| report.findings.iter()
                .map(|f| (f.key.clone(), f.detail.clone(), f.measure))
                .collect::<Vec<_>>();
            assert_eq!(findings(&app.checks.report), findings(&expected));
        }
    }

    #[test]
    fn design_checks_orbit_uses_parts_pivot_and_mouse_settings_after_pan() {
        use crate::test_ui::ContextExt as _;
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.open_design_checks();
        app.insert_bench(&ctx);
        let frame = |app: &mut BenchUpApp, events| {
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 750.))),
                    events,
                    ..Default::default()
                },
                |ui| app.check_canvas(ui),
            );
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        app.doc.camera.pan(DVec2::new(80., 110.), 750.);
        app.general_settings.orbit_speed = 1.3;
        app.general_settings.invert_orbit = true;
        app.checks.options.active = false;
        let pivot = app.orbit_center();
        assert!(pivot.distance(app.doc.camera.target) > 0.01);
        app.checks.options.active = true;
        app.checks.options.orbit = true;
        let mut expected = app.doc.camera.clone();
        let start = app.viewport.center();
        let delta = Vec2::new(35., 18.);
        expected.orbit_around(dv(delta) * app.general_settings.mouse_orbit_speed(), pivot);
        frame(
            &mut app,
            vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(&mut app, vec![egui::Event::PointerMoved(start + delta)]);
        assert_eq!(app.doc.camera, expected);
        assert_eq!(app.checks.orbit_pivot, Some(pivot));
    }

    #[test]
    fn design_checks_exploded_markers_follow_boards_and_restore_mode() {
        let source = validation::hall_bench().unwrap();
        let report = validation::scan(&source, &source.stock_materials);
        let pose = Exploded::new(&source, false).unwrap();
        for f in report.findings.iter().filter(|f| f.pending()) {
            let id = if f.kind == Collision {
                f.parts[2]
            } else {
                f.parts[0]
            };
            for amount in [0., 0.5, 1.] {
                let anchor = pose.anchor(f, amount).unwrap();
                assert_eq!(anchor, f.anchor + pose.layout.offsets[&id] * amount);
            }
            assert!(pose.layout.model.objects.contains_key(&id));
        }
        let prefs = Preferences {
            mode: Mode::Exploded,
            ..Default::default()
        };
        let json = serde_json::to_string(&prefs).unwrap();
        assert_eq!(
            serde_json::from_str::<Preferences>(&json).unwrap().mode,
            Mode::Exploded
        );
    }

    #[test]
    fn design_checks_new_projects_and_templates_start_in_parts() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.open_design_checks();
        app.new_model(&ctx);
        assert_eq!(app.main_section, MainSection::Design);
        assert!(!app.checks.options.active);
        app.open_design_checks();
        app.deferred_section = Some(MainSection::CutList);
        app.open_template(
            Document {
                model: validation::hall_bench().unwrap(),
                ..Default::default()
            },
            "Bench",
            &ctx,
        );
        assert_eq!(app.main_section, MainSection::Design);
        assert!(!app.checks.options.active);
    }

    #[test]
    fn design_checks_only_the_picked_joint_member_stays_focused() {
        let model = validation::hall_bench().unwrap();
        let mut c = State::default();
        c.update_report(validation::scan(&model, &model.stock_materials));
        assert!(c.focused_parts.is_empty());
        let index = c
            .report
            .findings
            .iter()
            .position(|f| f.kind == Collision)
            .unwrap();
        c.select(index);
        let parts = c.current().unwrap().parts.clone();
        assert_eq!(c.focused_parts.len(), parts.len());
        for part in parts {
            c.select_part(part);
            assert_eq!(c.selected, index);
            assert_eq!(c.focused_parts, BTreeSet::from([part]));
        }
        c.preview = Some(model);
        let rendering = c.preview.take();
        assert!(c.focused_parts(rendering.is_some()).is_none());
        c.preview = rendering;
        c.options.mode = Mode::Isolate;
        assert!(c.focused_parts(true).is_none());
        c.options.before = true;
        assert_eq!(c.focused_parts(true).unwrap().len(), 1);
    }

    #[test]
    fn design_checks_hover_outlines_and_badges_track_open_findings() {
        let mut model = validation::hall_bench().unwrap();
        let mut c = State::default();
        c.update_report(validation::scan(&model, &model.stock_materials));
        assert_eq!((c.alerts, c.count()), ([2, 2], 5));
        assert_eq!(c.review_parts.len(), 8);
        c.preview = Some(model.clone());
        c.refresh_outlines();
        assert_eq!(c.review_parts.len(), 5);
        c.cancel();
        assert_eq!(c.review_parts.len(), 8);
        let board = c
            .report
            .findings
            .iter()
            .find(|f| f.kind == Thin)
            .unwrap()
            .parts[0];
        c.select_part(board);
        assert_eq!(c.current().unwrap().kind, Thin);
        c.preview = Some(model.clone());
        c.refresh_outlines();
        assert!(c.review_parts.contains(&board));
        c.cancel();
        c.select_part(board);
        assert_eq!(c.current().unwrap().kind, Grain);
        c.current().unwrap().record(&mut model, true);
        c.report
            .findings
            .iter()
            .find(|f| f.kind == Thin)
            .unwrap()
            .record(&mut model, false);
        c.update_report(validation::scan(&model, &model.stock_materials));
        assert_eq!((c.alerts, c.count()), ([2, 1], 4));
        assert!(!c.review_parts.contains(&board));
        assert!(
            c.review_parts.contains(
                &c.report
                    .findings
                    .iter()
                    .find(|f| f.kind == Missing)
                    .unwrap()
                    .parts[0]
            )
        );
    }

    #[test]
    fn design_checks_old_section_view_reopens_in_model() {
        let p: Preferences =
            serde_json::from_str(r#"{"active":true,"mode":"Section","orbit":true}"#).unwrap();
        assert!(p.active && p.orbit);
        assert_eq!(p.mode, Mode::Model);
    }
}
