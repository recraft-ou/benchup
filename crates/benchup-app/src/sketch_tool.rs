//! Material-constrained rectangle drawing followed by thickness placement.
use super::*;
use benchup_core::tr;
use stock_settings::{DimensionLockOverrides, DimensionLocks, Stock, dimension_lock_button};

#[derive(Clone, Copy)]
pub(super) struct ThicknessChoice {
    corners: [DVec3; 4],
    normal: DVec3,
    start: Pos2,
    sign: f64,
    pointer_depth: f64,
}

pub(super) struct SketchRectangle<'a> {
    pub stock: &'a Stock,
    pub corners: [DVec3; 4],
    pub length_edge: usize,
    pub edge_locks: [bool; 2],
    pub fits: bool,
}

impl BenchUpApp {
    pub(super) fn sketch_stock(&self) -> Option<&Stock> {
        let wood = &self.general_settings.stock.wood;
        self.sketch_stock_id
            .and_then(|id| wood.iter().find(|stock| stock.id == id))
            .or_else(|| wood.first())
    }

    pub(super) fn sketch_stock_locks(&self, stock: &Stock) -> DimensionLocks {
        self.sketch_stock_lock_overrides
            .get(&stock.id)
            .copied()
            .unwrap_or_default()
            .resolve(stock.dimension_locks)
    }

    pub(super) fn sketch_stock_panel(
        &mut self,
        ui: &egui::Ui,
        viewport: Rect,
        rect: Rect,
        progress: f32,
    ) -> Rect {
        let interactive = self.tool_panel_interactive(ui, true);
        viewports::sliding_tool_panel(
            ui,
            stock_layer_id(),
            viewport,
            rect,
            progress,
            interactive,
            |ui, interior| {
                if !interactive || !ui.clip_rect().contains_rect(interior) {
                    ui.disable();
                }
                self.sketch_stock_selector(ui, interior);
            },
        )
    }

    fn sketch_stock_selector(&mut self, ui: &mut egui::Ui, interior: Rect) {
        const HEADER_HEIGHT: f32 = 22.;
        let header = Rect::from_min_size(interior.min, egui::vec2(interior.width(), HEADER_HEIGHT));
        let wood = &self.general_settings.stock.wood;
        let count = wood.len();
        let selected = self
            .sketch_stock_id
            .and_then(|id| wood.iter().position(|s| s.id == id))
            .unwrap_or(0);
        // Keep a choice from More in the last slot without reordering the catalog.
        let promoted = (selected >= VISIBLE_STOCK).then_some(selected);
        let row_top = header.bottom() + viewports::TOOL_PANEL_GAP;
        let more = Rect::from_min_max(
            egui::pos2(interior.right() - STOCK_MORE_WIDTH, row_top),
            interior.max - egui::vec2(0., STOCK_LABEL_HEIGHT),
        );
        let field = Rect::from_min_max(
            egui::pos2(interior.left(), row_top),
            egui::pos2(more.left() - viewports::TOOL_PANEL_GAP, interior.bottom()),
        );
        if count == 0 {
            ui.painter().text(
                field.center(),
                Align2::CENTER_CENTER,
                tr!("common.none"),
                FontId::proportional(text_size::SECONDARY),
                Palette::for_ui(ui).muted,
            );
        } else {
            let slots = count.min(VISIBLE_STOCK);
            let width = (field.width() + STOCK_TILE_GAP) / slots as f32 - STOCK_TILE_GAP;
            for slot in 0..slots {
                let index = if slot == VISIBLE_STOCK - 1 {
                    promoted.unwrap_or(slot)
                } else {
                    slot
                };
                let stock = &wood[index];
                let tile = Rect::from_min_size(
                    field.min + egui::vec2(slot as f32 * (width + STOCK_TILE_GAP), 0.),
                    egui::vec2(width, field.height()),
                );
                if stock_tile(ui, tile, stock, index == selected, self.doc.display.units) {
                    self.sketch_stock_id = Some(stock.id);
                }
            }
        }

        if let Some(id) = more_stock_button(ui, more, interior, wood, promoted, self.doc.display.units) {
            self.sketch_stock_id = Some(id);
        }
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(header)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 5.;
        bar.spacing_mut().interact_size.y = header.height();
        bar.spacing_mut().button_padding = egui::vec2(6., 2.);
        self.stock_header(&mut bar, header);
    }

