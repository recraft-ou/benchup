//! Docked inspector and transactional CNC dialogs.
use super::*;

fn length(ui: &mut egui::Ui, v: &mut f64, min: f64, units: UnitSettings) {
    ui.add_sized(
        [ui.available_width(), 27.],
        precision::mm_drag(v, units)
            .range(min..=1_000_000.)
            .speed(1.)
            .max_decimals(3),
    );
}
fn pair(
    ui: &mut egui::Ui,
    key: &str,
    names: [&str; 2],
    a: &mut f64,
    b: &mut f64,
    min: f64,
    units: UnitSettings,
) {
    let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::flex(1.)])
        .row_height(31.);
    table.header_aligned(ui, names, [egui::Align::Min; 2]);
    table.row(ui, key, |col, cell| {
        length(cell, if col == 0 { a } else { b }, min, units)
    });
}
fn material_label(ui: &mut egui::Ui, catalog: &stock_settings::Settings, sheet: &Sheet) {
    let color = stock_color(catalog, sheet);
    let label = sheet.material.as_deref().unwrap_or(tr!("app.unassigned"));
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(17.), egui::Sense::hover());
        ui.painter().rect(
            r,
            4,
            color,
            Stroke::new(1., Color32::from_black_alpha(50)),
            egui::StrokeKind::Inside,
        );
        ui.add(egui::Label::new(semibold_text(label, 15.)).truncate())
            .on_hover_text(label);
    });
}
fn edit_sheet(
    ui: &mut egui::Ui,
    sheet: &mut Sheet,
    catalog: &stock_settings::Settings,
    units: UnitSettings,
) {
    material_label(ui, catalog, sheet);
    pair(
        ui,
        "stock",
        [tr!("app.width"), tr!("app.length")],
        &mut sheet.width,
        &mut sheet.height,
        1.,
        units,
    );
    ui.text_weak(tr!("stock_settings.thickness"));
    length(ui, &mut sheet.thickness, 0.01, units);
}
fn full(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add_sized(
        [ui.available_width(), 30.],
        egui::Button::new(label).truncate(),
    )
    .on_hover_text(label)
    .clicked()
}
pub(super) fn sheet_label(index: usize) -> String {
    format!("{} {:02}", tr!("cnc.sheet"), index + 1)
}

