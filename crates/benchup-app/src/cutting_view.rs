//! In-app cutting plan preview. Marks, sheets and quantities come from CuttingPlan::view,
//! so the preview and the PDF draw the same layout.
use super::workshop_controls::{report_card, section_title};
use super::{currency, stock_settings};
use crate::cutting_layout::{self, Settings as LayoutSettings};
use crate::cutting_plan::{
    self, CutRow, CutView, Grain, MaterialSection, metric_length, piece_mark,
};
use crate::inspector_table::{Column, InspectorTable};
use crate::natural_text::TextUi as _;
use crate::theme::{TextWeight as _, section_label, text_size};
use benchup_core::{Model, tr};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Vec2};
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError},
    },
};

type Key = (u64, BTreeSet<u64>, LayoutSettings);
type CutResult = Result<CutView, String>;

#[derive(Default)]
pub(crate) struct Cache {
    current: Option<(Key, CutResult)>,
    pending: Option<(Key, Receiver<CutResult>)>,
}

impl Cache {
    /// Packing runs off the UI thread. The last finished layout stays on screen
    /// until a newer one arrives. Prices stay outside the cache, so catalog edits
    /// update without repacking.
    pub(crate) fn view(
        &mut self,
        ctx: &egui::Context,
        revision: u64,
        model: &Arc<Model>,
        selected: &BTreeSet<u64>,
        settings: LayoutSettings,
    ) -> Option<&CutResult> {
        let wanted = |key: &Key| key.0 == revision && key.1 == *selected && key.2 == settings;
        // A layout that finishes late for an older key must not replace one that already matches.
        let current_matches = self.current.as_ref().is_some_and(|(key, _)| wanted(key));
        if let Some((key, receiver)) = self.pending.take() {
            match receiver.try_recv() {
                Ok(result) => {
                    if !current_matches {
                        self.current = Some((key, result));
                    }
                }
                Err(TryRecvError::Empty) => self.pending = Some((key, receiver)),
                // The worker ended without a result. Show that for this key instead of retrying every frame.
                Err(TryRecvError::Disconnected) => {
                    if !current_matches {
                        self.current = Some((key, Err(tr!("cutting_view.layout_failed").into())));
                    }
                }
            }
        }
        // One layout runs at a time. A newer key waits until the running layout finishes.
        if self.pending.is_none() && !self.current.as_ref().is_some_and(|(key, _)| wanted(key)) {
            self.start(ctx, model, (revision, selected.clone(), settings));
        }
        self.current.as_ref().map(|(_, result)| result)
    }

    pub(super) fn current_for(&self, revision: u64, scope: &BTreeSet<u64>, settings: LayoutSettings) -> Option<&CutResult> {
        self.current.as_ref().filter(|(key, _)| key.0 == revision && key.1 == *scope && key.2 == settings).map(|(_, view)| view)
    }

    fn start(&mut self, ctx: &egui::Context, model: &Arc<Model>, key: Key) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (sender, receiver) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            let model = model.clone();
            let (selected, settings) = (key.1.clone(), key.2);
            benchup_core::i18n::spawn_localized(move || {
                let _ = sender.send(compute(&model, &selected, settings));
                ctx.request_repaint();
            });
            self.pending = Some((key, receiver));
        }
        // Browsers have no worker threads here, so the layout is computed inline and shows this frame.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            let result = compute(model, &key.1, key.2);
            self.current = Some((key, result));
        }
    }
}

pub(super) fn compute(model: &Model, selected: &BTreeSet<u64>, settings: LayoutSettings) -> CutResult {
    settings
        .validate()
        .and_then(|()| cutting_plan::CuttingPlan::collect_with_layout(model, selected, settings))
        .map(|plan| plan.view(settings))
}

/// Pieces clicked in the cut list, to select in the model. With `additive`, they are
/// toggled in the current selection instead of replacing it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Pick {
    pub objects: Vec<u64>,
    pub additive: bool,
}

fn pick(ui: &egui::Ui, objects: impl IntoIterator<Item = Option<u64>>) -> Option<Pick> {
    let objects: BTreeSet<u64> = objects.into_iter().flatten().collect();
    (!objects.is_empty()).then(|| Pick {
        objects: objects.into_iter().collect(),
        additive: ui.input(|input| input.modifiers.shift || input.modifiers.command),
    })
}