    fn stock_header(&mut self, bar: &mut egui::Ui, header: Rect) {
        let colors = Palette::for_ui(bar);
        let title = tr!("stock_settings.wood_stock");
        let font = semibold(text_size::BODY);
        let title_width = bar
            .painter()
            .layout_no_wrap(title.into(), font.clone(), colors.ink)
            .size()
            .x;
        if let Some(stock) = self.sketch_stock() {
            let label = tr!("sketch.dimension_locks");
            let dimensions = stock.dimensions(self.doc.display.units);
            let size = bar.painter().layout_no_wrap(
                dimensions.clone(),
                FontId::proportional(text_size::SMALL),
                colors.ink,
            );
            let lock = egui::Atom::paint(Vec2::splat(14.), |ui, args| {
                icons::line_icon(
                    ui.painter(),
                    args.rect.center(),
                    "lock",
                    args.fallback_text_color,
                );
            });
            // Let the title drop its decorative icon and elide before hiding
            // the measurements. Reserve space for the lock and button padding.
            let button = if bar.available_width() >= title_width.min(56.) + size.size().x + 40. {
                egui::Button::new((lock, RichText::new(&dimensions).size(text_size::SMALL)))
            } else {
                egui::Button::new(lock)
            };
            let response = bar
                .add(button)
                .on_hover_text(format!("{label} · {dimensions}"));
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label)
            });
            crate::menu::popup(&response)
                .align(egui::RectAlign::TOP_END)
                .accessible_name(label)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .width(bar.ctx().content_rect().width().min(268.))
                .show(|ui| {
                    ui.set_width((ui.ctx().content_rect().width() - 28.).clamp(1., 256.));
                    self.sketch_dimension_locks(ui);
                });
        }
        let left = header.left_center();
        let available = bar.available_width();
        let inset = if available >= title_width + 22. {
            icons::line_icon(
                bar.painter(),
                left + egui::vec2(8., 0.),
                "settings/stock/wood",
                colors.ink,
            );
            22.
        } else {
            0.
        };
        let mut job = egui::text::LayoutJob::simple(
            title.into(),
            font,
            colors.ink,
            (available - inset).max(1.),
        );
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = bar.painter().layout_job(job);
        bar.painter().galley(
            left + egui::vec2(inset, -galley.size().y * 0.5),
            galley,
            colors.ink,
        );
    }

    fn sketch_dimension_locks(&mut self, ui: &mut egui::Ui) {
        if let Some(stock) = self.sketch_stock() {
            let id = stock.id;
            let units = self.doc.display.units;
            let defaults = stock.dimension_locks;
            let locks = self.sketch_stock_locks(stock);
            let previous = self
                .sketch_stock_lock_overrides
                .get(&id)
                .copied()
                .unwrap_or_default();
            let mut overrides = previous;
            ui.push_id(id, |ui| {
                for (label, value, default, locked, setting) in [
                    (
                        tr!("stock_settings.thickness"),
                        stock.thickness_mm,
                        defaults.thickness,
                        locks.thickness,
                        &mut overrides.thickness,
                    ),
                    (
                        tr!("stock_settings.width"),
                        stock.width_mm,
                        defaults.width,
                        locks.width,
                        &mut overrides.width,
                    ),
                    (
                        tr!("stock_settings.length"),
                        stock.length_mm,
                        defaults.length,
                        locks.length,
                        &mut overrides.length,
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.text_label(label);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let button = egui::Button::new("")
                                .selected(locked)
                                .frame_when_inactive(false);
                            if dimension_lock_button(ui, label, locked, button).clicked() {
                                *setting = (default == locked).then_some(!locked);
                            }
                            ui.text_label(units.format_length(value / 1000.));
                        });
                    });
                }
            });
            if overrides != previous {
                if overrides == DimensionLockOverrides::default() {
                    self.sketch_stock_lock_overrides.remove(&id);
                } else {
                    self.sketch_stock_lock_overrides.insert(id, overrides);
                }
            }
        }
    }

    pub(super) fn sketch_thickness(&self) -> Option<ThicknessChoice> {
        self.drawing.as_ref()?.sketch
    }

    pub(super) fn sketch_rectangle(&self, points: &[DVec3]) -> Option<SketchRectangle<'_>> {
        let stock = self.sketch_stock()?;
        let drawing = self.drawing.as_ref()?;
        let [a, b, _, d, ..] = points else {
            return None;
        };
        let sides = [*b - *a, *d - *a];
        let [first, second] = sides.map(DVec3::length);
        let locks = self.sketch_stock_locks(stock);
        let width = stock.width_mm / 1000.;
        let length = stock.length_mm / 1000.;
        let constrained_width = |size| if locks.width { width } else { size };
        let constrained_length = |size| if locks.length { length } else { size };
        // Choose the axis closest to the requested diagonal before checking stock limits.
        let (length_edge, sizes, limits) = if first > second {
            (
                0,
                [constrained_length(first), constrained_width(second)],
                [length, width],
            )
        } else {
            (
                1,
                [constrained_width(first), constrained_length(second)],
                [width, length],
            )
        };
        // Allow for floating-point error when constructing corners in world space.
        let fits = sizes
            .into_iter()
            .zip(limits)
            .all(|(size, limit)| size <= limit + 1e-12);
        let u = sides[0].try_normalize().unwrap_or(drawing.u) * sizes[0];
        let v = sides[1].try_normalize().unwrap_or(drawing.v) * sizes[1];
        Some(SketchRectangle {
            stock,
            corners: [*a, *a + u, *a + u + v, *a + v],
            length_edge,
            edge_locks: if length_edge == 0 {
                [locks.length, locks.width]
            } else {
                [locks.width, locks.length]
            },
            fits,
        })
    }

    fn sketch_size_error(&self, stock: &Stock) -> String {
        let units = self.doc.display.units;
        tr!(
            "sketch.exceeds_stock",
            width = units.format_length(stock.width_mm / 1000.),
            length = units.format_length(stock.length_mm / 1000.)
        )
    }

    pub(super) fn begin_sketch_thickness(&mut self, points: &[DVec3], pointer: Option<Pos2>) {
        let Some(drawing) = self.drawing.as_mut() else {
            return;
        };
        let [a, b, c, d, ..] = points else { return };
        let center = (*a + *c) * 0.5;
        let normal = drawing.normal;
        let start = pointer
            .or(self.viewport_pointer)
            .or_else(|| {
                self.doc
                    .camera
                    .project(*c, dv(self.viewport.size()))
                    .map(|point| self.viewport.min + pv(point))
            })
            .unwrap_or(self.viewport.center());
        drawing.sketch = Some(ThicknessChoice {
            corners: [*a, *b, *c, *d],
            normal,
            start,
            sign: if self.doc.camera.toward_eye(center).dot(normal) < 0. {
                -1.
            } else {
                1.
            },
            pointer_depth: 0.,
        });
        self.length_input.clear();
        self.drawing_reference = None;
        self.drawing_guide = None;
        self.drawing_axis_guides.clear();
        self.drawing_projection = None;
        self.snap = None;
        self.hover = None;
    }

    /// The normal is frozen with the rectangle, so this phase needs no scene picking.
    pub(super) fn update_sketch_thickness(&mut self, pos: Pos2) -> bool {
        let Some(mut choice) = self.sketch_thickness() else {
            return false;
        };
        let camera = &self.doc.camera;
        let corners = self
            .sketch_rectangle(&choice.corners)
            .map_or(choice.corners, |r| r.corners);
        let center = (corners[0] + corners[2]) * 0.5;
        let size = dv(self.viewport.size());
        // Project a camera-scaled vector so even thin stock has a stable control.
        let step = camera.view_distance(center) * 0.01;
        let origin = camera.project(center, size);
        let screen_delta = |axis| {
            origin
                .zip(camera.project(center + axis * step, size))
                .map(|(a, b)| pv(b - a))
        };
        let (direction, pixels_per_step) = screen_delta(choice.normal)
            .filter(|delta| delta.length_sq() >= 0.25)
            .map_or_else(
                || {
                    // In a head-on view, moving up pulls toward the camera.
                    let toward_eye = camera.toward_eye(center).dot(choice.normal).signum() as f32;
                    let pixels =
                        screen_delta(camera.up()).map_or(1., |delta| delta.length().max(1.));
                    (egui::vec2(0., -toward_eye), pixels)
                },
                |delta| (delta.normalized(), delta.length()),
            );
        let movement = (pos - choice.start).dot(direction);
        choice.pointer_depth = f64::from(movement.abs() / pixels_per_step) * step;
        if movement.abs() >= 2. || movement != 0. && self.sketch_thickness_input_available() {
            choice.sign = f64::from(movement.signum());
        }
        self.drawing.as_mut().unwrap().sketch = Some(choice);
        true
    }

    pub(super) fn sketch_thickness_input_available(&self) -> bool {
        self.sketch_thickness().is_some()
            && self
                .sketch_stock()
                .is_some_and(|stock| !self.sketch_stock_locks(stock).thickness)
    }

    pub(super) fn sketch_depth(
        &self,
        choice: ThicknessChoice,
        stock: &Stock,
    ) -> Result<f64, String> {
        let max_depth = stock.thickness_mm / 1000.;
        if self.sketch_stock_locks(stock).thickness {
            return Ok(max_depth);
        }
        if self.length_input.trim().is_empty() {
            return Ok(choice.pointer_depth.min(max_depth));
        }
        let units = self.doc.display.units;
        let depth = precision::positive_length(&self.length_input, units.length)?;
        if depth > max_depth + 1e-12 {
            return Err(tr!(
                "sketch.exceeds_thickness",
                thickness = units.format_length(max_depth)
            ));
        }
        Ok(depth)
    }

    pub(super) fn commit_sketch(&mut self, choice: ThicknessChoice, ctx: &egui::Context) {
        let Some(rectangle) = self.sketch_rectangle(&choice.corners).filter(|r| r.fits) else {
            return;
        };
        let stock = rectangle.stock;
        let depth = match self.sketch_depth(choice, stock) {
            Ok(depth) if depth >= 1e-7 => depth,
            Ok(_) => return,
            Err(message) => {
                self.say(ctx, message);
                return;
            }
        };
        let [a, b, _, d] = rectangle.corners;
        let length_axis = (if rectangle.length_edge == 0 {
            b - a
        } else {
            d - a
        })
        .normalize_or_zero();
        let result = (|| {
            let offset = choice.normal * (choice.sign * depth);
            let mut board = Model::solid_from_rectangle(rectangle.corners, offset)?;
            let object = board
                .make_object(&board.root_entities(), false, &stock.name)
                .ok_or(tr!("sketch.create_failed"))?;
            board.set_grain_direction(object, Some(length_axis))?;
            board.objects.get_mut(&object).unwrap().stock_material_id = Some(stock.id);
            let definition = stock.definition();
            board.stock_materials.insert(stock.id, definition.clone());

            let mut model = self.doc.model.clone();
            model.stock_materials.insert(stock.id, definition);
            let pasted = model.paste_entities(&board, DVec3::ZERO);
            let id = pasted.first().copied().ok_or(tr!("sketch.create_failed"))?;
            Ok::<_, &'static str>((model, id))
        })();
        match result {
            Ok((model, id)) => {
                let before = std::mem::replace(&mut self.doc.model, model);
                let selection = std::mem::replace(&mut self.selected, BTreeSet::from([id]));
                if self.commit_changed_edit(tr!("sketch.draw_board"), before, ctx) {
                    self.stop_drawing();
                } else {
                    self.selected = selection;
                }
            }
            Err(message) => self.say(ctx, message),
        }
    }

    pub(super) fn add_sketch_preview(&self, mesh: &mut renderer::Mesh) {
        let choice = self.sketch_thickness();
        let (points, invalid_input) = if let Some(choice) = choice {
            (choice.corners.to_vec(), false)
        } else {
            match self.precise_drawing_points() {
                Ok(points) => (points, false),
                Err(_) => (self.raw_drawing_points(), true),
            }
        };
        let Some(rectangle) = self.sketch_rectangle(&points) else {
            return;
        };
        let depth = choice.map(|choice| self.sketch_depth(choice, rectangle.stock));
        let color =
            if invalid_input || !rectangle.fits || depth.as_ref().is_some_and(Result::is_err) {
                Color32::from_rgb(222, 55, 55)
            } else {
                ACCENT
            };
        let corners = rectangle.corners;
        let mut line = |a, b| mesh.reference_line(a, b, 2.2, color, false);
        for i in 0..4 {
            line(corners[i], corners[(i + 1) % 4]);
        }
        if let (Some(choice), Some(Ok(depth))) = (choice, depth)
            && rectangle.fits
            && depth >= 1e-7
        {
            let offset = choice.normal * (choice.sign * depth);
            for i in 0..4 {
                line(corners[i], corners[i] + offset);
                line(corners[i] + offset, corners[(i + 1) % 4] + offset);
            }
        }
    }

    pub(super) fn paint_sketch_feedback(&self, ui: &egui::Ui, rect: Rect, view_bar: Rect) {
        if self.tool != Tool::Sketch || self.history_preview.is_some() {
            return;
        }
        let feedback = if self.sketch_stock().is_none() {
            Err(tr!("sketch.no_stock", tool = Tool::Sketch.label()))
        } else if let Some(choice) = self.sketch_thickness() {
            let Some(rectangle) = self.sketch_rectangle(&choice.corners) else {
                return;
            };
            if !rectangle.fits {
                Err(self.sketch_size_error(rectangle.stock))
            } else {
                self.sketch_depth(choice, rectangle.stock).map(|depth| {
                    let thickness = self.doc.display.units.format_length(depth);
                    if self.sketch_stock_locks(rectangle.stock).thickness {
                        tr!("sketch.thickness_feedback", thickness = thickness)
                    } else {
                        tr!("sketch.adjust_thickness_feedback", thickness = thickness)
                    }
                })
            }
        } else if self.drawing.is_some() {
            let result = self
                .precise_drawing_points()
                .map_err(str::to_owned)
                .and_then(|points| {
                    if let Some(rectangle) = self.sketch_rectangle(&points)
                        && !rectangle.fits
                    {
                        return Err(self.sketch_size_error(rectangle.stock));
                    }
                    Ok(())
                });
            let Err(message) = result else { return };
            Err(message)
        } else {
            return;
        };
        let colors = Palette::for_ui(ui);
        let (message, color) = match feedback {
            Ok(message) => (message, colors.ink),
            Err(message) => (message, ui.visuals().error_fg_color),
        };
        let p = ui.painter().with_clip_rect(rect);
        let galley = p.layout(
            message,
            FontId::proportional(text_size::BODY),
            color,
            (rect.width() - 32.).clamp(20., 520.),
        );
        let size = galley.size() + egui::vec2(20., 12.);
        let top = (rect.top() + 44.).max(view_bar.bottom() + 40.);
        let bubble = Rect::from_min_size(egui::pos2(rect.center().x - size.x * 0.5, top), size);
        p.rect_filled(bubble, 6, colors.paper);
        p.rect_stroke(
            bubble,
            6,
            Stroke::new(1., colors.border),
            egui::StrokeKind::Inside,
        );
        p.galley(bubble.min + egui::vec2(10., 6.), galley, color);
    }
}

