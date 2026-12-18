//! Material-constrained rectangle drawing followed by a fixed-depth placement.
use super::*;
use benchup_core::tr;

#[derive(Clone, Copy)]
pub(super) struct ThicknessChoice {
    corners: [DVec3; 4],
    normal: DVec3,
    start: Pos2,
    sign: f64,
}

impl ThicknessChoice {
    fn offset(self, stock: &stock_settings::Stock) -> DVec3 {
        self.normal * (self.sign * stock.thickness_mm / 1000.)
    }
}

impl BenchUpApp {
    pub(super) fn sketch_stock(&self) -> Option<&stock_settings::Stock> {
        let wood = &self.general_settings.stock.wood;
        self.sketch_stock_id
            .and_then(|id| wood.iter().find(|stock| stock.id == id))
            .or_else(|| wood.first())
    }

    pub(super) fn sketch_stock_selector(&mut self, ui: &mut egui::Ui, width: f32) {
        let selected = self.sketch_stock();
        let label = tr!("app.stock_material");
        let chosen = selected.map(|stock| stock.id);
        let title = selected.map_or_else(|| label.to_owned(), stock_label);
        ui.add_enabled_ui(chosen.is_some(), |ui| {
            egui::ComboBox::from_id_salt("sketch-stock")
                .width(width)
                .truncate()
                .selected_text(title)
                .show_ui(ui, |ui| {
                    for stock in &self.general_settings.stock.wood {
                        if ui
                            .selectable_label(chosen == Some(stock.id), stock_label(stock))
                            .on_hover_text(stock.size_text())
                            .clicked()
                        {
                            self.sketch_stock_id = Some(stock.id);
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

    /// Return the stock and its length axis in the rectangle's plane.
    pub(super) fn sketch_fit(
        &self,
        points: &[DVec3],
    ) -> Result<(&stock_settings::Stock, DVec3), String> {
        let stock = self
            .sketch_stock()
            .ok_or_else(|| tr!("sketch.no_stock").to_owned())?;
        let [a, b, _, d, ..] = points else {
            return Err(tr!("app.move_the_pointer_to_give_the_shape_some").to_owned());
        };
        let sides = [*b - *a, *d - *a];
        let [first, second] = sides.map(DVec3::length);
        let width = stock.width_mm / 1000.;
        let length = stock.length_mm / 1000.;
        // Allow for floating-point error when constructing corners in world space.
        let fits = |w: f64, l: f64| w <= width + 1e-12 && l <= length + 1e-12;
        let along_first = fits(second, first);
        let along_second = fits(first, second);
        if !along_first && !along_second {
            let units = self.doc.display.units;
            return Err(tr!(
                "sketch.exceeds_stock",
                width = units.format_length(width),
                length = units.format_length(length)
            ));
        }
        let length_side = if along_first && (!along_second || first > second) {
            sides[0]
        } else {
            sides[1]
        };
        Ok((stock, length_side.normalize_or_zero()))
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
        let Some(choice) = self
            .drawing
            .as_mut()
            .and_then(|drawing| drawing.sketch.as_mut())
        else {
            return false;
        };
        let camera = &self.doc.camera;
        let center = (choice.corners[0] + choice.corners[2]) * 0.5;
        let size = dv(self.viewport.size());
        // Project a camera-scaled vector so even thin stock has a stable control.
        let end = center + choice.normal * (camera.view_distance(center) * 0.01);
        let direction = camera
            .project(center, size)
            .zip(camera.project(end, size))
            .map(|(a, b)| pv(b - a))
            .filter(|delta| delta.length_sq() >= 0.25)
            .map_or_else(
                // In a head-on view, moving up pulls toward the camera.
                || {
                    egui::vec2(
                        0.,
                        -camera.toward_eye(center).dot(choice.normal).signum() as f32,
                    )
                },
                |delta| delta.normalized(),
            );
        let movement = (pos - choice.start).dot(direction);
        if movement.abs() >= 2. {
            choice.sign = f64::from(movement.signum());
        }
        true
    }

    pub(super) fn commit_sketch(&mut self, choice: ThicknessChoice, ctx: &egui::Context) {
        let Ok((stock, length_axis)) = self.sketch_fit(&choice.corners) else {
            return;
        };
        let result = (|| {
            let mut board = Model::solid_from_rectangle(choice.corners, choice.offset(stock))?;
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
        let [a, b, c, d, ..] = points.as_slice() else {
            return;
        };
        let fit = self.sketch_fit(&points);
        let color = if invalid_input || fit.is_err() {
            Color32::from_rgb(222, 55, 55)
        } else {
            ACCENT
        };
        let corners = [*a, *b, *c, *d];
        let mut line = |a, b| mesh.reference_line(a, b, 2.2, color, false);
        for i in 0..4 {
            line(corners[i], corners[(i + 1) % 4]);
        }
        if let (Some(choice), Ok((stock, _))) = (choice, fit) {
            let offset = choice.offset(stock);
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
            Err(tr!("sketch.no_stock").to_owned())
        } else if let Some(choice) = self.sketch_thickness() {
            self.sketch_fit(&choice.corners).map(|(stock, _)| {
                tr!(
                    "sketch.thickness_feedback",
                    thickness = self
                        .doc
                        .display
                        .units
                        .format_length(stock.thickness_mm / 1000.)
                )
            })
        } else if self.drawing.is_some() {
            let result = self
                .precise_drawing_points()
                .map_err(str::to_owned)
                .and_then(|points| {
                    if points.len() < 4 {
                        return Ok(());
                    }
                    self.sketch_fit(&points).map(|_| ())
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
            FontId::proportional(13.),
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

fn stock_label(stock: &stock_settings::Stock) -> String {
    stock.display_name()
}