fn row_selected(row: &CutRow, selected: &BTreeSet<u64>) -> bool {
    row.objects.iter().flatten().any(|id| selected.contains(id))
}

/// The finished layout, or the reason there is none yet.
pub(crate) fn finished(view: Option<&CutResult>) -> Result<&CutView, String> {
    match view {
        Some(Ok(view)) => Ok(view),
        Some(Err(message)) => Err(message.clone()),
        None => Err(tr!("cutting_view.calculating").into()),
    }
}

/// The cut table and stock sheets. `selected` holds the objects selected in the model;
/// their rows and pieces are highlighted, and a click returns the pieces to select.
/// With `reveal`, the first selected row is scrolled into view. The second value is
/// true once that row has been found, so the caller asks only once.
pub(crate) fn show(
    ui: &mut egui::Ui,
    view: &CutView,
    catalog: &stock_settings::Settings,
    selected: &BTreeSet<u64>,
    kerf_mm: f64,
    reveal: bool,
) -> (Option<Pick>, bool) {
    let mut picked = None;
    let mut revealed = !reveal;
    let colors = crate::theme::Palette::for_ui(ui);
    // Rows have no stripes, so hover shows which row a click selects. The row
    // hovered last frame is filled before it is drawn again.
    let hover_id = ui.make_persistent_id("cut_row_hover");
    let hovered_before: Option<(usize, usize)> = ui.data(|data| data.get_temp(hover_id));
    let mut hovered_now = None;
    if view.skipped > 0 {
        ui.text_weak(tr!("cutting_plan.omitted_items", count = view.skipped));
    }
    if view.joinery_omitted {
        ui.text_weak(tr!("cutting_plan.joinery_omitted"));
    }
    let kerf = metric_length(cutting_layout::tenths(kerf_mm));
    for (index, section) in view.sections.iter().enumerate() {
        let material_color = catalog.wood_color(section.material_id, &section.material);
        let sheets = section.sheets();
        report_card(ui, |ui| {
            ui.text_label(section_title(tr!(
                "cutting_view.material_heading",
                section.material.name.as_str(),
                dimensions_mm(section.material.dimensions)
            )));
            let pieces: usize = section.rows.iter().map(|row| row.quantity).sum();
            ui.text_weak(tr!(
                "cutting_plan.stock_required",
                count = sheets,
                kerf = kerf.as_str()
            ));
            ui.text_weak(tr!(
                "cutting_plan.net_cut_area_m2",
                pieces = tr!("common.pieces", count = pieces),
                area = section.area
            ));
            // One column per dimension, always in millimetres and right-aligned, so
            // sizes can be compared down the table.
            let mut table = InspectorTable::new(
                ui.available_width(),
                [
                    Column::flex(0.85),
                    Column::flex(2.3),
                    Column::flex(0.75),
                    Column::flex(1.),
                    Column::flex(1.),
                    Column::flex(1.),
                ],
            );
            let (left, right) = (egui::Align::Min, egui::Align::Max);
            let labels = [
                tr!("cutting_view.mark"),
                tr!("cutting_view.parts"),
                tr!("cutting_view.quantity"),
                tr!("app.length"),
                tr!("app.width"),
                tr!("stock_settings.thickness"),
            ];
            let align = [left, left, right, right, right, right];
            let header_fill = crate::theme::Palette::sidebar_fill(ui).lerp_to_gamma(colors.canvas, 0.36);
            table.row_filled(ui, "header", Some(header_fill), |column, cell| {
                cell.with_layout(egui::Layout::top_down(align[column]), |ui| {
                    let text = section_label(ui, labels[column]);
                    ui.add(crate::natural_text::Label::new(text).truncate());
                });
            });
            for row in &section.rows {
                let chosen = row_selected(row, selected);
                let fill = if chosen {
                    Some(crate::theme::ControlPalette::for_ui(ui).selected)
                } else {
                    (hovered_before == Some((index, row.mark))).then_some(colors.hovered)
                };
                let [thickness, width, length] = row.dimensions;
                let number = |cell: &mut egui::Ui, value: String| {
                    cell.with_layout(egui::Layout::top_down(right), |ui| ui.text_label(value));
                };
                let rect = table.row_filled(ui, (index, row.mark), fill, |column, cell| match column {
                    0 => {
                        cell.horizontal(|ui| {
                            swatch(ui, material_color);
                            ui.text_label(piece_mark(row.mark));
                        });
                    }
                    1 => {
                        cell.text_label(row.names.join(", "));
                        if let Some(text) = cutting_plan::mirrored_text(&row.mirrored) {
                            cell.text_weak(text);
                        }
                        if row.grain == Grain::ThroughThickness {
                            cell.text_weak(tr!("cutting_plan.grain_through_thickness"));
                        }
                        if !row.rectangular {
                            cell.text_weak(tr!("cutting_plan.check_shape_bounding_blank_only"));
                        }
                    }
                    2 => number(cell, row.quantity.to_string()),
                    3 => number(cell, millimetres(length)),
                    4 => number(cell, millimetres(width)),
                    _ => number(cell, millimetres(thickness)),
                });
                ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1., colors.border));
                if row.objects.iter().any(Option::is_some) {
                    // Registered after the cells so the whole row takes the click.
                    let response =
                        ui.interact(rect, ui.make_persistent_id(("cut_row", index, row.mark)), Sense::click());
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        hovered_now = Some((index, row.mark));
                    }
                    if response.clicked() {
                        picked = pick(ui, row.objects.iter().copied());
                    }
                }
                if chosen && !revealed {
                    // Ask once: a second request before the first lands would add up.
                    if !ui.clip_rect().contains_rect(rect) {
                        ui.scroll_to_rect(rect, Some(egui::Align::Center));
                    }
                    revealed = true;
                }
            }
        });
        for (number, stock) in section.layout.stock.iter().enumerate() {
            report_card(ui, |ui| {
                ui.text_weak(
                    egui::RichText::new(tr!(
                        "cutting_plan.stock_page_heading",
                        tr!("cutting_plan.stock"),
                        number + 1,
                        sheets
                    ))
                    .size(text_size::SECONDARY),
                );
                let (grained, joined) = cutting_plan::sheet_legend(stock, |mark| {
                    row_for(&section.rows, mark).map(|row| (row.grain, &row.joinery))
                });
                if grained {
                    ui.text_weak(tr!("cutting_plan.grain_along_stock_length"));
                }
                if joined {
                    ui.text_weak(tr!("cutting_plan.joinery_dashed_outlines"));
                }
                if let Some(pick) = draw_sheet(ui, stock, &section.rows, selected, material_color) {
                    picked = Some(pick);
                }
            });
        }
        if !section.layout.oversized.is_empty() {
            report_card(ui, |ui| {
                ui.text_label(section_title(tr!(
                    "cutting_plan.does_not_fit_selected_stock"
                )));
                for piece in &section.layout.oversized {
                    ui.text_label(tr!(
                        "cutting_view.oversized_piece",
                        count = piece.quantity,
                        mark = piece_mark(piece.mark),
                        size = row_for(&section.rows, piece.mark).map(size_text).unwrap_or_default()
                    ));
                }
            });
        }
    }
    if hovered_now != hovered_before {
        ui.data_mut(|data| match hovered_now {
            Some(row) => {
                data.insert_temp(hover_id, row);
            }
            None => {
                data.remove::<(usize, usize)>(hover_id);
            }
        });
        ui.ctx().request_repaint();
    }
    (picked, revealed)
}