pub(super) fn stock_layer_id() -> egui::LayerId {
    egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("viewport_sketch_stock"),
    )
}

const VISIBLE_STOCK: usize = 5;
const STOCK_LABEL_HEIGHT: f32 = 16.;
const STOCK_MORE_WIDTH: f32 = 28.;
const STOCK_TILE_GAP: f32 = viewports::TOOL_PANEL_GAP * 0.5;
const STOCK_SWATCH_WIDTH: f32 = 34.;
// Keep five compact targets and a stable header, even with a short catalog.
pub(super) const STOCK_PANEL_WIDTH: f32 = 2. * viewports::TOOL_PANEL_INSET
    + VISIBLE_STOCK as f32 * (STOCK_SWATCH_WIDTH + 10.)
    + (VISIBLE_STOCK - 1) as f32 * STOCK_TILE_GAP
    + viewports::TOOL_PANEL_GAP
    + STOCK_MORE_WIDTH;

fn more_stock_button(
    ui: &mut egui::Ui,
    rect: Rect,
    panel: Rect,
    wood: &[Stock],
    promoted: Option<usize>,
    units: benchup_core::UnitSettings,
) -> Option<benchup_core::MaterialId> {
    let more = tr!("sketch.more");
    let mut action = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(
        egui::Layout::centered_and_justified(egui::Direction::TopDown),
    ));
    action.spacing_mut().interact_size.y = rect.height();
    action.spacing_mut().button_padding = egui::vec2(4., 2.);
    let button = action
        .add_enabled(
            wood.len() > VISIBLE_STOCK,
            egui::Button::new(icons::ellipsis_atom(Palette::for_ui(ui).ink)).min_size(rect.size()),
        )
        .on_hover_text(more);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, button.enabled(), more));
    if !button.enabled() {
        return None;
    }
    crate::menu::popup(&button)
        .anchor(panel)
        .align(egui::RectAlign::TOP_END)
        .accessible_name(more)
        .width(ui.ctx().content_rect().width().min(300.))
        .show(|ui| {
            ui.set_width((ui.ctx().content_rect().width() - 28.).clamp(1., 288.));

            egui::ScrollArea::vertical()
                .max_height(320.)
                .show_rows(ui, 46., wood.len() - VISIBLE_STOCK, |ui, range| {
                    ui.spacing_mut().interact_size.y = 46.;
                    for row in range {
                        // Skip the promoted stock and include the displaced fifth entry in catalog order.
                        let index = VISIBLE_STOCK + row;
                        let index = if promoted.is_some_and(|p| index <= p) {
                            index - 1
                        } else {
                            index
                        };
                        let stock = &wood[index];
                        let option = stock_option(ui, stock, ui.available_width() - 30., units);
                        let item = ui.selectable_label(false, option);
                        item.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                item.enabled(),
                                selection_toolbar::material_label(&stock.definition(), units),
                            )
                        });
                        if item
                            .on_hover_text(format!("{} · {}", stock.name, stock.wood_type.label()))
                            .clicked()
                        {
                            ui.close();
                            return Some(stock.id);
                        }
                    }
                    None
                })
                .inner
        })?
        .inner
}