impl Sections<'_> {
    pub(super) fn select(&mut self, ui: &egui::Ui, i: usize) {
        let id = &self.job.parts[i].id;
        let multi = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if !multi {
            self.ws.selected.clear();
        }
        if multi && self.ws.selected.len() > 1 && self.ws.selected.remove(id) {
            self.active = self
                .job
                .parts
                .iter()
                .position(|p| self.ws.selected.contains(&p.id))
                .unwrap_or(i);
        } else {
            self.active = i;
            self.ws.selected.insert(id.clone());
        }
        self.app.cnc_options.tab = Tab::Part;
        let p = &self.job.parts[self.active];
        if !matches_query(p, &self.app.outliner_filter.trim().to_lowercase()) {
            self.app.outliner_filter.clear();
        }
        if let Some(sheet) = self.ws.plan.placements[&p.id].sheet {
            if self.ws.single && self.ws.sheet != sheet {
                self.ws.pan = Vec2::ZERO;
            }
            self.ws.sheet = sheet;
        }
        ui.ctx().request_repaint();
    }

    pub(super) fn sheet_menu(&mut self, ui: &mut egui::Ui, index: usize) {
        let units = self.app.doc.display.units;
        let Some(f) = self.ws.plan.sheets.get(index) else {
            return;
        };
        ui.set_min_width(274.);
        ui.spacing_mut().item_spacing.y = 4.;
        ui.spacing_mut().button_padding = egui::vec2(10., 8.);
        ui.add_space(5.);
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(10, 3))
            .show(ui, |ui| {
                material_label(ui, &self.app.general_settings.stock, f);
                ui.text_weak(format!(
                    "{}  ·  {} × {} × {}",
                    sheet_label(index),
                    units.format_workshop_length(f.width / 1000.),
                    units.format_workshop_length(f.height / 1000.),
                    units.format_workshop_length(f.thickness / 1000.)
                ));
            });
        ui.add_space(3.);
        ui.separator();
        let trim = layout::trimmed_size(self.job, &self.ws.plan, index);
        let mut item = |name: &'static str, icon, enabled| {
            if name == tr!("cnc.duplicate") || name == tr!("cnc.delete_sheet") {
                ui.separator();
            }
            let mut label = egui::RichText::new(name).size(14.);
            if name == tr!("cnc.delete_sheet") {
                label = label.color(ui.visuals().error_fg_color);
            }
            let clicked = ui
                .add_enabled(
                    enabled,
                    BenchUpApp::menu_item_button(ui, label, icon).min_size(egui::vec2(274., 36.)),
                )
                .clicked();
            if clicked {
                ui.close();
            }
            clicked
        };
        let opts = &mut self.app.cnc_options;
        let w = &mut self.ws;
        if item(tr!("cnc.sheet_settings"), Some("settings"), true) {
            w.sheet = index;
            opts.tab = Tab::Sheet;
        } else if item(tr!("cnc.duplicate"), Some("copy"), true) {
            w.plan.sheets.push(w.plan.sheets[index].clone());
            w.show(w.plan.sheets.len() - 1);
            w.single(false);
            opts.zoom = 1.;
            opts.tab = Tab::Sheet;
        } else if item(tr!("cnc.add"), Some("cnc_plus"), true) {
            w.dialog = Some(Dialog::Add(w.plan.sheets[index].clone()));
        } else if item(tr!("cnc.trim"), Some("cnc_trim"), trim.is_some()) {
            if let Some(size) = trim {
                let sheet = &mut w.plan.sheets[index];
                sheet.width = size.x;
                sheet.height = size.y;
                w.show(index);
                opts.tab = Tab::Sheet;
                opts.zoom = 1.;
            }
        } else if item(tr!("cnc.delete_sheet"), Some("delete"), true) {
            w.sheet = index;
            w.dialog = Some(Dialog::Remove);
        }
    }

    pub(super) fn properties(&mut self, ui: &mut egui::Ui) {
        let units = self.app.doc.display.units;
        let height = 27.;
        crate::theme::segment_group_sized(ui, 3, height, egui::vec2(3., 2.), |ui| {
            let width =
                ((ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.).floor() - 1.;
            for (tab, label) in [
                (Tab::Batch, tr!("cnc.batch")),
                (Tab::Sheet, tr!("cnc.sheet")),
                (Tab::Part, tr!("cnc.selection_tab")),
            ] {
                if ui
                    .add_sized(
                        [width, height],
                        egui::Button::selectable(self.app.cnc_options.tab == tab, label).truncate(),
                    )
                    .on_hover_text(label)
                    .clicked()
                {
                    self.app.cnc_options.tab = tab;
                }
            }
        });
        ui.add_space(6.);
        let ws = &mut self.ws;
        let options = &mut self.app.cnc_options;
        let mut no_space = false;
        match options.tab {
            Tab::Batch => {
                ui.text_label(semibold_text(&self.job.project, 16.));
                sidebar::scope_control(
                    ui,
                    &mut self.selection,
                    self.can_select,
                    [
                        tr!("estimate_stage.scope_whole"),
                        if self.can_select {
                            tr!("cnc.selection")
                        } else {
                            tr!("cnc.select_hint")
                        },
                    ],
                );
                ui.text_weak(tr!("cnc.stock_rule"));
                if full(ui, tr!("cnc.choose")) {
                    ws.dialog = Some(Dialog::Scope(ws.plan.excluded.clone()));
                }
                ui.separator();
                pair(
                    ui,
                    "rules",
                    [tr!("cnc.margin"), tr!("cnc.gap")],
                    &mut ws.plan.margin,
                    &mut ws.plan.gap,
                    0.,
                    units,
                );
                let mut all =
                    layout::included(self.job, &ws.plan).all(|p| ws.plan.placements[&p.id].grain);
                let mixed = !all
                    && layout::included(self.job, &ws.plan)
                        .any(|p| ws.plan.placements[&p.id].grain);
                if ui
                    .add(egui::Checkbox::new(&mut all, tr!("cnc.grain_lock")).indeterminate(mixed))
                    .changed()
                {
                    for p in &self.job.parts {
                        if !ws.plan.excluded.contains(&p.id) {
                            ws.plan.placements.get_mut(&p.id).unwrap().grain = all;
                        }
                    }
                }
                if ws.plan.sheets.len() > 1
                    && (0..ws.plan.sheets.len())
                        .any(|i| layout::trimmed_size(self.job, &ws.plan, i).is_some())
                    && full(ui, tr!("cnc.trim_all"))
                {
                    for i in 0..ws.plan.sheets.len() {
                        if let Some(size) = layout::trimmed_size(self.job, &ws.plan, i) {
                            ws.plan.sheets[i].width = size.x;
                            ws.plan.sheets[i].height = size.y;
                        }
                    }
                    ws.single(false);
                    options.zoom = 1.;
                }
                let empty = layout::empty_sheets(&ws.plan);
                if !empty.is_empty() && full(ui, tr!("cnc.empty_sheets")) {
                    for i in empty.into_iter().rev() {
                        layout::remove_sheet(&mut ws.plan, i);
                    }
                    ws.show(0);
                    ws.single(false);
                    options.zoom = 1.;
                }
            }
            Tab::Sheet => {
                let count = ws.plan.sheets.len();
                if count == 0 {
                    ui.text_weak(tr!("cnc.no_sheet"));
                    if let Some(p) = self.job.parts.get(self.active)
                        && full(ui, tr!("cnc.add"))
                    {
                        ws.dialog = Some(Dialog::Add(p.blank()));
                    }
                    return;
                }
                egui::ComboBox::from_id_salt("sheet")
                    .width(ui.available_width())
                    .selected_text(sheet_label(ws.sheet))
                    .show_ui(ui, |ui| {
                        for i in 0..count {
                            let f = &ws.plan.sheets[i];
                            let label = format!(
                                "{} · {} · {}",
                                sheet_label(i),
                                f.material.as_deref().unwrap_or(tr!("app.unassigned")),
                                units.format_workshop_length(f.thickness / 1000.)
                            );
                            if ui
                                .selectable_label(
                                    ws.sheet == i,
                                    (
                                        stock_settings::wood_swatch(stock_color(
                                            &self.app.general_settings.stock,
                                            f,
                                        )),
                                        label,
                                    ),
                                )
                                .clicked()
                            {
                                ws.show(i);
                            }
                        }
                    });
                let trim = layout::trimmed_size(self.job, &ws.plan, ws.sheet);
                let f = &mut ws.plan.sheets[ws.sheet];
                edit_sheet(ui, f, &self.app.general_settings.stock, units);
                if !layout::fits_machine(f, options.machine) {
                    ui.colored_label(status(ui, false), tr!("cnc.capacity"));
                }
                if let Some(size) = trim {
                    ui.text_weak(format!(
                        "{} × {} → {} × {}",
                        units.format_workshop_length(f.width / 1000.),
                        units.format_workshop_length(f.height / 1000.),
                        units.format_workshop_length(size.x / 1000.),
                        units.format_workshop_length(size.y / 1000.)
                    ));
                    if full(ui, tr!("cnc.trim")) {
                        f.width = size.x;
                        f.height = size.y;
                        ws.pan = Vec2::ZERO;
                        options.zoom = 1.;
                    }
                }
                let size = f.width * f.height;
                let duplicate = f.clone();
                let mut remove = false;
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr!("cnc.duplicate")).clicked() {
                        ws.plan.sheets.push(duplicate);
                        ws.show(count);
                        ws.single(false);
                        options.zoom = 1.;
                    }
                    remove = ui.button(tr!("cnc.delete_sheet")).clicked();
                });
                if remove {
                    ws.dialog = Some(Dialog::Remove);
                }
                let (_, area) = canvas::usage(self.job, &ws.plan, ws.sheet);
                key_value(
                    ui,
                    tr!("cnc.coverage"),
                    &format!("{:.0} %", area / size * 100.),
                );
            }
            Tab::Part => {
                let Some(p) = self.job.parts.get(self.active) else {
                    return;
                };
                let a = ws.plan.placements[&p.id];
                let group = ws.selected.len() > 1;
                if group {
                    ui.text_label(semibold_text(
                        tr!("design.selected_parts", ws.selected.len()),
                        15.,
                    ));
                } else {
                    ui.text_label(semibold_text(
                        if p.name.is_empty() { &p.id } else { &p.name },
                        16.,
                    ));
                    ui.text_weak(dimensions(p.size, self.app.doc.display.units));
                    if p.material.is_some() {
                        material_label(ui, &self.app.general_settings.stock, &p.blank());
                    }
                    if let Some(errors) = ws.issues.get(&p.id) {
                        for e in errors.iter().take(2) {
                            ui.colored_label(status(ui, false), e);
                        }
                    }
                    if ws.plan.excluded.contains(&p.id) {
                        if full(ui, tr!("common.add")) {
                            ws.plan.excluded.remove(&p.id);
                        }
                        return;
                    }
                }
                let locked = ws.selected.iter().any(|id| ws.plan.placements[id].locked);
                let same = ws
                    .selected
                    .iter()
                    .all(|id| ws.plan.placements[id].sheet == a.sheet);
                let mut dest = None;
                ui.add_enabled_ui(!locked, |ui| {
                    ui.horizontal(|ui| {
                        ui.text_weak(tr!("cnc.move"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("dest")
                                .width(ui.available_width().min(138.))
                                .selected_text(if !same {
                                    "—".into()
                                } else {
                                    a.sheet
                                        .map(sheet_label)
                                        .unwrap_or_else(|| tr!("cnc.unplaced").into())
                                })
                                .show_ui(ui, |ui| {
                                    for i in (0..ws.plan.sheets.len()).map(Some).chain([None]) {
                                        if ui
                                            .selectable_label(
                                                same && a.sheet == i,
                                                i.map(sheet_label)
                                                    .unwrap_or_else(|| tr!("cnc.unplaced").into()),
                                            )
                                            .clicked()
                                        {
                                            dest = Some(i);
                                        }
                                    }
                                });
                        });
                    });
                    if !group && a.sheet.is_some() {
                        let v = ws.plan.placements.get_mut(&p.id).unwrap();
                        pair(ui, "xy", ["X", "Y"], &mut v.x, &mut v.y, 0., units);
                    }
                    let mut grain = ws.selected.iter().all(|id| ws.plan.placements[id].grain);
                    let mixed = !grain && ws.selected.iter().any(|id| ws.plan.placements[id].grain);
                    let angle = if ws
                        .selected
                        .iter()
                        .all(|id| ws.plan.placements[id].turns == a.turns)
                    {
                        format!("{}°", a.turns as u16 * 90)
                    } else {
                        "—".into()
                    };
                    ui.horizontal(|ui| {
                        ui.text_weak(tr!("image_tools.rotation"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("angle")
                                .width(80.)
                                .selected_text(angle)
                                .show_ui(ui, |ui| {
                                    for t in 0..4 {
                                        let valid = self
                                            .job
                                            .parts
                                            .iter()
                                            .filter(|p| ws.selected.contains(&p.id))
                                            .all(|p| {
                                                !ws.plan.placements[&p.id].grain || p.fits_grain(t)
                                            });
                                        if ui
                                            .add_enabled(
                                                valid,
                                                egui::Button::selectable(
                                                    t == a.turns,
                                                    format!("{}°", t as u16 * 90),
                                                ),
                                            )
                                            .clicked()
                                        {
                                            for id in &ws.selected {
                                                ws.plan.placements.get_mut(id).unwrap().turns = t;
                                            }
                                        }
                                    }
                                });
                        });
                    });
                    if ui
                        .add(
                            egui::Checkbox::new(&mut grain, tr!("cnc.grain_lock"))
                                .indeterminate(mixed),
                        )
                        .changed()
                    {
                        for id in &ws.selected {
                            ws.plan.placements.get_mut(id).unwrap().grain = grain;
                        }
                    }
                });
                if let Some(sheet) = dest {
                    if layout::transfer(&mut ws.plan, self.job, &ws.selected, sheet) {
                        if let Some(i) = sheet {
                            ws.show(i);
                        }
                    } else {
                        no_space = true;
                    }
                }
                let mut all = ws.selected.iter().all(|id| ws.plan.placements[id].locked);
                let partial = locked && !all;
                if ui
                    .add_enabled(
                        ws.selected
                            .iter()
                            .all(|id| ws.plan.placements[id].sheet.is_some()),
                        egui::Checkbox::new(&mut all, tr!("cnc.lock")).indeterminate(partial),
                    )
                    .changed()
                {
                    for id in &ws.selected {
                        ws.plan.placements.get_mut(id).unwrap().locked = all;
                    }
                }
                if !group && full(ui, tr!("cnc.inspect")) {
                    ws.dialog = Some(Dialog::Detail);
                }
            }
        }
        if options.tab != Tab::Part {
            ui.separator();
            ui.text_label(semibold_text(tr!("cnc.work"), text_size::SECONDARY));
            let [x, y] = &mut options.machine;
            pair(ui, "travel", ["X", "Y"], x, y, 1., units);
        }
        if no_space {
            self.app.say(ui.ctx(), tr!("cnc.no_space"));
        }
    }

    pub(super) fn check_panel(&mut self, ui: &mut egui::Ui) {
        let total = layout::included(self.job, &self.ws.plan).count();
        let ready = total.saturating_sub(self.ws.issues.len());
        if total == 0 {
            key_value(ui, tr!("cnc.ready"), "—");
        } else {
            key_value(ui, tr!("cnc.ready"), &format!("{ready} / {total}"));
        }
        let (track, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.), Sense::hover());
        ui.painter()
            .rect_filled(track, 3, Palette::for_ui(ui).border);
        if ready > 0 {
            ui.painter().rect_filled(
                Rect::from_min_size(
                    track.min,
                    egui::vec2(track.width() * ready as f32 / total as f32, 5.),
                ),
                3,
                status(ui, true),
            );
        }
        ui.horizontal(|ui| {
            let width = ui.available_width() - ui.spacing().item_spacing.x;
            let batch = (width * 0.31).floor();
            if ui
                .add_sized(
                    [batch, 32.],
                    egui::Button::selectable(
                        self.app.cnc_options.tab == Tab::Batch,
                        tr!("cnc.batch"),
                    )
                    .truncate(),
                )
                .clicked()
            {
                self.app.cnc_options.tab = Tab::Batch;
            }
            let ok = ready == total && total > 0 && self.job.errors.is_empty();
            if ui
                .add_sized(
                    [width - batch - 1., 32.],
                    icons::labeled_button("cnc_check", tr!("cnc.check"), status(ui, ok)).truncate(),
                )
                .on_hover_text(tr!("cnc.check"))
                .clicked()
            {
                self.ws.dialog = Some(Dialog::Check);
            }
        });
        if ui
            .with_layout(
                egui::Layout::top_down_justified(egui::Align::Center),
                |ui| {
                    crate::modal::primary_button_with_icon(
                        ui,
                        tr!("cnc.export"),
                        self.enabled && total > 0,
                        Some("export"),
                    )
                },
            )
            .inner
            .clicked()
        {
            self.ws.dialog = Some(Dialog::Export);
        }
    }

    pub(super) fn dialog(&mut self, ctx: &egui::Context) {
        let units = self.app.doc.display.units;
        let Some(mut dialog) = self.ws.dialog.take() else {
            return;
        };
        let clear = self.ws.issues.is_empty() && self.job.errors.is_empty();
        let (title, action) = match dialog {
            Dialog::Detail => (tr!("cnc.inspect"), None),
            Dialog::Options => (tr!("cnc.options"), None),
            Dialog::Remove => (tr!("cnc.remove"), Some(tr!("common.remove"))),
            Dialog::Check => (
                tr!("cnc.check"),
                (clear && layout::included(self.job, &self.ws.plan).next().is_some())
                    .then(|| tr!("cnc.export")),
            ),
            Dialog::Export => (tr!("cnc.export"), Some(tr!("cnc.export"))),
            Dialog::Add(_) => (tr!("cnc.add"), Some(tr!("common.add"))),
            Dialog::Scope(_) => (tr!("cnc.choose"), Some(tr!("common.apply"))),
        };
        let (mut close, mut apply, mut valid) = (false, false, true);
        let mut jump = None;
        let w = &mut self.ws;
        let prefs = &mut self.app.cnc_options;
        let response = Modal::new(
            "cnc_dialog",
            if matches!(dialog, Dialog::Detail) {
                740.
            } else {
                484.
            },
        )
        .show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(title);
            });
            modal.body(|ui| {
                ui.spacing_mut().item_spacing.y = 9.;
                match &mut dialog {
                    Dialog::Detail => {
                        if let Some(p) = self.job.parts.get(self.active) {
                            drawing::preview(ui, p, &mut w.drawing, None, units);
                        }
                    }
                    Dialog::Options => {
                        drawings::grid_settings(ui, &mut prefs.grid_snap, &mut prefs.grid_mm);
                        ui.separator();
                        let d = &mut self.app.doc.display;
                        ui.checkbox(&mut d.cnc_labels, tr!("cnc.labels"));
                        ui.checkbox(&mut d.cnc_dimensions, tr!("drawings.show_envelope"));
                        ui.checkbox(&mut d.cnc_grain, tr!("cnc.grain"));
                        ui.checkbox(&mut d.cnc_operations, tr!("cnc.operations"));
                    }
                    Dialog::Remove => {
                        ui.text_label(sheet_label(w.sheet));
                        let f = &w.plan.sheets[w.sheet];
                        ui.text_weak(format!(
                            "{} · {}",
                            f.material.as_deref().unwrap_or(tr!("app.unassigned")),
                            units.format_workshop_length(f.thickness / 1000.)
                        ));
                        for p in layout::included(self.job, &w.plan)
                            .filter(|p| w.plan.placements[&p.id].sheet == Some(w.sheet))
                            .take(4)
                        {
                            ui.text_label(format!("{} · {}", p.id, p.name));
                        }
                        let n = canvas::usage(self.job, &w.plan, w.sheet).0;
                        if n > 4 {
                            ui.text_weak(format!("+ {}", n - 4));
                        }
                    }
                    Dialog::Add(f) => {
                        let mut materials = vec![];
                        for p in &self.job.parts {
                            let blank = p.blank();
                            if !materials.contains(&blank) {
                                materials.push(blank);
                            }
                        }
                        egui::ComboBox::from_id_salt("material")
                            .selected_text(f.material.as_deref().unwrap_or(tr!("app.unassigned")))
                            .show_ui(ui, |ui| {
                                for m in materials {
                                    if ui
                                        .selectable_label(
                                            *f == m,
                                            format!(
                                                "{} · {}",
                                                m.material
                                                    .as_deref()
                                                    .unwrap_or(tr!("app.unassigned")),
                                                units.format_workshop_length(m.thickness / 1000.)
                                            ),
                                        )
                                        .clicked()
                                    {
                                        *f = m;
                                    }
                                }
                            });
                        edit_sheet(ui, f, &self.app.general_settings.stock, units);
                        if !layout::fits_machine(f, prefs.machine) {
                            ui.colored_label(status(ui, false), tr!("cnc.capacity"));
                        }
                    }
                    Dialog::Scope(excluded) => {
                        ui.horizontal(|ui| {
                            if ui.button(tr!("estimate_stage.scope_whole")).clicked() {
                                excluded.clear();
                            }
                            if ui.button(tr!("cnc.selection")).clicked() {
                                for p in &self.job.parts {
                                    if w.selected.contains(&p.id) {
                                        excluded.remove(&p.id);
                                    } else {
                                        excluded.insert(p.id.clone());
                                    }
                                }
                            }
                        });
                        egui::ScrollArea::vertical()
                            .max_height(350.)
                            .show(ui, |ui| {
                                for p in &self.job.parts {
                                    let mut active = !excluded.contains(&p.id);
                                    if ui
                                        .checkbox(&mut active, format!("{} · {}", p.id, p.name))
                                        .changed()
                                    {
                                        if active {
                                            excluded.remove(&p.id);
                                        } else {
                                            excluded.insert(p.id.clone());
                                        }
                                    }
                                }
                            });
                        valid = self.job.parts.iter().any(|p| !excluded.contains(&p.id));
                    }
                    Dialog::Check => {
                        for (id, msg) in &self.job.errors {
                            ui.text_label(format!("#{id}  {msg}"));
                        }
                        if w.issues.is_empty() && self.job.errors.is_empty() {
                            ui.colored_label(status(ui, true), tr!("cnc.ready"));
                        }
                        egui::ScrollArea::vertical()
                            .max_height(320.)
                            .show(ui, |ui| {
                                for (i, p) in self.job.parts.iter().enumerate() {
                                    if let Some(messages) = w.issues.get(&p.id) {
                                        if full(ui, &format!("{} · {}", p.id, p.name)) {
                                            jump = Some(i);
                                            close = true;
                                        }
                                        for m in messages {
                                            ui.colored_label(status(ui, false), m);
                                        }
                                    }
                                }
                            });
                        ui.text_weak(tr!("cnc.lead"));
                    }
                    Dialog::Export => {
                        let output = &mut prefs.output;
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut output.by_sheet, true, tr!("cnc.by_sheet"));
                            ui.selectable_value(&mut output.by_sheet, false, tr!("cnc.by_part"));
                        });
                        ui.horizontal(|ui| {
                            for (f, l) in [
                                (Format::Both, "DXF + SVG"),
                                (Format::Dxf, "DXF"),
                                (Format::Svg, "SVG"),
                            ] {
                                ui.selectable_value(&mut output.format, f, l);
                            }
                        });
                        ui.checkbox(&mut output.reports, tr!("cnc.reports_add"));
                        let mut files = BTreeSet::new();
                        if output.by_sheet && (!w.issues.is_empty() || !self.job.errors.is_empty())
                        {
                            ui.colored_label(status(ui, false), tr!("cnc.blocked"));
                            valid = false;
                            if ui.button(tr!("cnc.check")).clicked() {
                                w.dialog = Some(Dialog::Check);
                                close = true;
                            }
                        } else {
                            for p in layout::included(self.job, &w.plan).filter(|p| p.ready()) {
                                let stem = if output.by_sheet {
                                    let Some(i) = w.plan.placements[&p.id].sheet else {
                                        valid = false;
                                        continue;
                                    };
                                    format!("sheets/S{:02}", i + 1)
                                } else {
                                    format!("parts/{}", p.id)
                                };
                                files.extend(output.files(&stem));
                            }
                            if files.is_empty() {
                                ui.colored_label(status(ui, false), tr!("cnc.reports"));
                                valid = output.reports && !output.by_sheet;
                            }
                        }
                        egui::ScrollArea::vertical()
                            .max_height(205.)
                            .show(ui, |ui| {
                                for name in files {
                                    ui.monospace(name);
                                }
                                if output.reports {
                                    ui.monospace("setup.pdf · operations.csv · job.json");
                                }
                            });
                        ui.text_weak(tr!("cnc.lead"));
                    }
                }
            });
            modal.footer(|ui| {
                close |= ui
                    .button(if action.is_some() {
                        tr!("common.cancel")
                    } else {
                        tr!("common.close")
                    })
                    .clicked();
                if let Some(label) = action {
                    apply = primary_button(ui, label, valid && self.enabled).clicked();
                }
            });
        });
        if apply {
            match dialog {
                Dialog::Add(sheet) => {
                    w.plan.sheets.push(sheet);
                    prefs.zoom = 1.;
                    w.show(w.plan.sheets.len() - 1);
                    w.single(false);
                    prefs.tab = Tab::Sheet;
                }
                Dialog::Remove => {
                    layout::remove_sheet(&mut w.plan, w.sheet);
                    w.show(w.sheet.min(w.plan.sheets.len().saturating_sub(1)));
                    w.single(false);
                    prefs.zoom = 1.;
                    prefs.tab = Tab::Sheet;
                }
                Dialog::Scope(excluded) => {
                    w.plan.excluded = excluded;
                    w.single(false);
                }
                Dialog::Check => w.dialog = Some(Dialog::Export),
                Dialog::Export => self.export = true,
                _ => {}
            }
        } else if !close && !response.should_close() {
            w.dialog = Some(dialog);
        }
        if let Some(i) = jump {
            self.ws.selected.clear();
            self.ws.selected.insert(self.job.parts[i].id.clone());
            self.active = i;
            self.ws.show(
                self.ws.plan.placements[&self.job.parts[i].id]
                    .sheet
                    .unwrap_or(0),
            );
            self.app.outliner_filter.clear();
            self.app.cnc_options.tab = Tab::Part;
            self.app.cnc_options.zoom = 1.;
        }
    }
}
