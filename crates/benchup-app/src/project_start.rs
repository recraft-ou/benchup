use super::*;
use benchup_core::LengthUnit;

struct Template {
    name: &'static str,
    note: &'static str,
    size_mm: [u16; 3],
    parts: usize,
    level: &'static str,
    file: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    project: &'static [u8],
    #[cfg(not(target_arch = "wasm32"))]
    preview: &'static [u8],
}

fn project_cards() -> [Template; 12] {
    macro_rules! furniture {
        ($file:literal, $name:tt, $note:tt, $size:expr, $count:literal, $level:tt) => {
            Template {
                name: tr!($name),
                note: tr!($note),
                size_mm: $size,
                parts: $count,
                level: tr!($level),
                file: $file,
                #[cfg(not(target_arch = "wasm32"))]
                project: include_bytes!(concat!("../../../assets/start/", $file, ".bup")),
                #[cfg(not(target_arch = "wasm32"))]
                preview: include_bytes!(concat!("../../../assets/start/", $file, ".webp")),
            }
        };
    }
    [
        furniture!(
            "birdhouse",
            "start.birdhouse",
            "start.birdhouse_note",
            [204, 220, 263],
            6,
            "start.beginner"
        ),
        furniture!(
            "box",
            "start.box",
            "start.box_note",
            [300, 200, 140],
            6,
            "start.beginner"
        ),
        furniture!(
            "side-table",
            "start.table",
            "start.table_note",
            [500, 500, 550],
            12,
            "start.intermediate"
        ),
        furniture!(
            "bookshelf",
            "start.shelf",
            "start.shelf_note",
            [800, 280, 1600],
            9,
            "start.beginner"
        ),
        furniture!(
            "wine-rack",
            "start.wine_rack",
            "start.wine_rack_note",
            [340, 246, 250],
            6,
            "start.beginner"
        ),
        furniture!(
            "step-stool",
            "start.step_stool",
            "start.step_stool_note",
            [440, 455, 390],
            11,
            "start.beginner"
        ),
        furniture!(
            "tool-tote",
            "start.tool_tote",
            "start.tool_tote_note",
            [460, 220, 250],
            11,
            "start.beginner"
        ),
        furniture!(
            "coat-rack",
            "start.coat_rack",
            "start.coat_rack_note",
            [760, 180, 234],
            14,
            "start.beginner"
        ),
        furniture!(
            "workbench",
            "start.bench",
            "start.bench_note",
            [1500, 600, 900],
            12,
            "start.intermediate"
        ),
        furniture!(
            "armchair",
            "start.armchair",
            "start.armchair_note",
            [620, 575, 840],
            19,
            "start.intermediate"
        ),
        furniture!(
            "trellis-planter",
            "start.planter",
            "start.planter_note",
            [800, 380, 1100],
            35,
            "start.intermediate"
        ),
        furniture!(
            "bed-frame",
            "start.bed_frame",
            "start.bed_frame_note",
            [1540, 2140, 920],
            31,
            "start.intermediate"
        ),
    ]
}

fn decode_template(project: &[u8], file: &str) -> Result<Document, String> {
    let mut doc = crate::project_files::decode(project)?;
    let m = &mut doc.model;
    // Only seed new projects. A saved group name is editable document data.
    for group in m.objects.values_mut() {
        if group.entities.iter().any(|id| m.faces.contains_key(id)) {
            continue;
        }
        group.name = match group.name.as_str() {
            "Walls" => tr!("start.group.walls"),
            "Legs" => tr!("start.group.legs"),
            "Aprons" => tr!("start.group.aprons"),
            "Stretchers" => tr!("start.group.stretchers"),
            "Sides" => tr!("start.group.sides"),
            "Base" => tr!("start.group.base"),
            "Shelves" => tr!("start.group.shelves"),
            "Neck cradles" => tr!("start.group.neck_cradles"),
            "Bottle cradles" => tr!("start.group.bottle_cradles"),
            "Rails" => tr!("start.group.rails"),
            "Treads" => tr!("start.group.treads"),
            "Handle" => tr!("start.group.handle"),
            "Dividers" => tr!("start.group.dividers"),
            "Brackets" => tr!("start.group.brackets"),
            "Hooks" => tr!("start.group.hooks"),
            "Seat frame" => tr!("start.group.seat_frame"),
            "Armrests" => tr!("start.group.armrests"),
            "Seat slats" => tr!("start.group.seat_slats"),
            "Backrest" => tr!("start.group.backrest"),
            "Long panels" => tr!("start.group.long_panels"),
            "End panels" => tr!("start.group.end_panels"),
            "Bottom cleats" => tr!("start.group.bottom_cleats"),
            "Floor slats" => tr!("start.group.floor_slats"),
            "Trellis rails" => tr!("start.group.trellis_rails"),
            "Trellis uprights" => tr!("start.group.trellis_uprights"),
            "Headboard" => tr!("start.group.headboard"),
            "Slat supports" => tr!("start.group.slat_supports"),
            "Center support" => tr!("start.group.center_support"),
            "Bed slats" => tr!("start.group.bed_slats"),
            "Posts" => tr!("design.parts_posts"),
            _ => continue,
        }
        .into();
    }
    if file == "box" {
        // Use the lid on the raw box and locate its rear support by geometry.
        // Leave drilling optional so resizing never strands holes in a panel.
        let mut hinges = benchup_core::assembly::Fitting {
            part: m
                .objects
                .values()
                .find(|o| o.name == "Lid")
                .ok_or(tr!("assembly.invalid"))?
                .id,
            lid: true,
            limit: 90.,
            drill: false,
            ..Default::default()
        };
        hinges.offset = hinges.min_lid_offset();
        hinges.lid_edge(m, 0);
        let span = (2. * hinges.offset + hinges.lid_pitch() * f64::from(hinges.count - 1)) / 1000.;
        for c in m.constraints.values_mut() {
            if let benchup_core::Constraint::Overall {
                axis: 0, minimum, ..
            } = c
            {
                *minimum = minimum.max(span);
            }
        }
        m.set_fitting(None, Some(hinges))?;
    }
    Ok(doc)
}