/// Whole-sheet totals for the stock to buy and the summary.
pub(crate) struct Totals {
    pub pieces: usize,
    /// Stock materials in the cut list. The centre gives each one its own net area.
    pub materials: usize,
    pub area: f64,
    /// Share of the bought stock left over, from 0 to 100, when any stock is needed.
    pub waste: Option<f64>,
    costs: CostSummary,
}

impl Totals {
    pub(crate) fn unpriced_sheets(&self) -> usize { self.costs.unpriced }

    pub(crate) fn purchase_amount(&self, currency: &str) -> String {
        self.costs.amount(currency, self.costs.whole_total)
    }

    /// The price of the whole stock pieces and of only the area cut from them.
    /// Unpriced stock adds nothing to either.
    pub(super) fn material_costs(&self) -> [f64; 2] {
        [self.costs.whole_total, self.costs.used_total]
    }
}

pub(crate) fn totals(view: &CutView, catalog: &stock_settings::Settings) -> Totals {
    let pieces = view
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .map(|row| row.quantity)
        .sum();
    let area = view.sections.iter().map(|section| section.area).sum();
    let bought: f64 = view
        .sections
        .iter()
        .map(|section| section.sheets() as f64 * section.sheet_area())
        .sum();
    let used: f64 = view.sections.iter().map(MaterialSection::used_area).sum();
    Totals {
        pieces,
        materials: view.sections.len(),
        area,
        waste: (bought > 0.).then(|| ((1. - used / bought) * 100.).clamp(0., 100.)),
        costs: cost_summary(view, catalog),
    }
}