fn stock_option(ui: &egui::Ui, stock: &Stock, width: f32, units: benchup_core::UnitSettings) -> egui::Atoms<'static> {
    use egui::AtomExt as _;

    let color = stock.color();
    let grain = stock.wood_type.appearance().1;
    let swatch_width = (width * 0.25).clamp(28., 56.);
    let swatch = egui::Atom::paint(egui::vec2(swatch_width, 30.), move |ui, args| {
        paint_stock_swatch(ui.painter(), args.rect, color, grain);
    });
    let dimensions = stock.dimensions(units);
    let width = (width - swatch_width - ui.spacing().icon_spacing).max(1.);
    let text = egui::ContainerAtom::new((
        RichText::new(&stock.name)
            .semibold()
            .atom_max_width(width)
            .atom_align(Align2::LEFT_CENTER),
        RichText::new(dimensions)
            .size(text_size::SECONDARY)
            .weak()
            .atom_max_width(width)
            .atom_align(Align2::LEFT_CENTER),
    ))
    .direction(egui::Direction::TopDown)
    .align2(Align2::LEFT_CENTER)
    .gap(1.)
    .wrap_mode(egui::TextWrapMode::Truncate);
    egui::Atoms::new((swatch, egui::Atom::container(text)))
}

fn stock_tile(ui: &egui::Ui, rect: Rect, stock: &Stock, selected: bool, units: benchup_core::UnitSettings) -> bool {
    let colors = Palette::for_ui(ui);
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("sketch-stock", stock.id)),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            response.enabled(),
            selected,
            selection_toolbar::material_label(&stock.definition(), units),
        )
    });
    // Keep the whole tile clickable, even when only one or two woods are available.
    let sample = Rect::from_min_max(rect.min, rect.max - egui::vec2(0., STOCK_LABEL_HEIGHT));
    let swatch = Rect::from_center_size(
        sample.center(),
        egui::vec2(
            (sample.width() - 6.).min(STOCK_SWATCH_WIDTH),
            sample.height(),
        ),
    );
    paint_stock_swatch(
        ui.painter(),
        swatch,
        stock.color(),
        stock.wood_type.appearance().1,
    );
    if selected || response.hovered() || response.has_focus() {
        let stroke = if selected {
            Stroke::new(2., colors.accent)
        } else {
            Stroke::new(1., colors.ink)
        };
        ui.painter()
            .rect_stroke(swatch.expand(2.), 7, stroke, egui::StrokeKind::Middle);
    }
    let ink = if selected { colors.accent } else { colors.ink };
    let label = tool_rail::tool_label_galley(ui, &stock.name, ink, rect.width(), 1);
    ui.painter().galley(
        egui::pos2(rect.center().x, rect.bottom() - label.size().y + 1.),
        label,
        ink,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!(
            "{} · {}\n{}",
            stock.name,
            stock.wood_type.label(),
            stock.dimensions(units)
        ))
        .clicked()
}

fn paint_stock_swatch(painter: &egui::Painter, rect: Rect, color: Color32, grain: f32) {
    painter.rect_filled(rect, 5, color);
    if grain > 0. {
        let stroke = Stroke::new(1., color.lerp_to_gamma(Color32::BLACK, grain * 0.18));
        for fraction in [0.18, 0.35, 0.49, 0.7, 0.84] {
            let y = rect.height() * fraction;
            painter.line_segment(
                [
                    rect.min + egui::vec2(3., y + 1.),
                    rect.right_top() + egui::vec2(-3., y - 1.),
                ],
                stroke,
            );
        }
    }
    painter.rect_stroke(
        rect,
        5,
        Stroke::new(1., Color32::from_black_alpha(38)),
        egui::StrokeKind::Inside,
    );
}
