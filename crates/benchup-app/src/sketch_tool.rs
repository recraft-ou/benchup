//! Material-constrained rectangle drawing followed by thickness placement.
use super::*;
use benchup_core::tr;
use stock_settings::{
    DimensionLockOverrides, DimensionLocks, Stock, dimension_input, wood_swatch,
};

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

    pub(super) fn sketch_stock_selector(&mut self, ui: &mut egui::Ui, width: f32) {
        let selected = self.sketch_stock();
        let label = tr!("stock_settings.wood_stock");
        let chosen = selected.map(|stock| stock.id);
        let title = selected.map_or_else(|| egui::Atoms::new(label), stock_option);
        ui.add_enabled_ui(chosen.is_some(), |ui| {
            crate::theme::select_box("sketch-stock")
                .width(width)
                .truncate()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .selected_text(title)
                .show_ui(ui, |ui| {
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
                                    let width = ui.available_width();
                                    ui.add_sized(
                                        [width * 0.40, ui.spacing().interact_size.y],
                                        egui::Label::new(label).wrap(),
                                    );
                                    if dimension_input(ui, label, locked, |ui| {
                                        ui.add(
                                            egui::Label::new(units.format_length(value / 1000.))
                                                .truncate(),
                                        )
                                    }) {
                                        *setting = (default == locked).then_some(!locked);
                                    }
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
                        ui.separator();
                    }
                    for stock in &self.general_settings.stock.wood {
                        if ui
                            .selectable_label(chosen == Some(stock.id), stock_option(stock))
                            .on_hover_text(stock.wood_type.label())
                            .clicked()
                        {
                            self.sketch_stock_id = Some(stock.id);
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(label);
        });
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

fn stock_option(stock: &Stock) -> egui::Atoms<'static> {
    egui::Atoms::new((wood_swatch(stock.color()), stock.dimension_label()))
}