const VALUE_WIDTH: f32 = 110.;

fn value_table(ui: &mut egui::Ui, rows: &[(String, String)]) {
    // A fixed value column leaves the rest of the width to the labels.
    let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::fixed(VALUE_WIDTH)]);
    for (index, (label, value)) in rows.iter().enumerate() {
        table.row(ui, ("cut_value", index), |column, cell| {
            if column == 0 {
                cell.text_label(label.as_str());
            } else {
                cell.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.text_label(egui::RichText::new(value.as_str()).semibold());
                });
            }
        });
    }
}

/// Stock pieces to buy per material, with the price of the whole sheets.
pub(crate) fn stock_to_buy(ui: &mut egui::Ui, view: &CutView, totals: &Totals, currency_name: &str) {
    let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::fixed(VALUE_WIDTH)]);
    for (index, (section, cost)) in view.sections.iter().zip(&totals.costs.rows).enumerate() {
        if cost.sheets == 0 { continue; }
        table.row(ui, ("cut_stock", index), |column, cell| {
            if column == 0 {
                cell.text_label(section.material.name.as_str());
                cell.text_weak(dimensions_mm(section.material.dimensions));
            } else {
                cell.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.text_label(
                        egui::RichText::new(tr!("cutting_view.sheet_count", count = cost.sheets))
                            .semibold(),
                    );
                    if let Some(whole) = cost.whole {
                        ui.text_weak(currency::format_value(currency_name, whole));
                    }
                });
            }
        });
    }
    if totals.costs.unpriced > 0 {
        ui.text_weak(tr!("time_estimates.stock_pieces_without_price", count = totals.costs.unpriced));
    }
    if view.sections.iter().any(|section| section.excluded() > 0) {
        ui.text_weak(tr!("cutting_plan.stock_count_covers_fitting_cuts_only_oversized_cuts"));
    }
}

/// Pieces, area, waste and material cost of the whole cut list.
pub(crate) fn summary(ui: &mut egui::Ui, totals: &Totals, currency_name: &str, used_cost: bool) {
    let mut rows = vec![
        (tr!("cutting_view.pieces").to_owned(), totals.pieces.to_string()),
        (
            // Each material in the centre shows its own net area; this is their sum.
            if totals.materials > 1 { tr!("cutting_view.net_area_total") } else { tr!("cutting_view.net_area") }
                .to_owned(),
            tr!("cutting_view.area_m2", area = totals.area),
        ),
    ];
    if let Some(waste) = totals.waste {
        rows.push((
            tr!("cutting_view.waste").to_owned(),
            tr!("cutting_view.percent", value = waste.round()),
        ));
    }
    rows.push((
        tr!("cutting_view.material_cost").to_owned(),
        totals.costs.amount(currency_name, totals.costs.whole_total),
    ));
    if used_cost {
        rows.push((
            tr!("cutting_view.used_area_cost").to_owned(),
            totals.costs.amount(currency_name, totals.costs.used_total),
        ));
    }
    value_table(ui, &rows);
    if used_cost {
        ui.text_weak(tr!("cutting_view.used_area_note"));
    }
}

fn row_for(rows: &[CutRow], mark: usize) -> Option<&CutRow> {
    rows.iter().find(|row| row.mark == mark)
}



/// A length in tenths of a millimetre, in millimetres even when it is long, so a
/// column of sizes keeps one unit.
fn millimetres(tenths: u64) -> String {
    if tenths.is_multiple_of(10) {
        tr!("cutting_plan.mm", tenths / 10)
    } else {
        tr!("cutting_plan.mm_2", tenths / 10, tenths % 10)
    }
}