fn panel(colors: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(colors.paper)
        .stroke(Stroke::new(1., colors.border))
        .corner_radius(12)
        .inner_margin(12)
}

fn dimensions(mm: [u64; 3], unit: LengthUnit) -> String {
    let lengths = mm.map(|v| {
        let value = v as f64 * 0.001 / unit.factor();
        if unit == LengthUnit::Millimeters {
            format!("{value:.0}")
        } else {
            format!("{value:.2}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        }
    });
    format!("{} {}", lengths.join(" × "), unit.symbol())
}

fn template_preview(
    ui: &mut egui::Ui,
    index: usize,
    template: &Template,
    thumb: Rect,
    hover: bool,
) {
    if !ui.is_rect_visible(thumb) {
        return;
    }
    let id = egui::Id::unique(("start_preview", index));
    let Some(texture) = preview_texture(ui.ctx(), id, template) else {
        return;
    };

    // Each preview holds nine poses from the prototype camera in a 3 × 3 atlas.
    let turn = ui.ctx().animate_bool_with_time(id.with("turn"), hover, 0.6);
    let pose = (turn * 8.).round() as usize;
    let uv = Rect::from_min_size(
        egui::pos2((pose % 3) as f32 / 3., (pose / 3) as f32 / 3.),
        Vec2::splat(1. / 3.),
    );
    let size = texture.size_vec2() / 3.;
    let scale = (thumb.width() / size.x).min(thumb.height() / size.y);
    egui::Image::new((texture.id(), size))
        .uv(uv)
        .paint_at(ui, Rect::from_center_size(thumb.center(), size * scale));
}

fn upload_preview(
    ctx: &egui::Context,
    id: egui::Id,
    bytes: &[u8],
) -> image::ImageResult<egui::TextureHandle> {
    let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP)?.into_rgba8();
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        &rgba,
    );
    let texture = ctx.load_texture("start_preview", image, Default::default());
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Ok(texture)
}

#[cfg(not(target_arch = "wasm32"))]
fn preview_texture(ctx: &egui::Context, id: egui::Id, template: &Template) -> Option<egui::TextureHandle> {
    ctx.data_mut(|data| data.get_temp(id))
        .or_else(|| upload_preview(ctx, id, template.preview).ok())
}

#[cfg(target_arch = "wasm32")]
fn preview_texture(ctx: &egui::Context, id: egui::Id, template: &Template) -> Option<egui::TextureHandle> {
    if let Some(texture) = ctx.data_mut(|data| data.get_temp(id)) {
        return Some(texture);
    }
    let request = id.with("request");
    let now = ctx.input(|input| input.time);
    if ctx.data_mut(|data| data.get_temp::<f64>(request)).is_some_and(|retry| now < retry) {
        return None;
    }
    ctx.data_mut(|data| data.insert_temp(request, f64::INFINITY));
    let ctx = ctx.clone();
    let path = format!("assets/start/{}.webp", template.file);
    wasm_bindgen_futures::spawn_local(async move {
        let loaded = crate::web_assets::fetch(&path).await.ok()
            .and_then(|bytes| upload_preview(&ctx, id, &bytes.to_vec()).ok());
        if loaded.is_none() {
            // Allow a later visit to retry a failed request without a request each frame.
            let retry = ctx.input(|input| input.time) + 10.;
            ctx.data_mut(|data| data.insert_temp(request, retry));
        }
        ctx.request_repaint();
    });
    None
}