/// A piece's size as the stage writes it everywhere: length × width × thickness,
/// the order of the cut table's columns, in millimetres with the unit written once.
fn size_text(row: &CutRow) -> String {
    dimensions_mm(row.dimensions)
}

/// Thickness, width and length in tenths of a millimetre, written as length ×
/// width × thickness in millimetres, such as "591.3 × 363 × 15 mm". Pieces and
/// stock share this order and unit so they read like the cut table's columns.
pub(super) fn dimensions_mm(dimensions: [u64; 3]) -> String {
    let [t, w, l] = dimensions.map(cutting_plan::millimetre_value);
    tr!("cutting_view.dimensions_mm", l, w, t)
}


struct CostRow {
    sheets: usize,
    whole: Option<f64>,
}

#[derive(Default)]
struct CostSummary {
    rows: Vec<CostRow>,
    whole_total: f64,
    used_total: f64,
    unpriced: usize,
}

impl CostSummary {
    /// A material amount as the Estimate stage shows it: a dash when nothing has a
    /// price, otherwise the amount, marked as partial when some sheets have none.
    fn amount(&self, currency_name: &str, amount: f64) -> String {
        if self.unpriced > 0 && amount <= 0. {
            return "—".to_owned();
        }
        let mut text = currency::format_value(currency_name, amount);
        if self.unpriced > 0 {
            text.push_str(tr!("time_estimates.partial"));
        }
        text
    }
}

/// Unpriced sheets add nothing to the totals and are counted for the note.
fn cost_summary(view: &CutView, catalog: &stock_settings::Settings) -> CostSummary {
    let mut summary = CostSummary::default();
    for section in &view.sections {
        let sheets = section.sheets();
        let price = catalog.wood_price(section.material_id, &section.material);
        let whole = price.map(|price| sheets as f64 * price);
        // Each sheet is priced by the fraction of its area that the pieces cut from it use.
        // Stock with no area holds no sheets, so nothing is used.
        let sheet_area = section.sheet_area();
        let used = price.map(|price| {
            if sheet_area > 0. {
                price * section.used_area() / sheet_area
            } else {
                0.
            }
        });
        summary.whole_total += whole.unwrap_or(0.);
        summary.used_total += used.unwrap_or(0.);
        if price.is_none() {
            summary.unpriced += sheets;
        }
        summary.rows.push(CostRow { sheets, whole });
    }
    summary
}

fn swatch(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.), Sense::hover());
    ui.painter().rect_filled(rect, 2., color);
}

/// Wider than the hover outline of the same color.
const SELECTED_PIECE_WIDTH: f32 = 3.;

fn draw_sheet(
    ui: &mut egui::Ui,
    stock: &cutting_layout::Stock,
    rows: &[CutRow],
    selected: &BTreeSet<u64>,
    material_color: Color32,
) -> Option<Pick> {
    // Fill the dialog width, capped in height so narrow stock stays on screen.
    let scale = (ui.available_width() / stock.length as f32).min(480. / stock.width as f32);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(stock.length as f32 * scale, stock.width as f32 * scale),
        Sense::click(),
    );
    let painter = ui.painter_at(rect);
    let colors = crate::theme::Palette::for_ui(ui);
    let background = crate::theme::Palette::sidebar_fill(ui).lerp_to_gamma(material_color, 0.22);
    painter.rect_filled(rect, 2., background);
    // Compare WCAG contrast against black and white in linear sRGB.
    let rgb = egui::Rgba::from(material_color);
    let luminance = 0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b();
    let ink = if luminance > 0.179 { Color32::BLACK } else { Color32::WHITE };
    painter.rect_stroke(rect, 2., Stroke::new(1., material_color.gamma_multiply(0.35)), egui::StrokeKind::Inside);
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let pointer = response.hover_pos();
    let mut offcut_hint = None;
    let paper = crate::theme::Palette::sidebar_fill(ui).lerp_to_gamma(material_color, 0.08);
    let green = colors.green;
    let label_color = green.lerp_to_gamma(colors.ink, 0.30);
    for r in stock.reusable_offcuts() {
        let offcut = Rect::from_min_size(
            rect.min + Vec2::new(r.x as f32, r.y as f32) * scale,
            Vec2::new(r.length as f32, r.width as f32) * scale,
        );
        if !ui.is_rect_visible(offcut) {
            continue;
        }
        let clipped = painter.with_clip_rect(painter.clip_rect().intersect(offcut));
        clipped.rect_filled(offcut, 0., paper);
        let hatch = Stroke::new(0.7, paper.lerp_to_gamma(green, 0.29));
        for [a, b] in cutting_plan::hatch_lines(offcut.width().into(), offcut.height().into(), 8.) {
            let point = |[x, y]: [f64; 2]| offcut.min + Vec2::new(x as f32, y as f32);
            clipped.line_segment([point(a), point(b)], hatch);
        }
        if offcut.width() > 1. && offcut.height() > 1. {
            let edge = offcut.shrink(0.5);
            let corners = [edge.left_top(), edge.right_top(), edge.right_bottom(), edge.left_bottom(), edge.left_top()];
            clipped.extend(Shape::dashed_line(&corners, Stroke::new(1., green), 4., 3.));
        }
        let label = cutting_plan::offcut_label(r);
        let galley = clipped.layout_no_wrap(
            label.clone(),
            FontId::proportional(text_size::SMALL),
            label_color,
        );
        if offcut.width() >= galley.size().x + 8. && offcut.height() >= galley.size().y + 4. {
            clipped.galley(offcut.min + Vec2::new(4., 2.), galley, label_color);
        }
        if pointer.is_some_and(|p| offcut.contains(p)) {
            offcut_hint = Some(label);
        }
    }
    let mut hovered = None;
    let mut outlines = Vec::new();
    for placement in &stock.placements {
        let r = placement.rect;
        let piece = Rect::from_min_size(
            rect.min + Vec2::new(r.x as f32 * scale, r.y as f32 * scale),
            Vec2::new(r.length as f32 * scale, r.width as f32 * scale),
        );
        painter.rect_filled(piece, 0., material_color);
        painter.rect_stroke(piece, 0., Stroke::new(0.8, ink.gamma_multiply(0.35)), egui::StrokeKind::Inside);
        let Some(row) = row_for(rows, placement.mark) else {
            continue;
        };
        let object = row.objects.get(placement.part_index).copied().flatten();
        if pointer.is_some_and(|pointer| piece.contains(pointer)) {
            hovered = Some((row, object, piece));
        }
        if object.is_some_and(|id| selected.contains(&id)) {
            outlines.push(piece);
        }
        if let Some(lines) = row.joinery.get(&placement.part_index) {
            let position = |joint: [u64; 2]| {
                let [u, v] = cutting_plan::joinery_offset(row.dimensions, placement.rotated, joint);
                piece.min + Vec2::new(u as f32 * scale, v as f32 * scale)
            };
            for line in lines {
                let points = [position(line[0]), position(line[1])];
                painter.extend(Shape::dashed_line(
                    &points,
                    Stroke::new(1., ink.gamma_multiply(0.75)),
                    4.,
                    3.,
                ));
            }
        }
        if piece.width() >= 22. && piece.height() >= 12. {
            painter.text(
                piece.center(),
                Align2::CENTER_CENTER,
                piece_mark(placement.mark),
                FontId::proportional(text_size::SMALL),
                ink,
            );
        }
    }
    // Outlines go on top so neighbouring pieces do not cover them. They use the
    // ink that reads on this material, because green marks reusable offcuts.
    for piece in outlines {
        painter.rect_stroke(
            piece,
            0.,
            Stroke::new(SELECTED_PIECE_WIDTH, ink),
            egui::StrokeKind::Inside,
        );
    }
    let Some((row, object, piece)) = hovered else {
        if let Some(label) = offcut_hint {
            response.on_hover_text(label);
        }
        return None;
    };
    if object.is_some() {
        painter.rect_stroke(piece, 0., Stroke::new(1.5, ink), egui::StrokeKind::Inside);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let clicked = response.clicked();
    response.on_hover_text(format!(
        "{} · {}\n{}",
        piece_mark(row.mark),
        row.names.join(", "),
        size_text(row)
    ));
    clicked.then(|| pick(ui, [object])).flatten()
}

#[cfg(test)]
#[path = "cutting_view_tests.rs"]
mod tests;