fn card(ui: &mut egui::Ui, index: usize, template: &Template, unit: LengthUnit) -> bool {
    let colors = Palette::for_ui(ui);
    let frame = egui::Frame::new()
        .fill(colors.paper)
        .stroke(Stroke::new(1., colors.border))
        .corner_radius(12)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let (thumb, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 140.), Sense::hover());
            ui.painter().rect_filled(
                thumb,
                egui::CornerRadius {
                    nw: 11,
                    ne: 11,
                    sw: 0,
                    se: 0,
                },
                colors.hovered,
            );
            ui.painter().hline(
                thumb.x_range(),
                thumb.bottom(),
                Stroke::new(1., colors.border),
            );

            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 0.),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let (arrow, _) =
                                ui.allocate_exact_size(egui::vec2(12., 16.), Sense::hover());
                            let center = arrow.center();
                            ui.painter().add(egui::Shape::line(
                                [(-2., -4.), (2., 0.), (-2., 4.)]
                                    .map(|(x, y)| center + egui::vec2(x, y))
                                    .to_vec(),
                                Stroke::new(1.4, colors.muted),
                            ));
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(semibold_text(
                                            template.name,
                                            text_size::VALUE,
                                        ))
                                        .truncate(),
                                    )
                                    .on_hover_text(template.name);
                                },
                            );
                        },
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(template.note)
                                .size(text_size::BODY)
                                .color(colors.muted),
                        )
                        .truncate(),
                    )
                    .on_hover_text(template.note);
                    ui.separator();
                    ui.add(
                        egui::Label::new(
                            RichText::new(dimensions(template.size_mm.map(u64::from), unit))
                                .small(),
                        )
                        .truncate(),
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 0.),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            egui::Frame::new()
                                .fill(colors.hovered)
                                .corner_radius(5)
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new(template.level).small())
                                            .truncate(),
                                    )
                                    .on_hover_text(template.level);
                                });
                            let parts = tr!("design.part_count", count = template.parts);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new(&parts).small()).truncate(),
                                    )
                                    .on_hover_text(parts);
                                },
                            );
                        },
                    );
                });
            thumb
        });
    let response = ui
        .interact(
            frame.response.rect,
            ui.scope_id().with(("start_template", index)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, template.name));
    template_preview(ui, index, template, frame.inner, response.hovered());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            12,
            Stroke::new(1.5, colors.ink),
            egui::StrokeKind::Inside,
        );
    }
    response.clicked()
}

impl BenchUpApp {
    fn start_import_formats(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        ui.set_width(286.);
        ui.spacing_mut().item_spacing.y = 0.;
        for (extension, name, detail, help) in [
            (
                "skp",
                tr!("start.format_skp"),
                tr!("start.skp"),
                tr!("app.editable_groups_holes_and_solid_colors_no_textures"),
            ),
            (
                "stl",
                tr!("start.format_stl"),
                tr!("start.stl"),
                tr!("app.ascii_or_binary_geometry_only_coordinates_interpreted_as"),
            ),
            (
                "obj",
                tr!("start.format_obj"),
                tr!("start.obj"),
                tr!("app.faces_and_lines_including_negative_vertex_indices_metres"),
            ),
            (
                "dxf",
                tr!("start.format_dxf"),
                tr!("start.dxf"),
                tr!("app.text_dxf_line_straight_lwpolyline_arc_and_circle"),
            ),
        ] {
            let background = ui.painter().add(egui::Shape::Noop);
            let row = egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(6, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.;
                        let (badge, _) =
                            ui.allocate_exact_size(egui::vec2(34., 26.), Sense::hover());
                        ui.painter().rect_filled(badge, 6, colors.canvas);
                        let text = semibold_text(format!(".{extension}"), text_size::SMALL)
                            .color(colors.muted);
                        let galley = egui::WidgetText::from(text).into_galley(
                            ui,
                            None,
                            34.,
                            egui::TextStyle::Small,
                        );
                        ui.painter().galley(
                            badge.center() - galley.size() * 0.5,
                            galley,
                            colors.muted,
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).size(text_size::BODY).color(colors.ink));
                            ui.label(
                                RichText::new(detail)
                                    .size(text_size::SECONDARY)
                                    .color(colors.muted),
                            );
                        });
                    });
                });
            let response = ui
                .interact(
                    row.response.rect,
                    ui.scope_id().with(extension),
                    Sense::click(),
                )
                .on_hover_text(help)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.hovered() || response.has_focus() {
                ui.painter().set(
                    background,
                    egui::Shape::rect_filled(response.rect, 8, colors.hovered),
                );
            }
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            if response.clicked() {
                self.project.import_format = extension.into();
                self.import_model(ui.ctx());
                ui.close();
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn choose_template(&mut self, template: &Template, ctx: &egui::Context) {
        match decode_template(template.project, template.file) {
            Ok(doc) => self.open_template(doc, template.name, ctx),
            Err(error) => self.project.error = Some(error),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn choose_template(&mut self, template: &Template, ctx: &egui::Context) {
        if self.project.blocked() {
            return;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        self.project.operation = projects::Operation::Open;
        self.project.pending = Some(receiver);
        ctx.request_repaint();
        let ctx = ctx.clone();
        let name = template.name;
        let file = template.file;
        let path = format!("assets/start/{file}.bup");
        wasm_bindgen_futures::spawn_local(async move {
            let result = crate::web_assets::fetch(&path)
                .await
                .map_err(|_| tr!("project_files.the_browser_could_not_read_this_project").to_owned())
                .and_then(|bytes| decode_template(&bytes.to_vec(), file))
                .map(|doc| crate::project_files::Outcome::Template(Box::new(doc), name));
            let _ = sender.send(result);
            ctx.request_repaint();
        });
    }

    // Only a fresh project overrides the saved Design subview. Opening a
    // saved document can still resume Checks with its existing preferences.
    pub(super) fn start_in_parts(&mut self, ctx: &egui::Context) {
        self.switch_section_selection(MainSection::Design, false, ctx);
        self.checks.options.active = false;
    }

    pub(super) fn open_template(&mut self, mut doc: Document, name: &str, ctx: &egui::Context) {
        // Seed editable names in the current language only for new starter
        // projects. Opening a saved document always keeps the user's names.
        for (key, length) in doc.model.length_variables.clone() {
            let localized = match key.as_str() {
                "Width" => tr!("app.width"),
                "Depth" => tr!("router.depth"),
                "Height" => tr!("app.height"),
                "Headboard height" => tr!("pv.headboard_height"),
                _ => continue,
            };
            if key != localized
                && let Err(error) = doc.model.define_length(Some(&key), localized, length)
            {
                self.project.error = Some(error.to_owned());
                return;
            }
        }
        self.start_in_parts(ctx);
        doc.name = name.into();
        doc.camera.projection = benchup_core::Projection::Perspective;
        doc.display = self.doc.display.clone();
        doc.display.units = self.general_settings.default_units;
        self.drawings.preferences.initialize_sheets(&mut doc.drawings.sheets);
        self.replace_project(doc, None, ctx);
        self.project.modified = true;
    }

    pub(super) fn project_start(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(crate::color_theme::Surfaces::for_ui(ui).start))
            .show(ui, |ui| {
                self.viewport = ui.available_rect_before_wrap();
                egui::ScrollArea::vertical()
                    .id_salt("project_start_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = (ui.available_width() - 36.).clamp(1., 1160.);
                        ui.vertical_centered(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, 0.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    self.start_contents(ui, width);
                                },
                            );
                        });
                    });
                if ui.is_enabled()
                    && !self.project.blocked()
                    && let Some(file) = ui.input(|i| i.raw.dropped_files.first().cloned())
                {
                    let extension = file
                        .path()
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if ["skp", "stl", "obj", "dxf"].contains(&extension.as_str()) {
                        self.project.import_format = extension;
                        self.project.operation = projects::Operation::Import;
                    }
                    self.project.pending = Some(crate::project_files::open_start_drop(
                        ui.ctx(),
                        file,
                        self.doc.model.clone(),
                    ));
                }
            });
    }

    fn start_actions(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        ui.label(semibold_text(tr!("start.title"), text_size::DISPLAY));
        ui.add_space(14.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10., 8.);
            ui.spacing_mut().button_padding = egui::vec2(14., 8.);
            let height = egui::vec2(0., 42.);
            let primary = ACCENT.lerp_to_gamma(Color32::BLACK, 0.16);
            let blank = ui
                .scope(|ui| {
                    let widgets = &mut ui.visuals_mut().widgets;
                    let hover = primary.lerp_to_gamma(Color32::BLACK, 0.10);
                    widgets.inactive.weak_bg_fill = primary;
                    widgets.inactive.bg_stroke = Stroke::new(1., primary);
                    widgets.hovered.weak_bg_fill = hover;
                    widgets.hovered.bg_stroke = Stroke::new(1., hover);
                    widgets.active.weak_bg_fill = hover;
                    widgets.active.bg_stroke = Stroke::new(1., colors.ink);
                    ui.add(
                        icons::labeled_button(
                            "new",
                            semibold_text(tr!("start.blank"), text_size::SUBTITLE)
                                .color(Color32::WHITE),
                            Color32::WHITE,
                        )
                        .corner_radius(8)
                        .min_size(height),
                    )
                })
                .inner;
            if blank.clicked() {
                self.new_model(ui.ctx());
            }
            if ui
                .add(
                    icons::labeled_button(
                        "open",
                        semibold_text(tr!("shortcuts.open_project"), text_size::SUBTITLE),
                        colors.ink,
                    )
                    .corner_radius(8)
                    .min_size(height),
                )
                .clicked()
            {
                self.request_project(projects::Action::Open, ui.ctx());
            }
            let import_icon = egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
                icons::sized_line_icon(ui.painter(), args.rect.center(), "import", colors.ink, 18.);
            });
            let import = ui.add(
                egui::Button::new((
                    import_icon,
                    semibold_text(tr!("app.import"), text_size::SUBTITLE),
                    icons::dropdown_atom(colors.ink),
                ))
                .gap(6.)
                .corner_radius(8)
                .min_size(height),
            );
            crate::menu::popup(&import)
                .align(egui::RectAlign::BOTTOM_START)
                .gap(8.)
                .width(300.)
                .show(|ui| self.start_import_formats(ui));
        });
    }

    fn start_units(&mut self, ui: &mut egui::Ui, width: f32) {
        let colors = Palette::for_ui(ui);
        panel(colors).fill(colors.hovered).show(ui, |ui| {
            ui.set_width((width - 26.).max(0.));
            ui.label(semibold_text(
                tr!("drawings.project_units"),
                text_size::SUBTITLE,
            ));
            ui.label(RichText::new(tr!("start.project_units_help")).color(colors.muted));
            ui.add_space(4.);
            crate::theme::segment_group_sized(ui, 3, 32., egui::vec2(8., 3.), |ui| {
                let selected = self.general_settings.default_units.length;
                let standard = [
                    LengthUnit::Millimeters,
                    LengthUnit::Inches,
                    LengthUnit::Meters,
                ];
                let extra = (!standard.contains(&selected)).then_some(selected);
                let count = (standard.len() + usize::from(extra.is_some())) as f32;
                let button_width =
                    ((ui.available_width() - (count - 1.) * ui.spacing().item_spacing.x) / count)
                        .floor();
                for unit in standard.into_iter().chain(extra) {
                    let active = unit == selected;
                    let response = ui
                        .add(
                            egui::Button::selectable(active, unit.symbol())
                                .min_size(egui::vec2(button_width, 32.)),
                        )
                        .on_hover_text(unit.label());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, active, unit.label())
                    });
                    if response.clicked() {
                        self.general_settings.default_units.length = unit;
                        self.doc.display.units.length = unit;
                        self.project.start_units_chosen = true;
                    }
                }
            });
        });
    }

    fn start_contents(&mut self, ui: &mut egui::Ui, width: f32) {
        const UNITS_WIDTH: f32 = 310.;
        const HEADER_GAP: f32 = 24.;
        const WIDE_HEADER: f32 = 860.;
        ui.set_width(width);
        ui.add_space(if width >= WIDE_HEADER { 43. } else { 24. });
        if width >= WIDE_HEADER {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = HEADER_GAP;
                ui.vertical(|ui| {
                    ui.set_width(width - UNITS_WIDTH - HEADER_GAP);
                    self.start_actions(ui);
                });
                ui.vertical(|ui| self.start_units(ui, UNITS_WIDTH));
            });
        } else {
            self.start_actions(ui);
            ui.add_space(16.);
            self.start_units(ui, width.min(UNITS_WIDTH));
        }

        #[cfg(not(target_arch = "wasm32"))]
        if !self.project.recent.is_empty() {
            ui.add_space(22.);
            self.start_recent(ui);
        }

        ui.add_space(18.);
        ui.separator();
        ui.add_space(12.);
        ui.label(semibold_text(
            tr!("start.browse_templates"),
            text_size::HEADING,
        ));
        ui.label(RichText::new(tr!("start.templates")).color(Palette::for_ui(ui).muted));
        ui.add_space(12.);

        let cards = project_cards();
        let gap = 16.;
        let cols = (((width + gap) / (234. + gap)).floor() as usize).clamp(1, 4);
        let card_width = (width - gap * (cols - 1) as f32) / cols as f32;
        let unit = self.general_settings.default_units.length;
        for (row, items) in cards.chunks(cols).enumerate() {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (column, template) in items.iter().enumerate() {
                    // Start each card at its natural height, independent of earlier cards in the row.
                    let clicked = ui
                        .allocate_ui_with_layout(
                            egui::vec2(card_width, 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| card(ui, row * cols + column, template, unit),
                        )
                        .inner;
                    if clicked {
                        self.choose_template(template, ui.ctx());
                    }
                }
            });
            ui.add_space(10.);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_recent(&mut self, ui: &mut egui::Ui) {
        ui.label(semibold_text(
            tr!("projects.recent_projects"),
            text_size::TITLE,
        ));
        panel(Palette::for_ui(ui)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut chosen = None;
            for (i, entry) in self.project.recent.iter().take(3).enumerate() {
                if i > 0 {
                    ui.separator();
                }
                let mut details = Vec::new();
                if let Some(size) = entry.size_mm {
                    details.push(dimensions(size, self.general_settings.default_units.length));
                }
                if let Some(parts) = entry.parts {
                    details.push(tr!("design.part_count", count = parts));
                }
                if let Some(time) = entry.last_used {
                    let (year, month, day) = crate::estimate_pdf::civil_date((time / 86400) as i64);
                    details.push(format!("{year:04}-{month:02}-{day:02}"));
                }
                details.push(entry.description());
                let row = ui.horizontal(|ui| {
                    let (thumb, _) = ui.allocate_exact_size(egui::vec2(72., 48.), Sense::hover());
                    let colors = Palette::for_ui(ui);
                    ui.painter().rect_filled(thumb, 8, colors.canvas);
                    if let Some(preview) = &entry.preview
                        && preview.size[0] <= 72
                        && preview.size[1] <= 48
                        && !preview.size.contains(&0)
                        && preview.rgba.len() == preview.size[0] * preview.size[1] * 4
                    {
                        let cache_id = ui.scope_id().with(("recent_preview", i));
                        type Cached = (std::sync::Arc<[u8]>, egui::TextureHandle);
                        let cached = ui.ctx().data(|data| data.get_temp::<Cached>(cache_id));
                        let texture = match cached {
                            Some((pixels, texture))
                                if std::sync::Arc::ptr_eq(&pixels, &preview.rgba) =>
                            {
                                texture
                            }
                            _ => {
                                let image = egui::ColorImage::from_rgba_unmultiplied(
                                    preview.size,
                                    &preview.rgba,
                                );
                                let texture = ui.ctx().load_texture(
                                    format!("recent_{i}"),
                                    image,
                                    Default::default(),
                                );
                                ui.ctx().data_mut(|data| {
                                    data.insert_temp(
                                        cache_id,
                                        (preview.rgba.clone(), texture.clone()),
                                    )
                                });
                                texture
                            }
                        };
                        egui::Image::new((texture.id(), texture.size_vec2())).paint_at(
                            ui,
                            Rect::from_center_size(thumb.center(), texture.size_vec2()),
                        );
                    } else {
                        icons::line_icon(ui.painter(), thumb.center(), "open", colors.muted);
                    }
                    ui.vertical(|ui| {
                        ui.add(
                            egui::Label::new(semibold_text(&entry.name, text_size::BODY))
                                .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(details.join("   ·   "))
                                    .small()
                                    .color(colors.muted),
                            )
                            .truncate(),
                        );
                    });
                });
                let response = ui
                    .interact(
                        row.response.rect,
                        ui.scope_id().with(("recent", i)),
                        Sense::click(),
                    )
                    .on_hover_text(entry.description())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, &entry.name)
                });
                if response.clicked() {
                    chosen = Some(i);
                }
            }
            if let Some(index) = chosen {
                self.request_project(projects::Action::Recent(index), ui.ctx());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookshelf_opens_toward_the_front_drawing_view() {
        use benchup_core::{Projection, StandardView};

        let template = project_cards()
            .into_iter()
            .find(|template| template.name == tr!("start.shelf"))
            .unwrap();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.choose_template(&template, &egui::Context::default());

        let model = &app.doc.model;
        let back = model
            .objects
            .values()
            .find(|part| part.name == "Back")
            .unwrap();
        let (min, max) = model.bounds().unwrap();
        for face in back.entities.iter().filter_map(|id| model.faces.get(id)) {
            for id in &face.vertices {
                assert!(model.vertices[id].position.y >= max.y - 0.006 - f64::EPSILON);
            }
        }

        // The welcome thumbnail shows the open front and the right side from above.
        let camera = &app.doc.camera;
        assert_eq!(camera.projection, Projection::Perspective);
        assert!((camera.yaw - (-56_f64).to_radians()).abs() < 1e-10);
        assert!((camera.pitch - 24_f64.to_radians()).abs() < 1e-10);
        let mut drawing_camera = camera.clone();
        for view in [StandardView::Front, StandardView::Iso] {
            drawing_camera.set_standard_view(view);
            assert!(drawing_camera.eye().y < min.y);
        }
        assert!(drawing_camera.eye().x > max.x);
        let evaluation = model.evaluate_joinery();
        assert!(evaluation.errors.is_empty(), "{:?}", evaluation.errors);
    }

    #[test]
    fn side_table_shelf_is_joined_to_the_leg_frame() {
        use benchup_core::{connections::ConnectionOperation, joinery::JointKind};
        use std::collections::BTreeSet;

        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/side-table.bup"))
                .unwrap();
        let model = &doc.model;
        let shelf = model
            .objects
            .values()
            .find(|part| part.name == "Shelf")
            .unwrap()
            .id;
        let supports: Vec<_> = model
            .connections
            .values()
            .filter(|joint| {
                joint.members[1] == shelf
                    && matches!(&joint.operation, ConnectionOperation::Joinery(settings)
                    if settings.kind == JointKind::Dowel && settings.pocket_count == 2)
            })
            .map(|joint| joint.members[0])
            .collect();
        assert_eq!(supports.len(), 2);
        let mut legs = BTreeSet::new();
        for support in supports {
            let attached: Vec<_> = model
                .connections
                .values()
                .filter(|joint| {
                    joint.members[0] == support
                        && model.objects[&joint.members[1]].name == "Leg"
                        && matches!(&joint.operation, ConnectionOperation::Joinery(settings)
                        if settings.kind == JointKind::MortiseTenon)
                })
                .map(|joint| joint.members[1])
                .collect();
            assert_eq!(attached.len(), 2);
            legs.extend(attached);
        }
        assert_eq!(legs.len(), 4);
        let evaluation = model.evaluate_joinery();
        assert!(evaluation.errors.is_empty(), "{:?}", evaluation.errors);
    }

    #[test]
    fn example_variables_resize_matching_parts_and_keep_joinery_valid() {
        use benchup_core::Constraint;
        for card in project_cards() {
            let mut doc = crate::project_files::decode(card.project)
                .unwrap_or_else(|e| panic!("{}: {e}", card.name));
            let m = &mut doc.model;
            let mut expected = vec!["Depth", "Width"];
            match doc.name.as_str() {
                "Birdhouse" | "Box with lid" | "Side table" | "Wall coat rack" => {}
                "Bed frame" => expected.insert(1, "Headboard height"),
                _ => expected.insert(1, "Height"),
            }
            assert_eq!(
                m.length_variables
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                expected,
                "{}",
                doc.name
            );
            let base = m.clone();
            for factor in [1.1, 0.9] {
                for (name, initial) in &base.length_variables {
                    let requested = initial * factor;
                    let prior = m.clone();
                    m.define_length(Some(name), name, requested)
                        .unwrap_or_else(|err| panic!("{} / {name} {requested}: {err}", doc.name));
                    let axis = match name.as_str() {
                        "Width" => 0,
                        "Depth" => 1,
                        "Height" | "Headboard height" => 2,
                        _ => panic!("{name}"),
                    };
                    let (min, max) = m.bounds().unwrap();
                    assert!(
                        ((max - min)[axis] - requested).abs() < 1e-7,
                        "{} / {name}",
                        doc.name
                    );
                    if name == "Headboard height" {
                        for part in m.objects.values().filter(|o| m.is_board_object(o.id)) {
                            let changed = m
                                .selection_vertices(&[part.id].into())
                                .iter()
                                .any(|v| m.vertices[v] != prior.vertices[v]);
                            assert_eq!(
                                changed,
                                matches!(part.name.as_str(), "Head post" | "Headboard panel"),
                                "{}",
                                part.name
                            );
                        }
                    }
                    m.validate().unwrap();
                }
                let evaluation = m.evaluate_joinery();
                assert!(
                    evaluation.errors.is_empty(),
                    "{}: {:?}",
                    doc.name,
                    evaluation.errors
                );
                assert_eq!(m.connections, base.connections);
            }
            let before = m.clone();
            assert!(m.define_length(Some("Width"), "Width", 0.001).is_err());
            assert_eq!(*m, before);
            doc.history
                .record_attributed("Resize", base.clone(), m, None, None);
            let saved =
                crate::project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
            let mut loaded = crate::project_files::decode(&saved).unwrap();
            assert_eq!(loaded.model.constraints, doc.model.constraints);
            assert!(loaded.history.undo(&mut loaded.model));
            assert_eq!(loaded.model.length_variables, base.length_variables);
            assert!(loaded.history.redo(&mut loaded.model));
            loaded.model.validate().unwrap();
        }
        let mut standalone =
            crate::project_files::decode(include_bytes!("../../../assets/examples/Example.bup"))
                .unwrap();
        let m = &mut standalone.model;
        m.define_length(Some("Plank width"), "Plank width", 0.15)
            .unwrap();
        assert_eq!(
            m.constraints
                .values()
                .filter(|c| matches!(c, Constraint::Variable(_)))
                .count(),
            10
        );
        m.validate().unwrap();
    }

    #[test]
    fn starter_minimum_dimensions_keep_the_assembly_valid() {
        use benchup_core::Constraint;
        for card in project_cards() {
            let mut m = crate::project_files::decode(card.project).unwrap().model;
            let rules = m.constraints.clone();
            for constraint in rules.values() {
                if let Constraint::Overall {
                    variable, minimum, ..
                } = constraint
                {
                    m.define_length(Some(variable), variable, *minimum)
                        .unwrap_or_else(|err| panic!("{} / {variable}: {err}", card.name));
                }
            }
            m.validate().unwrap();
            let errors = m.evaluate_joinery().errors;
            assert!(errors.is_empty(), "{}: {:?}", card.name, errors);
        }
    }

    #[test]
    fn resized_bookshelf_keeps_its_dimensions_and_spacing_after_rotation() {
        let mut rotated =
            crate::project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup"))
                .unwrap().model;
        let mut upright = rotated.clone();
        let turn = |m: &mut Model| {
            m.rotate_selection(&m.root_entities(), DVec3::new(1., 2., 3.), DVec3::X, 90.)
                .unwrap();
        };
        let resize = |m: &mut Model| {
            for (name, value) in [("Depth", 0.34), ("Height", 1.95)] {
                m.define_length(Some(name), name, value).unwrap();
            }
            m.validate().unwrap();
        };
        turn(&mut rotated);
        resize(&mut rotated);
        resize(&mut upright);
        turn(&mut upright);
        for (id, v) in &upright.vertices {
            assert!(v.position.distance(rotated.vertices[id].position) < 1e-7);
        }
    }

    #[test]
    fn example_variables_distribute_clear_shelf_openings() {
        let mut doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup"))
                .unwrap();
        let m = &mut doc.model;
        m.define_length(Some("Height"), "Cabinet height", 1.6)
            .unwrap();
        for height in [1.6, 2.1, 1.25] {
            m.define_length(Some("Cabinet height"), "Cabinet height", height)
                .unwrap();
            let mut boards: Vec<_> = m
                .objects
                .values()
                .filter(|o| matches!(o.name.as_str(), "Bottom" | "Shelf" | "Top"))
                .map(|o| m.selection_bounds(&[o.id].into()).unwrap())
                .collect();
            boards.sort_by(|a, b| a.0.z.total_cmp(&b.0.z));
            assert_eq!(boards.len(), 5);
            let gap = (height - 0.04 - 5. * 0.018) / 4.;
            for pair in boards.windows(2) {
                assert!((pair[1].0.z - pair[0].1.z - gap).abs() < 1e-7);
                assert!((pair[1].1.z - pair[1].0.z - 0.018).abs() < 1e-7);
            }
        }
        let shelf = m.objects.values().find(|o| o.name == "Shelf").unwrap().id;
        m.locked.insert(shelf);
        let before = m.clone();
        assert!(
            m.define_length(Some("Cabinet height"), "Cabinet height", 1.7)
                .is_err()
        );
        assert_eq!(*m, before);
    }

    #[test]
    fn example_variables_use_the_template_language_and_keep_saved_names() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let ctx = egui::Context::default();
        benchup_core::i18n::set_language("fr_FR");
        let shelf = project_cards()
            .into_iter()
            .find(|c| c.name == tr!("start.shelf"))
            .unwrap();
        app.choose_template(&shelf, &ctx);
        let shelves = tr!("start.group.shelves");
        let names = [tr!("app.width"), tr!("router.depth"), tr!("app.height")];
        benchup_core::i18n::set_language("en_US");
        let m = &mut app.doc.model;
        for name in names {
            assert!(m.length_variables.contains_key(name));
            assert!(m.constraints.values().any(|c| c.variable() == Some(name)));
        }
        m.define_length(Some(names[2]), names[2], 1.85).unwrap();
        let saved =
            crate::project_files::encode(&serde_json::to_string(&app.doc).unwrap()).unwrap();
        let loaded = crate::project_files::decode(&saved).unwrap();
        assert_eq!(loaded.model.length_variables[names[2]], 1.85);
        assert!(loaded.model.objects.values().any(|o| o.name == shelves));
        assert!(loaded.history.is_empty());
    }

    #[test]
    fn box_hinges_fit_at_minimum_dimensions_and_survive_reopening() {
        let project = include_bytes!("../../../assets/start/box.bup");
        let mut doc = decode_template(project, "box").unwrap();
        let bare = crate::project_files::decode(project).unwrap().model;
        assert!(bare.fittings.is_empty());
        assert_eq!(doc.model.vertices, bare.vertices);
        assert_eq!(doc.model.connections, bare.connections);
        let check = |m: &Model| {
            assert_eq!(m.fittings.len(), 1);
            let f = m.fittings.values().next().unwrap();
            assert!(f.lid && !f.drill && f.holes.is_empty());
            assert_eq!((f.count, f.limit), (2, 90.));
            assert_eq!(m.objects[&f.part].name, "Lid");
            assert_eq!(m.objects[&f.support.unwrap()].name, "Side");
            assert_eq!(f.layout(m).unwrap().bores.len(), 8);
            m.validate().unwrap();
            assert!(m.evaluate_joinery().errors.is_empty());
        };
        check(&doc.model);
        assert!(
            doc.model
                .define_length(Some("Width"), "Width", 0.083)
                .is_err()
        );
        for (name, length) in [("Width", 0.084), ("Depth", 0.04)] {
            doc.model.define_length(Some(name), name, length).unwrap();
        }
        check(&doc.model);
        let saved = crate::project_files::encode(&serde_json::to_string(&doc).unwrap()).unwrap();
        check(&crate::project_files::decode(&saved).unwrap().model);
    }

    #[test]
    fn project_start_templates_open_as_new_editable_documents() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings.default_units.length = LengthUnit::Inches;
        let cards = project_cards();
        assert_eq!(cards.len(), 12);
        for template in cards {
            app.project.start_open = true;
            app.choose_template(&template, &ctx);
            assert!(app.project.error.is_none(), "{:?}", app.project.error);
            assert!(!app.project.start_open);
            assert!(app.project.modified && app.project.path.is_none());
            assert_eq!(app.doc.name, template.name);
            assert_eq!(app.doc.camera.projection, benchup_core::Projection::Perspective);
            assert_eq!(app.doc.display.units.length, LengthUnit::Inches);

            let model = &app.doc.model;
            let (min, max) = model.bounds().unwrap();
            assert_eq!(
                ((max - min) * 1000.).round().to_array(),
                template.size_mm.map(f64::from),
                "{}",
                template.name
            );
            let boards = model
                .objects
                .values()
                .filter(|o| model.is_board_object(o.id));
            assert_eq!(boards.clone().count(), template.parts);
            assert!(model.root_entities().len() < template.parts);
            let cuts = benchup_tools::review::cut_list(model);
            let count: u64 = cuts["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["quantity"].as_u64().unwrap())
                .sum();
            assert_eq!(count, template.parts as u64);
            for object in boards {
                assert!(model.object_stock_material(object).is_some());
                assert!(model.entity_tags.contains_key(&object.id));
            }
            for (&id, material) in &model.stock_materials {
                let [r, g, b] = match material.name.as_str() {
                    "White oak" => [207, 167, 113],
                    "Black walnut" => [123, 83, 56],
                    "Birch plywood" => [230, 211, 168],
                    "Hard maple" => [229, 199, 149],
                    "Western red cedar" => [191, 128, 80],
                    "Dark-stained cedar" => [105, 66, 45],
                    _ => panic!("Missing swatch expectation for {}", material.name),
                };
                let expected = Color32::from_rgb(r, g, b);
                let mut catalog = stock_settings::Settings::default();
                assert_eq!(catalog.wood_color(Some(id), material), expected);
                catalog.wood.push(stock_settings::Stock {
                    id,
                    name: material.name.clone(),
                    ..Default::default()
                });
                assert_eq!(catalog.wood_color(Some(id), material), expected);
                catalog.wood[0].appearance_color = Some([1, 2, 3]);
                assert_eq!(
                    catalog.wood_color(Some(id), material),
                    Color32::from_rgb(1, 2, 3)
                );
            }
            assert!(!model.connections.is_empty());
            assert!(model.validate().is_ok());
            let review = benchup_tools::review::check(model);
            assert_eq!(review["errors"], 0, "{}: {review}", template.name);
            assert!(app.doc.history.is_empty());
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn project_start_opens_dropped_projects_and_imports_dropped_models() {
    use crate::project_files::{Outcome, open_start_drop};
    use std::{
        path::{Path, PathBuf},
        sync::Arc,
    };
    #[derive(Debug)]
    struct File(PathBuf);
    impl egui::DroppedFile for File {
        fn path(&self) -> &Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let example = project_cards().into_iter().next().unwrap();
    for (name, bytes) in [
        ("saved.bup", example.project),
        (
            "shape.obj",
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n" as &[u8],
        ),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let result = open_start_drop(
            &egui::Context::default(),
            Arc::new(File(path)),
            Model::default(),
        )
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap();
        match result {
            Outcome::Opened(doc, Some(_), _) => {
                let boards = doc
                    .model
                    .objects
                    .keys()
                    .filter(|&&id| doc.model.is_board_object(id));
                assert_eq!(boards.count(), example.parts);
            }
            Outcome::Imported { model, .. } => assert_eq!(model.faces.len(), 1),
            other => panic!("Unexpected drop outcome {other:?}"),
        }
    }
}
